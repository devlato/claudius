//! The session: one song with undo and redo, the latest render and verdict, a log, and one long job (render,
//! mutate, evolve, save) at a time. Every change bumps `version` and wakes the long-polling clients, so the UI, the
//! MCP tools and the HTTP API all see the same song live.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use ludwie::ears::Ears;
use ludwie::library::Library;
use ludwie::model::*;
use ludwie::{audio, config, export, song};
use ludwie_api::*;

use ludwie_session::history::History;
use ludwie_session::views;

mod acp;
mod chat;
mod commands;
mod jobs;
mod library;
mod phone;
mod pieces;
mod recent;
mod recover;
mod release;
mod takes;
mod voice;

pub(crate) use phone::{Running, Take};

pub use commands::{MAX_PROJECT, PROJECT_FORMAT, analysis_text};
pub(crate) use commands::{Remade, RemakeAsk, groove_name, sampling};
pub use release::{MAX_ARTWORK, report_lines};
pub use takes::{MAX_TAKE, TakeSent};

/// How a session renders its songs: for real, or with `render::stand_in` (silence of the song's length after a delay)
/// for a test whose assertions are about files, folders, history and the session rather than the sound
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Render {
    #[default]
    Real,
    StandIn(std::time::Duration),
}

pub struct Settings {
    /// read the Apple Loops / user library for recorded sounds
    pub library: bool,
    /// load earshot's models in the background and use them in every verdict
    pub ears: bool,
    /// render after every change
    pub auto_render: bool,
    /// the folders commands and scripts may read and write (None: anywhere, for a ludwie only you can reach)
    pub file_roots: Option<Vec<PathBuf>>,
    /// the file the person's voice is kept in, as a pitch check heard it (None: for this session only)
    pub voice: Option<PathBuf>,
    /// play the samples gathered for the genres built on them (they are neither Apple Loops nor the user library)
    pub samples: bool,
    /// gather what such a genre has none of, from free online libraries, before the first song of it is made (a
    /// shared ludwie, one with `file_roots`, gathers nothing)
    pub gather: bool,
    /// where songs are kept: a song saved without a folder of its own, and a project opened (None: ~/Music/ludwie)
    pub songs: Option<PathBuf>,
    /// how songs are rendered (`Render::Real` but in tests that do not listen)
    pub render: Render,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            library: true,
            ears: true,
            auto_render: true,
            file_roots: None,
            voice: None,
            samples: true,
            gather: true,
            songs: None,
            render: Render::Real,
        }
    }
}

struct RenderOut {
    view: RenderView,
    stems: BTreeMap<String, PathBuf>,
}

#[derive(Default)]
struct Session {
    version: u64,
    /// version of the last change to the song (what a render belongs to)
    song_version: u64,
    bp: Option<Blueprint>,
    view: Option<SongView>,
    /// every change made to the song, and the undo and redo steps
    history: History,
    render: Option<RenderOut>,
    loudness: BTreeMap<String, f64>,
    verdict: Option<VerdictView>,
    busy: Option<String>,
    progress: Option<f32>,
    log: VecDeque<String>,
    /// the lines the log has had in all (`State::logged`)
    logged: u64,
    job: bool,
    /// a render was asked for while a job ran
    rerender: Option<bool>,
    /// saves asked for while a job ran, each with whether it wants the stems: one render into all these folders when
    /// the job is done
    pending_saves: Vec<(PathBuf, bool)>,
    /// the folder the song was opened from or last saved to
    folder: Option<PathBuf>,
    /// the version of the song its folder holds: as it was opened from it or last saved to it (none: not in one)
    saved: Option<u64>,
    /// the projects worked on most recently, described (`recent::described`)
    recent: Vec<ludwie_api::RecentProject>,
    /// the version of the song its recovery copy holds, if it holds one (`App::keep_copy`)
    recovered: Option<u64>,
    /// a copy that a session left without saving, offered until it is kept or thrown away
    recovery: Option<ludwie_api::RecoveryView>,
    /// the folders a rename moved while the running job ran, each from where to where: a save the job holds is
    /// written where its folder went (`jobs::render_job`)
    moved_folders: Vec<(PathBuf, PathBuf)>,
    /// the release in the making for the song
    release: Option<release::Prepared>,
    /// the last take asked of the person, and how many have been asked for
    take_request: Option<ludwie_api::TakeRequest>,
    asked: u64,
    /// the last request to play the song in the studio for the person, or to stop (`Command::Play`), and how many
    played: Option<ludwie_api::PlayRequest>,
    plays: u64,
    /// how many times an assistant asked the studio to show the phone page for the person (`ask_phone_shown`)
    phone_asked: u64,
    /// the last pitch check asked of the person: its phrases, and the check as the studio sees it
    pitch_check: Option<(ludwie::voice::check::Check, ludwie_api::PitchCheck)>,
    /// the person's voice, as their last pitch check heard it
    voice: Option<ludwie::voice::singer::Voice>,
    /// the auto-sampler's last offer, and the pieces as the studio sees them
    pieces: Option<(pieces::Offer, ludwie_api::PiecesView)>,
    /// the recording analyzed last, until another is: a song like it is made from it (`Command::SongLike`), and its
    /// audio plays while the studio shows it (`/api/listened`)
    heard: Option<HeardLast>,
    /// the chat with the assistants
    chat: chat::Chat,
    /// the agent ludwie started for the chat, while it runs, and which one it was of those started
    agent: Option<(u64, acp::Running)>,
}

/// a recording analyzed: what its version of the state was (`ListenedAudio::id`), the name of its file, what was
/// heard in it, and its tracks kept to play (the recording and its parts), each a WAV file in the session's folder
struct HeardLast {
    id: u64,
    name: String,
    a: Arc<ludwie::analysis::song::Analysis>,
    files: Vec<(String, PathBuf)>,
}

