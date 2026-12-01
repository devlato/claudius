//! Teaching Needle 3 to read ludwie's requests, in Rust, on the CPU or a GPU: adapters (LoRA, rank 16) beside the five
//! projections of each block's attention, trained on the lessons of `ludwie_intent::teach` against the weights the
//! app runs (`needle3.cact`, dequantized), with the tools read once by the model as it is, and written as the app's
//! step reads them (`ludwie_intent::needle::Adapters`).
//!
//! ```text
//! ludwie-tune train MODEL.cact OUT.safetensors [--depth 8] [--epochs 6] [--each 40] [--lr 2e-4] [--seed 7] [--rank 16]
//!     [--focus 0] [--device cpu] [--from ADAPTERS.safetensors] [--micro 4] [--wd 1e-4]
//! ludwie-tune train MODEL.cact OUT.cact --full [--checkpoint CHECKPOINT.safetensors] --device cuda [...]
//! ludwie-tune parity MODEL.cact [--depth 8] [--device cpu]
//! ludwie-tune check MODEL.cact ADAPTERS.safetensors [REQUEST...]
//! ludwie-tune score MODEL.cact ADAPTERS.safetensors [--each 16] [--seed 7] [--all] [--device cpu]
//! ludwie-tune lessons OUT.jsonl [--each 40] [--seed 7]
//! ludwie-tune slips OUT.jsonl [--each 40] [--seed 7] [--two 0.3]
//! ludwie-tune sure MODEL.cact ADAPTERS.safetensors OUT.txt [--each 16] [--seed 7] [--margin 1.0] [--device cuda]
//! ludwie-tune pairs MODEL.cact ADAPTERS.safetensors OUT.jsonl [--each 16] [--seed 7] [--most N] [--only FILE]
//! ludwie-tune dpo MODEL.cact OUT.safetensors --from ADAPTERS.safetensors --pairs PAIRS.jsonl [...]
//! ```
//!
//! `--device metal` teaches on a Mac's GPU, in a build with `--features metal`, and `--device cuda` on an NVIDIA GPU,
//! with `--features cuda`: the batch then runs as one graph rather than an example a core, `--micro` lessons at a time
//! (four, for a 32 GB Mac; the whole batch of 16 where the GPU has the room, as a 48 GB L40S does).
//! `--from` goes on from adapters taught before (at the same depth and rank) rather than from nothing: as ludwie gains
//! tools, its lessons old and new teach the model what it knew and what is new, in fewer steps than from scratch.
//! `--full` teaches every weight of the blocks instead, on a GPU: the projections from the half-precision checkpoint
//! the container was quantised from (`--checkpoint`, else the container's own), at the two bits the container keeps
//! them at in every forward pass, and written back at them, so the container it writes is the size of the one it read;
//! beside it, adapters of nothing that carry the tools' fingerprint, for the app and the evals to read it with.
//!
//! ```text
//! ludwie-tune halve IN.safetensors OUT.safetensors
//! ludwie-tune quantize MODEL.cact CHECKPOINT.safetensors OUT.cact [--bits 4]
//! ludwie-tune quantize MODEL.cact CHECKPOINT.safetensors --check
//! ```

#![forbid(unsafe_code)]

mod data;
mod model;
mod ops;
mod quant;
mod state;
mod train;

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail, ensure};
use candle_core::{DType, Device};
use ludwie_intent::teach::{TOOLS, lessons, marked_lessons, slipped_copies};
use needle_infer::prompt::build_prompt;
use needle_infer::v3_engine::V3Engine;
use rayon::prelude::*;

use model::{Lora, Model, Rng};
use train::{Adam, Ex, clip, evaluate, grads, rate};

const RANK: usize = 16;
const ALPHA: f64 = 32.0;
const BATCH: usize = 16;

/// whether `train` holds out its `i`th lesson (every tenth) to measure the adapters on, rather than teaching it
fn held_out(i: usize) -> bool {
    i % 10 == 9
}

/// `--name value` from the arguments after the positional ones
fn flag<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T> {
    match args.iter().position(|a| a == name) {
        Some(i) => args
            .get(i + 1)
            .ok_or_else(|| anyhow!("{name} wants a value"))?
            .parse()
            .map_err(|_| anyhow!("{name}: not a value it takes")),
        None => Ok(default),
    }
}

/// The device `--device` names: `cpu` (the default), `metal` (a Mac's GPU, in a build with `--features metal`) or
/// `cuda` (an NVIDIA GPU, with `--features cuda`)
fn device(args: &[String]) -> Result<Device> {
    let name: String = flag(args, "--device", "cpu".to_string())?;
    Ok(match name.as_str() {
        "cpu" => Device::Cpu,
        "metal" => Device::new_metal(0)?,
        "cuda" => Device::new_cuda(0)?,
        other => bail!("--device: cpu, metal or cuda, not {other}"),
    })
}

fn load(path: &str, depth: usize, args: &[String]) -> Result<(Model, needle_infer::sp_tokenizer::SpTokenizer)> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {path}"))?;
    let engine = V3Engine::from_bytes_with_depth(bytes, depth).map_err(|e| anyhow!("{e}"))?;
    Ok((Model::new(engine.model, DType::F32, device(args)?)?, engine.tokenizer))
}

