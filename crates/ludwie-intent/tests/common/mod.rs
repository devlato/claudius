//! What the evals of reading requests share: their songs, their scoring and their readers.

use ludwie_api::{Done, SectionView, SongView, State, TrackView};
use ludwie_intent::ask::{Example, Proposal, Way, examples};
use serde_json::Value;

/// a track of the song: its name, kind, role, sound, level, drive, reverb, delay and pan
pub fn track(name: &str, kind: &str, role: &str, sound: &str, mix: [f32; 5]) -> TrackView {
    let [level_db, drive_db, reverb, delay, pan] = mix;
    TrackView {
        name: name.into(),
        kind: kind.into(),
        role: role.into(),
        sound: sound.into(),
        level_db,
        drive_db,
        reverb,
        delay,
        pan,
        ..TrackView::default()
    }
}

/// the song every request is read on: house in E minor at 120 BPM, a bar two seconds, its drums, a bass, guitars, a
/// piano, a vocal take, a whistled lead, a string pad, an organ and a choir muted, and what was done to it
pub fn song() -> State {
    let tracks = vec![
        track("kick", "drum", "kick", "drum voice 'kick'", [0.0, 0.0, 0.05, 0.0, 0.0]),
        track("snare", "drum", "snare", "drum voice 'snare'", [-2.0, 0.0, 0.2, 0.0, 0.0]),
        track("hat", "drum", "hat", "drum voice 'hat'", [-4.0, 0.0, 0.1, 0.0, 0.2]),
        track("tom_hi", "drum", "tom", "drum voice 'tom'", [-3.0, 0.0, 0.1, 0.0, -0.2]),
        track("tom_lo", "drum", "tom", "drum voice 'tom'", [-3.0, 0.0, 0.1, 0.0, 0.2]),
        track("bass", "part", "bass", "synth patch 'saw_bass'", [-3.0, 10.8, 0.0, 0.0, 0.0]),
        track("guitar", "part", "chords", "instrument 'freepats:dist_guitar'", [-5.0, 7.2, 0.15, 0.15, 0.0]),
        track("piano", "part", "keys", "synth patch 'keys'", [-6.0, 0.0, 0.25, 0.0, 0.1]),
        track("vocals", "take", "vocal", "a take, recorded", [-2.0, 0.0, 0.3, 0.1, 0.3]),
        track("lead", "part", "lead", "synth patch 'whistle'", [-5.0, 0.0, 0.2, 0.2, 0.0]),
        track("pad", "part", "pad", "instrument 'vsco2:strings'", [-8.0, 0.0, 0.4, 0.0, 0.0]),
        // two tracks muted, to bring back
        TrackView {
            muted: true,
            ..track("organ", "part", "chords", "synth patch 'rock_organ'", [-6.0, 0.0, 0.2, 0.0, 0.0])
        },
        TrackView {
            muted: true,
            ..track("choir", "part", "fx", "synth patch 'vowel_pad'", [-9.0, 0.0, 0.5, 0.0, 0.0])
        },
    ];
    let names: Vec<String> = tracks.iter().map(|t| t.name.clone()).collect();
    let section = |name: &str, kind: &str, start_bar: u32, bars: u32| SectionView {
        name: name.into(),
        kind: kind.into(),
        start_bar,
        bars,
        layers: names.clone(),
        ..SectionView::default()
    };
    let sections = vec![
        section("intro", "intro", 0, 8),
        section("verse", "verse", 8, 16),
        section("hook", "hook", 24, 16),
        section("break", "break", 40, 8),
        section("drop", "drop", 48, 16),
        section("outro", "outro", 64, 8),
    ];
    let done = |id: &str, label: &str, said: &str| Done {
        id: id.into(),
        kind: "edit".into(),
        label: label.into(),
        said: said.into(),
        at: 0,
        can_go_back: true,
    };
    State {
        song: Some(SongView {
            title: "Night Bus".into(),
            genre: "house".into(),
            bpm: 120.0,
            key: "E minor".into(),
            bars: 72,
            seconds: 144.0,
            tracks,
            sections,
            ..SongView::default()
        }),
        history: vec![
            done("6@x", "tempo 124", "bpm 120 to 124, faster"),
            done("5@x", "add track whistle (lead)", "added the whistle track (lead), playing the synth whistle"),
            done("4@x", "mix bass: level -3", "bass: mix level db 0 to -3, quieter"),
            done(
                "3@x",
                "add track strings (pad)",
                "added the strings track (pad), playing the instrument vsco2:strings",
            ),
            done("2@x", "new song: Night Bus — house at 120 BPM in A minor (seed 3)", "a new song: Night Bus house"),
        ],
        // enough to undo and redo as many as the examples ask
        can_undo: true,
        can_redo: true,
        undo_steps: 12,
        redo_steps: 5,
        ..State::default()
    }
}

