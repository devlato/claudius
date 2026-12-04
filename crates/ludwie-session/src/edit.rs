//! The API's edits of a song. Most run as the script that says them (`script`), which is also how a person's script
//! reads in the song's history; the rest change the blueprint in place (`change`). A command that is neither, such
//! as a new song, a render, a take or a file, is no edit: both say None.

use ludwie::fx::Effect;
use ludwie::model::*;
use ludwie::pattern::quote;
use ludwie::rng::Rng;
use ludwie::script;
use ludwie::theory::rhythm::Hit;
use ludwie_api::{Command, ScratchMove};

/// What a tuner is asked for (`tune`): what is given changes the track's tuner, or a new one's defaults.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tuning<'a> {
    pub strength: Option<f32>,
    pub speed_ms: Option<f32>,
    pub humanize: Option<f32>,
    pub vibrato: Option<f32>,
    pub scale: Option<&'a str>,
    /// the tuner taken off instead
    pub off: bool,
}

/// `track` of `bp` tuned as `asked` asks, singing as `voice` (the person's, as their pitch check heard it) unless its
/// tuner has a voice of its own; what it did, or why not.
pub fn tune(
    bp: &mut Blueprint,
    track: &str,
    asked: &Tuning,
    voice: Option<&ludwie::voice::singer::Voice>,
) -> Result<String, String> {
    let scale = asked.scale.map(str::parse::<ludwie::voice::tune::TuneScale>).transpose()?;
    if asked.off {
        return ludwie::voice::tune::put(bp, track, None);
    }
    let was = script::mix_of(bp, track).and_then(|m| m.fx.iter().find(|e| matches!(e, Effect::Tune { .. })).cloned());
    let mut t = was.unwrap_or_else(|| {
        serde_json::from_value(serde_json::json!({ "fx": "tune" })).expect("a tuner from its defaults")
    });
    if let Effect::Tune { strength: s, speed_ms: sp, humanize: h, vibrato: vb, scale: sc, .. } = &mut t {
        if let Some(x) = asked.strength {
            *s = x.clamp(0.0, 1.0).into();
        }
        if let Some(x) = asked.speed_ms {
            *sp = x.clamp(0.0, 1000.0);
        }
        if let Some(x) = asked.humanize {
            *h = x.clamp(0.0, 100.0);
        }
        if let Some(x) = asked.vibrato {
            *vb = x.clamp(0.0, 1.0);
        }
        if let Some(x) = scale {
            *sc = x;
        }
    }
    let mut as_checked = false;
    if let (Effect::Tune { voice: v @ None, .. }, Some(p)) = (&mut t, voice) {
        (*v, as_checked) = (Some(p.clone()), true);
    }
    ludwie::voice::tune::put(bp, track, Some(t))
        .map(|said| if as_checked { format!("{said}, as your pitch check heard you sing") } else { said })
}

/// A script an edit runs on the song, and what undo calls it (None: the script's first line).
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    pub code: String,
    pub label: Option<String>,
}

/// The script command `cmd` runs on the song `bp` (None while there is none), `seed` the one a part reseeded with
/// takes; None when `cmd` is no edit a script makes, and an error when it asks for what cannot be.
pub fn script(cmd: &Command, bp: Option<&Blueprint>, seed: u64) -> Option<Result<Script, String>> {
    let run = |code: String, label: String| Some(Ok(Script { code, label: Some(label) }));
    match cmd {
        Command::SetTempo { bpm } => run(format!("tempo({bpm})"), format!("tempo {bpm:.0}")),
        Command::SetKey { key } => run(format!("key({})", quote(key)), format!("key {key}")),
        Command::SetSwing { swing } => run(format!("swing({swing})"), format!("swing {swing:.2}")),
        Command::SetProgression { name, chords } => run(
            format!("prog({}, {})", quote(name), quote(&chords.join(" "))),
            format!("progression {name}: {}", chords.join(" ")),
        ),
        Command::SetDrumPattern { lane, variant, steps } => run(
            format!("drum({}, {}, {})", quote(lane), quote(variant), quote(steps)),
            format!("{lane} ({variant}) pattern"),
        ),
        Command::SetPart { name, style, preset, register, density, reseed, late_ms } => {
            let mut fields = Vec::new();
            if let Some(ms) = late_ms {
                fields.push(format!("late: {ms:?}"));
            }
            if let Some(s) = style {
                fields.push(format!("style: {}", quote(s)));
            }
            if let Some(p) = preset {
                fields.push(format!("preset: {}", quote(p)));
            }
            if let Some((a, b)) = register {
                fields.push(format!("register: [{a}, {b}]"));
            }
            if let Some(d) = density {
                fields.push(format!("density: {d}"));
            }
            if *reseed {
                fields.push(format!("seed: {}", Rng::new(seed).next_u64() as i64));
            }
            run(
                format!("part({}, #{{ {} }})", quote(name), fields.join(", ")),
                format!("{name}: {}", fields.join(", ")),
            )
        }
        Command::SetLayers { track, layers } => {
            // as rack() reads them: the script checks each layer and finds its sound as for one written by hand
            let each: Vec<String> = layers.iter().map(ludwie::script::value_text).collect();
            let n = layers.len();
            run(
                format!("rack({}, [{}])", quote(track), each.join(", ")),
                format!("{track}: {n} layer{} at once", if n == 1 { "" } else { "s" }),
            )
        }
        Command::AddTrack { name, kind, role, sound } => Some(add_track(name, kind, role, sound, bp)),
        Command::RemoveTrack { name } => run(format!("remove({})", quote(name)), format!("removed {name}")),
        Command::Harmonize { part, style, sound, name } => Some(harmonize(part, style, sound, name, bp)),
        Command::SwapSound { track, to, only } => Some(swap(track, to, only, bp)),
        Command::SetNotes { part, prog, notes } => Some(Ok(match notes {
            Some(notes) => {
                // as the script reads them back exactly: whole numbers whole, the rest as Rust prints them
                let n =
                    |x: f64| if x == x.trunc() && x.abs() < 1e15 { format!("{}", x as i64) } else { format!("{x}") };
                let list: Vec<String> =
                    notes.iter().map(|x| format!("[{}, {}, {}, {}]", n(x.t), n(x.d), x.p, x.v)).collect();
                Script {
                    code: format!("notes({}, {}, [{}])", quote(part), quote(prog), list.join(", ")),
                    label: Some(format!("{part} over {prog}: {} notes written out", notes.len())),
                }
            }
            None => Script {
                code: format!("clear_notes({}, {})", quote(part), quote(prog)),
                label: Some(format!("{part} over {prog}: the theory engine's again")),
            },
        })),
        Command::SetMix { track, level_db, pan, reverb, delay, duck, drive_db, muted, solo, bus } => {
            let mut fields = Vec::new();
            for (k, x) in [
                ("level", level_db),
                ("pan", pan),
                ("reverb", reverb),
                ("delay", delay),
                ("duck", duck),
                ("drive", drive_db),
            ] {
                if let Some(x) = x {
                    fields.push(format!("{k}: {x}"));
                }
            }
            if let Some(m) = muted {
                fields.push(format!("mute: {m}"));
            }
            if let Some(m) = solo {
                fields.push(format!("solo: {m}"));
            }
            if let Some(b) = bus {
                fields.push(format!("bus: {}", quote(b)));
            }
            run(
                format!("mix({}, #{{ {} }})", quote(track), fields.join(", ")),
                format!("mix {track}: {}", fields.join(", ")),
            )
        }
        Command::SetLane { lane, length, speed, swing, groove, groove_amount, late_ms } => {
            let mut set = Vec::new();
            if let Some(v) = length {
                set.push(format!("length: {v}"));
            }
            for (k, v) in [("speed", speed), ("swing", swing), ("groove_amount", groove_amount), ("late", late_ms)] {
                if let Some(v) = v {
                    set.push(format!("{k}: {v:?}"));
                }
            }
            if let Some(g) = groove {
                set.push(format!("groove: {}", quote(g)));
            }
            run(format!("lane({}, #{{ {} }});", quote(lane), set.join(", ")), format!("{lane}'s time"))
        }
        // the trig given in place of the one there: cleared, then set with what differs from the defaults
        Command::SetTrig { lane, variant, step, trig } => {
            let (lane_q, variant_q) = (quote(lane), quote(variant));
            let mut code = format!("trig({lane_q}, {variant_q}, {step}, #{{}});");
            if let Some(set) = trig.as_ref().map(|t| t.script()).filter(|s| !s.is_empty()) {
                code.push_str(&format!(" trig({lane_q}, {variant_q}, {step}, #{{ {set} }});"));
            }
            run(code, format!("{lane} {variant} step {step}"))
        }
        Command::RunScript { code } => Some(Ok(Script { code: code.clone(), label: None })),
        _ => None,
    }
}

