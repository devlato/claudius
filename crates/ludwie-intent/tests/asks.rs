//! Evals of reading requests in plain words (`ask`): every example request (`data/asks.jsonl`) on one song, whose
//! first proposal must read the request as its example says: its kind, its tracks, its numbers, its time, its sound,
//! the change to go back to before. The examples the readings learn from and those held out of them are scored apart,
//! by words alone and, with the embedding model (`LUDWIE_INTENT_MODEL`, as `meaning.rs` takes it), by meaning too.

mod common;
use common::{copper_sun, every_example, glass_harbour, song, track, wrong};
use ludwie_api::State;
use ludwie_intent::Model;
use ludwie_intent::ask::{Asker, Example, Kind, Proposal, examples, propose};
use ludwie_intent::needle::{Adapters, Needle};
use ludwie_intent::teach::{self, Call, TOOLS, lessons, said};
use serde_json::Value;

/// how many of the examples of `set` (or of those the readings learn from) read right, of how many, each one missed
/// said on stderr
fn score(state: &State, asker: &Asker, model: Option<&Model>, set: Option<&str>) -> (usize, usize) {
    let mut right = 0;
    let asks: Vec<Example> = every_example().into_iter().filter(|e| e.set.as_deref() == set).collect();
    for e in &asks {
        let proposals = propose(&e.ask, state, asker, model);
        match wrong(proposals.first(), e) {
            None => right += 1,
            Some(why) => eprintln!("'{}': {why}", e.ask),
        }
    }
    (right, asks.len())
}

fn model() -> Option<Model> {
    let path = std::env::var_os("LUDWIE_INTENT_MODEL").map(std::path::PathBuf::from)?;
    Some(if path.is_file() {
        Model::from_bytes(&std::fs::read(&path).ok()?).ok()?
    } else {
        Model::from_model2vec(
            &std::fs::read(path.join("model.safetensors")).ok()?,
            &std::fs::read_to_string(path.join("vocab.txt")).ok()?,
        )
        .ok()?
    })
}

/// round 13's songs find their tracks by their names and by what they play, as Night Bus finds "the strings" and "the
/// whistle", so that the round measures the reading and not the song
#[test]
fn round_thirteens_songs_find_their_tracks_by_what_they_play() {
    let asker = Asker::new(None);
    for (state, ask, want) in [
        (copper_sun(), "turn the rhodes down", "keys"),
        (copper_sun(), "mute the sax", "sax"),
        (copper_sun(), "bring the upright bass up", "bass"),
        (copper_sun(), "less reverb on the clean guitar", "guitar"),
        (copper_sun(), "unmute the flute", "flute"),
        (glass_harbour(), "mute the reese", "reese"),
        (glass_harbour(), "turn the sub up", "sub"),
        (glass_harbour(), "solo the breaks", "breaks"),
        (glass_harbour(), "pan the stabs left", "stabs"),
        (glass_harbour(), "unmute the arp", "arp"),
    ] {
        let p = propose(ask, &state, &asker, None);
        let got = p.first().map(|p| p.reading.tracks.clone()).unwrap_or_default();
        assert_eq!(got, [want], "'{ask}' on {}", state.song.as_ref().map_or("?", |s| s.title.as_str()));
    }
}

/// the share of each set read right, at least: those the readings learn from, those held out, those written later
const BY_WORDS: [usize; 3] = [85, 70, 60];

const BY_MEANING: [usize; 3] = [90, 80, 70];

/// how many of each set read right, of how many, said and held to `least` percent
fn sets(state: &State, asker: &Asker, model: Option<&Model>, by: &str, least: [usize; 3]) {
    let started = std::time::Instant::now();
    let scores = [None, Some("held"), Some("later")].map(|set| score(state, asker, model, set));
    let all: usize = scores.iter().map(|(_, n)| n).sum();
    let each = started.elapsed() / all as u32;
    let [(tuned, t), (held, h), (later, l)] = scores;
    let said = format!("{tuned} of {t} read right; held out {held} of {h}; written later {later} of {l}");
    eprintln!("by {by}: {said}; a request in {each:?}");
    let ok = scores.iter().zip(least).all(|((right, n), least)| right * 100 >= n * least);
    assert!(ok, "{said}, short of {least:?} percent");
}