/// a song as `song` builds Night Bus: its tracks, its sections (every track in each), its title, genre, tempo, key and
/// length, and its history, newest first
pub fn song_with(
    title: &str,
    genre: &str,
    bpm: f64,
    key: &str,
    tracks: Vec<TrackView>,
    sections: &[(&str, &str, u32)],
    history: &[(&str, &str)],
) -> State {
    let names: Vec<String> = tracks.iter().map(|t| t.name.clone()).collect();
    let mut start = 0;
    let sections: Vec<SectionView> = sections
        .iter()
        .map(|&(name, kind, bars)| {
            let s = SectionView {
                name: name.into(),
                kind: kind.into(),
                start_bar: start,
                bars,
                layers: names.clone(),
                ..SectionView::default()
            };
            start += bars;
            s
        })
        .collect();
    let bars = start;
    let n = history.len();
    let history = history
        .iter()
        .enumerate()
        .map(|(i, &(label, said))| Done {
            id: format!("{}@x", n + 1 - i),
            kind: "edit".into(),
            label: label.into(),
            said: said.into(),
            at: 0,
            can_go_back: true,
        })
        .collect();
    State {
        song: Some(SongView {
            title: title.into(),
            genre: genre.into(),
            bpm,
            key: key.into(),
            bars,
            seconds: f64::from(bars) * 4.0 * 60.0 / bpm,
            tracks,
            sections,
            ..SongView::default()
        }),
        history,
        can_undo: true,
        can_redo: true,
        undo_steps: 12,
        redo_steps: 5,
        ..State::default()
    }
}

/// round 13's second song: lo-fi hip hop in F major at 84 BPM, a recorded kit, an upright bass, a Rhodes, a clean
/// guitar, a sax take, vinyl crackle and a warm pad, a flute and bells muted
pub fn copper_sun() -> State {
    let muted = |t: TrackView| TrackView { muted: true, ..t };
    song_with(
        "Copper Sun",
        "lofi",
        84.0,
        "F major",
        vec![
            track("kick", "drum", "kick", "drum voice 'kick'", [0.0, 0.0, 0.05, 0.0, 0.0]),
            track("snare", "drum", "snare", "drum voice 'snare'", [-2.0, 0.0, 0.2, 0.0, 0.0]),
            track("hats", "drum", "hat", "drum voice 'hat'", [-5.0, 0.0, 0.1, 0.0, 0.15]),
            track("rim", "drum", "rim", "drum voice 'rim'", [-6.0, 0.0, 0.15, 0.0, -0.2]),
            track("bass", "part", "bass", "instrument 'doublebass:upright_bass'", [-3.0, 0.0, 0.05, 0.0, 0.0]),
            track("keys", "part", "keys", "instrument 'jrhodes:rhodes'", [-6.0, 0.0, 0.3, 0.1, -0.1]),
            track("guitar", "part", "chords", "instrument 'freepats:clean_guitar'", [-8.0, 0.0, 0.25, 0.2, 0.3]),
            track("sax", "take", "lead", "a take, recorded", [-4.0, 0.0, 0.35, 0.15, 0.0]),
            track("vinyl", "part", "fx", "synth patch 'vinyl'", [-14.0, 0.0, 0.0, 0.0, 0.0]),
            track("pad", "part", "pad", "synth patch 'warm_pad'", [-10.0, 0.0, 0.45, 0.0, 0.0]),
            muted(track("flute", "part", "lead", "instrument 'vsco2:flute'", [-7.0, 0.0, 0.3, 0.0, 0.2])),
            muted(track("bells", "part", "keys", "synth patch 'bell'", [-9.0, 0.0, 0.4, 0.3, -0.2])),
        ],
        &[
            ("intro", "intro", 4),
            ("verse", "verse", 16),
            ("hook", "hook", 8),
            ("verse2", "verse", 8),
            ("hook2", "hook", 8),
            ("outro", "outro", 4),
        ],
        &[
            ("swing 0.6", "swing 0.55 to 0.6, more"),
            ("add track sax (take)", "added the sax track (take), a recording"),
            ("mix keys: reverb 30%", "keys: reverb 20% to 30%, more"),
            ("swap hats: vinyl hat", "hats: swapped drum voice 'hat' for 'vinyl hat'"),
            ("new song: Copper Sun — lofi at 84 BPM in F major (seed 7)", "a new song: Copper Sun lofi"),
        ],
    )
}