/// The adapters, in half precision as the app reads them, with what they were taught at and the fingerprint of the
/// tools they were taught with.
fn save(lora: &Lora, depth: usize, tools: &str, out: &Path) -> Result<()> {
    let tensors = lora.exported()?;
    let half = |d: &[f32]| d.iter().flat_map(|&x| half::f16::from_f32(x).to_le_bytes()).collect::<Vec<u8>>();
    let bytes: Vec<(String, Vec<usize>, Vec<u8>)> = tensors.into_iter().map(|(n, s, d)| (n, s, half(&d))).collect();
    let views = bytes
        .iter()
        .map(|(n, s, b)| Ok((n.clone(), safetensors::tensor::TensorView::new(safetensors::Dtype::F16, s.clone(), b)?)))
        .collect::<Result<Vec<_>>>()?;
    let meta: HashMap<String, String> = [
        ("depth", depth.to_string()),
        ("rank", lora.rank.to_string()),
        ("scale", lora.scale.to_string()),
        ("tools", tools.to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let tmp = out.with_extension("part");
    safetensors::tensor::serialize_to_file(views, Some(meta), &tmp)?;
    std::fs::rename(&tmp, out)?;
    Ok(())
}

/// `ludwie-tune lessons OUT.jsonl [--each 40] [--seed 7]`: the lessons `train` teaches, a line of JSON each (the prompt
/// as the model reads it, the answer it is taught to write, and whether `train` holds it out), for teaching another
/// model the same lessons and comparing it with Needle on the same evals (`LUDWIE_NEEDLE_REPLAY`)
fn export_lessons(args: &[String]) -> Result<()> {
    let Some(out) = args.first() else { bail!("ludwie-tune lessons OUT.jsonl [--each 40] [--seed 7]") };
    let (each, seed): (usize, u64) = (flag(args, "--each", 40)?, flag(args, "--seed", 7)?);
    let mut text = String::new();
    for (i, l) in lessons(seed, each).iter().enumerate() {
        let (prompt, target) = l.rendered();
        let line = serde_json::json!({"prompt": prompt, "target": target, "held": held_out(i)});
        text.push_str(&format!("{line}\n"));
    }
    std::fs::write(out, text).with_context(|| format!("writing {out}"))
}

/// `ludwie-tune slips OUT.jsonl [--each 40] [--seed 7] [--two 0.3]`: a copy of each lesson `train` teaches that has
/// no slip, its request typed with a slip of a finger (with chance `--two`, another in a second word), rendered as
/// `lessons` writes them, for `train --extra`: practice at requests typed in a hurry beyond the one lesson in six that
/// `lessons` slips, and none of them a lesson `train` holds out
fn export_slips(args: &[String]) -> Result<()> {
    let Some(out) = args.first() else { bail!("ludwie-tune slips OUT.jsonl [--each 40] [--seed 7] [--two 0.3]") };
    let (each, seed, two): (usize, u64, f64) =
        (flag(args, "--each", 40)?, flag(args, "--seed", 7)?, flag(args, "--two", 0.3)?);
    let taught = marked_lessons(seed, each).into_iter().enumerate().filter(|(i, _)| !held_out(*i)).map(|(_, m)| m);
    let copies = slipped_copies(taught, seed, two);
    let mut text = String::new();
    for l in &copies {
        let (prompt, target) = l.rendered();
        text.push_str(&format!("{}\n", serde_json::json!({"prompt": prompt, "target": target})));
    }
    std::fs::write(out, text).with_context(|| format!("writing {out}"))?;
    eprintln!("{} slipped copies of the lessons train teaches, into {out}", copies.len());
    Ok(())
}

fn train(args: &[String]) -> Result<()> {
    let (Some(model_path), Some(out)) = (args.first(), args.get(1)) else {
        bail!(
            "ludwie-tune train MODEL.cact OUT.safetensors [--depth 8] [--epochs 6] [--each 40] [--lr 2e-4] [--seed 7] [--rank 16] \
             [--focus 0] [--device cpu] [--from ADAPTERS.safetensors] [--micro 4] [--full [--checkpoint CHECKPOINT.safetensors]] \
             [--wd 1e-4] [--examples FILE] [--extra LESSONS.jsonl] [--state DIR [--steps N]]"
        );
    };
    let depth: usize = flag(args, "--depth", 8)?;
    let epochs: usize = flag(args, "--epochs", 6)?;
    let each: usize = flag(args, "--each", 40)?;
    train::set_micro(flag(args, "--micro", 4)?);
    // taught in full, a graph holds at most this many tokens of lessons, however long they are
    train::set_micro_tokens(flag(args, "--micro-tokens", 1024)?);
    let peak: f64 = flag(args, "--lr", 2e-4)?;
    let seed: u64 = flag(args, "--seed", 7)?;
    // the rank of the adapters, their scale kept as at rank 16 (alpha in step with the rank)
    let rank: usize = flag(args, "--rank", RANK)?;
    // how much more the tokens the model is unsure of weigh (`Model::loss_sum`); none by default
    let focus: f64 = flag(args, "--focus", 0.0)?;
    // every weight of the blocks taught rather than adapters beside them, written as a container of the model's size
    // (OUT.cact) with adapters of nothing beside it (OUT.safetensors) that carry the tools' fingerprint
    let full = args.iter().any(|a| a == "--full");
    if full && !out.ends_with(".cact") {
        bail!("--full writes a container: OUT.cact, not {out}");
    }
    // a run in parts (`state`): the lessons kept once in FILE, and in DIR the state the next part goes on from, saved
    // once this part has taken N steps
    let examples_path = args.iter().position(|a| a == "--examples").and_then(|i| args.get(i + 1)).cloned();
    let state_dir = args.iter().position(|a| a == "--state").and_then(|i| args.get(i + 1)).cloned();
    let part: usize = flag(args, "--steps", usize::MAX)?;
    let started = Instant::now();
    let (model, tok) = load(model_path, depth, args)?;
    let model = match full {
        true => {
            let raw = std::fs::read(model_path).with_context(|| format!("reading {model_path}"))?;
            let cact = needle_infer::cact::CactV3::from_bytes(raw).map_err(|e| anyhow!("{model_path}: {e:?}"))?;
            let st = match args.iter().position(|a| a == "--checkpoint").and_then(|i| args.get(i + 1)) {
                Some(p) => {
                    Some(needle_infer::safetensors::SafeTensors::load(p).with_context(|| format!("reading {p}"))?)
                }
                None => None,
            };
            model.into_full(&cact, st.as_ref())?
        }
        false => model,
    };
    let prefix = data::prefix_ids(&tok);
    let mut pre = model.prefix(&prefix)?;
    let exs = match examples_path.as_deref().map(Path::new).filter(|p| p.exists()) {
        Some(p) => state::load_examples(p, seed, each)?,
        None => {
            let all = lessons(seed, each);
            // each lesson's tokens on every core: each reads the tools again, to check that they come first
            let exs = all.par_iter().map(|l| data::example(&tok, l, &prefix)).collect::<Result<Vec<Ex>>>()?;
            if let Some(p) = &examples_path {
                state::save_examples(Path::new(p), &exs, seed, each)?;
            }
            exs
        }
    };
    let mut nlessons = exs.len();
    let (mut taught, mut held): (Vec<Ex>, Vec<Ex>) = (Vec::new(), Vec::new());
    for (i, ex) in exs.into_iter().enumerate() {
        if held_out(i) { held.push(ex) } else { taught.push(ex) }
    }
    // lessons beyond the generated ones, given as their rendered text (`--extra`, a line of JSON each with `prompt` and
    // `target`, as `lessons` writes them): all taught, so the held lessons stay the generated ones'
    if let Some(path) = args.iter().position(|a| a == "--extra").and_then(|i| args.get(i + 1)) {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
        let rows = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let v: serde_json::Value = serde_json::from_str(l).with_context(|| format!("{path}: {l}"))?;
                match (v["prompt"].as_str(), v["target"].as_str()) {
                    (Some(p), Some(t)) => Ok((p.to_string(), t.to_string())),
                    _ => bail!("{path}: a line without a prompt and a target"),
                }
            })
            .collect::<Result<Vec<(String, String)>>>()?;
        let extra =
            rows.par_iter().map(|(p, t)| data::example_text(&tok, p, t, &prefix)).collect::<Result<Vec<Ex>>>()?;
        eprintln!("{} extra lessons from {path}, all taught", extra.len());
        nlessons += extra.len();
        taught.extend(extra);
    }
    // where ludwie has gained tools since adapters were taught, they go on from where they were (`--from`) rather
    // than from nothing, on all the lessons, the old beside the new tools', so that nothing learnt is lost
    let lora = match args.iter().position(|a| a == "--from").and_then(|i| args.get(i + 1)) {
        // taught in full: adapters of nothing, of rank one, for the app to read the container with
        _ if full => Lora::new(depth, 1, ALPHA / RANK as f64, seed, 0.0, DType::F32, model.device())?,
        Some(from) => {
            let adapters =
                ludwie_intent::needle::Adapters::from_safetensors(std::fs::read(from)?).map_err(|e| anyhow!(e))?;
            if adapters.depth != depth {
                bail!("--from {from}: taught at depth {}, not {depth}", adapters.depth);
            }
            let lora = Lora::from_exported(&adapters, DType::F32, model.device())?;
            if lora.rank != rank {
                bail!("--from {from}: of rank {}, not {rank}", lora.rank);
            }
            if adapters.tools != ludwie_intent::needle::fingerprint(TOOLS) {
                eprintln!("--from {from}: taught with other tools; what they learnt goes on under these");
            }
            lora
        }
        None => Lora::new(depth, rank, ALPHA * rank as f64 / RANK as f64, seed, 0.0, DType::F32, model.device())?,
    };
    let vars = if full { model.full_vars() } else { lora.vars() };
    // what the gradient is taken of: taught in full, the projections as a step reads them, whose gradients
    // `full_step_grads` hands to the latents the optimiser steps
    let read = if full { model.full_read_vars() } else { vars.clone() };
    // decoupled weight decay: none for weights taught in full, which it would pull from what the model knows
    let wd: f64 = flag(args, "--wd", if full { 0.0 } else { 1e-4 })?;
    let mut opt = Adam::new(&vars, wd)?;
    let adapters = (!full).then_some(&lora);
    let params: usize = vars.iter().map(|v| v.elem_count()).sum();
    let per_epoch = taught.len().div_ceil(BATCH);
    let total = per_epoch * epochs;
    eprintln!(
        "depth {depth}: {} lessons ({} taught, {} held), {} tokens of tools, {params} {} parameters; {total} steps; ready in {:.1?}",
        nlessons,
        taught.len(),
        held.len(),
        prefix.len(),
        if full { "taught (every weight of the blocks)" } else { "adapter" },
        started.elapsed()
    );
    // `--check-grads`: the gradient taken through the prefix once (`grads_full`) against a backward pass through it for
    // every part of the batch (`grads`), on the first lessons, then no teaching
    if full && args.iter().any(|a| a == "--check-grads") {
        let few = &taught[..BATCH.min(taught.len())];
        let (la, a) = grads(&model, &pre, None, &read, few, focus)?;
        let (lb, b) = train::grads_full(&model, &pre, &read, few, focus)?;
        let (mut d, mut n) = (0.0f64, 0.0f64);
        for (x, y) in a.iter().zip(&b) {
            d += x.sub(y)?.sqr()?.sum_all()?.to_dtype(DType::F64)?.to_scalar::<f64>()?;
            n += x.sqr()?.sum_all()?.to_dtype(DType::F64)?.to_scalar::<f64>()?;
        }
        eprintln!(
            "check: loss {la:.6} and {lb:.6}; the gradients differ by {:.3e} of their norm",
            (d / n.max(1e-30)).sqrt()
        );
        ensure!((d / n.max(1e-30)).sqrt() < 1e-3, "the gradient through the prefix once is not the gradient");
        return Ok(());
    }
    // a part after the first goes on from the state the one before saved
    let mut from = state::Place { step: 0, epoch: 1, batch: 0 };
    if let Some(dir) = &state_dir
        && let Some(saved) = state::load(Path::new(dir), model.device())?
    {
        ensure!(saved.vars.len() == vars.len(), "{dir} holds {} variables, not {}", saved.vars.len(), vars.len());
        for (var, t) in vars.iter().zip(&saved.vars) {
            var.set(t)?;
        }
        opt.restore(saved.adam_t, saved.m, saved.v)?;
        model.refresh()?;
        from = saved.place;
        eprintln!(
            "going on from step {} of {total} (epoch {}, batch {}), as {dir} holds it",
            from.step, from.epoch, from.batch
        );
    }
    let mut rng = Rng(seed ^ 0x5eed);
    let mut step = from.step;
    let t0 = Instant::now();
    for epoch in 1..=epochs {
        for i in (1..taught.len()).rev() {
            taught.swap(i, rng.below(i + 1));
        }
        // an epoch a part before taught: its shuffle replayed, so that the next one's order is the one it had
        if epoch < from.epoch {
            continue;
        }
        let (mut running, mut done) = (0.0, 0usize);
        for (b, batch) in taught.chunks(BATCH).enumerate() {
            if epoch == from.epoch && b < from.batch {
                continue;
            }
            if full {
                // the tools read anew by the step's weights, in the graph: what the weights do to them is taught too
                pre = model.prefix(&prefix)?;
            }
            let (l, mut g) = match full {
                true => {
                    let (l, g) = train::grads_full(&model, &pre, &read, batch, focus)?;
                    (l, model.full_step_grads(g)?)
                }
                false => grads(&model, &pre, adapters, &vars, batch, focus)?,
            };
            let norm = clip(&mut g, 1.0)?;
            let lr = rate(step, total, peak);
            opt.step(&vars, &g, lr)?;
            model.refresh()?;
            step += 1;
            running += l;
            done += 1;
            if step.is_multiple_of(20) || b + 1 == per_epoch {
                let per = t0.elapsed() / (step - from.step) as u32;
                eprintln!(
                    "epoch {epoch} step {step}/{total}: loss {:.4} (grad norm {norm:.2}, lr {lr:.2e}); {per:.2?} a step, {:.0?} to go",
                    running / done as f64,
                    per * (total - step) as u32
                );
            }
            if step - from.step >= part
                && let Some(dir) = &state_dir
            {
                state::save(Path::new(dir), &vars, &opt, state::Place { step, epoch, batch: b + 1 })?;
                eprintln!("paused at step {step} of {total}: {dir} holds what the next part goes on from");
                return Ok(());
            }
        }
        pre = if full { model.prefix(&prefix)?.detached() } else { pre.detached() };
        let (val, left) = evaluate(&model, &pre, adapters, &held)?;
        let tools = ludwie_intent::needle::fingerprint(TOOLS);
        if full {
            quant::write_full(model_path, &model.full_records()?, Path::new(out))?;
            save(&lora, depth, &tools, &Path::new(out).with_extension("safetensors"))?;
        } else {
            save(&lora, depth, &tools, Path::new(out))?;
        }
        eprintln!(
            "epoch {epoch}: held-out loss {val:.4}, {} of {} held-out lessons read word for word; written to {out} \
             ({:.1?} in all)",
            left.iter().filter(|l| l.is_none()).count(),
            held.len(),
            started.elapsed()
        );
    }
    // a few lessons it was not taught, read with the adapters
    for ex in held.iter().step_by((held.len() / 4).max(1)).take(4) {
        let asked = ex.mask.iter().position(|&m| m > 0.0).unwrap_or(ex.suffix.len());
        let read = train::generate(&model, &pre, adapters, &ex.suffix[..asked], 100)?;
        eprintln!("  {:?}\n    -> {:?}", tok.decode(&ex.suffix[..asked]), tok.decode(&read));
    }
    // taught to the end: the parts are done
    if let Some(dir) = &state_dir {
        std::fs::write(Path::new(dir).join("done"), b"")?;
    }
    Ok(())
}

