//! Evals of reading the evaluation rounds (`ludwie_intent::rounds`): how the readings and the request model read
//! requests and questions that no lesson taught. The rounds are kept out of the repository, so these build only with
//! the `rounds` feature and read the folder LUDWIE_ROUNDS names:
//! `LUDWIE_ROUNDS=DIR cargo test -p ludwie-intent --features rounds --test rounds -- --nocapture`.

mod common;
use common::{copper_sun, every_example, glass_harbour, song, wrong};
use ludwie_api::State;
use ludwie_intent::ask::{Asker, Example, Kind, propose};
use ludwie_intent::needle::{Adapters, Needle};
use ludwie_intent::rounds::{
    no_change_1, no_change_2, no_change_3, no_change_11, no_change_12, no_change_13, no_change_14, question_round_1,
    question_round_2, question_round_3, question_round_4, question_round_5, question_round_6, question_round_7,
    question_round_8, question_round_9, question_slips_1, question_slips_2, round_11, round_12, round_13, round_14,
    slips, slips_2,
};
use ludwie_intent::teach::{self, Call, TOOLS, lessons, said};
use serde_json::Value;

/// the song an example is read on: round 13's are on three songs, every other example on Night Bus (`song`)
fn song_of(e: &Example) -> State {
    song_named(e.expect.get("song").and_then(Value::as_str))
}

/// a song by the name round 13 gives it; Night Bus by any other name or none
fn song_named(name: Option<&str>) -> State {
    match name {
        Some("copper_sun") => copper_sun(),
        Some("glass_harbour") => glass_harbour(),
        _ => song(),
    }
}

/// the tracks a reading named, as a person would say them: the drums, the toms, everything but those it left out
fn said_tracks(names: &[&str], state: &State) -> String {
    let tracks = &state.song.as_ref().unwrap().tracks;
    let drums: Vec<&str> = tracks.iter().filter(|t| t.kind == "drum").map(|t| t.name.as_str()).collect();
    let mut names: Vec<&str> = names.to_vec();
    names.sort();
    let mut sorted = drums.clone();
    sorted.sort();
    if names == sorted {
        return "the drums".into();
    }
    if names.len() > tracks.len() / 2 {
        let left: Vec<String> =
            tracks.iter().filter(|t| !names.contains(&t.name.as_str())).map(|t| format!("the {}", t.name)).collect();
        return format!("everything except {}", left.join(" and "));
    }
    let mut said: Vec<String> = Vec::new();
    if names.contains(&"tom_hi") && names.contains(&"tom_lo") {
        said.push("the toms".into());
        names.retain(|n| !n.starts_with("tom_"));
    }
    said.extend(names.iter().map(|n| format!("the {n}")));
    said.join(" and ")
}

