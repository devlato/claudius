//! Reading requests with Needle 3, Cactus Compute's small tool-calling model (Apache-2.0), on the device: its weights
//! from `needle3.cact`, run on needle-core's own kernels at a depth of its ladder, with the adapters ludwie was taught
//! with (`teach`) added beside the five projections of each block's attention (q, k, v, its gate and its output). The
//! tools are read once, without the adapters, as they were when the adapters were taught; each request rewinds to the
//! end of them, so it costs only its own words and the answer.
//!
//! The step is needle-core's `V3Model::decode_step`, operation for operation, with the adapters added; with none, it
//! gives needle-core's logits.

use needle_core::kernels::rms_unit_to;
use needle_core::math::{cos, powf, sin, sqrt};
use needle_core::norm::zc_rms_norm_vec;
use needle_core::ops::sigmoid;
use needle_core::v3::attention::{AttnDims, Ring, attend_step, norm_and_rope};
use needle_core::v3::cache::{KvPrecision, Qkv, V3Cache};
use needle_core::v3::engram::{apply_site, engram_indices, ngram_valid};
use needle_core::v3::kernels::hadamard_mlp;
use needle_core::v3::mhc::{Gates, LaneSite, MhcLayer, mix_down, scatter_up};
use needle_core::v3::model::V3Model;
use needle_infer::cact::CactV3;
use needle_infer::constrained::{ConstrainedDecoder, ToolDef, byte_table};
use needle_infer::prompt::{IM_END, THINK_END, TOOL_CALL_END, TOOL_CALL_START, build_prompt};
use needle_infer::sp_tokenizer::SpTokenizer;

/// The values each tool's arguments may take, where the tools list them (`"enum"`): the decoding holds a value to them,
/// so that a model reaching for a word of its own ("fast" for what a question is about) takes the likeliest of them
/// instead, rather than writing a call no tool takes.
struct Choices(std::collections::HashMap<(String, String), Vec<String>>);

impl Choices {
    fn of(tools: &str) -> Choices {
        let parsed: serde_json::Value = serde_json::from_str(tools).unwrap_or_default();
        let mut out = std::collections::HashMap::new();
        for tool in parsed.as_array().into_iter().flatten() {
            let name = tool["name"].as_str().unwrap_or_default().to_string();
            for (key, p) in tool["parameters"]["properties"].as_object().into_iter().flatten() {
                if let Some(values) = p["enum"].as_array() {
                    let values = values.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
                    out.insert((name.clone(), key.clone()), values);
                }
            }
        }
        Choices(out)
    }

    fn of_key(&self, tool: &str, key: &str) -> Option<&[String]> {
        self.0.get(&(tool.to_string(), key.to_string())).map(Vec::as_slice)
    }
}

/// Where a call written so far (`[{"name":"ask","arguments":{"about":"te`) stands inside a string value: its tool, the
/// key, and the value typed so far; none outside one.
fn open_value(call: &str) -> Option<(String, String, String)> {
    let (mut tool, mut key) = (String::new(), None::<String>);
    let (mut text, mut in_string, mut escaped, mut last) = (String::new(), false, false, None::<String>);
    let mut value = false;
    for c in call.chars() {
        if in_string {
            match c {
                _ if escaped => {
                    text.push(c);
                    escaped = false;
                }
                '\\' => escaped = true,
                '"' => {
                    in_string = false;
                    if value {
                        if key.as_deref() == Some("name") {
                            tool = text.clone();
                        }
                        value = false;
                        key = None;
                    } else {
                        last = Some(text.clone());
                    }
                }
                _ => text.push(c),
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                text.clear();
                value = key.is_some();
            }
            ':' => key = last.take(),
            ',' | '{' | '}' | '[' | ']' => {
                key = None;
                last = None;
            }
            _ => {}
        }
    }
    (in_string && value).then(|| (tool, key.unwrap_or_default(), text))
}

/// whether a token's `bytes`, after the value `typed` so far, keep it one of `values`: still the start of one, or one
/// whole and closed
fn continues(typed: &str, bytes: &[u8], values: &[String]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    let s = format!("{typed}{}", String::from_utf8_lossy(bytes));
    match s.find('"') {
        Some(i) => values.iter().any(|v| v == &s[..i]),
        None => values.iter().any(|v| v.starts_with(&s)),
    }
}

/// the sequence's first token, and the end of a completion
const BOS: u32 = 2;
const EOS: u32 = 1;

/// Needle 3 as ludwie runs it: Cactus Compute's `needle3.cact` at its pinned revision (Apache-2.0).
pub const NEEDLE3: crate::model::Source = crate::model::Source {
    name: "needle3",
    repo: "Cactus-Compute/needle3",
    revision: "c95d25b4efa1e9601e785d92438e4ade0dbddbf8",
    files: &[("needle3.cact", 35_335_380, "c9d915eca282ed42d1a09b143b592adb4cc6744ffe2d294adf5cfc5548170c38")],
};

/// ludwie's adapters, taught on `teach`'s lessons with its tools by `ludwie-tune`: v17f, rank 32 beside every block of
/// all 20 (the depth the app runs it at, which the adapters say themselves, `Adapters::depth`), on Cactus's two-bit
/// container; 86.1% of sealed round 13's 1,029 requests and questions and 84.0% of round 14's 1,274, where v10c read
/// 82.9% and 80.8%, with fewer wrong changes on both
#[cfg(not(target_arch = "wasm32"))]
pub const ADAPTERS: &[u8] = include_bytes!("../data/needle-adapters.safetensors");