fn add_track(
    name: &str,
    kind: &str,
    role: &Option<String>,
    sound: &Option<String>,
    bp: Option<&Blueprint>,
) -> Result<Script, String> {
    // a name is one word: sections list their tracks separated by spaces
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(format!("a track's name is one word of letters, digits, _ and -, not '{name}'"));
    }
    if bp.is_some_and(|bp| bp.layer_names().iter().any(|l| l == name)) {
        return Err(format!("the song already has a track '{name}': give the new one another name"));
    }
    let code = match kind {
        // the sound makes a lane of any name; without one, drum() makes a lane named for a drum
        "drum" => match sound {
            Some(s) => format!("drum_sound({}, {});", quote(name), quote(s)),
            None => format!("drum({}, \"main\", \"................\");", quote(name)),
        },
        "part" => {
            let mut fields = Vec::new();
            if let Some(r) = role {
                fields.push(format!("role: {}", quote(r)));
            }
            if let Some(s) = sound {
                fields.push(format!("preset: {}", quote(s)));
            }
            format!("part({}, #{{ {} }})", quote(name), fields.join(", "))
        }
        other => return Err(format!("a track is a drum lane (kind \"drum\") or a part (\"part\"), not '{other}'")),
    };
    Ok(Script { code, label: Some(format!("new track {name}")) })
}

/// Chords under part `melody` as the script says them: a part that harmonizes it, on in the sections it plays in.
fn harmonize(
    melody: &str,
    style: &Option<String>,
    sound: &Option<String>,
    name: &Option<String>,
    bp: Option<&Blueprint>,
) -> Result<Script, String> {
    let Some(bp) = bp else { return Err("no song yet: start one with a new song".into()) };
    let Some(m) = bp.parts.iter().find(|p| p.name == melody) else {
        let parts: Vec<&str> = bp.parts.iter().map(|p| p.name.as_str()).collect();
        return Err(format!("no part '{melody}' to harmonize (parts: {})", parts.join(" ")));
    };
    let style = style.clone().unwrap_or_else(|| "block".into());
    let styles = ludwie::theory::harmonize::styles();
    if !styles.contains(&style.as_str()) {
        return Err(format!("chords under a melody play in one of {}, not '{style}'", styles.join(" ")));
    }
    let taken = bp.layer_names();
    let name = match name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) if taken.iter().any(|t| t == n) => {
            return Err(format!("the song already has a track '{n}': give the chords another name"));
        }
        Some(n) => n.to_string(),
        None => std::iter::once(format!("{melody}_chords"))
            .chain((2..).map(|k| format!("{melody}_chords{k}")))
            .find(|n| !taken.contains(n))
            .unwrap_or_default(),
    };
    // block chords sound as the melody does, a chord under each note; the rhythms keep under its range
    let block = style == "block";
    let role = if style == "sustain" { "pad" } else { "keys" };
    let sound = sound.clone().or_else(|| match &m.sound {
        Sound::Synth { preset, .. } if block => Some(preset.clone()),
        Sound::Instrument { name, .. } if block => Some(name.clone()),
        _ => None,
    });
    let (lo, hi) = m.register;
    let register = if block { ((lo - 14).max(36), (hi - 1).max(lo)) } else { ((lo - 12).max(36), (lo + 7).max(48)) };
    let preset = sound.map(|s| format!(", preset: {}", quote(&s))).unwrap_or_default();
    let mut code = format!(
        "part({}, #{{ role: {}, harmonizes: {}, style: {}{preset}, register: [{}, {}] }});",
        quote(&name),
        quote(role),
        quote(melody),
        quote(&style),
        register.0,
        register.1
    );
    let mut plays = Vec::new();
    for (i, s) in bp.form.iter().enumerate() {
        let on = s.layers.iter().any(|l| l == melody);
        code.push_str(&format!("\nlayer({i}, {}, {on});", quote(&name)));
        if on {
            plays.push(s.name.as_str());
        }
    }
    let how = if block { "a chord under each of its notes".to_string() } else { format!("{style} chords") };
    let label = format!(
        "{name}: {how} under {melody}, in {}",
        if plays.is_empty() { "no section yet".into() } else { plays.join(", ") }
    );
    Ok(Script { code, label: Some(label) })
}

/// Another sound for `track`, or for every part and drum lane (`only`: "drums" or "parts"), as the script says it:
/// a part's `preset` and a lane's `drum_sound`, for each track it changes.
fn swap(
    track: &Option<String>,
    to: &Option<String>,
    only: &Option<String>,
    bp: Option<&Blueprint>,
) -> Result<Script, String> {
    use ludwie::swap;
    let Some(bp) = bp else { return Err("no song yet: start one with a new song".into()) };
    let to = to.as_deref().map(str::trim).filter(|t| !t.is_empty());
    if let Some(t) = track.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        return swap_track(bp, t, to);
    }
    let (drums, parts) = match only.as_deref().map(str::trim) {
        None | Some("") => (true, true),
        Some("drums") => (true, false),
        Some("parts") => (false, true),
        Some(other) => {
            return Err(format!("a swap of the whole song swaps the \"drums\" or the \"parts\", not '{other}'"));
        }
    };
    if to.is_some() && parts {
        return Err("to names a kit when only the drums swap (only \"drums\"), or a sound for one track".into());
    }
    let (mut code, mut said) = (Vec::new(), Vec::new());
    if drums && !bp.drums.is_empty() {
        let kits = swap::kits(bp);
        let kit = match to {
            Some(k) if kits.iter().any(|x| x == k) => Some(k.to_string()),
            Some(k) => return Err(format!("no kit '{k}' (kits: {})", kits.join(" "))),
            None => swap::next_kit(bp),
        };
        if let Some(kit) = kit {
            for (lane, name) in swap::on_kit(bp, &kit) {
                code.push(format!("drum_sound({}, {});", quote(&lane), quote(&name)));
            }
            said.push(if kit == swap::SYNTHESIZED {
                "the drums synthesized".to_string()
            } else {
                format!("the drums on {kit}")
            });
        }
    }
    if parts {
        let mut taken = std::collections::BTreeSet::new();
        for p in bp.parts.iter().filter(|p| !follows(bp, p)) {
            let Some(c) = swap::next(bp, &p.name, &taken) else { continue };
            taken.insert(swap::identity(&c.name));
            code.extend(sounding(bp, p, &c.name));
            said.push(format!("{} on {}", p.name, c.name));
        }
    }
    if code.is_empty() {
        return Err("nothing in the song has another sound to swap to".into());
    }
    Ok(Script { code: code.join("\n"), label: Some(format!("new sounds: {}", said.join(", "))) })
}