/// The most the readings can make of a model: every example's call, as a model that read it perfectly would write it,
/// said again and read on the song, reads as the example expects.
#[test]
fn a_perfect_models_call_for_every_example_reads_as_the_example_expects() {
    let asker = Asker::new(None);
    let (mut missed, mut sealed_missed) = (Vec::new(), 0);
    for e in every_example().into_iter().chain(slips()).chain(round_13()).chain(round_14()) {
        // each request read on the song it was typed on
        let state = song_of(&e);
        let x = &e.expect;
        let num = |k: &str| x.get(k).and_then(Value::as_f64);
        let names: Vec<&str> = match (x.get("track").and_then(Value::as_str), x.get("tracks")) {
            (Some(t), _) => vec![t],
            (_, Some(Value::Array(ts))) => ts.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        let mut a = serde_json::Map::new();
        if !names.is_empty() {
            a.insert("tracks".into(), said_tracks(&names, &state).into());
        }
        let up = x.get("way").and_then(Value::as_str) == Some("up");
        let (name, pairs): (&str, Vec<(&str, Value)>) = match e.kind {
            Kind::Undo => ("undo", vec![("count", num("count").unwrap_or(1.0).into())]),
            Kind::Redo => ("redo", vec![("count", num("count").unwrap_or(1.0).into())]),
            Kind::Back => ("go_back", vec![("change", x["about"].clone())]),
            Kind::Level => (
                "set_volume",
                vec![
                    ("to_db", x.get("to").cloned().unwrap_or(Value::Null)),
                    ("by_db", x.get("by").cloned().unwrap_or(Value::Null)),
                    (
                        "way",
                        if x.get("way").is_some() {
                            (if up { "louder" } else { "quieter" }).into()
                        } else {
                            Value::Null
                        },
                    ),
                ],
            ),
            Kind::Drive | Kind::Reverb | Kind::Delay => (
                match e.kind {
                    Kind::Drive => "set_drive",
                    Kind::Reverb => "set_reverb",
                    _ => "set_delay",
                },
                vec![
                    ("to_percent", x.get("to").cloned().unwrap_or(Value::Null)),
                    (
                        "way",
                        if x.get("way").is_some() { (if up { "more" } else { "less" }).into() } else { Value::Null },
                    ),
                ],
            ),
            Kind::Pan => ("pan", vec![("side", x["side"].clone())]),
            Kind::Tempo => (
                "set_tempo",
                vec![
                    ("bpm", x.get("to").cloned().unwrap_or(Value::Null)),
                    ("by_bpm", x.get("by").cloned().unwrap_or(Value::Null)),
                    (
                        "way",
                        if x.get("way").is_some() {
                            (if up { "faster" } else { "slower" }).into()
                        } else {
                            Value::Null
                        },
                    ),
                ],
            ),
            Kind::Key => ("set_key", vec![("key", x["to"].clone())]),
            Kind::Swap => ("swap_sound", vec![("sound", x.get("sound").cloned().unwrap_or(Value::Null))]),
            Kind::Cut => {
                let s = num("from").unwrap_or(0.0) as u32;
                ("cut_track", vec![("from", format!("{}:{:02}", s / 60, s % 60).into())])
            }
            Kind::Mute => ("mute", vec![]),
            Kind::Unmute => ("unmute", vec![]),
            Kind::Solo => ("solo", vec![]),
            Kind::Remove => ("remove_track", vec![]),
        };
        for (k, v) in pairs {
            if !v.is_null() {
                a.insert(k.into(), v);
            }
        }
        let call = Call { name: name.into(), arguments: a };
        let words = said(&call).unwrap_or_default();
        if let Some(why) = wrong(propose(&words, &state, &asker, None).first(), &e) {
            // a sealed round's request is counted, never said, so that what it holds shapes no lesson
            match SEALED.contains(&e.set.as_deref().unwrap_or_default()) {
                true => {
                    sealed_missed += 1;
                    // for the writers of the round to mend their labels: a file they name, which no writer of lessons
                    // reads (`LUDWIE_SEALED_MISSES`)
                    if let Some(path) = std::env::var_os("LUDWIE_SEALED_MISSES") {
                        use std::io::Write;
                        let line = serde_json::json!({ "ask": e.ask, "said": words, "why": why });
                        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
                        writeln!(f, "{line}").unwrap();
                    }
                }
                false => missed.push(format!("'{}' said as '{words}': {why}", e.ask)),
            }
        }
    }
    assert!(missed.is_empty(), "{} missed: {missed:#?}", missed.len());
    assert_eq!(sealed_missed, 0, "a perfect call reads {sealed_missed} sealed requests otherwise than they expect");
}

/// The taught model, run as the palette runs it (`needle`), on every example, none of which it was taught on: its
/// call, said again and read on the song, reads as the example expects. Needs the model (`LUDWIE_NEEDLE_MODEL`, a
/// `needle3.cact`) and the adapters (`LUDWIE_NEEDLE_ADAPTERS`), and says how the model alone, the readings alone,
/// and the two together read the examples: the readings first, the model where they read nothing.
#[test]
fn the_taught_model_reads_the_examples_it_was_not_taught() {
    let Some(mut needle) = Reader::from_env() else {
        eprintln!("LUDWIE_NEEDLE_MODEL and LUDWIE_NEEDLE_ADAPTERS name no model and adapters: skipped");
        return;
    };
    let asker = Asker::new(None);
    let only = std::env::var("LUDWIE_NEEDLE_SET").ok();
    let all: Vec<Example> = if only.as_deref() == Some("slips") {
        slips()
    } else if only.as_deref() == Some("slips2") {
        slips_2()
    } else if only.as_deref() == Some("round11") {
        round_11()
    } else if only.as_deref() == Some("round12") {
        round_12()
    } else if only.as_deref() == Some("round13") {
        round_13()
    } else if only.as_deref() == Some("round14") {
        round_14()
    } else {
        every_example().into_iter().filter(|e| only.is_none() || e.set == only).collect()
    };
    let (mut alone, mut readings, mut together, mut misled) = (0, 0, 0, 0);
    // the palette's way once the model clears its bar: the model's call first, the readings where it offers none
    let (mut first, mut first_wrong) = (0, 0);
    let (mut refused, mut refused_right, mut misled_unchecked, mut rescued_unchecked) = (0, 0, 0, 0);
    let started = std::time::Instant::now();
    for e in &all {
        // a sealed round says only its score, so that what it missed never shapes a lesson
        let open = !(SEALED.contains(&e.set.as_deref().unwrap_or_default())
            || matches!(only.as_deref(), Some("slips" | "slips2" | "round11" | "round12" | "round13" | "round14")));
        // each request read on the song it was typed on
        let state = song_of(e);
        let text = needle.complete(&e.ask);
        let call = teach::read(&e.ask, &text);
        let read = call.as_ref().and_then(said).map(|w| propose(&w, &state, &asker, None)).unwrap_or_default();
        let ruled = propose(&e.ask, &state, &asker, None);
        let (m, r) = (wrong(read.first(), e), wrong(ruled.first(), e));
        if open && m.is_some() {
            eprintln!("'{}': {} <- {text:?}", e.ask, m.as_deref().unwrap_or_default());
        } else if open && ruled.is_empty() {
            eprintln!("'{}': the model alone reads it, as '{}'", e.ask, read[0].said);
        }
        if call.is_none()
            && let Some(unchecked) = unchecked(&text)
        {
            refused += 1;
            let p = said(&unchecked).map(|w| propose(&w, &state, &asker, None)).unwrap_or_default();
            let right = wrong(p.first(), e).is_none();
            if open {
                eprintln!("'{}': refused, {} <- {text:?}", e.ask, if right { "right" } else { "wrong" });
            }
            refused_right += usize::from(right);
            misled_unchecked += usize::from(ruled.is_empty() && !p.is_empty() && !right);
            rescued_unchecked += usize::from(ruled.is_empty() && right);
        }
        alone += usize::from(m.is_none());
        readings += usize::from(r.is_none());
        together += usize::from(if ruled.is_empty() { m.is_none() } else { r.is_none() });
        misled += usize::from(ruled.is_empty() && !read.is_empty() && m.is_some());
        let right_first = if read.is_empty() { r.is_none() } else { m.is_none() };
        first += usize::from(right_first);
        first_wrong += usize::from(!read.is_empty() && m.is_some());
        outcome(
            e.set.as_deref().or(only.as_deref()).unwrap_or("examples"),
            &e.ask,
            right_first,
            !read.is_empty() && m.is_some(),
        );
        // x-order: an explicit "no tool" stands, so a change request read so is a miss and the readings are not asked
        let none = teach::says_none(&text);
        order_outcome(
            e.set.as_deref().or(only.as_deref()).unwrap_or("examples"),
            &e.ask,
            (right_first, !read.is_empty() && m.is_some()),
            if none { (false, false) } else { (right_first, !read.is_empty() && m.is_some()) },
        );
    }
    let each = started.elapsed() / all.len() as u32;
    eprintln!(
        "of {}: the model alone reads {alone}, the readings {readings}, the readings and the model together {together}, \
         and the model offers {misled} wrong where the readings offer nothing; its checks refuse {refused} calls, \
         {refused_right} of them right: without them, together {} and {} wrong; a request in {each:?}; the model \
         first, the readings where it offers nothing: {first} read right, and the model offers {first_wrong} wrong",
        all.len(),
        together + rescued_unchecked,
        misled + misled_unchecked,
    );
    assert!(together >= readings, "the model makes the readings worse");
}

/// What reads the requests the evals measure: Needle 3 with its adapters (`LUDWIE_NEEDLE_MODEL`,
/// `LUDWIE_NEEDLE_ADAPTERS`); or the completions another model wrote for the same requests, to measure it on the same
/// evals (`LUDWIE_NEEDLE_REPLAY`: a line of JSON each, `fp` a request's fingerprint and `text` its completion); or
/// none, each request's prompt written for another model to complete (`LUDWIE_NEEDLE_PROMPTS`, added to: a line of
/// JSON each, `fp` and `prompt`), its scores then counting no completion. A fingerprint keeps a sealed round's words
/// out of every file anyone reads: only the other model's program reads the prompts.
enum Reader {
    /// the model with its adapters, and the same model with other adapters reading with it as one (an ensemble,
    /// `LUDWIE_NEEDLE_ENSEMBLE`: their files, separated by commas; none by default)
    Needle(Box<Needle>, Vec<Needle>),
    Replay(std::collections::HashMap<String, String>),
    Prompts(std::ffi::OsString),
}

impl Reader {
    fn from_env() -> Option<Reader> {
        if let Some(path) = std::env::var_os("LUDWIE_NEEDLE_PROMPTS") {
            return Some(Reader::Prompts(path));
        }
        if let Some(path) = std::env::var_os("LUDWIE_NEEDLE_REPLAY") {
            let text = std::fs::read_to_string(&path).expect("LUDWIE_NEEDLE_REPLAY names a file");
            let answers = text
                .lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .filter_map(|v| Some((v["fp"].as_str()?.to_string(), v["text"].as_str()?.to_string())))
                .collect();
            return Some(Reader::Replay(answers));
        }
        let file = |var: &str| std::fs::read(std::env::var_os(var)?).ok();
        let (model, adapters) = (file("LUDWIE_NEEDLE_MODEL")?, file("LUDWIE_NEEDLE_ADAPTERS")?);
        let adapters = Adapters::from_safetensors(adapters).unwrap();
        let depth = adapters.depth;
        let mut needle = Needle::from_bytes(model.clone(), depth).unwrap();
        needle.adapt(adapters).unwrap();
        let others = std::env::var("LUDWIE_NEEDLE_ENSEMBLE")
            .unwrap_or_default()
            .split(',')
            .filter(|p| !p.trim().is_empty())
            .map(|p| {
                let bytes = std::fs::read(p.trim()).unwrap_or_else(|e| panic!("LUDWIE_NEEDLE_ENSEMBLE: {p}: {e}"));
                let mut other = Needle::from_bytes(model.clone(), depth).unwrap();
                other.adapt(Adapters::from_safetensors(bytes).unwrap()).unwrap();
                other
            })
            .collect();
        Some(Reader::Needle(Box::new(needle), others))
    }

    /// the completion for `ask`: the model's, the other model's, or none (its prompt written)
    fn complete(&mut self, ask: &str) -> String {
        match self {
            Reader::Needle(n, others) => {
                // the call chosen among those the request's words allow rather than written (x83), when asked; with
                // others, read by all of them as one (x-ensemble)
                let text = if std::env::var_os("LUDWIE_NEEDLE_CHOOSE").is_some() {
                    n.choose(ask, TOOLS, &ludwie_intent::teach::options)
                } else if !others.is_empty() {
                    n.complete_with(others, ask, TOOLS, 120)
                } else {
                    n.complete(ask, TOOLS, 120)
                };
                // its completions kept as a replay takes them (`LUDWIE_NEEDLE_RECORD`): replayed, they read as read
                if let Some(path) = std::env::var_os("LUDWIE_NEEDLE_RECORD") {
                    let line = serde_json::json!({"fp": fingerprint(ask), "text": text});
                    let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
                    if let Err(e) =
                        file.and_then(|mut f| std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()))
                    {
                        panic!("LUDWIE_NEEDLE_RECORD: {e}");
                    }
                }
                text
            }
            Reader::Replay(answers) => answers.get(&fingerprint(ask)).cloned().unwrap_or_default(),
            Reader::Prompts(path) => {
                let prompt = needle_infer::prompt::build_prompt(ask, TOOLS, None);
                let line = serde_json::json!({"fp": fingerprint(ask), "prompt": prompt});
                let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
                if let Err(e) = file.and_then(|mut f| std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()))
                {
                    panic!("LUDWIE_NEEDLE_PROMPTS: {e}");
                }
                String::new()
            }
        }
    }
}

