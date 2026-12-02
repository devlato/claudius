//! Teaching a small model on the device to read requests (`ask`), as Cactus's Needle reads them: the tools it is given,
//! one for each thing a request can ask, named in the words people use and each argument a span of the request
//! (`TOOLS`); lessons, a request each with the call it asks and the line of reasoning that derives each argument from its
//! span, made from many ways of saying each thing and from requests no tool serves, which call nothing (`lessons`); and a
//! call said again in the words the readings read (`said`), so that the song grounds what the model read as it grounds a
//! request: its tracks, its change in the history, its values from what the song has now.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// The tools the model is given, one for each thing a request can ask. Tracks are given as said ("the toms",
/// "everything but the vocals"), and the readings find them in the song. Short, so that the tools, a request and its
/// answer fit the model's window of 1024 positions together, the tools read once.
pub const TOOLS: &str = concat!(
    r#"[{"name":"undo","description":"Undo the last changes","parameters":{"type":"object","properties":{"count":{"type":"integer","minimum":1}}}},"#,
    r#"{"name":"redo","description":"Redo undone changes","parameters":{"type":"object","properties":{"count":{"type":"integer","minimum":1}}}},"#,
    r#"{"name":"go_back","description":"Go back to before an earlier change","parameters":{"type":"object","properties":{"change":{"type":"string"}},"required":["change"]}},"#,
    r#"{"name":"set_volume","description":"Make tracks louder or quieter, or set them in dB","parameters":{"type":"object","properties":{"tracks":{"type":"string"},"way":{"type":"string","enum":["louder","quieter"]},"by_db":{"type":"number"},"to_db":{"type":"number"}},"required":["tracks"]}},"#,
    r#"{"name":"set_drive","description":"More or less drive or distortion on tracks","parameters":{"type":"object","properties":{"tracks":{"type":"string"},"way":{"type":"string","enum":["more","less"]},"to_percent":{"type":"number"}},"required":["tracks"]}},"#,
    r#"{"name":"set_reverb","description":"More or less reverb on tracks","parameters":{"type":"object","properties":{"tracks":{"type":"string"},"way":{"type":"string","enum":["more","less"]},"to_percent":{"type":"number"}},"required":["tracks"]}},"#,
    r#"{"name":"set_delay","description":"More or less delay or echo on tracks","parameters":{"type":"object","properties":{"tracks":{"type":"string"},"way":{"type":"string","enum":["more","less"]},"to_percent":{"type":"number"}},"required":["tracks"]}},"#,
    r#"{"name":"pan","description":"Pan tracks","parameters":{"type":"object","properties":{"tracks":{"type":"string"},"side":{"type":"string","enum":["left","right","center"]},"amount":{"type":"string","enum":["a bit","hard"]}},"required":["tracks","side"]}},"#,
    r#"{"name":"set_tempo","description":"Make the song faster or slower, or set its BPM","parameters":{"type":"object","properties":{"way":{"type":"string","enum":["faster","slower"]},"by_bpm":{"type":"number"},"bpm":{"type":"number"}}}},"#,
    r#"{"name":"set_key","description":"Move the song to another key","parameters":{"type":"object","properties":{"key":{"type":"string"}},"required":["key"]}},"#,
    r#"{"name":"swap_sound","description":"Give tracks another sound","parameters":{"type":"object","properties":{"tracks":{"type":"string"},"sound":{"type":"string"}},"required":["tracks"]}},"#,
    r#"{"name":"cut_track","description":"Take tracks out from a time on","parameters":{"type":"object","properties":{"tracks":{"type":"string"},"from":{"type":"string","description":"m:ss"}},"required":["tracks","from"]}},"#,
    r#"{"name":"mute","description":"Mute tracks","parameters":{"type":"object","properties":{"tracks":{"type":"string"}},"required":["tracks"]}},"#,
    r#"{"name":"unmute","description":"Unmute tracks","parameters":{"type":"object","properties":{"tracks":{"type":"string"}},"required":["tracks"]}},"#,
    r#"{"name":"solo","description":"Solo tracks","parameters":{"type":"object","properties":{"tracks":{"type":"string"}},"required":["tracks"]}},"#,
    r#"{"name":"remove_track","description":"Remove tracks from the song","parameters":{"type":"object","properties":{"tracks":{"type":"string"}},"required":["tracks"]}},"#,
    r#"{"name":"ask","description":"Answer a question about the song as it is","parameters":{"type":"object","properties":{"about":{"type":"string","enum":["volume","reverb","delay","drive","pan","sound","muted","where","playing","key","tempo","length","genre","tracks","sections","loudest","quietest","title","details"]},"tracks":{"type":"string"},"section":{"type":"string"}},"required":["about"]}}]"#,
);

/// A tool call, as the model writes one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Call {
    pub name: String,
    #[serde(default)]
    pub arguments: Map<String, Value>,
}

/// A request, with the calls it asks (none when no tool serves it) and how each argument comes from its words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lesson {
    pub query: String,
    pub answers: Vec<Call>,
    pub reasoning: String,
}

impl Lesson {
    /// What the model reads and what it is to write, as Needle 3 is taught: the turn with the tools and the request,
    /// as the app asks it, and the reasoning line and the calls, closed.
    pub fn rendered(&self) -> (String, String) {
        let prompt = needle_infer::prompt::build_prompt(&self.query, TOOLS, None);
        let answers = serde_json::to_string(&self.answers).unwrap_or_else(|_| "[]".into());
        let target = format!("<think>\n{}\n</think>\n<tool_call>{answers}</tool_call><|im_end|>", self.reasoning);
        (prompt, target)
    }
}

/// The calls `Needle::choose` weighs for `query` in place of the one the model wrote (x83), each a JSON array as the
/// model writes one; none when the written call stands: it calls nothing on purpose (`[]`), or it passes the checks
/// `read` makes and every number it gives is one the request says. Otherwise none (`[]`), and for each tool the calls
/// whose values come from what the request says: the schema's fixed values, the words the model's `reasoning` quotes for
/// an argument (and those of the written call), the request's numbers with their units, its times and a key it names.
/// At most `OPTIONS`; the written call is not among them.
pub fn options(query: &str, reasoning: &str, completion: &str) -> Option<Vec<String>> {
    const OPTIONS: usize = 160;
    let payload = needle_infer::v3_engine::extract_tool_call(completion);
    if payload.as_deref().is_some_and(|p| p.trim() == "[]") {
        return None;
    }
    if read(query, completion).is_some_and(|c| numbers_said(query, &c)) {
        return None;
    }
    let written = payload.as_deref();
    let mut out: Vec<String> = Vec::new();
    let push = |out: &mut Vec<String>, name: &str, args: Vec<(&str, Value)>| {
        let arguments: Map<String, Value> = args.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let s = serde_json::to_string(&vec![Call { name: name.to_string(), arguments }]).unwrap_or_default();
        if !out.contains(&s) {
            out.push(s);
        }
    };
    let written_call: Option<Call> =
        written.and_then(|w| serde_json::from_str::<Vec<Call>>(w).ok()).and_then(|v| v.into_iter().next());
    out.push("[]".to_string());
    // the words the reasoning quotes for each argument it names, and those the written call gives
    let mut spans: std::collections::BTreeMap<&str, Vec<String>> = std::collections::BTreeMap::new();
    for clause in reasoning.trim().trim_end_matches("</think>").trim().split("; ") {
        let Some((quote, target)) = clause.trim().strip_prefix('\'').and_then(|c| c.split_once("' -> ")) else {
            continue;
        };
        for key in ["tracks", "sound", "change", "section"] {
            if target.split_whitespace().any(|w| w == key) {
                let v = spans.entry(key).or_default();
                if !v.iter().any(|x| x == quote) {
                    v.push(quote.to_string());
                }
            }
        }
    }
    if let Some(c) = &written_call {
        for key in ["tracks", "sound", "change", "section"] {
            if let Some(v) = c.arguments.get(key).and_then(Value::as_str) {
                let e = spans.entry(key).or_default();
                if !e.iter().any(|x| x == v) {
                    e.push(v.to_string());
                }
            }
        }
    }
    let of = |key: &str| spans.get(key).cloned().unwrap_or_default();
    let (tracks, sounds, changes, sections) = (of("tracks"), of("sound"), of("change"), of("section"));
    // the request's numbers with their units, whole ones written as integers as the lessons write them
    let num = |v: f64| if v.fract() == 0.0 { Value::from(v as i64) } else { Value::from(v) };
    let numbers = crate::ask::numbers(query);
    let with = |units: &[crate::ask::Unit]| -> Vec<f64> {
        let mut v: Vec<f64> = numbers.iter().filter(|n| units.contains(&n.unit)).map(|n| n.value).collect();
        v.dedup();
        v
    };
    use crate::ask::Unit;
    let (db, percent, bpm, times, bare) =
        (with(&[Unit::Db]), with(&[Unit::Percent]), with(&[Unit::Bpm]), with(&[Unit::Time]), with(&[Unit::None]));
    let signed = |v: &[f64]| -> Vec<f64> {
        let mut out = Vec::new();
        for &x in v {
            for y in [x, -x] {
                if !out.contains(&y) {
                    out.push(y);
                }
            }
        }
        out
    };
    let dbs: Vec<f64> = db.iter().chain(&bare).copied().filter(|x| x.abs() <= 60.0).collect();
    let percents: Vec<f64> = percent.iter().chain(&bare).copied().filter(|x| (0.0..=100.0).contains(x)).collect();
    let bpms: Vec<f64> = bpm.iter().chain(&bare).copied().filter(|x| x.abs() <= 300.0).collect();
    let counts: Vec<f64> = bare.iter().copied().filter(|x| x.fract() == 0.0 && (1.0..=20.0).contains(x)).collect();
    let mmss = |t: f64| format!("{}:{:02}", (t / 60.0).floor() as i64, (t % 60.0).round() as i64);
    // a key the request names: a note letter, its sharp or flat, and major or minor
    let keys: Vec<String> = {
        let words: Vec<String> =
            query.split_whitespace().map(|w| w.trim_matches(|c: char| ",.!?".contains(c)).to_string()).collect();
        let mut out = Vec::new();
        for (i, w) in words.iter().enumerate() {
            let mut cs = w.chars();
            let (Some(n), rest) = (cs.next(), cs.as_str()) else { continue };
            if !('A'..='G').contains(&n.to_ascii_uppercase()) || !(n.is_ascii_uppercase() || w.len() <= 3) {
                continue;
            }
            let (acc, tail) = match rest {
                r if r.starts_with('#') || r.starts_with('♯') => {
                    ("#", &r[r.chars().next().map_or(0, char::len_utf8)..])
                }
                r if r.starts_with('b') && r.len() <= 2 => ("b", &r[1..]),
                r => ("", r),
            };
            if !(tail.is_empty() || tail == "m" || tail.eq_ignore_ascii_case("min") || tail.eq_ignore_ascii_case("maj"))
            {
                continue;
            }
            let next = words.get(i + 1).map(|x| x.to_lowercase()).unwrap_or_default();
            let mode = if tail == "m" || tail.eq_ignore_ascii_case("min") || next.starts_with("min") {
                Some("minor")
            } else if tail.eq_ignore_ascii_case("maj") || next.starts_with("maj") {
                Some("major")
            } else {
                None
            };
            let note = format!("{}{acc}", n.to_ascii_uppercase());
            for m in mode.map_or(vec!["major", "minor"], |m| vec![m]) {
                let k = format!("{note} {m}");
                if !out.contains(&k) {
                    out.push(k);
                }
            }
        }
        out
    };
    let tools: Value = serde_json::from_str(TOOLS).unwrap_or(Value::Null);
    let about: Vec<String> = tools
        .as_array()
        .and_then(|t| t.iter().find(|x| x["name"] == "ask"))
        .and_then(|a| a["parameters"]["properties"]["about"]["enum"].as_array())
        .map(|e| e.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default();
    for t in &tracks {
        let tr = || ("tracks", Value::from(t.as_str()));
        for name in ["mute", "unmute", "solo", "remove_track"] {
            push(&mut out, name, vec![tr()]);
        }
        for way in ["louder", "quieter"] {
            push(&mut out, "set_volume", vec![tr(), ("way", Value::from(way))]);
        }
        for d in signed(&dbs) {
            push(&mut out, "set_volume", vec![tr(), ("by_db", num(d))]);
            push(&mut out, "set_volume", vec![tr(), ("to_db", num(d))]);
        }
        for name in ["set_drive", "set_reverb", "set_delay"] {
            for way in ["more", "less"] {
                push(&mut out, name, vec![tr(), ("way", Value::from(way))]);
            }
            for &p in &percents {
                push(&mut out, name, vec![tr(), ("to_percent", num(p))]);
            }
        }
        for side in ["left", "right", "center"] {
            push(&mut out, "pan", vec![tr(), ("side", Value::from(side))]);
            for amount in ["a bit", "hard"] {
                push(&mut out, "pan", vec![tr(), ("side", Value::from(side)), ("amount", Value::from(amount))]);
            }
        }
        push(&mut out, "swap_sound", vec![tr()]);
        for so in &sounds {
            push(&mut out, "swap_sound", vec![tr(), ("sound", Value::from(so.as_str()))]);
        }
        for &tm in &times {
            push(&mut out, "cut_track", vec![tr(), ("from", Value::from(mmss(tm)))]);
        }
    }
    for way in ["faster", "slower"] {
        push(&mut out, "set_tempo", vec![("way", Value::from(way))]);
    }
    for b in signed(&bpms) {
        push(&mut out, "set_tempo", vec![("by_bpm", num(b))]);
        if b > 0.0 {
            push(&mut out, "set_tempo", vec![("bpm", num(b))]);
        }
    }
    for k in &keys {
        push(&mut out, "set_key", vec![("key", Value::from(k.as_str()))]);
    }
    for name in ["undo", "redo"] {
        push(&mut out, name, vec![]);
        for &c in &counts {
            push(&mut out, name, vec![("count", num(c))]);
        }
    }
    for c in &changes {
        push(&mut out, "go_back", vec![("change", Value::from(c.as_str()))]);
    }
    for a in &about {
        push(&mut out, "ask", vec![("about", Value::from(a.as_str()))]);
        for t in &tracks {
            push(&mut out, "ask", vec![("about", Value::from(a.as_str())), ("tracks", Value::from(t.as_str()))]);
        }
        for se in &sections {
            push(&mut out, "ask", vec![("about", Value::from(a.as_str())), ("section", Value::from(se.as_str()))]);
        }
    }
    // the written call is the one that did not stand
    if let Some(w) = written {
        let w: Option<Value> = serde_json::from_str(w).ok();
        out.retain(|o| w.is_none() || serde_json::from_str::<Value>(o).ok() != w);
    }
    out.truncate(OPTIONS);
    Some(out)
}

/// whether `call` and `query` agree on their numbers: every number the call gives is one the request says (its sign
/// aside; a time as the request's minutes and seconds; a zero only where the request takes something off, "kill the
/// reverb"), and every number the request says the call gives, as a number, a time or in its words ("the 808 toms")
fn numbers_said(query: &str, call: &Call) -> bool {
    let said = crate::ask::numbers(query);
    let lower = query.to_lowercase();
    const OFF: &[&str] = &["off", "kill", "no", "none", "remove", "dry", "zero", "without", "nothing", "rid", "drop"];
    let off = lower.split(|c: char| !c.is_alphanumeric()).any(|w| OFF.contains(&w));
    let given: Vec<f64> = call
        .arguments
        .iter()
        .filter_map(|(k, v)| match (k.as_str(), v) {
            ("from", Value::String(t)) => {
                let (m, s) = t.split_once(':')?;
                Some(60.0 * m.trim().parse::<f64>().ok()? + s.trim().parse::<f64>().ok()?)
            }
            (_, v) => v.as_f64().map(f64::abs),
        })
        .collect();
    let words: String = call.arguments.values().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
    let near = |a: f64, b: f64| (a - b).abs() < 0.5;
    let each_given = given.iter().all(|&g| (g.abs() < 1e-9 && off) || said.iter().any(|n| near(n.value.abs(), g)));
    let each_said = said.iter().all(|n| {
        let v = n.value.abs();
        given.iter().any(|&g| near(g, v)) || (v.fract() == 0.0 && words.contains(&format!("{}", v as i64)))
    });
    each_given && each_said
}

/// Whether the model's completion `text` is an explicit "no tool" (`<tool_call>[]</tool_call>`): its decision that the
/// words ask for no change. Where the model reads first, it stands, and what the readings and the rules made of the
/// words is dropped (measured on a sealed round: 81.5% to 82.3% read right, no more wrong changes).
pub fn says_none(text: &str) -> bool {
    text.split_once("<tool_call>")
        .and_then(|(_, rest)| rest.split_once("</tool_call>"))
        .is_some_and(|(inner, _)| inner.trim() == "[]")
}

/// The first call in the model's completion `text` for `query`, between its markers; none when it calls nothing, when
/// the call does not fit its tool, when its reasoning quotes no words of the request or words the request does not
/// say, or when it names tracks, a sound, a change or a section by words the request does not say, as a model guessing
/// does.
pub fn read(query: &str, text: &str) -> Option<Call> {
    let payload = needle_infer::v3_engine::extract_tool_call(text)?;
    let mut call = serde_json::from_str::<Vec<Call>>(&payload).ok()?.into_iter().next()?;
    // an argument given as null is one not given
    call.arguments.retain(|_, v| !v.is_null());
    let reasoning = needle_infer::v3_engine::V3Engine::reasoning(text)?;
    let asked: Vec<String> = query.split_whitespace().map(word).collect();
    let quoted: Vec<&str> = quotes(reasoning).collect();
    let said = !quoted.is_empty() && quoted.iter().all(|q| says(&asked, q));
    // the tracks, a sound, a change and a section are named in the request's own words, as every lesson names them, a
    // word typed with a slip read as the word meant ("kcik" names the kick) and a number said in words written in digits
    // ("chorus seven" names chorus 7): a name with a word the request does not say ("to objects" for "pad to -10 db")
    // is a guess (a key may be spelt otherwise, "Eb" for "e flat")
    let same = |a: &str, w: &str| slip_of(a, w) || count_of(a).is_some_and(|n| count_of(w) == Some(n));
    let named = |v: &str| v.split_whitespace().map(word).all(|w| asked.iter().any(|a| same(a, &w)));
    let grounded = ["tracks", "sound", "change", "section"]
        .iter()
        .all(|k| call.arguments.get(*k).and_then(Value::as_str).is_none_or(named));
    (said && grounded && fits(&call)).then_some(call)
}

/// a whole number up to twenty, in digits or in words ("7", "seven"), as a section's number is said
fn count_of(w: &str) -> Option<u32> {
    w.parse().ok().or_else(|| NUMBERS.iter().position(|n| *n == w).and_then(|i| u32::try_from(i).ok()))
}

/// whether `typed` is `meant` itself, or `meant` typed with one slip of a finger as the lessons make them (`slipped`):
/// two letters side by side swapped, one left out or doubled, or one struck for another, in a word of four letters or
/// more and never its first
fn slip_of(typed: &str, meant: &str) -> bool {
    if typed == meant {
        return true;
    }
    let (t, m): (Vec<char>, Vec<char>) = (typed.chars().collect(), meant.chars().collect());
    if m.len() < 4 || t.first() != m.first() {
        return false;
    }
    if t.len() == m.len() {
        let differ: Vec<usize> = (0..t.len()).filter(|&i| t[i] != m[i]).collect();
        return match differ[..] {
            [_] => true,
            [i, j] => j == i + 1 && t[i] == m[j] && t[j] == m[i],
            _ => false,
        };
    }
    let (long, short) = if t.len() > m.len() { (&t, &m) } else { (&m, &t) };
    if long.len() != short.len() + 1 {
        return false;
    }
    let at = (0..short.len()).find(|&i| long[i] != short[i]).unwrap_or(short.len());
    long[at + 1..] == short[at..]
}

/// the arguments a call names in the request's own words (`read` refuses a call that names them otherwise)
pub(crate) const GROUNDED: [&str; 4] = ["tracks", "sound", "change", "section"];

/// What a call may write in an argument it names in the request's own words, as the decoding writes it a token at a
/// time: the request's words, a number it says in words in digits and one in digits in words, and a word it typed with
/// a slip as the word meant where that is a word (ludwie's or English: "kcik" may be the kick, "tom_lo" is not
/// "tom_loo"). A model reaching for a word the request does not say ("loose" for "low tom") then takes the likeliest one
/// it does, rather than writing a call `read` refuses.
pub(crate) struct Grounding {
    words: Vec<String>,
}

impl Grounding {
    pub(crate) fn of(query: &str) -> Grounding {
        let mut words = std::collections::BTreeSet::new();
        for a in query.split_whitespace().map(word) {
            if let Some(n) = count_of(&a) {
                words.insert(n.to_string());
                words.extend(NUMBERS.get(n as usize).map(|w| w.to_string()));
            }
            // a word of four letters or more may have been typed with a slip, as the typo reader reads them
            if a.chars().count() >= 4 {
                words.extend(slips_of(&a).into_iter().filter(|m| crate::typos::a_word(m)));
            }
            words.insert(a);
        }
        Grounding { words: words.into_iter().collect() }
    }

    /// whether `w`, a whole word of an argument, is one `read` takes
    fn names(&self, w: &str) -> bool {
        self.words.contains(&word(w))
    }

    /// whether `w`, the start of a word of an argument, may still become one
    fn starts(&self, w: &str) -> bool {
        let w = word(w);
        w.is_empty() || self.words.iter().any(|x| x.starts_with(&w))
    }

    /// whether a token's `bytes`, after the argument `typed` so far, keep it words `read` takes: each whole word one,
    /// the last still the start of one, single spaces between them, and the argument closed only when it holds one
    pub(crate) fn continues(&self, typed: &str, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return false;
        }
        let s = format!("{typed}{}", String::from_utf8_lossy(bytes));
        let (body, closed) = match s.find('"') {
            Some(i) => (&s[..i], true),
            None => (s.as_str(), false),
        };
        if body.contains(['\\', '\n']) || (closed && body.trim().is_empty()) {
            return false;
        }
        let words: Vec<&str> = body.split(' ').collect();
        words.iter().enumerate().all(|(i, w)| {
            if i + 1 == words.len() && !closed {
                // the word being written, or nothing yet after a space (though never two spaces, nor one first)
                if w.is_empty() { i == 0 || !words[i - 1].is_empty() } else { self.starts(w) }
            } else {
                !w.is_empty() && self.names(w)
            }
        })
    }
}