/// Needle 3 taught ludwie's requests in full (`ludwie-tune train --full`): a container of its own, the size of
/// Cactus's (`needle.cact`, its blocks' every weight taught at the two bits the container keeps them at), with
/// adapters of nothing beside it that carry the tools' fingerprint (`adapters.safetensors`). The palette reads with it
/// first, in place of the readings, once it clears the bar of design 0014 and is hosted; none until then.
pub const TAUGHT: Option<crate::model::Source> = None;

/// The fingerprint of a set of tools: adapters are taught with one set, and read only with it.
pub fn fingerprint(tools: &str) -> String {
    let h = tools.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{h:016x}")
}

/// One adapter: `y += scale · B·(A·x)`, `A` rank × in, `B` out × rank, both row-major.
#[derive(Clone, Debug, Default)]
pub struct Pair {
    pub a: Vec<f32>,
    pub b: Vec<f32>,
    pub rank: usize,
}

impl Pair {
    fn add(&self, x: &[f32], y: &mut [f32], scale: f32) {
        if self.rank == 0 {
            return;
        }
        let (n, r) = (x.len(), self.rank);
        let mut t = vec![0.0f32; r];
        for (i, ti) in t.iter_mut().enumerate() {
            *ti = self.a[i * n..(i + 1) * n].iter().zip(x).map(|(a, b)| a * b).sum();
        }
        for (o, yo) in y.iter_mut().enumerate() {
            let row = &self.b[o * r..(o + 1) * r];
            *yo += scale * row.iter().zip(&t).map(|(b, t)| b * t).sum::<f32>();
        }
    }
}

/// The adapters of one block, beside its attention's five projections.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub q: Pair,
    pub k: Pair,
    pub v: Pair,
    pub gate: Pair,
    pub out: Pair,
}

/// What ludwie was taught with: the adapters of each block of the depth they were taught at, their scale, and the
/// fingerprint of the tools they were taught with (`fingerprint`).
#[derive(Clone, Debug, Default)]
pub struct Adapters {
    pub depth: usize,
    pub scale: f32,
    pub tools: String,
    pub blocks: Vec<Block>,
}

