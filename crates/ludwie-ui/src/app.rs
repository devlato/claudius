//! The studio: owns the backend (a ludwie server or the mock), the state on screen, the player and the UI state,
//! and lays the panels out like a DAW: transport on top, the arrangement in the middle, the editors docked below,
//! the section inspector and the verdict on the right.

#[cfg(not(target_arch = "wasm32"))]
use crate::widgets::Fits;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Align, Color32, Key, Layout, Margin, Modifiers, RichText, Sense, Stroke, Ui, vec2};
use ludwie_api::{Command, SoundList, State};

use crate::audio::Player;
use crate::edits;
use crate::native::{Native, Update};
use crate::net::{Backend, Connection, Event};
use crate::panels::{self, Action, Cx, Due, Link, Tab, Toast, View};
use crate::theme::{self, ACCENT, BG, LINE, LINE_SOFT, PANEL, TEXT, TEXT_DIM, TEXT_FAINT};
use crate::widgets::{self, Icon};

/// the ludwie studio (an `eframe::App`)
pub struct Studio {
    backend: Backend,
    /// the window as the system's apps are there: its title, the media keys and Now Playing, notifications
    #[cfg(not(target_arch = "wasm32"))]
    desktop: crate::desktop::Desktop,
    state: State,
    /// the newest state from the server, held back while the user drags something or edits are in flight
    pending: Option<State>,
    /// the last server state shown, without local edits (to fall back to when the server rejects an edit)
    server: State,
    has_state: bool,
    /// the last play request followed or noted (`State.play_request`'s id)
    played: u64,
    /// how many asks to show the phone page the studio has followed or noted (`State.phone_asked`)
    phone_shown: u64,
    inflight: usize,
    inflight_since: f64,
    /// the highest `Reply.version` so far: a state older than this misses an edit the server already made
    confirmed: u64,
    /// where the studio was pointed at start (to come back from the demo)
    home: Connection,
    link: Link,
    /// what had the keyboard as the last frame's ui ended: egui lets go of it on Escape before the studio hears the
    /// key, and that press is the one that lets go of it, not the one that closes the window on top
    had_focus: Option<egui::Id>,
    sounds: Option<SoundList>,
    player: Player,
    /// the live mix's windows (`live::Live`)
    live: crate::live::Live,
    view: View,
    out: Vec<Command>,
    actions: Vec<Action>,
    title: String,
    /// the page's title as last set, in a browser (`page_title`)
    #[cfg(target_arch = "wasm32")]
    page_title: String,
    loop_region: Option<(f64, f64)>,
    /// the server's base URL, for links to its files
    server_url: Option<String>,
    /// play the demo if the server cannot be reached at all (a web page served without ludwie behind it)
    pub fallback_to_demo: bool,
    /// what the native app can do on this computer (connect assistants); none on the web
    pub native: Option<Arc<dyn Native>>,
    /// the older ludwie on the studio's port being stopped for this studio to take its port: its answer to come
    taking_over: Option<std::sync::mpsc::Receiver<Result<crate::native::TakenOver, String>>>,
    /// the update being put in place in the background (`Native::install_update`): its version, or why not
    updating: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    #[cfg(any(not(target_arch = "wasm32"), feature = "plan"))]
    plan: Option<crate::devplan::Plan>,
}

/// the docs and the bug report form, for the help menu
const DOCS: &str = widgets::DOCS;
const REPORT: &str = "https://github.com/devlato/claudius/issues/new?template=bug_report.yml";
const RELEASES: &str = "https://github.com/devlato/claudius/releases";
/// seconds a download waits for its render
const DOWNLOAD_WAIT: f64 = 300.0;
const UPDATES_TIP: &str = "look for a new release on GitHub once a day and download it in the background; it installs \
                           when you click Restart to update";
const STATISTICS_TIP: &str = "a few anonymous counts, each at most once a day: the version, the system, which part you \
                              use, and where a setup or a crash failed; never your songs, files or name (`ludwie \
                              telemetry` shows exactly what)";
const THEME_TIP: &str = "a look of your own, or one someone made: a .json theme file, which names the colours it changes \
                         (Copy this look as a theme writes one out to start from)";
/// what Send feedback does, on hover
const FEEDBACK_TIP: &str = "tell the people who make ludwie what works, what doesn't and what you wish it did";
const RADIO_TIP: &str = "a station of songs ludwie writes as it plays them, a genre at a time, each mixed into the next \
                         as a DJ mixes records; your song stays as it is";
#[cfg(target_arch = "wasm32")]
const SPEAK_TIP: &str = "the page says aloud the control Tab moves to and what it holds, for those who listen rather than \
                         look; the app's window speaks through the system's screen reader instead";

impl Studio {
    pub fn new(cc: &eframe::CreationContext<'_>, connection: Connection) -> Studio {
        let prefs = crate::settings::Prefs::load(cc.storage);
        theme::apply(&cc.egui_ctx, prefs.look);
        // a theme of the person's own, when one is kept and still there
        let themes = crate::themes::added(cc.storage);
        let theme = prefs.theme.clone().filter(|n| themes.iter().any(|t| &t.name == n));
        if let Some(t) = theme.as_ref().and_then(|n| themes.iter().find(|t| &t.name == n)) {
            theme::wear(&cc.egui_ctx, Some((&t.palette, t.dark)), prefs.look);
        }
        cc.egui_ctx.options_mut(|o| o.screen_reader = prefs.speak);
        // the window the dialogs' threads wake when a file is read or saved
        crate::pick::wake(&cc.egui_ctx);
        let mut view = View {
            // the script and the signal flow were tabs once: a setting that names one opens it as the view it is now
            tab: if prefs.tab.as_main().is_some() { Tab::default() } else { prefs.tab },
            main: prefs.main,
            volume: prefs.volume,
            mutate_count: prefs.mutate_count,
            keep_best: prefs.keep_best,
            generations: prefs.generations,
            children: prefs.children,
            sevenths: prefs.sevenths,
            tour_done: prefs.tour_done,
            look: prefs.look,
            theme,
            themes,
            speak: prefs.speak,
            ..View::default()
        };
        view.record.settings = prefs.record;
        #[cfg(target_arch = "wasm32")]
        if crate::net::Connection::web_records() {
            view.record.show();
        }
        view.volume = view.volume.clamp(0.0, 1.0);
        let backend = Backend::new(&connection, &cc.egui_ctx);
        let mut player = Player::new(&cc.egui_ctx);
        player.set_volume(view.volume);
        let link = Link { label: backend.label(), mock: backend.is_mock(), ..Default::default() };
        Studio {
            backend,
            #[cfg(not(target_arch = "wasm32"))]
            desktop: crate::desktop::Desktop::new(cc),
            state: State::default(),
            pending: None,
            server: State::default(),
            has_state: false,
            played: 0,
            phone_shown: 0,
            inflight: 0,
            inflight_since: 0.0,
            confirmed: 0,
            server_url: match &connection {
                Connection::Server(url) => Some(url.clone()),
                Connection::Mock => None,
            },
            home: connection,
            link,
            had_focus: None,
            sounds: None,
            player,
            live: Default::default(),
            view,
            out: Vec::new(),
            actions: Vec::new(),
            title: String::new(),
            #[cfg(target_arch = "wasm32")]
            page_title: String::new(),
            loop_region: None,
            fallback_to_demo: false,
            native: None,
            taking_over: None,
            updating: None,
            #[cfg(any(not(target_arch = "wasm32"), feature = "plan"))]
            plan: crate::devplan::Plan::from_env(),
        }
    }

    fn switch(&mut self, connection: Connection, ctx: &egui::Context) {
        self.backend = Backend::new(&connection, ctx);
        self.state = State::default();
        self.pending = None;
        self.server = State::default();
        self.has_state = false;
        self.inflight = 0;
        self.confirmed = 0;
        self.sounds = None;
        self.link = Link { label: self.backend.label(), mock: self.backend.is_mock(), ..Default::default() };
        self.server_url = match &connection {
            Connection::Server(url) => Some(url.clone()),
            Connection::Mock => None,
        };
        self.player.clear();
        // a window asked of the backend left behind never comes: the live mix starts again with the new one
        self.live = crate::live::Live::default();
        self.view.reference = None;
        self.view.reference_loading = false;
        self.view.download = None;
    }

    /// the tour from step `i`; it asks about usage statistics at the end when the app has no answer yet
    fn start_tour(&mut self, i: usize) {
        self.view.tour = Some(i);
        self.view.tour_asks = self.native.as_ref().is_some_and(|n| n.statistics().is_none());
    }

    /// Wears `theme`, a theme of the person's own, kept with the themes added in place of one of its name; with none,
    /// the look chosen.
    fn wear(&mut self, ctx: &egui::Context, theme: Option<crate::themes::Theme>) {
        crate::themes::wear(ctx, &mut self.view, theme);
    }

    /// the look worn now, as a theme: the person's own, or the dark or the light one
    fn worn(&self) -> crate::themes::Theme {
        let own = self.view.theme.as_ref().and_then(|n| self.view.themes.iter().find(|t| &t.name == n));
        own.cloned().unwrap_or_else(|| crate::themes::Theme::builtin(!theme::light()))
    }

    fn toast(&mut self, text: String, ok: bool, now: f64) {
        self.view.toast = Some(Toast { text, ok, at: now });
    }

    fn handle(&mut self, ev: Event, now: f64) {
        match ev {
            Event::State(s) => {
                self.link.online = true;
                self.link.ever = true;
                self.link.error = None;
                self.pending = Some(*s);
            }
            Event::PollFailed(e) => {
                self.link.online = false;
                self.link.error = Some(e);
                self.confirmed = 0;
            }
            Event::Listened(heard) if self.view.import.wants(&heard.name) => self.view.import.heard_it(heard),
            Event::Listened(heard) => {
                let genre = self.view.new_song.genre_name();
                self.view.hears.show(heard, &genre);
            }
            Event::Reply { what, result } => {
                self.inflight = self.inflight.saturating_sub(1);
                let script = what == "run_script";
                if matches!(what.as_str(), "analyze" | "remake" | "sample_song" | "extract_groove" | "hear_recording") {
                    let (ok, message) = match &result {
                        Ok(r) => (r.ok, r.message.clone()),
                        Err(e) => (false, e.clone()),
                    };
                    // the Add a recording window's own listening says itself in that window
                    match what.as_str() {
                        "hear_recording" => self.view.import.hearing_answered(ok, &message),
                        _ => self.view.listened(&what, ok, message),
                    }
                }
                if what == "pitch_check" {
                    let (ok, message) = match &result {
                        Ok(r) => (r.ok, r.message.clone()),
                        Err(e) => (false, format!("the pitch check did not arrive: {e}")),
                    };
                    self.view.record.check_answered(ok, message.clone());
                    self.view.heard = Some((ok, message));
                }
                if what == "assess_voice" {
                    self.view.heard = Some(match &result {
                        Ok(r) => (r.ok, r.message.clone()),
                        Err(e) => (false, e.clone()),
                    });
                }
                if self.view.import.sampling
                    && matches!(what.as_str(), "sample_pieces" | "redraw_pieces" | "keep_pieces")
                {
                    let kept = what == "keep_pieces";
                    match &result {
                        Ok(r) => self.view.import.pieces_answered(r.ok, r.message.clone(), kept, r.version),
                        Err(e) => self.view.import.pieces_answered(false, e.clone(), kept, 0),
                    }
                }
                if what == "add_recording"
                    || (matches!(what.as_str(), "add_take" | "sample_song") && self.view.import.waiting())
                {
                    match &result {
                        Ok(r) => self.view.import.answered(r.ok, r.message.clone()),
                        Err(e) => self.view.import.answered(false, format!("the recording did not arrive: {e}")),
                    }
                }
                if what == "take" || what == "add_notes" || what == "add_hits" {
                    match &result {
                        Ok(r) => self.view.record.answered(r.ok, r.message.clone()),
                        Err(e) => self.view.record.answered(false, format!("the take did not arrive: {e}")),
                    }
                }
                // the save the closing window asked for did not save: the window asks again, rather than wait for
                // a save that is not coming, and a later Save does not close it unasked
                #[cfg(not(target_arch = "wasm32"))]
                if what == "save" && self.view.closing == panels::Closing::Saving && !matches!(&result, Ok(r) if r.ok) {
                    self.view.closing = panels::Closing::Asking;
                }
                #[cfg(not(target_arch = "wasm32"))]
                if what == "save"
                    && self.plan.is_none()
                    && let Ok(r) = &result
                    && r.ok
                    && let Some(dir) = crate::keep::saved_folder(&r.message).map(std::path::Path::new)
                    && dir.is_dir()
                    && let Err(e) = crate::keep::reveal(dir)
                {
                    log::warn!("{e}");
                }
                let rejected = !matches!(&result, Ok(r) if r.ok);
                if rejected && is_edit(&what) && self.pending.is_none() {
                    self.state.song = self.server.song.clone();
                }
                match result {
                    Ok(reply) => {
                        self.confirmed = self.confirmed.max(reply.version);
                        if script {
                            self.view.script.ran(Ok((reply.ok, reply.message.clone())));
                        }
                        let text = if reply.message.is_empty() { what.replace('_', " ") } else { reply.message };
                        // the Publish dialog shows what the checks say, field after field
                        if !(reply.ok && what == "set_release") {
                            self.toast(text, reply.ok, now);
                        }
                    }
                    Err(e) => {
                        if script {
                            self.view.script.ran(Err(e.clone()));
                        }
                        self.toast(format!("could not send {}: {e}", what.replace('_', " ")), false, now);
                    }
                }
            }
            Event::Sounds(list) => self.sounds = Some(list),
            Event::Hello { name, version, ears } => {
                self.link.server = Some(name);
                self.link.older = ludwie_api::older(&version, env!("CARGO_PKG_VERSION"));
                self.link.ears = ears;
            }
            Event::Reference(result) => {
                self.view.reference_loading = false;
                self.view.reference =
                    Some(result.unwrap_or_else(|e| format!("# The reference is not available\n\n{e}")));
            }
            Event::Preview { version, image } => self.view.publish.arrived = Some((version, image)),
            Event::Library(hits) => self.view.import.found(hits),
            Event::Found(answer) => self.view.palette.heard(answer),
            Event::Searched(found) => self.view.search.heard(found),
            Event::Heard(heard) => self.view.palette.said(heard),
            Event::Said { text, ok } => self.toast(text, ok, now),
            Event::PhoneRefused(why) => {
                self.view.phone.refused();
                self.toast(why, false, now);
            }
            Event::Delivered(file) => self.hand_over(file, now),
            Event::Window(Ok((version, start, pcm))) => {
                self.live.came(version, start, pcm.seconds());
                // what the render playing is already of plays as it is
                if self.state.render.as_ref().is_some_and(|r| r.version < version) {
                    self.player.patch(version, start, pcm);
                }
            }
            Event::Window(Err(why)) => {
                log::debug!("a window of the live mix did not come: {why}");
                self.live.failed();
            }
            Event::WindowRefused(why) => {
                log::debug!("no window of the live mix: {why}");
                self.live.refused();
            }
        }
    }