/// Every word `slip_of` takes for the typed word `typed`: `typed` with one letter struck for another, one more, one
/// fewer, or two side by side swapped, never its first, in a word of four letters or more.
fn slips_of(typed: &str) -> Vec<String> {
    let t: Vec<char> = typed.chars().collect();
    let mut out = Vec::new();
    if t.is_empty() {
        return out;
    }
    let mut keep = |m: Vec<char>| {
        if m.len() >= 4 && m != t {
            out.push(m.into_iter().collect());
        }
    };
    for i in 1..=t.len() {
        for c in 'a'..='z' {
            if i < t.len() {
                let mut m = t.clone();
                m[i] = c;
                keep(m);
            }
            let mut m = t.clone();
            m.insert(i, c);
            keep(m);
        }
        if i < t.len() {
            let mut m = t.clone();
            m.remove(i);
            keep(m);
        }
        if i + 1 < t.len() {
            let mut m = t.clone();
            m.swap(i, i + 1);
            keep(m);
        }
    }
    out
}

/// the whole numbers up to twenty in words, as requests and sections say them
const NUMBERS: [&str; 21] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
];

/// the words a line of reasoning quotes, each clause `'words' -> what they give`
fn quotes(reasoning: &str) -> impl Iterator<Item = &str> {
    reasoning.split("; ").filter_map(|clause| Some(clause.trim().strip_prefix('\'')?.split_once("' ->")?.0))
}

/// whether the request says every word of the quote, a phrase split around what it acts on ("slow the whole thing
/// down" says 'slow down') or turned about ("turn off the delay" says 'delay off') as well
fn says(asked: &[String], quote: &str) -> bool {
    quote.split_whitespace().map(word).all(|q| asked.contains(&q))
}

/// a word as a quote and a request are matched by: in lower case, without the marks round it, and without the "'s" of
/// a possessive ("the snare's sound" says 'the snare')
fn word(w: &str) -> String {
    let w = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    w.strip_suffix("'s").or_else(|| w.strip_suffix("\u{2019}s")).map_or(w.clone(), str::to_string)
}

/// whether `call` names one of the tools and gives what it requires, each argument one of its parameters, of its
/// type, and among its values when it has a few
fn fits(call: &Call) -> bool {
    static TOOLED: LazyLock<Vec<Value>> = LazyLock::new(|| serde_json::from_str(TOOLS).unwrap_or_default());
    let Some(tool) = TOOLED.iter().find(|t| t["name"] == call.name.as_str()) else { return false };
    let parameters = &tool["parameters"];
    let required = parameters["required"].as_array().map(Vec::as_slice).unwrap_or_default();
    required.iter().all(|k| k.as_str().is_some_and(|k| call.arguments.contains_key(k)))
        && call.arguments.iter().all(|(k, v)| {
            let p = &parameters["properties"][k];
            match p["type"].as_str() {
                Some("integer") => {
                    number(v).is_some_and(|n| n.fract() == 0.0 && p["minimum"].as_f64().is_none_or(|m| n >= m))
                }
                Some("number") => number(v).is_some(),
                Some("string") => v.as_str().is_some_and(|s| {
                    !s.trim().is_empty() && p["enum"].as_array().is_none_or(|values| values.iter().any(|e| e == s))
                }),
                _ => false,
            }
        })
}

/// a number, written as one or as words that are one ("7", "40%")
fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim_end_matches('%').trim().parse().ok())
}

/// A call said again in the words the readings read, which then find in the song what it names; none for a call of
/// no tool, or one without what it needs.
pub fn said(call: &Call) -> Option<String> {
    let a = &call.arguments;
    let text = |k: &str| a.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let num = |k: &str| a.get(k).and_then(number);
    let n = |x: f64| if x.fract() == 0.0 { format!("{x:.0}") } else { format!("{x}") };
    let tracks = || text("tracks");
    Some(match call.name.as_str() {
        "undo" => format!("undo the last {} changes", n(num("count").unwrap_or(1.0).max(1.0))),
        "redo" => format!("redo the last {}", n(num("count").unwrap_or(1.0).max(1.0))),
        "go_back" => format!("go back to before {}", text("change")?),
        "set_volume" => {
            let t = tracks()?;
            // a call that says which way and how far goes that way (the written ways write `quieter` with an amount
            // and no sign); with no way said, the amount's sign does
            match (num("to_db"), num("by_db"), text("way")) {
                (Some(v), _, _) => format!("set {t} to {} db", n(v)),
                (_, Some(b), Some("quieter")) => format!("turn {t} down by {} db", n(b.abs())),
                (_, Some(b), Some("louder")) => format!("turn {t} up by {} db", n(b.abs())),
                (_, Some(b), _) if b < 0.0 => format!("turn {t} down by {} db", n(-b)),
                (_, Some(b), _) => format!("turn {t} up by {} db", n(b)),
                (_, _, Some("quieter")) => format!("make {t} quieter"),
                _ => format!("make {t} louder"),
            }
        }
        name @ ("set_drive" | "set_reverb" | "set_delay") => {
            let t = tracks()?;
            let fx = &name[4..];
            match (num("to_percent"), text("way")) {
                (Some(v), _) if v <= 0.0 => format!("remove the {fx} from {t}"),
                (Some(v), _) => format!("set the {fx} on {t} to {}%", n(v.min(100.0))),
                (_, Some("less")) => format!("less {fx} on {t}"),
                _ => format!("more {fx} on {t}"),
            }
        }
        "pan" => {
            let t = tracks()?;
            match (text("side")?, text("amount")) {
                ("center", _) => format!("center {t}"),
                (side, Some(amount)) => format!("pan {t} {amount} {side}"),
                (side, None) => format!("pan {t} {side}"),
            }
        }
        // as with a track's level: the way said, then the amount's sign
        "set_tempo" => match (num("bpm"), num("by_bpm"), text("way")) {
            (Some(b), _, _) => format!("set the tempo to {}", n(b)),
            (_, Some(b), Some("slower")) => format!("slow it down by {} bpm", n(b.abs())),
            (_, Some(b), Some("faster")) => format!("speed it up by {} bpm", n(b.abs())),
            (_, Some(b), _) if b < 0.0 => format!("slow it down by {} bpm", n(-b)),
            (_, Some(b), _) => format!("speed it up by {} bpm", n(b)),
            (_, _, Some("slower")) => "slow it down".into(),
            _ => "make it faster".into(),
        },
        "set_key" => format!("change the key to {}", text("key")?),
        "swap_sound" => match text("sound") {
            Some(sound) => format!("swap {} for {}", tracks()?, with_article(sound)),
            None => format!("try a different sound for {}", tracks()?),
        },
        "cut_track" => format!("cut {} from {}", tracks()?, text("from")?),
        "mute" => format!("mute {}", tracks()?),
        "unmute" => format!("unmute {}", tracks()?),
        "solo" => format!("solo {}", tracks()?),
        "remove_track" => format!("remove {} from the song", tracks()?),
        "ask" => asked(text("about")?, tracks(), text("section"))?,
        _ => return None,
    })
}

/// A question the model read, said again as the question `tell` answers from the song: what it is about, of the
/// tracks or the section it names; none for one about tracks that names none.
fn asked(about: &str, tracks: Option<&str>, section: Option<&str>) -> Option<String> {
    Some(match (about, section) {
        ("volume", _) => format!("what's the volume of {}", tracks?),
        (fx @ ("reverb" | "delay" | "drive"), _) => format!("how much {fx} is on {}", tracks?),
        ("pan", _) => format!("where is {} panned", tracks?),
        ("sound", _) => format!("what sound is {}", tracks?),
        // of no track, which tracks are
        ("muted", _) => tracks.map_or_else(|| "what's muted".to_string(), |t| format!("is {t} muted")),
        ("where", Some(s)) => format!("does {} play in {s}", tracks?),
        ("where", None) => format!("where does {} play", tracks?),
        ("playing", Some(s)) => format!("what plays in {s}"),
        ("playing", None) => "which tracks are playing".to_string(),
        ("length", Some(s)) => format!("how long is {s}"),
        ("length", None) => "how long is the song".to_string(),
        ("key", _) => "what key is it in".to_string(),
        ("tempo", _) => "what tempo is it at".to_string(),
        ("genre", _) => "what genre is it".to_string(),
        ("tracks", _) => "what tracks are there".to_string(),
        ("sections", _) => "what sections are there".to_string(),
        ("loudest", _) => "which track is the loudest".to_string(),
        ("quietest", _) => "which track is the quietest".to_string(),
        ("title", _) => "what's the song called".to_string(),
        ("details", _) => format!("tell me about {}", tracks?),
        _ => return None,
    })
}

/// "a pluck", "an organ", and a sound said with its own article as it is
fn with_article(sound: &str) -> String {
    let lower = sound.to_lowercase();
    if ["a ", "an ", "the ", "some "].iter().any(|a| lower.starts_with(a)) {
        return sound.to_string();
    }
    let vowel = lower.starts_with(['a', 'e', 'i', 'o', 'u']) || lower.starts_with("8");
    format!("{} {sound}", if vowel { "an" } else { "a" })
}

/// Lessons made from many ways of saying each thing a request can ask, `each` of every way with other tracks and
/// values (a way with nothing to fill said again as often, so that each way weighs the same), and the requests no
/// tool serves; the same for the same `seed`.
pub fn lessons(seed: u64, each: usize) -> Vec<Lesson> {
    marked_lessons(seed, each).into_iter().map(|(lesson, _)| lesson).collect()
}

/// `lessons`, each with whether a slip of a finger was typed into it (`slipped`)
pub fn marked_lessons(seed: u64, each: usize) -> Vec<(Lesson, bool)> {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut out: Vec<(Lesson, bool)> = Vec::new();
    for way in WAYS.iter().chain(MORE).chain(CASUAL).chain(QUESTIONS).chain(QUESTIONS_MORE) {
        for _ in 0..each {
            let fill = Fill::draw(&mut rng);
            let query = framed(fill.put(way.say), way.tool == "ask", &mut rng);
            let mut arguments = Map::new();
            for (k, v) in way.args {
                arguments.insert(k.to_string(), fill.value(v));
            }
            let call = Call { name: way.tool.to_string(), arguments };
            out.push(slipped(Lesson { query, answers: vec![call], reasoning: fill.put(way.why) }, &mut rng));
        }
    }
    for named in NAMED {
        for say in named.says {
            for _ in 0..each.div_ceil(4) {
                let fill = Fill::draw(&mut rng);
                let query = framed(fill.put(say), false, &mut rng);
                let mut arguments = Map::new();
                for (k, v) in named.args {
                    arguments.insert(k.to_string(), fill.value(v));
                }
                let call = Call { name: named.tool.to_string(), arguments };
                let lesson = Lesson { query, answers: vec![call], reasoning: fill.put(&named_why(say, named.gives)) };
                out.push(slipped(lesson, &mut rng));
            }
        }
    }
    // the ways other writers wrote (`WRITTEN`), half as many times each as the ways above: a request a tool serves as
    // they are, and one no tool serves among the requests that call nothing
    let mut unserved = Vec::new();
    for way in written() {
        for _ in 0..each.div_ceil(2) {
            let fill = Fill::draw(&mut rng);
            if way.tool == "none" {
                unserved.push(framed(fill.put(&way.say), way.say.ends_with('?'), &mut rng));
                continue;
            }
            let query = framed(fill.put(&way.say), way.tool == "ask", &mut rng);
            let arguments = way.args.iter().filter_map(|(k, v)| Some((k.clone(), fill.value(v.as_str()?)))).collect();
            let call = Call { name: way.tool.clone(), arguments };
            out.push(slipped(Lesson { query, answers: vec![call], reasoning: fill.put(&way.why) }, &mut rng));
        }
    }
    // requests no tool serves, up to one in eight: the studio's actions, talk, and what is asked not to be done
    let nothing =
        |query: String| Lesson { query, answers: Vec::new(), reasoning: "No tool serves this request.".into() };
    let mut idle: Vec<Lesson> = NOTHING.iter().map(|q| nothing(q.to_string())).collect();
    let wanted = out.len() / 7;
    for _ in 0..wanted * 3 {
        if idle.len() >= wanted.max(NOTHING.len()) {
            break;
        }
        let fill = Fill::draw(&mut rng);
        let query = fill.put(rng.pick(NOT_ASKED));
        if !idle.iter().any(|l| l.query == query) {
            idle.push(nothing(query));
        }
    }
    for query in unserved {
        if !idle.iter().any(|l| l.query == query) {
            idle.push(nothing(query));
        }
    }
    out.extend(idle.into_iter().map(|lesson| (lesson, false)));
    // no lesson is a request or a question the evals measure on (`rounds::held_out`): a fill or a slip that makes one
    // word for word is left out, so that the rounds measure what was never taught
    let held = crate::rounds::held_out();
    out.into_iter()
        .map(|(lesson, slipped)| (consistent(lesson), slipped))
        .filter(|(l, _)| !held.contains(&l.query.trim().to_lowercase()))
        .collect()
}

/// More questions about the song, the ways of asking the first ones did not teach: a word alone and a question mark,
/// a possessive, whether a track is on or off, a section beside a track, and more words for what a question asks.
const QUESTIONS_MORE: &[Way] = &[
    way("level of {t}?", "ask", &[("about", "volume"), T], "'level' -> volume; '{t}' -> tracks"),
    way("what's {t}'s level", "ask", &[("about", "volume"), T], "'level' -> volume; '{t}' -> tracks"),
    way("{t}'s volume right now", "ask", &[("about", "volume"), T], "'volume' -> volume; '{t}' -> tracks"),
    way("is {t} quiet", "ask", &[("about", "volume"), T], "'quiet' -> volume; '{t}' -> tracks"),
    way("how quiet is {t}", "ask", &[("about", "volume"), T], "'how quiet' -> volume; '{t}' -> tracks"),
    way("what db is {t} at", "ask", &[("about", "volume"), T], "'db' -> volume; '{t}' -> tracks"),
    way("{t} gain?", "ask", &[("about", "volume"), T], "'gain' -> volume; '{t}' -> tracks"),
    way("give me {t}'s level", "ask", &[("about", "volume"), T], "'level' -> volume; '{t}' -> tracks"),
    way("how reverby is {t}", "ask", &[("about", "reverb"), T], "'reverby' -> reverb; '{t}' -> tracks"),
    way("how much room is on {t}", "ask", &[("about", "reverb"), T], "'room' -> reverb; '{t}' -> tracks"),
    way("what's the reverb level on {t}", "ask", &[("about", "reverb"), T], "'reverb' -> reverb; '{t}' -> tracks"),
    way("is {t} wet or dry", "ask", &[("about", "reverb"), T], "'wet or dry' -> reverb; '{t}' -> tracks"),
    way("{t} reverb level?", "ask", &[("about", "reverb"), T], "'reverb' -> reverb; '{t}' -> tracks"),
    way("{t}'s delay?", "ask", &[("about", "delay"), T], "'delay' -> delay; '{t}' -> tracks"),
    way("is {t} echoing", "ask", &[("about", "delay"), T], "'echoing' -> delay; '{t}' -> tracks"),
    way("what's the echo like on {t}", "ask", &[("about", "delay"), T], "'echo' -> delay; '{t}' -> tracks"),
    way("delay amount on {t}", "ask", &[("about", "delay"), T], "'delay' -> delay; '{t}' -> tracks"),
    way("how dirty is {t}", "ask", &[("about", "drive"), T], "'dirty' -> drive; '{t}' -> tracks"),
    way("how crunchy is {t}", "ask", &[("about", "drive"), T], "'crunchy' -> drive; '{t}' -> tracks"),
    way("is there drive on {t}", "ask", &[("about", "drive"), T], "'drive' -> drive; '{t}' -> tracks"),
    way("{t}'s distortion?", "ask", &[("about", "drive"), T], "'distortion' -> drive; '{t}' -> tracks"),
    way("how much grit does {t} have", "ask", &[("about", "drive"), T], "'grit' -> drive; '{t}' -> tracks"),
    way("{t} pan?", "ask", &[("about", "pan"), T], "'pan' -> pan; '{t}' -> tracks"),
    way("is {t} on the left", "ask", &[("about", "pan"), T], "'left' -> pan; '{t}' -> tracks"),
    way("is {t} centered", "ask", &[("about", "pan"), T], "'centered' -> pan; '{t}' -> tracks"),
    way("where's {t} in the stereo image", "ask", &[("about", "pan"), T], "'stereo image' -> pan; '{t}' -> tracks"),
    way("{t}'s panning", "ask", &[("about", "pan"), T], "'panning' -> pan; '{t}' -> tracks"),
    way("what is {t}", "ask", &[("about", "sound"), T], "'what is' -> sound; '{t}' -> tracks"),
    way("which synth is {t}", "ask", &[("about", "sound"), T], "'synth' -> sound; '{t}' -> tracks"),
    way("{t}'s preset?", "ask", &[("about", "sound"), T], "'preset' -> sound; '{t}' -> tracks"),
    way("what does {t} use", "ask", &[("about", "sound"), T], "'use' -> sound; '{t}' -> tracks"),
    way("is {t} silent", "ask", &[("about", "muted"), T], "'silent' -> muted; '{t}' -> tracks"),
    way("is {t} off", "ask", &[("about", "muted"), T], "'off' -> muted; '{t}' -> tracks"),
    way("is {t} on", "ask", &[("about", "muted"), T], "'on' -> muted; '{t}' -> tracks"),
    way("{t} muted?", "ask", &[("about", "muted"), T], "'muted' -> muted; '{t}' -> tracks"),
    way("did i mute {t}", "ask", &[("about", "muted"), T], "'mute' -> muted; '{t}' -> tracks"),
    way("which sections have {t}", "ask", &[("about", "where"), T], "'which sections' -> where; '{t}' -> tracks"),
    way("where is {t} playing", "ask", &[("about", "where"), T], "'where' -> where; '{t}' -> tracks"),
    way("what parts of the song have {t}", "ask", &[("about", "where"), T], "'what parts' -> where; '{t}' -> tracks"),
    way("how long is it", "ask", &[("about", "length")], "'how long' -> length"),
    way("song duration?", "ask", &[("about", "length")], "'duration' -> length"),
    way("what's the duration", "ask", &[("about", "length")], "'duration' -> length"),
    way("major or minor?", "ask", &[("about", "key")], "'major or minor' -> key"),
    way("in what key", "ask", &[("about", "key")], "'key' -> key"),
    way("key of the song?", "ask", &[("about", "key")], "'key' -> key"),
    way("what key's the song in", "ask", &[("about", "key")], "'key' -> key"),
    way("how fast are we going", "ask", &[("about", "tempo")], "'how fast' -> tempo"),
    way("what's the speed", "ask", &[("about", "tempo")], "'speed' -> tempo"),
    way("how many bpm", "ask", &[("about", "tempo")], "'bpm' -> tempo"),
    way("is the song fast", "ask", &[("about", "tempo")], "'fast' -> tempo"),
    way("which genre is it", "ask", &[("about", "genre")], "'genre' -> genre"),
    way("genre?", "ask", &[("about", "genre")], "'genre' -> genre"),
    way("what are we making", "ask", &[("about", "genre")], "'what are we making' -> genre"),
    way("what's in the mix", "ask", &[("about", "tracks")], "'what's in the mix' -> tracks"),
    way("how many instruments are there", "ask", &[("about", "tracks")], "'how many instruments' -> tracks"),
    way("which tracks do we have", "ask", &[("about", "tracks")], "'which tracks' -> tracks"),
    way("what's the song's structure", "ask", &[("about", "sections")], "'structure' -> sections"),
    way("how many sections", "ask", &[("about", "sections")], "'how many sections' -> sections"),
    way("list the sections", "ask", &[("about", "sections")], "'list the sections' -> sections"),
    way("what's the loudest track", "ask", &[("about", "loudest")], "'loudest' -> loudest"),
    way("what's loudest", "ask", &[("about", "loudest")], "'loudest' -> loudest"),
    way("which is the quietest instrument", "ask", &[("about", "quietest")], "'quietest' -> quietest"),
    way("what's the least loud track", "ask", &[("about", "quietest")], "'least loud' -> quietest"),
    way(
        "do we hear {t} in {section}",
        "ask",
        &[("about", "where"), T, ("section", "{section}")],
        "'hear in' -> where; '{t}' -> tracks; '{section}' -> section",
    ),
    way(
        "does {section} have {t}",
        "ask",
        &[("about", "where"), T, ("section", "{section}")],
        "'does have' -> where; '{section}' -> section; '{t}' -> tracks",
    ),
    way(
        "is {t} part of {section}",
        "ask",
        &[("about", "where"), T, ("section", "{section}")],
        "'part of' -> where; '{t}' -> tracks; '{section}' -> section",
    ),
    way(
        "who plays in {section}",
        "ask",
        &[("about", "playing"), ("section", "{section}")],
        "'who plays' -> playing; '{section}' -> section",
    ),
    way(
        "what do we have in {section}",
        "ask",
        &[("about", "playing"), ("section", "{section}")],
        "'what do we have' -> playing; '{section}' -> section",
    ),
    way(
        "what's happening in {section}",
        "ask",
        &[("about", "playing"), ("section", "{section}")],
        "'happening' -> playing; '{section}' -> section",
    ),
    way(
        "which instruments play during {section}",
        "ask",
        &[("about", "playing"), ("section", "{section}")],
        "'which instruments play' -> playing; '{section}' -> section",
    ),
    way(
        "what's inside {section}",
        "ask",
        &[("about", "playing"), ("section", "{section}")],
        "'what's inside' -> playing; '{section}' -> section",
    ),
    way(
        "{section} length?",
        "ask",
        &[("about", "length"), ("section", "{section}")],
        "'length' -> length; '{section}' -> section",
    ),
    way(
        "how many bars in {section}",
        "ask",
        &[("about", "length"), ("section", "{section}")],
        "'how many bars' -> length; '{section}' -> section",
    ),
    way(
        "how long does {section} run",
        "ask",
        &[("about", "length"), ("section", "{section}")],
        "'how long' -> length; '{section}' -> section",
    ),
];

