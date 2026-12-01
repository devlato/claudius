//! Needle 3's weights at more bits. Cactus releases the half-precision checkpoint the shipped `needle3.cact` was
//! quantised from (`checkpoints/needle3.safetensors`, at the same revision), and the shipped container keeps most of
//! its weights at two bits. `quantize` encodes the two-bit records again from the checkpoint, at four bits, as
//! Cactus-Quants do (each row cut into groups, each group turned by a normalised Walsh–Hadamard matrix, its length kept
//! in half precision and its direction quantised against the container's Lloyd-Max codebook), and keeps every other
//! record, the header and the codebook as they are: the app, the trainer and the adapters read the result as they
//! read the shipped container.
//!
//! `--check` encodes each record at the width the shipped container has it at instead, and says how many of its codes
//! come out the same and how near its lengths are: the measure of reading the checkpoint as the container does.

use anyhow::{Context, Result, anyhow, ensure};
use needle_core::cq::codebook_slice;
use needle_core::hadamard::fwht_normalized;
use needle_infer::cact::{ALIGN, CactV3, DT_CQ, DT_FP16, DT_FP32, HEADER_BYTES_V3, REC_BYTES};
use needle_infer::safetensors::SafeTensors;
use needle_infer::v3::{V3Layout, config_from_geometry};
use rayon::prelude::*;

/// A record the checkpoint holds: its index in the container, the checkpoint's tensor, which of its layers (for the
/// tensors stacked by layer), and whether the checkpoint holds it as `[in, out]`, to be turned into the container's
/// `[out, in]`.
pub(crate) struct Source {
    pub(crate) record: usize,
    name: String,
    layer: Option<usize>,
    transposed: bool,
}

/// the container's two-bit records and where the checkpoint holds each
pub(crate) fn sources(cact: &CactV3) -> Result<Vec<Source>> {
    let cfg = config_from_geometry(&cact.geom).map_err(|e| anyhow!("{e:?}"))?;
    let layout = V3Layout::derive(&cfg, cact.records()).map_err(|e| anyhow!("{e:?}"))?;
    let mut out = Vec::new();
    let attn = "stack/layers/block/self_attn";
    for (l, layer) in layout.layers.iter().enumerate() {
        for (record, proj) in [
            (layer.q_proj, "q_proj"),
            (layer.k_proj, "k_proj"),
            (layer.v_proj, "v_proj"),
            (layer.gate_proj, "gate_proj"),
            (layer.out_proj, "out_proj"),
        ] {
            out.push(Source { record, name: format!("{attn}/{proj}/kernel"), layer: Some(l), transposed: true });
        }
    }
    for (s, site) in layout.engrams.iter().enumerate() {
        out.push(Source {
            record: site.tables,
            name: format!("engrams_{s}/embedding"),
            layer: None,
            transposed: false,
        });
        for (record, proj) in [(site.key_proj, "key_proj"), (site.value_proj, "value_proj")] {
            out.push(Source { record, name: format!("engrams_{s}/{proj}/kernel"), layer: None, transposed: true });
        }
    }
    Ok(out)
}

/// the record's weights from the checkpoint, row-major `[out, in]` as the container holds them
pub(crate) fn dense(st: &SafeTensors, src: &Source, out: usize, inp: usize) -> Result<Vec<f32>> {
    let all = st.get_f32(&src.name).with_context(|| format!("the checkpoint has no {}", src.name))?;
    let one = out * inp;
    let w = match src.layer {
        Some(l) => all.get(l * one..(l + 1) * one).with_context(|| format!("{} has no layer {l}", src.name))?,
        None => &all[..],
    };
    ensure!(w.len() == one, "{}: {} weights where the container has {out}×{inp}", src.name, w.len());
    Ok(if src.transposed {
        // `[in, out]` to `[out, in]`
        (0..one).map(|i| w[(i % inp) * out + i / inp]).collect()
    } else {
        w.to_vec()
    })
}

/// the level of `levels` (sorted, as the codebook holds them) nearest `x`
pub(crate) fn nearest(levels: &[f32], x: f32) -> usize {
    let mut best = 0;
    for (i, l) in levels.iter().enumerate() {
        if (l - x).abs() < (levels[best] - x).abs() {
            best = i;
        }
    }
    best
}