/// The candle model against needle-core's own logits, every position of a prompt: what the adapters are taught on is
/// what the app runs.
fn parity(args: &[String]) -> Result<()> {
    let Some(model_path) = args.first() else { bail!("ludwie-tune parity MODEL.cact [--depth 8]") };
    let depth: usize = flag(args, "--depth", 8)?;
    let (model, tok) = load(model_path, depth, args)?;
    let mut ids = vec![data::BOS];
    ids.extend(tok.encode(&build_prompt("turn the bass down by 3 db", TOOLS, None)));
    let want = model.core.forward_sequence(&ids);
    let lora = Lora::new(depth, RANK, ALPHA, 7, 0.0, DType::F32, model.device())?;
    let bt = model.batch(std::slice::from_ref(&ids), 0, None, None, None)?;
    let x = model.forward(&bt, None, Some(&lora))?;
    let got: Vec<f32> = model.logits(&x, None)?.flatten_all()?.to_vec1()?;
    ensure!(got.len() == want.len(), "{} logits against {}", got.len(), want.len());
    let rms = (want.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / want.len() as f64).sqrt();
    let worst = got.iter().zip(&want).map(|(a, b)| f64::from((a - b).abs())).fold(0.0, f64::max);
    println!("depth {depth}, {} positions: the most any logit differs is {:.2e} of their RMS", ids.len(), worst / rms);
    ensure!(worst / rms < 1e-3, "the candle model is not needle-core's");
    Ok(())
}