/// A thing a request asks, by every way of naming it: the tool and its arguments, what the words give, and the words,
/// each with `{t}` where the tracks go (and the slots of `Fill`). Each way is a lesson of its own, whose reasoning quotes
/// the words that name what is asked, apart from the tracks, then the tracks.
struct Named {
    tool: &'static str,
    args: &'static [(&'static str, &'static str)],
    gives: &'static str,
    says: &'static [&'static str],
}

/// What requests ask, each by every word for it and in the shapes a request takes round a track: the reverb by
/// "verb", "room" or "space", a track hushed, ditched or left on its own, a number up, down or to.
const NAMED: &[Named] = &[
    Named {
        tool: "set_volume",
        args: &[T, ("way", "louder")],
        gives: "louder",
        says: &[
            "turn up {t}",
            "turn {t} up",
            "bring up {t}",
            "bring {t} up",
            "boost {t}",
            "raise {t}",
            "lift {t}",
            "push {t} up",
            "crank up {t}",
            "crank {t} up",
            "pump up {t}",
            "bump up {t}",
            "bump {t} up",
            "nudge {t} up",
            "beef up {t}",
            "amp up {t}",
            "juice {t}",
            "{t} louder",
            "{t} up a bit",
            "{t} up a notch",
            "{t} is too quiet",
            "{t} is barely audible",
            "{t} is getting buried",
            "{t} is buried",
            "{t} is lost in the mix",
            "{t} needs to come up",
            "i can't hear {t}",
            "{t} is too soft",
            "more {t}",
            "more of {t}",
            "give me more {t}",
            "{t} needs more volume",
            "{t} could be louder",
            "make {t} a touch louder",
            "{t} should be louder",
            "bring {t} forward",
            "{t} more present",
            "turn the volume of {t} up",
            "louder {t}",
        ],
    },
    Named {
        tool: "set_volume",
        args: &[T, ("way", "quieter")],
        gives: "quieter",
        says: &[
            "turn down {t}",
            "turn {t} down",
            "bring down {t}",
            "bring {t} down",
            "lower {t}",
            "reduce {t}",
            "pull down {t}",
            "pull {t} down",
            "pull {t} back",
            "back off {t}",
            "back {t} off",
            "tame {t}",
            "soften {t}",
            "duck {t}",
            "dial back {t}",
            "dial {t} back",
            "take {t} down a notch",
            "{t} quieter",
            "{t} down a bit",
            "{t} is too loud",
            "{t} is way too loud",
            "{t} is too hot",
            "{t} is too much",
            "{t} is drowning everything out",
            "{t} is overpowering",
            "{t} is too in your face",
            "less {t}",
            "a bit less {t}",
            "{t} could be quieter",
            "{t} should be quieter",
            "make {t} softer",
            "{t} is sticking out",
            "sit {t} back",
            "tuck {t} in",
            "turn the volume of {t} down",
            "quieter {t}",
            "{t} is masking everything",
        ],
    },
    Named {
        tool: "set_volume",
        args: &[T, ("by_db", "{n}")],
        gives: "by_db {n#}",
        says: &[
            "{t} up {n} db",
            "{t} +{n#}",
            "{t} +{n#} db",
            "{t} +{n#}db",
            "raise {t} by {n} db",
            "boost {t} by {n} db",
            "add {n} db to {t}",
            "{t} {n} db louder",
            "bring {t} up {n} db",
            "turn {t} up {n} decibels",
            "give {t} {n} more decibels",
            "push {t} up by {n} db",
            "{t} louder by {n} db",
        ],
    },
    Named {
        tool: "set_volume",
        args: &[T, ("by_db", "-{n}")],
        gives: "by_db -{n#}",
        says: &[
            "{t} down {n} db",
            "{t} -{n#}",
            "{t} -{n#} db",
            "{t} -{n#}db",
            "lower {t} by {n} db",
            "drop {t} by {n} db",
            "take {n} db off {t}",
            "{t} {n} db quieter",
            "bring {t} down {n} db",
            "turn {t} down {n} decibels",
            "cut {n} db from {t}",
            "pull {t} down by {n} db",
            "knock {t} down {n} db",
            "{t} minus {n} db",
            "reduce {t} by {n} decibels",
        ],
    },
    Named {
        tool: "set_volume",
        args: &[T, ("to_db", "{db}")],
        gives: "to_db {db}",
        says: &[
            "{t} to {db} db",
            "{t} at {db} db",
            "set {t} at {db}",
            "put {t} at {db} db",
            "level of {t} to {db}",
            "{t} level {db}",
            "{t} volume to {db} db",
            "make {t} sit at {db} db",
        ],
    },
    Named {
        tool: "set_reverb",
        args: &[T, ("way", "more")],
        gives: "more",
        says: &[
            "add a bit of reverb to {t}",
            "add a little ambience to {t}",
            "wash {t} in reverb",
            "more reverb on {t}",
            "add reverb to {t}",
            "{t} needs more reverb",
            "give {t} more reverb",
            "put some reverb on {t}",
            "a touch more reverb on {t}",
            "crank the reverb on {t}",
            "more verb on {t}",
            "add verb to {t}",
            "{t} needs more verb",
            "give {t} more verb",
            "put some verb on {t}",
            "a touch more verb on {t}",
            "crank the verb on {t}",
            "more reverberation on {t}",
            "add reverberation to {t}",
            "{t} needs more reverberation",
            "give {t} more reverberation",
            "put some reverberation on {t}",
            "a touch more reverberation on {t}",
            "crank the reverberation on {t}",
            "more room on {t}",
            "add room to {t}",
            "{t} needs more room",
            "give {t} more room",
            "put some room on {t}",
            "a touch more room on {t}",
            "crank the room on {t}",
            "more space on {t}",
            "add space to {t}",
            "{t} needs more space",
            "give {t} more space",
            "put some space on {t}",
            "a touch more space on {t}",
            "crank the space on {t}",
            "more ambience on {t}",
            "add ambience to {t}",
            "{t} needs more ambience",
            "give {t} more ambience",
            "put some ambience on {t}",
            "a touch more ambience on {t}",
            "crank the ambience on {t}",
            "more hall on {t}",
            "add hall to {t}",
            "{t} needs more hall",
            "give {t} more hall",
            "put some hall on {t}",
            "a touch more hall on {t}",
            "crank the hall on {t}",
            "make {t} wet",
            "{t} more wet",
            "make {t} wetter",
            "{t} wetter",
            "make {t} washy",
            "{t} more washy",
            "make {t} roomy",
            "{t} more roomy",
            "make {t} spacious",
            "{t} more spacious",
            "make {t} distant",
            "{t} more distant",
            "make {t} lush",
            "{t} more lush",
        ],
    },
    Named {
        tool: "set_reverb",
        args: &[T, ("way", "less")],
        gives: "less",
        says: &[
            "less reverb on {t}",
            "take some reverb off {t}",
            "{t} has too much reverb",
            "too much reverb on {t}",
            "turn down the reverb on {t}",
            "back off the reverb on {t}",
            "less verb on {t}",
            "take some verb off {t}",
            "{t} has too much verb",
            "too much verb on {t}",
            "turn down the verb on {t}",
            "back off the verb on {t}",
            "less reverberation on {t}",
            "take some reverberation off {t}",
            "{t} has too much reverberation",
            "too much reverberation on {t}",
            "turn down the reverberation on {t}",
            "back off the reverberation on {t}",
            "less room on {t}",
            "take some room off {t}",
            "{t} has too much room",
            "too much room on {t}",
            "turn down the room on {t}",
            "back off the room on {t}",
            "less space on {t}",
            "take some space off {t}",
            "{t} has too much space",
            "too much space on {t}",
            "turn down the space on {t}",
            "back off the space on {t}",
            "less ambience on {t}",
            "take some ambience off {t}",
            "{t} has too much ambience",
            "too much ambience on {t}",
            "turn down the ambience on {t}",
            "back off the ambience on {t}",
            "less hall on {t}",
            "take some hall off {t}",
            "{t} has too much hall",
            "too much hall on {t}",
            "turn down the hall on {t}",
            "back off the hall on {t}",
            "make {t} dry",
            "{t} dry",
            "make {t} dryer",
            "{t} dryer",
            "make {t} drier",
            "{t} drier",
            "make {t} tighter",
            "{t} tighter",
            "make {t} closer",
            "{t} closer",
        ],
    },
    Named {
        tool: "set_reverb",
        args: &[T, ("to_percent", "0")],
        gives: "to_percent 0",
        says: &[
            "no reverb on {t}",
            "kill the reverb on {t}",
            "remove the reverb from {t}",
            "turn off the reverb on {t}",
            "{t} with no reverb",
            "no verb on {t}",
            "kill the verb on {t}",
            "remove the verb from {t}",
            "turn off the verb on {t}",
            "{t} with no verb",
            "no reverberation on {t}",
            "kill the reverberation on {t}",
            "remove the reverberation from {t}",
            "turn off the reverberation on {t}",
            "{t} with no reverberation",
            "no room on {t}",
            "kill the room on {t}",
            "remove the room from {t}",
            "turn off the room on {t}",
            "{t} with no room",
        ],
    },
    Named {
        tool: "set_reverb",
        args: &[T, ("to_percent", "{p}")],
        gives: "to_percent {p}",
        says: &[
            "reverb on {t} at {p} percent",
            "{t} reverb {p}%",
            "set the reverb on {t} to {p}%",
            "reverb {p} percent on {t}",
            "verb on {t} at {p} percent",
            "{t} verb {p}%",
            "set the verb on {t} to {p}%",
            "verb {p} percent on {t}",
            "reverberation on {t} at {p} percent",
            "{t} reverberation {p}%",
            "set the reverberation on {t} to {p}%",
            "reverberation {p} percent on {t}",
            "room on {t} at {p} percent",
            "{t} room {p}%",
            "set the room on {t} to {p}%",
            "room {p} percent on {t}",
        ],
    },
    Named {
        tool: "set_delay",
        args: &[T, ("way", "more")],
        gives: "more",
        says: &[
            "add a bit of delay to {t}",
            "add a little echo to {t}",
            "a bit more delay on {t}",
            "more delay on {t}",
            "add delay to {t}",
            "{t} needs more delay",
            "give {t} more delay",
            "put some delay on {t}",
            "a touch more delay on {t}",
            "crank the delay on {t}",
            "more echo on {t}",
            "add echo to {t}",
            "{t} needs more echo",
            "give {t} more echo",
            "put some echo on {t}",
            "a touch more echo on {t}",
            "crank the echo on {t}",
            "more echoes on {t}",
            "add echoes to {t}",
            "{t} needs more echoes",
            "give {t} more echoes",
            "put some echoes on {t}",
            "a touch more echoes on {t}",
            "crank the echoes on {t}",
            "more slapback on {t}",
            "add slapback to {t}",
            "{t} needs more slapback",
            "give {t} more slapback",
            "put some slapback on {t}",
            "a touch more slapback on {t}",
            "crank the slapback on {t}",
            "more repeats on {t}",
            "add repeats to {t}",
            "{t} needs more repeats",
            "give {t} more repeats",
            "put some repeats on {t}",
            "a touch more repeats on {t}",
            "crank the repeats on {t}",
            "make {t} echoey",
            "{t} more echoey",
            "make {t} delayed",
            "{t} more delayed",
        ],
    },
    Named {
        tool: "set_delay",
        args: &[T, ("way", "less")],
        gives: "less",
        says: &[
            "less delay on {t}",
            "take some delay off {t}",
            "{t} has too much delay",
            "too much delay on {t}",
            "turn down the delay on {t}",
            "back off the delay on {t}",
            "less echo on {t}",
            "take some echo off {t}",
            "{t} has too much echo",
            "too much echo on {t}",
            "turn down the echo on {t}",
            "back off the echo on {t}",
            "less echoes on {t}",
            "take some echoes off {t}",
            "{t} has too much echoes",
            "too much echoes on {t}",
            "turn down the echoes on {t}",
            "back off the echoes on {t}",
            "less slapback on {t}",
            "take some slapback off {t}",
            "{t} has too much slapback",
            "too much slapback on {t}",
            "turn down the slapback on {t}",
            "back off the slapback on {t}",
            "less repeats on {t}",
            "take some repeats off {t}",
            "{t} has too much repeats",
            "too much repeats on {t}",
            "turn down the repeats on {t}",
            "back off the repeats on {t}",
        ],
    },
    Named {
        tool: "set_delay",
        args: &[T, ("to_percent", "0")],
        gives: "to_percent 0",
        says: &[
            "no delay on {t}",
            "kill the delay on {t}",
            "remove the delay from {t}",
            "turn off the delay on {t}",
            "{t} with no delay",
            "no echo on {t}",
            "kill the echo on {t}",
            "remove the echo from {t}",
            "turn off the echo on {t}",
            "{t} with no echo",
            "no echoes on {t}",
            "kill the echoes on {t}",
            "remove the echoes from {t}",
            "turn off the echoes on {t}",
            "{t} with no echoes",
            "no slapback on {t}",
            "kill the slapback on {t}",
            "remove the slapback from {t}",
            "turn off the slapback on {t}",
            "{t} with no slapback",
        ],
    },
    Named {
        tool: "set_delay",
        args: &[T, ("to_percent", "{p}")],
        gives: "to_percent {p}",
        says: &[
            "delay on {t} at {p} percent",
            "{t} delay {p}%",
            "set the delay on {t} to {p}%",
            "delay {p} percent on {t}",
            "echo on {t} at {p} percent",
            "{t} echo {p}%",
            "set the echo on {t} to {p}%",
            "echo {p} percent on {t}",
            "echoes on {t} at {p} percent",
            "{t} echoes {p}%",
            "set the echoes on {t} to {p}%",
            "echoes {p} percent on {t}",
            "slapback on {t} at {p} percent",
            "{t} slapback {p}%",
            "set the slapback on {t} to {p}%",
            "slapback {p} percent on {t}",
        ],
    },
    Named {
        tool: "set_drive",
        args: &[T, ("way", "more")],
        gives: "more",
        says: &[
            "more drive on {t}",
            "add drive to {t}",
            "{t} needs more drive",
            "give {t} more drive",
            "put some drive on {t}",
            "a touch more drive on {t}",
            "crank the drive on {t}",
            "more distortion on {t}",
            "add distortion to {t}",
            "{t} needs more distortion",
            "give {t} more distortion",
            "put some distortion on {t}",
            "a touch more distortion on {t}",
            "crank the distortion on {t}",
            "more overdrive on {t}",
            "add overdrive to {t}",
            "{t} needs more overdrive",
            "give {t} more overdrive",
            "put some overdrive on {t}",
            "a touch more overdrive on {t}",
            "crank the overdrive on {t}",
            "more fuzz on {t}",
            "add fuzz to {t}",
            "{t} needs more fuzz",
            "give {t} more fuzz",
            "put some fuzz on {t}",
            "a touch more fuzz on {t}",
            "crank the fuzz on {t}",
            "more grit on {t}",
            "add grit to {t}",
            "{t} needs more grit",
            "give {t} more grit",
            "put some grit on {t}",
            "a touch more grit on {t}",
            "crank the grit on {t}",
            "more crunch on {t}",
            "add crunch to {t}",
            "{t} needs more crunch",
            "give {t} more crunch",
            "put some crunch on {t}",
            "a touch more crunch on {t}",
            "crank the crunch on {t}",
            "more dirt on {t}",
            "add dirt to {t}",
            "{t} needs more dirt",
            "give {t} more dirt",
            "put some dirt on {t}",
            "a touch more dirt on {t}",
            "crank the dirt on {t}",
            "more saturation on {t}",
            "add saturation to {t}",
            "{t} needs more saturation",
            "give {t} more saturation",
            "put some saturation on {t}",
            "a touch more saturation on {t}",
            "crank the saturation on {t}",
            "make {t} dirty",
            "{t} more dirty",
            "make {t} dirtier",
            "{t} dirtier",
            "make {t} gritty",
            "{t} more gritty",
            "make {t} grittier",
            "{t} grittier",
            "make {t} crunchy",
            "{t} more crunchy",
            "make {t} crunchier",
            "{t} crunchier",
            "make {t} distorted",
            "{t} more distorted",
            "make {t} fuzzy",
            "{t} more fuzzy",
            "make {t} saturated",
            "{t} more saturated",
        ],
    },
    Named {
        tool: "set_drive",
        args: &[T, ("way", "less")],
        gives: "less",
        says: &[
            "less drive on {t}",
            "take some drive off {t}",
            "{t} has too much drive",
            "too much drive on {t}",
            "turn down the drive on {t}",
            "back off the drive on {t}",
            "less distortion on {t}",
            "take some distortion off {t}",
            "{t} has too much distortion",
            "too much distortion on {t}",
            "turn down the distortion on {t}",
            "back off the distortion on {t}",
            "less overdrive on {t}",
            "take some overdrive off {t}",
            "{t} has too much overdrive",
            "too much overdrive on {t}",
            "turn down the overdrive on {t}",
            "back off the overdrive on {t}",
            "less fuzz on {t}",
            "take some fuzz off {t}",
            "{t} has too much fuzz",
            "too much fuzz on {t}",
            "turn down the fuzz on {t}",
            "back off the fuzz on {t}",
            "less grit on {t}",
            "take some grit off {t}",
            "{t} has too much grit",
            "too much grit on {t}",
            "turn down the grit on {t}",
            "back off the grit on {t}",
            "less crunch on {t}",
            "take some crunch off {t}",
            "{t} has too much crunch",
            "too much crunch on {t}",
            "turn down the crunch on {t}",
            "back off the crunch on {t}",
            "less dirt on {t}",
            "take some dirt off {t}",
            "{t} has too much dirt",
            "too much dirt on {t}",
            "turn down the dirt on {t}",
            "back off the dirt on {t}",
            "less saturation on {t}",
            "take some saturation off {t}",
            "{t} has too much saturation",
            "too much saturation on {t}",
            "turn down the saturation on {t}",
            "back off the saturation on {t}",
            "make {t} clean",
            "{t} clean",
            "make {t} cleaner",
            "{t} cleaner",
        ],
    },
    Named {
        tool: "set_drive",
        args: &[T, ("to_percent", "0")],
        gives: "to_percent 0",
        says: &[
            "no drive on {t}",
            "kill the drive on {t}",
            "remove the drive from {t}",
            "turn off the drive on {t}",
            "{t} with no drive",
            "no distortion on {t}",
            "kill the distortion on {t}",
            "remove the distortion from {t}",
            "turn off the distortion on {t}",
            "{t} with no distortion",
            "no overdrive on {t}",
            "kill the overdrive on {t}",
            "remove the overdrive from {t}",
            "turn off the overdrive on {t}",
            "{t} with no overdrive",
            "no fuzz on {t}",
            "kill the fuzz on {t}",
            "remove the fuzz from {t}",
            "turn off the fuzz on {t}",
            "{t} with no fuzz",
        ],
    },
    Named {
        tool: "set_drive",
        args: &[T, ("to_percent", "{p}")],
        gives: "to_percent {p}",
        says: &[
            "drive on {t} at {p} percent",
            "{t} drive {p}%",
            "set the drive on {t} to {p}%",
            "drive {p} percent on {t}",
            "distortion on {t} at {p} percent",
            "{t} distortion {p}%",
            "set the distortion on {t} to {p}%",
            "distortion {p} percent on {t}",
            "overdrive on {t} at {p} percent",
            "{t} overdrive {p}%",
            "set the overdrive on {t} to {p}%",
            "overdrive {p} percent on {t}",
            "fuzz on {t} at {p} percent",
            "{t} fuzz {p}%",
            "set the fuzz on {t} to {p}%",
            "fuzz {p} percent on {t}",
        ],
    },
    Named {
        tool: "pan",
        args: &[T, ("side", "left")],
        gives: "left",
        says: &[
            "pan {t} left",
            "{t} to the left",
            "move {t} left",
            "put {t} on the left side",
            "{t} left",
            "shift {t} over to the left",
            "{t} on the left",
        ],
    },
    Named {
        tool: "pan",
        args: &[T, ("side", "right")],
        gives: "right",
        says: &[
            "pan {t} right",
            "{t} to the right",
            "move {t} right",
            "put {t} on the right side",
            "{t} right",
            "shift {t} over to the right",
            "{t} on the right",
        ],
    },
    Named {
        tool: "pan",
        args: &[T, ("side", "left"), ("amount", "hard")],
        gives: "hard left",
        says: &["hard left {t}", "{t} hard left", "pan {t} hard left", "{t} all the way left", "pan {t} fully left"],
    },
    Named {
        tool: "pan",
        args: &[T, ("side", "right"), ("amount", "hard")],
        gives: "hard right",
        says: &[
            "hard right {t}",
            "{t} hard right",
            "pan {t} hard right",
            "{t} all the way right",
            "pan {t} fully right",
        ],
    },
    Named {
        tool: "pan",
        args: &[T, ("side", "left"), ("amount", "a bit")],
        gives: "a bit left",
        says: &["{t} slightly left", "nudge {t} left", "{t} a little to the left", "pan {t} a touch left"],
    },
    Named {
        tool: "pan",
        args: &[T, ("side", "right"), ("amount", "a bit")],
        gives: "a bit right",
        says: &["{t} slightly right", "nudge {t} right", "{t} a little to the right", "pan {t} a touch right"],
    },
    Named {
        tool: "pan",
        args: &[T, ("side", "center")],
        gives: "center",
        says: &[
            "center {t}",
            "{t} in the middle",
            "{t} back in the middle",
            "put {t} back in the center",
            "{t} dead center",
            "pan {t} to the middle",
            "{t} centered",
            "recenter {t}",
        ],
    },
    Named {
        tool: "set_tempo",
        args: &[("way", "faster")],
        gives: "faster",
        says: &[
            "speed it up",
            "faster",
            "make it quicker",
            "pick up the pace",
            "up the tempo",
            "more tempo",
            "a bit faster",
            "faster please",
            "speed up the song",
            "the song drags",
            "it's too slow",
            "push the tempo",
        ],
    },
    Named {
        tool: "set_tempo",
        args: &[("way", "slower")],
        gives: "slower",
        says: &[
            "slow it down",
            "slower",
            "bring the tempo down",
            "ease off the tempo",
            "a bit slower",
            "it's rushing",
            "the song is too fast",
            "slow the song down",
            "calm the tempo down",
            "drop the tempo a bit",
        ],
    },
    Named {
        tool: "set_tempo",
        args: &[("bpm", "{bpm}")],
        gives: "bpm {bpm}",
        says: &[
            "tempo to {bpm}",
            "set it to {bpm} bpm",
            "{bpm} bpm",
            "make it {bpm}",
            "push the tempo up to {bpm}",
            "bump the bpm up to {bpm}",
            "take the tempo down to {bpm}",
            "bring it down to {bpm} bpm",
            "change the tempo to {bpm}",
            "run it at {bpm}",
            "go up to {bpm} bpm",
            "drop it to {bpm} bpm",
        ],
    },
    Named {
        tool: "set_tempo",
        args: &[("by_bpm", "{n}")],
        gives: "by_bpm {n#}",
        says: &[
            "{n} bpm faster",
            "speed it up by {n} bpm",
            "up the tempo by {n}",
            "add {n} bpm",
            "tempo up {n}",
            "{n} bpm quicker",
        ],
    },
    Named {
        tool: "set_tempo",
        args: &[("by_bpm", "-{n}")],
        gives: "by_bpm -{n#}",
        says: &[
            "{n} bpm slower",
            "slow it down by {n} bpm",
            "take {n} bpm off",
            "tempo down {n}",
            "drop {n} bpm",
            "knock {n} bpm off the tempo",
        ],
    },
    Named {
        tool: "set_key",
        args: &[("key", "{key}")],
        gives: "key",
        says: &[
            "{key}",
            "change the key to {key}",
            "let's hear it in {key}",
            "move everything to {key}",
            "transpose to {key}",
            "put the song in {key}",
            "try {key}",
            "key of {key}",
            "switch to {key}",
            "shift it to {key}",
        ],
    },
    Named {
        tool: "swap_sound",
        args: &[T, ("sound", "{sound}")],
        gives: "sound",
        says: &[
            "replace {t} with {sound} please",
            "swap {t} out for {sound}",
            "turn {t} into {sound}",
            "i want {sound} instead of {t}",
            "replace {t} with {sound}",
            "use {sound} instead of {t}",
            "swap out {t} for {sound}",
            "{t} should be {sound}",
            "change {t} to {sound}",
            "swap {t} for {sound}",
            "make {t} sound like {sound}",
            "{sound} instead of {t}",
            "let {t} be {sound}",
        ],
    },
    Named {
        tool: "swap_sound",
        args: &[T],
        gives: "swap",
        says: &[
            "pick another sound for {t}",
            "a different sound for {t}",
            "{t} needs a new sound",
            "{t} sounds cheesy, change it",
            "swap the sound of {t}",
            "new sound for {t}",
            "{t} sounds bad, try another",
            "try something else for {t}",
            "change the sound of {t}",
            "another patch for {t}",
        ],
    },
    Named {
        tool: "cut_track",
        args: &[T, ("from", "{time}")],
        gives: "from {time}",
        says: &[
            "take {t} out of everything after {time}",
            "{t} out after {time}",
            "no {t} after {time}",
            "drop {t} after {time}",
            "{t} out from {time}",
            "stop {t} at {time}",
            "cut {t} off at {time}",
            "end {t} at {time}",
            "take {t} out after {time}",
            "{t} stops at {time}",
            "kill {t} from {time} on",
            "silence {t} after {time}",
            "no more {t} past {time}",
        ],
    },
    Named {
        tool: "mute",
        args: &[T],
        gives: "mute",
        says: &[
            "mute {t}",
            "silence {t}",
            "hush {t}",
            "kill {t}",
            "cut out {t}",
            "switch off {t}",
            "turn off {t}",
            "shut off {t}",
            "drop out {t}",
            "{t} off",
            "mute {t} for now",
            "mute {t} for a sec",
            "switch {t} off",
            "take {t} out for now",
            "shush {t}",
        ],
    },
    Named {
        tool: "unmute",
        args: &[T],
        gives: "unmute",
        says: &[
            "unmute {t}",
            "bring {t} back",
            "turn {t} back on",
            "switch {t} back on",
            "put {t} back",
            "let me hear {t} again",
            "i want to hear {t} again",
            "{t} back on",
            "bring back {t}",
            "restore {t}",
            "un-mute {t}",
        ],
    },
    Named {
        tool: "solo",
        args: &[T],
        gives: "solo",
        says: &[
            "play {t} on its own",
            "just play {t}",
            "solo {t}",
            "isolate {t}",
            "just {t}",
            "only {t}",
            "let me hear just {t}",
            "just let me hear {t}",
            "{t} on its own",
            "{t} by itself",
            "{t} alone",
            "play only {t}",
            "only play {t}",
            "nothing but {t}",
        ],
    },
    Named {
        tool: "remove_track",
        args: &[T],
        gives: "remove",
        says: &[
            "remove {t}",
            "delete {t}",
            "get rid of {t}",
            "ditch {t}",
            "scrap {t}",
            "axe {t}",
            "bin {t}",
            "lose {t} entirely",
            "take {t} out of the song",
            "throw away {t}",
            "drop {t} from the song",
            "get {t} out of the song",
            "we don't need {t}",
            "kill {t} for good",
        ],
    },
    Named {
        tool: "undo",
        args: &[],
        gives: "undo",
        says: &[
            "scratch that",
            "scratch that last edit",
            "take that last edit back",
            "revert my last change",
            "undo what i just did",
            "back one step",
            "go back a step",
            "undo the last thing",
            "that was wrong, undo",
            "nope, undo",
            "undo the previous change",
            "reverse that",
            "cancel that change",
            "back up one",
        ],
    },
    Named {
        tool: "undo",
        args: &[("count", "{n}")],
        gives: "undo, count {n#}",
        says: &[
            "scrap the last {n} things",
            "scratch the last {n} changes",
            "toss the last {n} edits",
            "undo the last {n} things",
            "go back {n} steps",
            "undo {n} times",
            "revert the last {n} edits",
            "back {n} steps",
            "take back {n} changes",
            "roll back {n} edits",
        ],
    },
    Named {
        tool: "redo",
        args: &[],
        gives: "redo",
        says: &[
            "redo what i just undid",
            "bring back the change i undid",
            "put back what i undid",
            "redo that change",
            "undo the undo",
            "redo the last one",
            "restore what i undid",
        ],
    },
    Named {
        tool: "redo",
        args: &[("count", "{n}")],
        gives: "redo, count {n#}",
        says: &[
            "put back the {n} changes i undid",
            "redo {n} times",
            "redo the last {n} changes",
            "bring back the {n} changes i undid",
        ],
    },
    Named {
        tool: "go_back",
        args: &[("change", "{change}")],
        gives: "change '{change}'",
        says: &[
            "take it back to before {change}",
            "back to before {change}",
            "before {change} it was better",
            "revert to before {change}",
            "rewind to before {change}",
            "i preferred it before {change}",
            "i liked it more before {change}",
            "go back to before {change}",
            "take me back to before {change}",
            "the version before {change} was better",
            "restore the song from before {change}",
            "back to how it was before {change}",
        ],
    },
];