impl Adapters {
    /// The adapters in a safetensors file as the trainer writes them: `b{block}.{proj}.a` and `.b` for each of the
    /// five projections, and `depth`, `rank`, `scale` and `tools` in its metadata.
    pub fn from_safetensors(bytes: Vec<u8>) -> Result<Adapters, String> {
        let st = needle_infer::safetensors::SafeTensors::from_bytes(bytes).map_err(|e| e.to_string())?;
        let meta = |k: &str| st.get_metadata(k).and_then(|v| v.parse::<f32>().ok()).ok_or(format!("no {k}"));
        let (depth, rank, scale) = (meta("depth")? as usize, meta("rank")? as usize, meta("scale")?);
        let tools = st.get_metadata("tools").unwrap_or_default().to_string();
        let pair = |b: usize, p: &str| -> Result<Pair, String> {
            let get = |m: &str| st.get_f32(&format!("b{b}.{p}.{m}")).ok_or(format!("no b{b}.{p}.{m}"));
            Ok(Pair { a: get("a")?, b: get("b")?, rank })
        };
        let blocks = (0..depth)
            .map(|b| {
                Ok(Block {
                    q: pair(b, "q")?,
                    k: pair(b, "k")?,
                    v: pair(b, "v")?,
                    gate: pair(b, "gate")?,
                    out: pair(b, "out")?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Adapters { depth, scale, tools, blocks })
    }
}

/// The cache as the tools leave it, to rewind to: where they end, the tokens the n-gram hash reads, and the last
/// pre-convolution vectors of each block's q, k and v and of each Engram site.
struct Tools {
    json: String,
    ids: Vec<u32>,
    pos: usize,
    tokens: Vec<u32>,
    conv: Vec<[Vec<f32>; 3]>,
    engram: Vec<Vec<f32>>,
}

/// What `Needle::choose` weighs a call among: from the request, the model's reasoning and the call it would write
/// (`teach::options`), the calls as JSON arrays.
pub type Options<'a> = &'a dyn Fn(&str, &str, &str) -> Option<Vec<String>>;

/// the id of the largest logit
fn argmax(logits: &[f32]) -> u32 {
    logits.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(EOS, |(i, _)| i as u32)
}

/// Where a reading had got to, with what a rewind to it needs: `Tools`, for any position (`Needle::choose` marks the end
/// of the model's reasoning, and reads each call it weighs from there).
struct Mark {
    pos: usize,
    tokens: Vec<u32>,
    conv: Vec<[Vec<f32>; 3]>,
    engram: Vec<Vec<f32>>,
}

/// the last pre-convolution vectors a step saw, kept while the tools are read
#[derive(Default)]
struct Tails {
    conv: Vec<[Vec<Vec<f32>>; 3]>,
    engram: Vec<Vec<Vec<f32>>>,
}

/// what greedy decoding needs of a reader (`Needle::decoding`): each token's bytes, the call's and the turn's marks,
/// the end of the reasoning, and how many rows of logits are tokens
struct Decoding {
    table: Vec<(u32, Vec<u8>)>,
    marks: (Option<u32>, Option<u32>, Option<u32>),
    think_end: Option<u32>,
    rows: usize,
}

/// Greedy decoding from `logits`, the call held to `tools` by the grammar, until the turn ends or `most` tokens, each
/// next token's logits from `step`; the tokens written. A line of reasoning that runs past `THINKING` tokens, as one
/// caught in a loop does, ends the reading with no call: the model does not know what the request asks.
fn decode_with(
    d: &Decoding,
    mut logits: Vec<f32>,
    query: &str,
    tools: &str,
    most: usize,
    step: &mut dyn FnMut(u32) -> Vec<f32>,
) -> Vec<u32> {
    const THINKING: usize = 48;
    let defs = ToolDef::from_json(tools);
    let table = d.table.clone();
    let choices = Choices::of(tools);
    let grounding = crate::teach::Grounding::of(query);
    let mut texts: Vec<Vec<u8>> = vec![Vec::new(); table.iter().map(|(id, _)| *id as usize + 1).max().unwrap_or(0)];
    for (id, bytes) in &table {
        texts[*id as usize] = bytes.clone();
    }
    let mut grammar = ConstrainedDecoder::new(&defs, table).with_unique_arg_keys();
    let (start, end, im_end) = d.marks;
    let (think_end, rows) = (d.think_end, d.rows);
    let (mut out, mut inside, mut thought) = (Vec::new(), false, false);
    // the call as written so far, for the values it may take where its tool lists them
    let mut call: Vec<u8> = Vec::new();
    for _ in 0..most {
        if inside {
            for (l, m) in logits.iter_mut().zip(grammar.logit_mask(rows)) {
                *l += m;
            }
            if let Some((tool, key, typed)) = open_value(&String::from_utf8_lossy(&call)) {
                let bytes = |id: usize| texts.get(id).map(Vec::as_slice).unwrap_or_default();
                if let Some(values) = choices.of_key(&tool, &key) {
                    for (id, l) in logits.iter_mut().enumerate() {
                        if !continues(&typed, bytes(id), values) {
                            *l = f32::NEG_INFINITY;
                        }
                    }
                } else if crate::teach::GROUNDED.contains(&key.as_str()) {
                    // the tracks, a sound, a change or a section in the request's own words, where any of them
                    // may go on; where none can, the call is left as the model writes it, for `read` to refuse
                    let held: Vec<f32> = logits
                        .iter()
                        .enumerate()
                        .map(|(id, &l)| {
                            if l.is_finite() && grounding.continues(&typed, bytes(id)) { l } else { f32::NEG_INFINITY }
                        })
                        .collect();
                    if held.iter().any(|l| l.is_finite()) {
                        logits = held;
                    }
                }
            }
        }
        if !thought && !inside && out.len() >= THINKING {
            break;
        }
        let next = logits.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(EOS, |(i, _)| i as u32);
        thought |= Some(next) == think_end;
        if next == EOS || Some(next) == im_end {
            break;
        }
        out.push(next);
        if Some(next) == start {
            inside = true;
        } else if Some(next) == end {
            inside = false;
        } else if inside {
            grammar.update(next);
            call.extend_from_slice(texts.get(next as usize).map(Vec::as_slice).unwrap_or_default());
        }
        logits = step(next);
    }
    out
}

/// The mean of `all`'s log-probabilities, token by token: several readers' logits as one reader's (an ensemble). The
/// log-probabilities of one reader rank its tokens as its logits do.
fn mean_log_probs(all: Vec<Vec<f32>>) -> Vec<f32> {
    let n = all.len().max(1) as f32;
    let mut out = vec![0.0f32; all.first().map_or(0, Vec::len)];
    for l in &all {
        let max = l.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let lse = max + l.iter().map(|x| (x - max).exp()).sum::<f32>().ln();
        for (o, &x) in out.iter_mut().zip(l) {
            *o += (x - lse) / n;
        }
    }
    out
}

/// Needle 3 at a depth, with its tokenizer, its cache, the tools it has read, and its adapters.
pub struct Needle {
    model: V3Model,
    tok: SpTokenizer,
    cache: V3Cache,
    tools: Option<Tools>,
    adapters: Option<Adapters>,
    marks: (Option<u32>, Option<u32>, Option<u32>),
}

impl Needle {
    /// The model in the bytes of a `needle3.cact`, at `depth` blocks of its ladder (2 to 20).
    pub fn from_bytes(bytes: Vec<u8>, depth: usize) -> Result<Needle, String> {
        let cact = CactV3::from_bytes(bytes).map_err(|e| format!("{e:?}"))?;
        let model = needle_infer::v3::model_from_cact_at_depth(&cact, depth).map_err(|e| format!("{e:?}"))?;
        let blob = cact.tokenizer_blob().ok_or("no tokenizer in the file")?;
        let tok = SpTokenizer::from_blob(blob).map_err(|e| format!("{e:?}"))?;
        let cache = V3Cache::with_precision(&model.cfg, 1024, KvPrecision::F32);
        let marks = (tok.id_of(TOOL_CALL_START), tok.id_of(TOOL_CALL_END), tok.id_of(IM_END));
        Ok(Needle { model, tok, cache, tools: None, adapters: None, marks })
    }

    /// how many blocks it runs
    pub fn depth(&self) -> usize {
        self.model.cfg.num_layers
    }

    /// The adapters ludwie was taught with, which must be of this depth.
    pub fn adapt(&mut self, adapters: Adapters) -> Result<(), String> {
        if adapters.depth != self.depth() || adapters.blocks.len() != self.depth() {
            return Err(format!("adapters taught at depth {}, the model runs {}", adapters.depth, self.depth()));
        }
        self.adapters = Some(adapters);
        Ok(())
    }

    /// the tokens of the prompt for `query` with `tools`, the first one the sequence's start
    pub fn prompt_ids(&self, query: &str, tools: &str) -> Vec<u32> {
        let mut ids = vec![BOS];
        ids.extend(self.tok.encode(&build_prompt(query, tools, None)));
        ids
    }

    /// The completion for `query` with `tools`: the reasoning, and the call between its markers, which the grammar
    /// holds to the tools. The tools are read once; a request after them is read with the adapters.
    pub fn complete(&mut self, query: &str, tools: &str, most: usize) -> String {
        let Some(logits) = self.read_request(query, tools, most) else { return String::new() };
        self.generate(logits, query, tools, most)
    }

    /// The completion for `query` as `complete` writes it, by this reader and `others` together (the same model at the
    /// same depth, each with adapters of its own): each reads the request, and at every step the mean of their
    /// log-probabilities chooses the token, the call held to `tools` as `complete` holds it (an ensemble, x-ensemble).
    /// With no others it writes what `complete` writes.
    pub fn complete_with(&mut self, others: &mut [Needle], query: &str, tools: &str, most: usize) -> String {
        let mut first = Vec::with_capacity(others.len() + 1);
        for r in std::iter::once(&mut *self).chain(others.iter_mut()) {
            match r.read_request(query, tools, most) {
                Some(l) => first.push(l),
                None => return String::new(),
            }
        }
        let d = self.decoding();
        let ids = {
            let mut readers: Vec<&mut Needle> = std::iter::once(&mut *self).chain(others.iter_mut()).collect();
            let mut step = |t: u32| mean_log_probs(readers.iter_mut().map(|r| r.step(t, true, None)).collect());
            decode_with(&d, mean_log_probs(first), query, tools, most, &mut step)
        };
        self.tok.decode(&ids)
    }

    /// The logits for the first token after the prompt for `query`: the tools read once (again when they changed or
    /// would not leave room for `most` tokens), then the request with the adapters. None when the tools cannot be read.
    fn read_request(&mut self, query: &str, tools: &str, most: usize) -> Option<Vec<f32>> {
        let ids = self.prompt_ids(query, tools);
        let read = self.tools.as_ref().is_some_and(|t| t.json == tools && ids.starts_with(&t.ids));
        // the local blocks keep a window of 1024 positions; a rewind past it would find the tools overwritten
        let fits = |t: &Tools| ids.len() + most < 1024 && t.ids.len() < ids.len();
        if !read || !self.tools.as_ref().is_some_and(fits) {
            self.read_tools(&ids, tools);
        }
        let from = self.tools.as_ref()?.ids.len();
        self.rewind();
        let mut logits = Vec::new();
        for &id in &ids[from..] {
            logits = self.step(id, true, None);
        }
        Some(logits)
    }

    /// what decoding needs of the reader, owned, so that the readers can step while it decodes
    fn decoding(&self) -> Decoding {
        Decoding {
            table: byte_table(&self.tok),
            marks: self.marks,
            think_end: self.tok.id_of(THINK_END),
            rows: self.model.cfg.logit_rows(),
        }
    }

    /// The completion for `query` as `complete` writes it, but its call chosen rather than written where the written one
    /// does not stand: the model writes its reasoning (greedily, to its end, which is closed for it after `THINKING`
    /// tokens) and the call it would write; when `options`, given the request, that reasoning and that completion,
    /// offers calls in its place (each a JSON array of calls, `[]` for none), it takes the one it finds likeliest after
    /// the reasoning, each whole call scored token by token.
    pub fn choose(&mut self, query: &str, tools: &str, options: Options) -> String {
        const THINKING: usize = 48;
        let ids = self.prompt_ids(query, tools);
        let read = self.tools.as_ref().is_some_and(|t| t.json == tools && ids.starts_with(&t.ids));
        let fits = |t: &Tools| ids.len() + 2 * THINKING < 1024 && t.ids.len() < ids.len();
        if !read || !self.tools.as_ref().is_some_and(fits) {
            self.read_tools(&ids, tools);
        }
        let Some(t) = &self.tools else { return String::new() };
        let from = t.ids.len();
        self.rewind();
        let mut tails = self.tails();
        let mut logits = Vec::new();
        for &id in &ids[from..] {
            logits = self.step(id, true, Some(&mut tails));
        }
        let think_end = self.tok.id_of(THINK_END);
        let (start, end, im_end) = self.marks;
        let mut reasoning = Vec::new();
        loop {
            let next = argmax(&logits);
            let over = next == EOS || Some(next) == im_end || Some(next) == start || reasoning.len() >= THINKING;
            let closing = Some(next) == think_end;
            if closing || over {
                // the reasoning closed by the model, or for it where it ran on or skipped its close
                let Some(te) = think_end else { return String::new() };
                reasoning.push(te);
                logits = self.step(te, true, Some(&mut tails));
                break;
            }
            reasoning.push(next);
            logits = self.step(next, true, Some(&mut tails));
        }
        let mark = self.mark(&tails);
        let thought = self.tok.decode(&reasoning);
        // the call the model would write from there: it stands unless `options` offers others in its place
        let written = self.generate(logits.clone(), query, tools, 96);
        let completion = format!("{thought}{written}");
        let Some(offered) = options(query, &thought, &completion) else { return completion };
        let (Some(start), Some(end), Some(im_end)) = (start, end, im_end) else { return completion };
        let newline = self.tok.encode("\n");
        let mut best: Option<(f32, String)> = None;
        for o in offered {
            let mut seq = newline.clone();
            seq.push(start);
            seq.extend(self.tok.encode(&o));
            seq.extend([end, im_end]);
            self.restore(&mark);
            let score = self.score_from(logits.clone(), &seq);
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, o));
            }
        }
        match best {
            Some((_, o)) => format!("{thought}\n{TOOL_CALL_START}{o}{TOOL_CALL_END}"),
            None => completion,
        }
    }