impl Session {
    fn bump(&mut self) {
        self.version += 1;
    }

    fn say(&mut self, msg: impl Into<String>) {
        for line in msg.into().lines() {
            self.log.push_back(line.to_string());
            self.logged += 1;
        }
        while self.log.len() > 200 {
            self.log.pop_front();
        }
    }
}

/// an encoded export: the render's version, the format, the file
type Export = (u64, export::Spec, Arc<Vec<u8>>);

/// the longest window of the song one request mixes (`App::window`), in seconds
pub const MAX_WINDOW: f64 = 10.0;

/// What a render leaves for the live mix: the tracks it made, shared (`Kept::share`), and the loudness it settled the
/// master at, for the song as it was at `version`.
struct Live {
    version: u64,
    settled: ludwie::render::Settled,
    kept: ludwie::render::Kept,
}

pub struct App {
    s: Mutex<Session>,
    /// edits run one at a time (scripts may take a moment: sounds get cut from the library)
    edit: Mutex<()>,
    /// held while a render writes a save into its folder, while a save writes its score and waits its turn, and while a
    /// rename moves the song's folder, so that none does it in another's middle
    folders: Mutex<()>,
    tx: tokio::sync::watch::Sender<u64>,
    lib: Option<Arc<Library>>,
    /// what a genre built on samples is made with: the library, or without Apple Loops and sample folders, the
    /// prepared samples alone (so that every other genre's songs are made as they were)
    samples_lib: Option<Arc<Library>>,
    ears: Arc<OnceLock<Option<Ears>>>,
    cancel: Arc<AtomicBool>,
    /// the remakes stopped by their tickets (`Command::StopRemake`), the latest few: a stop may come before its remake
    stopped_remakes: Mutex<std::collections::VecDeque<u64>>,
    auto_render: AtomicBool,
    /// how songs are rendered (Settings::render)
    render: Render,
    cache: PathBuf,
    /// the lock on `cache` that tells other sessions this one is running; the OS lets go of it when the process ends
    _in_use: Option<std::fs::File>,
    genres: Vec<GenreInfo>,
    exports: Vec<ExportFormat>,
    last_export: Mutex<Option<Export>>,
    base: Mutex<String>,
    roots: Option<Vec<PathBuf>>,
    /// where songs are kept (Settings::songs)
    songs: PathBuf,
    /// where the person's voice is kept
    voice_file: Option<PathBuf>,
    /// whether a genre built on samples gathers what it has none of (Settings::gather)
    gather: bool,
    /// how many new songs have been asked for: a song whose samples were still being gathered when a newer one was
    /// asked for is not made
    new_songs: AtomicU64,
    /// what the libraries had nothing more of this session (`sampling_key`), which new songs do not search for again
    dug_out: Mutex<std::collections::HashSet<String>>,
    /// the studio's transport, and when it said so
    transport: Mutex<(Transport, Instant)>,
    /// the last studio to ask for the song (`studio_asked`): its version, and when
    studio: Mutex<Option<(String, Instant)>>,
    /// the page a phone plays along on, while it is served
    phone: Mutex<Option<phone::Running>>,
    /// each track as the last render made it, so that the next renders only the tracks an edit changed
    kept: Mutex<ludwie::render::Kept>,
    /// what the last render left to mix windows of the song from (`window`) while the next render runs
    live: Mutex<Option<Arc<Live>>>,
    /// whether others reach this ludwie (`--public`, a token): one they reach starts no agents
    shared: AtomicBool,
    /// how many agents have been started for the chat
    agents: AtomicU64,
    /// this session's recovery copy, once `start_recovery` opened it
    copy: OnceLock<recover::Copy>,
    /// the lock of the copy another session left, held while this one offers it (`recover::left`)
    offered: Mutex<Option<std::fs::File>>,
}

/// how many sessions this process has started
static SESSIONS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// a session's renders are only for it: they go when it does (its lock first, which Windows wants closed)
impl Drop for App {
    fn drop(&mut self) {
        drop(self._in_use.take());
        let _ = std::fs::remove_dir_all(&self.cache);
    }
}

fn now_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 % 1_000_000)
}

/// Whether `a` and `b` name one folder: the same path, or two that lead to one folder (a link, `..`); two that lead
/// nowhere are not the same.
fn same_folder(a: &Path, b: &Path) -> bool {
    a == b || std::fs::canonicalize(a).ok().zip(std::fs::canonicalize(b).ok()).is_some_and(|(x, y)| x == y)
}

fn ok(message: impl Into<String>, version: u64) -> Reply {
    Reply { ok: true, message: message.into(), version }
}

fn no(message: impl Into<String>, version: u64) -> Reply {
    Reply { ok: false, message: message.into(), version }
}