/// The adapters in a file, read back into the trainer's model, against the app's step with the same file: the logits
/// after a request, which must agree, and what each writes for it. The requests are given after the file, or three.
fn check(args: &[String]) -> Result<()> {
    let (Some(model_path), Some(file)) = (args.first(), args.get(1)) else {
        bail!("ludwie-tune check MODEL.cact ADAPTERS.safetensors [REQUEST...]")
    };
    let given: Vec<&str> = args[2..].iter().map(String::as_str).collect();
    let queries = if given.is_empty() { vec!["undo", "make it faster", "mute the drums"] } else { given };
    let bytes = std::fs::read(file)?;
    let adapters = ludwie_intent::needle::Adapters::from_safetensors(bytes.clone()).map_err(|e| anyhow!(e))?;
    let depth = adapters.depth;
    let (model, tok) = load(model_path, depth, &[])?;
    let lora = Lora::from_exported(&adapters, DType::F32, model.device())?;
    let mut needle =
        ludwie_intent::needle::Needle::from_bytes(std::fs::read(model_path)?, depth).map_err(|e| anyhow!(e))?;
    needle.adapt(adapters).map_err(|e| anyhow!(e))?;
    let prefix = data::prefix_ids(&tok);
    let pre = model.prefix(&prefix)?;
    for query in queries {
        let mut ids = vec![data::BOS];
        ids.extend(tok.encode(&build_prompt(query, TOOLS, None)));
        let suffix = ids[prefix.len()..].to_vec();
        let bt = model.batch(std::slice::from_ref(&suffix), pre.len, Some(&pre), None, None)?;
        let x = model.forward(&bt, Some(&pre), Some(&lora))?;
        let last = x.narrow(0, suffix.len() - 1, 1)?;
        let want: Vec<f32> = model.logits(&last, None)?.flatten_all()?.to_vec1()?;
        let got = needle.logits_after(query, TOOLS);
        let worst = got.iter().zip(&want).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        let top = |v: &[f32]| v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(i, _)| i);
        println!("{query:?}: the most a logit differs is {worst:.3e}; top tokens {} and {}", top(&want), top(&got));
        let asked = &suffix;
        let theirs = tok.decode(&train::generate(&model, &pre, Some(&lora), asked, 80)?);
        let fresh = {
            let mut n =
                ludwie_intent::needle::Needle::from_bytes(std::fs::read(model_path)?, depth).map_err(|e| anyhow!(e))?;
            n.adapt(ludwie_intent::needle::Adapters::from_safetensors(bytes.clone()).map_err(|e| anyhow!(e))?)
                .map_err(|e| anyhow!(e))?;
            n.complete(query, TOOLS, 80)
        };
        let after = needle.complete(query, TOOLS, 80);
        println!("  trainer: {theirs:?}\n  fresh:   {fresh:?}\n  after:   {after:?}");
    }
    Ok(())
}