    /// the log-probability of `ids` read one after another, `logits` the logits after the position before the first
    fn score_from(&mut self, mut logits: Vec<f32>, ids: &[u32]) -> f32 {
        let mut total = 0.0f32;
        for (i, &id) in ids.iter().enumerate() {
            let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let sum: f32 = logits.iter().map(|l| (l - max).exp()).sum();
            total += logits.get(id as usize).copied().unwrap_or(f32::NEG_INFINITY) - max - sum.ln();
            if i + 1 < ids.len() {
                logits = self.step(id, true, None);
            }
        }
        total
    }

    /// empty tails, to keep the pre-convolution vectors of the steps a mark is taken after
    fn tails(&self) -> Tails {
        let cfg = &self.model.cfg;
        Tails {
            conv: (0..cfg.num_layers).map(|_| Default::default()).collect(),
            engram: vec![Vec::new(); cfg.engram.sites.len()],
        }
    }

    /// the mark of where the reading is now, from the vectors `tails` kept since some position before it
    fn mark(&self, tails: &Tails) -> Mark {
        let cfg = &self.model.cfg;
        let taps = cfg.qkv_conv_taps.saturating_sub(1);
        let reach = cfg.engram.conv_taps.saturating_sub(1) * cfg.engram.conv_dilation;
        let last = |v: &Vec<Vec<f32>>, n: usize, dim: usize| -> Vec<f32> {
            let mut out = vec![0.0f32; n * dim];
            let have = v.len().min(n);
            for (i, row) in v[v.len() - have..].iter().enumerate() {
                out[(n - have + i) * dim..(n - have + i + 1) * dim].copy_from_slice(row);
            }
            out
        };
        let dims = [cfg.q_dim(), cfg.k_dim(), cfg.v_dim()];
        Mark {
            pos: self.cache.pos(),
            tokens: self.cache.token_history().to_vec(),
            conv: tails.conv.iter().map(|c| [0, 1, 2].map(|i| last(&c[i], taps, dims[i]))).collect(),
            engram: tails.engram.iter().map(|e| last(e, reach, cfg.d_model)).collect(),
        }
    }

