//! Edits and commands: every `Command` of the API, run against the session.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ludwie::compose::{self, Options};
use ludwie::model::*;
use ludwie::theory::scale::Key;
use ludwie::{analysis, audio, config, export, genres, script, song, take};
use ludwie_api::*;

use super::{App, no, now_seed, ok};
use ludwie_session::history::{History, OpId};
pub use ludwie_session::listen::{Remade, analysis_text, groove_name, sampling};

/// What a remake is asked for: its genre (else the song's, else house), its seed and tempo, how it is built on the
/// recording, and the ticket a stop names it by (the studio's own: `Command::StopRemake`)
pub(crate) struct RemakeAsk {
    pub(crate) genre: Option<String>,
    pub(crate) seed: Option<u64>,
    pub(crate) bpm: Option<f64>,
    pub(crate) how: Remade,
    pub(crate) ticket: Option<u64>,
}
use ludwie_session::{edit, listen, views};

/// the largest project the studio may send to open, as large as a file it reads
pub const MAX_PROJECT: usize = 300 << 20;

/// the export format that is the song itself, as a project file to open in ludwie anywhere (`App::project_file`)
pub const PROJECT_FORMAT: &str = "project";

/// the parts notes played on a keyboard can make, as a take asked for may be
const PART_ROLES: &[&str] = &["keys", "lead", "chords", "pad", "arp", "bass"];

impl App {
    pub(super) fn commit(self: &Arc<Self>, bp: Option<Blueprint>, msg: String) -> Reply {
        let label = msg.lines().next().unwrap_or("").to_string();
        self.commit_as(bp, msg, label)
    }

    /// commit a new song; `label` is what undo will say it takes back
    pub(super) fn commit_as(self: &Arc<Self>, bp: Option<Blueprint>, msg: String, label: String) -> Reply {
        self.commit_with(bp, msg, label, false)
    }

    /// commit another song in the song's place (a new one, one opened, a recording remade), the whole song the change
    /// the history records (`History::commit_song`)
    pub(super) fn commit_song(self: &Arc<Self>, bp: Option<Blueprint>, msg: String) -> Reply {
        let label = msg.lines().next().unwrap_or("").to_string();
        self.commit_with(bp, msg, label, true)
    }

    fn commit_with(self: &Arc<Self>, bp: Option<Blueprint>, msg: String, label: String, whole: bool) -> Reply {
        let v = self.update(|s| {
            let old = std::mem::replace(&mut s.bp, bp);
            if whole {
                s.history.commit_song(old, &s.bp, &label);
            } else {
                s.history.commit(old, &s.bp, &label);
            }
            // the meters keep the last render's readings until the next render lands (the UI marks them stale)
            s.view = s.bp.as_ref().map(|b| views::song(b, &s.loudness));
            s.say(msg.clone());
            s.version + 1
        });
        self.after_change();
        ok(msg, v)
    }

    /// A song opened with its history (`history.jsonl` beside it): the history it was saved with takes the place of
    /// the session's, undo and redo as they were, and opening it is no change of its own.
    fn reopen(self: &Arc<Self>, bp: Blueprint, log: &str, msg: String) -> Reply {
        // the song the copy held is no longer open
        self.forget_copy();
        let v = self.update(|s| {
            let bp = Some(bp);
            s.history = History::open(log, &bp);
            s.bp = bp;
            s.view = s.bp.as_ref().map(|b| views::song(b, &s.loudness));
            s.say(msg.clone());
            s.version + 1
        });
        self.after_change();
        ok(msg, v)
    }

    pub(super) fn after_change(self: &Arc<Self>) {
        {
            let mut s = self.lock();
            s.song_version = s.version;
        }
        if self.auto_render.load(Ordering::Relaxed) {
            self.start_render(false, Duration::from_millis(200));
        }
    }