    /// The live mix (`live`): a window of the song as it is now, asked for while it plays and is newer than its render,
    /// on the desktop and in a page (whose player plays on Web Audio), from a server or the demo's engine.
    fn ask_windows(&mut self) {
        let Some(render) = self.state.render.as_ref().filter(|r| r.url != ludwie_api::PREVIEW_URL) else { return };
        let playing = self.player.is_playing() && !self.player.is_loading();
        if let Some((from, secs)) =
            self.live.want(self.state.song_version, render.version, self.player.position(), playing)
        {
            self.backend.window(from, secs);
        }
    }

    fn apply_pending(&mut self, ctx: &egui::Context, now: f64) {
        if self.pending.is_none() {
            return;
        }
        let dragging = ctx.dragged_id().is_some() || self.view.gesture.is_some() || self.view.layer_paint.is_some();
        let behind = self.inflight > 0 || self.pending.as_ref().is_some_and(|p| p.version < self.confirmed);
        if dragging || (behind && now - self.inflight_since < 3.0) {
            return;
        }
        if let Some(s) = self.pending.take() {
            self.server = s.clone();
            self.apply_state(s, ctx);
        }
    }

    fn apply_state(&mut self, new: State, ctx: &egui::Context) {
        let first = !self.has_state;
        let render_changed = match (&self.state.render, &new.render) {
            (Some(a), Some(b)) => a.version != b.version || a.url != b.url,
            (None, Some(_)) => true,
            _ => false,
        };
        let render_gone = self.state.render.is_some() && new.render.is_none();
        self.state = new;
        self.has_state = true;
        if let Some(song) = &self.state.song {
            self.view.section = self.view.section.min(song.sections.len().saturating_sub(1));
            self.view.script.sync(&song.script);
            if song.title != self.title {
                self.title = song.title.clone();
                set_title(ctx, &format!("{} · ludwie", song.title));
            }
        }
        if render_gone {
            self.player.clear();
        }
        if render_changed
            && let Some(r) = &self.state.render
            && let Some(src) = self.backend.audio(r)
        {
            self.player.load(src, !first);
        }
        // an assistant asked to play the song for the person, or to stop (`Command::Play`)
        if let Some(r) = follow_play(&mut self.played, first, self.state.play_request.as_ref()) {
            if r.stop {
                self.player.pause();
            } else {
                self.player.seek(r.secs);
                self.player.play();
            }
        }
        // an assistant opened the phone's page for the person (`POST /api/phone?by=assistant`): its QR code shows
        if follow_phone(&mut self.phone_shown, first, self.state.phone_asked) {
            self.view.phone.show(self.state.phone.is_some());
        }
    }

    /// Files chosen on this computer, read: a song opens, a recording waits for Analyze or Remake, and a picture goes to
    /// the release as its cover.
    fn take_picks(&mut self, ctx: &egui::Context, now: f64) {
        use crate::pick::{Want, chosen};
        // what the app's save dialogs saved, from their own threads
        #[cfg(not(target_arch = "wasm32"))]
        for done in crate::keep::saved() {
            match done {
                Ok(file) => self.toast(format!("saved {file}"), true, now),
                Err(e) => self.toast(e, false, now),
            }
        }
        if let Some(got) = chosen(Want::Song) {
            match got {
                Ok(file) if ludwie_api::is_project(&file.name) => self.backend.open_project(&file.name, file.bytes),
                #[cfg(not(target_arch = "wasm32"))]
                Ok(file) if let Some(project) = file.as_project() => match project {
                    Ok((name, zip)) => self.backend.open_project(&name, zip),
                    Err(e) => self.toast(e, false, now),
                },
                got => match got.and_then(crate::pick::Picked::text) {
                    Ok((name, text)) => self.out.push(Command::OpenText { name, text }),
                    Err(e) => self.toast(e, false, now),
                },
            }
        }
        if let Some(got) = chosen(Want::Audio) {
            self.view.analysis = None;
            self.view.new_song.start = panels::Start::Recording;
            // a file that could not be read leaves none chosen: Analyze must not send the one before it
            match got {
                Ok(file) => self.view.audio_file = Some(Arc::new(file)),
                Err(e) => (self.view.audio_file, self.view.analysis) = (None, Some((false, e))),
            }
        }
        if let Some(got) = chosen(Want::Cover) {
            match got {
                Ok(file) => self.view.publish.upload = Some(file.bytes),
                Err(e) => self.view.publish.error = Some(e),
            }
        }
        if let Some(got) = chosen(Want::Theme) {
            let added = got.and_then(|f| String::from_utf8(f.bytes).map_err(|_| "a theme is text".to_string()));
            match added.and_then(|text| crate::themes::Theme::parse(&text)) {
                Ok((theme, unknown)) => {
                    // a file of its own in the themes folder; a browser keeps it with the settings
                    #[cfg(not(target_arch = "wasm32"))]
                    let kept = crate::themes::keep(&theme);
                    #[cfg(target_arch = "wasm32")]
                    let kept: Result<(), String> = Ok(());
                    let left = if unknown.is_empty() {
                        String::new()
                    } else {
                        format!(" ({} left out: this studio has no such colours)", unknown.join(", "))
                    };
                    let said = match kept {
                        Ok(()) => (format!("wearing the theme {}{left}", theme.name), true),
                        Err(e) => (format!("wearing the theme {}, but it is not kept: {e}", theme.name), false),
                    };
                    self.wear(ctx, Some(theme));
                    self.toast(said.0, said.1, now);
                }
                Err(e) => self.toast(format!("that theme cannot be worn: {e}"), false, now),
            }
        }
    }

    /// Hands over the download asked for, once a render of the song as it was then is here.
    fn deliver(&mut self, now: f64) {
        let Some(download) = &self.view.download else { return };
        let render = match download.due(&self.state, now, DOWNLOAD_WAIT) {
            Due::Wait => return,
            Due::Render(r) => r,
            Due::Off(why) => {
                self.view.download = None;
                self.toast(format!("the download is off: {why}"), false, now);
                return;
            }
        };
        let format = self.view.download.take().and_then(|d| d.format);
        let title = self.state.song.as_ref().map_or("song", |s| s.title.as_str());
        let name = crate::panels::transport::file_name(title);
        match self.backend.download(&render, &self.state.exports, &name, format.as_deref()) {
            Ok(Some(file)) => self.hand_over(Ok(file), now),
            Ok(None) => self.toast("making the file to download".to_string(), true, now),
            Err(e) => self.toast(e, false, now),
        }
    }

    /// Asks for the song as a project file, which ludwie packs (or the demo's engine makes) and hands over as a
    /// download: the app asks where to save it, a browser keeps it.
    fn project_file(&mut self, now: f64) {
        let title = self.state.song.as_ref().map_or("song", |s| s.title.as_str());
        let name = crate::panels::transport::file_name(title);
        match self.backend.project_file(&name) {
            Ok(()) => self.toast("packing the song into one file".to_string(), true, now),
            Err(e) => self.toast(e, false, now),
        }
    }

    /// hands a download over, once it is made
    fn hand_over(&mut self, file: Result<crate::keep::Delivery, String>, now: f64) {
        match file.and_then(crate::keep::deliver) {
            Ok(Some(file)) if cfg!(target_arch = "wasm32") => self.toast(format!("downloading {file}"), true, now),
            Ok(Some(file)) => self.toast(format!("saved {file}"), true, now),
            Ok(None) => {}
            Err(e) => self.toast(e, false, now),
        }
    }

    /// sends this frame's commands, showing simple edits at once
    fn flush(&mut self, now: f64) {
        for cmd in std::mem::take(&mut self.out) {
            if let Some(song) = self.state.song.as_mut() {
                let _ = edits::apply(song, &cmd);
            }
            if matches!(
                cmd,
                Command::NewSong { .. }
                    | Command::Remake { .. }
                    | Command::SongLike { .. }
                    | Command::Load { .. }
                    | Command::OpenText { .. }
            ) {
                self.view.section = 0;
                // another song's track of the same name is not the one that was selected
                self.view.track = None;
                self.view.script.dirty = false;
                self.view.download = None;
            }
            // the song in another genre has other tracks, a script of its own and another file to download
            if matches!(cmd, Command::ChangeGenre { .. }) {
                self.view.track = None;
                self.view.script.dirty = false;
                self.view.download = None;
            }
            if matches!(cmd, Command::Analyze { .. } | Command::Remake { .. }) {
                self.view.analyzing = true;
            }
            if pauses(&cmd) {
                self.player.pause();
            }
            self.inflight += 1;
            self.inflight_since = now;
            log::debug!("send {cmd:?}");
            // an edit is heard where the person listens first
            self.backend.playhead(self.player.position(), self.player.is_playing());
            self.backend.send(&cmd);
        }
    }

    fn update_loop(&mut self) {
        let region = if !self.view.looping {
            None
        } else if self.view.loop_section {
            let bpm = self
                .state
                .render
                .as_ref()
                .map(|r| r.bpm)
                .or(self.state.song.as_ref().map(|s| s.bpm))
                .unwrap_or(120.0)
                .max(1.0);
            self.state.song.as_ref().and_then(|s| s.sections.get(self.view.section)).map(|s| {
                let named = self
                    .state
                    .render
                    .as_ref()
                    .and_then(|r| r.sections.iter().find(|(n, _, _)| *n == s.name))
                    .map(|(_, a, b)| (*a, *b));
                named.unwrap_or((s.start_bar as f64 * 240.0 / bpm, (s.start_bar + s.bars) as f64 * 240.0 / bpm))
            })
        } else {
            Some((0.0, 0.0))
        };
        if region != self.loop_region {
            self.loop_region = region;
            self.player.set_loop(region);
            if let Some((a, b)) = region
                && b > a
            {
                let p = self.player.position();
                if p < a || p >= b {
                    self.player.seek(a);
                }
            }
        }
    }