    /// the cache back to `m`
    fn restore(&mut self, m: &Mark) {
        self.cache.set_pos(m.pos);
        self.cache.seed_tokens(&m.tokens);
        for (li, c) in m.conv.iter().enumerate() {
            for (which, raw) in [Qkv::Q, Qkv::K, Qkv::V].into_iter().zip(c) {
                if !raw.is_empty() {
                    self.cache.seed_conv_tail(li, which, raw);
                }
            }
        }
        for (s, raw) in m.engram.iter().enumerate() {
            if !raw.is_empty() {
                self.cache.seed_engram_tail(s, raw);
            }
        }
    }

    /// reads the tools part of a prompt (everything up to the request) without the adapters, keeping what a rewind needs
    fn read_tools(&mut self, ids: &[u32], tools: &str) {
        let whole = build_prompt("", tools, None);
        let head = &whole[..whole.find("</tools>\n").map_or(whole.len(), |i| i + "</tools>\n".len())];
        let mut prefix = vec![BOS];
        prefix.extend(self.tok.encode(head));
        if !ids.starts_with(&prefix) {
            prefix.truncate(1);
        }
        let cfg = self.model.cfg.clone();
        self.cache = V3Cache::with_precision(&cfg, 1024, KvPrecision::F32);
        let mut tails = Tails {
            conv: (0..cfg.num_layers).map(|_| Default::default()).collect(),
            engram: vec![Vec::new(); cfg.engram.sites.len()],
        };
        for &id in &prefix {
            self.step(id, false, Some(&mut tails));
        }
        let taps = cfg.qkv_conv_taps.saturating_sub(1);
        let reach = cfg.engram.conv_taps.saturating_sub(1) * cfg.engram.conv_dilation;
        let last = |v: &Vec<Vec<f32>>, n: usize, dim: usize| -> Vec<f32> {
            // oldest first; positions before the sequence read as zero
            let mut out = vec![0.0f32; n * dim];
            let have = v.len().min(n);
            for (i, row) in v[v.len() - have..].iter().enumerate() {
                out[(n - have + i) * dim..(n - have + i + 1) * dim].copy_from_slice(row);
            }
            out
        };
        let dims = [cfg.q_dim(), cfg.k_dim(), cfg.v_dim()];
        let conv = tails.conv.iter().map(|c| [0, 1, 2].map(|i| last(&c[i], taps, dims[i]))).collect();
        let engram = tails.engram.iter().map(|e| last(e, reach, cfg.d_model)).collect();
        self.tools = Some(Tools {
            json: tools.to_string(),
            ids: prefix,
            pos: self.cache.pos(),
            tokens: self.cache.token_history().to_vec(),
            conv,
            engram,
        });
    }