fn swap_track(bp: &Blueprint, t: &str, to: Option<&str>) -> Result<Script, String> {
    use ludwie::swap;
    let next = || {
        swap::next(bp, t, &Default::default())
            .map(|c| c.name)
            .ok_or_else(|| format!("{t} has no other sound to swap to"))
    };
    if let Some(p) = bp.parts.iter().find(|p| p.name == t) {
        let from = swap::playing(bp, t).unwrap_or_else(|| p.sound.describe());
        let to = match to {
            Some(x) => x.to_string(),
            None => next()?,
        };
        return Ok(Script { code: sounding(bp, p, &to).join("\n"), label: Some(format!("{t}: {from} → {to}")) });
    }
    if let Some(d) = bp.drums.iter().find(|d| d.name == t) {
        let from = swap::playing(bp, t).unwrap_or_else(|| d.sound.describe());
        let to = match to {
            Some(x) => x.to_string(),
            None => next()?,
        };
        let code = format!("drum_sound({}, {});", quote(t), quote(&to));
        return Ok(Script { code, label: Some(format!("{t}: {from} → {to}")) });
    }
    if let Some(l) = bp.loops.iter().find(|l| l.name == t) {
        let what = if l.from.is_some() { "a take, a recording" } else { "a loop from the library" };
        return Err(format!("{t} is {what}, with no other sound to swap to: swap a part or a drum lane"));
    }
    if bp.patterns.iter().any(|p| p.name == t) {
        return Err(format!("{t} is a pattern track, whose sounds its pattern names (.s(\"...\")): edit its pattern"));
    }
    let tracks: Vec<&str> =
        bp.parts.iter().map(|p| p.name.as_str()).chain(bp.drums.iter().map(|d| d.name.as_str())).collect();
    Err(format!("no part or drum lane '{t}' to swap the sound of (they are: {})", tracks.join(" ")))
}

/// whether part `p` plays block chords under its melody on the melody's own sound, which it keeps as the melody swaps
fn follows(bp: &Blueprint, p: &Part) -> bool {
    let melody = p.harmonizes.as_deref().and_then(|m| bp.parts.iter().find(|q| q.name == m));
    p.style == "block"
        && melody.is_some_and(|m| ludwie::palette::identity(&m.sound) == ludwie::palette::identity(&p.sound))
}

/// the script that puts part `p` on sound `name`, and the block chords that follow it with it: a part playing a rack
/// keeps it, its voice on the sound (`swap::rack_on`)
fn sounding(bp: &Blueprint, p: &Part, name: &str) -> Vec<String> {
    let line = |part: &Part| match &part.sound {
        Sound::Rack { layers } => {
            let each: Vec<String> = ludwie::swap::rack_on(layers, name).iter().map(script::value_text).collect();
            format!("rack({}, [{}]);", quote(&part.name), each.join(", "))
        }
        _ => format!("part({}, #{{ preset: {} }});", quote(&part.name), quote(name)),
    };
    let chords = bp.parts.iter().filter(|h| h.harmonizes.as_deref() == Some(p.name.as_str()) && follows(bp, h));
    std::iter::once(line(p)).chain(chords.map(line)).collect()
}

/// The verdict `v`'s quick fix of the issue at `target` (`Command::QuickFix`), or all its quick fixes when none, made
/// to the song `bp` it judged; what was done, in words. `stale` when the verdict is of the song before its last change,
/// whose measures may not hold for it.
pub fn quick_fix(
    v: &ludwie_api::VerdictView,
    bp: &mut Blueprint,
    target: Option<&str>,
    stale: bool,
) -> Result<String, String> {
    if stale {
        return Err("The verdict is of the song before its last change. Let it render, then fix what it says.".into());
    }
    if v.fixes.is_empty() {
        return Err(
            "The critic found nothing one change fixes: its issues need more than that. Try Improve, or change \
                    the song yourself."
                .into(),
        );
    }
    if let Some(t) = target.filter(|t| !v.fixes.iter().any(|f| f.target == *t)) {
        // each by what it does, in words, where the verdict says (else by where it acts)
        let has: Vec<&str> =
            v.fixes.iter().map(|f| if f.label.is_empty() { f.target.as_str() } else { f.label.as_str() }).collect();
        return Err(format!("That issue has no quick fix ({t}). The ones that have: {}.", has.join("; ")));
    }
    let targets: Vec<&str> =
        v.fixes.iter().map(|f| f.target.as_str()).filter(|t| target.is_none_or(|w| w == *t)).collect();
    let measures: std::collections::BTreeMap<String, f64> = v.measures.iter().cloned().collect();
    ludwie::fixes::apply(bp, &ludwie::fixes::of(&targets, &measures, bp))
}

/// The edits `commands` make of `bp`, one after another (`Command::Together`): each as it is made alone, a script run
/// by `run` (the session's script engine: the song, and the song it makes), the rest in place. Why one of them cannot be
/// made, when one cannot, and `bp` is then as far as they got: the caller keeps the song from before them.
pub fn together(
    commands: &[Command],
    bp: &mut Blueprint,
    seed: u64,
    mut run: impl FnMut(&str, Blueprint) -> Result<Blueprint, String>,
) -> Result<(), String> {
    for c in commands {
        if !c.is_edit() {
            let name = serde_json::to_value(c).ok().and_then(|v| v["cmd"].as_str().map(str::to_string));
            return Err(format!("{} is no edit to make together with others", name.unwrap_or_default()));
        }
        match script(c, Some(bp), seed) {
            Some(Ok(s)) => *bp = run(&s.code, bp.clone())?,
            Some(Err(e)) => return Err(e),
            None => change(c, bp, seed).unwrap_or_else(|| Err("that is no edit of the song".into())).map(|_| ())?,
        }
        bp.check_size()?;
    }
    Ok(())
}