    /// The keys that move about the studio, and the palette's; the keys of its actions are `keys::answer`'s.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        self.view.note_opened();
        // the palette opens from anywhere, a field being typed in too, with Cmd+K or Cmd+P as editors' palettes do
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K) || i.consume_key(Modifiers::COMMAND, Key::P)) {
            self.view.palette.toggle();
        }
        if ctx.text_edit_focused() || self.view.palette.open {
            return;
        }
        // an open list or menu moves with the arrows, picks with Enter and closes with Escape, and a control that has
        // the keyboard answers to Enter: they are left to them, and Escape to the tour while it shows
        let menu = egui::Popup::is_any_open(ctx);
        // what had the keyboard as this frame began, before egui let go of it for an Escape: the control the last
        // frame's ui left focused, unless egui let go of it as that frame ended (one not drawn, a tab changed)
        let had = self.had_focus.filter(|id| ctx.memory(|m| m.had_focus_last_frame(*id)));
        let focused = ctx.memory(|m| m.focused()).or(had);
        if !menu && self.view.tour.is_none() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            // the control lets go of the keyboard first; then the window on top closes, else the track selected goes
            match focused {
                Some(id) => ctx.memory_mut(|m| m.surrender_focus(id)),
                None if self.view.close_top() => {}
                None if self.view.main != panels::Main::Arrangement => self.view.main = panels::Main::Arrangement,
                None => self.view.track = None,
            }
        }
        // a window over the studio that takes its keys: the song behind it does not move
        if self.view.takes_the_keys() {
            return;
        }
        // the arrangement's keys only while it is the view shown: the signal flow and the script have their own
        let free = !menu && focused.is_none() && self.view.main == panels::Main::Arrangement;
        let (left, right, up, down) = ctx.input_mut(|i| {
            (
                free && i.consume_key(Modifiers::NONE, Key::ArrowLeft),
                free && i.consume_key(Modifiers::NONE, Key::ArrowRight),
                free && i.consume_key(Modifiers::NONE, Key::ArrowUp),
                free && i.consume_key(Modifiers::NONE, Key::ArrowDown),
            )
        });
        let n = self.state.song.as_ref().map_or(0, |s| s.sections.len());
        if left && self.view.section > 0 {
            self.view.section -= 1;
        }
        if right && self.view.section + 1 < n {
            self.view.section += 1;
        }
        // the arrangement's cells: the track selected and the cell it makes with the section (the keys that act on a
        // cell are left to others while no track is selected)
        let held = self.view.track.is_some() && free;
        let (enter, delete) = ctx.input_mut(|i| {
            (
                held && i.consume_key(Modifiers::NONE, Key::Enter),
                held && (i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace)),
            )
        });
        let Some(song) = self.state.song.as_ref() else { return };
        let row = self.view.track.as_ref().and_then(|t| song.layers.iter().position(|l| l == t));
        let moved = match (row, up, down) {
            (Some(r), true, _) => Some(r.saturating_sub(1)),
            (Some(r), _, true) => Some((r + 1).min(song.layers.len().saturating_sub(1))),
            (None, true, _) | (None, _, true) => (!song.layers.is_empty()).then_some(0),
            _ => None,
        };
        if let Some(r) = moved {
            self.view.track = song.layers.get(r).cloned();
        }
        if let (Some(track), Some(s)) = (self.view.track.clone(), song.sections.get(self.view.section)) {
            let on = s.layers.contains(&track);
            if enter || (delete && on) {
                self.out.push(Command::ToggleLayer { section: self.view.section, layer: track });
            }
        }
    }

    #[cfg(any(not(target_arch = "wasm32"), feature = "plan"))]
    fn run_plan(&mut self, ctx: &egui::Context, now: f64) {
        use crate::devplan::{Rec, Step};
        let Some(plan) = self.plan.as_mut() else { return };
        while let Some(step) = plan.next(ctx, now) {
            match step {
                Step::Tab(t) => {
                    // a view by its name (arrangement, flow, script), as the switcher picks it; else a tab of the dock
                    let view = match t.to_ascii_lowercase().as_str() {
                        "arrangement" => Some(panels::Main::Arrangement),
                        "flow" | "graph" => Some(panels::Main::Flow),
                        "script" => Some(panels::Main::Script),
                        _ => None,
                    };
                    if let Some(m) = view {
                        self.view.main = m;
                        self.view.graph.scene = egui::Rect::ZERO;
                    } else if let Some(tab) = Tab::ALL.iter().find(|x| format!("{x:?}").eq_ignore_ascii_case(&t)) {
                        self.view.tab = *tab;
                        self.view.main = panels::Main::Arrangement;
                    }
                }
                Step::Section(i) => self.view.section = i,
                Step::Play => self.player.play(),
                Step::Pause => self.player.pause(),
                Step::Seek(s) => self.player.seek(s),
                Step::NewSong => self.view.new_song.open = true,
                Step::Genre(name) => {
                    self.view.new_song.set_genre(&name);
                    self.view.new_song.more = Some(name.contains('+'));
                }
                Step::AddTrack(kind) => {
                    use panels::AddKind;
                    let f = &mut self.view.add_track;
                    f.open = true;
                    f.kind = match kind.as_str() {
                        "part" => AddKind::Part,
                        "drum" => AddKind::Drum,
                        "sampled" => AddKind::Sampled,
                        "recording" => AddKind::Recording,
                        _ => AddKind::Style,
                    };
                }
                Step::ChangeGenre => {
                    if let Some(song) = &self.state.song {
                        self.view.change_genre.open_on(&song.genre);
                    }
                }
                Step::Close => self.view.new_song.open = false,
                Step::Send(c) => self.out.push(c),
                Step::Size(w, h) => ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(w, h))),
                Step::Script(code) => {
                    self.view.script.text = code;
                    self.view.script.dirty = true;
                }
                Step::Run => {
                    let run = self.view.script.run();
                    self.out.push(run);
                }
                Step::Reference => self.view.reference_open = true,
                Step::Hears(play) => self.view.hears.asked = Some(play),
                Step::Tour(i) => {
                    self.view.tour = Some(i);
                    self.view.tour_asks = self.native.as_ref().is_some_and(|n| n.statistics().is_none());
                }
                Step::Assistants => self.view.assistants.show(),
                Step::Publish => self.view.publish.show(),
                Step::Download(format) if self.state.song.is_none() => {
                    plan.again(&format.map_or_else(|| "download".to_string(), |f| format!("download:{f}")), now)
                }
                Step::Download(format) => {
                    let demo = self.server_url.is_none();
                    crate::panels::transport::ask_download(
                        &self.state,
                        &mut self.view,
                        &mut self.out,
                        demo,
                        now,
                        format,
                    );
                }
                Step::Record => self.view.record.show(),
                Step::Theme(name) => {
                    let t = self.view.themes.iter().find(|t| t.name == name).cloned();
                    if t.is_none() && !name.is_empty() {
                        crate::devplan::say(&format!("theme: no theme {name} added"));
                    }
                    crate::themes::wear(ctx, &mut self.view, t);
                    crate::devplan::say(&format!("theme: {}", self.view.theme.as_deref().unwrap_or("none")));
                }
                Step::Look(look) => {
                    self.view.look = look;
                    crate::themes::wear(ctx, &mut self.view, None);
                    crate::devplan::say(&format!("look: {}", look.word()));
                }
                Step::Mic(start) => {
                    (self.view.new_song.open, self.view.new_song.start) = (true, panels::Start::Microphone);
                    if start {
                        panels::transport::mic_start(&mut self.view, now);
                    } else {
                        panels::transport::mic_stop(&mut self.view);
                    }
                }
                Step::Phone => self.view.phone.show(self.state.phone.is_some()),
                Step::Radio => self.view.radio.open = true,
                Step::Palette if !self.view.palette.open => self.view.palette.toggle(),
                Step::Palette => {}
                Step::PaletteSay => self.view.palette.listen_or_stop(now),
                Step::Rec(Rec::Start) => self.view.record.start = true,
                Step::Rec(Rec::Stop) => self.view.record.stop = true,
                Step::Rec(Rec::Measure) => self.view.record.measure = true,
                Step::Rec(Rec::Midi(name)) => self.view.record.settings.midi = Some(name),
                Step::Rec(Rec::Grid(beats)) => self.view.record.settings.grid = beats,
                Step::Rec(Rec::Part(role)) => self.view.record.settings.part_role = role,
                Step::Rec(Rec::AllowMidi) => crate::audio::record::ask_for_midi(),
                Step::Rec(Rec::Play) => self.view.record.play = true,
                Step::Rec(Rec::Keep) => self.view.record.keep = true,
                Step::Rec(Rec::Check) => self.view.record.check = true,
                Step::Rec(Rec::NotNow) => self.view.record.not_now = true,
                #[cfg(not(target_arch = "wasm32"))]
                Step::AudioPath(p) => crate::pick::take_path(crate::pick::Want::Audio, std::path::Path::new(&p)),
                #[cfg(target_arch = "wasm32")]
                Step::AudioPath(p) => crate::devplan::say(&format!("audiopath:{p} reads a file in the app only")),
                #[cfg(not(target_arch = "wasm32"))]
                Step::RecordingPath(p) => {
                    crate::pick::take_path(crate::pick::Want::Recording, std::path::Path::new(&p))
                }
                #[cfg(target_arch = "wasm32")]
                Step::RecordingPath(p) => {
                    crate::devplan::say(&format!("recordingpath:{p} reads a file in the app only"))
                }
                Step::ImportWhole => self.view.import.whole = true,
                Step::ImportSearch(words) => self.view.import.search_for(&words),
                Step::ImportUse(n) => self.view.import.use_nth = Some(n),
                Step::ImportSample => self.view.import.sample_now = true,
                Step::ImportPieces => self.view.import.every_piece_now(),
                Step::ImportSpan(from, to) => self.view.import.span_next = Some((from, to)),
                Step::ImportHear(id, treated) => self.view.import.hear_now = Some((id, treated)),
                Step::Pick(want) => crate::pick::choose(ctx, want),
                // the file chosen comes a moment after its dialog opens (seconds later on a slow computer): Analyze and
                // Remake wait for it, as a person would
                Step::Listen(remake) if self.view.audio_file.is_none() => {
                    plan.again(if remake { "listen:remake" } else { "listen:analyze" }, now)
                }
                Step::Listen(remake) => {
                    let f = &self.view.new_song;
                    let remake = remake.then(|| (f.genre_name(), f.seed.trim().parse().ok()));
                    self.view.listen = self.view.audio_file.clone().map(|file| panels::Listen {
                        file,
                        remake,
                        flip: false,
                        rebuild: false,
                        sample: false,
                        how: None,
                        sections: Vec::new(),
                        every: None,
                        groove: false,
                        found: None,
                        recording: false,
                        ticket: None,
                        span: None,
                    });
                }
                // a scripted run ends without asking about changes not saved
                Step::Exit => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        self.view.closing = panels::Closing::Done;
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        // what the Record window says, and offers for MIDI keyboards, for whoever runs the plan to read
        plan.tell("record", &self.view.record.said());
        plan.tell("recording", if self.view.record.recording_now() { "yes" } else { "" });
        let into = self.view.record.stopped_into.map(|s| format!("{s:.2} s into the take"));
        plan.tell("stopped", &into.unwrap_or_default());
        plan.tell("mic", &panels::transport::mic_told(&self.view));
        plan.tell("import", &self.view.import.told());
        plan.tell("library", &self.view.import.listed());
        // each piece by where it is, a piece of another kind than a phrase by its kind first ("3. break: bars 1-2 ..."),
        // and why there is no phrase when there is none
        let offered = self.state.pieces.as_ref().map(|p| {
            let kind = |k: &str| if k.is_empty() || k == "phrase" { String::new() } else { format!("{k}: ") };
            let mut each: Vec<String> =
                p.pieces.iter().map(|x| format!("{}. {}{} ({})", x.id, kind(&x.kind), x.place, x.treatment)).collect();
            if !p.no_phrase.is_empty() {
                each.push(format!("no phrase: {}", p.no_phrase));
            }
            format!("take {}: {}", p.seed, each.join(" | "))
        });
        plan.tell("pieces", &offered.unwrap_or_default());
        plan.tell("hearing", &self.view.import.hearing_told());
        plan.tell("midi", &crate::audio::record::midi_offer().map(|(what, _)| what).unwrap_or_default());
        let analysis = self.view.analysis.as_ref().map(|(_, text)| text.as_str()).or(self.view.hears.words());
        plan.tell("analysis", analysis.unwrap_or_default());
        plan.tell("hears", &self.view.hears.told());
        plan.tell("heard", &self.view.heard.as_ref().map(|(_, text)| text.clone()).unwrap_or_default());
        plan.tell("toast", &self.view.toast.as_ref().map(|t| t.text.clone()).unwrap_or_default());
        plan.tell("busy", &self.state.busy.clone().unwrap_or_default());
        // the player holds the song as it is, ready to play (not a preview of its first bars, nor an older render): a plan
        // that records a take awaits it, as a person presses Record once the song plays. Said only once it is so, and
        // nothing before: an `await:audio` first in a plan then waits for this, not for the first word said of it. A
        // browser's player has audio from the moment a load starts, while the file still comes and is decoded: the
        // song is ready once no load is on its way and the audio it holds has a length
        let ready = self.player.has_audio() && !self.player.is_loading() && self.player.duration() > 0.0;
        if ready && !panels::render_stale(&self.state) {
            plan.tell("audio", "loaded");
        }
        // whether the song plays here, each time that changes: a phone follows the demo that holds its room only once it
        // has asked that demo for the clock, so whoever runs the plan waits for this to know which song the phone hears
        plan.tell("playing", if self.player.is_playing() { "yes" } else { "no" });
        plan.tell("log", &self.state.log.last().cloned().unwrap_or_default());
        plan.tell("graph", &self.view.graph.selected.clone().unwrap_or_default());
        plan.tell("palette", &self.view.palette.told());
        plan.tell("tab", &format!("{:?}", self.view.tab));
        plan.tell("view", &format!("{:?}", self.view.main));
        let v = &self.view;
        let windows = [
            ("keys", v.keys.open),
            ("new song", v.new_song.open),
            ("record", v.record.open),
            ("import", v.import.open),
            ("publish", v.publish.open),
            ("phone", v.phone.open),
            ("assistants", v.assistants.open),
            ("chat", v.chat.open),
            ("reference", v.reference_open),
        ];
        let open: Vec<&str> = windows.iter().filter(|(_, o)| *o).map(|(w, _)| *w).collect();
        let open = if open.is_empty() { "none".to_string() } else { open.join(", ") };
        plan.tell("windows", &open);
        plan.tell("phone", &self.state.phone.as_ref().map(|p| p.url.clone()).unwrap_or_default());
        plan.tell("phones", &self.state.phone.as_ref().map(|p| p.phones.to_string()).unwrap_or_default());
    }

    /// how a take is sung, as the server heard it
    fn heard_window(&mut self, ctx: &egui::Context) {
        let Some((ok, text)) = self.view.heard.clone() else { return };
        let mut open = true;
        egui::Window::new("How it is sung").open(&mut open).default_width(460.0).collapsible(false).show(ctx, |ui| {
            let color = if ok { TEXT } else { theme::BAD };
            for part in text.split("; ") {
                ui.label(RichText::new(part).color(color));
            }
        });
        if !open {
            self.view.heard = None;
        }
    }

    fn reference_window(&mut self, ctx: &egui::Context) {
        let mut open = self.view.reference_open;
        egui::Window::new("Script reference")
            .open(&mut open)
            .default_size([620.0, 680.0])
            .default_pos([ctx.content_rect().right() - 700.0, 90.0])
            .show(ctx, |ui| match &self.view.reference {
                Some(text) => {
                    egui::ScrollArea::vertical()
                        .id_salt("reference")
                        .auto_shrink([false, false])
                        .show(ui, |ui| panels::markdown::show(ui, text));
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().color(ACCENT));
                        ui.label(RichText::new("loading /api/reference...").color(TEXT_DIM));
                    });
                }
            });
        self.view.reference_open = open;
    }

    fn banner(&mut self, ui: &mut Ui) {
        let error = self.link.error.clone().unwrap_or_default();
        let retry = self.link.retry_in;
        let frame = egui::Frame::new()
            .fill(theme::mix(PANEL, theme::BAD, 0.22))
            .inner_margin(Margin::symmetric(14, 6))
            .stroke(Stroke::new(1.0, theme::alpha(theme::BAD, 0.6)));
        egui::Panel::top("offline").frame(frame).show(ui, |ui| {
            widgets::row(ui, "offline", |ui, side| {
                if side == widgets::Side::Right {
                    if ui.button("Retry now").clicked() {
                        self.actions.push(Action::Retry);
                    }
                    if ui.button("Use the demo").on_hover_text("play with the built-in demo instead").clicked() {
                        self.actions.push(Action::UseDemo);
                    }
                    return;
                }
                widgets::dot(ui, theme::BAD);
                let what = if self.link.ever { "Lost the connection to" } else { "Cannot reach" };
                ui.label(RichText::new(format!("{what} ludwie at {}", self.link.label)).strong().color(TEXT));
                ui.label(RichText::new(short_error(&error)).color(TEXT_DIM)).on_hover_text(&error);
                if let Some(t) = retry {
                    ui.label(RichText::new(format!("retrying in {:.0} s", t.ceil())).color(TEXT_FAINT));
                }
            });
        });
    }

    fn welcome(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.22).max(20.0));
            ui.label(RichText::new("ludwie").size(30.0).color(TEXT));
            ui.add_space(4.0);
            if self.link.mock {
                ui.label(RichText::new("starting the demo...").color(TEXT_DIM));
                return;
            }
            if self.link.error.is_none() {
                ui.label(RichText::new(format!("connecting to {}...", self.link.label)).color(TEXT_DIM));
                ui.add(egui::Spinner::new().size(22.0).color(ACCENT));
                return;
            }
            ui.label(RichText::new(format!("Cannot reach ludwie at {}", self.link.label)).size(16.0).color(theme::mix(theme::BAD, TEXT, 0.4)));
            ui.add_space(6.0);
            ui.label(RichText::new("Start it with   ludwie serve   (in a checkout: cargo run --release -p ludwie-cli -- serve), then retry.").color(TEXT_DIM));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let w = 290.0;
                ui.add_space((ui.available_width() - w).max(0.0) / 2.0);
                if widgets::tool_button(ui, Icon::Loop, "Retry now", true, false).clicked() {
                    self.actions.push(Action::Retry);
                }
                if widgets::tool_button(ui, Icon::Play, "Open the demo instead", true, true).clicked() {
                    self.actions.push(Action::UseDemo);
                }
            });
        });
    }

    /// The update put in place in the background (the window closes, and the new ludwie opens), or why not: from
    /// `logic`, which runs while the window is hidden too, so that a window behind others still closes for the new one.
    fn finish_update(&mut self, ctx: &egui::Context, now: f64) {
        let Some(answer) = self.updating.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.updating = None;
        match answer {
            Ok(v) => {
                self.toast(format!("updating to ludwie {v}"), true, now);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.toast(format!("could not update: {e}"), false, now),
        }
    }

    /// the banner for a newer release: ready to install, or out and updated another way
    fn update_bar(&mut self, ui: &mut Ui, native: &Arc<dyn Native>, now: f64) {
        let update = native.update();
        if self.view.update_asked {
            match &update {
                Update::Current => {
                    self.view.update_asked = false;
                    self.toast(format!("ludwie {} is the latest", env!("CARGO_PKG_VERSION")), true, now);
                }
                Update::Failed(e) => {
                    self.view.update_asked = false;
                    self.toast(format!("could not look for updates: {e}"), false, now);
                }
                Update::Ready { .. } | Update::Elsewhere { .. } => {
                    self.view.update_asked = false;
                    self.view.update_dismissed = None;
                }
                Update::None | Update::Downloading { .. } => {}
            }
        }
        let (version, text) = match &update {
            Update::Ready { version } => (version.clone(), format!("ludwie {version} is ready to install.")),
            Update::Elsewhere { version, how } => (version.clone(), format!("ludwie {version} is out: {how}.")),
            _ => return,
        };
        if self.view.update_dismissed.as_deref() == Some(version.as_str()) {
            return;
        }
        let bar = egui::Frame::new().fill(theme::mix(PANEL, ACCENT, 0.14)).inner_margin(Margin::symmetric(12, 5));
        egui::Panel::top("update").frame(bar).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::dot(ui, ACCENT);
                ui.label(RichText::new(text).color(TEXT));
                // the new app is copied into place in the background (a disk image opened and its app copied out on a
                // Mac takes seconds), so that the window answers and says so meanwhile
                if matches!(update, Update::Ready { .. }) {
                    if self.updating.is_some() {
                        ui.spinner();
                        ui.label(RichText::new("putting the new ludwie in place, then it opens ...").color(TEXT_DIM));
                    } else if widgets::tool_button(ui, Icon::Loop, "Restart to update", true, true).clicked() {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let (native, ctx) = (native.clone(), ui.ctx().clone());
                        std::thread::spawn(move || {
                            let _ = tx.send(native.install_update());
                            ctx.request_repaint();
                        });
                        self.updating = Some(rx);
                    }
                }
                ui.hyperlink_to("What's new", format!("{RELEASES}/tag/v{version}"));
                if ui.small_button("Later").clicked() {
                    self.view.update_dismissed = Some(version.clone());
                }
            });
        });
    }

    /// the banner for an older ludwie on the studio's port, which the studio runs beside: an assistant set up before
    /// this version starts that one and talks to it, so that what it changes does not show here. The studio can stop it
    /// and take its port (`Native::take_over`), its song saved first, to open here.
    fn older_bar(&mut self, ui: &mut Ui, native: &Arc<dyn Native>, now: f64) {
        if let Some(answer) = self.taking_over.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.taking_over = None;
            match answer {
                Ok(taken) => {
                    self.toast(taken.said, true, now);
                    self.view.taken_song = taken.saved;
                }
                Err(e) => self.toast(format!("could not take the port: {e}"), false, now),
            }
        }
        if let Some(path) = self.view.taken_song.clone() {
            let bar =
                egui::Frame::new().fill(theme::mix(PANEL, theme::GOOD, 0.12)).inner_margin(Margin::symmetric(12, 5));
            egui::Panel::top("taken").frame(bar).show(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::dot(ui, theme::GOOD);
                    let text = format!("The song the older ludwie held is saved in {path}.");
                    ui.label(RichText::new(text).color(TEXT));
                    if widgets::tool_button(ui, Icon::Open, "Open it here", true, true).clicked() {
                        self.out.push(Command::Load { path: path.clone() });
                        self.view.taken_song = None;
                    }
                    if ui.small_button("Not now").clicked() {
                        self.view.taken_song = None;
                    }
                });
            });
        }
        let Some((port, version)) = native.older_engine().filter(|_| !self.view.older_dismissed) else {
            return;
        };
        let version = if version.is_empty() { "an early version".to_string() } else { version };
        let text = format!(
            "An older ludwie ({version}) holds port {port}, so this studio runs beside it. An assistant set up before \
             this version talks to that one instead, and what it changes does not show here."
        );
        let bar = egui::Frame::new().fill(theme::mix(PANEL, theme::WARN, 0.14)).inner_margin(Margin::symmetric(12, 5));
        egui::Panel::top("older").frame(bar).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::dot(ui, theme::WARN);
                ui.label(RichText::new(text).color(TEXT));
                let taking = self.taking_over.is_some();
                let take = format!("Stop it and take port {port}");
                let tip = format!(
                    "stops the older ludwie, saving its song first to open here, so that this studio answers on port \
                     {port}: an assistant set up before reaches it once it starts its ludwie again (restart the \
                     assistant that started the older one)"
                );
                if taking {
                    ui.spinner();
                    ui.label(RichText::new("saving its song, then stopping it ...").color(TEXT_DIM));
                } else if widgets::tool_button(ui, Icon::Loop, &take, true, true).on_hover_text(tip).clicked() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (native, ctx) = (native.clone(), ui.ctx().clone());
                    std::thread::spawn(move || {
                        let _ = tx.send(native.take_over());
                        ctx.request_repaint();
                    });
                    self.taking_over = Some(rx);
                }
                if widgets::tool_button(ui, Icon::Plus, "Connect an assistant", true, true)
                    .on_hover_text("set an assistant up again so that it starts this version: then quit and reopen it")
                    .clicked()
                {
                    self.view.assistants.show();
                }
                if ui.small_button("Later").clicked() {
                    self.view.older_dismissed = true;
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            let (dot, text) = if self.link.mock {
                (theme::WARN, "Demo: it all runs in this page, and nothing is kept".to_string())
            } else if self.link.online {
                (theme::GOOD, format!("connected to {}", self.link.label))
            } else {
                (theme::BAD, format!("offline: {}", self.link.label))
            };
            widgets::dot(ui, dot);
            let r = ui.label(RichText::new(text).size(11.5).color(TEXT_DIM));
            if self.has_state {
                r.on_hover_text(format!("the studio is at the song's state {}", self.state.version));
            }
            if let Some(server) = self.link.server.as_ref().filter(|_| self.link.online) {
                let ears = match self.link.ears {
                    _ if self.server.ears_loading => ", ears loading",
                    Some(true) => ", ears on",
                    Some(false) => ", ears off",
                    None => "",
                };
                if self.link.older {
                    let text = format!("· {server}{ears}, older than this studio ({})", env!("CARGO_PKG_VERSION"));
                    ui.label(RichText::new(text).size(11.0).color(theme::WARN)).on_hover_text(
                        "An older ludwie may not know all this studio asks of it. An assistant set up before this \
                         version starts one of its own: connect it again (? › Connect an assistant…), then quit and \
                         reopen it.",
                    );
                } else {
                    ui.label(RichText::new(format!("· {server}{ears}")).size(11.0).color(TEXT_FAINT));
                }
            }
            if let Connection::Server(url) = &self.home
                && self.link.mock
                && ui.small_button(format!("connect to {url}")).clicked()
            {
                self.actions.push(Action::Connect);
            }
            if let Some(Update::Downloading { version, progress }) = self.native.as_ref().map(|n| n.update()) {
                let text = format!("· downloading ludwie {version}, {:.0}%", progress * 100.0);
                ui.label(RichText::new(text).size(11.0).color(TEXT_FAINT));
            }
            if let Some(e) = self.player.error() {
                ui.label(RichText::new(format!("· audio: {e}")).size(11.0).color(theme::WARN));
            }
            panels::chat::status(ui, &self.state, &mut self.view, panels::chat::now_ms());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // what someone thinks of ludwie, in their words, one click away rather than only in the ? menu
                let feedback = ui.small_button(RichText::new("Feedback").size(11.5).color(TEXT_DIM));
                if feedback.on_hover_text(FEEDBACK_TIP).clicked() {
                    self.view.feedback.show();
                }
                ui.menu_button(RichText::new(" ? ").size(12.0).color(TEXT_DIM), |ui| {
                    if ui.button("Take the tour").clicked() {
                        self.start_tour(0);
                        ui.close();
                    }
                    if ui.button("Connect an assistant…").clicked() {
                        self.view.assistants.show();
                        ui.close();
                    }
                    if ui.button("Keyboard shortcuts  ?").clicked() {
                        self.view.keys.open = true;
                        ui.close();
                    }
                    if ui.button("Send feedback…").on_hover_text(FEEDBACK_TIP).clicked() {
                        self.view.feedback.show();
                        ui.close();
                    }
                    if ui.button("Infinite Radio…").on_hover_text(RADIO_TIP).clicked() {
                        self.view.radio.open = true;
                        ui.close();
                    }
                    // a page speaks what has the keyboard as it moves; the app's window is the screen reader's
                    #[cfg(target_arch = "wasm32")]
                    {
                        let mut speak = ui.ctx().options(|o| o.screen_reader);
                        let r = ui.checkbox(&mut speak, "Speak what has the keyboard");
                        if r.on_hover_text(SPEAK_TIP).changed() {
                            ui.ctx().options_mut(|o| o.screen_reader = speak);
                            self.view.speak = speak;
                        }
                    }
                    ui.menu_button("Look", |ui| {
                        for look in theme::Look::ALL {
                            if ui.radio(self.view.theme.is_none() && self.view.look == look, look.name()).clicked() {
                                self.view.look = look;
                                self.wear(&ui.ctx().clone(), None);
                                ui.close();
                            }
                        }
                        // themes of the person's own, or a community's
                        if !self.view.themes.is_empty() {
                            ui.separator();
                        }
                        let mut worn = None;
                        for t in &self.view.themes {
                            if ui.radio(self.view.theme.as_deref() == Some(t.name.as_str()), &t.name).clicked() {
                                worn = Some(t.clone());
                            }
                        }
                        if let Some(t) = worn {
                            self.wear(&ui.ctx().clone(), Some(t));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Add a theme…").on_hover_text(THEME_TIP).clicked() {
                            crate::pick::choose(ui.ctx(), crate::pick::Want::Theme);
                            ui.close();
                        }
                        let copy_tip = "the look worn now as a theme file, every colour named, to change and add";
                        if ui.button("Copy this look as a theme").on_hover_text(copy_tip).clicked() {
                            let mut t = self.worn();
                            t.name = format!("{} (mine)", t.name);
                            ui.ctx().copy_text(t.to_json());
                            let said =
                                "the look is copied as a theme: paste it into a .json file, change it, and add it";
                            self.toast(said.into(), true, ui.input(|i| i.time));
                            ui.close();
                        }
                    });
                    if let Some(native) = &self.native {
                        if ui.button("Check for updates").clicked() {
                            native.check_for_updates();
                            self.view.update_asked = true;
                            ui.close();
                        }
                        let mut auto = native.automatic_updates();
                        let r = ui.checkbox(&mut auto, "Update automatically").on_hover_text(UPDATES_TIP);
                        if r.changed() {
                            let _ = native.set_automatic_updates(auto);
                        }
                    }
                    if let Some(native) = &self.native {
                        let mut on = native.statistics() == Some(true);
                        let r = ui.checkbox(&mut on, "Send anonymous usage statistics").on_hover_text(STATISTICS_TIP);
                        if r.changed() {
                            let _ = native.set_statistics(on);
                        }
                    }
                    ui.hyperlink_to("Documentation", DOCS);
                    ui.hyperlink_to("Report a problem", REPORT);
                })
                .response
                .on_hover_text("help: the tour, connecting an assistant, the documentation, reporting a problem");
                ui.add_space(6.0);
                let cmd = widgets::cmd_key(ui.ctx());
                let all = egui::Button::new(RichText::new(format!("{cmd}+K all actions")).size(11.0).color(ACCENT));
                let r = ui
                    .add(all.frame(false))
                    .on_hover_text("every action of the studio by name, with where it lives and the key that does it");
                self.view.palette.link = Some(r.rect);
                if r.clicked() {
                    self.view.palette.toggle();
                }
                let keys = format!(
                    "Space play · arrows pick a cell · Enter on/off · B paint · L loop · {cmd}+Z undo · ? every key"
                );
                // the keys, when there is room for them beside what the bar says on its left
                let width = ui.painter().layout_no_wrap(keys.clone(), theme::prop(11.0), TEXT_FAINT.into()).size().x;
                if ui.available_width() > width + 12.0 {
                    ui.label(RichText::new(keys).size(11.0).color(TEXT_FAINT));
                }
            });
        });
    }

    fn dock(&mut self, ui: &mut Ui, now: f64) {
        let tabs = egui::Frame::new().fill(theme::mix(PANEL, BG, 0.4)).inner_margin(Margin {
            left: 8,
            right: 8,
            top: DOCK_TABS_TOP,
            bottom: 0,
        });
        tabs.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let chosen = &mut self.view.tab;
            let mut tab_button = |ui: &mut Ui, tab: Tab| {
                let active = *chosen == tab;
                let font = if active { theme::medium(13.0) } else { theme::prop(13.0) };
                let galley = ui.painter().layout_no_wrap(tab.label().to_string(), font, TEXT.into());
                let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 28.0, DOCK_TAB_H), Sense::click());
                let fill = if active {
                    PANEL.into()
                } else if r.hovered() {
                    theme::mix(PANEL, BG, 0.15)
                } else {
                    Color32::TRANSPARENT
                };
                ui.painter().rect_filled(rect, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, fill);
                if active {
                    ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, vec2(rect.width(), 2.0)), 1.0, ACCENT);
                }
                let c = if active {
                    TEXT.into()
                } else if r.hovered() {
                    theme::mix(TEXT_DIM, TEXT, 0.5)
                } else {
                    TEXT_DIM.into()
                };
                ui.painter().galley(rect.center() - galley.size() / 2.0, galley, c);
                if r.on_hover_text(tab.tip()).clicked() {
                    *chosen = tab;
                }
            };
            widgets::row(ui, "dock_tabs", |ui, side| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let end = side == widgets::Side::Right;
                for tab in Tab::ALL.into_iter().filter(|t| t.at_the_end() == end) {
                    tab_button(ui, tab);
                }
            });
        });
        let mut cx = Cx {
            state: &mut self.state,
            view: &mut self.view,
            player: &mut self.player,
            out: &mut self.out,
            sounds: self.sounds.as_ref(),
            server: self.server_url.as_deref(),
            now,
        };
        match cx.view.tab {
            Tab::Sequencer => panels::sequencer::show(ui, &mut cx),
            Tab::Mixer => panels::mixer::show(ui, &mut cx),
            Tab::Parts => panels::parts::show(ui, &mut cx),
            // a part's range taller than the dock scrolls, rather than pushing the dock up over the arrangement
            Tab::Notes => {
                egui::ScrollArea::vertical().id_salt("roll_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    panels::roll::show(ui, &mut cx);
                });
            }
            Tab::Harmony => {
                egui::ScrollArea::vertical().id_salt("harmony_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    panels::harmony::show(ui, &mut cx);
                });
            }
            Tab::Sounds => panels::library::show(ui, &mut cx),
            // tabs once, views now (`Main`): never chosen in the dock (`Tab::ALL`)
            Tab::Script | Tab::Graph | Tab::Log => panels::log::show(ui, &mut cx),
        }
    }
}