    /// edit the current song with a function; no change, no new version
    pub(super) fn edit_with(self: &Arc<Self>, f: impl FnOnce(&mut Blueprint) -> Result<String, String>) -> Reply {
        let _g = self.edit.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mut bp) = self.blueprint() else { return no("no song yet: start one with new_song", self.version()) };
        let before = bp.clone();
        match f(&mut bp).and_then(|msg| bp.check_size().map(|_| msg)) {
            Ok(msg) if bp != before => self.commit(Some(bp), msg),
            Ok(_) => ok("nothing changed", self.version()),
            Err(e) => no(e, self.version()),
        }
    }

    /// Edits made as one (`Command::Together`): each as it is made alone, on the song as the ones before left it, and
    /// committed once, as one change undo calls `said`. No other edit comes between them, and when one fails, none is
    /// made.
    fn together(self: &Arc<Self>, said: String, commands: Vec<Command>) -> Reply {
        let _g = self.edit.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mut bp) = self.blueprint() else { return no("no song yet: start one with new_song", self.version()) };
        let before = bp.clone();
        let (lib, roots) = (self.lib.clone(), self.roots.clone());
        let run = |code: &str, bp: Blueprint| {
            script::run_with(code, Some(bp), lib.clone(), roots.clone())
                .map_err(|e| e.to_string())?
                .bp
                .ok_or_else(|| "the script left no song".to_string())
        };
        match edit::together(&commands, &mut bp, now_seed(), run) {
            Err(e) => no(format!("{said}: none of it made, as {e}"), self.version()),
            Ok(()) if bp == before => ok("nothing changed", self.version()),
            Ok(()) => {
                bp.lineage.push(said.clone());
                self.commit_as(Some(bp), said.clone(), said)
            }
        }
    }

    /// an edit of the song, as `ludwie_session::edit` makes it: a script run on it, or a change in place
    fn edit(self: &Arc<Self>, c: &Command) -> Reply {
        let seed = now_seed();
        match edit::script(c, self.blueprint().as_ref(), seed) {
            Some(Ok(s)) => self.run_script(&s.code, s.label),
            Some(Err(e)) => no(e, self.version()),
            None => self
                .edit_with(|bp| edit::change(c, bp, seed).unwrap_or_else(|| Err("that is no edit of the song".into()))),
        }
    }

    /// run a script on the current song (or on none: the script starts one)
    pub fn run_script(self: &Arc<Self>, code: &str, what: Option<String>) -> Reply {
        let _g = self.edit.lock().unwrap_or_else(|e| e.into_inner());
        let before = self.blueprint();
        match script::run_with(code, before.clone(), self.lib.clone(), self.roots.clone()) {
            Ok(out) => {
                let mut log = out.log.join("\n");
                if out.bp == before {
                    if log.is_empty() {
                        log = "ran; nothing changed".into();
                    }
                    let v = self.update(|s| {
                        s.say(log.clone());
                        s.version + 1
                    });
                    return ok(log, v);
                }
                let mut bp = out.bp;
                let label = what.clone().unwrap_or_else(|| {
                    let first =
                        code.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("//")).unwrap_or("");
                    format!(
                        "script: {}{}",
                        first.chars().take(80).collect::<String>(),
                        if code.lines().count() > 1 { " …" } else { "" }
                    )
                });
                if let Some(b) = bp.as_mut() {
                    b.lineage.push(label.clone());
                }
                let msg = if log.is_empty() { label.clone() } else { log };
                self.commit_as(bp, msg, label)
            }
            Err(e) => {
                let v = self.update(|s| {
                    s.say(format!("script error: {e}"));
                    s.version + 1
                });
                no(e, v)
            }
        }
    }

    pub fn command(self: &Arc<Self>, c: Command) -> Reply {
        // an edit it makes is recorded as it (a job's, which comes after it is answered, is not)
        let name = serde_json::to_value(&c).ok().and_then(|v| v["cmd"].as_str().map(str::to_string));
        self.lock().history.doing(name);
        let reply = self.run(c);
        self.lock().history.doing(None);
        reply
    }

    fn run(self: &Arc<Self>, c: Command) -> Reply {
        let v = self.version();
        let c = match self.from_library(c) {
            Ok(c) => c,
            Err(e) => return no(e, v),
        };
        match c {
            Command::NewSong { genre, seed, bpm, key, loops, sampled, sample_search, complexity } => {
                let g = match genres::get(&genre) {
                    Ok(g) => g,
                    Err(e) => {
                        return no(
                            format!(
                                "{e}; genres: {}",
                                self.genres.iter().map(|g| g.name.clone()).collect::<Vec<_>>().join(", ")
                            ),
                            v,
                        );
                    }
                };
                let key = match key.map(|k| Key::parse(&k).ok_or(k)).transpose() {
                    Ok(k) => k,
                    Err(k) => return no(format!("cannot read key '{k}' (try \"A minor\", \"F#m\", \"Eb\")"), v),
                };
                if let Some(c) = complexity.filter(|c| !(0.0..=1.0).contains(c)) {
                    return no(format!("a complexity is from 0 (sparse) to 1 (layered), not {c}"), v);
                }
                let seed = seed.unwrap_or_else(now_seed);
                let sample_search = sample_search.as_deref().and_then(ludwie::sampling::words);
                let opts = Options {
                    bpm,
                    key,
                    family: loops && self.lib.is_some(),
                    sampled,
                    sample_search,
                    complexity,
                    ..Default::default()
                };
                let on = ludwie::sampling::sampled(&g, opts.sampled, opts.sample_search.as_deref());
                if let Some(wanted) = self.samples_wanted(&g, &opts) {
                    if let Err(busy) = self.take_slot(&format!("sampling for {}", g.name)) {
                        return busy;
                    }
                    // a song is newer once it is taken on: one turned away as busy is not
                    let asked = self.new_songs.fetch_add(1, Ordering::Relaxed) + 1;
                    let msg = format!(
                        "sampling for a {} song first: {wanted}, from free libraries under CC0, public domain or CC BY",
                        g.name
                    );
                    self.update(|s| s.say(msg.clone()));
                    self.spawn_job(move |app| app.sampled_song_job(g, seed, opts, asked));
                    return ok(msg, self.version());
                }
                self.new_songs.fetch_add(1, Ordering::Relaxed);
                let lib = if on { &self.samples_lib } else { &self.lib };
                let _g = self.edit.lock().unwrap_or_else(|e| e.into_inner());
                let bp = compose::generate(&g, seed, &opts, lib.as_deref().map(|l| l as &dyn compose::Library));
                let msg = format!(
                    "new song: {} — {} at {:.0} BPM in {} (seed {seed})",
                    bp.title,
                    bp.genre,
                    bp.bpm,
                    bp.key.name()
                );
                self.unfiled();
                self.commit_song(Some(bp), msg)
            }
            Command::RequestTake { from, role, name, note } => self.request_take(from, role, name, note),
            Command::Play { section, bar, stop } => self.play(section, bar, stop),
            Command::RequestPitchCheck { low, high, note } => self.request_pitch_check(low, high, note),
            Command::CancelPitchCheck { id } => match self.try_update(|s| match &mut s.pitch_check {
                Some((_, c)) if c.id == id && c.status == TakeStatus::Waiting => {
                    c.status = TakeStatus::Cancelled;
                    s.say(format!("the pitch check will not be sung (check {id})"));
                    Ok(())
                }
                Some((_, c)) if c.id == id => Err(format!("pitch check {id} is answered already")),
                _ => Err(format!("no pitch check {id}")),
            }) {
                Ok(()) => ok(format!("pitch check {id}: not now, then"), self.version()),
                Err(e) => no(e, v),
            },
            Command::CancelTakeRequest { id } => match self.try_update(|s| match &mut s.take_request {
                Some(r) if r.id == id && r.status == TakeStatus::Waiting => {
                    r.status = TakeStatus::Cancelled;
                    let said = format!("the take asked for from {} will not be recorded (request {id})", r.from);
                    s.say(said);
                    Ok(())
                }
                Some(r) if r.id == id => Err(format!("request {id} is answered already")),
                _ => Err(format!("no take request {id}")),
            }) {
                Ok(()) => ok(format!("request {id}: no take, then"), self.version()),
                Err(e) => no(e, v),
            },
            Command::ChatSay { text } => match self.try_update(|s| {
                let id = s.chat.say(None, &text, None)?;
                if let Some((_, a)) = &s.agent {
                    a.prompt(text.trim());
                }
                Ok::<_, String>(id)
            }) {
                Ok(id) => ok(format!("said as message {id}"), self.version()),
                Err(e) => no(e, v),
            },
            Command::ChatAnswer { text, from, reply_to } => {
                let from = from.filter(|f| !f.trim().is_empty()).unwrap_or_else(|| "an assistant".into());
                match self.try_update(|s| s.chat.say(Some(from), &text, reply_to)) {
                    Ok(id) => ok(format!("said as message {id}"), self.version()),
                    Err(e) => no(e, v),
                }
            }
            Command::ChatListen { from, seconds } => {
                let from = from.filter(|f| !f.trim().is_empty()).unwrap_or_else(|| "an assistant".into());
                let wait = Duration::from_secs(seconds.unwrap_or(50).clamp(1, 300));
                let v = self.update(|s| {
                    s.chat.listen(from.clone(), wait);
                    s.version + 1
                });
                ok(format!("{from} listens for {} s", wait.as_secs()), v)
            }
            Command::ClearChat => {
                let v = self.update(|s| {
                    s.chat.clear();
                    s.version + 1
                });
                ok("the chat is cleared", v)
            }
            Command::Load { path } => self.load(Path::new(&path)),
            Command::Recover { keep } => self.recover(keep),
            Command::DropCopy {} => {
                // taken away while the copy is held, as keep_copy writes it; and the song as it is now marked as
                // needing no copy, so that the timer's next copy does not bring the changes let go of back (a change
                // after this one is copied again)
                if let Some(copy) = self.copy.get() {
                    let _held = copy.hold();
                    copy.clear();
                    let mut s = self.lock();
                    s.recovered = Some(s.song_version);
                }
                ok("the song's copy against a crash is taken away: its changes were let go of", self.version())
            }
            Command::OpenText { name, text } => self.open_text(&name, &text, None),
            Command::Save { path, stems } => self.save(path.map(PathBuf::from), stems),
            Command::RenameSong { title } => self.rename(&title),
            Command::Export { formats, path } => self.export(&formats, path.map(PathBuf::from)),
            Command::SetRelease { details, artwork } => self.set_release(*details, artwork.map(PathBuf::from)),
            Command::WriteKit { path } => self.write_kit(path.map(PathBuf::from)),
            c @ (Command::SetTempo { .. }
            | Command::SetKey { .. }
            | Command::SetSwing { .. }
            | Command::SetProgression { .. }
            | Command::SetDrumPattern { .. }
            | Command::SetPart { .. }
            | Command::AddTrack { .. }
            | Command::Harmonize { .. }
            | Command::SwapSound { .. }
            | Command::GenerateTrack { .. }
            | Command::VaryTrack { .. }
            | Command::RemoveTrack { .. }
            | Command::SetNotes { .. }
            | Command::SetMix { .. }
            | Command::SetLane { .. }
            | Command::SetTrig { .. }
            | Command::RunScript { .. }
            | Command::SetSection { .. }
            | Command::AddSection { .. }
            | Command::RemoveSection { .. }
            | Command::MoveSection { .. }
            | Command::SplitSection { .. }
            | Command::ToggleLayer { .. }
            | Command::SetDrumStep { .. }
            | Command::SetFx { .. }
            | Command::SetLayers { .. }
            | Command::AddHits { .. }) => self.edit(&c),
            Command::Together { said, commands } => self.together(said, commands),
            Command::ExtractGroove { path, name, lanes, bpm } => match self
                .readable(Path::new(&path))
                .and_then(|_| audio::load(Path::new(&path)).map_err(|e| format!("cannot read {path}: {e}")))
            {
                Ok(x) => {
                    let name = name.unwrap_or_else(|| groove_name(&path));
                    self.groove_audio(&x, &path, &name, &lanes, bpm)
                }
                Err(e) => no(e, v),
            },
            Command::AddTake { path, from, name, role, start, end } => {
                let span = match listen::span(start, end) {
                    Ok(s) => s,
                    Err(e) => return no(e, v),
                };
                let t = super::TakeSent {
                    from: &from,
                    name: name.as_deref(),
                    role: role.as_deref(),
                    span,
                    ..Default::default()
                };
                self.add_take_file(Path::new(&path), &t)
            }
            Command::SamplePieces { path, seed, count, bars, find, kinds, start, end } => {
                let (kinds, span) = match listen::kinds(&kinds).and_then(|k| Ok((k, listen::span(start, end)?))) {
                    Ok(k) => k,
                    Err(e) => return no(e, v),
                };
                let opt = sampling(count, bars, find, Vec::new(), None)
                    .map(|o| ludwie::sampler::Options { kinds, span, ..o })
                    .unwrap_or_default();
                if let Err(e) = self.readable(Path::new(&path)) {
                    return no(e, v);
                }
                match audio::load(Path::new(&path)) {
                    Ok(x) => {
                        let name =
                            Path::new(&path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned());
                        let credits = ludwie::take::credited(Path::new(&path));
                        self.offer_pieces(std::sync::Arc::new(x), &name, credits, opt, seed.unwrap_or(0))
                    }
                    Err(e) => no(format!("cannot read {path}: {e}"), v),
                }
            }
            Command::RedrawPieces { seed } => self.redraw_pieces(seed),
            // the verdict read under the edit's lock, so that no edit lands between it and the fix of its song
            Command::QuickFix { target } => self.edit_with(|bp| {
                let (verdict, stale) = {
                    let s = self.lock();
                    (s.verdict.clone(), s.render.as_ref().is_none_or(|r| r.view.version < s.song_version))
                };
                let verdict = verdict.ok_or("There is no verdict yet. Let the song render first.")?;
                edit::quick_fix(&verdict, bp, target.as_deref(), stale)
            }),
            Command::KeepPieces { keep, sections, every } => self.keep_pieces(&keep, sections, every.as_deref()),
            Command::TrimTake { track, start, end } => {
                let dir = ludwie::take::dir(self.lock().folder.as_deref());
                if !ludwie::config::write_allowed(&dir, self.roots.as_deref()) {
                    return no(format!("{} is outside the folders this ludwie may write", dir.display()), v);
                }
                self.edit_with(|bp| ludwie::take::trim(bp, &track, start, end, &dir))
            }
            Command::AddScratch { from, track, bar, bars, moves, name, role, recording } => {
                match edit::scratch(track, bar, bars, &moves, recording.as_deref()) {
                    Ok(s) => self.add_scratch(&from, &s, name.as_deref(), role.as_deref()),
                    Err(e) => no(e, self.version()),
                }
            }
            ref c @ Command::AddNotes { request, .. } => self.answer(request, self.edit(c)),
            Command::TranscribeTake { take, sounds, name, role, chromatic, keep_take, style } => self.edit_with(|bp| {
                let m = ludwie::take::Melody { sounds, name, role, chromatic, keep_take, style };
                ludwie::take::melody(bp, &take, &m)
            }),
            Command::TranscribeDrums { take, path, bars, variant, bpm, keep_take } => {
                let o = ludwie::take::Drums { bars, variant, keep_take };
                if let Some(b) = bpm.filter(|b| !(40.0..=250.0).contains(b)) {
                    return no(format!("a beat's tempo is 40 to 250 BPM, not {b}"), v);
                }
                match (take, path) {
                    (Some(take), _) => self.edit_with(|bp| ludwie::take::drums(bp, &take, &o)),
                    (None, Some(path)) => match self
                        .readable(Path::new(&path))
                        .and_then(|_| audio::load(Path::new(&path)).map_err(|e| format!("cannot read {path}: {e}")))
                    {
                        Ok(x) => {
                            let named = Path::new(&path)
                                .file_name()
                                .and_then(|f| ludwie::analysis::groove::tempo_in_name(&f.to_string_lossy()));
                            self.edit_with(|bp| ludwie::take::drums_from(bp, &x, &path, bpm.or(named), &o))
                        }
                        Err(e) => no(e, v),
                    },
                    (None, None) => no("transcribe_drums wants a take, or the path of a recording", v),
                }
            }
            Command::AssessVoice { take, path, key } => self.assess_voice(take, path, key),
            Command::Tune { track, strength, speed_ms, humanize, vibrato, scale, off } => {
                let voice = self.lock().voice.clone();
                let asked = edit::Tuning { strength, speed_ms, humanize, vibrato, scale: scale.as_deref(), off };
                self.edit_with(|bp| edit::tune(bp, &track, &asked, voice.as_ref()))
            }
            Command::Analyze { path } => match self
                .readable(Path::new(&path))
                .and_then(|_| audio::load(Path::new(&path)).map_err(|e| e.to_string()))
            {
                Ok(x) => self.analyze_audio(&x, &path).reply,
                Err(e) => no(format!("cannot read {path}: {e}"), v),
            },
            Command::SongLike { genre, seed } => self.song_like(genre, seed),
            Command::ChangeGenre { genre, seed } => {
                let g = match genres::get(&genre) {
                    Ok(g) => g,
                    Err(e) => return no(e.to_string(), v),
                };
                let seed = seed.unwrap_or_else(now_seed);
                self.edit_with(|bp| {
                    let (new, said) = ludwie::regenre::change(bp, &g, seed, None);
                    *bp = new;
                    Ok(said)
                })
            }
            Command::Remake { path, genre, seed, bpm, sampled, flip, rebuild } => {
                if let Err(e) = self.readable(Path::new(&path)) {
                    return no(e, v);
                }
                match audio::load(Path::new(&path)) {
                    Ok(x) => {
                        let how = Remade::of(sampled, flip, rebuild);
                        self.remake_audio(&x, &path, RemakeAsk { genre, seed, bpm, how, ticket: None })
                    }
                    Err(e) => no(format!("cannot read {path}: {e}"), v),
                }
            }
            // its voice through the song, the song's sections following the recording's
            Command::SampleSong { path, how, .. } if how.as_deref() == Some("vocals") => {
                if let Err(e) = self.readable(Path::new(&path)) {
                    return no(e, v);
                }
                match audio::load(Path::new(&path)) {
                    Ok(x) => {
                        let name =
                            Path::new(&path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned());
                        self.vocals_audio(&x, &name, &ludwie::take::credited(Path::new(&path)))
                    }
                    Err(e) => no(format!("cannot read {path}: {e}"), v),
                }
            }
            Command::SampleSong { path, count, bars, find, sections, how, every, kinds, start, end } => {
                let opt = match sampling(count, bars, find, sections, how.as_deref()).and_then(|o| {
                    let (every, kinds) = (listen::every(every.as_deref())?, listen::kinds(&kinds)?);
                    Ok(ludwie::sampler::Options { every, kinds, span: listen::span(start, end)?, ..o })
                }) {
                    Ok(opt) => opt,
                    Err(e) => return no(e, v),
                };
                if let Err(e) = self.readable(Path::new(&path)) {
                    return no(e, v);
                }
                match audio::load(Path::new(&path)) {
                    Ok(x) => {
                        let name =
                            Path::new(&path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned());
                        self.sample_audio(&x, &name, &opt, &ludwie::take::credited(Path::new(&path)))
                    }
                    Err(e) => no(format!("cannot read {path}: {e}"), v),
                }
            }
            Command::Mutate { count, keep_best } => {
                self.start_job("mutating", move |app| app.mutate_job(count.clamp(1, 32), keep_best))
            }
            Command::Evolve { generations, children } => {
                self.start_job("evolving", move |app| app.evolve_job(generations.clamp(1, 20), children.clamp(2, 32)))
            }
            Command::InstallPacks { names } => self.install_packs(names),
            Command::Render { stems } => {
                // a new song still being made (its samples gathered) renders when it is
                if self.blueprint().is_none() && !self.lock().job {
                    return no("no song yet", v);
                }
                {
                    let s = self.lock();
                    if !stems && !s.job && s.render.as_ref().is_some_and(|r| r.view.version >= s.song_version) {
                        return ok("the render is up to date", v);
                    }
                }
                if self.lock().job {
                    self.lock().rerender = Some(stems);
                    return ok("rendering after the job in progress", v);
                }
                self.start_render(stems, Duration::ZERO);
                ok("rendering", self.version())
            }
            Command::Undo => self.history(|s| {
                let label = s.history.undo(&mut s.bp).ok_or_else(|| "nothing to undo".to_string())?;
                Ok(format!("undid: {label}"))
            }),
            Command::Redo => self.history(|s| {
                let label = s.history.redo(&mut s.bp).ok_or_else(|| "nothing to redo".to_string())?;
                Ok(format!("redid: {label}"))
            }),
            Command::GoBack { to } => match OpId::parse(&to) {
                Some(id) => self.history(|s| s.history.back(&mut s.bp, &id)),
                None => no(format!("'{to}' names no change: use an id from the state's history"), v),
            },
            Command::Cancel => {
                self.cancel.store(true, Ordering::Relaxed);
                ok("stopping after the current step", v)
            }
            Command::StopRemake { ticket } => {
                let mut stopped = self.stopped_remakes.lock().unwrap_or_else(|e| e.into_inner());
                if !stopped.contains(&ticket) {
                    stopped.push_back(ticket);
                }
                while stopped.len() > 32 {
                    stopped.pop_front();
                }
                ok("stopping the remake after the current step", v)
            }
        }
    }

    /// undo, redo or going back: `step` moves the song through its history and says what it did, or why it cannot
    fn history(self: &Arc<Self>, step: impl FnOnce(&mut super::Session) -> Result<String, String>) -> Reply {
        let _g = self.edit.lock().unwrap_or_else(|e| e.into_inner());
        let r = self.try_update(|s| -> Result<(String, u64), String> {
            let msg = step(s)?;
            s.view = s.bp.as_ref().map(|b| views::song(b, &s.loudness));
            s.say(msg.clone());
            Ok((msg, s.version + 1))
        });
        match r {
            Ok((msg, v)) => {
                self.after_change();
                ok(msg, v)
            }
            Err(e) => no(e, self.version()),
        }
    }

    /// The studio plays the song for the person from section `section` or bar `bar` (from 1), else from the start, or
    /// stops it: a request the studio follows once (`State.play_request`), and says so when no studio follows.
    fn play(self: &Arc<Self>, section: Option<String>, bar: Option<f64>, stop: bool) -> Reply {
        let v = self.version();
        let Some(song) = self.lock().view.clone() else { return no("no song yet: make one first", v) };
        let bar_secs = 4.0 * 60.0 / song.bpm.max(1.0);
        let bars = song.sections.iter().map(|s| s.start_bar + s.bars).max().unwrap_or(0);
        let (secs, from) = match (section, bar) {
            _ if stop => (0.0, String::new()),
            (Some(name), _) => match song.sections.iter().find(|s| s.name == name) {
                Some(s) => (f64::from(s.start_bar) * bar_secs, format!("from {name}")),
                None => {
                    let names: Vec<&str> = song.sections.iter().map(|s| s.name.as_str()).collect();
                    return no(format!("no section '{name}' (the song has {})", names.join(", ")), v);
                }
            },
            (None, Some(b)) if (1.0..f64::from(bars) + 1.0).contains(&b) => {
                ((b - 1.0) * bar_secs, format!("from bar {b}"))
            }
            (None, Some(b)) => return no(format!("no bar {b}: the song has bars 1 to {bars}"), v),
            (None, None) => (0.0, "from the start".to_string()),
        };
        self.update(|s| {
            s.plays += 1;
            s.played = Some(ludwie_api::PlayRequest { id: s.plays, secs, stop });
        });
        let said = match stop {
            true => "the studio stops playing".to_string(),
            false => format!("the studio plays the song {from} ({}:{:02})", secs as u64 / 60, secs as u64 % 60),
        };
        let unheard = match self.studio() {
            Some(_) => "",
            None => "; no studio follows this ludwie now, so nothing plays until one opens",
        };
        ok(format!("{said}{unheard}"), self.version())
    }

    /// asks the person for a take of section `from`: the studio opens its Record window for it
    fn request_take(self: &Arc<Self>, from: String, role: Option<String>, name: Option<String>, note: String) -> Reply {
        let v = self.version();
        let Some(song) = self.lock().view.clone() else { return no("no song yet: make one first", v) };
        if !song.sections.iter().any(|s| s.name == from) {
            let names: Vec<&str> = song.sections.iter().map(|s| s.name.as_str()).collect();
            return no(format!("no section '{from}' (the song has {})", names.join(", ")), v);
        }
        if let Some(r) = role.as_deref().filter(|r| !ludwie::take::ROLES.contains(r) && !PART_ROLES.contains(r)) {
            let all: Vec<&str> = ludwie::take::ROLES.iter().chain(PART_ROLES).copied().collect();
            return no(format!("a take is {}, not '{r}'", all.join(", ")), v);
        }
        let id = self.update(|s| {
            s.asked += 1;
            let id = s.asked;
            s.say(format!("asked the person for a take from {from} (request {id})"));
            s.take_request = Some(TakeRequest { id, from: from.clone(), role, name, note, ..Default::default() });
            id
        });
        ok(format!("asked the person for a take from {from} (request {id})"), self.version())
    }

    /// asks the person for a pitch check of phrases between MIDI notes `low` and `high`: the studio opens its Record
    /// window for it
    fn request_pitch_check(self: &Arc<Self>, low: Option<i32>, high: Option<i32>, note: String) -> Reply {
        let (low, high) = (low.unwrap_or(57), high.unwrap_or(69));
        if !(36..=84).contains(&low) || !(36..=84).contains(&high) || high < low + 7 {
            return no(
                "a pitch check's notes go from low to high, MIDI 36 to 84, at least a fifth apart",
                self.version(),
            );
        }
        let check = ludwie::voice::check::Check::new(low, high, now_seed());
        let notes = check.notes().iter().map(|&(p, t, d)| ludwie_api::NoteView { t, d, p, v: 0.8 }).collect();
        let (answers, beats) = (check.answers(), check.beats());
        let id = self.update(|s| {
            s.asked += 1;
            let id = s.asked;
            s.say(format!("asked the person for a pitch check (check {id})"));
            let view = ludwie_api::PitchCheck {
                id,
                bpm: ludwie::voice::check::BPM,
                notes,
                answers,
                beats,
                note,
                ..Default::default()
            };
            s.pitch_check = Some((check, view));
            id
        });
        ok(
            format!("asked the person for a pitch check (check {id}): six phrases of four notes to sing back"),
            self.version(),
        )
    }

    /// `r`, which answers take request `request` (the take sent for it) when ludwie kept the take
    pub(super) fn answer(&self, request: Option<u64>, r: Reply) -> Reply {
        let Some(id) = request.filter(|_| r.ok) else { return r };
        let answered = self.try_update(|s| match &mut s.take_request {
            Some(t) if t.id == id && t.status == TakeStatus::Waiting => {
                (t.status, t.answer) = (TakeStatus::Taken, Some(r.message.clone()));
                Ok(())
            }
            _ => Err(()),
        });
        Reply { version: if answered.is_ok() { self.version() } else { r.version }, ..r }
    }

    /// The groove of the drums in recording `x` (`from`: its path or its name), kept with the song as `name`, and the
    /// lanes `lanes` (every drum lane when none) put in it.
    /// The groove of `x` (heard in the file `from`, a path or a name) for the lanes `lanes`, at `bpm` when given,
    /// else at the tempo GarageBand's catalogue has for it as an Apple Loop, else at one written in its name.
    pub(super) fn groove_audio(
        self: &Arc<Self>,
        x: &audio::Stereo,
        from: &str,
        name: &str,
        lanes: &[String],
        bpm: Option<f64>,
    ) -> Reply {
        if let Some(b) = bpm.filter(|b| !(40.0..=250.0).contains(b)) {
            return no(format!("a groove's tempo is 40 to 250 BPM, not {b}"), self.version());
        }
        let file = Path::new(from);
        // the library's own loops (chopped from recordings) carry a tempo ludwie heard, not one it knows
        let apple = self.lib.as_ref().and_then(|lib| {
            let stem = file.file_stem().map(|s| s.to_string_lossy());
            let l = lib
                .loops
                .iter()
                .filter(|l| l.genre != "User")
                .find(|l| l.path == from || stem.as_deref() == Some(l.name.as_str()))?;
            (l.tempo > 0.0).then_some(l.tempo)
        });
        let named = file.file_name().and_then(|f| ludwie::analysis::groove::tempo_in_name(&f.to_string_lossy()));
        let heard = self.listening(&format!("taking the groove of {from}"), |_| {
            ludwie::analysis::groove::hear(x, bpm.or(apple).or(named))
        });
        let heard = match heard {
            Ok(h) => h,
            Err(e) => return no(format!("{from}: {e}"), self.version()),
        };
        self.edit_with(|bp| listen::groove(bp, &heard, from, name, lanes))
    }

    /// how a take of the song, or a recording at `path` (in `key` when given), is sung
    fn assess_voice(self: &Arc<Self>, take: Option<String>, path: Option<String>, key: Option<String>) -> Reply {
        let v = self.version();
        let heard = match (take, path) {
            (Some(take), _) => match self.blueprint() {
                Some(bp) => ludwie::take::assess(&bp, &take).map(|a| (take, a)),
                None => Err("no song yet: start one with new_song".into()),
            },
            (None, Some(path)) => {
                let scale = match key.as_deref().map(|k| Key::parse(k).ok_or(k)) {
                    Some(Ok(k)) => ludwie::voice::intent::Scale::key(&k),
                    Some(Err(k)) => return no(format!("cannot read the key '{k}' (try \"A minor\" or \"F#m\")"), v),
                    None => ludwie::voice::intent::Scale::free(),
                };
                self.readable(Path::new(&path))
                    .and_then(|_| audio::load(Path::new(&path)).map_err(|e| format!("cannot read {path}: {e}")))
                    .map(|x| (path, ludwie::voice::assess(&x, &scale)))
            }
            (None, None) => Err("name a take of the song or an audio file to hear".into()),
        };
        match heard {
            Ok((name, a)) => {
                let v = self.update(|s| {
                    s.say(format!("heard how {name} is sung"));
                    s.version + 1
                });
                ok(a.describe(), v)
            }
            Err(e) => no(e, v),
        }
    }

    /// a recording's stems and what ludwie hears in it with them apart (`name`: what the busy line calls it),
    /// as a remake or the sampler hears it
    pub(super) fn listen_to(
        &self,
        x: &audio::Stereo,
        name: &str,
    ) -> (Option<Arc<ludwie::stems::Stems>>, analysis::song::Analysis) {
        let stems = self.listening(&format!("taking {name} apart into its voice, drums, bass and the rest"), |done| {
            ludwie::stems::of(x, done)
        });
        let a = self
            .listening(&format!("listening to {name}"), |_| analysis::song::analyze_with(x, stems.as_deref(), None));
        (stems, a)
    }

    /// What ludwie hears in a recording (`name`: its path, or the name of the file it came in), in words and as the
    /// studio shows it; kept, with the recording and the parts it was taken apart into, until another is analyzed.
    pub(super) fn analyze_audio(self: &Arc<Self>, x: &audio::Stereo, name: &str) -> Analyzed {
        let (stems, a) = self.listen_to(x, name);
        let text = analysis_text(&a);
        let mut heard = listen::listened(&a, x, name, stems.as_deref());
        let mut tracks: Vec<(&str, &audio::Stereo)> = vec![("recording", x)];
        if let Some(s) = stems.as_deref() {
            tracks.extend([("vocals", &s.vocals), ("drums", &s.drums), ("bass", &s.bass), ("other", &s.other)]);
        }
        let dir = self.cache.join("heard");
        let _ = std::fs::remove_dir_all(&dir);
        let kept = std::fs::create_dir_all(&dir).is_ok();
        let files: Vec<(String, PathBuf)> = tracks
            .iter()
            .filter(|_| kept)
            .filter_map(|(track, x)| {
                let file = dir.join(format!("{track}.wav"));
                std::fs::write(&file, audio::wav_bytes(x)).ok().map(|_| (track.to_string(), file))
            })
            .collect();
        let v = self.update(|s| {
            s.say(format!("analyzed {name}"));
            s.version + 1
        });
        if !files.is_empty() {
            heard.audio = Some(ListenedAudio { id: v, tracks: files.iter().map(|(t, _)| t.clone()).collect() });
        }
        self.lock().heard = Some(super::HeardLast { id: v, name: name.to_string(), a: Arc::new(a), files });
        Analyzed { reply: ok(text, v), heard: Some(heard) }
    }

    /// a new song like the recording analyzed last, in `genre` (the song's, when none)
    fn song_like(self: &Arc<Self>, genre: Option<String>, seed: Option<u64>) -> Reply {
        let v = self.version();
        let Some((name, a)) = self.lock().heard.as_ref().map(|h| (h.name.clone(), h.a.clone())) else {
            return no(
                "analyze a recording first: a song like it takes that recording's tempo, key, chords and form",
                v,
            );
        };
        let genre = genre.or_else(|| self.blueprint().map(|b| b.genre)).unwrap_or_else(|| "house".into());
        let g = match genres::get(&genre) {
            Ok(g) => g,
            Err(e) => return no(e.to_string(), v),
        };
        let lib = self.lib.as_deref().map(|l| l as &dyn compose::Library);
        let (bp, said) = listen::song_like(&a, &name, &g, seed.unwrap_or_else(now_seed), lib);
        self.unfiled();
        self.commit_song(Some(bp), said)
    }

    /// A new song from a recording (`name`: its path, or the name of the file it came in), built on it as `how`
    /// says, the recording kept with the songs' takes; a song on its skeleton only when the recording has nothing a
    /// rework or a flip can be built on.
    pub(super) fn remake_audio(self: &Arc<Self>, x: &audio::Stereo, path: &str, ask: RemakeAsk) -> Reply {
        let RemakeAsk { genre, seed, bpm, how, ticket } = ask;
        let v = self.version();
        let genre = genre.or_else(|| self.blueprint().map(|b| b.genre)).unwrap_or_else(|| "house".into());
        let g = match genres::get(&genre) {
            Ok(g) => g,
            Err(e) => return no(e.to_string(), v),
        };
        let dir = take::dir(Some(&self.songs));
        if how != Remade::Skeleton && !config::write_allowed(&dir, self.roots.as_deref()) {
            return no(format!("{} is outside the folders this ludwie may write", dir.display()), v);
        }
        let name = Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
        // a stop is read between the steps (the parts, the listening, the remake), and the song stays as it was: one
        // that names this remake's ticket, whenever it came (before the file, while it was on its way), or a stop of
        // whatever runs sent since it began (one sent before is not for it)
        self.cancel.store(false, Ordering::Relaxed);
        let stopped = || {
            let named = ticket.is_some_and(|t| {
                let mut s = self.stopped_remakes.lock().unwrap_or_else(|e| e.into_inner());
                let at = s.iter().position(|x| *x == t);
                at.map(|i| s.remove(i)).is_some()
            });
            (self.cancel.swap(false, Ordering::Relaxed) || named)
                .then(|| no(format!("stopped: {name} was not remade, and the song stays as it was"), v))
        };
        if let Some(r) = stopped() {
            return r;
        }
        let (stems, a) = self.listen_to(x, &name);
        if let Some(r) = stopped() {
            return r;
        }
        let seed = seed.unwrap_or_else(now_seed);
        let lib = self.lib.as_deref().map(|l| l as &dyn compose::Library);
        let _g = self.edit.lock().unwrap_or_else(|e| e.into_inner());
        let ears = self.ears.get().and_then(|e| e.as_ref());
        let src = listen::Heard { x, path, name: &name, a: &a, stems: stems.as_deref() };
        let with = listen::With { lib, dir: &dir, ears };
        let shown = genre.replace('_', " ");
        let (bp, verb, told) =
            self.listening(&format!("remaking {name} as {shown}"), |_| listen::remake(&src, &g, seed, bpm, how, &with));
        if let Some(r) = stopped() {
            return r;
        }
        self.unfiled();
        self.commit_song(Some(bp), format!("{verb} {path} as {genre}{told}:\n{}", analysis_text(&a)))
    }

    /// The copy that a session left without saving (`State::recovery`), kept as the open song, in the project it
    /// belonged to and with its changes not saved, or thrown away.
    fn recover(self: &Arc<Self>, keep: bool) -> Reply {
        let v = self.version();
        let Some(offer) = self.lock().recovery.clone() else { return no("there is no copy of a song to recover", v) };
        let copy = PathBuf::from(&offer.copy);
        let ago = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
            .saturating_sub(offer.at);
        let when = match ago / 60 {
            0 => "less than a minute before".to_string(),
            1 => "a minute before".to_string(),
            m if m < 120 => format!("{m} minutes before"),
            m => format!("{} hours before", m / 60),
        };
        // the offer answered, whatever comes of it: its lock let go once its copy is dealt with
        let let_go = || *self.offered.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if !keep {
            super::recover::discard(&copy);
            let_go();
            self.update(|s| s.recovery = None);
            return ok(format!("threw away the copy of “{}” kept {when}", offer.title), self.version());
        }
        let Some((bp, log)) = super::recover::song(&copy) else {
            // a copy that does not read is offered no more
            super::recover::discard(&copy);
            let_go();
            self.update(|s| s.recovery = None);
            return no(format!("the copy of “{}” does not read any more", offer.title), v);
        };
        // the offer goes in the same version as the song it brings back, so that no state has both
        self.lock().recovery = None;
        let r = self.reopen(bp, &log, format!("recovered “{}” as it was {when} ludwie stopped", offer.title));
        // the project it belonged to, if its folder is still there, with the changes the copy holds not saved
        let folder = offer.folder.map(PathBuf::from).filter(|d| d.is_dir());
        self.update(|s| {
            s.folder = folder;
            s.saved = None;
            s.recovery = None;
        });
        // the song recovered is copied into this session's copy before the copy it came from goes: a crash meanwhile
        // leaves one of them to offer. Without a copy of this session's, the one it came from stays, to offer again.
        if self.keep_copy() {
            super::recover::discard(&copy);
        }
        let_go();
        r
    }

    fn load(self: &Arc<Self>, path: &Path) -> Reply {
        let v = self.version();
        let path = if path.is_dir() { path.join("blueprint.json") } else { path.to_path_buf() };
        if let Err(e) = self.readable(&path) {
            return no(e, v);
        }
        if song::is_project(&path.display().to_string()) {
            let name = path.file_name().map_or_else(|| "project.ludwie".into(), |n| n.to_string_lossy().into_owned());
            return match std::fs::read(&path) {
                Ok(zip) => self.open_project(&name, &zip),
                Err(e) => no(format!("cannot read {}: {e}", path.display()), v),
            };
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => return no(format!("cannot read {}: {e}", path.display()), v),
        };
        self.open_text(&path.display().to_string(), &text, Some(&path))
    }

    /// a project the demo saved (`song::pack_project`), the zip named `name`, unpacked into a song folder of its own
    /// under ~/Music/ludwie and opened there, with the samples it holds
    pub fn open_project(self: &Arc<Self>, name: &str, zip: &[u8]) -> Reply {
        let v = self.version();
        let songs = self.songs.clone();
        if !config::write_allowed(&songs, self.roots.as_deref()) {
            return no(format!("{} is outside the folders this ludwie may write", songs.display()), v);
        }
        match song::unpack_project(zip, name, &songs) {
            Ok(dir) => {
                let r = self.load(&dir);
                if !r.ok {
                    return r;
                }
                Reply { message: format!("{} (from {name}, unpacked into {})", r.message, dir.display()), ..r }
            }
            Err(e) => no(format!("{e:#}"), v),
        }
    }

    /// A song from a file's text: a blueprint (when `name` ends in `.json`) or a script. `file` is where ludwie read
    /// it, when it did: a song folder's file opens that song, and saving writes there. A file that came by its text
    /// (`open_text`, from a studio that read it) makes a song of its own.
    pub(super) fn open_text(self: &Arc<Self>, name: &str, text: &str, file: Option<&Path>) -> Reply {
        let v = self.version();
        let folder = file.and_then(Path::parent);
        let said = if file.is_some() { "loaded" } else { "opened" };
        if Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
            let _g = self.edit.lock().unwrap_or_else(|e| e.into_inner());
            let mut bp = match Blueprint::from_json(text) {
                Ok(bp) => bp,
                Err(e) => return no(format!("cannot open {name}: {e}"), v),
            };
            if let Some(folder) = folder {
                ludwie::take::find_moved(&mut bp, folder);
            }
            let outside = bp.files().into_iter().find(|f| !config::path_allowed(Path::new(f), self.roots.as_deref()));
            let checked = bp.check_size().and_then(|_| script::check_patterns(&bp)).and_then(|_| match outside {
                Some(f) => Err(format!("the song plays {f}, which is outside the folders this ludwie may read")),
                None => Ok(()),
            });
            match checked {
                Ok(()) => {
                    self.lock().folder = folder.map(Path::to_path_buf);
                    let r = match folder.and_then(|d| std::fs::read_to_string(d.join("history.jsonl")).ok()) {
                        Some(log) => self.reopen(bp, &log, format!("{said} {name}, with its history")),
                        None => {
                            // the song the copy held is no longer open
                            self.forget_copy();
                            self.commit_song(Some(bp), format!("{said} {name}"))
                        }
                    };
                    // a song opened from its folder is the song its folder holds, with nothing to save yet
                    self.update(|s| s.saved = s.folder.is_some().then_some(s.song_version));
                    if let (true, Some(folder)) = (r.ok, folder) {
                        self.worked_on(folder);
                    }
                    r
                }
                Err(e) => no(format!("cannot open {name}: {e}"), v),
            }
        } else {
            let opened = format!("{said} {name}");
            let ops = self.lock().history.log().len();
            let mut r = self.run_script(text, Some(opened.clone()));
            if r.ok {
                // a song folder's song.rhai opens that song; a script elsewhere makes a new one
                let folder = folder.filter(|d| d.join("blueprint.json").is_file()).map(Path::to_path_buf);
                let opened_in = folder.clone();
                self.update(|s| {
                    s.folder = folder;
                    if s.history.log().len() > ops {
                        s.history.began(&s.bp);
                    }
                    s.saved = s.folder.is_some().then_some(s.song_version);
                });
                if let Some(f) = opened_in {
                    self.worked_on(&f);
                }
                // what was opened, before what its script says it did (a lane laid back, a groove taken)
                if !r.message.starts_with(&opened) {
                    r.message = format!("{opened}\n{}", r.message);
                }
            }
            r
        }
    }

    /// the latest render, when it is of the song as it is now, as files in `formats`, in `path` or the song's folder
    fn export(self: &Arc<Self>, formats: &[String], path: Option<PathBuf>) -> Reply {
        let v = self.version();
        if formats.is_empty() {
            return no(
                "export as what? give formats such as mp3, flac:16 or opus (State.exports lists them), or project",
                v,
            );
        }
        // the song itself as a project file, which needs no render
        let (projects, formats): (Vec<&String>, Vec<&String>) =
            formats.iter().partition(|f| f.trim().eq_ignore_ascii_case(PROJECT_FORMAT));
        let project = match projects.is_empty() {
            true => None,
            false => match self.write_project(path.as_deref()) {
                Ok(said) => Some(said),
                Err(e) => return no(e, v),
            },
        };
        if formats.is_empty() {
            let said = project.unwrap_or_default();
            self.update(|s| s.say(said.clone()));
            return ok(said, self.version());
        }
        let specs: Vec<export::Spec> = match formats.iter().map(|f| f.parse()).collect() {
            Ok(s) => s,
            Err(e) => return no(format!("{e}"), v),
        };
        if let Some(why) = specs.iter().find_map(export::Spec::unavailable) {
            return no(why, v);
        }
        let Some(bp) = self.blueprint() else { return no("no song to export", v) };
        let rendered = {
            let s = self.lock();
            s.render.as_ref().map(|r| r.view.version).filter(|rv| *rv >= s.song_version)
        };
        let Some(version) = rendered else {
            return no("the song has changed since its last render: render it, then export", v);
        };
        let dir = path.unwrap_or_else(|| self.home(&bp));
        if !config::write_allowed(&dir, self.roots.as_deref()) {
            return no(format!("{} is outside the folders this ludwie may write", dir.display()), v);
        }
        let master = match audio::load_once(&self.cache.join(format!("{version}.wav"))) {
            Ok(m) => m,
            Err(e) => return no(format!("cannot read the render: {e:#}"), v),
        };
        let stem = match song::slug(&bp.title) {
            s if s.is_empty() => "song".to_string(),
            s => s,
        };
        let files = export::file_names(&dir, &stem, &specs);
        let tags = export::tags(&bp.title);
        let written: Vec<anyhow::Result<()>> = std::thread::scope(|scope| {
            let jobs: Vec<_> = specs
                .iter()
                .zip(&files)
                .map(|(spec, file)| {
                    let (master, tags) = (&master, &tags);
                    scope.spawn(move || export::write(master, spec, tags, file))
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err(anyhow::anyhow!("the encoder stopped")))).collect()
        });
        for (file, w) in files.iter().zip(&written) {
            if let Err(e) = w {
                return no(format!("cannot export {}: {e:#}", file.display()), v);
            }
        }
        let list: Vec<String> =
            files.iter().zip(&specs).map(|(f, s)| format!("{} ({})", f.display(), s.label(config::SR))).collect();
        let said = match project {
            Some(p) => format!("exported {}\n{p}", list.join(", ")),
            None => format!("exported {}", list.join(", ")),
        };
        self.update(|s| s.say(said.clone()));
        ok(said, self.version())
    }

    /// The song as a project file (`App::project_file`), written into `path` (default: its folder) by the song's name:
    /// what was written, and what stayed out of it.
    fn write_project(self: &Arc<Self>, path: Option<&Path>) -> Result<String, String> {
        let (name, packed) = self.project_file()?;
        let dir = match path {
            Some(p) => p.to_path_buf(),
            None => self.blueprint().map(|bp| self.home(&bp)).ok_or("no song yet: make one first")?,
        };
        if !config::write_allowed(&dir, self.roots.as_deref()) {
            return Err(format!("{} is outside the folders this ludwie may write", dir.display()));
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot write {}: {e}", dir.display()))?;
        let file = dir.join(&name);
        config::write_whole(&file, |p| Ok(std::fs::write(p, &packed.bytes)?)).map_err(|e| format!("{e:#}"))?;
        let mb = packed.bytes.len() as f64 / (1 << 20) as f64;
        let mut said = format!("wrote the project file {} ({mb:.1} MB), to open in ludwie anywhere", file.display());
        if let Some(note) = packed.note() {
            said.push_str(&format!(" ({note})"));
        }
        Ok(said)
    }

    /// The song titled `title` (`edit::change`, an edit undo takes back). A song saved in a folder ludwie named for
    /// it (in the songs folder, named for its genre, a title and its seed) moves to the one its new title names, with
    /// its history, and is saved there: one project, under its new name. A folder of the person's own naming stays
    /// where it is.
    fn rename(self: &Arc<Self>, title: &str) -> Reply {
        let v = self.version();
        let Some(bp) = self.blueprint() else { return no("no song yet: start one with new_song", v) };
        let same = super::same_folder;
        let (head, tail) = (format!("{}-", bp.genre), format!("-{}", bp.seed));
        let named = |d: &Path| {
            d.parent().is_some_and(|p| same(p, &self.songs))
                && d.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&head) && n.ends_with(&tail))
        };
        let from = self.lock().folder.clone().filter(|d| d.is_dir() && named(d));
        let to = from.as_ref().map(|_| {
            super::release::default_folder(&self.songs, &Blueprint { title: title.trim().to_string(), ..bp.clone() })
        });
        if let (Some(f), Some(t)) = (&from, &to)
            && !same(f, t)
            && t.exists()
        {
            return no(format!("{} is another song's folder: give this one another title", t.display()), v);
        }
        let r = self.edit(&Command::RenameSong { title: title.to_string() });
        let (Some(from), Some(to), true) = (from, to, r.ok) else { return r };
        if same(&from, &to) {
            return r;
        }
        {
            // not while a render writes a save into the folder; and a save the running job holds, or one waiting for
            // it, writes where the folder went, so that the song stays one project
            let _writing = self.folders.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(e) = std::fs::rename(&from, &to) {
                return ok(format!("{}; its folder stays at {}: {e}", r.message, from.display()), r.version);
            }
            self.update(|s| {
                // the folder moved, but the song in it is not saved until the save below writes it there
                let saved = s.saved;
                super::release::moved(s, to.clone());
                s.saved = saved;
                if s.job {
                    s.moved_folders.push((from.clone(), to.clone()));
                }
                for (d, _) in s.pending_saves.iter_mut().filter(|(d, _)| same(d, &from)) {
                    *d = to.clone();
                }
            });
        }
        let saved = self.save(Some(to.clone()), false);
        let said = format!("{}, its folder moved to {} with its history", r.message, to.display());
        if saved.ok {
            ok(format!("{said}, and saved there"), saved.version)
        } else {
            no(format!("{said}, but {}", saved.message), saved.version)
        }
    }

    /// Where song `bp` is saved and exported when no folder is given: the folder of its own it lives in under the
    /// songs folder, whatever its title says now (a rename undone, a title a script changed); else the one its genre,
    /// title and seed name.
    fn home(&self, bp: &Blueprint) -> PathBuf {
        let own = self.lock().folder.clone().filter(|d| d.starts_with(&self.songs) && d.is_dir());
        own.unwrap_or_else(|| super::release::default_folder(&self.songs, bp))
    }

    fn save(self: &Arc<Self>, path: Option<PathBuf>, stems: bool) -> Reply {
        let v = self.version();
        let Some(mut bp) = self.blueprint() else { return no("no song to save", v) };
        let dir = path.unwrap_or_else(|| self.home(&bp));
        if !config::write_allowed(&dir, self.roots.as_deref()) {
            return no(format!("{} is outside the folders this ludwie may write", dir.display()), v);
        }
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return no(format!("cannot write {}: {e}", dir.display()), v);
        }
        // the recordings go with the song: its takes are copied into the folder, and from now on it plays the copies
        match ludwie::take::gather(&mut bp, &dir) {
            Ok(moves) if !moves.is_empty() => self.update(|s| {
                let before = s.bp.clone();
                if let Some(b) = s.bp.as_mut() {
                    ludwie::take::repoint(b, &moves);
                }
                s.history.moved(&before, &s.bp, &format!("kept the takes in {}", dir.display()));
            }),
            Ok(_) => {}
            Err(e) => return no(format!("{e:#}"), v),
        }
        // the score and its history now, each whole or not at all; the audio and the verdict (and the stems, when
        // asked for) once it is rendered. Written and queued in one go: a render still writing an older save into this
        // folder either does it before this score or finds this save waiting and leaves the folder to it
        let _writing = self.folders.lock().unwrap_or_else(|e| e.into_inner());
        let history = self.lock().history.to_jsonl();
        for (file, text) in
            [("blueprint.json", bp.to_json()), ("song.rhai", script::to_script(&bp)), ("history.jsonl", history)]
        {
            if let Err(e) = config::write_whole(&dir.join(file), |p| Ok(std::fs::write(p, text)?)) {
                return no(format!("{e:#}"), v);
            }
        }
        // the release in the making, too, and the song lives in this folder from now on
        self.keep_release(&dir);
        self.update(|s| super::release::moved(s, dir.clone()));
        self.worked_on(&dir);
        // saved, it needs no copy against a crash
        self.forget_copy();
        loop {
            let dir2 = dir.clone();
            if self.start_job("saving", move |app| app.render_job(false, vec![(dir2, stems)])).ok {
                return ok(
                    format!(
                        "saving to {} (blueprint.json and song.rhai now, the audio after the render)",
                        dir.display()
                    ),
                    self.version(),
                );
            }
            // a job is running: the save renders when it is done (unless it ended just now: then try again)
            let queued = self.update(|s| {
                s.job.then(|| {
                    s.pending_saves.retain(|(d, _)| *d != dir);
                    s.pending_saves.push((dir.clone(), stems));
                    s.busy.clone().unwrap_or_else(|| "a job".into())
                })
            });
            if let Some(busy) = queued {
                return ok(
                    format!(
                        "saving to {}: blueprint.json and song.rhai now, the audio once the current job ({busy}) is done",
                        dir.display()
                    ),
                    self.version(),
                );
            }
        }
    }
}