#[test]
fn requests_in_plain_words_are_read_by_their_words_alone() {
    sets(&song(), &Asker::new(None), None, "words", BY_WORDS);
}

#[test]
fn requests_in_plain_words_are_read_by_meaning_too() {
    let Some(model) = model() else {
        eprintln!("LUDWIE_INTENT_MODEL names no model: skipped");
        return;
    };
    sets(&song(), &Asker::new(Some(&model)), Some(&model), "meaning", BY_MEANING);
}

/// what no reading can do on a song: these fall to the actions, and the search of them
const NOTHING: &[&str] = &[
    "what's the weather like",
    "hello",
    "save",
    "open a project",
    "export the song as a wav",
    "write me a poem",
    "make it sound better",
    "show me the mixer",
    "how do i record my voice",
    "play",
    "new song",
    "what key is it in",
];

#[test]
fn a_request_to_undo_more_than_there_is_undoes_what_there_is_and_none_proposes_nothing() {
    let asker = Asker::new(None);
    let state = State { undo_steps: 2, redo_steps: 0, can_undo: true, can_redo: false, ..song() };
    let undo = propose("undo the last 5 changes", &state, &asker, None);
    let first = undo.first().expect("a proposal");
    assert_eq!((first.said.as_str(), first.commands.len()), ("Undo the last 2 changes", 2));
    assert!(first.detail.starts_with("all there are, of the 5 asked: tempo 124"), "{}", first.detail);
    assert!(propose("redo that", &state, &asker, None).is_empty(), "nothing to redo");
    // an older ludwie says only whether there is anything to undo
    let older = State { undo_steps: 0, can_undo: true, ..song() };
    assert_eq!(propose("undo the last 3", &older, &asker, None)[0].commands.len(), 3);
}

#[test]
fn names_joined_or_whole_keys_written_as_chords_and_times_said_as_people_say_them_are_read() {
    let (state, asker) = (song(), Asker::new(None));
    let read = |q: &str| propose(q, &state, &asker, None).into_iter().next().map(|p| p.reading).unwrap_or_default();
    // a change asked of one track or another, or of tracks joined by a sign, is asked of all of them
    for q in ["unmute organ + choir", "unmute organ+choir", "unmute the organ or the choir", "unmute organ/choir"] {
        assert_eq!(read(q).tracks, ["organ", "choir"], "{q}");
    }
    // a key as a chord symbol writes it, and a letter with an "m" only where the request is about a key
    assert_eq!(read("change the key to F#m").key.as_deref(), Some("F# minor"));
    assert_eq!(read("transpose it to bbm").key.as_deref(), Some("Bb minor"));
    assert_eq!(read("put it in the key of Ebmaj").key.as_deref(), Some("Eb major"));
    assert_eq!(read("change the key to am").key.as_deref(), Some("A minor"));
    // a time with its seconds said bare, and a minute said as "a minute"
    assert_eq!(read("cut the vocals from 2 minutes 10").from, Some(130.0));
    assert_eq!(read("cut the vocals from two minutes ten").from, Some(130.0));
    assert_eq!(read("cut the snare from a minute fifteen").from, Some(75.0));
    assert_eq!(read("cut the snare from a minute and a half").from, Some(90.0));
    // a track called by its whole name is that track, not every track a part of the name is a word of
    let tracks = |q: &str| {
        let mut t = read(q).tracks;
        t.sort();
        t
    };
    assert_eq!(tracks("set the delay on the tom_lo to 25%"), ["tom_lo"]);
    assert_eq!(tracks("remove the pad and the piano from the song"), ["pad", "piano"]);
    assert_eq!(tracks("turn the pads up"), ["choir", "pad"], "the pads are every pad");
    // a change named outright that the song is already past (the pad has no delay; the organ is muted) proposes
    // nothing, not a change of another kind
    for q in ["less delay on the pad", "mute the organ"] {
        assert!(propose(q, &state, &asker, None).is_empty(), "{q}");
    }
}