/// commands the studio shows before the server confirms them: `edits::apply`'s, and the scripts the graph sends for
/// the master's loudness
fn is_edit(what: &str) -> bool {
    matches!(
        what,
        "set_tempo"
            | "set_key"
            | "set_swing"
            | "set_progression"
            | "set_section"
            | "add_section"
            | "remove_section"
            | "move_section"
            | "toggle_layer"
            | "set_drum_step"
            | "set_drum_pattern"
            | "set_trig"
            | "set_lane"
            | "set_part"
            | "add_track"
            | "remove_track"
            | "set_notes"
            | "set_mix"
            | "set_fx"
            | "tune"
            | "run_script"
            | "together"
            | "rename_song"
            | "split_section"
    )
}

fn short_error(e: &str) -> String {
    let lower = e.to_lowercase();
    if lower.contains("refused") {
        "(connection refused)".into()
    } else if lower.contains("timed out") || lower.contains("timeout") {
        "(timed out)".into()
    } else if lower.contains("dns") || lower.contains("resolve") {
        "(unknown host)".into()
    } else if e.is_empty() {
        String::new()
    } else {
        let s: String = e.chars().take(90).collect();
        format!("({s})")
    }
}

fn set_title(ctx: &egui::Context, title: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.to_string()));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            doc.set_title(title);
        }
    }
}