    /// the cache back to where the tools end
    fn rewind(&mut self) {
        let Some(t) = &self.tools else { return };
        self.cache.set_pos(t.pos);
        self.cache.seed_tokens(&t.tokens);
        for (li, c) in t.conv.iter().enumerate() {
            for (which, raw) in [Qkv::Q, Qkv::K, Qkv::V].into_iter().zip(c) {
                if !raw.is_empty() {
                    self.cache.seed_conv_tail(li, which, raw);
                }
            }
        }
        for (s, raw) in t.engram.iter().enumerate() {
            if !raw.is_empty() {
                self.cache.seed_engram_tail(s, raw);
            }
        }
    }

    /// Greedy decoding from `logits`, the call held to `tools` by the grammar, until the turn ends or `most` tokens. A
    /// line of reasoning that runs past `THINKING` tokens, as one caught in a loop does, ends the reading with no call:
    /// the model does not know what the request asks.
    fn generate(&mut self, logits: Vec<f32>, query: &str, tools: &str, most: usize) -> String {
        let d = self.decoding();
        let ids = decode_with(&d, logits, query, tools, most, &mut |t| self.step(t, true, None));
        self.tok.decode(&ids)
    }

    /// One position: `V3Model::decode_step`, with the adapters added when `adapted`, and the pre-convolution vectors
    /// kept in `tails` while the tools are read.
    fn step(&mut self, token: u32, adapted: bool, mut tails: Option<&mut Tails>) -> Vec<f32> {
        let m = &self.model;
        let cfg = &m.cfg;
        let cache = &mut self.cache;
        let adapters = self.adapters.as_ref().filter(|_| adapted);
        let (d, n) = (cfg.d_model, cfg.mhc_lanes);
        let pos = cache.pos();
        cache.push_token(token);

        // the Engram for this position, from the last tokens
        let e = &cfg.engram;
        let hist = cache.token_history().to_vec();
        let here = hist.len() - 1;
        let idx = engram_indices(&hist, &e.orders, e.heads, e.slots as u32, e.seed_heads);
        let tables = e.num_tables();
        let mut ek = vec![0.0f32; e.sites.len() * d];
        let mut ev = vec![0.0f32; e.sites.len() * d];
        let mut fetched = vec![0.0f32; tables * e.sub_dim];
        let mut row = vec![0.0f32; e.sub_dim];
        for (s, site) in m.engrams.iter().enumerate() {
            for t in 0..tables {
                let dst = &mut fetched[t * e.sub_dim..(t + 1) * e.sub_dim];
                if ngram_valid(pos, t, &e.orders, e.heads) {
                    site.tables.dequantize_row(t * e.slots + idx[here * tables + t] as usize, &mut row);
                    dst.copy_from_slice(&row);
                } else {
                    dst.fill(0.0);
                }
            }
            site.key_proj.matvec(&fetched, &mut ek[s * d..(s + 1) * d]);
            site.value_proj.matvec(&fetched, &mut ev[s * d..(s + 1) * d]);
            let mut cur = ev[s * d..(s + 1) * d].to_vec();
            if let Some(t) = tails.as_deref_mut() {
                t.engram[s].push(cur.clone());
            }
            cache.engram_conv_step(s, &site.taps, &mut cur);
            ev[s * d..(s + 1) * d].copy_from_slice(&cur);
        }

        // the lanes start from the token's embedding
        let mut emb = vec![0.0f32; d];
        m.embedding.dequantize_row((token as usize).min(cfg.vocab_size - 1), &mut emb);
        let scale = sqrt(d as f32);
        emb.iter_mut().for_each(|x| *x *= scale);
        let mut lanes = emb.repeat(n);

        let dims = AttnDims {
            seq: 1,
            num_heads: cfg.num_heads,
            num_kv_heads: cfg.num_kv_heads,
            qk_head_dim: cfg.qk_head_dim,
            v_head_dim: cfg.v_head_dim,
        };
        let half = cfg.qk_head_dim / 2;
        let (rc, rs): (Vec<f32>, Vec<f32>) = (0..half)
            .map(|i| {
                let angle = pos as f32 * (1.0 / powf(cfg.rope_theta, (2 * i) as f32 / cfg.qk_head_dim as f32));
                (cos(angle), sin(angle))
            })
            .unzip();

        let mut nx = vec![0.0f32; n * d];
        let mut nx_prep = vec![0.0f32; m.mhc.phi_pre.prepared_len()];
        let mut hpre = vec![0.0f32; n];
        let mut hpost = vec![0.0f32; n];
        let mut hres = vec![0.0f32; n * n];
        let mut scratch = vec![0.0f32; n * d];
        let mut u = vec![0.0f32; d];
        let mut q = vec![0.0f32; cfg.q_dim()];
        let mut k = vec![0.0f32; cfg.k_dim()];
        let mut v = vec![0.0f32; cfg.v_dim()];
        let mut attn = vec![0.0f32; cfg.attn_out_dim()];
        let mut gate = vec![0.0f32; cfg.attn_out_dim()];
        let mut proj = vec![0.0f32; d];
        let mut mlp_out = vec![0.0f32; d];

        for li in 0..cfg.num_layers {
            let layer = &m.layers[li];
            let lora = adapters.map(|a| (&a.blocks[li], a.scale));
            let mhc = MhcLayer {
                a_pre: m.mhc.a_pre[li],
                a_post: m.mhc.a_post[li],
                a_res: m.mhc.a_res[li],
                b_pre: &m.mhc.b_pre[li * n..(li + 1) * n],
                b_post: &m.mhc.b_post[li * n..(li + 1) * n],
                b_res: &m.mhc.b_res[li * n * n..(li + 1) * n * n],
            };
            rms_unit_to(&lanes, &mut nx);
            m.mhc.phi_pre.prepare_input(&nx, &mut nx_prep);
            m.mhc.phi_pre.matvec_rows_prepared(&nx_prep, li * n, &mut hpre);
            mix_down(&lanes, &mut hpre, &mhc, li, n, d, &mut u);

            let mut bx = u.clone();
            if let Some(site) = cfg.engram.site_of(li) {
                apply_site(&mut bx, &ek[site * d..(site + 1) * d], &ev[site * d..(site + 1) * d], d);
            }

            let mut h = bx.clone();
            zc_rms_norm_vec(&mut h, &layer.norm_in);
            layer.q_proj.matvec(&h, &mut q);
            layer.k_proj.matvec(&h, &mut k);
            layer.v_proj.matvec(&h, &mut v);
            if let Some((b, s)) = lora {
                b.q.add(&h, &mut q, s);
                b.k.add(&h, &mut k, s);
                b.v.add(&h, &mut v, s);
            }
            if cfg.qkv_conv_taps > 0 {
                if let Some(t) = tails.as_deref_mut() {
                    t.conv[li][0].push(q.clone());
                    t.conv[li][1].push(k.clone());
                    t.conv[li][2].push(v.clone());
                }
                cache.conv_step(li, Qkv::Q, &layer.q_taps, &mut q);
                cache.conv_step(li, Qkv::K, &layer.k_taps, &mut k);
                cache.conv_step(li, Qkv::V, &layer.v_taps, &mut v);
            }
            norm_and_rope(&mut q, &layer.q_norm, &rc, &rs, 1, cfg.num_heads, cfg.qk_head_dim);
            norm_and_rope(&mut k, &layer.k_norm, &rc, &rs, 1, cfg.num_kv_heads, cfg.qk_head_dim);
            cache.write_kv(li, pos, &k, &v);
            let (lo, hi) = cache.span(li, pos);
            let slots = cache.slots(li);
            attend_step(&q, Ring { kv: cache.kv(li), slots, lo, hi }, dims, &mut attn);

            layer.gate_proj.matvec(&h, &mut gate);
            if let Some((b, s)) = lora {
                b.gate.add(&h, &mut gate, s);
            }
            for (ai, &gi) in attn.iter_mut().zip(gate.iter()) {
                *ai *= sigmoid(gi);
            }
            layer.out_proj.matvec(&attn, &mut proj);
            if let Some((b, s)) = lora {
                b.out.add(&attn, &mut proj, s);
            }
            zc_rms_norm_vec(&mut proj, &layer.post_norm);
            let agate = sigmoid(layer.attn_gate);
            for (si, &pi) in bx.iter_mut().zip(proj.iter()) {
                *si += agate * pi;
            }

            proj.copy_from_slice(&bx);
            zc_rms_norm_vec(&mut proj, &layer.pre_hada);
            hadamard_mlp(&proj, &layer.mlp, &m.perms, cfg.hada_n, &mut mlp_out);
            for (si, &mi) in bx.iter_mut().zip(mlp_out.iter()) {
                *si += mi;
            }
            let y: Vec<f32> = bx.iter().zip(&u).map(|(b, u)| b - u).collect();

            rms_unit_to(&lanes, &mut nx);
            m.mhc.phi_post.prepare_input(&nx, &mut nx_prep);
            m.mhc.phi_post.matvec_rows_prepared(&nx_prep, li * n, &mut hpost);
            m.mhc.phi_res.prepare_input(&nx, &mut nx_prep);
            m.mhc.phi_res.matvec_rows_prepared(&nx_prep, li * n * n, &mut hres);
            scatter_up(
                &mut lanes,
                Gates { post: &mut hpost, res: &mut hres },
                &y,
                &mhc,
                LaneSite { layer: li, lanes: n, d_model: d },
                &mut scratch,
            );
        }
        cache.advance();

        let mut x = vec![0.0f32; d];
        for (c, xc) in x.iter_mut().enumerate() {
            *xc = (0..n).map(|lane| lanes[lane * d + c]).sum::<f32>() / n as f32;
        }
        zc_rms_norm_vec(&mut x, &m.final_norm);
        let mut prep = vec![0.0f32; m.embedding.prepared_len()];
        let mut full = vec![0.0f32; cfg.vocab_size];
        m.embedding.prepare_input(&x, &mut prep);
        m.embedding.matvec_prepared(&prep, &mut full);
        full.truncate(cfg.logit_rows());
        full
    }