/// The lessons read with the adapters in a file, as `train` splits them (every tenth held out), by teacher forcing: how
/// many greedy decoding writes word for word, and for the others where the first wrong token falls (the reasoning, the
/// tool, an argument), with the first of them in full. `--all` reads the taught lessons too.
fn score(args: &[String]) -> Result<()> {
    let (Some(model_path), Some(file)) = (args.first(), args.get(1)) else {
        bail!("ludwie-tune score MODEL.cact ADAPTERS.safetensors [--each 16] [--seed 7] [--all]")
    };
    let each: usize = flag(args, "--each", 16)?;
    let seed: u64 = flag(args, "--seed", 7)?;
    let adapters = ludwie_intent::needle::Adapters::from_safetensors(std::fs::read(file)?).map_err(|e| anyhow!(e))?;
    let (model, tok) = load(model_path, adapters.depth, args)?;
    let lora = Lora::from_exported(&adapters, DType::F32, model.device())?;
    let prefix = data::prefix_ids(&tok);
    let pre = model.prefix(&prefix)?;
    let all = lessons(seed, each);
    let everything = args.iter().any(|a| a == "--all");
    for (part, held) in [("held-out", true), ("taught", false)] {
        if !held && !everything {
            continue;
        }
        let picked: Vec<&ludwie_intent::teach::Lesson> =
            all.iter().enumerate().filter(|(i, _)| held_out(*i) == held).map(|(_, l)| l).collect();
        let exs = picked.par_iter().map(|l| data::example(&tok, l, &prefix)).collect::<Result<Vec<Ex>>>()?;
        let (loss, left) = evaluate(&model, &pre, Some(&lora), &exs)?;
        let mut kinds: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        let mut shown = 0;
        for ((lesson, ex), at) in picked.iter().zip(&exs).zip(&left) {
            let Some((i, got)) = *at else { continue };
            let first = ex.mask.iter().position(|&m| m > 0.0).unwrap_or(ex.suffix.len());
            let before = tok.decode(&ex.suffix[first..first + i]);
            let want = ex.suffix.get(first + i).copied().unwrap_or(data::EOS);
            let tool = lesson.answers.first().map_or("nothing", |c| c.name.as_str());
            let kind = if !before.contains("</think>") {
                "reasoning".to_string()
            } else if before.rfind("\"name\":\"").is_some_and(|n| before.rfind("\"arguments\"").is_none_or(|a| a < n)) {
                "tool".to_string()
            } else if before.ends_with("{\"") || before.ends_with(",\"") {
                "which argument".to_string()
            } else if let Some(key) = before.rsplit("\":").nth(1).and_then(|k| k.rsplit('"').next()) {
                format!("argument {key}")
            } else {
                "after the call".to_string()
            };
            *kinds.entry(format!("{kind} ({tool})")).or_default() += 1;
            if shown < 60 {
                shown += 1;
                let tail: String = before.chars().rev().take(70).collect::<Vec<_>>().into_iter().rev().collect();
                println!(
                    "  {:?}: ...{tail:?} wants {:?}, writes {:?}",
                    lesson.query,
                    tok.decode(&[want]),
                    tok.decode(&[got])
                );
            }
        }
        let read = left.iter().filter(|l| l.is_none()).count();
        println!(
            "{part}: {read} of {} lessons read word for word, loss {loss:.4}; where the others go wrong:",
            exs.len()
        );
        let mut kinds: Vec<(String, usize)> = kinds.into_iter().collect();
        kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
        for (kind, n) in kinds {
            println!("  {n:>4} {kind}");
        }
    }
    Ok(())
}