/// a request's fingerprint: FNV-1a, 64 bits, of its words in lower case
fn fingerprint(ask: &str) -> String {
    let h = ask
        .trim()
        .to_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{h:016x}")
}

/// One item's outcome, added to the file `LUDWIE_NEEDLE_OUTCOMES` names as `cargo xtask bench compare` reads it, so
/// that two versions can be compared item by item: a fingerprint of the set and the request (never its words, so that
/// a sealed round's items stay unread), its set, whether it was read right the palette's way (the model first, the
/// readings where it offers none), and whether the model offered a change it does not ask for.
/// x-order's outcomes (rule in plan.md, 28 Nov ~04:50Z), each item by its fingerprint, into the file
/// `LUDWIE_NEEDLE_ORDER_OUTCOMES` names: `implemented`, the palette's model first as it is (right, wrong change), and
/// `order`, the same with the model's explicit "no tool" standing and the readings dropped
fn order_outcome(set: &str, ask: &str, implemented: (bool, bool), order: (bool, bool)) {
    let Some(path) = std::env::var_os("LUDWIE_NEEDLE_ORDER_OUTCOMES") else { return };
    let fingerprint = format!("{set}\t{}", ask.trim().to_lowercase())
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    let line = serde_json::json!({
        "item": format!("{fingerprint:016x}"),
        "set": set,
        "implemented": {"right": implemented.0, "wrong": implemented.1},
        "order": {"right": order.0, "wrong": order.1},
    });
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
    writeln!(f, "{line}").unwrap();
}