    /// the logits after the prompt for `query`, the request read with the adapters after the tools: for comparing with
    /// the trainer's
    pub fn logits_after(&mut self, query: &str, tools: &str) -> Vec<f32> {
        let ids = self.prompt_ids(query, tools);
        self.read_tools(&ids, tools);
        let from = self.tools.as_ref().map_or(0, |t| t.ids.len());
        self.rewind();
        let mut logits = Vec::new();
        for &id in &ids[from..] {
            logits = self.step(id, true, None);
        }
        logits
    }

    /// Whether greedy decoding as `complete` decodes it writes `ids` (a completion's tokens, its turn's end among them)
    /// word for word when each step's logits favour the next of them: the grammar, the values the tools list, the
    /// request's own words, and the limits (`THINKING` tokens of reasoning, `most` tokens in all) let it through. The
    /// grammar and the lists only push tokens down, so a completion this lets through, whose every token the model puts
    /// first by a clear margin, is the one `complete` writes (`ludwie-tune sure`).
    pub fn lets_through(&self, query: &str, tools: &str, ids: &[u32], most: usize) -> bool {
        let d = self.decoding();
        let favour = |k: usize| {
            let mut logits = vec![0.0f32; d.rows];
            if let Some(l) = ids.get(k).and_then(|&id| logits.get_mut(id as usize)) {
                *l = 1.0;
            }
            logits
        };
        let mut k = 0;
        let written = decode_with(&d, favour(0), query, tools, most, &mut |_| {
            k += 1;
            favour(k)
        });
        let end = ids.iter().position(|&id| id == EOS || Some(id) == d.marks.2).unwrap_or(ids.len());
        written == ids[..end]
    }