/// the reasoning for a way of naming: the words of it but the tracks, quoted, what they give, then the tracks
fn named_why(say: &str, gives: &str) -> String {
    let words: String =
        say.replace("{t}", " ").chars().filter(|c| c.is_alphanumeric() || " '{}#+-:%".contains(*c)).collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    match say.contains("{t}") {
        true => format!("'{words}' -> {gives}; '{{t}}' -> tracks"),
        false => format!("'{words}' -> {gives}"),
    }
}

/// The words people put round what they ask, which change nothing of it: "can you ...", "... please", "hey ludwie,
/// ...". A request that opens with a verb takes those a verb goes in; any other, those round a phrase; a question,
/// those round a question.
const VERB_FRAMES: &[&str] = &[
    "can you {}",
    "could you {}",
    "please {}",
    "{} please",
    "{} pls",
    "let's {}",
    "lets {}",
    "i want to {}",
    "i'd like to {}",
    "can we {}",
    "maybe {}",
    "ok {}",
    "hey ludwie, {}",
    "go ahead and {}",
    "{} for me",
    "would you {}",
    "{} real quick",
    "{}, thanks",
];
const PHRASE_FRAMES: &[&str] = &["{} please", "{} pls", "ok {}", "hey, {}", "{}, thanks", "um {}", "{}!", "so {}"];
const QUESTION_FRAMES: &[&str] =
    &["{}?", "hey, {}", "quick question, {}", "ludwie, {}", "um, {}", "so {}", "{} again?"];

/// the verbs a request may open with, which take `VERB_FRAMES`
const VERBS: &[&str] = &[
    "make",
    "turn",
    "set",
    "put",
    "add",
    "give",
    "bring",
    "take",
    "pan",
    "move",
    "mute",
    "unmute",
    "solo",
    "remove",
    "delete",
    "cut",
    "slow",
    "speed",
    "change",
    "switch",
    "swap",
    "use",
    "try",
    "raise",
    "lower",
    "drop",
    "boost",
    "kill",
    "silence",
    "center",
    "isolate",
    "crank",
    "push",
    "nudge",
    "lift",
    "tame",
    "back",
    "sit",
    "dirty",
    "distort",
    "dry",
    "clean",
    "transpose",
    "bump",
    "knock",
    "undo",
    "redo",
    "revert",
    "go",
    "roll",
    "step",
    "scrap",
    "cancel",
    "rewind",
    "restore",
    "return",
    "reapply",
    "get",
    "lose",
    "end",
    "stop",
    "shut",
    "throw",
    "pull",
    "increase",
    "decrease",
    "reduce",
    "pick",
    "chill",
    "replace",
    "sharpen",
    "thin",
];

/// A lesson with a slip of the finger in one of its words, one lesson in six (`slip`), and whether it has one.
fn slipped(lesson: Lesson, rng: &mut Rng) -> (Lesson, bool) {
    if rng.below(6) != 0 {
        return (lesson, false);
    }
    let (lesson, slip) = slip(lesson, rng, None);
    (lesson, slip.is_some())
}