/// What command `cmd` changes in the song `bp` itself, and what to say of it; None when `cmd` is no such edit. `seed`
/// is the one a track generated or varied takes, when the command names none.
pub fn change(cmd: &Command, bp: &mut Blueprint, seed: u64) -> Option<Result<String, String>> {
    if let Command::RenameSong { title } = cmd {
        return Some(rename(bp, title));
    }
    // a change to the sections leaves each section's stretch of every take where it is
    if matches!(
        cmd,
        Command::SetSection { .. }
            | Command::AddSection { .. }
            | Command::RemoveSection { .. }
            | Command::MoveSection { .. }
            | Command::SplitSection { .. }
            | Command::ToggleLayer { .. }
    ) {
        ludwie::take::pin_all(bp);
    }
    Some(match cmd {
        Command::GenerateTrack { what, genre, replace, name, seed: given } => {
            let genre = genre.clone().filter(|g| !g.trim().is_empty()).unwrap_or_else(|| bp.genre.clone());
            ludwie::generate::track(bp, what, &genre, replace.as_deref(), name.as_deref(), given.unwrap_or(seed))
        }
        Command::VaryTrack { track, take } => ludwie::generate::vary(bp, track, *take, seed),
        Command::SetSection {
            index,
            name,
            bars,
            energy,
            layers,
            prog,
            variant,
            filter_in,
            build,
            build_style,
            build_amount,
            build_bars,
            gap,
            gap_beats,
            impact,
            fills,
            source,
            take,
        } => {
            if take.is_some() && source.is_none() {
                return Some(Err("take says which take `source` is for: give the source too".into()));
            }
            if let Some(p) = prog
                && !bp.harmony.progressions.contains_key(p)
            {
                return Some(Err(format!(
                    "no progression '{p}' (there are {})",
                    bp.harmony.progressions.keys().cloned().collect::<Vec<_>>().join(", ")
                )));
            }
            let n = bp.form.len();
            let Some(s) = bp.form.get_mut(*index) else {
                return Some(Err(format!("no section {index} (there are {n})")));
            };
            if let Some(x) = name {
                s.name = x.clone();
            }
            if let Some(x) = bars {
                s.bars = (*x).clamp(1, 256);
            }
            if let Some(x) = energy {
                s.energy = x.clamp(0.0, 1.0);
            }
            if let Some(x) = layers {
                s.layers = x.clone();
            }
            if let Some(x) = prog {
                s.prog = x.clone();
            }
            if let Some(x) = variant {
                s.variant = x.clone();
            }
            for (src, dst) in [
                (filter_in, &mut s.filter_in),
                (build, &mut s.build),
                (gap, &mut s.gap),
                (impact, &mut s.impact),
                (fills, &mut s.fills),
            ] {
                if let Some(x) = src {
                    *dst = *x;
                }
            }
            // a build-up of a style named is on
            if let Some(style) = build_style {
                match BuildStyle::parse(style) {
                    Ok(b) => (s.build_style, s.build) = (b, true),
                    Err(e) => return Some(Err(e)),
                }
            }
            if let Some(x) = build_amount {
                s.build_amount = x.clamp(0.0, 1.0);
            }
            // so do its bars (none: as long as its style makes each part); a gap's length turns the gap on
            if let Some(x) = build_bars {
                s.build_bars = (*x > 0).then(|| (*x).min(256));
                s.build |= *x > 0;
            }
            if let Some(x) = gap_beats {
                if x.is_nan() || *x <= 0.0 {
                    return Some(Err(format!("a gap lasts some beats, more than none ({x})")));
                }
                (s.gap_beats, s.gap) = (x.min(64.0), true);
            }
            let said = format!("section {index} ({})", s.name);
            // its place in the takes last, so that layers set with it do not turn the takes off again
            match source {
                Some(at) => ludwie::take::place(bp, *index, *at, take.as_deref()).map(|p| format!("{said}: {p}")),
                None => Ok(said),
            }
        }
        Command::AddSection { after, kind, bars, like } => add_section(bp, *after, kind, *bars, like.as_deref()),
        Command::RemoveSection { index } => {
            if bp.form.len() <= 1 {
                Err("a song needs at least one section".into())
            } else if *index >= bp.form.len() {
                Err(format!("no section {index}"))
            } else {
                let s = bp.form.remove(*index);
                Ok(format!("removed {}", s.name))
            }
        }
        Command::MoveSection { from, to } => {
            if *from >= bp.form.len() || *to >= bp.form.len() {
                Err(format!("sections are 0..{}", bp.form.len()))
            } else {
                let s = bp.form.remove(*from);
                let name = s.name.clone();
                bp.form.insert(*to, s);
                Ok(format!("moved {name} to {to}"))
            }
        }
        Command::SplitSection { index, at } => split_section(bp, *index, *at),
        Command::ToggleLayer { section, layer } => match bp.form.get_mut(*section) {
            None => Err(format!("no section {section}")),
            Some(s) => match s.layers.iter().position(|l| l == layer) {
                Some(i) => {
                    s.layers.remove(i);
                    Ok(format!("{layer} off in {}", s.name))
                }
                None => {
                    s.layers.push(layer.clone());
                    Ok(format!("{layer} on in {}", s.name))
                }
            },
        },
        Command::SetDrumStep { lane, variant, step, velocity } => drum_step(bp, lane, variant, *step, *velocity),
        Command::SetFx { target, fx } => set_fx(bp, target, fx),
        Command::AddNotes { from, notes, sounds, name, role, style, request: _ } => {
            let notes: Vec<ludwie::theory::Note> =
                notes.iter().map(|n| ludwie::theory::Note { t: n.t, d: n.d, p: n.p, v: n.v, lock: None }).collect();
            let played = ludwie::take::Played {
                sounds: sounds.clone(),
                name: name.clone(),
                role: role.clone(),
                style: style.clone(),
            };
            ludwie::take::played(bp, from, &notes, &played)
        }
        Command::AddHits { from, hits, bars, variant, grid, start, beats } => {
            let struck: Vec<ludwie::take::Struck> =
                hits.iter().map(|h| ludwie::take::Struck { lane: h.lane.clone(), t: h.t, v: h.v }).collect();
            let o =
                ludwie::take::Pads { bars: *bars, variant: variant.clone(), grid: *grid, start: *start, beats: *beats };
            ludwie::take::hits(bp, from, &struck, &o)
        }
        _ => return None,
    })
}

/// the scratch a command asks for, on `bars` bars (1 when not given) of `track` from bar `bar`, or on the record recorded
/// off a microphone that `recording` holds (a WAV file in base64)
pub fn scratch(
    track: String,
    bar: u32,
    bars: Option<u32>,
    moves: &[ScratchMove],
    recording: Option<&str>,
) -> Result<ludwie::scratch::Take, String> {
    use base64::Engine;
    let recording = recording
        .map(|b| base64::engine::general_purpose::STANDARD.decode(b.trim()))
        .transpose()
        .map_err(|_| "the recording is no WAV file in base64".to_string())?;
    let moves =
        moves.iter().map(|m| ludwie::scratch::Move { t: m.t, at: m.at, fader: m.fader, press: m.press }).collect();
    Ok(ludwie::scratch::Take { track, bar, bars: bars.unwrap_or(1), moves, recording })
}

/// the most a song's title holds, in characters
const TITLE_MOST: usize = 120;

/// Song `bp` titled `title`, as it is written but for the spaces around it: a line of words, not none.
fn rename(bp: &mut Blueprint, title: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("a song's title has some words in it".into());
    }
    if title.chars().any(char::is_control) {
        return Err("a song's title is one line, without tabs".into());
    }
    if title.chars().count() > TITLE_MOST {
        return Err(format!("a song's title is {TITLE_MOST} characters at most"));
    }
    bp.title = title.to_string();
    Ok(format!("renamed the song to {title}"))
}

/// The section a new one of kind `k` after section `after` is set as: the one named `like`, else the song's nearest of
/// the kind (before `after` first), else the genre's own of the kind (its layers among the song's, its energy and
/// progression), else, for a bridge, a bridge of the song's own (`ludwie::form::new_bridge`: under its neighbours,
/// its drums thinned, on chords of its own), else section `after` at the kind's energy.
fn shaped(
    bp: &Blueprint,
    after: usize,
    k: SectionKind,
    bars: u32,
    like: Option<&str>,
) -> Result<Option<SectionSpec>, String> {
    if let Some(name) = like {
        return match bp.form.iter().find(|s| s.name == name) {
            Some(s) => Ok(Some(s.clone())),
            None => Err(format!("no section {name} to set the new one as")),
        };
    }
    let near = after.min(bp.form.len().saturating_sub(1));
    let before = bp.form[..(near + 1).min(bp.form.len())].iter().rev().find(|s| s.kind == k);
    if let Some(s) = before.or_else(|| bp.form.iter().skip(near + 1).find(|s| s.kind == k)) {
        return Ok(Some(s.clone()));
    }
    let mut spec = bp.form.get(near).cloned();
    // the song's genre as it plays it, a fusion's whole (whose second genre's drums its sections name)
    let written =
        ludwie::genres::get(&bp.genre).ok().and_then(|g| g.forms.iter().flatten().find(|s| s.kind == k).cloned());
    if written.is_none() && k == SectionKind::Bridge && !bp.form.is_empty() {
        return Ok(Some(ludwie::form::new_bridge(bp, near, bars)));
    }
    if let Some(s) = spec.as_mut() {
        s.energy = kind_energy(k);
        if let Some(w) = written {
            let ours = bp.layer_names();
            let layers: Vec<String> = w.layers.iter().filter(|l| ours.contains(l)).cloned().collect();
            if !layers.is_empty() {
                s.layers = layers;
            }
            (s.energy, s.prog, s.variant) = (w.energy, w.prog, w.variant);
        }
    }
    Ok(spec)
}