impl Studio {
    /// The window closed, or the app quit, while the song has changes its project's folder does not have yet (design
    /// 0026): the close waits, and a window asks whether to save them (`closing_dialog`); saved, the window closes. A
    /// song in the demo, which keeps nothing, has no changes to ask about.
    #[cfg(not(target_arch = "wasm32"))]
    fn ask_before_closing(&mut self, ctx: &egui::Context) {
        use panels::Closing;
        let asked = ctx.input(|i| i.viewport().close_requested());
        match self.view.closing {
            Closing::No if asked && self.state.unsaved && self.server_url.is_some() => {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.view.closing = Closing::Asking;
            }
            Closing::Asking if asked => ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose),
            Closing::Saving if !self.state.unsaved => {
                self.view.closing = Closing::Done;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            // the copy's command sent: closed once it has gone out to ludwie
            Closing::Dropping if self.out.is_empty() && self.inflight == 0 => {
                self.view.closing = Closing::Done;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Closing::Saving | Closing::Dropping if asked => ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose),
            _ => {}
        }
    }

    /// what the window asking about changes not saved, before it closes, was answered (`ask_before_closing`)
    #[cfg(not(target_arch = "wasm32"))]
    fn closing_dialog(&mut self, ctx: &egui::Context) {
        use panels::Closing;
        if self.view.closing != Closing::Asking {
            return;
        }
        let title = self.state.song.as_ref().map_or_else(|| "The song".to_string(), |s| format!("“{}”", s.title));
        egui::Window::new("Save the changes?")
            .fits(ctx, egui::Id::unique("closing"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                crate::widgets::fit(ui, |ui| {
                    ui.set_width(400.0);
                    ui.label(RichText::new(format!("{title} has changes that are not saved.")).strong());
                    ui.label(RichText::new("Save them in the song's folder before ludwie closes?").color(TEXT_DIM));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if widgets::primary(ui, "Save", true).clicked() {
                            self.out.push(Command::Save { path: None, stems: false });
                            self.view.closing = Closing::Saving;
                        }
                        if ui.button("Don't save").on_hover_text("close, and let the changes go").clicked() {
                            // and the copy kept against a crash goes too, so the next start does not offer it
                            self.out.push(Command::DropCopy {});
                            self.view.closing = Closing::Dropping;
                        }
                        if ui.button("Cancel").on_hover_text("keep the window open").clicked() {
                            self.view.closing = Closing::No;
                        }
                    });
                })
            });
    }

    /// The page's title, as the app's window's (`desktop::title`): the song's, with a dot first while it has changes
    /// its project's folder does not have yet, and the studio's.
    #[cfg(target_arch = "wasm32")]
    fn page_title(&mut self) {
        let song = self.state.song.as_ref().map(|s| s.title.trim()).filter(|t| !t.is_empty());
        let title = match song {
            Some(s) if self.state.unsaved => format!("• {s} — ludwie"),
            Some(s) => format!("{s} — ludwie"),
            None => "ludwie studio".to_string(),
        };
        if title != self.page_title {
            if let Some(document) = web_sys::window().and_then(|w| w.document()) {
                document.set_title(&title);
            }
            self.page_title = title;
        }
    }
}