#[test]
fn what_ludwie_cannot_do_on_the_song_proposes_nothing() {
    let state = song();
    let model = model();
    let asker = Asker::new(model.as_ref());
    let proposed: Vec<String> = NOTHING
        .iter()
        .filter_map(|q| propose(q, &state, &asker, model.as_ref()).first().map(|p| format!("'{q}': {}", p.said)))
        .collect();
    assert!(proposed.is_empty(), "proposed: {proposed:#?}");
}

/// The palette shows what words ask before the actions they find, Enter doing the first: an action's name, or a word
/// it goes by, asks nothing of the song (but undo and redo, which do as the action does).
#[test]
fn an_actions_name_or_the_words_it_goes_by_ask_nothing_of_the_song() {
    let state = song();
    let model = model();
    let asker = Asker::new(model.as_ref());
    let mut asked = Vec::new();
    for e in ludwie_intent::catalogue::ENTRIES {
        let words = e.words.split(", ").map(str::trim).filter(|w| !w.is_empty());
        for q in std::iter::once(e.name).chain(words) {
            let first = propose(q, &state, &asker, model.as_ref()).into_iter().next();
            let same = |p: &Proposal| match e.id {
                "undo" => p.commands.iter().all(|c| *c == ludwie_api::Command::Undo),
                "redo" => p.commands.iter().all(|c| *c == ludwie_api::Command::Redo),
                _ => false,
            };
            if let Some(p) = first.filter(|p| !same(p)) {
                asked.push(format!("{} ('{q}'): {}", e.id, p.said));
            }
        }
    }
    assert!(asked.is_empty(), "{asked:#?}");
}

/// the kind of request a tool's call asks
fn kind_of(tool: &str) -> Option<Kind> {
    Some(match tool {
        "undo" => Kind::Undo,
        "redo" => Kind::Redo,
        "go_back" => Kind::Back,
        "set_volume" => Kind::Level,
        "set_drive" => Kind::Drive,
        "set_reverb" => Kind::Reverb,
        "set_delay" => Kind::Delay,
        "pan" => Kind::Pan,
        "set_tempo" => Kind::Tempo,
        "set_key" => Kind::Key,
        "swap_sound" => Kind::Swap,
        "cut_track" => Kind::Cut,
        "mute" => Kind::Mute,
        "unmute" => Kind::Unmute,
        "solo" => Kind::Solo,
        "remove_track" => Kind::Remove,
        _ => return None,
    })
}

/// The song the lessons are read on: the evals' song with a clap too, long enough for every time a lesson names, each
/// track's mix where no value a lesson asks for already is, and steps enough to undo and redo.
fn lesson_song() -> State {
    let mut s = song();
    let song = s.song.as_mut().unwrap();
    song.tracks.insert(5, track("clap", "drum", "clap", "drum voice 'clap'", [0.0; 5]));
    // the other tracks the lessons name, so that each lesson finds what it names
    let more = [
        ("ride", "drum", "ride", "drum voice 'ride'"),
        ("crash", "drum", "crash", "drum voice 'crash'"),
        ("shaker", "drum", "shaker", "drum voice 'shaker'"),
        ("perc", "drum", "perc", "drum voice 'perc'"),
        ("congas", "drum", "perc", "drum voice 'conga'"),
        ("rim", "drum", "rim", "drum voice 'rim'"),
        ("808", "part", "bass", "synth patch '808'"),
        ("acid", "part", "bass", "synth patch 'acid'"),
        ("rhodes", "part", "keys", "synth patch 'rhodes'"),
        ("arp", "part", "arp", "synth patch 'arp'"),
        ("synth", "part", "lead", "synth patch 'supersaw'"),
        ("stabs", "part", "chords", "synth patch 'stab'"),
        ("bells", "part", "lead", "synth patch 'bells'"),
        ("sax", "part", "lead", "instrument 'sax'"),
        ("horns", "part", "lead", "instrument 'brass'"),
        ("riser", "part", "fx", "synth patch 'riser'"),
    ];
    for (name, kind, role, sound) in more {
        song.tracks.push(track(name, kind, role, sound, [0.0; 5]));
    }
    for t in &mut song.tracks {
        (t.level_db, t.drive_db, t.reverb, t.delay, t.pan, t.muted) = (-1.5, 9.5, 0.33, 0.33, 0.3, false);
    }
    let names: Vec<String> = song.tracks.iter().map(|t| t.name.clone()).collect();
    for section in &mut song.sections {
        section.layers = names.clone();
    }
    song.sections.last_mut().unwrap().bars = 72;
    (song.bpm, song.key, song.bars, song.seconds) = (121.0, "F minor".into(), 136, 270.0);
    (s.undo_steps, s.redo_steps) = (12, 12);
    s
}