/// A lesson with a slip of the finger in one of its words (not `avoid`, a word slipped already): a letter left out,
/// doubled, or two side by side swapped, or a key beside the one meant struck, in the request and in what its reasoning
/// quotes of it, never in its call, so that the model learns to read words typed with a slip as the words meant ("more
/// revreb on the snaer" calls for the snare's reverb); and the word as slipped, none where no word could be.
fn slip(lesson: Lesson, rng: &mut Rng, avoid: Option<&str>) -> (Lesson, Option<String>) {
    let words: Vec<&str> = lesson
        .query
        .split_whitespace()
        .filter(|w| w.len() >= 4 && w.chars().all(char::is_alphabetic))
        .filter(|w| avoid.is_none_or(|a| !w.eq_ignore_ascii_case(a)))
        .collect();
    if words.is_empty() {
        return (lesson, None);
    }
    let word = words[rng.below(words.len())].to_string();
    let mut chars: Vec<char> = word.chars().collect();
    // the four slips of a finger (Damerau 1964): two letters swapped, one left out, one doubled, and a key beside
    // the one meant; never the first letter, which people rarely miss
    match rng.below(4) {
        0 => {
            let at = 1 + rng.below(chars.len() - 2);
            chars.swap(at, at + 1);
        }
        1 => {
            chars.remove(1 + rng.below(chars.len() - 1));
        }
        2 => {
            let at = 1 + rng.below(chars.len() - 1);
            chars.insert(at, chars[at]);
        }
        _ => {
            let at = 1 + rng.below(chars.len() - 1);
            let beside = neighbours(chars[at].to_ascii_lowercase());
            if beside.is_empty() {
                return (lesson, None);
            }
            let key = beside[rng.below(beside.len())];
            chars[at] = if chars[at].is_uppercase() { key.to_ascii_uppercase() } else { key };
        }
    }
    let slip: String = chars.into_iter().collect();
    if slip == word {
        return (lesson, None);
    }
    // the word wherever it is, in the request and the quotes alike, each kept as it was written, capital and all
    let (lower, slip_lower) = (word.to_lowercase(), slip.to_lowercase());
    let swap = |text: &str| {
        text.split(' ')
            .map(|w| {
                let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
                if bare.to_lowercase() != lower {
                    return w.to_string();
                }
                let capital = bare.chars().next().is_some_and(char::is_uppercase);
                let mut put = slip_lower.clone();
                if capital {
                    put = put
                        .chars()
                        .next()
                        .map(|c| c.to_uppercase().chain(put.chars().skip(1)).collect())
                        .unwrap_or(put);
                }
                w.replacen(bare, &put, 1)
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    // in the reasoning, only the words it quotes: what they give is said as the tool says it, never slipped
    let reasoning = lesson
        .reasoning
        .split("; ")
        .map(|clause| match clause.split_once("' -> ") {
            Some((quote, gives)) => format!("{}' -> {gives}", swap(quote)),
            None => clause.to_string(),
        })
        .collect::<Vec<_>>()
        .join("; ");
    (Lesson { query: swap(&lesson.query), reasoning, answers: lesson.answers }, Some(slip_lower))
}

/// A copy of each of `taught` that has no slip (each a lesson and whether `lessons` slipped it, as `marked_lessons`
/// gives them), its request typed with one slip of a finger (`slip`), and with chance `two` a second in another word:
/// more practice at requests typed in a hurry than the one lesson in six `lessons` slips, drawn from a stream of
/// their own. A copy that is a request the evals measure on, word for word, is left out, as `lessons` leaves them out.
pub fn slipped_copies(taught: impl IntoIterator<Item = (Lesson, bool)>, seed: u64, two: f64) -> Vec<Lesson> {
    let mut rng = Rng(seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
    let held = crate::rounds::held_out();
    let twice = (two.clamp(0.0, 1.0) * 1000.0).round() as usize;
    taught
        .into_iter()
        .filter(|(_, slipped)| !slipped)
        .filter_map(|(lesson, _)| slipped_copy(lesson, &mut rng, twice))
        .filter(|l| !held.contains(&l.query.trim().to_lowercase()))
        .collect()
}

/// `lesson` typed with one slip, and a second in another word where a draw below 1000 falls under `twice`; none
/// where no word of it can be slipped
fn slipped_copy(lesson: Lesson, rng: &mut Rng, twice: usize) -> Option<Lesson> {
    let (lesson, first) = slip(lesson, rng, None);
    let first = first?;
    let lesson = if rng.below(1000) < twice { slip(lesson, rng, Some(&first)).0 } else { lesson };
    Some(consistent(lesson))
}

/// the keys beside a letter on a QWERTY keyboard, in its row and the rows above and below
fn neighbours(key: char) -> &'static [char] {
    match key {
        'q' => &['w', 'a'],
        'w' => &['q', 'e', 'a', 's'],
        'e' => &['w', 'r', 's', 'd'],
        'r' => &['e', 't', 'd', 'f'],
        't' => &['r', 'y', 'f', 'g'],
        'y' => &['t', 'u', 'g', 'h'],
        'u' => &['y', 'i', 'h', 'j'],
        'i' => &['u', 'o', 'j', 'k'],
        'o' => &['i', 'p', 'k', 'l'],
        'p' => &['o', 'l'],
        'a' => &['q', 'w', 's', 'z'],
        's' => &['a', 'd', 'w', 'e', 'z', 'x'],
        'd' => &['s', 'f', 'e', 'r', 'x', 'c'],
        'f' => &['d', 'g', 'r', 't', 'c', 'v'],
        'g' => &['f', 'h', 't', 'y', 'v', 'b'],
        'h' => &['g', 'j', 'y', 'u', 'b', 'n'],
        'j' => &['h', 'k', 'u', 'i', 'n', 'm'],
        'k' => &['j', 'l', 'i', 'o', 'm'],
        'l' => &['k', 'o', 'p'],
        'z' => &['a', 's', 'x'],
        'x' => &['z', 'c', 's', 'd'],
        'c' => &['x', 'v', 'd', 'f'],
        'v' => &['c', 'b', 'f', 'g'],
        'b' => &['v', 'n', 'g', 'h'],
        'n' => &['b', 'm', 'h', 'j'],
        'm' => &['n', 'j', 'k'],
        _ => &[],
    }
}

/// A lesson's reasoning in the one form every lesson has, as the lessons were written in several: drive, reverb and
/// delay named where the words give the way or the amount ("'dirty up' -> more drive", "'no echo' -> delay to_percent
/// 0"), a side as the pan says it ("hard left", "center"), a removal as "remove", a key as the call spells it ("key 'Db
/// major'", which reads a slip or a small letter right), and the tracks and the section quoted after what is asked.
/// The model picks the tool where it reads the words that ask for it, and learns one way of writing each thing
/// instead of guessing which of several a lesson used.
fn consistent(mut lesson: Lesson) -> Lesson {
    let Some(call) = lesson.answers.first() else { return lesson };
    let effect = match call.name.as_str() {
        "set_drive" => Some("drive"),
        "set_reverb" => Some("reverb"),
        "set_delay" => Some("delay"),
        _ => None,
    };
    let given = |gives: &str| -> String {
        match (call.name.as_str(), effect) {
            (_, Some(effect)) if gives == "more" || gives == "less" => format!("{gives} {effect}"),
            (_, Some(effect)) if gives.starts_with("to_percent") => format!("{effect} {gives}"),
            ("pan", _) => {
                let side = gives.replace("side ", "");
                match side.split_once(", amount ").or_else(|| side.split_once(", ").map(|(a, s)| (s, a))) {
                    Some((side, amount)) => format!("{amount} {side}"),
                    None => side,
                }
            }
            ("remove_track", _) if gives == "remove_track" => "remove".to_string(),
            ("set_key", _) if gives == "key" => match call.arguments.get("key").and_then(Value::as_str) {
                Some(key) => format!("key '{key}'"),
                None => gives.to_string(),
            },
            _ => gives.to_string(),
        }
    };
    // an undo or a redo by a count says both in the clause that gives the count, "undo, count 3", and no clause of the
    // tool alone beside it
    let tool = call.name.as_str();
    let counted = matches!(tool, "undo" | "redo")
        && call.arguments.contains_key("count")
        && lesson.reasoning.split("; ").any(|c| c.split_once(" -> ").is_some_and(|(_, g)| g.contains("count ")));
    let (mut asked, mut spans): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for clause in lesson.reasoning.split("; ") {
        match clause.split_once(" -> ") {
            Some((quote, gives @ ("tracks" | "section"))) => spans.push(format!("{quote} -> {gives}")),
            Some((_, gives)) if counted && gives == tool => {}
            Some((quote, gives)) if counted && gives.starts_with("count ") => {
                asked.push(format!("{quote} -> {tool}, {gives}"))
            }
            Some((quote, gives)) => asked.push(format!("{quote} -> {}", given(gives))),
            None => asked.push(clause.to_string()),
        }
    }
    asked.extend(spans);
    lesson.reasoning = asked.join("; ");
    lesson
}

/// `query` in a frame half the time, and with a capital half of the times after, as people type
fn framed(query: String, question: bool, rng: &mut Rng) -> String {
    if rng.below(2) == 0 {
        return query;
    }
    let first = query.split_whitespace().next().unwrap_or("");
    let frames = if question {
        QUESTION_FRAMES
    } else if VERBS.contains(&first) {
        VERB_FRAMES
    } else {
        PHRASE_FRAMES
    };
    let mut out = rng.pick(frames).replacen("{}", &query, 1);
    if rng.below(2) == 0
        && let Some(c) = out.chars().next()
    {
        out = c.to_uppercase().chain(out.chars().skip(1)).collect();
    }
    out
}

/// Requests as people type them to a studio, terse or chatty, polite or blunt: more ways of saying what `WAYS` says.
const CASUAL: &[Way] = &[
    way("nah undo that", "undo", &[], "'undo that' -> undo"),
    way("ugh go back one", "undo", &[], "'go back one' -> undo"),
    way("revert", "undo", &[], "'revert' -> undo"),
    way("i hate that change, put it back how it was", "undo", &[], "'put it back how it was' -> undo"),
    way("can we undo the last {n} please", "undo", &[("count", "{n}")], "'undo the last {n}' -> undo, count {n#}"),
    way("pls undo {n}", "undo", &[("count", "{n}")], "'undo {n}' -> undo, count {n#}"),
    way("go back {n}", "undo", &[("count", "{n}")], "'go back {n}' -> undo, count {n#}"),
    way("actually redo it", "redo", &[], "'redo it' -> redo"),
    way("no wait, bring that back", "redo", &[], "'bring that back' -> redo"),
    way("redo x{n#}", "redo", &[("count", "{n}")], "'redo x{n#}' -> redo, count {n#}"),
    way(
        "go back to how it was before {change}",
        "go_back",
        &[("change", "{change}")],
        "'before {change}' -> change '{change}'",
    ),
    way(
        "can we get the version from before {change}",
        "go_back",
        &[("change", "{change}")],
        "'before {change}' -> change '{change}'",
    ),
    way("bring up {t}", "set_volume", &[T, ("way", "louder")], "'bring up' -> louder; '{t}' -> tracks"),
    way("crank {t}", "set_volume", &[T, ("way", "louder")], "'crank' -> louder; '{t}' -> tracks"),
    way("push {t} a bit more", "set_volume", &[T, ("way", "louder")], "'push' -> louder; '{t}' -> tracks"),
    way("nudge {t} up", "set_volume", &[T, ("way", "louder")], "'nudge up' -> louder; '{t}' -> tracks"),
    way("{t} needs to be louder", "set_volume", &[T, ("way", "louder")], "'louder' -> louder; '{t}' -> tracks"),
    way("can you make {t} louder please", "set_volume", &[T, ("way", "louder")], "'louder' -> louder; '{t}' -> tracks"),
    way("i want more {t}", "set_volume", &[T, ("way", "louder")], "'more' -> louder; '{t}' -> tracks"),
    way("{t} is getting lost", "set_volume", &[T, ("way", "louder")], "'getting lost' -> louder; '{t}' -> tracks"),
    way("lift {t} in the mix", "set_volume", &[T, ("way", "louder")], "'lift' -> louder; '{t}' -> tracks"),
    way("{t} up", "set_volume", &[T, ("way", "louder")], "'up' -> louder; '{t}' -> tracks"),
    way("{t} louder pls", "set_volume", &[T, ("way", "louder")], "'louder' -> louder; '{t}' -> tracks"),
    way("bring {t} down", "set_volume", &[T, ("way", "quieter")], "'bring down' -> quieter; '{t}' -> tracks"),
    way("tame {t}", "set_volume", &[T, ("way", "quieter")], "'tame' -> quieter; '{t}' -> tracks"),
    way("{t} is too much", "set_volume", &[T, ("way", "quieter")], "'too much' -> quieter; '{t}' -> tracks"),
    way("back off {t} a little", "set_volume", &[T, ("way", "quieter")], "'back off' -> quieter; '{t}' -> tracks"),
    way("sit {t} back in the mix", "set_volume", &[T, ("way", "quieter")], "'sit back' -> quieter; '{t}' -> tracks"),
    way(
        "{t} is overpowering everything",
        "set_volume",
        &[T, ("way", "quieter")],
        "'overpowering' -> quieter; '{t}' -> tracks",
    ),
    way(
        "can you turn {t} down a touch",
        "set_volume",
        &[T, ("way", "quieter")],
        "'turn down' -> quieter; '{t}' -> tracks",
    ),
    way("{t} down", "set_volume", &[T, ("way", "quieter")], "'down' -> quieter; '{t}' -> tracks"),
    way("softer {t}", "set_volume", &[T, ("way", "quieter")], "'softer' -> quieter; '{t}' -> tracks"),
    way("{t} quieter please", "set_volume", &[T, ("way", "quieter")], "'quieter' -> quieter; '{t}' -> tracks"),
    way("{t} up {n} db", "set_volume", &[T, ("by_db", "{n}")], "'{t}' -> tracks; 'up {n} db' -> by_db {n#}"),
    way(
        "raise {t} by {n} decibels",
        "set_volume",
        &[T, ("by_db", "{n}")],
        "'raise' -> louder; '{t}' -> tracks; 'by {n} decibels' -> by_db {n#}",
    ),
    way("give {t} {n} more db", "set_volume", &[T, ("by_db", "{n}")], "'{t}' -> tracks; '{n} more db' -> by_db {n#}"),
    way("{t} +{n#}db", "set_volume", &[T, ("by_db", "{n}")], "'{t}' -> tracks; '+{n#}db' -> by_db {n#}"),
    way("{t} down {n} db", "set_volume", &[T, ("by_db", "-{n}")], "'{t}' -> tracks; 'down {n} db' -> by_db -{n#}"),
    way(
        "drop {t} by {n} decibels",
        "set_volume",
        &[T, ("by_db", "-{n}")],
        "'drop' -> quieter; '{t}' -> tracks; 'by {n} decibels' -> by_db -{n#}",
    ),
    way("cut {t} by {n} db", "set_volume", &[T, ("by_db", "-{n}")], "'cut by {n} db' -> by_db -{n#}; '{t}' -> tracks"),
    way(
        "take {n} db off {t}",
        "set_volume",
        &[T, ("by_db", "-{n}")],
        "'take {n} db off' -> by_db -{n#}; '{t}' -> tracks",
    ),
    way("{t} -{n#}db", "set_volume", &[T, ("by_db", "-{n}")], "'{t}' -> tracks; '-{n#}db' -> by_db -{n#}"),
    way("{t} at {db} db please", "set_volume", &[T, ("to_db", "{db}")], "'{t}' -> tracks; 'at {db} db' -> to_db {db}"),
    way(
        "put the level of {t} at {db}",
        "set_volume",
        &[T, ("to_db", "{db}")],
        "'level' -> volume; '{t}' -> tracks; 'at {db}' -> to_db {db}",
    ),
    way("{t} to {db}db", "set_volume", &[T, ("to_db", "{db}")], "'{t}' -> tracks; 'to {db}db' -> to_db {db}"),
    way("a touch more reverb on {t}", "set_reverb", &[T, ("way", "more")], "'more reverb' -> more; '{t}' -> tracks"),
    way("make {t} wetter", "set_reverb", &[T, ("way", "more")], "'wetter' -> more; '{t}' -> tracks"),
    way("put {t} in a bigger room", "set_reverb", &[T, ("way", "more")], "'bigger room' -> more; '{t}' -> tracks"),
    way("{t} needs more space", "set_reverb", &[T, ("way", "more")], "'more space' -> more; '{t}' -> tracks"),
    way("give {t} some reverb", "set_reverb", &[T, ("way", "more")], "'some reverb' -> more; '{t}' -> tracks"),
    way("dry up {t}", "set_reverb", &[T, ("way", "less")], "'dry up' -> less; '{t}' -> tracks"),
    way("{t} is too wet", "set_reverb", &[T, ("way", "less")], "'too wet' -> less; '{t}' -> tracks"),
    way("less verb on {t}", "set_reverb", &[T, ("way", "less")], "'less verb' -> less; '{t}' -> tracks"),
    way("{t} sounds too washy", "set_reverb", &[T, ("way", "less")], "'too washy' -> less; '{t}' -> tracks"),
    way(
        "kill the reverb on {t}",
        "set_reverb",
        &[T, ("to_percent", "0")],
        "'kill the reverb' -> to_percent 0; '{t}' -> tracks",
    ),
    way(
        "reverb on {t} at {p} percent",
        "set_reverb",
        &[T, ("to_percent", "{p}")],
        "'reverb' -> reverb; '{t}' -> tracks; '{p} percent' -> to_percent {p}",
    ),
    way(
        "{t} reverb {p}%",
        "set_reverb",
        &[T, ("to_percent", "{p}")],
        "'{t}' -> tracks; 'reverb {p}%' -> to_percent {p}",
    ),
    way("add some echo to {t}", "set_delay", &[T, ("way", "more")], "'echo' -> more; '{t}' -> tracks"),
    way("more delay on {t} please", "set_delay", &[T, ("way", "more")], "'more delay' -> more; '{t}' -> tracks"),
    way("{t} could use some delay", "set_delay", &[T, ("way", "more")], "'some delay' -> more; '{t}' -> tracks"),
    way("less echo on {t}", "set_delay", &[T, ("way", "less")], "'less echo' -> less; '{t}' -> tracks"),
    way(
        "the delay on {t} is too much",
        "set_delay",
        &[T, ("way", "less")],
        "'delay too much' -> less; '{t}' -> tracks",
    ),
    way(
        "take the echo off {t}",
        "set_delay",
        &[T, ("to_percent", "0")],
        "'take the echo off' -> to_percent 0; '{t}' -> tracks",
    ),
    way(
        "delay on {t} to {p}%",
        "set_delay",
        &[T, ("to_percent", "{p}")],
        "'delay' -> delay; '{t}' -> tracks; '{p}%' -> to_percent {p}",
    ),
    way("dirty up {t}", "set_drive", &[T, ("way", "more")], "'dirty up' -> more; '{t}' -> tracks"),
    way("make {t} grittier", "set_drive", &[T, ("way", "more")], "'grittier' -> more; '{t}' -> tracks"),
    way("distort {t} more", "set_drive", &[T, ("way", "more")], "'distort more' -> more; '{t}' -> tracks"),
    way("give {t} some crunch", "set_drive", &[T, ("way", "more")], "'crunch' -> more; '{t}' -> tracks"),
    way("{t} is too fuzzy", "set_drive", &[T, ("way", "less")], "'too fuzzy' -> less; '{t}' -> tracks"),
    way("clean up {t}", "set_drive", &[T, ("way", "less")], "'clean up' -> less; '{t}' -> tracks"),
    way("less distortion on {t}", "set_drive", &[T, ("way", "less")], "'less distortion' -> less; '{t}' -> tracks"),
    way("no drive on {t}", "set_drive", &[T, ("to_percent", "0")], "'no drive' -> to_percent 0; '{t}' -> tracks"),
    way(
        "drive {t} at {p} percent",
        "set_drive",
        &[T, ("to_percent", "{p}")],
        "'drive' -> drive; '{t}' -> tracks; '{p} percent' -> to_percent {p}",
    ),
    way("move {t} to the left", "pan", &[T, ("side", "left")], "'left' -> left; '{t}' -> tracks"),
    way("{t} more to the right", "pan", &[T, ("side", "right")], "'right' -> right; '{t}' -> tracks"),
    way(
        "put {t} slightly left",
        "pan",
        &[T, ("side", "left"), ("amount", "a bit")],
        "'slightly' -> a bit; 'left' -> left; '{t}' -> tracks",
    ),
    way(
        "nudge {t} a little to the right",
        "pan",
        &[T, ("side", "right"), ("amount", "a bit")],
        "'a little' -> a bit; 'right' -> right; '{t}' -> tracks",
    ),
    way(
        "hard left {t}",
        "pan",
        &[T, ("side", "left"), ("amount", "hard")],
        "'hard left' -> hard, left; '{t}' -> tracks",
    ),
    way(
        "throw {t} all the way right",
        "pan",
        &[T, ("side", "right"), ("amount", "hard")],
        "'all the way right' -> hard, right; '{t}' -> tracks",
    ),
    way("put {t} in the middle", "pan", &[T, ("side", "center")], "'middle' -> center; '{t}' -> tracks"),
    way("center {t} again", "pan", &[T, ("side", "center")], "'center' -> center; '{t}' -> tracks"),
    way("{t} dead center", "pan", &[T, ("side", "center")], "'center' -> center; '{t}' -> tracks"),
    way("speed it up a bit", "set_tempo", &[("way", "faster")], "'speed it up' -> faster"),
    way("too slow, faster", "set_tempo", &[("way", "faster")], "'faster' -> faster"),
    way("pick up the pace", "set_tempo", &[("way", "faster")], "'pick up the pace' -> faster"),
    way("make the song quicker", "set_tempo", &[("way", "faster")], "'quicker' -> faster"),
    way("slow the whole thing down", "set_tempo", &[("way", "slower")], "'slow down' -> slower"),
    way("bring the tempo down", "set_tempo", &[("way", "slower")], "'tempo down' -> slower"),
    way("it's rushing, slower please", "set_tempo", &[("way", "slower")], "'slower' -> slower"),
    way("chill the tempo out", "set_tempo", &[("way", "slower")], "'chill the tempo out' -> slower"),
    way("bump the tempo to {bpm}", "set_tempo", &[("bpm", "{bpm}")], "'tempo to {bpm}' -> bpm {bpm}"),
    way("{bpm} bpm please", "set_tempo", &[("bpm", "{bpm}")], "'{bpm} bpm' -> bpm {bpm}"),
    way("take it down to {bpm}", "set_tempo", &[("bpm", "{bpm}")], "'down to {bpm}' -> bpm {bpm}"),
    way("can it be {bpm} bpm", "set_tempo", &[("bpm", "{bpm}")], "'{bpm} bpm' -> bpm {bpm}"),
    way("{n} bpm faster", "set_tempo", &[("by_bpm", "{n}")], "'{n} bpm faster' -> by_bpm {n#}"),
    way("knock {n} bpm off", "set_tempo", &[("by_bpm", "-{n}")], "'knock {n} bpm off' -> by_bpm -{n#}"),
    way("transpose it to {key}", "set_key", &[("key", "{key}")], "'to {key}' -> key '{key}'"),
    way("switch the key to {key}", "set_key", &[("key", "{key}")], "'key to {key}' -> key '{key}'"),
    way("can we try it in {key}", "set_key", &[("key", "{key}")], "'in {key}' -> key '{key}'"),
    way("{key} please", "set_key", &[("key", "{key}")], "'{key}' -> key '{key}'"),
    way("make {t} {sound}", "swap_sound", &[T, ("sound", "{sound}")], "'{t}' -> tracks; '{sound}' -> sound"),
    way(
        "switch {t} to {sound}",
        "swap_sound",
        &[T, ("sound", "{sound}")],
        "'switch {t}' -> tracks; '{sound}' -> sound",
    ),
    way(
        "can {t} be {sound} instead",
        "swap_sound",
        &[T, ("sound", "{sound}")],
        "'{t}' -> tracks; '{sound} instead' -> sound",
    ),
    way("use {sound} for {t}", "swap_sound", &[T, ("sound", "{sound}")], "'{sound}' -> sound; '{t}' -> tracks"),
    way("i don't like the sound of {t}", "swap_sound", &[T], "'don't like the sound' -> swap; '{t}' -> tracks"),
    way("try another sound on {t}", "swap_sound", &[T], "'another sound' -> swap; '{t}' -> tracks"),
    way("{t} sounds cheap, change it", "swap_sound", &[T], "'change it' -> swap; '{t}' -> tracks"),
    way(
        "stop {t} at {time}",
        "cut_track",
        &[T, ("from", "{time}")],
        "'stop at {time}' -> from {time}; '{t}' -> tracks",
    ),
    way("end {t} at {time}", "cut_track", &[T, ("from", "{time}")], "'end at {time}' -> from {time}; '{t}' -> tracks"),
    way(
        "drop {t} out after {time}",
        "cut_track",
        &[T, ("from", "{time}")],
        "'out after {time}' -> from {time}; '{t}' -> tracks",
    ),
    way(
        "no more {t} after {time}",
        "cut_track",
        &[T, ("from", "{time}")],
        "'after {time}' -> from {time}; '{t}' -> tracks",
    ),
    way("kill {t}", "mute", &[T], "'kill' -> mute; '{t}' -> tracks"),
    way("silence {t}", "mute", &[T], "'silence' -> mute; '{t}' -> tracks"),
    way("shut {t} up", "mute", &[T], "'shut up' -> mute; '{t}' -> tracks"),
    way("turn {t} off", "mute", &[T], "'turn off' -> mute; '{t}' -> tracks"),
    way("drop {t} out", "mute", &[T], "'drop out' -> mute; '{t}' -> tracks"),
    way("can you mute {t} for now", "mute", &[T], "'mute' -> mute; '{t}' -> tracks"),
    way("bring {t} back", "unmute", &[T], "'bring back' -> unmute; '{t}' -> tracks"),
    way("turn {t} back on", "unmute", &[T], "'back on' -> unmute; '{t}' -> tracks"),
    way("let me hear {t} again", "unmute", &[T], "'hear again' -> unmute; '{t}' -> tracks"),
    way("{t} on", "unmute", &[T], "'on' -> unmute; '{t}' -> tracks"),
    way("just {t} please", "solo", &[T], "'just' -> solo; '{t}' -> tracks"),
    way("only {t}", "solo", &[T], "'only' -> solo; '{t}' -> tracks"),
    way("let me hear {t} on its own", "solo", &[T], "'on its own' -> solo; '{t}' -> tracks"),
    way("isolate {t}", "solo", &[T], "'isolate' -> solo; '{t}' -> tracks"),
    way("get rid of {t}", "remove_track", &[T], "'get rid of' -> remove; '{t}' -> tracks"),
    way("delete {t}", "remove_track", &[T], "'delete' -> remove; '{t}' -> tracks"),
    way("lose {t} completely", "remove_track", &[T], "'lose completely' -> remove; '{t}' -> tracks"),
    way("we don't need {t}, take it out", "remove_track", &[T], "'take it out' -> remove; '{t}' -> tracks"),
];

/// Questions about the song as it is, each answered from the song (`ask`, `asked`): what one asks about, of the tracks
/// or the section it names.
const QUESTIONS: &[Way] = &[
    way("what's the volume of {t}", "ask", &[("about", "volume"), T], "'volume' -> volume; '{t}' -> tracks"),
    way("whats {t} volume", "ask", &[("about", "volume"), T], "'volume' -> volume; '{t}' -> tracks"),
    way("how loud is {t}", "ask", &[("about", "volume"), T], "'how loud' -> volume; '{t}' -> tracks"),
    way("how loud are {t} right now", "ask", &[("about", "volume"), T], "'how loud' -> volume; '{t}' -> tracks"),
    way("what level is {t} at", "ask", &[("about", "volume"), T], "'level' -> volume; '{t}' -> tracks"),
    way("{t} volume?", "ask", &[("about", "volume"), T], "'volume' -> volume; '{t}' -> tracks"),
    way("how high is {t} in the mix", "ask", &[("about", "volume"), T], "'how high' -> volume; '{t}' -> tracks"),
    way("check the level of {t}", "ask", &[("about", "volume"), T], "'level' -> volume; '{t}' -> tracks"),
    way("is {t} loud enough", "ask", &[("about", "volume"), T], "'loud enough' -> volume; '{t}' -> tracks"),
    way("is {t} too loud?", "ask", &[("about", "volume"), T], "'too loud' -> volume; '{t}' -> tracks"),
    way("how many db is {t}", "ask", &[("about", "volume"), T], "'db' -> volume; '{t}' -> tracks"),
    way("tell me how loud {t} is", "ask", &[("about", "volume"), T], "'how loud' -> volume; '{t}' -> tracks"),
    way("what's the gain on {t}", "ask", &[("about", "volume"), T], "'gain' -> volume; '{t}' -> tracks"),
    way("how much reverb is on {t}", "ask", &[("about", "reverb"), T], "'reverb' -> reverb; '{t}' -> tracks"),
    way("what's the reverb on {t}", "ask", &[("about", "reverb"), T], "'reverb' -> reverb; '{t}' -> tracks"),
    way("is there any reverb on {t}", "ask", &[("about", "reverb"), T], "'reverb' -> reverb; '{t}' -> tracks"),
    way("how wet is {t}", "ask", &[("about", "reverb"), T], "'wet' -> reverb; '{t}' -> tracks"),
    way("{t} reverb?", "ask", &[("about", "reverb"), T], "'reverb' -> reverb; '{t}' -> tracks"),
    way("how much delay does {t} have", "ask", &[("about", "delay"), T], "'delay' -> delay; '{t}' -> tracks"),
    way("is there echo on {t}", "ask", &[("about", "delay"), T], "'echo' -> delay; '{t}' -> tracks"),
    way("what's the delay on {t} set to", "ask", &[("about", "delay"), T], "'delay' -> delay; '{t}' -> tracks"),
    way("how much drive is on {t}", "ask", &[("about", "drive"), T], "'drive' -> drive; '{t}' -> tracks"),
    way("is {t} distorted", "ask", &[("about", "drive"), T], "'distorted' -> drive; '{t}' -> tracks"),
    way("how much distortion does {t} have", "ask", &[("about", "drive"), T], "'distortion' -> drive; '{t}' -> tracks"),
    way("what's the overdrive on {t}", "ask", &[("about", "drive"), T], "'overdrive' -> drive; '{t}' -> tracks"),
    way("how saturated is {t}", "ask", &[("about", "drive"), T], "'saturated' -> drive; '{t}' -> tracks"),
    way("where is {t} panned", "ask", &[("about", "pan"), T], "'panned' -> pan; '{t}' -> tracks"),
    way("is {t} panned left", "ask", &[("about", "pan"), T], "'panned' -> pan; '{t}' -> tracks"),
    way("what's the pan on {t}", "ask", &[("about", "pan"), T], "'pan' -> pan; '{t}' -> tracks"),
    way("which side is {t} on", "ask", &[("about", "pan"), T], "'which side' -> pan; '{t}' -> tracks"),
    way("is {t} in the center", "ask", &[("about", "pan"), T], "'center' -> pan; '{t}' -> tracks"),
    way("is {t} left or right", "ask", &[("about", "pan"), T], "'left or right' -> pan; '{t}' -> tracks"),
    way(
        "where does {t} sit in the stereo field",
        "ask",
        &[("about", "pan"), T],
        "'stereo field' -> pan; '{t}' -> tracks",
    ),
    way("what sound is {t}", "ask", &[("about", "sound"), T], "'sound' -> sound; '{t}' -> tracks"),
    way("what instrument is {t}", "ask", &[("about", "sound"), T], "'instrument' -> sound; '{t}' -> tracks"),
    way("which preset is {t} using", "ask", &[("about", "sound"), T], "'preset' -> sound; '{t}' -> tracks"),
    way("what kind of synth is {t}", "ask", &[("about", "sound"), T], "'synth' -> sound; '{t}' -> tracks"),
    way("what does {t} sound like", "ask", &[("about", "sound"), T], "'sound like' -> sound; '{t}' -> tracks"),
    way("{t} sound?", "ask", &[("about", "sound"), T], "'sound' -> sound; '{t}' -> tracks"),
    way("which sample is {t}", "ask", &[("about", "sound"), T], "'sample' -> sound; '{t}' -> tracks"),
    way("what patch is on {t}", "ask", &[("about", "sound"), T], "'patch' -> sound; '{t}' -> tracks"),
    way("is {t} muted", "ask", &[("about", "muted"), T], "'muted' -> muted; '{t}' -> tracks"),
    way("is {t} on mute", "ask", &[("about", "muted"), T], "'mute' -> muted; '{t}' -> tracks"),
    way("have i muted {t}", "ask", &[("about", "muted"), T], "'muted' -> muted; '{t}' -> tracks"),
    way("is {t} switched off", "ask", &[("about", "muted"), T], "'switched off' -> muted; '{t}' -> tracks"),
    way("where does {t} play", "ask", &[("about", "where"), T], "'where' -> where; '{t}' -> tracks"),
    way(
        "which sections does {t} play in",
        "ask",
        &[("about", "where"), T],
        "'which sections' -> where; '{t}' -> tracks",
    ),
    way("when does {t} come in", "ask", &[("about", "where"), T], "'come in' -> where; '{t}' -> tracks"),
    way("where do we hear {t}", "ask", &[("about", "where"), T], "'where' -> where; '{t}' -> tracks"),
    way("in which parts is {t}", "ask", &[("about", "where"), T], "'which parts' -> where; '{t}' -> tracks"),
    way(
        "does {t} play in {section}",
        "ask",
        &[("about", "where"), T, ("section", "{section}")],
        "'play in' -> where; '{t}' -> tracks; '{section}' -> section",
    ),
    way(
        "is {t} in {section}",
        "ask",
        &[("about", "where"), T, ("section", "{section}")],
        "'is {t} in' -> where; '{section}' -> section",
    ),
    way(
        "is {t} playing during {section}",
        "ask",
        &[("about", "where"), T, ("section", "{section}")],
        "'playing during' -> where; '{t}' -> tracks; '{section}' -> section",
    ),
    way(
        "what plays in {section}",
        "ask",
        &[("about", "playing"), ("section", "{section}")],
        "'what plays' -> playing; '{section}' -> section",
    ),
    way(
        "what's in {section}",
        "ask",
        &[("about", "playing"), ("section", "{section}")],
        "'what's in' -> playing; '{section}' -> section",
    ),
    way(
        "which tracks play in {section}",
        "ask",
        &[("about", "playing"), ("section", "{section}")],
        "'which tracks play' -> playing; '{section}' -> section",
    ),
    way(
        "what instruments are in {section}",
        "ask",
        &[("about", "playing"), ("section", "{section}")],
        "'what instruments' -> playing; '{section}' -> section",
    ),
    way("which tracks are playing", "ask", &[("about", "playing")], "'which tracks are playing' -> playing"),
    way("what's playing right now", "ask", &[("about", "playing")], "'what's playing' -> playing"),
    way("how long is the song", "ask", &[("about", "length")], "'how long' -> length"),
    way(
        "how long is {section}",
        "ask",
        &[("about", "length"), ("section", "{section}")],
        "'how long' -> length; '{section}' -> section",
    ),
    way("what's the song's length", "ask", &[("about", "length")], "'length' -> length"),
    way(
        "how many bars is {section}",
        "ask",
        &[("about", "length"), ("section", "{section}")],
        "'how many bars' -> length; '{section}' -> section",
    ),
    way("how long does it last", "ask", &[("about", "length")], "'how long' -> length"),
    way("what's the running time", "ask", &[("about", "length")], "'running time' -> length"),
    way("what key is it in", "ask", &[("about", "key")], "'key' -> key"),
    way("what key are we in", "ask", &[("about", "key")], "'key' -> key"),
    way("which key is the song in", "ask", &[("about", "key")], "'key' -> key"),
    way("what's the key", "ask", &[("about", "key")], "'key' -> key"),
    way("key?", "ask", &[("about", "key")], "'key' -> key"),
    way("what scale is it in", "ask", &[("about", "key")], "'scale' -> key"),
    way("what tempo is it", "ask", &[("about", "tempo")], "'tempo' -> tempo"),
    way("what's the bpm", "ask", &[("about", "tempo")], "'bpm' -> tempo"),
    way("how fast is the song", "ask", &[("about", "tempo")], "'how fast' -> tempo"),
    way("bpm?", "ask", &[("about", "tempo")], "'bpm' -> tempo"),
    way("what speed is it at", "ask", &[("about", "tempo")], "'speed' -> tempo"),
    way("how many beats per minute", "ask", &[("about", "tempo")], "'beats per minute' -> tempo"),
    way("what genre is this", "ask", &[("about", "genre")], "'genre' -> genre"),
    way("what style is the song", "ask", &[("about", "genre")], "'style' -> genre"),
    way("what kind of music is this", "ask", &[("about", "genre")], "'kind of music' -> genre"),
    way("which genre are we in", "ask", &[("about", "genre")], "'genre' -> genre"),
    way("what tracks are there", "ask", &[("about", "tracks")], "'what tracks' -> tracks"),
    way("how many tracks are there", "ask", &[("about", "tracks")], "'how many tracks' -> tracks"),
    way("what instruments are playing", "ask", &[("about", "tracks")], "'what instruments' -> tracks"),
    way("list the tracks", "ask", &[("about", "tracks")], "'list the tracks' -> tracks"),
    way("which instruments does the song have", "ask", &[("about", "tracks")], "'which instruments' -> tracks"),
    way("what sections are there", "ask", &[("about", "sections")], "'what sections' -> sections"),
    way("how is the song structured", "ask", &[("about", "sections")], "'structured' -> sections"),
    way("what's the structure", "ask", &[("about", "sections")], "'structure' -> sections"),
    way("how many sections does it have", "ask", &[("about", "sections")], "'how many sections' -> sections"),
    way("which track is the loudest", "ask", &[("about", "loudest")], "'loudest' -> loudest"),
    way("what's the loudest thing in the mix", "ask", &[("about", "loudest")], "'loudest' -> loudest"),
    way("what stands out the most in the mix", "ask", &[("about", "loudest")], "'stands out the most' -> loudest"),
    way("which track is the quietest", "ask", &[("about", "quietest")], "'quietest' -> quietest"),
    way("which instrument is the softest", "ask", &[("about", "quietest")], "'softest' -> quietest"),
];

/// what is said to the studio that no tool does: asked not to be done, wondered about (not what the song holds, which
/// `ask` answers), or done by an action
const NOT_ASKED: &[&str] = &[
    "don't mute {t}",
    "do not touch {t}",
    "leave {t} as it is",
    "never mind {t}",
    "i love {t}",
    "what is {t} playing",
    "why is {t} so quiet",
    "who made {t}",
    "can you save the song",
    "can you play it from the top",
    "please render the song",
    "open the mixer for {t}",
    "show me {t} in the notes",
    "record a take over {t}",
    "export {t} as a stem",
    "make a new song in {key}",
    "start a new song at {bpm} bpm",
    "how do i swap a sound",
    "what does reverb do",
    "explain what {t} does",
];

/// Ways of saying requests that other writers wrote, apart from those here, so that the lessons hold wordings no one
/// writer would think of: one a line, each the words with their slots (as `Way` has them), the tool it asks (or "none"
/// for a request no tool serves), its arguments, and the reasoning that derives them.
const WRITTEN: &str = include_str!("../data/ways.jsonl");

/// a way of saying a request from `WRITTEN`
#[derive(Deserialize)]
struct Written {
    say: String,
    tool: String,
    #[serde(default)]
    args: Map<String, Value>,
    #[serde(default)]
    why: String,
}

/// the ways of `WRITTEN` that read
fn written() -> Vec<Written> {
    WRITTEN.lines().filter(|l| !l.trim().is_empty()).filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// One way of saying a request: its words, with the slots a fill puts in (`{t}` the tracks, `{n}` a small number,
/// `{db}` decibels, `{p}` a percent, `{bpm}` a tempo, `{time}` a time, `{sound}`, `{key}`, `{change}`), the tool it
/// asks, its arguments (each a slot or a value of its own), and the reasoning that derives them.
struct Way {
    say: &'static str,
    tool: &'static str,
    args: &'static [(&'static str, &'static str)],
    why: &'static str,
}

const fn way(
    say: &'static str,
    tool: &'static str,
    args: &'static [(&'static str, &'static str)],
    why: &'static str,
) -> Way {
    Way { say, tool, args, why }
}

const T: (&str, &str) = ("tracks", "{t}");

const WAYS: &[Way] = &[
    way("undo", "undo", &[], "'undo' -> undo"),
    way("undo that", "undo", &[], "'undo that' -> undo"),
    way("undo the last {n} changes", "undo", &[("count", "{n}")], "'last {n} changes' -> count {n#}"),
    way("take back the last {n} edits", "undo", &[("count", "{n}")], "'take back' -> undo; 'last {n}' -> count {n#}"),
    way("go back {n} steps", "undo", &[("count", "{n}")], "'go back {n} steps' -> undo, count {n#}"),
    way("revert the last {n} things i did", "undo", &[("count", "{n}")], "'revert the last {n}' -> undo, count {n#}"),
    way("oops, undo it", "undo", &[], "'undo it' -> undo"),
    way("redo", "redo", &[], "'redo' -> redo"),
    way("redo the last {n}", "redo", &[("count", "{n}")], "'redo the last {n}' -> count {n#}"),
    way("bring back what i undid", "redo", &[], "'bring back what i undid' -> redo"),
    way("undo my undo", "redo", &[], "'undo my undo' -> redo"),
    way("go back to before {change}", "go_back", &[("change", "{change}")], "'before {change}' -> change '{change}'"),
    way(
        "lets go back to before {change}",
        "go_back",
        &[("change", "{change}")],
        "'before {change}' -> change '{change}'",
    ),
    way("revert to before {change}", "go_back", &[("change", "{change}")], "'before {change}' -> change '{change}'"),
    way(
        "i liked it better before {change}",
        "go_back",
        &[("change", "{change}")],
        "'before {change}' -> change '{change}'",
    ),
    way(
        "undo everything since {change}",
        "go_back",
        &[("change", "{change}")],
        "'everything since {change}' -> change '{change}'",
    ),
    way("make {t} louder", "set_volume", &[T, ("way", "louder")], "'{t}' -> tracks; 'louder' -> louder"),
    way("turn up {t}", "set_volume", &[T, ("way", "louder")], "'turn up' -> louder; '{t}' -> tracks"),
    way("{t} too quiet", "set_volume", &[T, ("way", "louder")], "'too quiet' -> louder; '{t}' -> tracks"),
    way("i can barely hear {t}", "set_volume", &[T, ("way", "louder")], "'barely hear' -> louder; '{t}' -> tracks"),
    way("boost {t} a little", "set_volume", &[T, ("way", "louder")], "'boost' -> louder; '{t}' -> tracks"),
    way("make {t} quieter", "set_volume", &[T, ("way", "quieter")], "'{t}' -> tracks; 'quieter' -> quieter"),
    way("turn {t} down", "set_volume", &[T, ("way", "quieter")], "'turn down' -> quieter; '{t}' -> tracks"),
    way("{t} way too loud", "set_volume", &[T, ("way", "quieter")], "'too loud' -> quieter; '{t}' -> tracks"),
    way("pull {t} back a bit", "set_volume", &[T, ("way", "quieter")], "'pull back' -> quieter; '{t}' -> tracks"),
    way("turn {t} up by {n} db", "set_volume", &[T, ("by_db", "{n}")], "'{t}' -> tracks; 'up by {n} db' -> by_db {n#}"),
    way(
        "lower {t} by {n} db",
        "set_volume",
        &[T, ("by_db", "-{n}")],
        "'{t}' -> tracks; 'lower by {n} db' -> by_db -{n#}",
    ),
    way("{t} down {n}db", "set_volume", &[T, ("by_db", "-{n}")], "'{t}' -> tracks; 'down {n}db' -> by_db -{n#}"),
    way("set {t} to {db} db", "set_volume", &[T, ("to_db", "{db}")], "'{t}' -> tracks; 'to {db} db' -> to_db {db}"),
    way("put {t} at {db}db", "set_volume", &[T, ("to_db", "{db}")], "'{t}' -> tracks; 'at {db}db' -> to_db {db}"),
    way("more distortion on {t}", "set_drive", &[T, ("way", "more")], "'more distortion' -> more; '{t}' -> tracks"),
    way("make {t} dirtier", "set_drive", &[T, ("way", "more")], "'dirtier' -> more drive; '{t}' -> tracks"),
    way("add some grit to {t}", "set_drive", &[T, ("way", "more")], "'grit' -> more drive; '{t}' -> tracks"),
    way("less drive on {t}", "set_drive", &[T, ("way", "less")], "'less drive' -> less; '{t}' -> tracks"),
    way("clean up {t}", "set_drive", &[T, ("way", "less")], "'clean up' -> less drive; '{t}' -> tracks"),
    way(
        "set the overdrive on {t} to {p}%",
        "set_drive",
        &[T, ("to_percent", "{p}")],
        "'{t}' -> tracks; '{p}%' -> to_percent {p}",
    ),
    way(
        "lets increase overload for {t} to {p}%",
        "set_drive",
        &[T, ("to_percent", "{p}")],
        "'overload' -> drive; '{t}' -> tracks; '{p}%' -> to_percent {p}",
    ),
    way(
        "remove the distortion from {t}",
        "set_drive",
        &[T, ("to_percent", "0")],
        "'remove the distortion' -> to_percent 0; '{t}' -> tracks",
    ),
    way("more reverb on {t}", "set_reverb", &[T, ("way", "more")], "'more reverb' -> more; '{t}' -> tracks"),
    way("put {t} in a big hall", "set_reverb", &[T, ("way", "more")], "'big hall' -> more reverb; '{t}' -> tracks"),
    way("make {t} wetter", "set_reverb", &[T, ("way", "more")], "'wetter' -> more reverb; '{t}' -> tracks"),
    way("less reverb on {t}", "set_reverb", &[T, ("way", "less")], "'less reverb' -> less; '{t}' -> tracks"),
    way("dry up {t}", "set_reverb", &[T, ("way", "less")], "'dry up' -> less reverb; '{t}' -> tracks"),
    way("{t} drowning in reverb", "set_reverb", &[T, ("way", "less")], "'drowning in reverb' -> less; '{t}' -> tracks"),
    way(
        "set the reverb on {t} to {p}%",
        "set_reverb",
        &[T, ("to_percent", "{p}")],
        "'{t}' -> tracks; '{p}%' -> to_percent {p}",
    ),
    way(
        "take the reverb off {t}",
        "set_reverb",
        &[T, ("to_percent", "0")],
        "'reverb off' -> to_percent 0; '{t}' -> tracks",
    ),
    way("more delay on {t}", "set_delay", &[T, ("way", "more")], "'more delay' -> more; '{t}' -> tracks"),
    way("add echo to {t}", "set_delay", &[T, ("way", "more")], "'add echo' -> more delay; '{t}' -> tracks"),
    way("less echo on {t}", "set_delay", &[T, ("way", "less")], "'less echo' -> less delay; '{t}' -> tracks"),
    way(
        "set the delay on {t} to {p}%",
        "set_delay",
        &[T, ("to_percent", "{p}")],
        "'{t}' -> tracks; '{p}%' -> to_percent {p}",
    ),
    way("no delay on {t}", "set_delay", &[T, ("to_percent", "0")], "'no delay' -> to_percent 0; '{t}' -> tracks"),
    way("pan {t} left", "pan", &[T, ("side", "left")], "'{t}' -> tracks; 'left' -> side left"),
    way("move {t} to the right", "pan", &[T, ("side", "right")], "'{t}' -> tracks; 'right' -> side right"),
    way(
        "pan {t} hard right",
        "pan",
        &[T, ("side", "right"), ("amount", "hard")],
        "'hard right' -> side right, amount hard",
    ),
    way(
        "{t} a little to the left",
        "pan",
        &[T, ("side", "left"), ("amount", "a bit")],
        "'a little to the left' -> side left, amount a bit",
    ),
    way("center {t}", "pan", &[T, ("side", "center")], "'center' -> side center; '{t}' -> tracks"),
    way("put {t} in the middle", "pan", &[T, ("side", "center")], "'middle' -> side center; '{t}' -> tracks"),
    way("set the tempo to {bpm}", "set_tempo", &[("bpm", "{bpm}")], "'tempo to {bpm}' -> bpm {bpm}"),
    way("make it {bpm} bpm", "set_tempo", &[("bpm", "{bpm}")], "'{bpm} bpm' -> bpm {bpm}"),
    way("make it faster", "set_tempo", &[("way", "faster")], "'faster' -> faster"),
    way("it drags, speed it up", "set_tempo", &[("way", "faster")], "'speed it up' -> faster"),
    way("slow it down a little", "set_tempo", &[("way", "slower")], "'slow it down' -> slower"),
    way("speed it up by {n} bpm", "set_tempo", &[("by_bpm", "{n}")], "'up by {n} bpm' -> by_bpm {n#}"),
    way("drop the tempo by {n}", "set_tempo", &[("by_bpm", "-{n}")], "'drop by {n}' -> by_bpm -{n#}"),
    way("change the key to {key}", "set_key", &[("key", "{key}")], "'{key}' -> key"),
    way("put it in {key}", "set_key", &[("key", "{key}")], "'in {key}' -> key '{key}'"),
    way("transpose it to {key}", "set_key", &[("key", "{key}")], "'to {key}' -> key '{key}'"),
    way("swap {t} for {sound}", "swap_sound", &[T, ("sound", "{sound}")], "'{t}' -> tracks; 'for {sound}' -> sound"),
    way("use {sound} for {t}", "swap_sound", &[T, ("sound", "{sound}")], "'use {sound}' -> sound; '{t}' -> tracks"),
    way(
        "replace {t} with {sound}",
        "swap_sound",
        &[T, ("sound", "{sound}")],
        "'{t}' -> tracks; 'with {sound}' -> sound",
    ),
    way("try a different sound for {t}", "swap_sound", &[T], "'different sound' -> swap; '{t}' -> tracks"),
    way("cut {t} from {time}", "cut_track", &[T, ("from", "{time}")], "'{t}' -> tracks; 'from {time}' -> from {time}"),
    way("no {t} after {time}", "cut_track", &[T, ("from", "{time}")], "'{t}' -> tracks; 'after {time}' -> from {time}"),
    way(
        "{t} should stop at {time}",
        "cut_track",
        &[T, ("from", "{time}")],
        "'{t}' -> tracks; 'stop at {time}' -> from {time}",
    ),
    way("mute {t}", "mute", &[T], "'mute' -> mute; '{t}' -> tracks"),
    way("silence {t} for now", "mute", &[T], "'silence' -> mute; '{t}' -> tracks"),
    way("kill {t} for a bit", "mute", &[T], "'kill for a bit' -> mute; '{t}' -> tracks"),
    way("unmute {t}", "unmute", &[T], "'unmute' -> unmute; '{t}' -> tracks"),
    way("bring {t} back in", "unmute", &[T], "'bring back in' -> unmute; '{t}' -> tracks"),
    way("solo {t}", "solo", &[T], "'solo' -> solo; '{t}' -> tracks"),
    way("let me hear only {t}", "solo", &[T], "'only' -> solo; '{t}' -> tracks"),
    way("just {t} please", "solo", &[T], "'just' -> solo; '{t}' -> tracks"),
    way("remove {t}", "remove_track", &[T], "'remove' -> remove_track; '{t}' -> tracks"),
    way("get rid of {t} completely", "remove_track", &[T], "'get rid of' -> remove_track; '{t}' -> tracks"),
    way("delete {t}", "remove_track", &[T], "'delete' -> remove_track; '{t}' -> tracks"),
];

/// More ways of saying the same things: other words and other shapes of a request, its numbers in words too.
const MORE: &[Way] = &[
    way("undo it", "undo", &[], "'undo it' -> undo"),
    way("undo please", "undo", &[], "'undo' -> undo"),
    way("ctrl z", "undo", &[], "'ctrl z' -> undo"),
    way("take that back", "undo", &[], "'take that back' -> undo"),
    way("scrap that", "undo", &[], "'scrap that' -> undo"),
    way("i didn't like that, undo it", "undo", &[], "'undo it' -> undo"),
    way("cancel my last change", "undo", &[], "'cancel my last change' -> undo"),
    way("revert that", "undo", &[], "'revert that' -> undo"),
    way("can you undo the last {n}", "undo", &[("count", "{n}")], "'the last {n}' -> count {n#}"),
    way("undo {n} times", "undo", &[("count", "{n}")], "'{n} times' -> count {n#}"),
    way("roll back the last {n} edits", "undo", &[("count", "{n}")], "'roll back' -> undo; 'last {n}' -> count {n#}"),
    way("step back {n} times", "undo", &[("count", "{n}")], "'step back' -> undo; '{n} times' -> count {n#}"),
    way("scrap the last {n} things", "undo", &[("count", "{n}")], "'scrap the last {n}' -> undo, count {n#}"),
    way("undo the previous {n} changes", "undo", &[("count", "{n}")], "'previous {n}' -> count {n#}"),
    way("redo that", "redo", &[], "'redo that' -> redo"),
    way("redo please", "redo", &[], "'redo' -> redo"),
    way("put that change back", "redo", &[], "'put that change back' -> redo"),
    way("reapply what i undid", "redo", &[], "'what i undid' -> redo"),
    way("redo {n} times", "redo", &[("count", "{n}")], "'redo {n} times' -> count {n#}"),
    way("redo the last {n} undone changes", "redo", &[("count", "{n}")], "'last {n}' -> count {n#}"),
    way("back to before {change}", "go_back", &[("change", "{change}")], "'before {change}' -> change '{change}'"),
    way(
        "take the song back to before {change}",
        "go_back",
        &[("change", "{change}")],
        "'before {change}' -> change '{change}'",
    ),
    way(
        "restore the song from before {change}",
        "go_back",
        &[("change", "{change}")],
        "'from before {change}' -> change '{change}'",
    ),
    way("rewind to before {change}", "go_back", &[("change", "{change}")], "'before {change}' -> change '{change}'"),
    way(
        "can we go back to before {change}",
        "go_back",
        &[("change", "{change}")],
        "'before {change}' -> change '{change}'",
    ),
    way(
        "revert everything after {change}",
        "go_back",
        &[("change", "{change}")],
        "'everything after {change}' -> change '{change}'",
    ),
    way(
        "go back to how it was before {change}",
        "go_back",
        &[("change", "{change}")],
        "'before {change}' -> change '{change}'",
    ),
    way("louder {t}", "set_volume", &[T, ("way", "louder")], "'louder' -> louder; '{t}' -> tracks"),
    way("{t} louder please", "set_volume", &[T, ("way", "louder")], "'louder' -> louder; '{t}' -> tracks"),
    way("raise {t}", "set_volume", &[T, ("way", "louder")], "'raise' -> louder; '{t}' -> tracks"),
    way("bring {t} up", "set_volume", &[T, ("way", "louder")], "'bring up' -> louder; '{t}' -> tracks"),
    way("push {t} up a bit", "set_volume", &[T, ("way", "louder")], "'push up' -> louder; '{t}' -> tracks"),
    way("more volume on {t}", "set_volume", &[T, ("way", "louder")], "'more volume' -> louder; '{t}' -> tracks"),
    way("gimme more {t}", "set_volume", &[T, ("way", "louder")], "'more' -> louder; '{t}' -> tracks"),
    way("{t} are buried", "set_volume", &[T, ("way", "louder")], "'buried' -> louder; '{t}' -> tracks"),
    way("i want to hear more of {t}", "set_volume", &[T, ("way", "louder")], "'hear more' -> louder; '{t}' -> tracks"),
    way("{t} could be louder", "set_volume", &[T, ("way", "louder")], "'louder' -> louder; '{t}' -> tracks"),
    way("can you make {t} louder", "set_volume", &[T, ("way", "louder")], "'louder' -> louder; '{t}' -> tracks"),
    way("quieter {t} please", "set_volume", &[T, ("way", "quieter")], "'quieter' -> quieter; '{t}' -> tracks"),
    way("lower {t}", "set_volume", &[T, ("way", "quieter")], "'lower' -> quieter; '{t}' -> tracks"),
    way("bring {t} down a bit", "set_volume", &[T, ("way", "quieter")], "'bring down' -> quieter; '{t}' -> tracks"),
    way("{t} is a bit loud", "set_volume", &[T, ("way", "quieter")], "'a bit loud' -> quieter; '{t}' -> tracks"),
    way("{t} too much", "set_volume", &[T, ("way", "quieter")], "'too much' -> quieter; '{t}' -> tracks"),
    way("make {t} less loud", "set_volume", &[T, ("way", "quieter")], "'less loud' -> quieter; '{t}' -> tracks"),
    way("{t} need to be quieter", "set_volume", &[T, ("way", "quieter")], "'quieter' -> quieter; '{t}' -> tracks"),
    way(
        "raise {t} by {n} db",
        "set_volume",
        &[T, ("by_db", "{n}")],
        "'{t}' -> tracks; 'raise by {n} db' -> by_db {n#}",
    ),
    way("bring {t} up {n} db", "set_volume", &[T, ("by_db", "{n}")], "'{t}' -> tracks; 'up {n} db' -> by_db {n#}"),
    way("{t} up {n}db", "set_volume", &[T, ("by_db", "{n}")], "'{t}' -> tracks; 'up {n}db' -> by_db {n#}"),
    way(
        "boost {t} {n} decibels",
        "set_volume",
        &[T, ("by_db", "{n}")],
        "'{t}' -> tracks; 'boost {n} decibels' -> by_db {n#}",
    ),
    way(
        "turn down {t} by {n} db",
        "set_volume",
        &[T, ("by_db", "-{n}")],
        "'{t}' -> tracks; 'down by {n} db' -> by_db -{n#}",
    ),
    way("drop {t} {n} db", "set_volume", &[T, ("by_db", "-{n}")], "'{t}' -> tracks; 'drop {n} db' -> by_db -{n#}"),
    way("cut {t} by {n} db", "set_volume", &[T, ("by_db", "-{n}")], "'{t}' -> tracks; 'cut by {n} db' -> by_db -{n#}"),
    way("{t} volume to {db} db", "set_volume", &[T, ("to_db", "{db}")], "'{t}' -> tracks; 'to {db} db' -> to_db {db}"),
    way("turn {t} to {db}db", "set_volume", &[T, ("to_db", "{db}")], "'{t}' -> tracks; 'to {db}db' -> to_db {db}"),
    way("more grit on {t}", "set_drive", &[T, ("way", "more")], "'more grit' -> more drive; '{t}' -> tracks"),
    way(
        "more crunch on {t} please",
        "set_drive",
        &[T, ("way", "more")],
        "'more crunch' -> more drive; '{t}' -> tracks",
    ),
    way("distort {t} more", "set_drive", &[T, ("way", "more")], "'distort more' -> more drive; '{t}' -> tracks"),
    way("saturate {t}", "set_drive", &[T, ("way", "more")], "'saturate' -> more drive; '{t}' -> tracks"),
    way(
        "crank the overdrive on {t}",
        "set_drive",
        &[T, ("way", "more")],
        "'crank the overdrive' -> more drive; '{t}' -> tracks",
    ),
    way(
        "make {t} sound more distorted",
        "set_drive",
        &[T, ("way", "more")],
        "'more distorted' -> more drive; '{t}' -> tracks",
    ),
    way(
        "give {t} some distortion",
        "set_drive",
        &[T, ("way", "more")],
        "'some distortion' -> more drive; '{t}' -> tracks",
    ),
    way("{t} too clean", "set_drive", &[T, ("way", "more")], "'too clean' -> more drive; '{t}' -> tracks"),
    way(
        "a bit less saturation on {t}",
        "set_drive",
        &[T, ("way", "less")],
        "'less saturation' -> less drive; '{t}' -> tracks",
    ),
    way("{t} is too distorted", "set_drive", &[T, ("way", "less")], "'too distorted' -> less drive; '{t}' -> tracks"),
    way("{t} too fuzzy", "set_drive", &[T, ("way", "less")], "'too fuzzy' -> less drive; '{t}' -> tracks"),
    way(
        "reduce the distortion on {t}",
        "set_drive",
        &[T, ("way", "less")],
        "'reduce the distortion' -> less drive; '{t}' -> tracks",
    ),
    way(
        "drive {t} to {p}%",
        "set_drive",
        &[T, ("to_percent", "{p}")],
        "'{t}' -> tracks; 'drive to {p}%' -> to_percent {p}",
    ),
    way(
        "{t} drive at {p} percent",
        "set_drive",
        &[T, ("to_percent", "{p}")],
        "'{t}' -> tracks; '{p} percent' -> to_percent {p}",
    ),
    way(
        "distort {t} to {p}%",
        "set_drive",
        &[T, ("to_percent", "{p}")],
        "'{t}' -> tracks; 'distort to {p}%' -> to_percent {p}",
    ),
    way(
        "take the drive off {t}",
        "set_drive",
        &[T, ("to_percent", "0")],
        "'drive off' -> to_percent 0; '{t}' -> tracks",
    ),
    way("add reverb to {t}", "set_reverb", &[T, ("way", "more")], "'add reverb' -> more; '{t}' -> tracks"),
    way("drench {t} in reverb", "set_reverb", &[T, ("way", "more")], "'drench in reverb' -> more; '{t}' -> tracks"),
    way("{t} needs more room", "set_reverb", &[T, ("way", "more")], "'more room' -> more reverb; '{t}' -> tracks"),
    way(
        "make {t} sound bigger, more space",
        "set_reverb",
        &[T, ("way", "more")],
        "'more space' -> more reverb; '{t}' -> tracks",
    ),
    way("add some ambience to {t}", "set_reverb", &[T, ("way", "more")], "'ambience' -> more reverb; '{t}' -> tracks"),
    way("{t} sound too dry", "set_reverb", &[T, ("way", "more")], "'too dry' -> more reverb; '{t}' -> tracks"),
    way("a little more reverb on {t}", "set_reverb", &[T, ("way", "more")], "'more reverb' -> more; '{t}' -> tracks"),
    way("too much reverb on {t}", "set_reverb", &[T, ("way", "less")], "'too much reverb' -> less; '{t}' -> tracks"),
    way("{t} too roomy", "set_reverb", &[T, ("way", "less")], "'too roomy' -> less reverb; '{t}' -> tracks"),
    way("make {t} drier", "set_reverb", &[T, ("way", "less")], "'drier' -> less reverb; '{t}' -> tracks"),
    way("{t} reverb at {p}%", "set_reverb", &[T, ("to_percent", "{p}")], "'{t}' -> tracks; '{p}%' -> to_percent {p}"),
    way(
        "reverb on {t} to {p} percent",
        "set_reverb",
        &[T, ("to_percent", "{p}")],
        "'{t}' -> tracks; '{p} percent' -> to_percent {p}",
    ),
    way("no reverb on {t}", "set_reverb", &[T, ("to_percent", "0")], "'no reverb' -> to_percent 0; '{t}' -> tracks"),
    way(
        "give {t} a slapback echo",
        "set_delay",
        &[T, ("way", "more")],
        "'slapback echo' -> more delay; '{t}' -> tracks",
    ),
    way("make {t} echo more", "set_delay", &[T, ("way", "more")], "'echo more' -> more delay; '{t}' -> tracks"),
    way("a touch more delay on {t}", "set_delay", &[T, ("way", "more")], "'more delay' -> more; '{t}' -> tracks"),
    way("echo on {t} please", "set_delay", &[T, ("way", "more")], "'echo' -> more delay; '{t}' -> tracks"),
    way("less delay on {t}", "set_delay", &[T, ("way", "less")], "'less delay' -> less; '{t}' -> tracks"),
    way("turn the delay down on {t}", "set_delay", &[T, ("way", "less")], "'delay down' -> less; '{t}' -> tracks"),
    way(
        "echo on {t} at {p} percent",
        "set_delay",
        &[T, ("to_percent", "{p}")],
        "'{t}' -> tracks; '{p} percent' -> to_percent {p}",
    ),
    way("{t} delay to {p}%", "set_delay", &[T, ("to_percent", "{p}")], "'{t}' -> tracks; 'to {p}%' -> to_percent {p}"),
    way(
        "kill the echo on {t}",
        "set_delay",
        &[T, ("to_percent", "0")],
        "'kill the echo' -> to_percent 0; '{t}' -> tracks",
    ),
    way(
        "turn off the delay on {t}",
        "set_delay",
        &[T, ("to_percent", "0")],
        "'delay off' -> to_percent 0; '{t}' -> tracks",
    ),
    way("push {t} over to the left", "pan", &[T, ("side", "left")], "'{t}' -> tracks; 'to the left' -> side left"),
    way(
        "{t} should sit on the right side",
        "pan",
        &[T, ("side", "right")],
        "'{t}' -> tracks; 'right side' -> side right",
    ),
    way(
        "hard left for {t}",
        "pan",
        &[T, ("side", "left"), ("amount", "hard")],
        "'hard left' -> side left, amount hard",
    ),
    way(
        "pan {t} slightly right",
        "pan",
        &[T, ("side", "right"), ("amount", "a bit")],
        "'slightly right' -> side right, amount a bit",
    ),
    way(
        "pan {t} a bit left",
        "pan",
        &[T, ("side", "left"), ("amount", "a bit")],
        "'a bit left' -> side left, amount a bit",
    ),
    way("centre {t}", "pan", &[T, ("side", "center")], "'centre' -> side center; '{t}' -> tracks"),
    way("move {t} to the middle", "pan", &[T, ("side", "center")], "'middle' -> side center; '{t}' -> tracks"),
    way("bpm {bpm}", "set_tempo", &[("bpm", "{bpm}")], "'bpm {bpm}' -> bpm {bpm}"),
    way("change the bpm to {bpm}", "set_tempo", &[("bpm", "{bpm}")], "'bpm to {bpm}' -> bpm {bpm}"),
    way("{bpm} bpm please", "set_tempo", &[("bpm", "{bpm}")], "'{bpm} bpm' -> bpm {bpm}"),
    way("can it be {bpm} bpm", "set_tempo", &[("bpm", "{bpm}")], "'{bpm} bpm' -> bpm {bpm}"),
    way("bump the tempo to {bpm}", "set_tempo", &[("bpm", "{bpm}")], "'tempo to {bpm}' -> bpm {bpm}"),
    way("make it {bpm}", "set_tempo", &[("bpm", "{bpm}")], "'make it {bpm}' -> bpm {bpm}"),
    way("the tempo should be {bpm}", "set_tempo", &[("bpm", "{bpm}")], "'tempo {bpm}' -> bpm {bpm}"),
    way("faster please", "set_tempo", &[("way", "faster")], "'faster' -> faster"),
    way("speed up the song", "set_tempo", &[("way", "faster")], "'speed up' -> faster"),
    way("make the song quicker", "set_tempo", &[("way", "faster")], "'quicker' -> faster"),
    way("it's too slow", "set_tempo", &[("way", "faster")], "'too slow' -> faster"),
    way("speed it up a bit", "set_tempo", &[("way", "faster")], "'speed it up' -> faster"),
    way("slow it down", "set_tempo", &[("way", "slower")], "'slow it down' -> slower"),
    way("a bit slower please", "set_tempo", &[("way", "slower")], "'slower' -> slower"),
    way("too fast, slow it down", "set_tempo", &[("way", "slower")], "'too fast' -> slower"),
    way("slow the whole thing down", "set_tempo", &[("way", "slower")], "'slow down' -> slower"),
    way("up the tempo by {n}", "set_tempo", &[("by_bpm", "{n}")], "'up by {n}' -> by_bpm {n#}"),
    way("{n} bpm faster", "set_tempo", &[("by_bpm", "{n}")], "'{n} bpm faster' -> by_bpm {n#}"),
    way("knock the tempo down by {n}", "set_tempo", &[("by_bpm", "-{n}")], "'down by {n}' -> by_bpm -{n#}"),
    way("slow it down by {n} bpm", "set_tempo", &[("by_bpm", "-{n}")], "'down by {n} bpm' -> by_bpm -{n#}"),
    way("in {key} please", "set_key", &[("key", "{key}")], "'in {key}' -> key '{key}'"),
    way("move the song to {key}", "set_key", &[("key", "{key}")], "'to {key}' -> key '{key}'"),
    way("switch the key to {key}", "set_key", &[("key", "{key}")], "'key to {key}' -> key '{key}'"),
    way("can we hear it in {key}", "set_key", &[("key", "{key}")], "'in {key}' -> key '{key}'"),
    way("lets try it in {key}", "set_key", &[("key", "{key}")], "'in {key}' -> key '{key}'"),
    way("key of {key}", "set_key", &[("key", "{key}")], "'key of {key}' -> key '{key}'"),
    way("make {t} {sound}", "swap_sound", &[T, ("sound", "{sound}")], "'{t}' -> tracks; '{sound}' -> sound"),
    way("put {sound} on {t}", "swap_sound", &[T, ("sound", "{sound}")], "'{sound}' -> sound; '{t}' -> tracks"),
    way("change {t} to {sound}", "swap_sound", &[T, ("sound", "{sound}")], "'{t}' -> tracks; 'to {sound}' -> sound"),
    way("try {t} as {sound}", "swap_sound", &[T, ("sound", "{sound}")], "'{t}' -> tracks; 'as {sound}' -> sound"),
    way("i want {t} to be {sound}", "swap_sound", &[T, ("sound", "{sound}")], "'{t}' -> tracks; 'be {sound}' -> sound"),
    way("play {t} on {sound}", "swap_sound", &[T, ("sound", "{sound}")], "'{t}' -> tracks; 'on {sound}' -> sound"),
    way("give {t} another sound", "swap_sound", &[T], "'another sound' -> swap; '{t}' -> tracks"),
    way("a new sound for {t}", "swap_sound", &[T], "'new sound' -> swap; '{t}' -> tracks"),
    way("cut {t} out at {time}", "cut_track", &[T, ("from", "{time}")], "'{t}' -> tracks; 'at {time}' -> from {time}"),
    way("stop {t} at {time}", "cut_track", &[T, ("from", "{time}")], "'{t}' -> tracks; 'at {time}' -> from {time}"),
    way(
        "take {t} out from {time}",
        "cut_track",
        &[T, ("from", "{time}")],
        "'{t}' -> tracks; 'from {time}' -> from {time}",
    ),
    way("lose {t} from {time}", "cut_track", &[T, ("from", "{time}")], "'{t}' -> tracks; 'from {time}' -> from {time}"),
    way(
        "{t} should drop out at {time}",
        "cut_track",
        &[T, ("from", "{time}")],
        "'{t}' -> tracks; 'at {time}' -> from {time}",
    ),
    way(
        "kill {t} from {time} on",
        "cut_track",
        &[T, ("from", "{time}")],
        "'{t}' -> tracks; 'from {time}' -> from {time}",
    ),
    way(
        "after {time} no more {t}",
        "cut_track",
        &[T, ("from", "{time}")],
        "'after {time}' -> from {time}; '{t}' -> tracks",
    ),
    way("end {t} at {time}", "cut_track", &[T, ("from", "{time}")], "'{t}' -> tracks; 'at {time}' -> from {time}"),
    way("shut {t} off for now", "mute", &[T], "'shut off' -> mute; '{t}' -> tracks"),
    way("turn off {t}", "mute", &[T], "'turn off' -> mute; '{t}' -> tracks"),
    way("turn {t} off", "mute", &[T], "'turn off' -> mute; '{t}' -> tracks"),
    way("can you mute {t}", "mute", &[T], "'mute' -> mute; '{t}' -> tracks"),
    way("mute {t} for a bit", "mute", &[T], "'mute' -> mute; '{t}' -> tracks"),
    way("bring back {t}", "unmute", &[T], "'bring back' -> unmute; '{t}' -> tracks"),
    way("turn {t} back on", "unmute", &[T], "'back on' -> unmute; '{t}' -> tracks"),
    way("unmute {t} please", "unmute", &[T], "'unmute' -> unmute; '{t}' -> tracks"),
    way("only {t}", "solo", &[T], "'only' -> solo; '{t}' -> tracks"),
    way("play {t} on its own", "solo", &[T], "'on its own' -> solo; '{t}' -> tracks"),
    way("i only want to hear {t}", "solo", &[T], "'only' -> solo; '{t}' -> tracks"),
    way("can i hear just {t}", "solo", &[T], "'just' -> solo; '{t}' -> tracks"),
    way("solo {t} for a second", "solo", &[T], "'solo' -> solo; '{t}' -> tracks"),
    way("throw out {t}", "remove_track", &[T], "'throw out' -> remove_track; '{t}' -> tracks"),
    way("scrap {t} track", "remove_track", &[T], "'scrap' -> remove_track; '{t}' -> tracks"),
    way("i don't want {t} at all", "remove_track", &[T], "'don't want at all' -> remove_track; '{t}' -> tracks"),
    way("remove {t} entirely", "remove_track", &[T], "'remove' -> remove_track; '{t}' -> tracks"),
    way("take {t} out of the song", "remove_track", &[T], "'out of the song' -> remove_track; '{t}' -> tracks"),
];

/// requests no tool serves: they find the studio's actions instead, or nothing
const NOTHING: &[&str] = &[
    "hey there",
    "hi ludwie",
    "nice one",
    "that's sick",
    "wow",
    "this slaps",
    "love it",
    "so good",
    "great job",
    "awesome",
    "cool",
    "haha",
    "ok",
    "okay cool",
    "sounds great",
    "i like the bass",
    "the vocals sound nice",
    "perfect",
    "amazing work",
    "what's up",
    "how's it going",
    "one sec",
    "hmm",
    "interesting",
    "let me think",
    "what's the weather like",
    "hello",
    "thanks",
    "who are you",
    "tell me a joke",
    "write me a poem",
    "what time is it",
    "save",
    "save the song",
    "open a project",
    "export the song as a wav",
    "new song",
    "make a new song",
    "play",
    "stop",
    "render it",
    "show me the mixer",
    "open the script",
    "how do i record my voice",
    "how loud is it",
    "is this any good",
    "make it sound better",
    "make it groovier",
    "do something cool",
    "rate my song",
    "connect an assistant",
    "download the sample packs",
    "don't mute the drums",
];

/// what a lesson's slots are filled with
struct Fill {
    t: String,
    n: u32,
    /// the small number as it is said: in digits, or in words
    n_said: String,
    db: i32,
    p: u32,
    bpm: u32,
    time: String,
    sound: &'static str,
    key: &'static str,
    change: &'static str,
    section: &'static str,
}

/// small numbers in words, as requests say them
const NUMBER_WORDS: [&str; 10] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];

impl Fill {
    fn draw(rng: &mut Rng) -> Fill {
        let n = 1 + rng.below(9) as u32;
        Fill {
            t: tracks(rng),
            n,
            n_said: if rng.below(5) < 2 { NUMBER_WORDS[n as usize - 1].to_string() } else { n.to_string() },
            db: -12 + rng.below(16) as i32,
            p: 5 * rng.below(21) as u32,
            bpm: 60 + 2 * rng.below(60) as u32,
            time: format!("{}:{:02}", rng.below(4), rng.below(60)),
            sound: rng.pick(SOUNDS),
            key: rng.pick(KEYS),
            change: rng.pick(CHANGES),
            section: rng.pick(SECTIONS),
        }
    }

    /// the words, the small number as it is said
    fn put(&self, s: &str) -> String {
        self.put_with(s, &self.n_said)
    }

    /// an argument: a number where its slot is one (the small number as a number, however it is said), else the
    /// words it stands for
    fn value(&self, v: &str) -> Value {
        let filled = self.put_with(v, &self.n.to_string());
        match filled.parse::<f64>() {
            Ok(x) if !v.contains("{t}") && !v.contains("{time}") && !v.contains("{key}") => json!(x),
            // a sound is said with its article; the argument is the sound
            _ if v.contains("{sound}") => {
                json!(["an ", "a ", "some "].iter().find_map(|a| filled.strip_prefix(a)).unwrap_or(&filled))
            }
            _ => json!(filled),
        }
    }

    fn put_with(&self, s: &str, n: &str) -> String {
        // `{x#}`: the number in digits, as a reasoning gives it (the written ways use it for every number they quote)
        s.replace("{n#}", &self.n.to_string())
            .replace("{db#}", &self.db.to_string())
            .replace("{p#}", &self.p.to_string())
            .replace("{bpm#}", &self.bpm.to_string())
            .replace("{t}", &self.t)
            .replace("{n}", n)
            .replace("{db}", &self.db.to_string())
            .replace("{p}", &self.p.to_string())
            .replace("{bpm}", &self.bpm.to_string())
            .replace("{time}", &self.time)
            .replace("{sound}", self.sound)
            .replace("{key}", self.key)
            .replace("{change}", self.change)
            .replace("{section}", self.section)
    }
}

/// the tracks a lesson names: one way of saying some, or one in six times two of them together ("the hats and the kick")
fn tracks(rng: &mut Rng) -> String {
    let one = rng.pick(TRACKS);
    if rng.below(6) != 0 || one.contains(" and ") || one.starts_with("everything") {
        return one.to_string();
    }
    let other = rng.pick(TRACKS);
    if other == one || other.contains(" and ") || other.starts_with("everything") {
        return one.to_string();
    }
    format!("{one} and {other}")
}

const TRACKS: &[&str] = &[
    "the kick",
    "the kick drum",
    "the snare",
    "the hats",
    "the hi-hats",
    "the toms",
    "the clap",
    "the drums",
    "the whole kit",
    "the bass",
    "the bassline",
    "the sub",
    "the guitar",
    "the guitars",
    "the piano",
    "the keys",
    "the vocals",
    "the vox",
    "the lead",
    "the melody",
    "the whistle",
    "the pad",
    "the strings",
    "the organ",
    "the choir",
    "the kick and the snare",
    "the bass and drums",
    "the 808",
    "the rhodes",
    "the arp",
    "the perc",
    "the shaker",
    "the ride",
    "the crash",
    "the sax",
    "the horns",
    "the bells",
    "the chords",
    "the stabs",
    "the riser",
    "the vocal chop",
    "the backing vocals",
    "the bass guitar",
    "the open hat",
    "the rim",
    "the acid line",
    "the lead synth",
    "my vocal",
    "that bassline",
    "hats",
    "snare",
    "the guitar and the piano",
    "everything except the vocals",
    "kick",
    "vocals",
    "drums",
];

const SOUNDS: &[&str] =
    &["an organ", "a pluck", "an 808", "a reese", "a supersaw", "a snare", "a warm pad", "a shaker"];

const KEYS: &[&str] = &[
    "A minor",
    "C major",
    "D minor",
    "E flat major",
    "F sharp minor",
    "G major",
    "B minor",
    "e minor",
    "d major",
    "Bb major",
    "C# minor",
    "g minor",
    "e flat minor",
    "E flat minor",
    "e major",
    "f sharp major",
    "A flat major",
    "c minor",
    "C sharp minor",
    "Db major",
    "g# minor",
    "b major",
    "F major",
    "a minor",
];

const SECTIONS: &[&str] = &[
    "the intro",
    "the verse",
    "the chorus",
    "the drop",
    "the break",
    "the breakdown",
    "the build",
    "the buildup",
    "the outro",
    "the hook",
    "the bridge",
    "the second drop",
    "the first verse",
    "the last chorus",
];

const CHANGES: &[&str] = &[
    "i turned the bass down",
    "we made it faster",
    "we added the strings",
    "the tempo went up",
    "we added the whistles",
    "the whistle",
    "the tempo change",
    "it got faster",
    "the bass got quieter",
    "we changed the bass level",
    "the strings came in",
    "the string pad",
];

/// a small deterministic random generator (xorshift), for lessons that are the same for the same seed
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the model's explicit "no tool" is told from a call and from text it cannot read
    #[test]
    fn an_empty_call_is_the_model_saying_no_change() {
        assert!(says_none("<think>\npraise, no change\n</think>\n<tool_call>[]</tool_call><|im_end|>"));
        assert!(says_none("<tool_call> [] </tool_call>"));
        let call = r#"<tool_call>[{"name":"set_volume","arguments":{"tracks":"the lead","way":"louder"}}]</tool_call>"#;
        assert!(!says_none(call));
        assert!(!says_none("<tool_call>[</tool_call>"), "unreadable is no decision");
        assert!(!says_none("no call at all"));
    }

    #[test]
    fn a_call_that_says_which_way_and_how_far_goes_that_way() {
        let call = |name: &str, args: Value| Call { name: name.into(), arguments: args.as_object().unwrap().clone() };
        let said_of = |name: &str, args: Value| said(&call(name, args));
        // as the written ways teach: the way said, and an amount without a sign (v10c's own calls, which read as their
        // opposite before: "lower the lead 3db" turned it up)
        let lead = |way: &str, by: Value| said_of("set_volume", json!({"tracks": "the lead", "way": way, "by_db": by}));
        assert_eq!(lead("quieter", json!(3.0)).as_deref(), Some("turn the lead down by 3 db"));
        assert_eq!(lead("louder", json!("2")).as_deref(), Some("turn the lead up by 2 db"));
        assert_eq!(
            said_of("set_tempo", json!({"way": "slower", "by_bpm": 8.0})).as_deref(),
            Some("slow it down by 8 bpm")
        );
        assert_eq!(
            said_of("set_tempo", json!({"way": "faster", "by_bpm": 4.0})).as_deref(),
            Some("speed it up by 4 bpm")
        );
        // with no way said, the amount's sign, as before
        assert_eq!(
            said_of("set_volume", json!({"tracks": "kick", "by_db": -3.0})).as_deref(),
            Some("turn kick down by 3 db")
        );
        assert_eq!(
            said_of("set_volume", json!({"tracks": "kick", "by_db": 3.0})).as_deref(),
            Some("turn kick up by 3 db")
        );
        assert_eq!(said_of("set_tempo", json!({"by_bpm": -4.0})).as_deref(), Some("slow it down by 4 bpm"));
    }

    #[test]
    fn a_call_written_a_token_at_a_time_names_what_the_request_says_in_its_own_words() {
        let g = Grounding::of("low tom delay to 25%");
        assert!(g.continues("", b"low") && g.continues("low", b" tom") && g.continues("low tom", b"\","));
        assert!(!g.continues("", b"loose") && !g.continues("lo", b"ose"), "a word the request does not say");
        assert!(!g.continues("", b"\""), "nothing named");
        assert!(!g.continues("low", b"  tom") && !g.continues("", b" low"), "two spaces, or one first");
        // a word typed with a slip may be named as the word meant, and a number said in words in digits
        let g = Grounding::of("solo the kcik in chorus seven");
        assert!(g.continues("", b"kick\"") && g.continues("the ki", b"ck") && g.continues("chorus ", b"7\""));
        assert!(!g.continues("", b"snare"));
        // a sign the request writes between names
        let g = Grounding::of("solo kick + snare");
        assert!(g.continues("kick ", b"+ snare\"") && !g.continues("kick + ", b"2+"));
        // a slip is read only toward a word: "tom_lo" is not "tom_loo", and "hat" is no "heat"
        assert!(!Grounding::of("where is tom_lo active?").continues("", b"tom_loo\""));
        assert!(!Grounding::of("hat volume?").continues("", b"he"));
        // every call `read` takes is one the decoding may write, token by token
        for (query, value) in [("make the kcik louder", "kick"), ("cut chorus seven", "chorus 7"), ("the hats", "hats")]
        {
            let g = Grounding::of(query);
            let mut typed = String::new();
            for c in value.chars().chain(['"']) {
                assert!(g.continues(&typed, c.to_string().as_bytes()), "{query}: {typed}{c}");
                typed.push(c);
            }
        }
    }

    /// every way other writers wrote reads: a line of JSON, asking a tool the model is given (or none), each argument a
    /// slot or a value as a string, and a way of a tool with its reasoning
    #[test]
    fn a_word_typed_with_one_slip_names_the_word_meant_and_another_word_does_not() {
        // swapped, left out, doubled, struck for another, as `slipped` makes them
        for (typed, meant) in
            [("kcik", "kick"), ("cohir", "choir"), ("snar", "snare"), ("hatss", "hats"), ("drujs", "drums")]
        {
            assert!(slip_of(typed, meant), "'{typed}' for '{meant}'");
        }
        assert!(slip_of("kick", "kick") && slip_of("to", "to"));
        // another word, a short one changed, a first letter missed, two slips
        for (typed, meant) in [("to", "objects"), ("pad", "lead"), ("an", "and"), ("ikck", "kick"), ("kcikk", "kick")] {
            assert!(!slip_of(typed, meant), "'{typed}' for '{meant}'");
        }
    }

    /// A slipped copy is its lesson typed with one or two slips: its call as it was, each word it changed one slip from
    /// the word meant (`slip_of`), and what it is taught to write read by the app as that call wherever the lesson's own
    /// is (its quotes words the request says, its names the request's words read through the slip). The lessons, and
    /// which of them `lessons` slipped, stay as they were.
    #[test]
    fn a_slipped_copy_reads_as_the_lesson_it_copies() {
        let marked = marked_lessons(7, 1);
        let plain = lessons(7, 1);
        assert_eq!(marked.len(), plain.len());
        assert!(marked.iter().zip(&plain).all(|((m, _), p)| m == p), "marking the lessons changed them");
        let slips = marked.iter().filter(|(_, s)| *s).count();
        assert!(slips * 9 > marked.len() && slips * 4 < marked.len(), "{slips} of {} slipped", marked.len());
        let bare = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        let (mut rng, mut copies, mut twice) = (Rng(11), 0, 0);
        for (lesson, _) in marked.into_iter().filter(|(_, s)| !s) {
            let Some(copy) = slipped_copy(lesson.clone(), &mut rng, 300) else { continue };
            copies += 1;
            assert_eq!(copy.answers, lesson.answers, "'{}'", copy.query);
            let (was, now): (Vec<&str>, Vec<&str>) =
                (lesson.query.split_whitespace().collect(), copy.query.split_whitespace().collect());
            assert_eq!(was.len(), now.len(), "'{}' for '{}'", copy.query, lesson.query);
            let mut changed: Vec<String> = Vec::new();
            for (w, n) in was.iter().zip(&now) {
                if w != n {
                    assert!(slip_of(&bare(n), &bare(w)), "'{n}' is not one slip from '{w}'");
                    if !changed.contains(&bare(w)) {
                        changed.push(bare(w));
                    }
                }
            }
            assert!((1..=2).contains(&changed.len()), "'{}' for '{}'", copy.query, lesson.query);
            twice += usize::from(changed.len() == 2);
            let (_, said) = lesson.rendered();
            let (_, says) = copy.rendered();
            if let Some(call) = read(&lesson.query, &said) {
                assert_eq!(read(&copy.query, &says), Some(call), "'{}' for '{}'", copy.query, lesson.query);
            }
        }
        assert!(copies > 1000, "{copies} copies");
        // three in ten drawn for a second slip, of those with another word long enough to take one
        assert!(twice * 10 > copies && twice * 3 < copies, "{twice} of {copies} with two slips");
    }

    /// No lesson teaches a placeholder: every `{...}` a way writes is filled, in its request, its reasoning and its call.
    #[test]
    fn no_lesson_teaches_a_placeholder() {
        for l in lessons(7, 1) {
            let (_, target) = l.rendered();
            assert!(!l.query.contains('{'), "'{}'", l.query);
            assert!(!l.reasoning.contains('{'), "'{}': {}", l.query, l.reasoning);
            assert!(
                !target.contains("{n") && !target.contains("{db") && !target.contains("{p#"),
                "'{}': {target}",
                l.query
            );
        }
    }

    #[test]
    fn every_written_way_reads() {
        let tools: Vec<Value> = serde_json::from_str(TOOLS).unwrap();
        let lines = WRITTEN.lines().filter(|l| !l.trim().is_empty()).count();
        let ways = written();
        assert_eq!(ways.len(), lines, "a line of data/ways.jsonl does not read");
        for way in &ways {
            let known = way.tool == "none" || tools.iter().any(|t| t["name"] == way.tool.as_str());
            assert!(known, "'{}': no tool {}", way.say, way.tool);
            assert!(way.args.values().all(Value::is_string), "'{}': an argument not a string", way.say);
            assert!(way.tool == "none" || way.why.contains(" -> "), "'{}': no reasoning", way.say);
        }
    }
}