    /// the tokens of `text`, as the trainer's lessons are cut into them
    pub fn tokens(&self, text: &str) -> Vec<u32> {
        self.tok.encode(text)
    }

    /// the logits after each of `ids`, from an empty cache and without the adapters: for comparing with needle-core
    pub fn logits_of(&mut self, ids: &[u32]) -> Vec<Vec<f32>> {
        self.cache = V3Cache::with_precision(&self.model.cfg, 1024, KvPrecision::F32);
        self.tools = None;
        ids.iter().map(|&id| self.step(id, false, None)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Choices, continues, mean_log_probs, open_value};

    /// One reader's log-probabilities rank its tokens as its logits do, and several readers' mean is the token most of
    /// them find likely: where one is sure and another undecided, the sure one leads.
    #[test]
    fn an_ensemble_takes_the_mean_of_its_readers_log_probabilities() {
        let argmax = |v: &[f32]| v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i);
        let one = mean_log_probs(vec![vec![1.0, 3.0, 2.0]]);
        assert_eq!(argmax(&one), Some(1));
        let total: f32 = one.iter().map(|l| l.exp()).sum();
        assert!((total - 1.0).abs() < 1e-5, "log-probabilities: {one:?}");
        let sure = vec![0.0, 9.0, 0.0];
        let undecided = vec![2.0, 1.9, 2.1];
        assert_eq!(argmax(&mean_log_probs(vec![sure.clone(), undecided.clone()])), Some(1));
        let mean = mean_log_probs(vec![sure, undecided]);
        assert!(mean.iter().all(|l| l.is_finite() && *l < 0.0), "{mean:?}");
    }

    #[test]
    fn a_call_written_so_far_says_which_value_it_is_in_and_what_is_typed_of_it() {
        let open = |s: &str| open_value(s).map(|(t, k, v)| format!("{t} {k} {v}"));
        assert_eq!(open(r#"[{"name":"ask","arguments":{"about":"te"#).as_deref(), Some("ask about te"));
        let volume = r#"[{"name":"set_volume","arguments":{"tracks":"the kick","way":"lou"#;
        assert_eq!(open(volume).as_deref(), Some("set_volume way lou"));
        assert_eq!(open(r#"[{"name":"undo","arguments":{"count":3"#), None, "a number is no string");
        assert_eq!(open(r#"[{"name":"ask","arguments":{"about":"tempo""#), None, "a value closed");
        assert_eq!(open(r#"[{"name":"ask","arguments":{"ab"#), None, "a key, not a value");
        assert_eq!(open(r#"[{"name":"set_vol"#).as_deref(), Some(" name set_vol"), "the tool's own name, no choices");
    }

    #[test]
    fn a_value_with_choices_takes_only_what_starts_or_closes_one_of_them() {
        let values: Vec<String> = ["tempo", "tracks", "a bit"].map(String::from).to_vec();
        assert!(continues("te", b"mp", &values));
        assert!(continues("tem", b"po\"", &values), "closed whole");
        assert!(continues("tempo", b"\"}", &values));
        assert!(continues("a", b" bit", &values), "a value of two words");
        assert!(!continues("", b"fast", &values), "a word of the model's own");
        assert!(!continues("te", b"mpi", &values));
        assert!(!continues("tem", b"\"", &values), "closed before it is whole");
        assert!(!continues("te", b"", &values), "a token with no text");
        let tools = crate::teach::TOOLS;
        let choices = Choices::of(tools);
        assert!(choices.of_key("ask", "about").is_some_and(|v| v.iter().any(|x| x == "tempo")));
        assert!(choices.of_key("set_volume", "way").is_some_and(|v| v == ["louder", "quieter"]));
        assert!(choices.of_key("set_volume", "tracks").is_none(), "free words");
    }
}