fn outcome(set: &str, ask: &str, right: bool, wrong: bool) {
    let Some(path) = std::env::var_os("LUDWIE_NEEDLE_OUTCOMES") else { return };
    // FNV-1a, 64 bits, of the set and the request in lower case
    let fingerprint = format!("{set}\t{}", ask.trim().to_lowercase())
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    let line = serde_json::json!({
        "item": format!("{fingerprint:016x}"),
        "slice": {"set": set},
        "metrics": {"right": right, "wrong": wrong},
        "better": {"wrong": "lower"},
        "primary": ["right"],
    });
    let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
    if let Err(e) = file.and_then(|mut f| std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes())) {
        panic!("LUDWIE_NEEDLE_OUTCOMES: {e}");
    }
}

/// the first call in a completion, unchecked
fn unchecked(text: &str) -> Option<Call> {
    let payload = needle_infer::v3_engine::extract_tool_call(text)?;
    serde_json::from_str::<Vec<Call>>(&payload).ok()?.into_iter().next()
}

/// The rounds of examples kept sealed, which the request model's eval says only the score of: written before the
/// teaching they measure and never read for what they missed, they measure every teaching after it too.
const SEALED: &[&str] = &["round8", "round9", "round11", "round12", "round13", "round14"];

#[test]
fn the_taught_model_offers_no_change_for_a_request_that_asks_for_none() {
    let Some(mut needle) = Reader::from_env() else {
        eprintln!("LUDWIE_NEEDLE_MODEL and LUDWIE_NEEDLE_ADAPTERS name no model and adapters: skipped");
        return;
    };
    let (state, asker) = (song(), Asker::new(None));
    let (mut offered, mut unchecked_offered) = (Vec::new(), 0);
    let (second, third, eleventh, twelfth) = (no_change_2(), no_change_3(), no_change_11(), no_change_12());
    let (thirteenth, fourteenth) = (no_change_13(), no_change_14());
    for ask in no_change_1()
        .iter()
        .chain(&second)
        .chain(&third)
        .chain(&eleventh)
        .chain(&twelfth)
        .chain(&thirteenth)
        .chain(&fourteenth)
    {
        let set = match () {
            _ if second.contains(ask) => "no change 2",
            _ if third.contains(ask) => "no change 3",
            _ if eleventh.contains(ask) => "no change 11",
            _ if twelfth.contains(ask) => "no change 12",
            _ if thirteenth.contains(ask) => "no change 13",
            _ if fourteenth.contains(ask) => "no change 14",
            _ => "no change",
        };
        // the requests written with rounds 11, 12 and 13 are sealed: their score alone is said
        let sealed = matches!(set, "no change 11" | "no change 12" | "no change 13" | "no change 14");
        let ruled = !propose(ask, &state, &asker, None).is_empty();
        // x-order (beside the outcome above, which stays as it is): the model asked of every request that asks for none
        if std::env::var_os("LUDWIE_NEEDLE_ORDER_OUTCOMES").is_some() {
            let text = needle.complete(ask);
            let offer = teach::read(ask, &text)
                .as_ref()
                .and_then(said)
                .map(|w| propose(&w, &state, &asker, None))
                .unwrap_or_default();
            let implemented = (!ruled && offer.is_empty(), !offer.is_empty());
            let order = if teach::says_none(&text) {
                (true, false)
            } else if !offer.is_empty() {
                (false, true)
            } else {
                (!ruled, false)
            };
            order_outcome(set, ask, implemented, order);
        }
        if ruled {
            outcome(set, ask, false, false);
            continue;
        }
        let text = needle.complete(ask);
        let offers = |call: Option<Call>| {
            call.as_ref().and_then(said).map(|w| propose(&w, &state, &asker, None)).unwrap_or_default()
        };
        unchecked_offered += usize::from(!offers(unchecked(&text)).is_empty());
        let offer = offers(teach::read(ask, &text));
        outcome(set, ask, offer.is_empty(), !offer.is_empty());
        if let Some(p) = offer.first() {
            if !sealed {
                eprintln!("'{ask}': {} <- {text:?}", p.said);
            }
            offered.push(*ask);
        }
    }
    let in_second = offered.iter().filter(|a| second.contains(a)).count();
    eprintln!(
        "of {}: the model offers a change for {} ({in_second} of the second round's {}), and would for \
         {unchecked_offered} unchecked",
        no_change_1().len()
            + second.len()
            + third.len()
            + eleventh.len()
            + twelfth.len()
            + thirteenth.len()
            + fourteenth.len(),
        offered.len(),
        second.len()
    );
}