/// A model's call is said again in the words the readings read, for the song to ground: every lesson's call, so said,
/// reads as the tool it calls.
#[test]
fn every_lesson_said_again_reads_as_the_tool_it_calls() {
    let tools: Value = serde_json::from_str(TOOLS).unwrap();
    let tools = tools.as_array().unwrap();
    let asker = Asker::new(None);
    let state = lesson_song();
    let muted = {
        let mut m = lesson_song();
        m.song.as_mut().unwrap().tracks.iter_mut().for_each(|t| t.muted = true);
        m
    };
    let all = lessons(7, 6);
    assert!(all.len() > 400, "{} lessons", all.len());
    let mut wrong = Vec::new();
    for l in &all {
        let (_, answer) = l.rendered();
        let Some(call) = l.answers.first() else {
            assert_eq!(teach::read(&l.query, &answer), None, "{}", l.query);
            continue;
        };
        let tool = tools.iter().find(|t| t["name"] == call.name.as_str()).unwrap_or_else(|| panic!("{}", call.name));
        for key in call.arguments.keys() {
            assert!(tool["parameters"]["properties"].get(key).is_some(), "{}: {} takes no {key}", l.query, call.name);
        }
        if teach::read(&l.query, &answer).as_ref() != Some(call) {
            wrong.push(format!("'{}': its own answer does not read, the reasoning '{}'", l.query, l.reasoning));
            continue;
        }
        let Some(words) = said(call) else {
            wrong.push(format!("'{}': {:?} says nothing", l.query, call));
            continue;
        };
        // a question is said again as one `tell` takes for a question (what it answers: below)
        if call.name == "ask" {
            if !ludwie_intent::asking(&words) {
                wrong.push(format!("'{}' said as '{words}': not a question", l.query));
            }
            continue;
        }
        let on = if call.name == "unmute" { &muted } else { &state };
        let read = propose(&words, on, &asker, None).into_iter().next().and_then(|p| p.reading.kind);
        // a swap to a sound the song cannot have proposes nothing, rather than another sound in its place
        let song = on.song.as_ref().expect("a song");
        let sound = call.arguments.get("sound").and_then(Value::as_str);
        let expected = match sound {
            Some(s) if call.name == "swap_sound" && !ludwie_intent::ask::sound_known(s, song) => None,
            _ => kind_of(&call.name),
        };
        if read != expected {
            wrong.push(format!("'{}' said as '{words}': read as {read:?}", l.query));
        }
    }
    assert!(wrong.is_empty(), "{} of {}: {wrong:#?}", wrong.len(), all.len());
    assert!(all.iter().any(|l| l.answers.first().is_some_and(|c| c.name == "ask")), "no lesson asks a question");
}

