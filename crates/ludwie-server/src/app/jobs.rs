//! The long jobs: rendering and judging, mutating, evolving, saving. One runs at a time, on its own thread.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use ludwie::compose::{self};
use ludwie::library::prepared::Role;
use ludwie::model::*;
use ludwie::render::Rendered;
use ludwie::rng::Rng;
use ludwie::{audio, evolve, genres, judge, render, sampling, song};
use ludwie_api::*;
use rayon::prelude::*;

use super::{App, RenderOut, no, now_seed, ok};
use ludwie_session::views;

impl App {
    pub(super) fn start_job(self: &Arc<Self>, what: &str, job: impl FnOnce(Arc<App>) + Send + 'static) -> Reply {
        if self.blueprint().is_none() {
            return no("no song yet", self.version());
        }
        if let Err(busy) = self.take_slot(what) {
            return busy;
        }
        self.spawn_job(job);
        ok(format!("{what}…"), self.version())
    }

    /// the job slot for `what`, or the reply that says what holds it
    pub(super) fn take_slot(&self, what: &str) -> Result<(), Reply> {
        let started = self.try_update(|s| {
            if s.job {
                return Err(());
            }
            s.job = true;
            s.busy = Some(what.to_string());
            s.progress = Some(0.0);
            Ok(())
        });
        started.map_err(|()| {
            no(
                format!(
                    "busy ({}); try again when it is done, or cancel it",
                    self.lock().busy.clone().unwrap_or_default()
                ),
                self.version(),
            )
        })
    }

    /// downloads sample packs in the job slot: the default packs that are missing or lack instruments ludwie has
    /// gained since they were installed, or `names`
    pub(super) fn install_packs(self: &Arc<Self>, names: Vec<String>) -> Reply {
        let v = self.version();
        // the downloads land on the computer ludwie runs on, for its owner to decide
        if self.roots.is_some() {
            return no("a shared ludwie does not download packs: run `ludwie setup` on the computer it runs on", v);
        }
        let all = ludwie_packs::packs();
        let mut wanted = Vec::new();
        if names.is_empty() {
            wanted.extend(all.into_iter().filter(|p| p.default && p.wanted()));
        } else {
            for name in &names {
                match all.iter().find(|p| &p.name == name) {
                    None => return no(format!("there is no pack {name} (`ludwie-packs list` shows them)"), v),
                    Some(p) if p.opt_in => {
                        return no(
                            format!(
                                "{name}'s licence is unclear, so it installs only with \
                                 `ludwie-packs install {name} --accept-licence`"
                            ),
                            v,
                        );
                    }
                    Some(p) if p.wanted() => wanted.push(p.clone()),
                    Some(_) => {}
                }
            }
        }
        if wanted.is_empty() {
            return ok("those packs are installed, with every instrument", v);
        }
        if let Err(busy) = self.take_slot("downloading packs") {
            return busy;
        }
        let what = format!("downloading {} packs, about {}…", wanted.len(), size_words(&wanted));
        self.spawn_job(move |app| app.install_packs_job(wanted));
        ok(what, self.version())
    }