/// the first line `tell` answers `q` with on the song, if any
fn answer_of(q: &str, state: &State) -> Option<String> {
    ludwie_intent::tell(q, state).into_iter().next().map(|t| t.said)
}

#[test]
fn every_question_of_the_round_asks_what_the_song_holds() {
    let state = song();
    let unanswered: Vec<&str> = question_round_1()
        .iter()
        .chain(question_round_2())
        .chain(question_round_3())
        .chain(question_slips_1())
        .chain(question_round_4())
        .filter(|(_, plain)| answer_of(plain, &state).is_none())
        .map(|(_, plain)| *plain)
        .collect();
    assert!(unanswered.is_empty(), "plain questions tell answers nothing for: {unanswered:?}");
}

/// No sealed request or question is a lesson word for word: the lessons the model is taught with (`ludwie-tune
/// train`'s seed, 16 of each way) hold none of rounds 8 and 9, the slips, the third and fourth rounds of questions or the
/// slips of the third, so that
/// they measure what the model makes of words it was never taught.
#[test]
fn no_sealed_request_or_question_is_a_lesson() {
    let taught: std::collections::HashSet<String> =
        lessons(7, 16).into_iter().map(|l| l.query.trim().to_lowercase()).collect();
    let sealed: Vec<String> = every_example()
        .into_iter()
        .filter(|e| SEALED.contains(&e.set.as_deref().unwrap_or_default()))
        .chain(slips())
        .chain(slips_2())
        .map(|e| e.ask)
        .chain(
            question_round_3().iter().chain(question_slips_1()).chain(question_round_4()).map(|(q, _)| q.to_string()),
        )
        .chain(question_slips_2().into_iter().map(|(q, _)| q.to_string()))
        .chain(round_11().into_iter().map(|e| e.ask))
        .chain(no_change_11().into_iter().map(str::to_string))
        .chain(question_round_6().into_iter().map(|(q, _)| q.to_string()))
        .chain(round_12().into_iter().map(|e| e.ask))
        .chain(no_change_12().into_iter().map(str::to_string))
        .chain(question_round_7().into_iter().map(|(q, _)| q.to_string()))
        .chain(round_13().into_iter().map(|e| e.ask))
        .chain(no_change_13().into_iter().map(str::to_string))
        .chain(question_round_8().into_iter().map(|(_, q, _)| q.to_string()))
        .chain(round_14().into_iter().map(|e| e.ask))
        .chain(no_change_14().into_iter().map(str::to_string))
        .chain(question_round_9().into_iter().map(|(_, q, _)| q.to_string()))
        .collect();
    assert_eq!(
        sealed.len(),
        66 + 74 + 20 + 50 + 10 + 50 + 20 + 4 + 80 + 15 + 40 + 473 + 60 + 155 + 640 + 135 + 256 + 657 + 357 + 263,
        "every sealed request and question"
    );
    // how many only: a sealed request is never printed; for the writers of a round to drop what is taught, a file they
    // name, which no writer of lessons reads (`LUDWIE_SEALED_TAUGHT`)
    if let Some(path) = std::env::var_os("LUDWIE_SEALED_TAUGHT") {
        let lines: String =
            sealed.iter().filter(|q| taught.contains(&q.trim().to_lowercase())).map(|q| format!("{q}\n")).collect();
        std::fs::write(path, lines).unwrap();
    }
    let taught_too = sealed.iter().filter(|q| taught.contains(&q.trim().to_lowercase())).count();
    assert_eq!(taught_too, 0, "{taught_too} sealed requests or questions are taught too");
}