/// `ludwie-tune sure MODEL.cact ADAPTERS.safetensors OUT.txt [--each 16] [--seed 7] [--margin 1.0] [--micro 4]
/// [--threads 8] [--device cuda]`: the lessons `train` teaches that the model with the adapters may read otherwise than
/// taught, so that `pairs --only` reads only those with the palette's engine. A lesson is sure when, read by teacher
/// forcing on the trainer's model (which `parity` and `check` hold to the engine's logits), the model puts each of its
/// tokens first by at least `--margin`, and the engine's rules let its completion through (`Needle::lets_through`): as
/// the rules only push tokens down, greedy decoding then writes it word for word, and its calls are the lesson's. OUT
/// gets every other lesson, a line each: its place among the taught lessons, as `pairs` counts them. The margins come
/// first, on the GPU, `--micro` lessons a graph, and are kept beside OUT (`OUT.margins`, a line each); the rules then
/// read only the lessons the margins left sure, the others going to the engine whatever the rules say.
fn sure(args: &[String]) -> Result<()> {
    let (Some(model_path), Some(adapters_path), Some(out)) = (args.first(), args.get(1), args.get(2)) else {
        bail!(
            "ludwie-tune sure MODEL.cact ADAPTERS.safetensors OUT.txt [--each 16] [--seed 7] [--margin 1.0] \
             [--micro 4] [--threads 8] [--device cuda]"
        )
    };
    let (each, seed): (usize, u64) = (flag(args, "--each", 16)?, flag(args, "--seed", 7)?);
    let margin: f32 = flag(args, "--margin", 1.0)?;
    let threads: usize = flag(args, "--threads", 8)?;
    train::set_micro(flag(args, "--micro", 4)?);
    let adapters = ludwie_intent::needle::Adapters::from_safetensors(
        std::fs::read(adapters_path).with_context(|| format!("reading {adapters_path}"))?,
    )
    .map_err(|e| anyhow!(e))?;
    let depth = adapters.depth;
    let (model, tok) = load(model_path, depth, args)?;
    let lora = Lora::from_exported(&adapters, DType::F32, model.device())?;
    let needle =
        ludwie_intent::needle::Needle::from_bytes(std::fs::read(model_path)?, depth).map_err(|e| anyhow!(e))?;
    let prefix = data::prefix_ids(&tok);
    let pre = model.prefix(&prefix)?;
    let taught: Vec<ludwie_intent::teach::Lesson> =
        lessons(seed, each).into_iter().enumerate().filter(|(i, _)| !held_out(*i)).map(|(_, l)| l).collect();
    let started = Instant::now();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads.max(1)).build()?;
    let exs =
        pool.install(|| taught.par_iter().map(|l| data::example(&tok, l, &prefix)).collect::<Result<Vec<Ex>>>())?;
    let leads = train::margins(&model, &pre, Some(&lora), &exs)?;
    let kept = format!("{out}.margins");
    std::fs::write(&kept, leads.iter().map(|m| format!("{m}\n")).collect::<String>())
        .with_context(|| format!("writing {kept}"))?;
    eprintln!(
        "margins of {} lessons on the GPU in {:.1?}, kept in {kept}; the rules next",
        leads.len(),
        started.elapsed()
    );
    // the rules for the lessons the margins left sure; any other goes to the engine whatever the rules say
    let through: Vec<bool> = pool.install(|| {
        taught
            .par_iter()
            .zip(leads.par_iter())
            .map(|(l, &lead)| {
                lead >= margin && needle.lets_through(&l.query, TOOLS, &needle.tokens(&l.rendered().1), 120)
            })
            .collect()
    });
    let (mut behind, mut close, mut stopped, mut others) = (0, 0, 0, Vec::new());
    for (place, (&lead, &ok)) in leads.iter().zip(&through).enumerate() {
        if lead.is_nan() || lead < 0.0 {
            behind += 1;
        } else if lead < margin {
            close += 1;
        } else if !ok {
            stopped += 1;
        } else {
            continue;
        }
        others.push(place);
    }
    std::fs::write(out, others.iter().map(|p| format!("{p}\n")).collect::<String>())
        .with_context(|| format!("writing {out}"))?;
    println!(
        "{} of {} lessons sure (each token first by at least {margin}, and the rules let the completion through); {} to \
         read into {out}: {behind} with another token first, {close} by less than the margin, {stopped} the rules stop \
         ({:.1?})",
        taught.len() - others.len(),
        taught.len(),
        others.len(),
        started.elapsed()
    );
    Ok(())
}