/// how much a section of kind `k` plays when nothing else says, as the studio shows a section added before the song
/// comes back
fn kind_energy(k: SectionKind) -> f32 {
    match k {
        SectionKind::Intro | SectionKind::Outro => 0.4,
        SectionKind::Break => 0.35,
        SectionKind::Bridge => 0.5,
        SectionKind::Verse => 0.55,
        SectionKind::Build => 0.6,
        SectionKind::Groove => 0.65,
        SectionKind::Hook => 0.85,
        SectionKind::Drop => 0.95,
    }
}

fn add_section(bp: &mut Blueprint, after: usize, kind: &str, bars: u32, like: Option<&str>) -> Result<String, String> {
    let k = section_kind(kind)?;
    let like = shaped(bp, after, k, bars, like)?;
    let mut spec = like.unwrap_or_else(|| SectionSpec {
        name: String::new(),
        kind: k,
        bars,
        energy: 0.7,
        prog: "A".into(),
        layers: bp.layer_names(),
        variant: "main".into(),
        filter_in: false,
        build: false,
        build_style: BuildStyle::Classic,
        build_amount: 0.5,
        build_bars: None,
        gap: false,
        gap_beats: 1.0,
        impact: false,
        fills: false,
        takes: Default::default(),
    });
    spec.kind = k;
    spec.bars = bars.clamp(1, 256);
    spec.build = k == SectionKind::Build;
    spec.impact = matches!(k, SectionKind::Drop);
    spec.gap = false;
    let without = ludwie::take::leave_out(bp, &mut spec);
    let mut i = 1;
    spec.name = kind.to_string();
    while bp.form.iter().any(|s| s.name == spec.name) {
        i += 1;
        spec.name = format!("{kind}{i}");
    }
    let at = (after + 1).min(bp.form.len());
    let name = spec.name.clone();
    bp.form.insert(at, spec);
    // a bridge's chords of its own, leading into the section after it
    let chords = ludwie::form::bridge_chords(bp);
    let own = chords.first().map(|(_, c)| format!(", on chords of its own ({})", c.join(" "))).unwrap_or_default();
    Ok(if without.is_empty() {
        format!("added {name} ({bars} bars) at {at}{own}")
    } else {
        format!(
            "added {name} ({bars} bars) at {at}{own}, without the takes ({}): the sections after it play what they \
             played",
            without.join(", ")
        )
    })
}

/// Section `index` in two, `at` bars into it: the first keeps its name, how it starts (its filter opening, its impact)
/// and its place in each take; the second, named for it (`verse_b`), plays each take on from where the section had
/// reached it, and keeps how it ends (its build-up, its gap). Each plays its progression from the first chord, as every
/// section does, which the answer says when the split falls inside a turn of it.
fn split_section(bp: &mut Blueprint, index: usize, at: u32) -> Result<String, String> {
    let n = bp.form.len();
    let Some(s) = bp.form.get(index) else { return Err(format!("no section {index} (there are {n})")) };
    if s.bars < 2 {
        return Err(format!("{} is a bar long: there is nothing to split", s.name));
    }
    if at == 0 || at >= s.bars {
        return Err(format!("{} is {} bars long: split it 1 to {} bars in", s.name, s.bars, s.bars - 1));
    }
    let beats = f64::from(at * ludwie::config::BEATS_PER_BAR);
    let mut second = s.clone();
    second.name = ludwie_api::split_name(&s.name, |n| bp.form.iter().any(|s| s.name == n));
    second.bars = s.bars - at;
    for place in second.takes.values_mut() {
        *place += beats;
    }
    (second.filter_in, second.impact) = (false, false);
    let first = &mut bp.form[index];
    first.bars = at;
    (first.build, first.gap) = (false, false);
    let turn =
        bp.harmony.progressions.get(&first.prog).map_or(0, |p| p.len() as u32) * bp.harmony.bars_per_chord.max(1);
    let (part, rest) = (ludwie_api::bars_said(at), ludwie_api::bars_said(second.bars));
    let said = format!("split {} {part} in: {} ({part}) and {} ({rest})", first.name, first.name, second.name);
    bp.form.insert(index + 1, second);
    Ok(match turn {
        t if t > 0 && !at.is_multiple_of(t) => format!("{said}, whose chords start again from the first"),
        _ => said,
    })
}

fn drum_step(bp: &mut Blueprint, lane: &str, variant: &str, step: usize, velocity: f32) -> Result<String, String> {
    let names: Vec<String> = bp.drums.iter().map(|d| d.name.clone()).collect();
    let l = bp
        .drums
        .iter_mut()
        .find(|d| d.name == lane)
        .ok_or(format!("no drum lane '{lane}' (lanes: {})", names.join(" ")))?;
    let steps = (l.pattern_bars * 16) as usize;
    if step >= steps {
        return Err(format!("{lane} has {steps} steps"));
    }
    let main = l.patterns.get("main").cloned().unwrap_or_default();
    let hits = l.patterns.entry(variant.to_string()).or_insert(main);
    let t = step as f64 * 0.25;
    // a step that still strikes keeps what its trig does
    let trig = hits.iter().find(|h| (h.t - t).abs() <= 1e-6).and_then(|h| h.trig);
    hits.retain(|h| (h.t - t).abs() > 1e-6);
    if velocity > 0.0 {
        hits.push(Hit { trig, ..Hit::new(t, velocity.min(1.0)) });
        hits.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap());
    }
    Ok(format!(
        "{lane} ({variant}) step {step}: {}",
        if velocity > 0.0 { format!("{velocity:.2}") } else { "off".into() }
    ))
}

/// replaces a chain of effects: a track's, a bus's, the master's, or the one effect a send feeds
fn set_fx(bp: &mut Blueprint, target: &str, fx: &[serde_json::Value]) -> Result<String, String> {
    let chain = fx
        .iter()
        .enumerate()
        .map(|(i, v)| serde_json::from_value(v.clone()).map_err(|e| format!("{target}'s effect {}: {e}", i + 1)))
        .collect::<Result<Vec<Effect>, String>>()?;
    let n = chain.len();
    match target.split_once(':') {
        Some(("track", name)) => {
            script::mix_of(bp, name).ok_or_else(|| format!("no track '{name}'"))?.fx = chain;
        }
        Some(("bus", name)) => {
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("a bus is named with letters, digits, - and _, not '{name}'"));
            }
            bp.mix.buses.insert(name.to_string(), chain);
        }
        Some(("send", which @ ("reverb" | "delay"))) => {
            let [one]: [Effect; 1] =
                chain.try_into().map_err(|_| format!("the {which} send feeds one effect, not {n}"))?;
            if which == "reverb" {
                bp.mix.reverb = one;
            } else {
                bp.mix.delay = one;
            }
        }
        None if target == "master" => bp.mix.master.fx = chain,
        _ => {
            return Err(format!(
                "'{target}' is no chain of effects: track:<name>, bus:<name>, master, send:reverb or send:delay"
            ));
        }
    }
    Ok(format!("{target}: {n} effect{}", if n == 1 { "" } else { "s" }))
}