impl eframe::App for Studio {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        for ev in self.backend.update(now) {
            self.handle(ev, now);
        }
        self.link.retry_in = self.backend.retry_in(now);
        self.player.tick();
        self.ask_windows();
        self.apply_pending(ctx, now);
        // the media keys, Now Playing and the notifications, while the window is hidden too
        #[cfg(not(target_arch = "wasm32"))]
        self.desktop.tick(ctx, &self.state, &mut self.player);
        // the window closed with changes not saved: it waits while a window asks about them
        #[cfg(not(target_arch = "wasm32"))]
        self.ask_before_closing(ctx);
        // in a browser, the page's title says the song as the app's window does, with its unsaved dot
        #[cfg(target_arch = "wasm32")]
        self.page_title();
        // Save As chose where the project goes: ludwie saves it there, and it is the project from then on
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = crate::keep::placed() {
            // a project is a folder: a file the dialog let the person replace is still a file there, and ludwie does not
            // delete it, so it says so rather than fail to save
            if dir.is_file() {
                let name =
                    dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into_owned());
                self.toast(
                    format!("“{name}” is a file, not a project folder: Save As again with another name"),
                    false,
                    now,
                );
            } else {
                self.out.push(Command::Save { path: Some(dir.display().to_string()), stems: false });
            }
        }
        self.deliver(now);
        self.finish_update(ctx, now);
        if let Some((path, file)) = self.view.save_file.take()
            && self.backend.save_file(&path, &file)
        {
            self.toast(format!("making {file}"), true, now);
        }
        if std::mem::take(&mut self.view.project_file) {
            self.project_file(now);
        }
        if self.view.download.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.update_loop();
        // keeps retries and mock jobs going while the window is hidden too
        if let Some(s) = self.backend.next_wake(now) {
            ctx.request_repaint_after(Duration::from_secs_f64(s));
        }
        // a scripted run must not stall behind other windows (macOS stops painting occluded ones)
        #[cfg(not(target_arch = "wasm32"))]
        if self.plan.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // the look this frame is drawn in: the person's, or the system's as it is now
        theme::follow(&ctx);
        let now = ctx.input(|i| i.time);
        self.view.anchors = Default::default();
        self.shortcuts(&ctx);
        #[cfg(any(not(target_arch = "wasm32"), feature = "plan"))]
        self.run_plan(&ctx, now);

        let bar = egui::Frame::new().fill(PANEL.into()).inner_margin(Margin::symmetric(12, 0));
        {
            let mut cx = Cx {
                state: &mut self.state,
                view: &mut self.view,
                player: &mut self.player,
                out: &mut self.out,
                sounds: self.sounds.as_ref(),
                server: self.server_url.as_deref(),
                now,
            };
            egui::Panel::top("transport")
                .frame(bar)
                .exact_size(panels::transport::TOP_BAR)
                .show_separator_line(false)
                .show(ui, |ui| {
                    #[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
                    title_bar(ui);
                    panels::transport::top_row(ui, &mut cx)
                });
            let tools = egui::Frame::new()
                .fill(theme::mix(PANEL, BG, 0.35))
                .inner_margin(Margin::symmetric(12, 0))
                .stroke(Stroke::new(1.0, LINE_SOFT));
            egui::Panel::top("toolbar")
                .frame(tools)
                .exact_size(40.0)
                .show(ui, |ui| panels::transport::toolbar(ui, &mut cx));
        }
        if let Some(native) = self.native.clone() {
            self.update_bar(ui, &native, now);
            self.older_bar(ui, &native, now);
        }
        if self.fallback_to_demo && !self.link.ever && !self.link.mock && self.link.error.is_some() {
            self.fallback_to_demo = false;
            self.actions.push(Action::UseDemo);
        } else if !self.link.mock && !self.link.online && self.link.error.is_some() {
            self.banner(ui);
        }
        let status = egui::Frame::new()
            .fill(theme::mix(PANEL, BG, 0.5))
            .inner_margin(Margin::symmetric(12, 0))
            .stroke(Stroke::new(1.0, LINE_SOFT));
        egui::Panel::bottom("status").frame(status).exact_size(24.0).show(ui, |ui| self.status_bar(ui));

        // the arrangement between the inspector and the dock; the signal flow with the window to itself but for the
        // toolbars (its own inspector beside it); the script beside the inspector and the verdict, without the dock
        let main = self.view.main;
        if main != panels::Main::Arrangement {
            self.view.anchors.editors = None;
        }
        if main == panels::Main::Flow {
            self.view.anchors.side = None;
        }
        if self.state.song.is_some() && main != panels::Main::Flow {
            let side = egui::Frame::new()
                .fill(PANEL.into())
                .inner_margin(Margin::same(10))
                .stroke(Stroke::new(1.0, LINE_SOFT));
            let shown = egui::Panel::right("side")
                .frame(side)
                .resizable(true)
                .default_size(350.0)
                .size_range(290.0..=600.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("side_scroll").auto_shrink([false, false]).show(ui, |ui| {
                        let mut cx = Cx {
                            state: &mut self.state,
                            view: &mut self.view,
                            player: &mut self.player,
                            out: &mut self.out,
                            sounds: self.sounds.as_ref(),
                            server: self.server_url.as_deref(),
                            now,
                        };
                        panels::inspector::show(ui, &mut cx);
                        panels::inspector::track(ui, &mut cx);
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        panels::verdict::show(ui, &mut cx);
                    });
                });
            self.view.anchors.side = Some(shown.response.rect);
        }
        if self.state.song.is_some() && main == panels::Main::Arrangement {
            let dock = egui::Frame::new().fill(PANEL.into()).stroke(Stroke::new(1.0, LINE));
            // the mixer's strips stand whole: while its tab shows, the dock is at least as tall as a strip under its
            // tabs, where the window has the room
            let need = (self.view.tab == Tab::Mixer).then_some(panels::mixer::DOCK_HEIGHT);
            let (first, range) = dock_sizes(ui.available_height(), need);
            let shown = egui::Panel::bottom("dock")
                .frame(dock)
                .resizable(true)
                .default_size(first)
                .size_range(range)
                .show(ui, |ui| self.dock(ui, now));
            self.view.anchors.editors = Some(shown.response.rect);
        }

        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::CANVAS.into())).show(ui, |ui| {
            if self.state.song.is_some() {
                let mut cx = Cx {
                    state: &mut self.state,
                    view: &mut self.view,
                    player: &mut self.player,
                    out: &mut self.out,
                    sounds: self.sounds.as_ref(),
                    server: self.server_url.as_deref(),
                    now,
                };
                match cx.view.main {
                    panels::Main::Arrangement => panels::arrange::show(ui, &mut cx),
                    panels::Main::Flow => panels::graph::show(ui, &mut cx),
                    panels::Main::Script => panels::script::show(ui, &mut cx),
                }
            } else if self.has_state {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.3);
                    ui.label(RichText::new("No song yet").size(22.0).color(TEXT));
                    ui.label(
                        RichText::new("Make one: pick a genre and ludwie writes, arranges and mixes it.")
                            .color(TEXT_DIM),
                    );
                    ui.add_space(10.0);
                    if widgets::tool_button(ui, Icon::New, "New song", true, true).clicked() {
                        self.view.new_song.open = true;
                    }
                    ui.add_space(6.0);
                    if widgets::tool_button(ui, Icon::Radio, "Listen to Infinite Radio", true, false)
                        .on_hover_text(RADIO_TIP)
                        .clicked()
                    {
                        self.view.radio.open = true;
                    }
                    ui.add_space(6.0);
                    if widgets::tool_button(ui, Icon::Plus, "Connect an assistant", true, false).clicked() {
                        self.view.assistants.show();
                    }
                    // the projects worked on most recently, to carry on with one (design 0026)
                    if !self.state.recent.is_empty() {
                        ui.add_space(22.0);
                        ui.label(RichText::new("Recent").strong().color(TEXT_DIM));
                        ui.add_space(4.0);
                        if let Some(folder) = panels::transport::recent_list(ui, &self.state.recent, 6) {
                            self.out.push(Command::Load { path: folder });
                        }
                    }
                });
            } else {
                self.welcome(ui);
            }
        });
        let can_hear = self.backend.can_hear();
        // the window closing with changes not saved, asked about (design 0026)
        #[cfg(not(target_arch = "wasm32"))]
        self.closing_dialog(&ctx);
        {
            let mut cx = Cx {
                state: &mut self.state,
                view: &mut self.view,
                player: &mut self.player,
                out: &mut self.out,
                sounds: self.sounds.as_ref(),
                server: self.server_url.as_deref(),
                now,
            };
            // a song a crash left, offered once (design 0026)
            if let Some(offer) = cx.state.recovery.clone()
                && let Some(keep) = panels::transport::recovery_offer(&ctx, &offer)
            {
                cx.out.push(Command::Recover { keep });
            }
            panels::transport::new_song_dialog(&ctx, &mut cx);
            panels::transport::change_genre_dialog(&ctx, &mut cx);
            panels::arrange::add_track_dialog(&ctx, &mut cx);
            panels::publish::dialog(&ctx, &mut cx);
            panels::record::dialog(&ctx, &mut cx);
            panels::hears::dialog(&ctx, &mut cx);
            panels::import::dialog(&ctx, &mut cx);
            panels::import::pieces(&ctx, &mut cx);
            panels::phone::dialog(&ctx, &mut cx);
            panels::radio::dialog(&ctx, &mut cx);
            panels::keys::dialog(&ctx, &mut cx);
            panels::feedback::dialog(&ctx, &mut cx);
            cx.view.chat.follow(cx.state);
            panels::chat::dialog(&ctx, &mut cx, panels::chat::now_ms());
            cx.view.palette.can_hear = can_hear;
            // an action of the palette's, picked there or by its key
            let keyed = panels::keys::answer(&ctx, &mut cx);
            match panels::palette::show(&ctx, &mut cx).or(keyed) {
                Some(panels::palette::Asked::Open) => crate::pick::choose(&ctx, crate::pick::Want::Song),
                Some(panels::palette::Asked::Tour) => self.start_tour(0),
                None => {}
            }
        }
        if let Some(on) = self.view.phone.ask.take() {
            self.backend.phone(on);
        }
        if let Some(agent) = self.view.chat.ask.take()
            && self.backend.chat_agent(agent)
        {
            self.inflight += 1;
            self.inflight_since = now;
        }
        if let Some(t) = self.view.phone.report.take() {
            self.backend.transport(t);
        }
        if let Some(bytes) = self.view.publish.upload.take() {
            self.inflight += 1;
            self.inflight_since = now;
            self.backend.upload_artwork(bytes);
        }
        // a recording dropped on the studio goes to the Add a recording window (a picture dropped while Publish is
        // open is the release's artwork)
        if !self.view.publish.open
            && let Some(file) = ctx.input(|i| i.raw.dropped_files.first().cloned())
        {
            crate::pick::read_dropped(&ctx, crate::pick::Want::Recording, file);
        }
        let ctx = ui.ctx().clone();
        self.take_picks(&ctx, now);
        if let Some(q) = self.view.import.search.take() {
            self.backend.search_library(&q);
        }
        for (among, q) in std::mem::take(&mut self.view.search.asks) {
            self.backend.search(&among, &q);
        }
        // a search field waiting for the engine's model asks its words again in a while, whether or not anything moves
        if let Some(s) = self.view.search.again() {
            ctx.request_repaint_after(Duration::from_secs_f64(s));
        }
        if let Some(q) = self.view.palette.ask.take() {
            self.backend.find(&q, crate::panels::palette::SHOWN);
        }
        if let Some(wav) = self.view.palette.say.take() {
            self.backend.hear(wav);
        }
        if let Some(panels::import::Offer { file, found, kinds, span }) = self.view.import.offer.take() {
            self.inflight += 1;
            self.inflight_since = now;
            self.backend.offer_pieces(file.bytes.clone(), &file.name, found, kinds, span);
        }
        if let Some(file) = self.view.import.next_to_hear() {
            self.inflight += 1;
            self.inflight_since = now;
            self.backend.listen(&panels::Listen {
                file,
                remake: None,
                flip: false,
                rebuild: false,
                sample: false,
                how: None,
                sections: Vec::new(),
                every: None,
                groove: false,
                found: None,
                recording: true,
                ticket: None,
                span: None,
            });
        }
        if let Some(l) = self.view.listen.take() {
            self.inflight += 1;
            self.inflight_since = now;
            self.view.analyzing = true;
            if listen_pauses(&l) {
                self.player.pause();
            }
            if l.remake.is_some() {
                self.view.section = 0;
                self.view.track = None;
                self.view.script.dirty = false;
            }
            self.view.hears.sending(l.file.clone());
            self.backend.listen(&l);
        }
        if let Some(t) = self.view.record.upload.take() {
            self.inflight += 1;
            self.inflight_since = now;
            self.backend.upload_take(t, false);
        }
        if let Some(t) = self.view.import.upload.take() {
            self.inflight += 1;
            self.inflight_since = now;
            self.backend.upload_take(t, true);
        }
        if let Some((id, wav)) = self.view.record.check_upload.take() {
            self.inflight += 1;
            self.inflight_since = now;
            self.backend.upload_pitch_check(wav, id);
        }
        if let Some(release) = &self.state.release
            && let Some(v) = self.view.publish.wants_preview(release)
        {
            self.backend.fetch_preview(v);
        }
        panels::assistants::dialog(&ctx, &mut self.view.assistants, self.native.as_ref());
        // the first time, once the studio is up; a scripted run starts it only when asked
        #[cfg(any(not(target_arch = "wasm32"), feature = "plan"))]
        let scripted = self.plan.is_some();
        #[cfg(all(target_arch = "wasm32", not(feature = "plan")))]
        let scripted = false;
        if self.has_state && !self.view.tour_done && self.view.tour.is_none() && !scripted {
            self.start_tour(0);
        }
        let done = self.view.tour_done;
        crate::tour::show(&ctx, &mut self.view, self.native.as_ref());
        // remembered at once: eframe saves only every 30 s on the web, and a skipped tour should stay skipped
        if self.view.tour_done
            && !done
            && let Some(storage) = frame.storage_mut()
        {
            self.save(storage);
            storage.flush();
        }

        if self.view.reference_open {
            self.reference_window(&ctx);
        }
        self.heard_window(&ctx);
        if self.view.reference_open && self.view.reference.is_none() && !self.view.reference_loading {
            self.view.reference_loading = true;
            self.backend.fetch_reference();
        }

        for action in std::mem::take(&mut self.actions) {
            match action {
                Action::Retry => self.backend.retry(),
                Action::UseDemo => self.switch(Connection::Mock, &ctx),
                Action::Connect => self.switch(self.home.clone(), &ctx),
            }
        }
        self.flush(now);

        let mut wake: Option<f64> = None;
        let mut soon = |s: f64| wake = Some(wake.map_or(s, |w: f64| w.min(s)));
        if self.player.is_playing() {
            soon(1.0 / 40.0);
        }
        if self.player.is_loading() || self.pending.is_some() {
            soon(0.08);
        }
        if let Some(s) = self.backend.next_wake(now) {
            soon(s);
        }
        if let Some(t) = &self.view.toast
            && now - t.at < 6.0
        {
            soon((6.0 - (now - t.at)).max(0.05));
        }
        // the updater works on its own thread: look again while it is busy, or just after the start
        match self.native.as_ref().map(|n| n.update()) {
            Some(Update::Downloading { .. }) => soon(0.5),
            Some(Update::None) if self.view.update_asked || now < 120.0 => soon(2.0),
            _ => {}
        }
        if let Some(w) = wake {
            ctx.request_repaint_after(Duration::from_secs_f64(w));
        }
        widgets::focus_ring(&ctx);
        widgets::pointer(&ctx);
        self.had_focus = ctx.memory(|m| m.focused());
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        crate::settings::Prefs::of(&self.view).save(storage);
        #[cfg(target_arch = "wasm32")]
        crate::themes::store(&self.view.themes, storage);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(plan) = self.plan.as_mut() {
            plan.feed(raw_input);
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Color32::from(BG).to_normalized_gamma_f32()
    }

    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(&mut *self)
    }
}