    fn install_packs_job(self: &Arc<Self>, packs: Vec<ludwie_packs::PackInfo>) {
        let total = packs.iter().map(|p| p.download_mb().max(1.0) as f64).sum::<f64>();
        let (mut done, mut installed, mut failed) = (0.0, Vec::new(), Vec::new());
        for p in &packs {
            if self.cancel.load(Ordering::Relaxed) {
                break;
            }
            let size = p.download_mb().max(1.0) as f64;
            let label = format!("downloading {}", p.name);
            let res = ludwie_packs::install(&p.name, &|f, _| {
                self.progress(&label, ((done + f as f64 * size) / total) as f32)
            });
            match res {
                Ok(()) => installed.push(p.name.clone()),
                Err(e) => failed.push((p.name.clone(), format!("{e:#}"))),
            }
            done += size;
        }
        let outcome = match failed.first() {
            Some((name, _)) => format!("packs:{name}"),
            None if !installed.is_empty() => "ok".to_string(),
            None => String::new(),
        };
        if !outcome.is_empty() {
            crate::report("setup", &outcome);
        }
        if !installed.is_empty() {
            // an instrument a track plays may sound otherwise now
            self.kept.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
        self.update(|s| {
            if !installed.is_empty() {
                s.say(format!("installed {}: new songs, and the sounds you pick, play them", installed.join(", ")));
            }
            if !failed.is_empty() {
                let failed: Vec<String> = failed.iter().map(|(name, why)| format!("{name} ({why})")).collect();
                s.say(format!("these packs did not install (try again to resume): {}", failed.join("; ")));
            }
        });
    }

    /// run a job that holds the job slot, and hand the slot on when it ends
    pub(super) fn spawn_job(self: &Arc<Self>, job: impl FnOnce(Arc<App>) + Send + 'static) {
        self.cancel.store(false, Ordering::Relaxed);
        let app = self.clone();
        std::thread::spawn(move || {
            let a = app.clone();
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || job(a))).is_err() {
                app.update(|s| s.say("the job failed (internal error)"));
            }
            app.finish_job();
        });
    }

    pub(super) fn start_render(self: &Arc<Self>, stems: bool, delay: Duration) {
        let busy = self.lock().job;
        if busy {
            let mut s = self.lock();
            s.rerender = Some(s.rerender.unwrap_or(false) || stems);
            return;
        }
        self.start_job("rendering", move |app| {
            std::thread::sleep(delay);
            app.render_job(stems, Vec::new())
        });
    }

    fn finish_job(self: &Arc<Self>) {
        enum Next {
            Save(Vec<(PathBuf, bool)>),
            Render(bool),
            Nothing,
        }
        let next = self.update(|s| {
            // the folders a rename moved were for the job that just ended (the waiting saves already go where they went)
            s.moved_folders.clear();
            // a waiting save takes the slot straight away, so nobody sees the session idle in between; its render
            // of the song as it is now also serves as the fresh render
            if !s.pending_saves.is_empty() {
                s.busy = Some("saving".into());
                s.progress = Some(0.0);
                return Next::Save(std::mem::take(&mut s.pending_saves));
            }
            s.job = false;
            s.busy = None;
            s.progress = None;
            let stale = s.render.as_ref().is_none_or(|r| r.view.version < s.song_version);
            match s.rerender.take() {
                Some(stems) if stale || stems => Next::Render(stems),
                _ if stale && s.bp.is_some() && self.auto_render.load(Ordering::Relaxed) => Next::Render(false),
                _ => Next::Nothing,
            }
        });
        match next {
            Next::Save(dirs) => self.spawn_job(move |app| app.render_job(false, dirs)),
            Next::Render(stems) => self.start_render(stems, Duration::from_millis(100)),
            Next::Nothing => {}
        }
    }

    /// What a song built on samples has too few of, to gather before it is made ("a phrase for \"70s soul\" and
    /// another break"): a role holding fewer than its genre keeps, which the libraries had more of when last asked;
    /// none when it has enough of each, or gathers nothing here (said in the log, so that the song's sound is
    /// explained, when it has none at all).
    pub(super) fn samples_wanted(&self, g: &genres::GenreProfile, opts: &compose::Options) -> Option<String> {
        let lib = self.samples_lib.as_ref()?;
        if !sampling::sampled(g, opts.sampled, opts.sample_search.as_deref()) {
            return None;
        }
        let asked = sampling::Ask { seed: None, search: opts.sample_search.clone(), most: 0 };
        let dug_out = self.dug_out.lock().unwrap_or_else(|e| e.into_inner());
        let mut none = false;
        let missing: Vec<String> = Role::ALL
            .into_iter()
            .filter_map(|r| {
                let n = sampling::need(g, r)?;
                let have = lib.prepared_for(r, &g.name, asked.asked(r));
                none |= have == 0;
                (have < n.keep && !dug_out.contains(&sampling_key(g, r, asked.asked(r)))).then(|| {
                    let what = match (r, have) {
                        (Role::Break, 0) => "a break",
                        (Role::Break, _) => "another break",
                        (Role::Phrase, 0) => "a phrase",
                        (Role::Phrase, _) => "another phrase",
                        (Role::Texture, 0) => "a texture",
                        (Role::Texture, _) => "another texture",
                        (Role::Vocal, 0) => "a vocal",
                        (Role::Vocal, _) => "another vocal",
                        (Role::Bass, 0) => "a bass note",
                        (Role::Bass, _) => "another bass note",
                    };
                    match asked.asked(r) {
                        Some(w) => format!("{what} for \"{w}\""),
                        None => what.to_string(),
                    }
                })
            })
            .collect();
        drop(dug_out);
        if missing.is_empty() {
            return None;
        }
        if !self.gather {
            if !none {
                return None;
            }
            self.update(|s| {
                s.say(format!(
                    "{} has no samples here yet, so it plays what stands in for them \
                     (`ludwie samples gather {}` on the computer ludwie runs on gathers them)",
                    g.name, g.name
                ))
            });
            return None;
        }
        Some(match missing.as_slice() {
            [one] => one.to_string(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
            [] => String::new(),
        })
    }

    /// gathers what a song built on samples plays (with the ears, once they have loaded), then makes the new song with
    /// what it found, unless a newer one has been asked for since (`asked`: the new song it was); stopping it makes the
    /// song with what is there
    pub(super) fn sampled_song_job(
        self: &Arc<Self>,
        g: genres::GenreProfile,
        seed: u64,
        opts: compose::Options,
        asked: u64,
    ) {
        let Some(lib) = self.samples_lib.clone() else { return };
        self.wait_for_ears(Duration::from_secs(90));
        let ears = self.ears.get().and_then(|e| e.as_ref());
        // each role's recordings tried, about twice the samples it keeps
        let expected = Role::ALL.into_iter().filter_map(|r| sampling::need(&g, r)).map(|n| n.keep * 2).sum::<usize>();
        let label = format!("sampling for {}", g.name);
        let mut tried = 0;
        let ix = ludwie::library::prepared::Index::open();
        let stop = || self.cancel.load(Ordering::Relaxed);
        // a few new recordings a song: the rest come with the songs after it
        let ask = sampling::Ask { seed: Some(seed), search: opts.sample_search.clone(), most: 2 };
        let policy = ludwie_packs::online::Policy::default();
        let got = sampling::gather(&g, &ask, ears, &policy, &ix, &stop, &mut |line| {
            tried += 1;
            self.progress(&label, tried as f32 / expected.max(1) as f32 * 0.95);
            self.update(|s| s.say(format!("sampling: {line}")));
        });
        match got {
            Ok(got) => {
                let n = got.added.len();
                // only what the libraries had nothing more of: a gathering cut short (by its few downloads, a library
                // that did not answer, or Stop) may find more next time
                let mut dug_out = self.dug_out.lock().unwrap_or_else(|e| e.into_inner());
                for &r in &got.exhausted {
                    dug_out.insert(sampling_key(&g, r, ask.asked(r)));
                }
                drop(dug_out);
                lib.add_prepared(got.added);
                self.update(|s| {
                    for note in &got.notes {
                        s.say(format!("sampling: {note}"));
                    }
                    s.say(format!("sampled {n} recording(s) for {}", g.name));
                });
            }
            Err(e) => self.update(|s| s.say(format!("sampling for {}: {e:#}; the song plays without them", g.name))),
        }
        let _g = self.edit.lock().unwrap_or_else(|e| e.into_inner());
        if self.new_songs.load(Ordering::Relaxed) != asked {
            self.update(|s| {
                s.say(format!("a newer song was asked for, so the {} song is not made; its samples are kept", g.name))
            });
            return;
        }
        let bp = compose::generate(&g, seed, &opts, Some(lib.as_ref() as &dyn compose::Library));
        let msg =
            format!("new song: {} — {} at {:.0} BPM in {} (seed {seed})", bp.title, bp.genre, bp.bpm, bp.key.name());
        self.unfiled();
        self.commit_song(Some(bp), msg);
    }

    fn progress(&self, what: &str, p: f32) {
        self.update(|s| {
            s.busy = Some(what.to_string());
            s.progress = Some(p.clamp(0.0, 1.0));
        });
    }

    /// `work`, with its words `what` on the busy line and the share of it done as `work` says it (`done`), while no job
    /// holds the line: what the studio shows of a recording being taken apart, listened to or sampled, which is no job
    /// of its own; the line cleared after, unless a job has taken it since (the render the change starts)
    pub(super) fn listening<T>(&self, what: &str, work: impl FnOnce(&mut dyn FnMut(f64)) -> T) -> T {
        let shown = self
            .try_update(|s| {
                if s.job {
                    return Err(());
                }
                (s.busy, s.progress) = (Some(what.to_string()), None);
                Ok(())
            })
            .is_ok();
        let ours = |s: &super::Session| !s.job && s.busy.as_deref() == Some(what);
        let mut done = |p: f64| {
            if shown {
                self.update(|s| {
                    if ours(s) {
                        s.progress = Some(p.clamp(0.0, 1.0) as f32);
                    }
                });
            }
        };
        let out = work(&mut done);
        if shown {
            self.update(|s| {
                if ours(s) {
                    (s.busy, s.progress) = (None, None);
                }
            });
        }
        out
    }

    fn ears_fn<'a>(
        &'a self,
        genre: &'a Option<genres::GenreProfile>,
    ) -> Option<impl Fn(&Project, &Rendered) -> Option<judge::EarsReport> + Sync + 'a> {
        let ears = self.ears.get()?.as_ref()?;
        Some(move |_: &Project, r: &Rendered| ears.report(&r.master, genre.as_ref(), None, false).ok())
    }

    /// render and judge the song as it is now, keeping each track's stem for the studio with `stems`, and write a song
    /// folder into each of `saves`, with the stems where asked
    pub(super) fn render_job(self: &Arc<Self>, stems: bool, saves: Vec<(PathBuf, bool)>) {
        let (bp, version) = {
            let s = self.lock();
            (s.bp.clone(), s.song_version)
        };
        let Some(bp) = bp else { return };
        let t = Instant::now();
        self.progress("rendering", 0.05);
        let project = compose::arrange(&bp);
        let opts = render::Options { stems: stems || saves.iter().any(|(_, s)| *s), ..Default::default() };
        let rendered = match self.render {
            super::Render::Real => {
                render::render_kept(&project, &opts, &mut self.kept.lock().unwrap_or_else(|e| e.into_inner()))
            }
            super::Render::StandIn(delay) => Ok(render::stand_in(&project, &opts, delay)),
        };
        let r = match rendered {
            Ok(r) => r,
            Err(e) => {
                self.update(|s| s.say(format!("render failed: {e}")));
                return;
            }
        };
        // the tracks it made and the loudness it settled at, for windows of the song from now on (`window`), unless a
        // newer render's are there already
        if let Some(settled) = r.settled {
            let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner()).share();
            let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            if live.as_ref().is_none_or(|l| l.version <= version) {
                *live = Some(Arc::new(super::Live { version, settled, kept }));
            }
        }
        self.progress("listening", 0.75);
        let g = genres::get(&bp.genre).ok();
        let ears = self.ears_fn(&g);
        let e = ears.as_ref().and_then(|f| f(&project, &r));
        let verdict = judge::judge(&project, &r, e);
        let wav = self.cache.join(format!("{version}.wav"));
        if let Err(e) = audio::save_wav(&wav, &r.master, false) {
            self.update(|s| s.say(format!("cannot write the render: {e}")));
            return;
        }
        // the stems a save asked for go into its folder, and the studio's copies only when it asked for them too
        let mut stem_files = BTreeMap::new();
        for (name, x) in r.stems.iter().filter(|_| stems) {
            let p = self.cache.join(format!("{version}")).join(format!("{}.wav", song::slug(name)));
            if audio::save_wav(&p, x, false).is_ok() {
                stem_files.insert(name.clone(), p);
            }
        }
        let spb = 60.0 / bp.bpm;
        let view = RenderView {
            version,
            url: format!("/api/audio/{version}.mp3"),
            seconds: r.master.secs(),
            lufs: r.lufs,
            true_peak_db: r.true_peak_db,
            bpm: bp.bpm,
            sections: project
                .sections
                .iter()
                .map(|s| (s.name.clone(), s.start_bar as f64 * 4.0 * spb, (s.start_bar + s.bars) as f64 * 4.0 * spb))
                .collect(),
            waveform: views::waveform(&r, 1000),
            levels: views::levels(&r),
            stems: stem_files.keys().cloned().collect(),
        };
        // each track as it sits in the master: its own level, its gain staging, then the master's gain
        let master_gain = if r.premaster_lufs.is_finite() { r.lufs - r.premaster_lufs } else { 0.0 };
        let mut loudness = BTreeMap::new();
        for t in &r.tracks {
            if let Some(l) = t.level_lufs {
                loudness.insert(t.name.clone(), ((l + t.gain_db as f64 + master_gain) * 10.0).round() / 10.0);
            }
        }
        // the whole folder from this render, so the score in it is the song its audio plays: where the folder is now,
        // when a rename moved it while the render ran. A save that waits for this job with the same folder has written
        // a newer score into it already and writes the whole folder next: this render's song, older, would only put
        // the song as it was back in between (an old title over a rename's new one), so it leaves that folder to the
        // newer save, and the stems it was asked for with it
        let saved: Vec<_> = {
            let _writing = self.folders.lock().unwrap_or_else(|e| e.into_inner());
            let (moved, waiting) = {
                let s = self.lock();
                (s.moved_folders.clone(), s.pending_saves.clone())
            };
            saves
                .iter()
                .filter_map(|(dir, stems)| {
                    let dir = moved.iter().fold(dir.clone(), |d, (from, to)| if d == *from { to.clone() } else { d });
                    if waiting.iter().any(|(d, _)| super::same_folder(d, &dir)) {
                        if *stems {
                            let mut s = self.lock();
                            for (_, wants) in s.pending_saves.iter_mut().filter(|(d, _)| super::same_folder(d, &dir)) {
                                *wants = true;
                            }
                        }
                        return None;
                    }
                    let written = song::write_folder(&dir, &bp, &project, &r, &verdict, *stems);
                    Some((dir, written))
                })
                .collect()
        };
        // the browser's copy, now, so the first request for it does not wait: a save's song.mp3 is the same encoding of
        // the same master (only its title tag differs), so it is copied rather than encoded again. The copy is renamed
        // into place, since a request finds the copy by its name alone.
        let browser = self.cache.join(format!("{version}.mp3"));
        let partial = self.cache.join(format!("{version}.mp3.part"));
        let copied = saved
            .iter()
            .filter_map(|(_, w)| w.as_ref().ok())
            .any(|w| std::fs::copy(&w.mp3, &partial).is_ok() && std::fs::rename(&partial, &browser).is_ok());
        if !copied {
            let _ = std::fs::remove_file(&partial);
            let _ = self.audio_path(version, "mp3");
        }
        let vv = views::verdict(&verdict, &bp);
        let secs = t.elapsed().as_secs_f64();
        self.update(|s| {
            // a newer render may have landed while this one ran
            if s.render.as_ref().is_none_or(|old| old.view.version <= version) {
                s.render = Some(RenderOut { view, stems: stem_files });
                s.verdict = Some(vv.clone());
                s.loudness = loudness;
                if s.song_version == version
                    && let Some(b) = &s.bp
                {
                    s.view = Some(views::song(b, &s.loudness));
                }
            }
            s.say(format!("rendered in {secs:.1} s: {:.1} LUFS, verdict {:.1} — {}", r.lufs, vv.total, vv.summary));
            for (dir, result) in &saved {
                match result {
                    Ok(_) => s.say(format!("saved {}", dir.display())),
                    Err(e) => s.say(format!("could not save {}: {e:#}", dir.display())),
                }
            }
        });
        self.check_render(&bp, version, &project, &r.master);
        self.prune(version);
    }

    /// keep the last few renders on disk, and the stems of the latest only: no other render's are served
    /// (`stem_path`), and each of them is as big as the song's WAV
    fn prune(&self, newest: u64) {
        let Ok(rd) = std::fs::read_dir(&self.cache) else { return };
        let mut versions: Vec<u64> =
            rd.filter_map(|e| e.ok()?.path().file_stem()?.to_str()?.split('.').next()?.parse().ok()).collect();
        versions.sort();
        versions.dedup();
        let keep: Vec<u64> = versions.iter().rev().take(10).copied().collect();
        for v in versions.into_iter().filter(|v| *v < newest) {
            let _ = std::fs::remove_dir_all(self.cache.join(format!("{v}")));
            if !keep.contains(&v) {
                let _ = std::fs::remove_file(self.cache.join(format!("{v}.wav")));
                let _ = std::fs::remove_file(self.cache.join(format!("{v}.mp3")));
            }
        }
    }

    pub(super) fn mutate_job(self: &Arc<Self>, count: usize, keep_best: bool) {
        let Some(bp) = self.blueprint() else { return };
        let g = match genres::get(&bp.genre) {
            Ok(g) => g,
            Err(e) => {
                self.update(|s| s.say(e.to_string()));
                return;
            }
        };
        let genre = Some(g.clone());
        let f = self.ears_fn(&genre);
        let ears: Option<evolve::Ears> = f.as_ref().map(|f| f as evolve::Ears);
        let lib = self.lib.as_deref().map(|l| l as &dyn compose::Library);
        self.progress("mutating: judging the current song", 0.05);
        let base = match evolve::evaluate(&bp, 32, ears) {
            Ok(v) => v,
            Err(e) => {
                self.update(|s| s.say(format!("cannot judge the song: {e}")));
                return;
            }
        };
        let mut rng = Rng::new(now_seed());
        let kids: Vec<(Blueprint, String)> = (0..count)
            .map(|_| {
                let n = 1 + rng.below(2);
                let mut child = bp.clone();
                let mut what = Vec::new();
                for _ in 0..n {
                    let (c, w) = evolve::mutate(&child, &g, lib, &base.issues, &mut rng);
                    child = c;
                    what.push(w);
                }
                (child, what.join("; "))
            })
            .collect();
        self.progress(&format!("mutating: judging {count} variations"), 0.2);
        let done = std::sync::atomic::AtomicUsize::new(0);
        let scored: Vec<(Blueprint, String, f64)> = kids
            .into_par_iter()
            .filter_map(|(child, what)| {
                if self.cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let v = evolve::evaluate(&child, 32, ears).ok()?;
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                self.update(|s| {
                    s.progress = Some(0.2 + 0.8 * n as f32 / count as f32);
                    s.say(format!("  {:5.1}  {what}", v.total));
                });
                Some((child, what, v.total))
            })
            .collect();
        let best = scored.iter().max_by(|a, b| a.2.partial_cmp(&b.2).unwrap());
        match best {
            Some((child, what, score)) if keep_best && *score >= base.total + 0.1 => {
                let mut child = child.clone();
                child.lineage.push(format!("mutated: {what}"));
                let msg = format!(
                    "kept the best of {} variations: {what} (it scored {score:.1} on the preview against {:.1} for the song before)",
                    scored.len(),
                    base.total
                );
                self.commit(Some(child), msg);
            }
            Some((_, _, score)) => {
                self.update(|s| {
                    s.say(format!("no variation beat the current song ({:.1}; best {score:.1})", base.total))
                });
            }
            None => self.update(|s| s.say("no variations were judged")),
        }
    }

    pub(super) fn evolve_job(self: &Arc<Self>, generations: usize, children: usize) {
        let Some(bp) = self.blueprint() else { return };
        let g = match genres::get(&bp.genre) {
            Ok(g) => g,
            Err(e) => {
                self.update(|s| s.say(e.to_string()));
                return;
            }
        };
        let genre = Some(g.clone());
        let f = self.ears_fn(&genre);
        let ears: Option<evolve::Ears> = f.as_ref().map(|f| f as evolve::Ears);
        let lib = self.lib.as_deref().map(|l| l as &dyn compose::Library);
        let settings = evolve::Settings {
            generations,
            children,
            seed: now_seed(),
            cancel: Some(self.cancel.clone()),
            ..Default::default()
        };
        let log = |line: &str| {
            let generation = line
                .strip_prefix("generation ")
                .and_then(|r| r.split(':').next())
                .and_then(|n| n.trim().parse::<usize>().ok());
            self.update(|s| {
                s.say(line.to_string());
                if let Some(n) = generation {
                    s.busy = Some(format!("evolving: generation {n} of {generations} done"));
                    s.progress = Some(n as f32 / generations as f32);
                }
            });
        };
        self.progress(&format!("evolving: generation 1 of {generations}"), 0.02);
        let all = match evolve::run(&g, vec![bp.clone()], lib, ears, &settings, &log) {
            Ok(a) => a,
            Err(e) => {
                self.update(|s| s.say(format!("evolution failed: {e}")));
                return;
            }
        };
        let start = all.iter().find(|c| c.generation == 0).map_or(0.0, |c| c.score);
        if let Some(best) = all.first().filter(|b| b.generation > 0 && b.score > start) {
            let mut child = best.blueprint.clone();
            if child.lineage.last().is_none_or(|l| !l.contains(&best.change)) {
                child.lineage.push(format!("evolved: {}", best.change));
            }
            let msg =
                format!("evolved over {} candidates: {start:.1} -> {:.1} ({})", all.len(), best.score, best.change);
            self.commit(Some(child), msg);
        } else {
            self.update(|s| {
                s.say(format!(
                    "evolution found nothing better than the current song ({start:.1}) in {} candidates",
                    all.len()
                ))
            });
        }
    }
}

/// about how much downloading `packs` takes, as a person reads it: in GB from one, else in MB
fn size_words(packs: &[ludwie_packs::PackInfo]) -> String {
    ludwie_packs::size_words(packs.iter().map(|p| p.download_mb() as f64).sum::<f64>())
}

/// what `App::dug_out` knows a role's records by: the words asked for it (for any genre), else the genre's own
pub(super) fn sampling_key(g: &genres::GenreProfile, r: Role, asked: Option<&str>) -> String {
    match asked {
        Some(w) => format!("{} for \"{w}\"", r.name()),
        None => format!("{} of {}", r.name(), g.name.split('+').next().unwrap_or(&g.name)),
    }
}