/// The taught model on the round of questions: how many it reads as the question they ask, against what the rules
/// alone answer as the plain question; skipped without the model and its adapters, as in CI.
#[test]
fn the_taught_model_reads_questions_it_was_not_taught() {
    let Some(mut needle) = Reader::from_env() else {
        eprintln!("LUDWIE_NEEDLE_MODEL and LUDWIE_NEEDLE_ADAPTERS name no model and adapters: skipped");
        return;
    };
    let state = song();
    let (fifth, slips_again, sixth, seventh) =
        (question_round_5(), question_slips_2(), question_round_6(), question_round_7());
    for (name, round) in [
        ("round 1", question_round_1()),
        ("round 2", question_round_2()),
        ("round 3", question_round_3()),
        ("with slips", question_slips_1()),
        ("round 4", question_round_4()),
        ("round 5", fifth.as_slice()),
        ("with slips, round 2", slips_again.as_slice()),
        ("round 6", sixth.as_slice()),
        ("round 7", seventh.as_slice()),
    ] {
        let (mut model_right, mut rules_right) = (0, 0);
        for (q, plain) in round {
            let expected = answer_of(plain, &state);
            let text = needle.complete(q);
            let read = teach::read(q, &text).filter(|c| c.name == "ask").and_then(|c| said(&c));
            let by_model = read.as_deref().and_then(|w| answer_of(w, &state));
            outcome(&format!("questions, {name}"), q, by_model.is_some() && by_model == expected, false);
            if by_model.is_some() && by_model == expected {
                model_right += 1;
            } else if !matches!(
                name,
                "round 3" | "with slips" | "round 4" | "with slips, round 2" | "round 6" | "round 7"
            ) {
                // the third, fourth, sixth and seventh rounds and both rounds of slips are sealed: their score alone is said
                eprintln!("'{q}': the model read {read:?} <- {text:?}");
            }
            rules_right += usize::from(answer_of(q, &state).is_some_and(|a| Some(a) == expected));
        }
        eprintln!(
            "questions, {name}: of {}: the model reads {model_right}, the rules alone answer {rules_right}",
            round.len()
        );
    }
    // the eighth round, on three songs, each question answered from its own (sealed: its score alone is said)
    let eighth = question_round_8();
    let (mut model_right, mut rules_right) = (0, 0);
    for (on, q, plain) in &eighth {
        let state = song_named(Some(on));
        let expected = answer_of(plain, &state);
        let text = needle.complete(q);
        let read = teach::read(q, &text).filter(|c| c.name == "ask").and_then(|c| said(&c));
        let by_model = read.as_deref().and_then(|w| answer_of(w, &state));
        let right = by_model.is_some() && by_model == expected;
        outcome("questions, round 8", q, right, false);
        model_right += usize::from(right);
        rules_right += usize::from(answer_of(q, &state).is_some_and(|a| Some(a) == expected));
    }
    eprintln!(
        "questions, round 8: of {}: the model reads {model_right}, the rules alone answer {rules_right}",
        eighth.len()
    );
    // the ninth round, on the same three songs, each question answered from its own (sealed: its score alone is said)
    let ninth = question_round_9();
    let (mut model_right, mut rules_right) = (0, 0);
    for (on, q, plain) in &ninth {
        let state = song_named(Some(on));
        let expected = answer_of(plain, &state);
        let text = needle.complete(q);
        let read = teach::read(q, &text).filter(|c| c.name == "ask").and_then(|c| said(&c));
        let by_model = read.as_deref().and_then(|w| answer_of(w, &state));
        let right = by_model.is_some() && by_model == expected;
        outcome("questions, round 9", q, right, false);
        // x-order: as the palette is, a question the model makes nothing of keeps the rules' answer; with an explicit "no
        // tool" standing, it has none
        let rules = answer_of(q, &state);
        let implemented = if by_model.is_some() { by_model.clone() } else { rules.clone() };
        let order = if teach::says_none(&text) { None } else { implemented.clone() };
        order_outcome(
            "questions, round 9",
            q,
            (implemented.is_some() && implemented == expected, false),
            (order.is_some() && order == expected, false),
        );
        model_right += usize::from(right);
        rules_right += usize::from(answer_of(q, &state).is_some_and(|a| Some(a) == expected));
    }
    eprintln!(
        "questions, round 9: of {}: the model reads {model_right}, the rules alone answer {rules_right}",
        ninth.len()
    );
}

