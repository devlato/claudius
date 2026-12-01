//! A training step, the optimiser, the learning rate's schedule and greedy decoding over the candle model.

use anyhow::Result;
use candle_core::{DType, Tensor, Var};
use rayon::prelude::*;

use crate::data::{EOS, IM_END};
use crate::model::{Lora, Model, Prefix};

/// One example as the trainer sees it: the tokens after the tools prefix, and which of them carry the loss.
#[derive(Clone)]
pub struct Ex {
    pub suffix: Vec<u32>,
    pub mask: Vec<f32>,
}

impl Ex {
    pub fn ntarget(&self) -> usize {
        (1..self.suffix.len()).filter(|&i| self.mask[i] > 0.0).count()
    }
}

/// a one-element tensor's value, read on the CPU: a GPU holds no f64
fn scalar(t: &Tensor) -> Result<f64> {
    Ok(t.to_device(&candle_core::Device::Cpu)?.to_dtype(DType::F64)?.to_scalar::<f64>()?)
}

/// A variable's gradient, detached: candle leaves a leaf's accumulated gradient attached to the forward graph, so
/// keeping it (in a sum, in the optimiser's moments) would keep every example's activations alive.
fn grad_of(grads: &candle_core::backprop::GradStore, v: &Var) -> Result<Tensor> {
    Ok(grads.get(v.as_tensor()).ok_or_else(|| anyhow::anyhow!("a LoRA matrix got no gradient"))?.detach())
}

/// how many examples' graphs the parallel step keeps alive at once (work stealing would otherwise keep all of them)
const CHUNK: usize = 8;

/// how many examples a GPU runs as one graph: every layer keeps its attention scores over the tools for the backward
/// pass, about 30 MB an example a copy and five copies a layer, so a batch of 16 in one graph wants some 14 GB, more
/// than a 32 GB Mac spares, and pages; four at a time want a quarter, their gradients summed to the batch's. A GPU with
/// room runs more (`set_micro`: the whole batch of 16 on a 48 GB L40S), and the sum is the same.
static MICRO: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(4);

/// how many examples a GPU runs as one graph from now on (`MICRO`), at least one
pub fn set_micro(n: usize) {
    MICRO.store(n.max(1), std::sync::atomic::Ordering::Relaxed);
}

fn micro() -> usize {
    MICRO.load(std::sync::atomic::Ordering::Relaxed)
}

/// The most tokens a graph holds when every weight is taught (`--micro-tokens`): the lessons of a part, padded to its
/// longest, at most this many, so that a batch of long lessons runs a few at a time rather than running out of the
/// GPU's memory, as eight of the longest did on a 48 GB L40S
static MICRO_TOKENS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1024);

/// how many tokens a graph holds at most from now on (`MICRO_TOKENS`)
pub fn set_micro_tokens(n: usize) {
    MICRO_TOKENS.store(n.max(1), std::sync::atomic::Ordering::Relaxed);
}

/// `exs` cut into parts of at most `micro()` lessons whose padded tokens (the longest's length times how many) stay
/// within `MICRO_TOKENS`, in order; a lesson longer than that goes alone
fn parts(exs: &[Ex]) -> Vec<&[Ex]> {
    let budget = MICRO_TOKENS.load(std::sync::atomic::Ordering::Relaxed);
    let (mut out, mut start, mut longest) = (Vec::new(), 0, 0);
    for (i, e) in exs.iter().enumerate() {
        let longer = longest.max(e.suffix.len());
        let n = i - start + 1;
        if i > start && (n > micro() || longer * n > budget) {
            out.push(&exs[start..i]);
            start = i;
            longest = e.suffix.len();
        } else {
            longest = longer;
        }
    }
    if start < exs.len() {
        out.push(&exs[start..]);
    }
    out
}