/// On a Mac, where the top bar is the window's title bar (`run_native_with`): dragging its background moves the window,
/// and a double-click on it does what the system's settings say a title bar's does (zoom, unless they say minimize or
/// nothing). AppKit sends the clicks there to the studio, its own buttons' aside, so the studio does both; the bar's
/// controls, laid over its background after, take their own clicks. The bar never takes the keyboard, and a drag moves
/// the window only from its background: one begun on a control is the control's, whether it senses clicks (a button)
/// or drags alone (the volume's slider, whose drag egui gives it as it lies over the bar).
#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
fn title_bar(ui: &mut Ui) {
    let id = ui.scope_id().with("title_bar");
    // clicks and drags without focus: `Sense::click_and_drag` would let a click on the bar take the keyboard, ringed
    let r = ui.interact(ui.max_rect(), id, Sense::CLICK | Sense::DRAG);
    // where the press went down: on the bar's background, or on a control over it (what egui would click there, or
    // drag: the volume's slider senses drags alone)
    let on_bar = id.with("pressed on the bar");
    if ui.input(|i| i.pointer.primary_pressed()) {
        let background =
            ui.ctx().viewport(|v| v.hits.click.is_none_or(|w| w.id == id) && v.hits.drag.is_none_or(|w| w.id == id));
        ui.ctx().data_mut(|d| d.insert_temp(on_bar, background));
    }
    let from_background = ui.ctx().data(|d| d.get_temp(on_bar)).unwrap_or(true);
    if r.double_clicked() && from_background {
        match double_click() {
            DoubleClick::Zoom => {
                let zoomed = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!zoomed));
            }
            DoubleClick::Minimize => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            DoubleClick::Nothing => {}
        }
    } else if r.drag_started_by(egui::PointerButton::Primary) && from_background {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// what a double-click on a window's title bar does, as the person set it in the system's settings
#[cfg(any(test, all(target_os = "macos", not(target_arch = "wasm32"))))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DoubleClick {
    Zoom,
    Minimize,
    Nothing,
}

#[cfg(any(test, all(target_os = "macos", not(target_arch = "wasm32"))))]
impl DoubleClick {
    /// from the value of the setting (`AppleActionOnDoubleClick`): none set, or "Fill", zooms, as macOS does by default
    fn from_setting(value: &str) -> DoubleClick {
        match value.trim() {
            "Minimize" => DoubleClick::Minimize,
            "None" | "Do Nothing" => DoubleClick::Nothing,
            _ => DoubleClick::Zoom,
        }
    }
}

/// what the arrangement keeps above the dock: its header, its ruler, its sections and a few tracks, and its master band
const ARRANGEMENT_MIN: f32 = 220.0;
/// the shortest a dock is drawn: its tabs and a row of what they show
const DOCK_MIN: f32 = 120.0;
/// the dock's row of tabs: the tabs, and the margin of its frame above them
const DOCK_TAB_H: f32 = 30.0;
const DOCK_TABS_TOP: i8 = 4;
pub(crate) const DOCK_TAB_ROW: f32 = DOCK_TABS_TOP as f32 + DOCK_TAB_H;

/// How tall the dock under the arrangement may be in `room` points, and how tall it is first: as tall as it is dragged,
/// up to what leaves the arrangement the room it takes (`ARRANGEMENT_MIN`), and no shorter than a tab of it can be drawn;
/// first about two fifths of the room. A window made smaller shrinks the dock before the arrangement, which a dock kept
/// at its height squeezed until the arrangement's rows were drawn over one another. With `need` (the Mixer's tab: a
/// strip under the tabs), the dock is at least that tall where the room allows, so that it grows to it when the tab
/// is chosen.
fn dock_sizes(room: f32, need: Option<f32>) -> (f32, std::ops::RangeInclusive<f32>) {
    let most = (room - ARRANGEMENT_MIN).clamp(DOCK_MIN, 800.0);
    let least = need.map_or(DOCK_MIN, |n| n.clamp(DOCK_MIN, most));
    ((room * 0.38).clamp(200.0, 360.0).min(most).max(least), least..=most)
}

/// the system's setting for a double-click on a title bar, read once
#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
fn double_click() -> DoubleClick {
    static SET: std::sync::OnceLock<DoubleClick> = std::sync::OnceLock::new();
    *SET.get_or_init(|| {
        let out = std::process::Command::new("defaults").args(["read", "-g", "AppleActionOnDoubleClick"]).output();
        let value = out.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        DoubleClick::from_setting(value.as_deref().unwrap_or(""))
    })
}

/// Whether `cmd` starts a long job that makes a new song or remakes the open one (a new song, a remake or a flip, a song
/// like a recording, the song in another genre), or that samples a recording into it or takes its groove (a file or a
/// free library's recording alike, as `listen_pauses` has it for a file sent): the song playing pauses as it starts,
/// rather than playing on while it is being replaced.
fn pauses(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::NewSong { .. }
            | Command::Remake { .. }
            | Command::SongLike { .. }
            | Command::ChangeGenre { .. }
            | Command::SampleSong { .. }
            | Command::ExtractGroove { .. }
    )
}

/// Whether a recording sent to ludwie starts such a job: remade, flipped or rebuilt into a new song, sampled into the
/// open one, or its groove taken for it. One sent only to be heard leaves the song playing.
fn listen_pauses(l: &panels::Listen) -> bool {
    l.remake.is_some() || l.sample || l.groove
}

/// The play request (`State.play_request`) the studio follows now: one whose id it has not seen (`seen`), unless it was
/// already there when the studio first saw the state (`first`), which it only notes, so that opening the studio does not
/// play a request made before it opened.
fn follow_play(
    seen: &mut u64,
    first: bool,
    request: Option<&ludwie_api::PlayRequest>,
) -> Option<ludwie_api::PlayRequest> {
    let r = request?;
    if r.id == *seen {
        return None;
    }
    *seen = r.id;
    (!first).then(|| r.clone())
}

/// Whether the studio opens its Play from a phone window now: an assistant asked to show the phone's page to the person
/// (`State.phone_asked`, a count) since the studio last saw the count (`seen`). Asks made before the studio first saw the
/// state (`first`) are only noted, and a count that went down (ludwie started again) is noted too.
fn follow_phone(seen: &mut u64, first: bool, asked: u64) -> bool {
    let new = asked > *seen;
    *seen = asked;
    new && !first
}

#[cfg(test)]
mod tests {
    /// An assistant's ask to show the phone's page opens the window once; asks made before the studio opened, and a
    /// count that starts again from nought when ludwie does, open nothing.
    #[test]
    fn an_ask_to_show_the_phone_page_opens_the_window_once() {
        let mut seen = 0;
        assert!(!follow_phone(&mut seen, true, 2), "asked before the studio opened");
        assert!(!follow_phone(&mut seen, false, 2), "noted already");
        assert!(follow_phone(&mut seen, false, 3));
        assert!(!follow_phone(&mut seen, false, 3), "once");
        assert!(!follow_phone(&mut seen, false, 0), "ludwie started again");
        assert!(follow_phone(&mut seen, false, 1), "its first ask");
    }

    /// An assistant's request to play is followed once, when its id is new; one there when the studio first sees the
    /// state is noted and not played; a stop is followed as a request of its own.
    #[test]
    fn a_request_to_play_is_followed_once_and_not_one_made_before_the_studio_opened() {
        let req = |id, secs, stop| ludwie_api::PlayRequest { id, secs, stop };
        let mut seen = 0;
        assert_eq!(follow_play(&mut seen, true, Some(&req(3, 12.0, false))), None, "made before the studio opened");
        assert_eq!(seen, 3);
        assert_eq!(follow_play(&mut seen, false, Some(&req(3, 12.0, false))), None, "followed or noted once");
        assert_eq!(follow_play(&mut seen, false, Some(&req(4, 30.5, false))), Some(req(4, 30.5, false)));
        assert_eq!(follow_play(&mut seen, false, Some(&req(4, 30.5, false))), None);
        assert_eq!(follow_play(&mut seen, false, Some(&req(5, 0.0, true))), Some(req(5, 0.0, true)), "a stop");
        assert_eq!(follow_play(&mut seen, false, None), None, "no request");
    }

    use super::*;