/// round 13's third song: drum and bass in D minor at 174 BPM, a kit and a sampled break, a sub and a reese bass,
/// atmospheric pads, a piano, a vocal take and chord stabs, an arp and a choir muted
pub fn glass_harbour() -> State {
    let muted = |t: TrackView| TrackView { muted: true, ..t };
    song_with(
        "Glass Harbour",
        "dnb",
        174.0,
        "D minor",
        vec![
            track("kick", "drum", "kick", "drum voice 'kick'", [0.0, 0.0, 0.05, 0.0, 0.0]),
            track("snare", "drum", "snare", "drum voice 'snare'", [-1.0, 0.0, 0.25, 0.0, 0.0]),
            track("hats", "drum", "hat", "drum voice 'hat'", [-6.0, 0.0, 0.1, 0.0, 0.2]),
            track("breaks", "take", "drums", "a take, sampled", [-4.0, 0.0, 0.1, 0.0, 0.0]),
            track("sub", "part", "bass", "synth patch 'sub'", [-2.0, 0.0, 0.0, 0.0, 0.0]),
            track("reese", "part", "bass", "synth patch 'reese'", [-5.0, 14.4, 0.1, 0.0, 0.0]),
            track("pads", "part", "pad", "synth patch 'air_pad'", [-11.0, 0.0, 0.6, 0.2, 0.0]),
            track("piano", "part", "keys", "instrument 'salamander:piano'", [-7.0, 0.0, 0.35, 0.1, -0.15]),
            track("vocals", "take", "vocal", "a take, recorded", [-3.0, 0.0, 0.3, 0.2, 0.0]),
            track("stabs", "part", "chords", "synth patch 'stab'", [-6.0, 3.6, 0.2, 0.25, 0.25]),
            muted(track("arp", "part", "arp", "synth patch 'pluck'", [-9.0, 0.0, 0.2, 0.35, -0.3])),
            muted(track("choir", "part", "fx", "synth patch 'vowel_pad'", [-10.0, 0.0, 0.5, 0.0, 0.0])),
        ],
        &[
            ("intro", "intro", 16),
            ("build", "build", 16),
            ("drop", "drop", 32),
            ("break", "break", 16),
            ("drop2", "drop", 32),
            ("outro", "outro", 16),
        ],
        &[
            ("tempo 172", "bpm 174 to 172, slower"),
            ("add track breaks (drums)", "added the breaks track (drums), a recording"),
            ("mix sub: level -2", "sub: mix level db 0 to -2, quieter"),
            ("new song: Glass Harbour — dnb at 174 BPM in D minor (seed 11)", "a new song: Glass Harbour dnb"),
        ],
    )
}

/// why a proposal is not what its example expects, or nothing
pub fn wrong(p: Option<&Proposal>, e: &Example) -> Option<String> {
    let Some(p) = p else { return Some("no proposal".into()) };
    let r = &p.reading;
    let number = |k: &str| e.expect.get(k).and_then(Value::as_f64);
    let text = |k: &str| e.expect.get(k).and_then(Value::as_str);
    let mut why = Vec::new();
    if r.kind != Some(e.kind) {
        why.push(format!("read as {:?}", r.kind));
    }
    if let Some(t) = text("track")
        && r.tracks != [t]
    {
        why.push(format!("tracks {:?}", r.tracks));
    }
    if let Some(Value::Array(ts)) = e.expect.get("tracks") {
        let mut want: Vec<&str> = ts.iter().filter_map(Value::as_str).collect();
        let mut got: Vec<&str> = r.tracks.iter().map(String::as_str).collect();
        want.sort();
        got.sort();
        if want != got {
            why.push(format!("tracks {got:?}"));
        }
    }
    let near = |a: Option<f64>, b: f64| a.is_some_and(|a| (a - b).abs() < 0.01);
    if let Some(n) = number("count")
        && r.count != Some(n as usize)
    {
        why.push(format!("count {:?}", r.count));
    }
    match (e.expect.get("to"), number("to")) {
        (Some(Value::String(k)), _) if r.key.as_deref() != Some(k.as_str()) => why.push(format!("key {:?}", r.key)),
        (_, Some(to)) if !near(r.to, to) => why.push(format!("to {:?}", r.to)),
        _ => {}
    }
    if let Some(by) = number("by")
        && !near(r.by, by)
    {
        why.push(format!("by {:?}", r.by));
    }
    let way = text("way").map(|w| if w == "up" { Way::Up } else { Way::Down });
    if way.is_some() && r.way != way {
        why.push(format!("way {:?}", r.way));
    }
    if let Some(from) = number("from")
        && !near(r.from, from)
    {
        why.push(format!("from {:?}", r.from));
    }
    if let Some(s) = text("sound")
        && r.sound.as_deref() != Some(s)
    {
        why.push(format!("sound {:?}", r.sound));
    }
    if let Some(a) = text("about")
        && r.about.as_deref() != Some(a)
    {
        why.push(format!("about {:?}", r.about));
    }
    match text("side") {
        Some("left") if !r.pan.is_some_and(|p| p < 0.0) => why.push(format!("pan {:?}", r.pan)),
        Some("right") if !r.pan.is_some_and(|p| p > 0.0) => why.push(format!("pan {:?}", r.pan)),
        Some("center") if !near(r.pan, 0.0) => why.push(format!("pan {:?}", r.pan)),
        _ => {}
    }
    (!why.is_empty()).then(|| format!("{} ({})", why.join(", "), p.said))
}

/// The examples (`data/asks.jsonl`) and, in the evals built with the rounds, the sealed rounds kept as examples
/// (`rounds::examples_sealed`).
pub fn every_example() -> Vec<Example> {
    let all = examples();
    #[cfg(feature = "rounds")]
    let all = all.into_iter().chain(ludwie_intent::rounds::examples_sealed()).collect();
    all
}