/// The batch's mean cross-entropy over its loss tokens (weighed by `focus`, as `Model::loss_sum` says) and its gradient, one graph per example on the thread pool,
/// the per-example gradients summed: candle's CPU elementwise ops are single-threaded, and running the examples side
/// by side is what uses the cores.
///
/// `vars` are what the gradient is taken for: the adapters' matrices (`Lora::vars`), or every weight taught
/// (`Model::full_vars`, with no adapters and the tools prefix made anew by the step's weights, in the graph).
pub fn grads(
    model: &Model,
    pre: &Prefix,
    lora: Option<&Lora>,
    vars: &[Var],
    exs: &[Ex],
    focus: f64,
) -> Result<(f64, Vec<Tensor>)> {
    let total = exs.iter().map(Ex::ntarget).sum::<usize>() as f64;
    if !model.on_cpu() {
        // on a GPU, `MICRO` runs at a time as one graph, padded to the longest: the padding comes after each run's
        // last token, which no earlier position attends to, and carries no loss; each graph is gone before the next
        let (mut loss, mut sum): (f64, Vec<Tensor>) = (0.0, Vec::new());
        for part in exs.chunks(micro()) {
            let bt = batched(model, pre, part)?;
            let x = model.forward(&bt, Some(pre), lora)?;
            let l = model.loss_sum(&x, &bt, focus)?.affine(1.0 / total, 0.0)?;
            let grads = l.backward()?;
            let g = vars.iter().map(|v| grad_of(&grads, v)).collect::<Result<Vec<_>>>()?;
            loss += scalar(&l)?;
            sum = if sum.is_empty() {
                g
            } else {
                sum.iter().zip(&g).map(|(a, b)| a.add(b)).collect::<candle_core::Result<_>>()?
            };
        }
        return Ok((loss, sum));
    }
    let mut loss = 0.0;
    let mut sum: Vec<Tensor> = Vec::new();
    for part in exs.chunks(CHUNK) {
        let parts = part
            .par_iter()
            .map(|e| -> Result<(f64, Vec<Tensor>)> {
                let bt = model.batch(
                    std::slice::from_ref(&e.suffix),
                    pre.len,
                    Some(pre),
                    Some(std::slice::from_ref(&e.mask)),
                    None,
                )?;
                let x = model.forward(&bt, Some(pre), lora)?;
                let loss = model.loss_sum(&x, &bt, focus)?.affine(1.0 / total, 0.0)?;
                let grads = loss.backward()?;
                let g = vars.iter().map(|v| grad_of(&grads, v)).collect::<Result<Vec<_>>>()?;
                Ok((scalar(&loss)?, g))
            })
            .collect::<Result<Vec<_>>>()?;
        for (l, g) in parts {
            loss += l;
            sum = if sum.is_empty() {
                g
            } else {
                sum.iter().zip(&g).map(|(a, b)| a.add(b)).collect::<candle_core::Result<_>>()?
            };
        }
    }
    Ok((loss, sum))
}

/// A preference pair: the chosen and the rejected completion, and the reference's log-likelihood of each.
pub type Pair = ((Ex, Ex), (f64, f64));

/// The log-likelihood `lora` gives `ex`'s loss tokens (the completion and its end), without a gradient.
pub fn log_likelihood(model: &Model, pre: &Prefix, lora: &Lora, ex: &Ex) -> Result<f64> {
    let bt = model.batch(
        std::slice::from_ref(&ex.suffix),
        pre.len,
        Some(pre),
        Some(std::slice::from_ref(&ex.mask)),
        None,
    )?;
    let x = model.forward(&bt, Some(pre), Some(lora))?;
    Ok(-scalar(&model.loss_sum(&x, &bt, 0.0)?)?)
}

/// `-log sigmoid(z)`, kept finite for any `z`: `relu(-z) + log(1 + exp(-|z|))`
fn softplus_neg(z: &Tensor) -> candle_core::Result<Tensor> {
    z.neg()?.relu()?.add(&z.abs()?.neg()?.exp()?.affine(1.0, 1.0)?.log()?)
}