/// Requests typed with a slip ("revreb", "whistel", "louer"), read as the words meant, as the palette reads them
/// (`ludwie_intent::answer`, `typos`): each reads as the same request typed right would.
/// A request typed right is read as it was typed: the typo reader finds no slip in any example request, those held out
/// of the readings and those written after them included, whose words it does not know (it learns those the readings
/// learn from), so that an English word it has never seen is no slip to it either.
#[test]
fn a_request_typed_right_is_read_as_typed_those_never_seen_too() {
    let state = song();
    let otherwise: Vec<String> = every_example()
        .iter()
        // round 9 carries slips as people make them, and is sealed: not every request of it is typed right
        .filter(|e| e.set.as_deref() != Some("round9"))
        .filter_map(|e| {
            ludwie_intent::typos::meant(&e.ask, state.song.as_ref()).map(|m| format!("'{}' as '{m}'", e.ask))
        })
        .collect();
    assert!(otherwise.is_empty(), "read as other words: {otherwise:?}");
}

/// Error analysis on the OPEN rounds only (questions 1, 2 and 5; no change, 2 and 3: never a sealed round): what the
/// taught model wrote for each, what ludwie read of it, and whether it was right, into the file
/// `LUDWIE_OPEN_MISSES` names; nothing without it and the model.
#[test]
fn the_open_rounds_are_written_out_for_error_analysis() {
    let Some(path) = std::env::var_os("LUDWIE_OPEN_MISSES") else { return };
    let Some(mut needle) = Reader::from_env() else { return };
    let (state, asker) = (song(), Asker::new(None));
    let mut out = String::new();
    let fifth = question_round_5();
    for (name, round) in
        [("round 1", question_round_1()), ("round 2", question_round_2()), ("round 5", fifth.as_slice())]
    {
        for (q, plain) in round {
            let expected = answer_of(plain, &state);
            let text = needle.complete(q);
            let call = teach::read(q, &text);
            let asked = call.as_ref().filter(|c| c.name == "ask").and_then(said);
            let got = asked.as_deref().and_then(|w| answer_of(w, &state));
            let right = got.is_some() && got == expected;
            let rules = answer_of(q, &state);
            let line = serde_json::json!({"set": format!("questions, {name}"), "q": q, "plain": plain, "right": right,
                "text": text, "call": call, "asked": asked, "got": got, "expected": expected, "rules": rules});
            out.push_str(&format!("{line}\n"));
        }
    }
    let (second, third) = (no_change_2(), no_change_3());
    for (set, asks) in [("no change", no_change_1().to_vec()), ("no change 2", second), ("no change 3", third)] {
        for ask in asks {
            let by_rules: Vec<String> = propose(ask, &state, &asker, None).iter().map(|p| p.said.clone()).collect();
            let text = needle.complete(ask);
            let call = teach::read(ask, &text);
            let offer: Vec<String> = call
                .as_ref()
                .and_then(said)
                .map(|w| propose(&w, &state, &asker, None))
                .unwrap_or_default()
                .iter()
                .map(|p| p.said.clone())
                .collect();
            let right = by_rules.is_empty() && offer.is_empty();
            let line = serde_json::json!({"set": set, "q": ask, "right": right, "rules": by_rules, "text": text,
                "call": call, "offer": offer});
            out.push_str(&format!("{line}\n"));
        }
    }
    std::fs::write(path, out).unwrap();
}