/// `w` (`[out, in]`) as a Cactus-Quants blob at `bits`: each row's packed codes, then every group's length in half
/// precision
fn encode(w: &[f32], out: usize, inp: usize, group: usize, bits: u8, levels: &[f32]) -> Vec<u8> {
    let width = usize::from(bits);
    let in_padded = inp.div_ceil(group) * group;
    let groups = in_padded / group;
    let row_bytes = in_padded * width / 8;
    let rows: Vec<(Vec<u8>, Vec<u8>)> = (0..out)
        .into_par_iter()
        .map(|o| {
            let row = &w[o * inp..(o + 1) * inp];
            let (mut packed, mut norms) = (vec![0u8; row_bytes], Vec::with_capacity(groups * 2));
            let mut buf = vec![0f32; group];
            for g in 0..groups {
                buf.fill(0.0);
                let (start, end) = (g * group, ((g + 1) * group).min(inp));
                buf[..end - start].copy_from_slice(&row[start..end]);
                fwht_normalized(&mut buf);
                let norm = buf.iter().map(|x| x * x).sum::<f32>().sqrt();
                norms.extend_from_slice(&half::f16::from_f32(norm).to_bits().to_le_bytes());
                let inv = if norm > 0.0 { norm.recip() } else { 0.0 };
                for (k, x) in buf.iter().enumerate() {
                    let at = (g * group + k) * width;
                    packed[at / 8] |= (nearest(levels, x * inv) as u8) << (at % 8);
                }
            }
            (packed, norms)
        })
        .collect();
    let mut blob = Vec::with_capacity(out * (row_bytes + groups * 2));
    for (packed, _) in &rows {
        blob.extend_from_slice(packed);
    }
    for (_, norms) in &rows {
        blob.extend_from_slice(norms);
    }
    blob
}

/// how many codes of `ours` the shipped blob has the same, of how many, and the mean ratio of our lengths to its
fn compare(ours: &[u8], shipped: &[u8], out: usize, in_padded: usize, bits: u8, group: usize) -> (usize, usize, f64) {
    let width = usize::from(bits);
    let n_packed = out * in_padded * width / 8;
    let mask = (1u8 << width) - 1;
    let (mut same, mut all) = (0, 0);
    for (a, b) in ours[..n_packed].iter().zip(&shipped[..n_packed]) {
        for k in 0..8 / width {
            same += usize::from((a >> (k * width)) & mask == (b >> (k * width)) & mask);
            all += 1;
        }
    }
    let half = |c: &[u8]| f64::from(half::f16::from_bits(u16::from_le_bytes([c[0], c[1]])).to_f32());
    let n_norms = out * in_padded / group;
    let (mut ratio, mut counted) = (0.0, 0usize);
    for (a, b) in ours[n_packed..].chunks_exact(2).zip(shipped[n_packed..].chunks_exact(2)).take(n_norms) {
        let (a, b) = (half(a), half(b));
        if b > 0.0 {
            ratio += a / b;
            counted += 1;
        }
    }
    (same, all, if counted > 0 { ratio / counted as f64 } else { 1.0 })
}

/// `ludwie-tune quantize MODEL.cact CHECKPOINT.safetensors OUT.cact [--bits 4]`, or `--check` to compare
pub fn quantize(cact_file: &str, checkpoint: &str, out_file: Option<&str>, bits: u8, check: bool) -> Result<()> {
    ensure!(bits == 2 || bits == 4, "--bits: 2 or 4");
    let raw = std::fs::read(cact_file).with_context(|| format!("reading {cact_file}"))?;
    let cact = CactV3::from_bytes(raw.clone()).map_err(|e| anyhow!("{cact_file}: {e:?}"))?;
    let st = SafeTensors::load(checkpoint).with_context(|| format!("reading {checkpoint}"))?;
    let records = cact.records().to_vec();
    // each record's bytes as the container holds them (the reader checks they lie inside the file)
    let shipped = |i: usize| &raw[records[i].offset as usize..(records[i].offset + records[i].nbytes) as usize];
    let mut blobs: Vec<Vec<u8>> = (0..records.len()).map(|i| shipped(i).to_vec()).collect();
    let mut widths: Vec<u8> = records.iter().map(|r| r.bits).collect();
    let (mut same, mut all, mut ratios) = (0usize, 0usize, Vec::new());
    for src in sources(&cact)? {
        let r = records[src.record];
        ensure!(r.dtype == DT_CQ && r.ndim == 2, "record {} is not a quantised matrix", src.record);
        let (out, inp) = (r.shape[0], r.shape[1]);
        let w = dense(&st, &src, out, inp)?;
        let at = if check { r.bits } else { bits };
        let levels = codebook_slice(&cact.codebook, at).map_err(|e| anyhow!("{e:?}"))?;
        let blob = encode(&w, out, inp, r.group, at, levels);
        if check {
            let shipped = shipped(src.record);
            ensure!(
                blob.len() == shipped.len(),
                "{}: {} bytes where the container has {}",
                src.name,
                blob.len(),
                shipped.len()
            );
            let (s, a, ratio) = compare(&blob, shipped, out, inp.div_ceil(r.group) * r.group, at, r.group);
            same += s;
            all += a;
            ratios.push(ratio);
            if s * 100 < a * 99 {
                eprintln!(
                    "{} {:?}: {s} of {a} codes the same, lengths {ratio:.4} of the container's",
                    src.name, src.layer
                );
            }
        } else if r.bits < bits {
            blobs[src.record] = blob;
            widths[src.record] = bits;
        }
    }
    if check {
        let mean = ratios.iter().sum::<f64>() / ratios.len().max(1) as f64;
        eprintln!(
            "{} records: {same} of {all} codes the same ({:.3}%), lengths {mean:.4} of the container's on average",
            ratios.len(),
            100.0 * same as f64 / all.max(1) as f64
        );
        return Ok(());
    }
    let out_file = out_file.context("ludwie-tune quantize MODEL.cact CHECKPOINT.safetensors OUT.cact")?;
    let file = container(&raw, &cact, &blobs, &widths)?;
    std::fs::write(out_file, &file).with_context(|| format!("writing {out_file}"))?;
    let moved = widths.iter().zip(&records).filter(|(w, r)| **w != r.bits).count();
    eprintln!("{out_file}: {moved} records at {bits} bits, {} bytes", file.len());
    Ok(())
}