/// A batch of preference pairs' mean DPO loss (Rafailov et al. 2023), how many of its pairs the adapters put the chosen
/// completion ahead in (against the reference), and the gradient: for each pair, `z = beta * ((lc - rc) - (lr - rr))`
/// with `lc`, `lr` the adapters' log-likelihoods of the chosen and the rejected completions and `rc`, `rr` the
/// reference's; its loss `-log sigmoid(z)`, plus `sft` times the chosen completion's own loss per token. One pair a graph
/// (its two completions in it), the pairs' gradients summed and divided by their number.
pub fn dpo_grads(
    model: &Model,
    pre: &Prefix,
    lora: &Lora,
    vars: &[Var],
    batch: &[Pair],
    beta: f64,
    sft: f64,
) -> Result<(f64, usize, Vec<Tensor>)> {
    let n = batch.len().max(1) as f64;
    let one = |ex: &Ex| -> Result<Tensor> {
        let bt = model.batch(
            std::slice::from_ref(&ex.suffix),
            pre.len,
            Some(pre),
            Some(std::slice::from_ref(&ex.mask)),
            None,
        )?;
        let x = model.forward(&bt, Some(pre), Some(lora))?;
        model.loss_sum(&x, &bt, 0.0)
    };
    let (mut loss, mut won, mut sum) = (0.0, 0usize, Vec::<Tensor>::new());
    for ((chosen, rejected), (rc, rr)) in batch {
        let (cc, cr) = (one(chosen)?, one(rejected)?);
        // z = beta * ((-cc - rc) - (-cr - rr)) = beta * (cr - cc) - beta * (rc - rr)
        let z = cr.sub(&cc)?.affine(beta, -beta * (rc - rr))?;
        let tokens = chosen.ntarget().max(1) as f64;
        let l = softplus_neg(&z)?.add(&cc.affine(sft / tokens, 0.0)?)?.affine(1.0 / n, 0.0)?;
        if scalar(&z)? > 0.0 {
            won += 1;
        }
        let grads = l.backward()?;
        let g = vars.iter().map(|v| grad_of(&grads, v)).collect::<Result<Vec<_>>>()?;
        loss += scalar(&l)?;
        sum = if sum.is_empty() {
            g
        } else {
            sum.iter().zip(&g).map(|(a, b)| a.add(b)).collect::<candle_core::Result<_>>()?
        };
    }
    Ok((loss, won, sum))
}

/// Every weight's gradient for `exs` when every weight is taught (`--full`), its mean cross-entropy beside it. The tools
/// prefix (`pre`, made by this step's weights, in the graph) is read by every part of the batch, so each part's backward
/// pass stops at its leaves (`Prefix::leaves`), whose gradients are summed over the batch and sent back through the
/// prefix's graph once (`Prefix::surrogate`): the same gradient as a backward pass through it for every part, in less
/// time and in far less memory, which a gradient kept for every tensor of the prefix's graph, for every part, takes.
pub fn grads_full(model: &Model, pre: &Prefix, vars: &[Var], exs: &[Ex], focus: f64) -> Result<(f64, Vec<Tensor>)> {
    let total = exs.iter().map(Ex::ntarget).sum::<usize>() as f64;
    let (leaf, leaves) = pre.leaves()?;
    let zero = |v: &Var| v.as_tensor().zeros_like();
    let got = |grads: &candle_core::backprop::GradStore, v: &Var| -> Result<Tensor> {
        Ok(match grads.get(v.as_tensor()) {
            Some(g) => g.detach(),
            None => zero(v)?,
        })
    };
    let add = |sum: Vec<Tensor>, g: Vec<Tensor>| -> Result<Vec<Tensor>> {
        Ok(if sum.is_empty() {
            g
        } else {
            sum.iter().zip(&g).map(|(a, b)| a.add(b)).collect::<candle_core::Result<_>>()?
        })
    };
    let (mut loss, mut sum, mut at_prefix) = (0.0, Vec::new(), Vec::new());
    for part in parts(exs) {
        let bt = batched(model, &leaf, part)?;
        let x = model.forward(&bt, Some(&leaf), None)?;
        let l = model.loss_sum(&x, &bt, focus)?.affine(1.0 / total, 0.0)?;
        let grads = l.backward()?;
        loss += scalar(&l)?;
        sum = add(sum, vars.iter().map(|v| got(&grads, v)).collect::<Result<Vec<_>>>()?)?;
        at_prefix = add(at_prefix, leaves.iter().map(|v| got(&grads, v)).collect::<Result<Vec<_>>>()?)?;
    }
    let grads = pre.surrogate(&at_prefix)?.backward()?;
    let sum = add(sum, vars.iter().map(|v| got(&grads, v)).collect::<Result<Vec<_>>>()?)?;
    Ok((loss, sum))
}