/// Everything the model can ask about the song, of a track and a section the song has, said again, is answered from it.
#[test]
fn every_question_the_model_can_ask_is_answered_from_the_song() {
    let tools: Value = serde_json::from_str(TOOLS).unwrap();
    let ask = tools.as_array().unwrap().iter().find(|t| t["name"] == "ask").expect("an ask tool");
    let abouts = ask["parameters"]["properties"]["about"]["enum"].as_array().unwrap();
    let state = song();
    for about in abouts {
        for section in [None, Some("the drop")] {
            let mut arguments = serde_json::Map::new();
            arguments.insert("about".into(), about.clone());
            arguments.insert("tracks".into(), Value::from("the bass"));
            if let Some(s) = section {
                arguments.insert("section".into(), Value::from(s));
            }
            let call = Call { name: "ask".into(), arguments };
            let words = said(&call).unwrap_or_else(|| panic!("{call:?} says nothing"));
            let told = ludwie_intent::tell(&words, &state);
            assert!(!told.is_empty(), "{about} ({section:?}) said as '{words}': no answer");
        }
    }
}

/// An ensemble of one reader writes, request for request, exactly what the reader alone writes (the mean of one
/// reader's log-probabilities ranks its tokens as its logits do), on the open examples. Needs the model and adapters.
#[test]
fn an_ensemble_of_one_writes_what_the_model_alone_writes() {
    let file = |var: &str| std::fs::read(std::env::var_os(var)?).ok();
    let (Some(model), Some(adapters)) = (file("LUDWIE_NEEDLE_MODEL"), file("LUDWIE_NEEDLE_ADAPTERS")) else {
        eprintln!("LUDWIE_NEEDLE_MODEL and LUDWIE_NEEDLE_ADAPTERS name no model and adapters: skipped");
        return;
    };
    let adapters = Adapters::from_safetensors(adapters).unwrap();
    let mut needle = Needle::from_bytes(model, adapters.depth).unwrap();
    needle.adapt(adapters).unwrap();
    // only the examples lessons may be taught from (no set), so that nothing of a sealed round is printed
    for ex in examples().iter().filter(|e| e.set.is_none()).take(24) {
        let alone = needle.complete(&ex.ask, TOOLS, 120);
        let one = needle.complete_with(&mut [], &ex.ask, TOOLS, 120);
        assert_eq!(one, alone, "{}", ex.ask);
    }
}

/// What `ludwie-tune sure` leans on: the engine's rules let a lesson's own completion through, and stop one they
/// would not write: a value its tool does not list, reasoning past the reasoning's limit, a completion longer than the
/// tokens allowed. And where the model itself puts a lesson's every token first, the engine writes that lesson word for
/// word. Needs the model (`LUDWIE_NEEDLE_MODEL`); the last part the adapters too (`LUDWIE_NEEDLE_ADAPTERS`).
#[test]
fn the_rules_let_a_lessons_own_completion_through_and_stop_what_they_would_not_write() {
    let file = |var: &str| std::fs::read(std::env::var_os(var)?).ok();
    let Some(model) = file("LUDWIE_NEEDLE_MODEL") else {
        eprintln!("LUDWIE_NEEDLE_MODEL names no model: skipped");
        return;
    };
    let rules = Needle::from_bytes(model.clone(), 8).unwrap();
    let all = lessons(7, 4);
    let loud =
        all.iter().find(|l| l.rendered().1.contains("\"way\":\"louder\"")).expect("a lesson that turns a part up");
    let target = loud.rendered().1;
    let through = |text: &str, most: usize| rules.lets_through(&loud.query, TOOLS, &rules.tokens(text), most);
    assert!(through(&target, 120), "the lesson's own completion: {target}");
    let unlisted = target.replace("\"way\":\"louder\"", "\"way\":\"loudest\"");
    assert!(!through(&unlisted, 120), "a value its tool does not list: {unlisted}");
    let rambling = target.replacen("<think>\n", &format!("<think>\n{}", "more ".repeat(60)), 1);
    assert!(!through(&rambling, 120), "reasoning past its limit: {rambling}");
    assert!(!through(&target, 12), "longer than the tokens allowed");
    let Some(adapters) = file("LUDWIE_NEEDLE_ADAPTERS") else {
        eprintln!("LUDWIE_NEEDLE_ADAPTERS names no adapters: the engine's own writing not checked");
        return;
    };
    let adapters = Adapters::from_safetensors(adapters).unwrap();
    let mut needle = Needle::from_bytes(model, adapters.depth).unwrap();
    needle.adapt(adapters).unwrap();
    // a lesson the rules let through and the engine writes is written word for word, its turn's end aside
    let mut checked = 0;
    for lesson in all.iter().step_by(97).take(40) {
        let target = lesson.rendered().1;
        let written = needle.complete(&lesson.query, TOOLS, 120);
        if format!("{written}<|im_end|>") == target {
            assert!(through_lesson(&needle, lesson), "the engine wrote it, so the rules let it through: {target}");
            checked += 1;
        }
    }
    assert!(checked > 0, "no lesson of the forty written word for word");
}