/// a section kind by its name, or one of the names it also goes by (`breakdown`, `chorus`, `loop`, `middle_eight`)
pub fn section_kind(k: &str) -> Result<SectionKind, String> {
    Ok(match k {
        "intro" => SectionKind::Intro,
        "verse" => SectionKind::Verse,
        "build" => SectionKind::Build,
        "drop" => SectionKind::Drop,
        "break" | "breakdown" => SectionKind::Break,
        "hook" | "chorus" => SectionKind::Hook,
        "groove" | "loop" => SectionKind::Groove,
        "outro" => SectionKind::Outro,
        "bridge" | "middle_eight" => SectionKind::Bridge,
        other => {
            return Err(format!(
                "unknown section kind '{other}' (intro verse build drop break hook groove outro bridge)"
            ));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cmd(v: &serde_json::Value) -> Command {
        serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{v}: {e}"))
    }

    #[test]
    fn a_scratch_carries_the_recording_it_was_sent_as_its_bytes() {
        let moves = [ScratchMove { t: 0.0, at: 0.0, fader: 1.0, press: 0.0 }];
        let s = scratch("mic".into(), 0, None, &moves, Some("UklGRg==")).unwrap();
        assert_eq!((s.recording.as_deref(), s.bars), (Some(&b"RIFF"[..]), 1));
        assert_eq!(scratch("kick".into(), 2, Some(2), &moves, None).unwrap().recording, None);
        let e = scratch("mic".into(), 0, None, &moves, Some("not base64!")).unwrap_err();
        assert!(e.contains("no WAV file in base64"), "{e}");
    }

    fn song() -> Blueprint {
        let g = ludwie::genres::get("house").unwrap();
        ludwie::compose::generate(&g, 3, &ludwie::compose::Options::default(), None)
    }

    #[test]
    fn every_edit_is_made_one_way_and_nothing_else_is_an_edit() {
        let bp = song();
        let edits = [
            json!({"cmd": "set_tempo", "bpm": 120}),
            json!({"cmd": "set_key", "key": "A minor"}),
            json!({"cmd": "set_swing", "swing": 0.1}),
            json!({"cmd": "set_progression", "name": "A", "chords": ["i", "VI"]}),
            json!({"cmd": "set_drum_pattern", "lane": "kick", "variant": "main", "steps": "x..."}),
            json!({"cmd": "set_part", "name": "bass", "density": 0.5, "reseed": true}),
            json!({"cmd": "swap_sound", "track": "bass"}),
            json!({"cmd": "generate_track", "what": "bass", "genre": "reggae"}),
            json!({"cmd": "vary_track", "track": "bass"}),
            json!({"cmd": "add_track", "name": "lead2", "kind": "part", "role": "lead"}),
            json!({"cmd": "remove_track", "name": "arp"}),
            json!({"cmd": "set_notes", "part": "bass", "prog": "A", "notes": [{"t": 0.0, "d": 1.0, "p": 36}]}),
            json!({"cmd": "set_mix", "track": "kick", "level_db": -3.0}),
            json!({"cmd": "set_lane", "lane": "kick", "length": 12}),
            json!({"cmd": "set_trig", "lane": "kick", "variant": "main", "step": 0, "trig": {"prob": 0.5}}),
            json!({"cmd": "run_script", "code": "tempo(100);"}),
            json!({"cmd": "set_section", "index": 0, "energy": 0.5}),
            json!({"cmd": "add_section", "after": 0, "kind": "break", "bars": 8}),
            json!({"cmd": "remove_section", "index": 1}),
            json!({"cmd": "move_section", "from": 0, "to": 1}),
            json!({"cmd": "split_section", "index": 0, "at": 2}),
            json!({"cmd": "toggle_layer", "section": 0, "layer": "kick"}),
            json!({"cmd": "set_drum_step", "lane": "kick", "variant": "main", "step": 0, "velocity": 0.8}),
            json!({"cmd": "set_fx", "target": "master", "fx": []}),
        ];
        for v in &edits {
            let c = cmd(v);
            let (by_script, by_change) = (script(&c, Some(&bp), 1).is_some(), change(&c, &mut bp.clone(), 1).is_some());
            assert!(by_script != by_change, "{v}: a script {by_script}, a change {by_change}");
        }
        for v in [json!({"cmd": "new_song", "genre": "house"}), json!({"cmd": "render"}), json!({"cmd": "undo"})] {
            let c = cmd(&v);
            assert!(script(&c, Some(&bp), 1).is_none() && change(&c, &mut bp.clone(), 1).is_none(), "{v} is no edit");
        }
    }

    #[test]
    fn a_section_added_plays_none_of_the_takes_and_the_sections_after_it_play_what_they_played() {
        let mut bp = song();
        let from = bp.form[0].name.clone();
        let beats: f64 = bp.form.iter().map(|s| f64::from(s.bars) * 4.0).sum();
        let (path, secs) = (std::path::Path::new("/takes/vox.flac"), beats * 60.0 / bp.bpm);
        ludwie::take::add(&mut bp, path, secs, &from, Some("vox"), Some("vocal")).unwrap();
        let clips = |bp: &Blueprint| -> Vec<(f64, f64, f64)> {
            let p = ludwie::compose::arrange(bp);
            p.tracks.iter().find(|t| t.name == "vox").unwrap().clips.iter().map(|c| (c.t, c.d, c.offset)).collect()
        };
        assert_eq!(clips(&bp), [(0.0, beats, 0.0)], "all of it, from the first section on");
        // a song saved before sections kept their places of the take does the same
        let mut old = bp.clone();
        for s in &mut old.form {
            s.takes.clear();
        }
        let first = f64::from(bp.form[0].bars) * 4.0;
        let add = cmd(&json!({"cmd": "add_section", "after": 0, "kind": "break", "bars": 4}));
        for bp in [&mut bp, &mut old] {
            let said = change(&add, bp, 1).unwrap().unwrap();
            assert!(said.contains("without the takes (vox)"), "{said}");
            assert!(!bp.form[1].layers.iter().any(|l| l == "vox"), "{:?}", bp.form[1].layers);
            assert_eq!(clips(bp), [(0.0, first, 0.0), (first + 16.0, beats - first, first)], "to the take's end");
        }
        // the break set to play the take from its third bar, the rest as they were
        let set = cmd(&json!({"cmd": "set_section", "index": 1, "source": 2.0}));
        let said = change(&set, &mut bp, 1).unwrap().unwrap();
        assert!(said.ends_with("plays vox from bar 3"), "{said}");
        let c = clips(&bp);
        assert!(c.contains(&(first, 16.0, 8.0)) && c.contains(&(first + 16.0, beats - first, first)), "{c:?}");
        let alone = cmd(&json!({"cmd": "set_section", "index": 1, "take": "vox"}));
        assert!(change(&alone, &mut bp, 1).unwrap().unwrap_err().contains("give the source too"));
    }

    #[test]
    fn a_section_added_is_set_as_the_songs_own_of_its_kind_or_as_the_genre_writes_it() {
        let mut bp = song();
        let brk = bp.form.iter().find(|s| s.kind == SectionKind::Break).cloned().expect("a house song has a break");
        let drop_at = bp.form.iter().position(|s| s.kind == SectionKind::Drop).expect("and a drop");
        // a break added after the drop plays as the song's break does, not as the drop
        let add = cmd(&json!({"cmd": "add_section", "after": drop_at, "kind": "break", "bars": 8}));
        change(&add, &mut bp, 1).unwrap().unwrap();
        let new = &bp.form[drop_at + 1];
        assert_eq!((new.kind, &new.layers, new.energy), (SectionKind::Break, &brk.layers, brk.energy));
        // as a section named
        let intro = bp.form[0].clone();
        let like = cmd(&json!({"cmd": "add_section", "after": 0, "kind": "groove", "bars": 4, "like": intro.name}));
        change(&like, &mut bp, 1).unwrap().unwrap();
        assert_eq!((bp.form[1].kind, &bp.form[1].layers, bp.form[1].bars), (SectionKind::Groove, &intro.layers, 4));
        let none = cmd(&json!({"cmd": "add_section", "after": 0, "kind": "groove", "bars": 4, "like": "no such"}));
        assert!(change(&none, &mut bp, 1).unwrap().unwrap_err().contains("no section no such"));
        // a kind the song has none of, which the genre writes: its layers among the song's, its energy
        let mut bare = song();
        bare.form.retain(|s| s.kind != SectionKind::Break);
        let drop_at = bare.form.iter().position(|s| s.kind == SectionKind::Drop).unwrap();
        let g = ludwie::genres::get("house").unwrap();
        let written = g.forms.iter().flatten().find(|s| s.kind == SectionKind::Break).unwrap().clone();
        let add = cmd(&json!({"cmd": "add_section", "after": drop_at, "kind": "break", "bars": 8}));
        change(&add, &mut bare, 1).unwrap().unwrap();
        let new = &bare.form[drop_at + 1];
        let ours = bare.layer_names();
        let expected: Vec<String> = written.layers.iter().filter(|l| ours.contains(l)).cloned().collect();
        assert_eq!((&new.layers, new.energy), (&expected, written.energy), "as house writes a break");
        assert!(new.energy < bare.form[drop_at].energy, "under the drop it follows");
        // and one it does not write either: as the section before, at the kind's energy
        let verse = cmd(&json!({"cmd": "add_section", "after": 0, "kind": "verse", "bars": 8}));
        change(&verse, &mut bare, 1).unwrap().unwrap();
        assert_eq!((bare.form[1].kind, bare.form[1].energy), (SectionKind::Verse, 0.55));
    }

    #[test]
    fn a_bridge_added_plays_chords_of_its_own_under_its_neighbours_and_another_plays_as_it_does() {
        let mut bp = song();
        let drop_at = bp.form.iter().position(|s| s.kind == SectionKind::Drop).expect("a house song has a drop");
        let add = cmd(&json!({"cmd": "add_section", "after": drop_at, "kind": "bridge", "bars": 8}));
        let said = change(&add, &mut bp, 1).unwrap().unwrap();
        let new = bp.form[drop_at + 1].clone();
        assert_eq!((new.kind, new.name.as_str(), new.prog.as_str()), (SectionKind::Bridge, "bridge", "bridge"));
        let chords = bp.harmony.progressions.get("bridge").expect("chords of its own").clone();
        assert!(said.contains(&format!("on chords of its own ({})", chords.join(" "))), "{said}");
        // 0.15 under the quieter of the sections around it
        let around = bp.form[drop_at].energy.min(bp.form.get(drop_at + 2).map_or(1.0, |s| s.energy));
        assert_eq!(new.energy, (around - 0.15).clamp(0.2, 0.55));
        assert!(new.energy < bp.form[drop_at].energy, "under the drop before it");
        // a second, by another of its names, plays as the song's bridge does, on the same chords
        let again = cmd(&json!({"cmd": "add_section", "after": 0, "kind": "middle_eight", "bars": 8}));
        let said = change(&again, &mut bp, 1).unwrap().unwrap();
        assert!(!said.contains("chords of its own"), "{said}");
        assert_eq!(
            (bp.form[1].kind, &bp.form[1].layers, &bp.form[1].prog),
            (SectionKind::Bridge, &new.layers, &new.prog)
        );
        assert_eq!(bp.harmony.progressions["bridge"], chords);
    }

    #[test]
    fn a_sections_build_up_stacks_styles_and_takes_its_bars_and_its_gap_its_beats() {
        let mut bp = song();
        let set = cmd(
            &json!({"cmd": "set_section", "index": 1, "build_style": "roll+riser", "build_bars": 4, "gap_beats": 2}),
        );
        change(&set, &mut bp, 1).unwrap().unwrap();
        let s = &bp.form[1];
        assert_eq!((s.build_style.name(), s.build, s.build_bars), ("roll+riser".to_string(), true, Some(4)));
        assert_eq!((s.gap, s.gap_beats), (true, 2.0));
        // none: each part its own length again
        let back = cmd(&json!({"cmd": "set_section", "index": 1, "build_bars": 0}));
        change(&back, &mut bp, 1).unwrap().unwrap();
        assert_eq!(bp.form[1].build_bars, None);
        let none = cmd(&json!({"cmd": "set_section", "index": 1, "gap_beats": 0}));
        assert!(change(&none, &mut bp, 1).unwrap().unwrap_err().contains("a gap lasts some beats"));
        let wrong = cmd(&json!({"cmd": "set_section", "index": 1, "build_style": "roll+swirl"}));
        assert!(change(&wrong, &mut bp, 1).unwrap().unwrap_err().contains("no build-up 'swirl'"));
    }

    #[test]
    fn a_song_renamed_takes_the_title_written_one_line_of_words() {
        let mut bp = song();
        let said =
            change(&cmd(&json!({"cmd": "rename_song", "title": "  Glass Garden  "})), &mut bp, 1).unwrap().unwrap();
        assert_eq!((said.as_str(), bp.title.as_str()), ("renamed the song to Glass Garden", "Glass Garden"));
        for (bad, says) in [("", "some words"), ("one\ttwo", "one line"), (&"x".repeat(121)[..], "120 characters")] {
            let e = change(&cmd(&json!({"cmd": "rename_song", "title": bad})), &mut bp, 1).unwrap().unwrap_err();
            assert!(e.contains(says), "{bad}: {e}");
        }
        assert_eq!(bp.title, "Glass Garden");
    }

    #[test]
    fn a_section_added_to_a_fusion_is_set_as_the_fusion_writes_it_its_drums_with_it() {
        // a fusion of trip hop and idm, idm's drums under it, with no verse
        let g = ludwie::genres::get("trip_hop+idm").unwrap();
        let mut bp = ludwie::compose::generate(&g, 5, &ludwie::compose::Options::default(), None);
        bp.form.retain(|s| s.kind != SectionKind::Verse);
        let written = g.forms.iter().flatten().find(|s| s.kind == SectionKind::Verse).unwrap().clone();
        let add = cmd(&json!({"cmd": "add_section", "after": 0, "kind": "verse", "bars": 8}));
        change(&add, &mut bp, 1).unwrap().unwrap();
        let new = &bp.form[1];
        let ours = bp.layer_names();
        let expected: Vec<String> = written.layers.iter().filter(|l| ours.contains(l)).cloned().collect();
        assert_eq!((new.kind, &new.layers), (SectionKind::Verse, &expected), "as the fusion writes a verse");
        let drums: Vec<&str> = bp.drums.iter().map(|d| d.name.as_str()).collect();
        assert!(new.layers.iter().any(|l| drums.contains(&l.as_str())), "its drums in it: {:?}", new.layers);
    }

    #[test]
    fn a_section_split_plays_on_as_it_played_each_take_from_where_the_section_had_reached_it() {
        let mut bp = song();
        let from = bp.form[0].name.clone();
        let beats: f64 = bp.form.iter().map(|s| f64::from(s.bars) * 4.0).sum();
        let (path, secs) = (std::path::Path::new("/takes/vox.flac"), beats * 60.0 / bp.bpm);
        ludwie::take::add(&mut bp, path, secs, &from, Some("vox"), Some("vocal")).unwrap();
        // where in the take the middle of each beat of the song plays from
        let heard = |bp: &Blueprint| -> Vec<Option<f64>> {
            let p = ludwie::compose::arrange(bp);
            let clips = &p.tracks.iter().find(|t| t.name == "vox").unwrap().clips;
            (0..beats as usize)
                .map(|b| b as f64 + 0.5)
                .map(|b| clips.iter().find(|c| (c.t..c.t + c.d).contains(&b)).map(|c| b - c.t + c.offset))
                .collect()
        };
        // a section longer than a turn of its chords, to split inside one and after one
        let turn_of = |s: &ludwie::model::SectionSpec| {
            bp.harmony.progressions[&s.prog].len() as u32 * bp.harmony.bars_per_chord.max(1)
        };
        let i =
            bp.form.iter().position(|s| turn_of(s) > 1 && turn_of(s) < s.bars).expect("a section longer than a turn");
        let s = bp.form[i].clone();
        let turn = turn_of(&s);
        let split = |bp: &mut Blueprint, index: usize, at: u32| {
            change(&cmd(&json!({"cmd": "split_section", "index": index, "at": at})), bp, 1).unwrap()
        };
        let mut halves = bp.clone();
        let said = split(&mut halves, i, turn).unwrap();
        let (n, rest) = (&s.name, s.bars - turn);
        let (part, after) = (ludwie_api::bars_said(turn), ludwie_api::bars_said(rest));
        assert_eq!(said, format!("split {n} {part} in: {n} ({part}) and {n}_b ({after})"));
        let names: Vec<(&str, u32)> = halves.form[i..i + 2].iter().map(|s| (s.name.as_str(), s.bars)).collect();
        assert_eq!(names, [(n.as_str(), turn), (format!("{n}_b").as_str(), rest)]);
        assert_eq!(halves.form.len(), bp.form.len() + 1);
        assert_eq!(heard(&halves), heard(&bp), "the take plays on as it played");
        let inside = split(&mut bp.clone(), i, 1).unwrap();
        assert!(inside.ends_with(", whose chords start again from the first"), "{inside}");
        // the first starts as the section started, the second ends as it ended
        let mut marked = bp.clone();
        let m = &mut marked.form[i];
        (m.filter_in, m.impact, m.build, m.gap) = (true, true, true, true);
        split(&mut marked, i, turn).unwrap();
        let (a, b) = (&marked.form[i], &marked.form[i + 1]);
        assert_eq!((a.filter_in, a.impact, a.build, a.gap), (true, true, false, false));
        assert_eq!((b.filter_in, b.impact, b.build, b.gap), (false, false, true, true));
        // a part split again is named on from its letter
        let again = split(&mut halves, i + 1, 1).unwrap();
        assert!(again.contains(&format!("{n}_b (1 bar) and {n}_c ({})", ludwie_api::bars_said(rest - 1))), "{again}");
        for (index, at, why) in [(i, 0, "split it 1 to"), (i, s.bars, "split it 1 to"), (99, 1, "no section 99")] {
            let e = split(&mut bp.clone(), index, at).unwrap_err();
            assert!(e.contains(why), "{index} at {at}: {e}");
        }
        let mut short = bp.clone();
        short.form[i].bars = 1;
        assert!(split(&mut short, i, 1).unwrap_err().contains("is a bar long"));
    }

    #[test]
    fn a_quick_fix_is_made_of_the_verdict_as_it_stands_and_one_it_has_not_is_refused() {
        use ludwie_api::{QuickFixView, VerdictView};
        let mut bp = song();
        let part = bp.parts[0].name.clone();
        let before = script::mix_of(&mut bp, &part).unwrap().level_db;
        let level = format!("level:{part}-");
        let v = VerdictView {
            issues: vec![
                (0.4, format!("{part} is 4.0 dB quieter than its level"), level.clone()),
                (0.3, "dull 4-8 kHz".into(), "band:presence-".into()),
                (0.2, "a drop too quiet".into(), "form".into()),
            ],
            measures: vec![(format!("level_{part}_off_db"), -4.0), ("band_presence_off_db".into(), -2.0)],
            fixes: vec![
                QuickFixView { target: level.clone(), label: String::new() },
                QuickFixView { target: "band:presence-".into(), label: String::new() },
            ],
            ..Default::default()
        };
        let said = quick_fix(&v, &mut bp, Some(&level), false).unwrap();
        assert!(said.starts_with(&format!("quick fix: '{part}' 4.0 dB up")), "{said}");
        assert_eq!(script::mix_of(&mut bp, &part).unwrap().level_db, before + 4.0);
        let err = quick_fix(&v, &mut bp, Some("form"), false).unwrap_err();
        assert!(err.starts_with("That issue has no quick fix (form)") && err.contains("band:presence-"), "{err}");
        let stale = quick_fix(&v, &mut bp, None, true).unwrap_err();
        assert!(stale.starts_with("The verdict is of the song before its last change."), "{stale}");
        let all = quick_fix(&v, &mut bp, None, false).unwrap();
        assert!(all.starts_with("quick fixes:") && all.contains("presence"), "{all}");
        let none = VerdictView { fixes: Vec::new(), ..v };
        let err = quick_fix(&none, &mut bp, Some("form"), false).unwrap_err();
        assert!(err.starts_with("The critic found nothing one change fixes"), "{err}");
        let err = quick_fix(&none, &mut bp, None, false).unwrap_err();
        assert!(err.starts_with("The critic found nothing one change fixes"), "{err}");
    }

    #[test]
    fn a_mix_edit_is_the_line_a_person_would_write_and_runs_as_one() {
        let bp = song();
        let set = json!({"cmd": "set_mix", "track": "bass", "level_db": 2.0, "drive_db": 12.0, "muted": true});
        let s = script(&cmd(&set), Some(&bp), 1).unwrap().unwrap();
        assert_eq!(s.code, r#"mix("bass", #{ level: 2, drive: 12, mute: true })"#);
        let mut out = ludwie::script::run(&s.code, Some(bp), None).unwrap().bp.unwrap();
        let m = script::mix_of(&mut out, "bass").unwrap();
        assert_eq!((m.level_db, m.drive_db, m.mute), (2.0, 12.0, true));
    }

    #[test]
    fn a_stacked_bass_swaps_the_sound_it_is_heard_by_and_keeps_its_sub_and_its_grit() {
        let g = ludwie::genres::get("future_bass").unwrap();
        let bp = ludwie::compose::generate(&g, 1, &ludwie::compose::Options::default(), None);
        let layers = |bp: &Blueprint| match &bp.parts.iter().find(|p| p.name == "bass").unwrap().sound {
            Sound::Rack { layers } => layers.clone(),
            s => panic!("future bass stacks its bass, not {}", s.describe()),
        };
        let from = ludwie::swap::playing(&bp, "bass").unwrap();
        let s = script(&cmd(&json!({"cmd": "swap_sound", "track": "bass"})), Some(&bp), 1).unwrap().unwrap();
        assert!(s.code.starts_with(r#"rack("bass", ["#), "{}", s.code);
        let out = ludwie::script::run(&s.code, Some(bp.clone()), None).unwrap().bp.unwrap();
        let to = ludwie::swap::playing(&out, "bass").unwrap();
        assert_eq!(s.label, Some(format!("bass: {from} → {to}")));
        let (was, now) = (layers(&bp), layers(&out));
        assert_eq!(now.len(), was.len());
        for (a, b) in was.iter().zip(&now) {
            assert_eq!(
                (a.band, a.level_db, a.duck, a.transpose, &a.fx),
                (b.band, b.level_db, b.duck, b.transpose, &b.fx)
            );
        }
        let ids: Vec<Option<String>> = now.iter().map(|l| ludwie::palette::identity(&l.sound)).collect();
        let on = Some(ludwie::swap::identity(&to));
        assert_eq!(ids, [Some("synth:sub_bass".to_string()), on.clone(), on]);
    }

    #[test]
    fn a_track_named_as_one_the_song_has_or_not_as_one_word_is_refused() {
        let bp = song();
        let add = |name: &str| script(&cmd(&json!({"cmd": "add_track", "name": name, "kind": "part"})), Some(&bp), 1);
        assert!(add("bass").unwrap().unwrap_err().contains("already has a track 'bass'"));
        assert!(add("two words").unwrap().unwrap_err().contains("one word"));
        assert_eq!(add("lead2").unwrap().unwrap().code, r#"part("lead2", #{  })"#);
    }

    #[test]
    fn a_layer_toggled_twice_is_as_it_was() {
        let bp = song();
        let toggle = cmd(&json!({"cmd": "toggle_layer", "section": 0, "layer": "kick"}));
        let mut b = bp.clone();
        let first = change(&toggle, &mut b, 1).unwrap().unwrap();
        assert_ne!(b.form[0].layers, bp.form[0].layers, "{first}");
        change(&toggle, &mut b, 1).unwrap().unwrap();
        let (mut was, mut is) = (bp.form[0].layers.clone(), b.form[0].layers.clone());
        was.sort();
        is.sort();
        assert_eq!(is, was);
    }
}