/// How the model reads `exs`, without gradients: their mean cross-entropy over their loss tokens, and for each, where
/// greedy decoding first leaves it (the place among its loss tokens and the token the model would write there), or
/// none when the most likely token is the lesson's at every place, so that greedy decoding writes it word for word.
/// each held-out lesson's first token the adapters get wrong, if any: where in its answer, and the token they gave
pub type Misses = Vec<Option<(usize, u32)>>;

/// The mean loss hides a coin flip at the one token that decides a call; this does not.
pub fn evaluate(model: &Model, pre: &Prefix, lora: Option<&Lora>, exs: &[Ex]) -> Result<(f64, Misses)> {
    let total = exs.iter().map(Ex::ntarget).sum::<usize>() as f64;
    if !model.on_cpu() {
        let (mut loss, mut left) = (0.0, Vec::with_capacity(exs.len()));
        // a graph without a backward pass still keeps every layer's scores until its output is read
        for part in exs.chunks(micro()) {
            let bt = batched(model, pre, part)?;
            let x = model.forward(&bt, Some(pre), lora)?.detach();
            loss += scalar(&model.loss_sum(&x, &bt, 0.0)?)?;
            let got: Vec<u32> = model.logits(&x, bt.rows.as_ref())?.argmax(1)?.to_vec1()?;
            let want: Vec<u32> =
                bt.targets.as_ref().ok_or_else(|| anyhow::anyhow!("a batch with targets"))?.to_vec1()?;
            // the batch's loss tokens are each run's in turn
            let mut at = 0;
            for e in part {
                let (g, w) = (&got[at..at + e.ntarget()], &want[at..at + e.ntarget()]);
                left.push(g.iter().zip(w).position(|(g, w)| g != w).map(|i| (i, g[i])));
                at += e.ntarget();
            }
        }
        return Ok((loss / total.max(1.0), left));
    }
    let parts = exs
        .par_iter()
        .map(|e| -> Result<(f64, Option<(usize, u32)>)> {
            let bt = model.batch(
                std::slice::from_ref(&e.suffix),
                pre.len,
                Some(pre),
                Some(std::slice::from_ref(&e.mask)),
                None,
            )?;
            let x = model.forward(&bt, Some(pre), lora)?.detach();
            let loss = scalar(&model.loss_sum(&x, &bt, 0.0)?)?;
            let logits = model.logits(&x, bt.rows.as_ref())?;
            let got: Vec<u32> = logits.argmax(1)?.to_vec1()?;
            let want: Vec<u32> =
                bt.targets.as_ref().ok_or_else(|| anyhow::anyhow!("a batch with targets"))?.to_vec1()?;
            Ok((loss, got.iter().zip(&want).position(|(g, w)| g != w).map(|i| (i, got[i]))))
        })
        .collect::<Result<Vec<_>>>()?;
    let loss = parts.iter().map(|p| p.0).sum::<f64>() / total.max(1.0);
    Ok((loss, parts.into_iter().map(|p| p.1).collect()))
}

/// How sure the model is of each of `exs` word for word, without gradients: the least margin, over the example's loss
/// tokens, by which its logit for the lesson's token leads the largest other logit (below zero where another token
/// leads). Greedy decoding writes an example whose margin is above zero word for word. `micro()` examples a graph.
pub fn margins(model: &Model, pre: &Prefix, lora: Option<&Lora>, exs: &[Ex]) -> Result<Vec<f32>> {
    let mut out = Vec::with_capacity(exs.len());
    for part in exs.chunks(micro()) {
        let bt = batched(model, pre, part)?;
        let x = model.forward(&bt, Some(pre), lora)?.detach();
        let logits = model.logits(&x, bt.rows.as_ref())?;
        let targets = bt.targets.as_ref().ok_or_else(|| anyhow::anyhow!("a batch with targets"))?;
        let rows = row_margins(&logits, targets)?;
        // the batch's loss tokens are each run's in turn
        let mut at = 0;
        for e in part {
            let n = e.ntarget();
            out.push(rows[at..at + n].iter().copied().fold(f32::INFINITY, f32::min));
            at += n;
        }
        if out.len() % 2000 < part.len() {
            eprintln!("margins: {} of {} lessons", out.len(), exs.len());
        }
    }
    Ok(out)
}