/// whether the engine's rules let `lesson`'s own completion through
fn through_lesson(needle: &Needle, lesson: &teach::Lesson) -> bool {
    needle.lets_through(&lesson.query, TOOLS, &needle.tokens(&lesson.rendered().1), 120)
}

#[test]
fn every_example_is_one_kind_the_readings_know_and_says_what_it_expects() {
    let all = examples();
    assert_eq!(
        all.len(),
        ludwie_intent::ask::ASKS.lines().filter(|l| !l.trim().is_empty()).count(),
        "a line that does not read"
    );
    for e in &all {
        assert!(
            !e.expect.is_empty() || matches!(e.kind, ludwie_intent::ask::Kind::Undo | ludwie_intent::ask::Kind::Redo),
            "{}",
            e.ask
        );
        let known = matches!(
            e.set.as_deref(),
            None | Some("held" | "later" | "round6" | "round7" | "round8" | "round9" | "round10")
        );
        assert!(known, "{}: set {:?}", e.ask, e.set);
    }
    assert!(all.iter().filter(|e| e.set.is_some()).count() * 4 >= all.len(), "a quarter kept out of the examples");
}

/// The model first, as the palette reads with a model that clears the bar of design 0014: the changes its call says in
/// place of the readings' where there are any, and its question answered from the song in place of the rules' answer;
/// a call that makes nothing of the words leaves what the readings made of them. A model read only where the readings
/// read nothing is not asked about a request they read, and no model is asked about a word alone.
#[test]
fn the_models_reading_comes_first_and_the_readings_stand_where_it_makes_nothing() {
    let (state, asker) = (song(), Asker::new(None));
    let finder = ludwie_intent::Finder::new(ludwie_intent::catalogue::ENTRIES, None);
    let call =
        |name: &str, args: Value| Call { name: name.into(), arguments: args.as_object().cloned().unwrap_or_default() };
    let mut a = ludwie_intent::answer("turn the bass down", 8, &state, &finder, &asker, None);
    assert!(!a.proposed.is_empty() && a.proposed.iter().all(|p| !p.reading.by_model), "the readings read it");
    assert_eq!(a.for_the_model(false), None);
    assert_eq!(a.for_the_model(true), Some("turn the bass down"));
    assert_eq!(ludwie_intent::answer("bass", 8, &state, &finder, &asker, None).for_the_model(true), None);
    let theirs = a.proposed.clone();
    // a call naming no track of the song makes nothing of the words: the readings' stand
    a.take(&call("set_volume", serde_json::json!({"tracks": "theremin", "by_db": -3})), &state, &asker);
    assert_eq!(a.proposed, theirs);
    // one that makes a change puts it in their place, marked as the model's
    a.take(&call("set_volume", serde_json::json!({"tracks": "piano", "by_db": -3})), &state, &asker);
    assert!(!a.proposed.is_empty() && a.proposed.iter().all(|p| p.reading.by_model), "{:?}", a.proposed);
    assert_ne!(a.proposed, theirs);
    // a question: the model's, answered from the song, in place of the rules' answer to the words
    let mut q = ludwie_intent::answer("what tempo is it at", 8, &state, &finder, &asker, None);
    let rules = q.told.clone();
    q.take(&call("ask", serde_json::json!({"about": "key"})), &state, &asker);
    assert_ne!(q.told, rules);
    assert!(q.told.first().is_some_and(|t| t.said == "The song is in E minor"), "{:?}", q.told);
    // and a question it makes nothing of leaves the rules' answer
    let mut q = ludwie_intent::answer("what tempo is it at", 8, &state, &finder, &asker, None);
    q.take(&call("ask", serde_json::json!({"about": "the weather"})), &state, &asker);
    assert_eq!(q.told, rules);
}