/// A container like `raw` (`cact`) with each record's bytes and width as given, read back as the app reads it: the
/// header and the codebook as they are, the directory with each record's new place, size and width, and the records
/// each at the next multiple of ALIGN, as the container lays them out.
fn container(raw: &[u8], cact: &CactV3, blobs: &[Vec<u8>], widths: &[u8]) -> Result<Vec<u8>> {
    let records = cact.records();
    let dir_start = HEADER_BYTES_V3 + cact.geom.codebook_len * 4;
    let align = |n: usize| n.div_ceil(ALIGN) * ALIGN;
    let mut at = align(dir_start + records.len() * REC_BYTES);
    let mut file = raw[..dir_start + records.len() * REC_BYTES].to_vec();
    let mut offsets = Vec::with_capacity(records.len());
    for b in blobs {
        offsets.push(at);
        at = align(at + b.len());
    }
    for (i, b) in blobs.iter().enumerate() {
        let rec = &mut file[dir_start + i * REC_BYTES..dir_start + (i + 1) * REC_BYTES];
        rec[20..28].copy_from_slice(&(offsets[i] as u64).to_le_bytes());
        rec[28..36].copy_from_slice(&(b.len() as u64).to_le_bytes());
        rec[40..44].copy_from_slice(&u32::from(widths[i]).to_le_bytes());
    }
    for (i, b) in blobs.iter().enumerate() {
        file.resize(offsets[i], 0);
        file.extend_from_slice(b);
    }
    // read back as the app reads it
    let back = CactV3::from_bytes(file.clone()).map_err(|e| anyhow!("the container written does not read: {e:?}"))?;
    needle_infer::v3::model_from_cact(&back).map_err(|e| anyhow!("the model written does not load: {e:?}"))?;
    Ok(file)
}

/// The container at `template` with the records a model taught in full holds (`Model::full_records`): a projection
/// encoded at its record's width as Cactus-Quants do, the very codes the fake quantization taught it with; a float
/// record in its own precision. Every other record, the header and the codebook stay as they are, so the file is the
/// size of the one it came from.
pub fn write_full(template: &str, taught: &[(usize, Vec<f32>)], out: &std::path::Path) -> Result<()> {
    let raw = std::fs::read(template).with_context(|| format!("reading {template}"))?;
    let cact = CactV3::from_bytes(raw.clone()).map_err(|e| anyhow!("{template}: {e:?}"))?;
    let records = cact.records().to_vec();
    let mut blobs: Vec<Vec<u8>> =
        records.iter().map(|r| raw[r.offset as usize..(r.offset + r.nbytes) as usize].to_vec()).collect();
    let widths: Vec<u8> = records.iter().map(|r| r.bits).collect();
    for (i, values) in taught {
        let r = records.get(*i).with_context(|| format!("no record {i}"))?;
        let blob = match r.dtype {
            DT_CQ => {
                ensure!(r.ndim == 2 && values.len() == r.shape[0] * r.shape[1], "record {i}: {} values", values.len());
                let levels = codebook_slice(&cact.codebook, r.bits).map_err(|e| anyhow!("{e:?}"))?;
                encode(values, r.shape[0], r.shape[1], r.group, r.bits, levels)
            }
            DT_FP16 => values.iter().flat_map(|&x| half::f16::from_f32(x).to_le_bytes()).collect(),
            DT_FP32 => values.iter().flat_map(|&x| x.to_le_bytes()).collect(),
            d => anyhow::bail!("record {i} is of type {d}, which a model taught in full does not write"),
        };
        ensure!(
            blob.len() == blobs[*i].len(),
            "record {i}: {} bytes where the container has {}",
            blob.len(),
            blobs[*i].len()
        );
        blobs[*i] = blob;
    }
    let file = container(&raw, &cact, &blobs, &widths)?;
    let tmp = out.with_extension("part");
    std::fs::write(&tmp, &file).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, out)?;
    Ok(())
}