/// `ludwie-tune pairs MODEL.cact ADAPTERS.safetensors OUT.jsonl [--each 16] [--seed 7] [--most N] [--only FILE]
/// [--threads 8]`: Needle's own wrong calls on the lessons `train` teaches (none it holds out), as pairs for `dpo`: each
/// lesson's request read by the model with the adapters as the palette reads it (`Needle::complete`, the call held to
/// the tools by the grammar); where its calls are not the lesson's, a line of JSON with the lesson's `prompt`, its
/// completion as `chosen`, the model's as `rejected`, ended as the lesson's is, and the lesson's place among the taught
/// ones as `lesson`: at most `--most` lessons, spread evenly over them, and of those only the places `--only` lists, a
/// line each (`sure` lists the lessons the model does not surely read as taught).
fn pairs(args: &[String]) -> Result<()> {
    let (Some(model_path), Some(adapters_path), Some(out)) = (args.first(), args.get(1), args.get(2)) else {
        bail!(
            "ludwie-tune pairs MODEL.cact ADAPTERS.safetensors OUT.jsonl [--each 16] [--seed 7] [--most N] \
             [--only FILE] [--threads 8]"
        )
    };
    let (each, seed): (usize, u64) = (flag(args, "--each", 16)?, flag(args, "--seed", 7)?);
    let most: usize = flag(args, "--most", usize::MAX)?;
    let threads: usize = flag(args, "--threads", 8)?;
    let only: Option<std::collections::BTreeSet<usize>> = match args.iter().position(|a| a == "--only") {
        Some(i) => {
            let path = args.get(i + 1).ok_or_else(|| anyhow!("--only wants a file"))?;
            let text = std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?;
            let places = text.lines().filter(|l| !l.trim().is_empty()).map(|l| l.trim().parse::<usize>());
            Some(places.collect::<Result<_, _>>().with_context(|| format!("{path}: a line that is no place"))?)
        }
        None => None,
    };
    let model = std::fs::read(model_path).with_context(|| format!("reading {model_path}"))?;
    let adapters = std::fs::read(adapters_path).with_context(|| format!("reading {adapters_path}"))?;
    let depth = ludwie_intent::needle::Adapters::from_safetensors(adapters.clone()).map_err(|e| anyhow!(e))?.depth;
    let taught: Vec<ludwie_intent::teach::Lesson> =
        lessons(seed, each).into_iter().enumerate().filter(|(i, _)| !held_out(*i)).map(|(_, l)| l).collect();
    let stride = taught.len().div_ceil(most.max(1)).max(1);
    let picked: Vec<(usize, &ludwie_intent::teach::Lesson)> = taught
        .iter()
        .enumerate()
        .step_by(stride)
        .filter(|(i, _)| only.as_ref().is_none_or(|o| o.contains(i)))
        .collect();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads.max(1)).build()?;
    let started = Instant::now();
    // each thread its own reader, made once; a reader that cannot be made stops it, rather than reading nothing wrong
    let lines: Vec<Option<String>> = pool.install(|| {
        picked
            .par_iter()
            .map_init(
                || -> Result<ludwie_intent::needle::Needle, String> {
                    let mut n = ludwie_intent::needle::Needle::from_bytes(model.clone(), depth)?;
                    n.adapt(ludwie_intent::needle::Adapters::from_safetensors(adapters.clone())?)?;
                    Ok(n)
                },
                |reader, (place, lesson)| -> Result<Option<String>> {
                    let n = reader.as_mut().map_err(|e| anyhow!("the reader: {e}"))?;
                    let (prompt, target) = lesson.rendered();
                    let written = n.complete(&lesson.query, TOOLS, 120);
                    Ok((calls_of(&written) != calls_of(&target)).then(|| {
                        let rejected = format!("{written}<|im_end|>");
                        serde_json::json!({"prompt": prompt, "chosen": target, "rejected": rejected, "lesson": place})
                            .to_string()
                    }))
                },
            )
            .collect::<Result<Vec<_>>>()
    })?;
    let wrong: Vec<String> = lines.into_iter().flatten().collect();
    std::fs::write(out, wrong.iter().map(|l| format!("{l}\n")).collect::<String>())
        .with_context(|| format!("writing {out}"))?;
    eprintln!(
        "{} of {} lessons read otherwise than taught: {} pairs into {out} ({:.1?})",
        wrong.len(),
        picked.len(),
        wrong.len(),
        started.elapsed()
    );
    Ok(())
}

/// the calls in a completion, as JSON with arguments given as null left out (as `teach::read` takes them); none when
/// it holds no call
fn calls_of(text: &str) -> Option<serde_json::Value> {
    let payload = needle_infer::v3_engine::extract_tool_call(text)?;
    let mut calls: serde_json::Value = serde_json::from_str(&payload).ok()?;
    if let Some(list) = calls.as_array_mut() {
        for c in list {
            if let Some(args) = c.get_mut("arguments").and_then(|a| a.as_object_mut()) {
                args.retain(|_, v| !v.is_null());
            }
        }
    }
    Some(calls)
}