impl App {
    /// Keeps a copy of the song while it has changes not saved, every `recover::EVERY`, and offers a copy that a session
    /// left without saving (design 0026). Called by the sessions people work in (the studio's, `ludwie serve`'s, an
    /// assistant's own), and never by tests, whose songs folder may be the person's.
    pub fn start_recovery(self: &Arc<Self>) {
        if let Some((offer, held)) = recover::left(&self.songs) {
            *self.offered.lock().unwrap_or_else(|e| e.into_inner()) = Some(held);
            self.update(|s| s.recovery = Some(offer));
        }
        let Some(copy) = recover::Copy::open(&self.songs) else { return };
        if self.copy.set(copy).is_err() {
            return;
        }
        let app = Arc::downgrade(self);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(recover::EVERY);
                let Some(app) = app.upgrade() else { return };
                app.keep_copy();
            }
        });
    }

    /// The song copied, when it has changes not saved that its copy does not have yet; a copy of a song that is saved
    /// now taken away. Whether the copy holds the song as it is now: true when it was copied, or held it already.
    /// Decided and done while the copy is held (`recover::Copy::hold`), so that a save that clears the copy meanwhile is
    /// never undone by a copy taken before it.
    fn keep_copy(&self) -> bool {
        let Some(copy) = self.copy.get() else { return false };
        let _held = copy.hold();
        let (bp, history, folder, version) = {
            let mut s = self.lock();
            let Some(bp) = s.bp.clone() else { return false };
            if s.saved == Some(s.song_version) {
                if s.recovered.take().is_some() {
                    copy.clear();
                }
                return false;
            }
            if s.recovered == Some(s.song_version) {
                return true;
            }
            (bp, s.history.to_jsonl(), s.folder.clone(), s.song_version)
        };
        let written = copy.write(&bp, &history, folder.as_deref()).is_ok();
        if written {
            self.lock().recovered = Some(version);
        }
        written
    }

    /// this session's copy taken away: the song it held is no longer the one open (another opened, a new one started)
    fn forget_copy(&self) {
        let Some(copy) = self.copy.get() else { return };
        let _held = copy.hold();
        copy.clear();
        self.lock().recovered = None;
    }

    /// `folder` worked on now: first in the recent projects, described again
    fn worked_on(&self, folder: &Path) {
        recent::touch(&self.songs, folder);
        let recent = recent::described(&self.songs);
        self.update(|s| s.recent = recent);
    }

    pub fn new(settings: Settings) -> Arc<App> {
        // each session's own folder, though a process runs several (tests do): starting one clears its folder
        let n = SESSIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let cache = config::cache_dir("renders").join(format!("{}-{n}", std::process::id()));
        // a folder left by an ended process with the same id holds none of this session's renders
        let _ = std::fs::remove_dir_all(&cache);
        let _ = std::fs::create_dir_all(&cache);
        let in_use = hold(&cache);
        clean_old_sessions(cache.parent().unwrap_or(&cache), &cache, ENDED_GRACE, UNLOCKED_AGE);
        let lib = if settings.library { Library::open().ok().filter(|l| !l.is_empty()).map(Arc::new) } else { None };
        let samples_lib = settings.samples.then(|| lib.clone().unwrap_or_else(|| Arc::new(Library::prepared_only())));
        let (tx, _) = tokio::sync::watch::channel(0);
        let app = Arc::new(App {
            s: Mutex::new(Session::default()),
            edit: Mutex::new(()),
            folders: Mutex::new(()),
            tx,
            lib,
            samples_lib,
            ears: Arc::new(OnceLock::new()),
            cancel: Arc::new(AtomicBool::new(false)),
            stopped_remakes: Mutex::new(std::collections::VecDeque::new()),
            auto_render: AtomicBool::new(settings.auto_render),
            render: settings.render,
            cache,
            _in_use: in_use,
            genres: views::genre_infos(),
            exports: ludwie_session::views::export_formats(),
            last_export: Mutex::new(None),
            base: Mutex::new(format!("http://127.0.0.1:{DEFAULT_PORT}")),
            gather: settings.gather && settings.file_roots.is_none(),
            new_songs: AtomicU64::new(0),
            dug_out: Mutex::new(Default::default()),
            roots: settings.file_roots,
            songs: settings.songs.unwrap_or_else(config::songs_dir),
            copy: OnceLock::new(),
            offered: Mutex::new(None),
            voice_file: settings.voice.clone(),
            transport: Mutex::new((Transport::default(), Instant::now())),
            studio: Mutex::new(None),
            phone: Mutex::new(None),
            kept: Mutex::new(Default::default()),
            live: Mutex::new(None),
            shared: AtomicBool::new(false),
            agents: AtomicU64::new(0),
        });
        {
            let mut s = app.lock();
            s.voice =
                settings.voice.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| voice::read(&t));
            // the chat is kept where the voice is, for as long
            s.chat = chat::Chat::open(settings.voice.as_ref().and_then(|v| v.parent()).map(|d| d.join("chat.jsonl")));
            s.say(match (&app.lib, ludwie_packs::installed().len()) {
                (Some(_), _) => "sample library: Apple Loops and your folders".to_string(),
                (None, 0) => "no sample packs, Apple Loops or sample folders found: every sound is synthesized".to_string(),
                (None, n) => format!(
                    "no Apple Loops or sample folders found: the sounds come from the {n} installed sample packs and the synths"
                ),
            });
            s.bump();
        }
        // the projects worked on most recently, for the first screen
        let recent = recent::described(&app.songs);
        app.update(|s| s.recent = recent);
        if settings.ears {
            let a = app.clone();
            std::thread::spawn(move || {
                let t = Instant::now();
                let e = Ears::load(false);
                let msg = match &e {
                    Ok(_) => format!(
                        "ears ready ({:.1} s): verdicts now include earshot's listening",
                        t.elapsed().as_secs_f64()
                    ),
                    Err(err) => format!("earshot is unavailable ({err}); judging with meters and theory only"),
                };
                let _ = a.ears.set(e.ok());
                a.update(|s| s.say(msg));
            });
        } else {
            let _ = app.ears.set(None);
        }
        app
    }

    fn lock(&self) -> MutexGuard<'_, Session> {
        self.s.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// the session held, which every command and read of the song takes in turn, until what this gives back is dropped:
    /// a test keeps a command from finishing with it
    #[cfg(test)]
    pub(crate) fn held(&self) -> impl Sized + '_ {
        self.lock()
    }

    fn update<T>(&self, f: impl FnOnce(&mut Session) -> T) -> T {
        let mut s = self.lock();
        let out = f(&mut s);
        s.bump();
        let v = s.version;
        drop(s);
        self.tx.send_replace(v);
        out
    }

    /// like `update` when `f` succeeds; when it fails it must leave the session as it was, and there is no new version
    /// (so nobody waiting on the state wakes up for nothing)
    fn try_update<T, E>(&self, f: impl FnOnce(&mut Session) -> Result<T, E>) -> Result<T, E> {
        let mut s = self.lock();
        let out = f(&mut s)?;
        s.bump();
        let v = s.version;
        drop(s);
        self.tx.send_replace(v);
        Ok(out)
    }

    /// an error unless `p` may be read under this session's file policy
    fn readable(&self, p: &Path) -> Result<(), String> {
        config::read_error(p, self.roots.as_deref()).map_or(Ok(()), Err)
    }

    /// where the HTTP server answers (for links to renders)
    pub fn base_url(&self) -> String {
        self.base.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_base_url(&self, url: String) {
        *self.base.lock().unwrap_or_else(|e| e.into_inner()) = url;
    }

    pub fn version(&self) -> u64 {
        self.lock().version
    }

    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<u64> {
        self.tx.subscribe()
    }

    /// the state once its version is past `since` (or after `timeout` with whatever it is then)
    pub async fn state_after(&self, since: Option<u64>, timeout: Duration) -> State {
        if let Some(since) = since {
            let mut rx = self.subscribe();
            let deadline = tokio::time::sleep(timeout);
            tokio::pin!(deadline);
            loop {
                if *rx.borrow_and_update() > since || self.version() > since {
                    break;
                }
                tokio::select! {
                    r = rx.changed() => if r.is_err() { break },
                    _ = &mut deadline => break,
                }
            }
        }
        self.state()
    }

    /// the state once no job runs and the render is of the current song (or after `timeout`)
    pub async fn settled(&self, timeout: Duration) -> State {
        let deadline = tokio::time::Instant::now() + timeout;
        let mut rx = self.subscribe();
        loop {
            rx.borrow_and_update();
            if self.is_settled() {
                break;
            }
            tokio::select! {
                r = rx.changed() => if r.is_err() { break },
                _ = tokio::time::sleep_until(deadline) => break,
            }
        }
        self.state()
    }

    fn is_settled(&self) -> bool {
        let s = self.lock();
        let fresh = s.bp.is_none()
            || s.render.as_ref().is_some_and(|r| r.view.version >= s.song_version)
            || (!self.auto_render.load(Ordering::Relaxed) && s.rerender.is_none());
        !s.job && fresh
    }

    pub fn state(&self) -> State {
        let phone = self.phone_view();
        let mut s = self.lock();
        let release = self.release_view(&mut s);
        State {
            version: s.version,
            song: s.view.clone(),
            render: s.render.as_ref().map(|r| r.view.clone()),
            verdict: s.verdict.clone(),
            busy: s.busy.clone(),
            progress: s.progress,
            cancellable: s.job,
            ears_loading: self.ears.get().is_none(),
            song_version: s.song_version,
            can_undo: s.history.can_undo(),
            can_redo: s.history.can_redo(),
            undo_steps: s.history.steps().0,
            redo_steps: s.history.steps().1,
            undo_label: s.history.undo_label(),
            redo_label: s.history.redo_label(),
            history: s.history.done(),
            log: s.log.iter().cloned().collect(),
            logged: s.logged,
            genres: self.genres.clone(),
            exports: self.exports.clone(),
            release,
            take_request: s.take_request.clone(),
            play_request: s.played.clone(),
            phone_asked: s.phone_asked,
            chat: ludwie_api::ChatView {
                agent: s.agent.as_ref().map(|(_, a)| a.name.clone()),
                starts_agents: self.starts_agents(),
                ..s.chat.view()
            },
            pitch_check: s.pitch_check.as_ref().map(|(_, v)| v.clone()),
            voice: s.voice.as_ref().map(|v| v.describe()),
            phone,
            pieces: s.pieces.as_ref().map(|(_, v)| v.clone()),
            folder: s.folder.as_ref().map(|d| d.display().to_string()),
            unsaved: s.bp.is_some() && s.saved != Some(s.song_version),
            recent: s.recent.clone(),
            recovery: s.recovery.clone(),
        }
    }

    pub fn script(&self) -> String {
        self.lock()
            .view
            .as_ref()
            .map(|v| v.script.clone())
            .unwrap_or_else(|| "// no song yet: try song(\"house\")\n".into())
    }

    pub fn blueprint(&self) -> Option<Blueprint> {
        self.lock().bp.clone()
    }

    /// the recorded sounds this ludwie may play: the samples gathered for the genres that sample, and Apple Loops and
    /// your own folders when it reads them
    pub fn library(&self) -> Option<Arc<Library>> {
        self.samples_lib.clone().or_else(|| self.lib.clone())
    }

    /// a session that plays `lib`'s samples, for the tests of what reads them
    #[cfg(test)]
    pub(crate) fn with_library(mut app: Arc<App>, lib: Library) -> Arc<App> {
        Arc::get_mut(&mut app).expect("no one else holds it yet").samples_lib = Some(Arc::new(lib));
        app
    }

    /// the genres a song can be made in, as the state lists them
    pub fn genres(&self) -> &[GenreInfo] {
        &self.genres
    }

    pub fn sounds(&self) -> SoundList {
        views::sounds()
    }

    pub fn has_ears(&self) -> bool {
        self.ears.get().is_some_and(|e| e.is_some())
    }

    /// a studio window asked for the song (`/api/state?studio=`): its version, so that an assistant can tell whether
    /// the person sees what it changes (`studio`)
    pub fn studio_asked(&self, version: &str) {
        *self.studio.lock().unwrap_or_else(|e| e.into_inner()) = Some((version.to_string(), Instant::now()));
    }

    /// The studio that follows this session: one that asked for the song in the last minute (it asks again as soon as
    /// the song changes, and at least every 45 seconds), its version and how many seconds ago.
    pub fn studio(&self) -> Option<(String, u64)> {
        let seen = self.studio.lock().unwrap_or_else(|e| e.into_inner()).clone();
        seen.map(|(v, at)| (v, at.elapsed().as_secs())).filter(|(_, s)| *s < 60)
    }

    /// waits, up to `timeout`, until the models have loaded or failed to: ONNX Runtime tears down its globals when the
    /// process exits, and a thread still loading them then crashes it
    pub fn wait_for_ears(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while self.ears.get().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// the master of the render of song version `version` (`ext` wav or mp3; the mp3 is encoded on first use)
    pub fn audio_path(&self, version: u64, ext: &str) -> Option<PathBuf> {
        let wav = self.cache.join(format!("{version}.wav"));
        if !wav.exists() {
            return None;
        }
        match ext {
            "wav" => Some(wav),
            "mp3" => {
                let mp3 = self.cache.join(format!("{version}.mp3"));
                if !mp3.exists() {
                    let spec: export::Spec = export::FOLDER_MP3.parse().ok()?;
                    let made = audio::load_once(&wav).and_then(|m| export::write(&m, &spec, &export::tags(""), &mp3));
                    // a browser plays the WAV just as well
                    if made.is_err() {
                        return Some(wav);
                    }
                }
                Some(mp3)
            }
            _ => None,
        }
    }

    /// The render of song version `version` as `spec` (`/api/export`), encoded on request. Only the latest export is
    /// kept, in memory, so a second click on the same download does not encode it again.
    pub fn export_bytes(&self, version: u64, spec: &export::Spec) -> Result<Arc<Vec<u8>>, String> {
        let mut last = self.last_export.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((v, s, bytes)) = last.as_ref()
            && *v == version
            && s == spec
        {
            return Ok(bytes.clone());
        }
        let wav = self.cache.join(format!("{version}.wav"));
        if !wav.exists() {
            return Err(format!("no render of version {version}"));
        }
        let title = self.blueprint().map(|b| b.title).unwrap_or_default();
        let bytes = audio::load_once(&wav)
            .and_then(|m| export::encode(&m, spec, &export::tags(&title)))
            .map(Arc::new)
            .map_err(|e| format!("{e:#}"))?;
        *last = Some((version, *spec, bytes.clone()));
        Ok(bytes)
    }

    pub fn stem_path(&self, version: u64, track: &str) -> Option<PathBuf> {
        let s = self.lock();
        let r = s.render.as_ref().filter(|r| r.view.version == version)?;
        r.stems.get(track).cloned().or_else(|| r.stems.get(&song::slug(track)).cloned())
    }

    /// The song as it is now, `secs` seconds of it from `from` (both in seconds), mixed from the tracks the last render
    /// made at the loudness it settled (`render::render_window`): what the studio plays from its playhead while the
    /// next render is on its way, so that a fader or a send is heard as it moves. With the version of the song it is
    /// of and where it starts, in samples. Refused, saying why, when a window cannot be had that way: no song or no
    /// render yet, an edit that changed a track's own sound (its notes, its sound, a section), or the song's length.
    pub fn window(&self, from: f64, secs: f64) -> Result<(u64, usize, audio::Stereo), String> {
        let (bp, version) = {
            let s = self.lock();
            (s.bp.clone(), s.song_version)
        };
        let bp = bp.ok_or("no song yet")?;
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("no render yet")?;
        let project = ludwie::compose::arrange(&bp);
        let opts = ludwie::render::Options::default();
        let mut kept = live.kept.share();
        let stale = kept.stale(&project, &opts).map_err(|e| format!("{e:#}"))?;
        if !stale.is_empty() {
            let names: Vec<&str> = stale.iter().map(|(name, _)| name.as_str()).collect();
            return Err(format!("{} changed its sound: the next render plays it", names.join(", ")));
        }
        let from = (from.max(0.0) * config::SRF) as usize;
        let n = (secs.clamp(0.0, MAX_WINDOW) * config::SRF) as usize;
        match ludwie::render::render_window(&project, &opts, &mut kept, &live.settled, from, n) {
            Ok(Some(w)) => Ok((version, w.start, w.master)),
            Ok(None) => Err("the song's length changed: the next render plays it".into()),
            Err(e) => Err(format!("{e:#}")),
        }
    }

    /// the WAV file of track `track` of the recording analyzed as `id` ("recording", "vocals", "drums", "bass" or
    /// "other"), while it is the last analyzed
    pub fn listened_path(&self, id: u64, track: &str) -> Option<PathBuf> {
        let s = self.lock();
        let h = s.heard.as_ref().filter(|h| h.id == id)?;
        let track = track.strip_suffix(".wav").unwrap_or(track);
        h.files.iter().find(|(t, _)| t == track).map(|(_, f)| f.clone())
    }

    /// wait (blocking) until no job runs, at most `timeout`; true when idle
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let t = Instant::now();
        while t.elapsed() < timeout {
            if !self.lock().job {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

/// in each session's render folder, the file whose lock says the session is still running
const IN_USE: &str = ".in-use";
/// a folder whose lock is free waits this long since it last changed, in case its session has only just started
const ENDED_GRACE: Duration = Duration::from_secs(60);
/// folders without a lock file, from ludwie before 0.3, go once they have not changed for this long
const UNLOCKED_AGE: Duration = Duration::from_secs(12 * 3600);

/// a lock on the session's render folder for as long as the session runs, however the process ends
fn hold(dir: &Path) -> Option<std::fs::File> {
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(IN_USE)).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// removes the render folders of sessions that have ended, other than `mine`: each session's renders are only for it,
/// and a day of edits leaves gigabytes of them
fn clean_old_sessions(root: &Path, mine: &Path, grace: Duration, unlocked: Duration) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    for e in rd.flatten() {
        let dir = e.path();
        if dir == mine {
            continue;
        }
        let unchanged_for = |d: Duration| {
            e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age >= d)
        };
        let ended = match std::fs::File::open(dir.join(IN_USE)) {
            Ok(lock) => lock.try_lock().is_ok() && unchanged_for(grace),
            Err(_) => unchanged_for(unlocked),
        };
        if ended {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludwie::genres;
    use ludwie::library::prepared::{Prepared, Role};

    fn app(samples: Option<Vec<Prepared>>, shared: bool) -> Arc<App> {
        let mut app = App::new(Settings {
            library: false,
            ears: false,
            auto_render: false,
            file_roots: shared.then(|| vec![std::env::temp_dir()]),
            voice: None,
            samples: true,
            gather: true,
            songs: None,
            render: Default::default(),
        });
        Arc::get_mut(&mut app).expect("no one else holds it yet").samples_lib =
            samples.map(|p| Arc::new(Library::with_prepared(p)));
        app
    }

    #[test]
    fn a_copy_on_offer_is_one_sessions_and_one_that_does_not_read_goes() {
        let songs = std::env::temp_dir().join(format!("ludwie-recovery-offered-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&songs);
        let settings = || Settings {
            library: false,
            ears: false,
            auto_render: false,
            file_roots: None,
            voice: None,
            samples: false,
            gather: false,
            songs: Some(songs.clone()),
            render: Default::default(),
        };
        let new_song = Command::NewSong {
            genre: "house".into(),
            seed: Some(9),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        };
        // a session that ends with a song never saved
        let first = App::new(settings());
        first.start_recovery();
        assert!(first.command(new_song).ok);
        assert!(first.keep_copy());
        drop(first);
        // one session offers its copy; another started meanwhile does not offer it too
        let a = App::new(settings());
        a.start_recovery();
        let offer = a.state().recovery.expect("offered");
        let b = App::new(settings());
        b.start_recovery();
        assert_eq!(b.state().recovery, None, "another session offers the same copy at once");
        drop(b);
        // left unanswered, it is offered again by the next session
        drop(a);
        let c = App::new(settings());
        c.start_recovery();
        assert_eq!(c.state().recovery.map(|r| r.copy), Some(offer.copy.clone()));
        // a copy that does not read: Recover says so, and it is not offered again
        std::fs::write(Path::new(&offer.copy).join("blueprint.json"), "not a song").unwrap();
        let r = c.command(Command::Recover { keep: true });
        assert!(!r.ok && r.message.contains("does not read"), "{}", r.message);
        drop(c);
        let d = App::new(settings());
        d.start_recovery();
        assert_eq!(d.state().recovery, None, "a copy that does not read is offered once");
        drop(d);
        let _ = std::fs::remove_dir_all(&songs);
    }

    #[test]
    fn changes_let_go_of_on_closing_are_not_copied_again() {
        let songs = std::env::temp_dir().join(format!("ludwie-recovery-dropped-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&songs);
        let settings = || Settings {
            library: false,
            ears: false,
            auto_render: false,
            file_roots: None,
            voice: None,
            samples: false,
            gather: false,
            songs: Some(songs.clone()),
            render: Default::default(),
        };
        let app = App::new(settings());
        app.start_recovery();
        let new = Command::NewSong {
            genre: "house".into(),
            seed: Some(10),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        };
        assert!(app.command(new).ok);
        assert!(app.keep_copy(), "a new song's changes are copied");
        // Don't save: the copy goes, and the timer's next copy does not bring it back
        assert!(app.command(Command::DropCopy {}).ok);
        assert!(app.keep_copy(), "the changes let go of need no copy");
        drop(app);
        let next = App::new(settings());
        next.start_recovery();
        assert_eq!(next.state().recovery, None, "changes let go of on closing are offered at the next start");
        drop(next);
        let _ = std::fs::remove_dir_all(&songs);
    }

    #[test]
    fn a_song_put_away_leaves_no_copy_to_offer() {
        let songs = std::env::temp_dir().join(format!("ludwie-recovery-replaced-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&songs);
        let settings = || Settings {
            library: false,
            ears: false,
            auto_render: false,
            file_roots: None,
            voice: None,
            samples: false,
            gather: false,
            songs: Some(songs.clone()),
            render: Default::default(),
        };
        let new_song = |seed| Command::NewSong {
            genre: "house".into(),
            seed: Some(seed),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        };
        let app = App::new(settings());
        app.start_recovery();
        // a project's folder, as a save leaves it (without a render job, which would hold the session)
        let saved = songs.join("saved-song");
        std::fs::create_dir_all(&saved).unwrap();
        let bp = ludwie::compose::generate(
            &ludwie::genres::get("house").unwrap(),
            7,
            &ludwie::compose::Options::default(),
            None,
        );
        std::fs::write(saved.join("blueprint.json"), bp.to_json()).unwrap();
        // a new song copied with its changes not saved
        assert!(app.command(new_song(8)).ok);
        assert!(app.keep_copy(), "a new song's changes are copied");
        // the project opened: the new song's copy goes with it, and a copy taken now finds nothing to keep
        assert!(app.command(Command::Load { path: saved.display().to_string() }).ok);
        assert!(!app.state().unsaved, "opened from its folder, it is saved");
        assert!(!app.keep_copy(), "a saved song needs no copy");
        assert_eq!(Arc::strong_count(&app), 1, "nothing else holds the session");
        drop(app);
        let next = App::new(settings());
        next.start_recovery();
        assert_eq!(next.state().recovery, None, "a session that ended with its song saved left nothing to offer");
        drop(next);
        let _ = std::fs::remove_dir_all(&songs);
    }

    #[test]
    fn a_song_a_session_left_unsaved_is_offered_once_and_recovered_with_its_changes_not_saved() {
        let songs = std::env::temp_dir().join(format!("ludwie-recovery-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&songs);
        let settings = || Settings {
            library: false,
            ears: false,
            auto_render: false,
            file_roots: None,
            voice: None,
            samples: false,
            gather: false,
            songs: Some(songs.clone()),
            render: Default::default(),
        };
        let new_song = |seed| Command::NewSong {
            genre: "house".into(),
            seed: Some(seed),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        };
        // a session with a song never saved, copied, that ends without saving it (its lock goes with it)
        let first = App::new(settings());
        first.start_recovery();
        assert!(first.command(new_song(5)).ok);
        let title = first.state().song.unwrap().title;
        first.keep_copy();
        assert_eq!(Arc::strong_count(&first), 1, "nothing else holds the session");
        drop(first);
        // the next offers its copy, and keeps it: the song again, its changes not saved, the offer gone
        let second = App::new(settings());
        second.start_recovery();
        assert_eq!(second.state().recovery.map(|r| r.title), Some(title.clone()));
        let r = second.command(Command::Recover { keep: true });
        assert!(r.ok && r.message.starts_with(&format!("recovered “{title}”")), "{}", r.message);
        let st = second.state();
        assert_eq!(st.song.map(|s| s.title), Some(title.clone()));
        assert!(st.unsaved && st.recovery.is_none() && st.folder.is_none());
        assert!(!second.command(Command::Recover { keep: true }).ok, "offered once");
        drop(second);
        // the song recovered is in the second session's copy at once: it ended without saving, so it is offered again
        let third = App::new(settings());
        third.start_recovery();
        assert_eq!(third.state().recovery.map(|r| r.title), Some(title.clone()), "kept against a second crash");
        assert!(third.command(Command::Recover { keep: false }).ok);
        drop(third);
        let third = App::new(settings());
        third.start_recovery();
        assert_eq!(third.state().recovery, None, "thrown away, it is not offered");
        // and one thrown away is not offered again
        assert!(third.command(new_song(6)).ok);
        third.keep_copy();
        drop(third);
        let fourth = App::new(settings());
        fourth.start_recovery();
        assert!(fourth.state().recovery.is_some());
        assert!(fourth.command(Command::Recover { keep: false }).ok);
        assert_eq!(fourth.state().recovery, None);
        drop(fourth);
        let fifth = App::new(settings());
        fifth.start_recovery();
        assert_eq!(fifth.state().recovery, None);
        let _ = std::fs::remove_dir_all(&songs);
    }

    fn sample(role: Role, path: &str) -> Prepared {
        Prepared {
            path: path.into(),
            role,
            genre: "trip_hop".into(),
            bpm: 90.0,
            beats: 8.0,
            key: Some(2),
            minor: true,
            kick: None,
            snare: None,
            hat: None,
            chords: vec!["i".into(), "VI".into()],
            z: Some(3.0),
            source: format!("freesound:{path}"),
            asked: None,
            second: None,
            root: None,
            pulse: None,
        }
    }

    /// as many samples of each role as trip-hop keeps
    fn shelf() -> Vec<Prepared> {
        let g = genres::get("trip_hop").unwrap();
        Role::ALL
            .into_iter()
            .flat_map(|r| {
                let keep = ludwie::sampling::need(&g, r).unwrap().keep;
                (0..keep).map(move |i| sample(r, &format!("/{}{i}.wav", r.name())))
            })
            .collect()
    }

    #[test]
    fn a_song_built_on_samples_gathers_what_it_has_too_few_of() {
        let g = genres::get("trip_hop").unwrap();
        let wanted =
            |app: &Arc<App>, g: &genres::GenreProfile, opts: &ludwie::compose::Options| app.samples_wanted(g, opts);
        let plain = ludwie::compose::Options::default();
        assert_eq!(
            wanted(&app(Some(Vec::new()), false), &g, &plain).as_deref(),
            Some("a break, a phrase, a texture, a vocal and a bass note")
        );
        let some = vec![sample(Role::Break, "/b.wav")];
        assert_eq!(
            wanted(&app(Some(some), false), &g, &plain).as_deref(),
            Some("another break, a phrase, a texture, a vocal and a bass note"),
            "each new song brings a few more, until the genre has as many as it keeps"
        );
        assert_eq!(wanted(&app(Some(shelf()), false), &g, &plain), None);
        assert_eq!(wanted(&app(None, false), &g, &plain), None, "without the library: no samples at all");
        // house is sampled when asked, for the words asked
        let house = genres::get("house").unwrap();
        assert_eq!(wanted(&app(Some(Vec::new()), false), &house, &plain), None);
        let asked = ludwie::compose::Options { sample_search: Some("70s soul".into()), ..Default::default() };
        assert_eq!(
            wanted(&app(Some(Vec::new()), false), &house, &asked).as_deref(),
            Some("a break, a phrase for \"70s soul\" and a vocal")
        );
        let shared = app(Some(Vec::new()), true);
        assert_eq!(wanted(&shared, &g, &plain), None, "a shared ludwie gathers nothing");
        assert!(shared.state().log.iter().any(|l| l.contains("ludwie samples gather trip_hop")));
    }

    #[test]
    fn a_role_the_libraries_had_nothing_more_of_is_not_searched_again_this_session() {
        let app = app(Some(Vec::new()), false);
        let g = genres::get("trip_hop").unwrap();
        app.dug_out.lock().unwrap().insert(jobs::sampling_key(&g, Role::Texture, None));
        let plain = ludwie::compose::Options::default();
        assert_eq!(app.samples_wanted(&g, &plain).as_deref(), Some("a break, a phrase, a vocal and a bass note"));
    }

    #[test]
    fn with_its_samples_a_new_song_of_a_genre_built_on_them_is_made_at_once() {
        let app = app(Some(shelf()), false);
        let r = app.command(Command::NewSong {
            genre: "trip_hop".into(),
            seed: Some(3),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        });
        assert!(r.ok && r.message.starts_with("new song"), "{}", r.message);
        let bp = app.blueprint().unwrap();
        assert_eq!((bp.bpm, bp.key.name()), (90.0, "D minor".to_string()), "the phrase's tempo and key");
        assert!(bp.loops.iter().any(|l| l.name == "sample"), "the phrase plays");
    }

    #[test]
    fn a_remake_stopped_by_its_ticket_before_its_file_came_is_not_made() {
        let app = app(Some(Vec::new()), false);
        // a second of a tone, as a recording the studio sends as a file's bytes
        let file = std::env::temp_dir().join(format!("ludwie-ticket-{}.wav", std::process::id()));
        let tone: Vec<f32> = (0..ludwie::config::SR as usize).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        ludwie::audio::save_wav(&file, &ludwie::audio::Stereo::from_mono(&tone), false).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        // the window closed while the file was on its way: the stop came first
        assert!(app.command(Command::StopRemake { ticket: 7 }).ok);
        let how = Remade::of(None, None, None);
        let ask = RemakeAsk { genre: Some("boom_bap".into()), seed: Some(3), bpm: None, how, ticket: Some(7) };
        let r = app.remake_bytes(bytes, "song.wav", ask);
        assert!(!r.ok && r.message.starts_with("stopped: song.wav was not remade"), "{}", r.message);
        assert!(app.blueprint().is_none(), "no song made");
        // the stop was spent on it; a stop of another ticket is kept for that one alone
        assert!(app.command(Command::StopRemake { ticket: 8 }).ok);
        let kept: Vec<u64> = app.stopped_remakes.lock().unwrap().iter().copied().collect();
        assert_eq!(kept, [8]);
    }

    #[test]
    fn the_state_counts_every_line_its_log_has_had_though_the_log_keeps_its_last_200() {
        let app = app(None, false);
        let before = app.state().logged;
        for i in 0..250 {
            app.lock().say(format!("line {i}"));
        }
        app.lock().say("two\nlines");
        let st = app.state();
        assert_eq!(st.logged, before + 252, "each line once, those of a message in two lines both");
        assert_eq!((st.log.len(), st.log.last().map(String::as_str)), (200, Some("lines")));
    }

    #[test]
    fn a_song_whose_samples_came_after_a_newer_one_was_asked_for_is_not_made() {
        let app = app(Some(Vec::new()), false);
        app.new_songs.store(2, Ordering::Relaxed);
        // stopped at once, so that no library is asked
        app.cancel.store(true, Ordering::Relaxed);
        app.sampled_song_job(genres::get("trip_hop").unwrap(), 3, ludwie::compose::Options::default(), 1);
        assert!(app.blueprint().is_none(), "the newer song stays");
        assert!(app.state().log.iter().any(|l| l.contains("a newer song was asked for")), "{:?}", app.state().log);
    }

    #[test]
    fn a_new_song_turned_away_as_busy_is_no_newer_song() {
        let app = app(Some(Vec::new()), false);
        app.lock().job = true;
        let r = app.command(Command::NewSong {
            genre: "trip_hop".into(),
            seed: Some(3),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        });
        assert!(!r.ok && r.message.contains("busy"), "{}", r.message);
        assert_eq!(app.new_songs.load(Ordering::Relaxed), 0, "the job already running stays the newest");
    }

    #[test]
    fn a_render_asked_for_while_a_new_song_is_made_waits_for_it() {
        let app = app(None, false);
        assert!(!app.command(Command::Render { stems: false }).ok, "no song yet");
        app.lock().job = true;
        let r = app.command(Command::Render { stems: false });
        assert!(r.ok && r.message.contains("after the job"), "{}", r.message);
        assert_eq!(app.lock().rerender, Some(false));
    }

    #[test]
    fn ended_sessions_lose_their_renders_and_running_ones_keep_them() {
        let root = std::env::temp_dir().join(format!("ludwie-renders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let folder = |name: &str| {
            let d = root.join(name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("1.wav"), b"RIFF").unwrap();
            d
        };
        let (mine, running, ended, unlocked) = (folder("1"), folder("2"), folder("3"), folder("4"));
        let _mine = hold(&mine).unwrap();
        let _running = hold(&running).unwrap();
        drop(hold(&ended).unwrap());
        clean_old_sessions(&root, &mine, Duration::from_secs(3600), UNLOCKED_AGE);
        assert!(ended.join("1.wav").exists(), "a session that has only just let go may be starting");
        clean_old_sessions(&root, &mine, Duration::ZERO, UNLOCKED_AGE);
        assert!(mine.join("1.wav").exists(), "this session's own");
        assert!(running.join("1.wav").exists(), "a session that still holds its lock");
        assert!(!ended.exists(), "a session whose lock is free");
        assert!(unlocked.join("1.wav").exists(), "an older ludwie's, changed within twelve hours");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn work_on_a_recording_shows_on_the_busy_line_while_it_lasts_and_leaves_a_jobs_line_as_it_is() {
        let app = app(None, false);
        let line = |app: &App| {
            let s = app.state();
            assert_eq!(s.cancellable, app.lock().job, "only a job is offered to be cancelled");
            (s.busy, s.progress)
        };
        let seen = app.listening("taking song.mp3 apart", |done| {
            let before = line(&app);
            done(0.5);
            (before, line(&app))
        });
        assert_eq!(
            seen,
            ((Some("taking song.mp3 apart".into()), None), (Some("taking song.mp3 apart".into()), Some(0.5)))
        );
        assert_eq!(line(&app), (None, None), "done, the line is clear");
        // a job's line stays its own, before the work and after it
        app.take_slot("rendering").unwrap();
        let seen = app.listening("listening to song.mp3", |done| {
            done(0.9);
            line(&app)
        });
        assert_eq!(seen, (Some("rendering".into()), Some(0.0)));
        assert_eq!(line(&app), (Some("rendering".into()), Some(0.0)));
        assert!(app.state().cancellable, "the job is");
    }
}