    /// A new song, a remake, a song like a recording and a change of genre pause the song playing, as do a recording
    /// remade, flipped, rebuilt, sampled in or grooved; an edit, a render and a recording sent only to be heard do not.
    #[test]
    fn a_long_job_that_makes_or_remakes_the_song_pauses_it() {
        assert!(pauses(&Command::NewSong {
            genre: "house".into(),
            seed: None,
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        }));
        assert!(pauses(&Command::ChangeGenre { genre: "trip_hop".into(), seed: None }));
        // a free library's recording sampled in, or its groove taken, as a file sent to be (Bugbot, on #502)
        let library = || "library:freesound:629052".to_string();
        let sample = Command::SampleSong {
            path: library(),
            count: None,
            bars: None,
            find: None,
            sections: Vec::new(),
            how: None,
            every: None,
            kinds: Vec::new(),
            start: None,
            end: None,
        };
        assert!(pauses(&sample));
        assert!(pauses(&Command::ExtractGroove { path: library(), name: None, lanes: Vec::new(), bpm: None }));
        assert!(!pauses(&Command::Render { stems: false }));
        assert!(!pauses(&Command::Undo));
        // a recording sent: to be remade (or flipped), sampled in, its groove taken, or only heard
        let sent = |remake: bool, sample: bool, groove: bool| panels::Listen {
            file: std::sync::Arc::new(crate::pick::Picked { name: "a.mp3".into(), bytes: Vec::new(), folder: None }),
            remake: remake.then(|| ("house".to_string(), None)),
            flip: remake,
            rebuild: false,
            sample,
            how: None,
            sections: Vec::new(),
            every: None,
            groove,
            found: None,
            recording: false,
            ticket: None,
            span: None,
        };
        assert!(!listen_pauses(&sent(false, false, false)), "heard only");
        assert!(listen_pauses(&sent(true, false, false)), "flipped");
        assert!(listen_pauses(&sent(false, true, false)), "sampled in");
        assert!(listen_pauses(&sent(false, false, true)), "its groove taken");
    }
    #[cfg(target_os = "macos")]
    use eframe::egui::{Pos2, Rect, pos2};

    #[test]
    fn a_window_made_smaller_shrinks_the_dock_before_the_arrangement() {
        // as the studio opens in a full window: the dock about two fifths of it, and draggable up to what leaves the
        // arrangement its room
        let (first, range) = dock_sizes(880.0, None);
        assert!((first - 334.4).abs() < 1e-3 && *range.end() == 660.0, "{first} {range:?}");
        // a short window: the arrangement keeps its room, and the dock, however tall it was, is the rest
        let (first, range) = dock_sizes(430.0, None);
        assert_eq!((first, *range.end()), (200.0, 430.0 - ARRANGEMENT_MIN));
        // a window shorter still: the dock as short as a tab of it is drawn
        let (first, range) = dock_sizes(250.0, None);
        assert_eq!((first, *range.start(), *range.end()), (DOCK_MIN, DOCK_MIN, DOCK_MIN));
    }

    #[test]
    fn the_mixers_tab_makes_the_dock_as_tall_as_a_strip_where_the_window_has_the_room() {
        let need = Some(panels::mixer::DOCK_HEIGHT);
        // a full window: the dock at least as tall as a strip under its tabs, however short it was dragged
        let (first, range) = dock_sizes(880.0, need);
        assert_eq!(*range.start(), panels::mixer::DOCK_HEIGHT);
        assert!(first >= panels::mixer::DOCK_HEIGHT, "{first}");
        // a window too short for it: the arrangement keeps its room, and the dock is what is left
        let (first, range) = dock_sizes(430.0, need);
        assert_eq!((first, *range.start(), *range.end()), (210.0, 210.0, 210.0));
        // the other tabs leave the dock as short as it is dragged
        assert_eq!(*dock_sizes(880.0, None).1.start(), DOCK_MIN);
    }

    /// the pointer pressed at `at`, moved to `to` (none: released where it was pressed) over a top bar of a title bar
    /// and a button laid over it: whether the window was asked to move, and whether anything took the keyboard
    #[cfg(target_os = "macos")]
    fn on_the_title_bar(at: Pos2, to: Option<Pos2>) -> (bool, bool) {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 58.0));
        let mut asked_to_move = false;
        let mut volume = 0.5f32;
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                title_bar(ui);
                ui.put(Rect::from_min_size(pos2(200.0, 14.0), vec2(40.0, 30.0)), egui::Button::new("Play"));
                ui.put(
                    Rect::from_min_size(pos2(300.0, 14.0), vec2(100.0, 30.0)),
                    egui::Slider::new(&mut volume, 0.0..=1.0),
                );
            });
            // the fonts' textures, which nothing draws here
            out.textures_delta.clear();
            asked_to_move |= out
                .viewport_output
                .values()
                .any(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::StartDrag)));
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![button(at, true)]);
        match to {
            Some(to) => {
                for k in 1..=5 {
                    frame(vec![egui::Event::PointerMoved(at + (to - at) * (k as f32 / 5.0))]);
                }
                frame(vec![button(to, false)]);
            }
            None => frame(vec![button(at, false)]),
        }
        frame(vec![]);
        (asked_to_move, ctx.memory(|m| m.focused()).is_some())
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_double_click_on_the_volume_s_slider_leaves_the_window_as_it_is() {
        // what a double-click at `at` asks of the window: zoom or minimise, as the system's settings say
        let zooms = |at: Pos2| {
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 58.0));
            let mut volume = 0.5f32;
            let mut asked = false;
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            let frames = [
                vec![egui::Event::PointerMoved(at)],
                vec![button(true)],
                vec![button(false)],
                vec![button(true)],
                vec![button(false)],
                vec![],
            ];
            for events in frames {
                let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    title_bar(ui);
                    ui.put(
                        Rect::from_min_size(pos2(300.0, 14.0), vec2(100.0, 30.0)),
                        egui::Slider::new(&mut volume, 0.0..=1.0),
                    );
                });
                out.textures_delta.clear();
                asked |= out.viewport_output.values().any(|v| {
                    v.commands
                        .iter()
                        .any(|c| matches!(c, egui::ViewportCommand::Maximized(_) | egui::ViewportCommand::Minimized(_)))
                });
            }
            asked
        };
        // on the bar's background it does what the system's settings say a title bar's double-click does
        assert_eq!(zooms(pos2(600.0, 29.0)), double_click() != DoubleClick::Nothing);
        // on the slider, nothing
        assert!(!zooms(pos2(350.0, 29.0)));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_title_bar_never_takes_the_keyboard_and_moves_the_window_only_from_its_background() {
        // a click on its background: nothing takes the keyboard, and the window stays
        assert_eq!(on_the_title_bar(pos2(500.0, 29.0), None), (false, false));
        // a drag from its background moves the window
        assert!(on_the_title_bar(pos2(500.0, 29.0), Some(pos2(560.0, 29.0))).0);
        // a drag begun on the button is the button's: the window stays
        assert!(!on_the_title_bar(pos2(220.0, 29.0), Some(pos2(280.0, 29.0))).0);
        // and one begun on the volume's slider, which senses drags alone, is the slider's
        assert!(!on_the_title_bar(pos2(330.0, 29.0), Some(pos2(380.0, 29.0))).0);
    }
    use serde_json::json;

    #[test]
    fn a_double_click_on_the_mac_title_bar_does_what_the_systems_settings_say() {
        for (setting, does) in [
            ("", DoubleClick::Zoom),
            ("Maximize\n", DoubleClick::Zoom),
            ("Fill", DoubleClick::Zoom),
            ("Minimize\n", DoubleClick::Minimize),
            ("None", DoubleClick::Nothing),
            ("Do Nothing", DoubleClick::Nothing),
        ] {
            assert_eq!(DoubleClick::from_setting(setting), does, "{setting:?}");
        }
    }

    #[test]
    fn every_edit_shown_at_once_is_put_back_when_refused() {
        let g = ludwie::genres::get("house").unwrap();
        let bp = ludwie::compose::generate(&g, 1, &ludwie::compose::Options::default(), None);
        let song = ludwie_session::views::song(&bp, &Default::default());
        let commands = [
            json!({"cmd": "set_tempo", "bpm": 120}),
            json!({"cmd": "set_key", "key": "A minor"}),
            json!({"cmd": "set_swing", "swing": 0.1}),
            json!({"cmd": "set_progression", "name": "A", "chords": ["i", "VI"]}),
            json!({"cmd": "set_section", "index": 0, "energy": 0.5}),
            json!({"cmd": "add_section", "after": 0, "kind": "break", "bars": 8}),
            json!({"cmd": "remove_section", "index": 1}),
            json!({"cmd": "move_section", "from": 0, "to": 1}),
            json!({"cmd": "split_section", "index": 0, "at": 4}),
            json!({"cmd": "rename_song", "title": "Night Drive"}),
            json!({"cmd": "toggle_layer", "section": 0, "layer": "kick"}),
            json!({"cmd": "set_drum_step", "lane": "kick", "variant": "main", "step": 0, "velocity": 0.8}),
            json!({"cmd": "set_drum_pattern", "lane": "kick", "variant": "main", "steps": "x..."}),
            json!({"cmd": "set_part", "name": "bass", "density": 0.5, "reseed": false}),
            json!({"cmd": "add_track", "name": "lead2", "kind": "part", "role": "lead"}),
            json!({"cmd": "remove_track", "name": "arp"}),
            json!({"cmd": "set_notes", "part": "bass", "prog": "A", "notes": [{"t": 0.0, "d": 1.0, "p": 36}]}),
            json!({"cmd": "set_mix", "track": "kick", "level_db": -3.0}),
            json!({"cmd": "set_fx", "target": "master", "fx": []}),
            json!({"cmd": "tune", "track": "kick", "speed_ms": 0}),
            json!({"cmd": "set_trig", "lane": "kick", "variant": "main", "step": 0, "trig": {"prob": 0.5}}),
            json!({"cmd": "set_lane", "lane": "kick", "length": 12}),
            json!({"cmd": "together", "said": "Mute the kick and change the tempo to 125 BPM", "commands": [
                {"cmd": "set_mix", "track": "kick", "muted": true},
                {"cmd": "set_tempo", "bpm": 125},
            ]}),
            json!({"cmd": "render"}),
            json!({"cmd": "undo"}),
        ];
        let mut shown = 0;
        for c in commands {
            let cmd: Command = serde_json::from_value(c.clone()).unwrap_or_else(|e| panic!("{c}: {e}"));
            if edits::apply(&mut song.clone(), &cmd).is_some() {
                shown += 1;
                assert!(is_edit(&crate::net::command_name(&cmd)), "{c} is shown at once but not put back");
            }
        }
        assert_eq!(shown, 23, "every edit above but render and undo is shown at once");
        assert!(is_edit("run_script"), "the graph shows the master's loudness at once");
    }

    #[test]
    fn a_section_set_in_the_studio_shows_as_the_session_sets_it() {
        let g = ludwie::genres::get("house").unwrap();
        let bp = ludwie::compose::generate(&g, 1, &ludwie::compose::Options::default(), None);
        // the switches and the lengths that turn them on, named together
        for c in [
            json!({"cmd": "set_section", "index": 0, "build_bars": 4, "build": false}),
            json!({"cmd": "set_section", "index": 0, "gap_beats": 2.0, "gap": false}),
            json!({"cmd": "set_section", "index": 0, "build_style": "roll", "build": false, "gap_beats": 24.0}),
            json!({"cmd": "set_section", "index": 0, "build": true, "gap": true}),
            json!({"cmd": "set_section", "index": 0, "build": false, "gap": false, "build_amount": 0.4}),
        ] {
            let cmd: Command = serde_json::from_value(c.clone()).unwrap_or_else(|e| panic!("{c}: {e}"));
            let mut shown = ludwie_session::views::song(&bp, &Default::default());
            assert!(matches!(edits::apply(&mut shown, &cmd), Some(Ok(_))), "{c}");
            let mut played = bp.clone();
            assert!(matches!(ludwie_session::edit::change(&cmd, &mut played, 1), Some(Ok(_))), "{c}");
            let played = ludwie_session::views::song(&played, &Default::default());
            let section = |s: &ludwie_api::SongView| {
                let s = &s.sections[0];
                (s.build, s.build_bars, s.build_style.clone(), s.build_amount, s.gap, s.gap_beats)
            };
            assert_eq!(section(&shown), section(&played), "{c}");
        }
    }

    #[test]
    fn edits_made_together_are_each_shown_at_once() {
        let g = ludwie::genres::get("house").unwrap();
        let bp = ludwie::compose::generate(&g, 1, &ludwie::compose::Options::default(), None);
        let mut song = ludwie_session::views::song(&bp, &Default::default());
        let together: Command = serde_json::from_value(json!({"cmd": "together", "said": "Mute the kick, at 125 BPM",
            "commands": [{"cmd": "set_mix", "track": "kick", "muted": true}, {"cmd": "set_tempo", "bpm": 125}]}))
        .unwrap();
        assert_eq!(edits::apply(&mut song, &together), Some(Ok("Mute the kick, at 125 BPM".into())));
        assert!(song.bpm == 125.0 && song.tracks.iter().any(|t| t.name == "kick" && t.muted));
        let wrong: Command =
            serde_json::from_value(json!({"cmd": "together", "said": "unmuted, at a tempo no song plays",
            "commands": [{"cmd": "set_mix", "track": "kick", "muted": false}, {"cmd": "set_tempo", "bpm": 900}]}))
            .unwrap();
        assert!(matches!(edits::apply(&mut song, &wrong), Some(Err(_))));
        assert!(song.bpm == 125.0 && song.tracks.iter().any(|t| t.name == "kick" && t.muted), "none of it is shown");
    }
}