/// Questions about the song, answered from it (`tell`): each with how its answer begins on the song every request is
/// read on. A question asks for no change: none of them proposes one, but one that says which way ("is the bass too
/// loud"), whose answer comes with the change. Questions about what the song does not hold are answered with nothing.
#[test]
fn questions_about_the_song_are_answered_from_it_and_propose_no_change() {
    let (state, asker) = (song(), Asker::new(None));
    let asked: &[(&str, &str)] = &[
        ("what key is it in", "The song is in E minor"),
        ("what key is this in", "The song is in E minor"),
        ("hey ludwie, what key is it in?", "The song is in E minor"),
        ("what tempo is it at", "The song is at 120 BPM"),
        ("what's the bpm?", "The song is at 120 BPM"),
        ("what genre is this", "The song is house"),
        ("what's the song called", "The song is called Night Bus"),
        ("how long is the song", "The song is 2:24 long"),
        ("what sections are there", "6 sections"),
        ("how many tracks are there", "13 tracks"),
        ("what instruments are playing", "11 tracks play"),
        ("which track is the loudest", "The loudest track is kick"),
        ("which track is the quietest", "The quietest track is pad"),
        ("what's muted", "Muted: organ and choir"),
        ("what's the bass volume", "Bass is at -3 dB"),
        ("bass volume?", "Bass is at -3 dB"),
        ("how loud is the kick right now", "Kick is at 0 dB"),
        ("how much reverb is on the snare", "Snare has 20% reverb"),
        ("how much drive is on the guitar", "Guitar has 20% drive"),
        ("where is the hat panned", "Hat is panned to 20% right"),
        ("is the organ muted", "Organ is muted"),
        ("is the bass muted", "Bass is not muted"),
        ("what sound is the lead", "Lead plays synth patch 'whistle'"),
        ("where does the bass play", "Bass plays in intro, verse, hook, break, drop and outro"),
        ("what plays in the drop", "Drop: kick, snare, hat"),
        ("tell me about the pad", "Pad: instrument 'vsco2:strings', at -8 dB"),
        // a track, a section or both named, each asked of itself rather than of the song
        ("which sections does the bass play in", "Bass plays in intro, verse, hook, break, drop and outro"),
        ("does the bass play in the drop", "Bass plays in drop"),
        ("how long is the drop", "Drop is 16 bars long"),
        ("how are the drums panned", "Kick is panned to the center"),
        ("what does the lead sound like", "Lead plays synth patch 'whistle'"),
        // a section the lead goes by the name of ("hook") is the section, and the lead is still named by its own
        ("how long is the hook", "Hook is 16 bars long"),
        ("what plays in the hook", "Hook: kick, snare, hat"),
        ("does the lead play in the hook", "Lead plays in hook"),
        ("what's the hook's length", "Hook is 16 bars long"),
        // words that read as a way in a request ask nothing to change in a question
        ("how slow is the tempo", "The song is at 120 BPM"),
        ("what's playing in the break", "Break: kick, snare, hat"),
    ];
    let mut wrong = Vec::new();
    for (q, starts) in asked {
        let told = ludwie_intent::tell(q, &state);
        if !told.first().is_some_and(|t| t.said.starts_with(starts)) {
            wrong.push(format!("'{q}': {:?}, not '{starts}…'", told.first().map(|t| &t.said)));
        }
        if let Some(p) = propose(q, &state, &asker, None).first() {
            wrong.push(format!("'{q}' proposed '{}'", p.said));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // a track left out of a section does not play in it
    let mut without = song();
    if let Some(song) = without.song.as_mut() {
        song.sections.iter_mut().filter(|s| s.name == "drop").for_each(|s| s.layers.retain(|l| l != "bass"));
    }
    let told = ludwie_intent::tell("does the bass play in the drop", &without);
    assert_eq!(told[0].said, "Bass does not play in drop");
    // the loudest and the quietest of the tracks a render measured, not beside the levels of those it did not
    let mut measured = song();
    if let Some(song) = measured.song.as_mut() {
        for t in &mut song.tracks {
            t.loudness = match t.name.as_str() {
                "kick" => Some(-10.0),
                "snare" => Some(-8.0),
                _ => None,
            };
        }
    }
    let first = |q: &str| ludwie_intent::tell(q, &measured)[0].said.clone();
    assert_eq!(first("which track is the loudest"), "The loudest track is snare");
    assert_eq!(first("which track is the quietest"), "The quietest track is kick", "not one never measured");
    assert_eq!(first("which drum is the loudest"), "The loudest track is snare");
    // said which way, the question comes with the change too
    let q = "is the bass too loud";
    assert!(ludwie_intent::tell(q, &state)[0].said.starts_with("Bass is at -3 dB"));
    assert!(propose(q, &state, &asker, None).first().is_some_and(|p| p.said.starts_with("Turn bass down")));
    for q in [
        "what's the weather like",
        "what time is it",
        "where are my files saved",
        "is this song any good",
        "what does reverb actually do",
        "make the bass louder",
        "can you make the bass louder?",
        "how do i record my voice",
        "who are you",
    ] {
        assert!(ludwie_intent::tell(q, &state).is_empty(), "'{q}': {:?}", ludwie_intent::tell(q, &state));
    }
}

#[test]
fn a_request_typed_with_a_slip_is_read_as_the_words_meant() {
    let state = song();
    let (finder, asker) = (ludwie_intent::Finder::new(ludwie_intent::catalogue::ENTRIES, None), Asker::new(None));
    let first = |q: &str| {
        let a = ludwie_intent::answer(q, 8, &state, &finder, &asker, None);
        (a.read_as.clone(), a.proposed.first().map(|p| p.said.clone()))
    };
    for (typed, right) in [
        ("more revreb on the snare", "more reverb on the snare"),
        ("mute the whistel", "mute the whistle"),
        ("turn the guitar dwon by 3 db", "turn the guitar down by 3 db"),
        ("undo the lsat 3 changes", "undo the last 3 changes"),
    ] {
        let (read, said) = first(typed);
        assert_eq!(read.as_deref(), Some(right), "'{typed}'");
        assert!(said.is_some() && said == first(right).1, "'{typed}': {said:?}, '{right}': {:?}", first(right).1);
    }
}

/// Error analysis of the rules alone on messages that ask for no change, from a file (`LUDWIE_RULES_IN`, one JSON
/// object a line with the message as `para`, as v17's generator writes them; never a sealed round): what the rules
/// would change for each, into `LUDWIE_RULES_OUT`; nothing without both.
#[test]
fn the_rules_on_messages_that_ask_for_no_change_are_written_out() {
    let (Some(input), Some(output)) = (std::env::var_os("LUDWIE_RULES_IN"), std::env::var_os("LUDWIE_RULES_OUT"))
    else {
        return;
    };
    let (state, asker) = (song(), Asker::new(None));
    let mut out = String::new();
    for line in std::fs::read_to_string(input).unwrap().lines() {
        let v: Value = serde_json::from_str(line).unwrap_or_default();
        if v["part"] != "C" {
            continue;
        }
        let Some(ask) = v["para"].as_str() else { continue };
        let offered: Vec<String> = propose(ask, &state, &asker, None).iter().map(|p| p.said.clone()).collect();
        let line = serde_json::json!({"q": ask, "kind": v["kind"], "offered": offered});
        out.push_str(&format!("{line}\n"));
    }
    std::fs::write(output, out).unwrap();
}