/// each row's margin: the logit of its target over the largest of the row's other logits
pub fn row_margins(logits: &Tensor, targets: &Tensor) -> Result<Vec<f32>> {
    let logits = logits.to_dtype(DType::F32)?;
    let (_, vocab) = logits.dims2()?;
    let targets = targets.to_dtype(DType::U32)?.unsqueeze(1)?;
    let chosen = logits.gather(&targets, 1)?.squeeze(1)?;
    let ids = Tensor::arange(0u32, vocab as u32, logits.device())?.unsqueeze(0)?;
    let theirs = ids.broadcast_eq(&targets)?;
    let lowest = Tensor::full(f32::NEG_INFINITY, logits.shape(), logits.device())?;
    let others = theirs.where_cond(&lowest, &logits)?.max(1)?;
    Ok(chosen.sub(&others)?.to_vec1()?)
}

/// `exs` as one batch after the tools prefix, with the tokens that carry the loss
fn batched(model: &Model, pre: &Prefix, exs: &[Ex]) -> Result<crate::model::Batch> {
    let seqs: Vec<Vec<u32>> = exs.iter().map(|e| e.suffix.clone()).collect();
    let masks: Vec<Vec<f32>> = exs.iter().map(|e| e.mask.clone()).collect();
    model.batch(&seqs, pre.len, Some(pre), Some(&masks), None)
}

/// Scale the gradients to a global norm of at most `max`; returns the norm before clipping.
pub fn clip(grads: &mut [Tensor], max: f64) -> Result<f64> {
    let mut sq = 0.0;
    for g in grads.iter() {
        sq += scalar(&g.sqr()?.sum_all()?)?;
    }
    let norm = sq.sqrt();
    if norm > max {
        for g in grads.iter_mut() {
            *g = g.affine(max / norm, 0.0)?;
        }
    }
    Ok(norm)
}

/// The learning rate at `step` of `total`: up from zero over the first twentieth, then down a cosine to zero, as
/// optax's `warmup_cosine_decay_schedule` that Cactus's own fine-tuning uses.
pub fn rate(step: usize, total: usize, peak: f64) -> f64 {
    let warmup = (total / 20).max(1);
    if step < warmup {
        return peak * step as f64 / warmup as f64;
    }
    let done = (step - warmup) as f64 / (total - warmup).max(1) as f64;
    peak * 0.5 * (1.0 + (std::f64::consts::PI * done.min(1.0)).cos())
}

/// AdamW with decoupled weight decay, as optax's `adamw` and candle's `AdamW`.
pub struct Adam {
    m: Vec<Tensor>,
    v: Vec<Tensor>,
    t: i32,
    b1: f64,
    b2: f64,
    eps: f64,
    wd: f64,
}

impl Adam {
    pub fn new(vars: &[Var], wd: f64) -> Result<Adam> {
        let zeros = || vars.iter().map(|v| v.as_tensor().zeros_like()).collect::<candle_core::Result<Vec<_>>>();
        Ok(Adam { m: zeros()?, v: zeros()?, t: 0, b1: 0.9, b2: 0.999, eps: 1e-8, wd })
    }

    /// what it has learnt of the gradients so far, to go on from in another run (`--state`): the steps taken and the two
    /// moments of each variable
    pub fn state(&self) -> (i32, &[Tensor], &[Tensor]) {
        (self.t, &self.m, &self.v)
    }

    /// goes on from a state another run saved: its steps taken and its moments, in the variables' order
    pub fn restore(&mut self, t: i32, m: Vec<Tensor>, v: Vec<Tensor>) -> Result<()> {
        anyhow::ensure!(
            m.len() == self.m.len() && v.len() == self.v.len(),
            "moments for {} variables, not {}",
            self.m.len(),
            m.len()
        );
        for (have, got) in self.m.iter().zip(&m).chain(self.v.iter().zip(&v)) {
            anyhow::ensure!(have.shape() == got.shape(), "a moment of {:?}, not {:?}", have.shape(), got.shape());
        }
        (self.t, self.m, self.v) = (t, m, v);
        Ok(())
    }