/// `ludwie-tune dpo MODEL.cact OUT.safetensors --from START.safetensors --pairs PAIRS.jsonl [--depth 20]
/// [--beta 0.1] [--sft 0.2] [--epochs 2] [--lr 5e-6] [--seed 7] [--device cuda]`: preference teaching (DPO, Rafailov
/// et al. 2023) on the pairs `pairs` wrote. The adapters start as `--from`'s and are taught so that each pair's chosen
/// completion grows likelier against its rejected one, measured against the starting adapters, frozen (their
/// log-likelihoods of both, taken once before teaching); `--sft` of the chosen completion's own loss (per token) sits
/// beside it so that what the adapters knew stays. The adapters are written after each epoch.
fn dpo(args: &[String]) -> Result<()> {
    let (Some(model_path), Some(out)) = (args.first(), args.get(1)) else {
        bail!(
            "ludwie-tune dpo MODEL.cact OUT.safetensors --from START.safetensors --pairs PAIRS.jsonl [--depth 20] \
             [--beta 0.1] [--sft 0.2] [--epochs 2] [--lr 5e-6] [--seed 7] [--device cuda]"
        )
    };
    let path_of = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let (Some(from), Some(pairs_path)) = (path_of("--from"), path_of("--pairs")) else {
        bail!("dpo needs --from START.safetensors and --pairs PAIRS.jsonl")
    };
    let depth: usize = flag(args, "--depth", 20)?;
    let (beta, sft): (f64, f64) = (flag(args, "--beta", 0.1)?, flag(args, "--sft", 0.2)?);
    let epochs: usize = flag(args, "--epochs", 2)?;
    let peak: f64 = flag(args, "--lr", 5e-6)?;
    let seed: u64 = flag(args, "--seed", 7)?;
    let started = Instant::now();
    let (model, tok) = load(model_path, depth, args)?;
    let prefix = data::prefix_ids(&tok);
    let pre = model.prefix(&prefix)?.detached();
    let text = std::fs::read_to_string(&pairs_path).with_context(|| format!("reading {pairs_path}"))?;
    let rows: Vec<(String, String, String)> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: serde_json::Value = serde_json::from_str(l).with_context(|| format!("{pairs_path}: {l}"))?;
            match (v["prompt"].as_str(), v["chosen"].as_str(), v["rejected"].as_str()) {
                (Some(p), Some(c), Some(r)) => Ok((p.to_string(), c.to_string(), r.to_string())),
                _ => bail!("{pairs_path}: a line without a prompt, a chosen and a rejected completion"),
            }
        })
        .collect::<Result<_>>()?;
    let mut pairs: Vec<(Ex, Ex)> = rows
        .par_iter()
        .map(|(p, c, r)| Ok((data::example_text(&tok, p, c, &prefix)?, data::example_text(&tok, p, r, &prefix)?)))
        .collect::<Result<_>>()?;
    let adapters = ludwie_intent::needle::Adapters::from_safetensors(std::fs::read(&from)?).map_err(|e| anyhow!(e))?;
    ensure!(adapters.depth == depth, "--from {from}: taught at depth {}, not {depth}", adapters.depth);
    let lora = Lora::from_exported(&adapters, DType::F32, model.device())?;
    // the starting adapters' log-likelihoods of both completions of every pair, the reference DPO measures against
    let reference: Vec<(f64, f64)> = pairs
        .iter()
        .map(|(c, r)| {
            Ok((train::log_likelihood(&model, &pre, &lora, c)?, train::log_likelihood(&model, &pre, &lora, r)?))
        })
        .collect::<Result<_>>()?;
    let mut paired: Vec<train::Pair> = pairs.drain(..).zip(reference).collect();
    let vars = lora.vars();
    let mut opt = Adam::new(&vars, 0.0)?;
    let total = paired.len().div_ceil(BATCH) * epochs;
    eprintln!(
        "dpo: {} pairs from {pairs_path}, beta {beta}, sft {sft}, {total} steps from {from}; ready in {:.1?}",
        paired.len(),
        started.elapsed()
    );
    let mut rng = Rng(seed ^ 0xd90);
    let (mut step, t0) = (0usize, Instant::now());
    let tools = ludwie_intent::needle::fingerprint(TOOLS);
    for epoch in 1..=epochs {
        for i in (1..paired.len()).rev() {
            paired.swap(i, rng.below(i + 1));
        }
        let (mut running, mut right, mut seen) = (0.0, 0usize, 0usize);
        for batch in paired.chunks(BATCH) {
            let (l, won, mut g) = train::dpo_grads(&model, &pre, &lora, &vars, batch, beta, sft)?;
            let norm = clip(&mut g, 1.0)?;
            let lr = rate(step, total, peak);
            opt.step(&vars, &g, lr)?;
            model.refresh()?;
            step += 1;
            running += l * batch.len() as f64;
            right += won;
            seen += batch.len();
            if step.is_multiple_of(20) || seen == paired.len() {
                let per = t0.elapsed() / step as u32;
                eprintln!(
                    "dpo epoch {epoch} step {step}/{total}: loss {:.4}, chosen ahead in {:.1}% (grad norm {norm:.2}, lr {lr:.2e}); {per:.2?} a step, {:.0?} to go",
                    running / seen as f64,
                    100.0 * right as f64 / seen as f64,
                    per * (total - step) as u32
                );
            }
        }
        save(&lora, depth, &tools, Path::new(out))?;
        eprintln!("dpo epoch {epoch}: written to {out} ({:.1?} in all)", started.elapsed());
    }
    Ok(())
}

/// Adapters written in full precision, as ludwie-tune wrote them before, again in half.
fn halve(args: &[String]) -> Result<()> {
    let (Some(file), Some(out)) = (args.first(), args.get(1)) else {
        bail!("ludwie-tune halve IN.safetensors OUT.safetensors")
    };
    let adapters = ludwie_intent::needle::Adapters::from_safetensors(std::fs::read(file)?).map_err(|e| anyhow!(e))?;
    let lora = Lora::from_exported(&adapters, DType::F32, &Device::Cpu)?;
    save(&lora, adapters.depth, &adapters.tools, Path::new(out))
}

/// the commands that write or teach lessons, which must keep every evaluation round out of them
const TEACHES: [&str; 6] = ["train", "lessons", "slips", "pairs", "sure", "dpo"];

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(cmd) = args.first().filter(|c| TEACHES.contains(&c.as_str()))
        && ludwie_intent::rounds::dir().is_none()
    {
        bail!(
            "ludwie-tune {cmd} needs the evaluation rounds, so that no lesson is a request they measure: set \
             LUDWIE_ROUNDS to their folder (the private request-model repository's rounds/)"
        );
    }
    match args.first().map(String::as_str) {
        Some("train") => train(&args[1..]),
        Some("lessons") => export_lessons(&args[1..]),
        Some("slips") => export_slips(&args[1..]),
        Some("parity") => parity(&args[1..]),
        Some("check") => check(&args[1..]),
        Some("score") => score(&args[1..]),
        Some("halve") => halve(&args[1..]),
        Some("pairs") => pairs(&args[1..]),
        Some("sure") => sure(&args[1..]),
        Some("dpo") => dpo(&args[1..]),
        Some("quantize") => {
            let (Some(model), Some(checkpoint)) = (args.get(1), args.get(2)) else {
                bail!("ludwie-tune quantize MODEL.cact CHECKPOINT.safetensors (OUT.cact [--bits 4] | --check)")
            };
            let out = args.get(3).filter(|a| !a.starts_with("--")).map(String::as_str);
            quant::quantize(model, checkpoint, out, flag(&args[3..], "--bits", 4)?, args.iter().any(|a| a == "--check"))
        }
        _ => bail!(
            "ludwie-tune train MODEL.cact OUT.safetensors [...] | parity MODEL.cact [--depth 8] | check MODEL.cact \
             ADAPTERS.safetensors | halve IN.safetensors OUT.safetensors | quantize MODEL.cact CHECKPOINT.safetensors \
             (OUT.cact [--bits 4] | --check)"
        ),
    }
}