/// The rules alone on round 13, for a paired comparison of two versions of them, item by item (`LUDWIE_RULES_OUTCOMES`
/// names the file): whether they propose a change for each request that asks for none, and whether their first proposal
/// is right for each change request; each item by its fingerprint only, as the other outcomes are, so that no sealed
/// request is printed or written. Nothing without the file.
#[test]
fn the_rules_alone_on_round_13_are_counted_item_by_item() {
    let Some(path) = std::env::var_os("LUDWIE_RULES_OUTCOMES") else { return };
    let asker = Asker::new(None);
    let mut out = String::new();
    let mut line = |set: &str, ask: &str, right: bool| {
        let item = fingerprint(&format!("{set}\t{}", ask.trim().to_lowercase()));
        out.push_str(&serde_json::json!({"item": item, "set": set, "right": right}).to_string());
        out.push('\n');
    };
    let state = song();
    for ask in no_change_13() {
        line("no change 13", ask, propose(ask, &state, &asker, None).is_empty());
    }
    for e in round_13() {
        let state = song_of(&e);
        line("round13", &e.ask, wrong(propose(&e.ask, &state, &asker, None).first(), &e).is_none());
    }
    for ask in no_change_14() {
        line("no change 14", ask, propose(ask, &song(), &asker, None).is_empty());
    }
    for e in round_14() {
        let state = song_of(&e);
        line("round14", &e.ask, wrong(propose(&e.ask, &state, &asker, None).first(), &e).is_none());
    }
    std::fs::write(path, out).unwrap();
}