    pub fn step(&mut self, vars: &[Var], grads: &[Tensor], lr: f64) -> Result<()> {
        self.t += 1;
        let (c1, c2) = (1.0 - self.b1.powi(self.t), 1.0 - self.b2.powi(self.t));
        for (i, (var, g)) in vars.iter().zip(grads).enumerate() {
            let m = self.m[i].affine(self.b1, 0.0)?.add(&g.affine(1.0 - self.b1, 0.0)?)?;
            let v = self.v[i].affine(self.b2, 0.0)?.add(&g.sqr()?.affine(1.0 - self.b2, 0.0)?)?;
            let update = m.affine(1.0 / c1, 0.0)?.div(&v.affine(1.0 / c2, 0.0)?.sqrt()?.affine(1.0, self.eps)?)?;
            let theta = var.as_tensor().detach().affine(1.0 - lr * self.wd, 0.0)?.sub(&update.affine(lr, 0.0)?)?;
            var.set(&theta)?;
            self.m[i] = m;
            self.v[i] = v;
        }
        Ok(())
    }
}

/// Greedy decoding after the prefix: feed `prompt` (the request and the assistant header), then take the most likely
/// token until EOS or `<|im_end|>`. Recomputes the whole run each step, which is fine for a check.
pub fn generate(model: &Model, pre: &Prefix, lora: Option<&Lora>, prompt: &[u32], max_new: usize) -> Result<Vec<u32>> {
    let mut run = prompt.to_vec();
    let mut out = Vec::new();
    for _ in 0..max_new {
        let bt = model.batch(std::slice::from_ref(&run), pre.len, Some(pre), None, None)?;
        let x = model.forward(&bt, Some(pre), lora)?;
        let last = x.narrow(0, run.len() - 1, 1)?;
        let logits: Vec<f32> = model.logits(&last, None)?.flatten_all()?.to_dtype(DType::F32)?.to_vec1()?;
        let next = logits.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(EOS, |(i, _)| i as u32);
        out.push(next);
        if next == EOS || next == IM_END {
            break;
        }
        run.push(next);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    /// `softplus_neg` is `-log sigmoid(z)`, finite where the plain formula overflows.
    #[test]
    fn the_preference_loss_is_minus_log_sigmoid_and_stays_finite() {
        let dev = candle_core::Device::Cpu;
        for z in [-80.0f64, -3.0, 0.0, 2.5, 80.0] {
            let t = candle_core::Tensor::new(z, &dev).unwrap();
            let got = super::scalar(&super::softplus_neg(&t).unwrap()).unwrap();
            let want = if z < 0.0 { -z + (1.0 + z.exp()).ln() } else { (1.0 + (-z).exp()).ln() };
            assert!((got - want).abs() < 1e-9, "z {z}: {got} against {want}");
        }
    }

    use super::*;

    /// a batch's parts keep to the lessons a graph may hold and the tokens it may, in order, a long lesson alone
    #[test]
    fn a_batch_is_cut_into_parts_within_the_lessons_and_the_tokens_a_graph_holds() {
        set_micro(4);
        set_micro_tokens(400);
        let ex = |n: usize| Ex { suffix: vec![0; n], mask: vec![1.0; n] };
        let exs: Vec<Ex> = [50, 60, 70, 80, 90, 300, 500, 40, 40].into_iter().map(ex).collect();
        let sizes: Vec<Vec<usize>> = parts(&exs).iter().map(|p| p.iter().map(|e| e.suffix.len()).collect()).collect();
        assert_eq!(sizes, [vec![50, 60, 70, 80], vec![90], vec![300], vec![500], vec![40, 40]]);
        assert_eq!(parts(&exs).iter().map(|p| p.len()).sum::<usize>(), exs.len(), "every lesson, once");
    }

    /// a row's margin is its target's logit over the largest other one: above zero where the target leads, below where
    /// another token does, and zero at a tie
    #[test]
    fn a_rows_margin_is_its_targets_lead_over_the_best_other_token() {
        let dev = candle_core::Device::Cpu;
        let logits =
            Tensor::new(&[[1.0f32, 4.0, 2.5, 0.0], [3.0, 1.0, 3.5, -2.0], [2.0, 2.0, 1.0, 0.5]], &dev).unwrap();
        let targets = Tensor::new(&[1u32, 0, 1], &dev).unwrap();
        let got = row_margins(&logits, &targets).unwrap();
        assert_eq!(got, [1.5, -0.5, 0.0]);
    }
}
