//! The built-in demo: the ludwie engine itself, in a browser's Web Worker (in the app, on a thread of its own),
//! which makes, edits and renders songs as the server does, without files, jobs or ears (`engine`). What needs a
//! computer of one's own it turns down and says so, as for folders and packs; a recording or a take the person hands
//! it, the file itself, it listens to as the app does (`listen`). A song built on samples is built on free recordings
//! the page finds for it first (`sample`), which the engine cuts as the app does.

mod engine;
mod meaning;
mod phone;
mod sample;

use std::sync::Arc;

use eframe::egui;
use ludwie_api::{Command, ReleaseCheck, ReleaseDetails, ReleaseView, Reply, SoundList, State, Transport};

use crate::audio::Pcm;
use crate::keep::Delivery;
use crate::net::{Event, command_name};
use engine::{Heard, Link};

/// xorshift; deterministic per seed
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.max(1))
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// the song the demo opens with, its genre and seed: deep house, the genre the critic and the ears like best of what the
/// demo plays on ludwie's own synths (90/100, heard as deep house well clear of techno), and unhurried
const FIRST: (&str, u64) = ("deep_house", 3);
/// what the demo asks its first song as, so that its answer is not shown as an answer to the person
const OPENING: &str = "demo:first";
/// how long a new song waits for its samples before it is made with what has come
const SAMPLE_WAIT: f64 = 60.0;

/// a new song of a genre built on samples, waiting for them: its gathering, when it began, and the command that makes
/// the song once they are here
struct Sampling {
    gathering: sample::Gathering,
    started: f64,
    rng: Rng,
    genre: String,
    song: Command,
    /// a song asked for since, sent to the engine as this: once the engine makes it, it takes this one's place
    superseded: Option<String>,
}

pub struct Mock {
    engine: Link,
    /// the engine's latest state, with what the page keeps itself: the release, sampling
    state: State,
    release: ReleaseView,
    /// the release's artwork as it was given, the file itself, which the project file carries
    artwork: Option<Vec<u8>>,
    /// its preview, as PNG, and the artwork version it is of
    preview: Option<(u64, Vec<u8>)>,
    /// pictures sent to the engine to say what each is, until it answers: the version each is asked as, the file, and
    /// whether the answer is the person's to hear (a picture given in Publish) or not (one a project opened brought)
    asked_artwork: Vec<(u64, Vec<u8>, bool)>,
    /// the log the studio sees: the engine's lines and the page's own, in the order they came, and how many it has
    /// had in all (`State::logged`), so that a notice reads a job's lines as the app's log has them
    log: Vec<String>,
    logged: u64,
    /// how many lines the engine's log had had at its last state, so that only its new lines join `log`
    engine_logged: u64,
    events: Vec<Event>,
    audio: Option<(u64, Arc<Pcm>)>,
    /// commands sent to the engine and not answered yet
    waiting: usize,
    /// a remake's made-up analysis, which goes before the engine's answer to it
    sampler: sample::Sampler,
    /// the words the Add a recording window searched the libraries for, until the site answers
    library: Option<String>,
    sampling: Option<Sampling>,
    rng: Rng,
    now: f64,
    ctx: Option<egui::Context>,
    /// the engine's sounds, as the phone's keys offer them
    sounds: Option<SoundList>,
    /// the room a phone plays along through, while the page for it is served
    relay: Option<phone::Relay>,
    /// where the studio says the song is, and when (`now`) it said so
    transport: (Transport, f64),
    /// how many things the engine has been asked for the phones (`phone::Mock::ask_id`)
    phone_asks: u64,
    /// the renders the engine makes files of for downloads: what each is answered as, and the file's name
    encodes: Vec<(u64, String)>,
    encode_id: u64,
    /// what the palette's words find
    finding: meaning::Finding,
    /// what was said to the palette, being heard on a thread of its own, in the app
    hearing: Option<std::sync::mpsc::Receiver<Result<ludwie_api::Heard, String>>>,
}

/// what a download is, unless another format is asked for: FLAC, lossless at about half a WAV's size
pub const DOWNLOAD: &str = "flac:16";

/// the download that is the song itself, to open in ludwie: a zip of its blueprint, the samples it plays and where
/// each came from
pub const PROJECT: &str = "project";

/// the largest artwork the demo keeps, as a ludwie takes: well past what any store takes
const MOST_ARTWORK: usize = 40 << 20;

/// the demo's release: what `ludwie publish` asks, and a note that nothing is checked here
fn demo_release() -> ReleaseView {
    let made = [
        ("written", "you wrote it: the notes, the parts and the arrangement, with ludwie as the instrument"),
        ("assisted", "written with help: an assistant or ludwie's generator wrote some of it, and you shaped it"),
        ("generated", "an assistant or ludwie's generator wrote it"),
    ];
    ReleaseView {
        details: ReleaseDetails { genre: "Dance".into(), subgenre: "House".into(), ..Default::default() },
        checks: vec![ReleaseCheck {
            level: "note".into(),
            about: "details".into(),
            message: "the demo checks nothing and writes no release kit (install ludwie to publish); the project \
                      file keeps these details and the artwork"
                .into(),
        }],
        made_options: made.iter().map(|(m, d)| (m.to_string(), d.to_string())).collect(),
        ..Default::default()
    }
}

/// The demo's first song: the one the page's address names, as the radio opens a song it plays in the studio
/// (`?mock&genre=house&seed=12&bpm=124&key=A+minor&sampled=0`), with the recordings it sampled when it did
/// (`&sampled=1&recordings=[...]`), else `FIRST`.
fn opening() -> (Command, Vec<(sample::Role, sample::Found)>) {
    #[cfg(target_arch = "wasm32")]
    if let Some(p) = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .and_then(|q| web_sys::UrlSearchParams::new_with_str(&q).ok())
        && let Some(asked) = asked_song(|k| p.get(k))
    {
        return (asked, asked_recordings(|k| p.get(k)));
    }
    let (genre, seed) = FIRST;
    let first = Command::NewSong {
        genre: genre.into(),
        seed: Some(seed),
        bpm: None,
        key: None,
        loops: false,
        sampled: None,
        sample_search: None,
        complexity: None,
    };
    (first, Vec::new())
}

/// The recordings an address hands the demo to build its first song on (`recordings`, as the radio links a song it
/// played: a list of each with its role and the search's record of it), at most eight; none when it names none, or
/// none the demo can read.
#[cfg(any(target_arch = "wasm32", test))]
fn asked_recordings(get: impl Fn(&str) -> Option<String>) -> Vec<(sample::Role, sample::Found)> {
    #[derive(serde::Deserialize)]
    struct Given {
        role: String,
        found: sample::Found,
    }
    let Some(text) = get("recordings").filter(|t| t.len() <= 16_000) else { return Vec::new() };
    serde_json::from_str::<Vec<serde_json::Value>>(&text)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| {
            let g: Given = serde_json::from_value(v).ok()?;
            Some((sample::Role::named(&g.role)?, g.found))
        })
        .take(8)
        .collect()
}

/// The song an address asks the demo to open first, by what `get` finds in it: its genre (or a fusion, `trip_hop+idm`,
/// whose `+` an address's query reads as a space, as a form's would: no genre's name has one), and its seed, tempo, key
/// and whether it is built on samples, each as `new_song` takes it; none without a genre.
#[cfg(any(target_arch = "wasm32", test))]
fn asked_song(get: impl Fn(&str) -> Option<String>) -> Option<Command> {
    let genre = get("genre").map(|g| g.trim().replace(' ', "+")).filter(|g| {
        !g.is_empty() && g.len() <= 64 && g.chars().all(|c| c.is_ascii_alphanumeric() || "_+".contains(c))
    })?;
    let sampled = get("sampled").and_then(|s| match s.as_str() {
        "0" | "false" => Some(false),
        "1" | "true" => Some(true),
        _ => None,
    });
    Some(Command::NewSong {
        genre,
        seed: get("seed").and_then(|s| s.parse().ok()),
        bpm: get("bpm").and_then(|b| b.parse::<f64>().ok()).filter(|b| (40.0..=240.0).contains(b)),
        key: get("key").filter(|k| !k.trim().is_empty() && k.len() <= 32),
        loops: false,
        sampled,
        sample_search: None,
        complexity: None,
    })
}

impl Mock {
    /// starts the engine, which makes the demo's first song; `ctx` is woken when the engine or the sampler says
    /// something
    pub fn new(ctx: Option<egui::Context>) -> Mock {
        Mock::start(ctx, true)
    }

    /// the engine without the demo's first song, for a test that opens a song of its own and has no use for that
    /// render, which takes minutes in a debug build
    #[cfg(test)]
    pub(crate) fn without_opening(ctx: Option<egui::Context>) -> Mock {
        Mock::start(ctx, false)
    }

    fn start(ctx: Option<egui::Context>, open: bool) -> Mock {
        let (first, given) = opening();
        let mut mock = Mock {
            engine: Link::new(ctx.clone()),
            state: State::default(),
            release: demo_release(),
            artwork: None,
            preview: None,
            asked_artwork: Vec::new(),
            log: vec!["ludwie demo: the engine runs in this page, and nothing is kept".into()],
            logged: 1,
            engine_logged: 0,
            events: Vec::new(),
            audio: None,
            waiting: 0,
            sampler: sample::Sampler::new(ctx.clone()),
            library: None,
            sampling: None,
            rng: Rng::new(42),
            now: 0.0,
            ctx,
            sounds: None,
            relay: None,
            transport: (Transport::default(), 0.0),
            phone_asks: 0,
            encodes: Vec::new(),
            encode_id: 0,
            finding: meaning::Finding::default(),
            hearing: None,
        };
        // a song the radio played, handed over with the recordings it sampled: those are cut again before it is made
        match &first {
            _ if !open => {}
            Command::NewSong { genre, .. } if !given.is_empty() && mock.sampler.on() => {
                let genre = genre.clone();
                mock.gather_given(&genre, given, first);
            }
            _ => {
                mock.engine.command(OPENING, &first);
                mock.waiting = 1;
            }
        }
        mock
    }

    /// waiting for the engine or the sampler
    pub fn busy(&self) -> bool {
        self.waiting > 0 || self.sampling.is_some() || self.state.busy.is_some()
    }

    pub fn audio(&self, version: u64) -> Option<Arc<Pcm>> {
        self.audio.as_ref().filter(|(v, _)| *v == version).map(|(_, p)| p.clone())
    }

    /// Sends the render of `version` to the engine to make a file of, called `name`: in `format` (`mp3:192`), else
    /// as `DOWNLOAD`; as `PROJECT`, the song itself, to open in ludwie. The file comes as `Event::Delivered`.
    pub fn download(&mut self, version: u64, name: &str, format: Option<&str>) -> Result<(), String> {
        let spec = format.unwrap_or(DOWNLOAD);
        if spec == PROJECT {
            self.encode_id += 1;
            // the release goes with the song once something is given for it: details of its own, or artwork
            let given = self.release.details != demo_release().details || self.artwork.is_some();
            let release = given.then_some((&self.release.details, self.artwork.as_deref()));
            self.engine.project(self.encode_id, release);
            self.encodes.push((self.encode_id, name.to_string()));
            return Ok(());
        }
        let pcm = self.audio(version).ok_or("the demo has let go of that render: render again")?;
        if let Some(why) = self.state.exports.iter().find(|f| f.spec == spec).and_then(|f| f.unavailable.clone()) {
            return Err(why);
        }
        self.encode_id += 1;
        let title = self.state.song.as_ref().map_or_else(String::new, |s| s.title.clone());
        self.engine.encode(self.encode_id, spec, &title, &pcm.samples);
        self.encodes.push((self.encode_id, name.to_string()));
        Ok(())
    }

    /// the script reference, which arrives as an event
    pub fn reference(&mut self) {
        self.engine.reference();
    }

    /// the studio's actions `q` finds, at once, as `Event::Found` (`meaning`)
    pub fn find(&mut self, q: &str, limit: usize) {
        let answer = self.finding.find(q, limit, &self.state, self.now, self.ctx.as_ref());
        self.events.push(Event::Found(answer));
    }

    /// what a search field's words find among the genres or the sounds, at once, as `Event::Searched` (`meaning`)
    pub fn search(&mut self, among: &str, q: &str) {
        if let Ok(found) = self.finding.search(q, among, &self.state, self.sounds.as_ref(), self.ctx.as_ref()) {
            self.events.push(Event::Searched(found));
        }
    }

    /// What was said to the palette, the WAV file of it, heard as `Event::Heard`: in the app by the session's speech
    /// model, on a thread of its own as it takes a moment (and downloads the first time); a page has none.
    pub fn hear(&mut self, wav: Vec<u8>) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let (state, ctx) = (self.state.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(ludwie_session::hearing::hear(wav, &state));
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
            });
            self.hearing = Some(rx);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = wav;
            self.events.push(Event::Heard(Err("the demo in a page cannot hear what is said".into())));
        }
    }

    /// The release's artwork, the file itself, kept with the song for its project file once the engine has said what
    /// it is: a JPEG or a PNG, as stores take, of at most 40 MB. The answer comes as the reply to "artwork".
    pub fn set_artwork(&mut self, bytes: Vec<u8>) {
        if bytes.len() > MOST_ARTWORK {
            let reply = Reply { ok: false, message: "the artwork is over 40 MB".into(), version: self.state.version };
            self.events.push(Event::Reply { what: "artwork".into(), result: Ok(reply) });
            return;
        }
        self.ask_artwork(bytes, true);
    }

    /// `bytes` sent to the engine to say what it is and make its preview (`Heard::Artwork`), as a version of its own
    fn ask_artwork(&mut self, bytes: Vec<u8>, told: bool) {
        let version = self.next_artwork_version();
        self.engine.artwork(version, &bytes);
        self.asked_artwork.push((version, bytes, told));
    }

    /// the version a picture given next is asked as: after every one asked, and after the release's own
    fn next_artwork_version(&self) -> u64 {
        let asked = self.asked_artwork.iter().map(|(v, ..)| *v).max().unwrap_or(0);
        asked.max(self.release.artwork_version) + 1
    }

    /// what the engine said of a picture asked as `version`: the release's artwork from now on, unless a later one
    /// already is; said to the person when they gave it
    fn artwork_said(&mut self, version: u64, result: Result<(String, Vec<u8>), String>) {
        let Some(at) = self.asked_artwork.iter().position(|(v, ..)| *v == version) else { return };
        let (_, bytes, told) = self.asked_artwork.remove(at);
        let reply = match result {
            Ok((label, png)) => {
                if version > self.release.artwork_version {
                    (self.artwork, self.preview) = (Some(bytes), Some((version, png)));
                    (self.release.artwork, self.release.artwork_version) = (Some(label.clone()), version);
                    self.publish();
                }
                Reply { ok: true, message: format!("artwork: {label}"), version: self.state.version }
            }
            Err(why) => Reply { ok: false, message: why, version: self.state.version },
        };
        if told {
            self.events.push(Event::Reply { what: "artwork".into(), result: Ok(reply) });
        }
    }

    /// the artwork kept as `version` as a picture Publish shows (it comes as `Event::Preview`)
    pub fn preview(&mut self, version: u64) {
        let image = match &self.preview {
            Some((v, png)) if *v == version => crate::net::png_image(png),
            _ => Err("the demo holds no such artwork".into()),
        };
        self.events.push(Event::Preview { version, image });
    }

    /// where the playhead is, and whether the song plays: the engine previews an edit there, in a song heard whole, or
    /// plays an edit to the mix by windows while the song plays
    pub fn playhead(&mut self, secs: f64, playing: bool) {
        self.engine.playhead(secs, playing);
    }

    /// a window of the song as it is now, `secs` long from `from` seconds (the live mix), which the engine makes as a
    /// server does; it comes as `Event::Window`, or `Event::WindowRefused` when the engine has none
    pub fn window(&mut self, from: f64, secs: f64) {
        self.engine.window(from, secs);
    }

    /// A recording the person chose or recorded, the file itself, for the engine to listen to as the app listens to
    /// one the studio sends: analyzed, remade, its vocals sampled into the song, its groove taken, or kept as a take.
    /// The answer comes as the reply to `l.what()`.
    pub fn listen(&mut self, l: ludwie_api::Listen, bytes: &[u8]) {
        let what = l.what().to_string();
        // the song remade or opened now is the one the person wants, once the engine has made it
        if matches!(l, ludwie_api::Listen::Remake { .. } | ludwie_api::Listen::OpenProject { .. })
            && let Some(s) = self.sampling.as_mut()
        {
            s.superseded = Some(what);
        }
        self.engine.listen(&l, bytes);
        self.waiting += 1;
    }

    /// what the free libraries offer for `q`, as ludwie's site finds it (the answer comes as `Event::Library`)
    pub fn search_library(&mut self, q: &str) {
        if !self.sampler.on() {
            let why = "the demo searches the libraries through ludwie's site, which it cannot reach from here";
            self.events.push(Event::Library(Err(why.into())));
            return;
        }
        self.sampler.search(q);
        self.library = Some(q.to_string());
    }

    pub fn send(&mut self, cmd: Command) {
        let what = command_name(&cmd);
        let replaces = matches!(cmd, Command::NewSong { .. } | Command::OpenText { .. });
        let here: Option<Result<String, String>> = match &cmd {
            Command::NewSong { genre, sampled, sample_search, .. }
                if self.sampler.on()
                    && self
                        .sampling_of(genre)
                        .is_some_and(|s| sample::sampled(&s, *sampled, sample_search.as_deref())) =>
            {
                let search = sample_search.clone();
                Some(Ok(self.gather(genre, search.as_deref(), cmd.clone())))
            }
            // a recording comes as the file itself (`listen`): the page reads no paths
            Command::Remake { path, .. }
            | Command::Analyze { path }
            | Command::SampleSong { path, .. }
            | Command::ExtractGroove { path, .. } => {
                Some(Err(format!("the demo opens no paths ({path}): choose the file, and the studio hands it over")))
            }
            Command::SetRelease { details, .. } => {
                self.release.details = details.as_ref().clone();
                Some(Ok("kept: the demo checks nothing".into()))
            }
            Command::Save { .. } | Command::Export { .. } => {
                Some(Err("the demo keeps no files: the download button hands you the song as a FLAC file, and \
                          export in another format"
                    .into()))
            }
            Command::Load { path } => {
                Some(Err(format!("the demo opens no paths ({path}): choose the file, and the studio hands it over")))
            }
            Command::WriteKit { .. } => {
                Some(Err("the demo cannot write a release kit: start `ludwie serve` for that".into()))
            }
            Command::InstallPacks { .. } => Some(Err("the demo downloads no packs: install ludwie to get them".into())),
            Command::RequestTake { .. } | Command::CancelTakeRequest { .. } => Some(Err(
                "an assistant asks for takes through `ludwie serve`: in the demo, record one in the Record window"
                    .into(),
            )),
            // a take of the song is the engine's to hear; a recording elsewhere is a path the page cannot open
            Command::TranscribeDrums { take: None, path: Some(path), .. }
            | Command::AssessVoice { take: None, path: Some(path), .. } => {
                Some(Err(format!("the demo opens no paths ({path}): record a take, and the studio hands it over")))
            }
            // a mutation or an evolution the engine stops
            Command::Cancel => {
                self.sampling.take().map(|s| Ok(format!("stopped gathering the samples of a {} song", s.genre)))
            }
            _ => None,
        };
        match here {
            Some(result) => {
                let (ok, message) = match result {
                    Ok(m) => (true, m),
                    Err(m) => (false, m),
                };
                self.publish();
                let reply = Reply { ok, message, version: self.state.version };
                self.events.push(Event::Reply { what, result: Ok(reply) });
            }
            None => {
                self.engine.command(&what, &cmd);
                self.waiting += 1;
                // the song asked for now is the one the person wants, once the engine has made it
                if replaces && let Some(s) = self.sampling.as_mut() {
                    s.superseded = Some(what);
                }
            }
        }
    }

    /// what a genre's songs built on samples dig for, as the engine says (a fusion: the genre that leads it)
    fn sampling_of(&self, genre: &str) -> Option<ludwie_api::GenreSampling> {
        let lead = genre.split('+').next().unwrap_or(genre).trim();
        let mut s = self.state.genres.iter().find(|g| g.name == lead).and_then(|g| g.sampling.clone())?;
        // a fusion's drums are the genre it fuses with: it samples no break (`genres::fuse`)
        if genre.contains('+') {
            s.roles.retain(|r| r.role != "break");
        }
        Some(s)
    }

    /// starts gathering the samples a song of `genre` is built on (its phrase searched for `search`, when given);
    /// `song` makes it once they are here
    fn gather(&mut self, genre: &str, search: Option<&str>, song: Command) -> String {
        let mut rng = Rng::new(self.rng.next());
        let sampling = self.sampling_of(genre).unwrap_or_default();
        let gathering = self.sampler.start(genre, &sampling, search, &mut rng);
        self.sampling =
            Some(Sampling { gathering, started: self.now, rng, genre: genre.to_string(), song, superseded: None });
        let msg = format!(
            "sampling for a {genre} song first: recordings from Freesound, Jamendo and Wikimedia Commons under CC0 or \
             CC BY"
        );
        self.say(msg.clone());
        msg
    }

    /// starts gathering the recordings `given` (the radio's song and those it sampled) for the song `song` makes once
    /// they are cut, no search asked
    fn gather_given(&mut self, genre: &str, given: Vec<(sample::Role, sample::Found)>, song: Command) {
        let n = given.len();
        let gathering = self.sampler.given(genre, given);
        let rng = Rng::new(self.rng.next());
        self.sampling =
            Some(Sampling { gathering, started: self.now, rng, genre: genre.to_string(), song, superseded: None });
        let what = if n == 1 { "recording" } else { "recordings" };
        self.say(format!("the {genre} song the radio played: its {n} {what} cut again first, then the song written"));
    }

    /// the gathering is done: the engine has cut what it found, and makes the song asked for, built on it
    fn sampled(&mut self, s: Sampling) {
        let n = s.gathering.kept.len();
        self.say(format!("{n} sample{} for the {} song", if n == 1 { "" } else { "s" }, s.genre));
        self.engine.command("new_song", &s.song);
        self.waiting += 1;
    }

    fn say(&mut self, line: String) {
        logged(&mut self.log, &mut self.logged, std::iter::once(line), 1);
    }

    /// the engine's state as it is now, its new log lines after what the log already holds
    fn heard(&mut self, state: State) {
        let new = state.logged.saturating_sub(self.engine_logged);
        let kept = usize::try_from(new).unwrap_or(usize::MAX).min(state.log.len());
        logged(&mut self.log, &mut self.logged, state.log[state.log.len() - kept..].iter().cloned(), new);
        self.engine_logged = state.logged;
        self.state = state;
    }

    /// the state as the studio sees it: the engine's, with what the page keeps
    fn publish(&mut self) {
        let mut s = self.state.clone();
        if let Some(song) = &s.song {
            self.release.song_title = song.title.clone();
        }
        s.release = Some(self.release.clone());
        s.phone = self.phone_view();
        s.log.clone_from(&self.log);
        s.logged = self.logged;
        // the gathering is the page's own job, which `Cancel` stops
        if let Some(g) = &self.sampling {
            s.busy = Some(g.gathering.doing());
            s.progress = Some(g.gathering.progress());
            s.cancellable = true;
        }
        self.events.push(Event::State(Box::new(s)));
    }

    /// what the engine and the sampler have done since; `now` in seconds
    pub fn update(&mut self, now: f64) -> Vec<Event> {
        self.now = now;
        if let Some(answer) = self.finding.again(&self.state, now, self.ctx.as_ref()) {
            self.events.push(Event::Found(answer));
        }
        for heard in self.engine.take() {
            match heard {
                Heard::Answer { what, reply, state } => {
                    self.waiting = self.waiting.saturating_sub(1);
                    if let Some(s) = self.sampling.as_mut()
                        && s.superseded.as_deref() == Some(what.as_str())
                    {
                        if reply.ok {
                            let genre = s.genre.clone();
                            self.sampling = None;
                            self.say(format!("stopped gathering the samples of a {genre} song: another song was made"));
                        } else {
                            s.superseded = None;
                        }
                    }
                    self.heard(*state);
                    self.publish();
                    // a take from a phone answers the phone, and is news to the person rather than an answer
                    if what != OPENING && !self.took(&what, &reply) {
                        self.events.push(Event::Reply { what, result: Ok(reply) });
                    }
                }
                Heard::Bred { what, reply, state } => {
                    self.heard(*state);
                    self.publish();
                    self.events.push(Event::Reply { what, result: Ok(reply) });
                }
                Heard::State(state) => {
                    self.heard(*state);
                    self.publish();
                }
                Heard::Rendered { state, samples } => {
                    if let Some(r) = &state.render {
                        self.audio = Some((r.version, Arc::new(Pcm { rate: 48_000, channels: 2, samples })));
                    }
                    self.heard(*state);
                    self.publish();
                }
                Heard::Sounds(list) => {
                    self.sounds = Some(list.clone());
                    self.events.push(Event::Sounds(list));
                }
                Heard::Reference(text) => self.events.push(Event::Reference(Ok(text))),
                Heard::Listened(heard) => self.events.push(Event::Listened(heard)),
                Heard::Sound { id, sounds } => self.rendered(id, sounds),
                Heard::Encoded { id, file } => {
                    let Some(at) = self.encodes.iter().position(|(i, _)| *i == id) else { continue };
                    let (_, name) = self.encodes.remove(at);
                    let delivery = file.map(|f| Delivery::Bytes {
                        name: format!("{name}.{}", f.extension),
                        mime: f.mime,
                        bytes: f.bytes,
                    });
                    self.events.push(Event::Delivered(delivery));
                }
                Heard::Window(window) => self.events.push(Event::Window(window.map(|(version, start, samples)| {
                    (version, start, Arc::new(Pcm { rate: 48_000, channels: 2, samples }))
                }))),
                Heard::WindowRefused(why) => self.events.push(Event::WindowRefused(why)),
                // a project opened: the release it carries is the song's from now on, its artwork too once the
                // engine has said what it is
                Heard::Release { details, artwork, described } => {
                    self.release.details = *details;
                    (self.artwork, self.preview, self.release.artwork) = (None, None, None);
                    match (artwork, described) {
                        // what the engine made of it as it opened: the cover shows at once
                        (Some(a), Some(result)) => {
                            let version = self.next_artwork_version();
                            self.asked_artwork.push((version, a, false));
                            self.artwork_said(version, result);
                        }
                        (Some(a), None) => self.ask_artwork(a, false),
                        (None, _) => {}
                    }
                    self.publish();
                }
                Heard::Artwork { version, result } => self.artwork_said(version, result),
                Heard::Sampled { id, result } => {
                    if let Some(s) = self.sampling.as_mut() {
                        let lines = s.gathering.answer(id, result);
                        for line in lines {
                            self.say(line);
                        }
                        self.publish();
                    }
                }
            }
        }
        self.phones();
        self.sampler.poll();
        if let Some(q) = &self.library
            && let Some(found) = self.sampler.searched(q)
        {
            let hits = found.map(|found| found.iter().map(|f| self.sampler.hit(f)).collect());
            self.events.push(Event::Library(hits));
            self.library = None;
        }
        if let Some(mut s) = self.sampling.take() {
            let mut lines = self.sampler.advance(&mut s.gathering, &mut s.rng);
            for c in s.gathering.take_cuts() {
                self.engine.recording(c.id, c.recording, &c.bytes);
            }
            if now - s.started > SAMPLE_WAIT {
                lines.extend(s.gathering.give_up());
            }
            let moved = !lines.is_empty();
            for line in lines {
                self.say(line);
            }
            // done, unless a song asked for since may take its place: the engine's answer to it decides
            if s.gathering.done() && s.superseded.is_none() {
                self.sampled(s);
            } else {
                self.sampling = Some(s);
            }
            if moved {
                self.publish();
            }
        }
        let heard = match self.hearing.as_ref().map(std::sync::mpsc::Receiver::try_recv) {
            Some(Ok(heard)) => Some(heard),
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => Some(Err("the speech model stopped".into())),
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) | None => None,
        };
        if let Some(heard) = heard {
            self.events.push(Event::Heard(heard));
            self.hearing = None;
        }
        std::mem::take(&mut self.events)
    }
}

pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0);
    format!("{}:{:02}", (s / 60.0) as u64, (s % 60.0) as u64)
}

/// the lines a log keeps, as the app's does
const LOG: usize = 200;

/// `lines` after the end of `log`, and `count` more lines had in all (more than `lines` holds when some of them had
/// rolled out of the engine's log already), the oldest let go past `LOG`
fn logged(log: &mut Vec<String>, had: &mut u64, lines: impl Iterator<Item = String>, count: u64) {
    log.extend(lines);
    *had += count;
    if log.len() > LOG {
        log.drain(..log.len() - LOG);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn the_demo_s_log_counts_its_own_lines_and_the_engine_s_in_the_order_they_came() {
        let (mut log, mut had) = (vec!["ludwie demo".to_string()], 1);
        let engine = |lines: &[&str]| lines.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        logged(&mut log, &mut had, engine(&["rendered"]).into_iter(), 1);
        logged(&mut log, &mut had, std::iter::once("stopped gathering the samples".to_string()), 1);
        // a job that began here sees only what came after it: the engine's failure, not the page's line before it
        let began = had;
        logged(&mut log, &mut had, engine(&["render failed: no sound"]).into_iter(), 1);
        let new = usize::try_from(had - began).unwrap();
        assert_eq!(&log[log.len() - new..], ["render failed: no sound"]);
        assert_eq!((had, log.len()), (4, 4));
        // lines that rolled out of the engine's log still count, and the log keeps its last `LOG`
        logged(&mut log, &mut had, (0..LOG + 10).map(|i| i.to_string()), LOG as u64 + 30);
        assert_eq!((had, log.len(), log.last().map(String::as_str)), (LOG as u64 + 34, LOG, Some("209")));
    }

    /// the seconds between the keys' notes, as the engine lays them out and as the demo tells the phone
    const SLOT: f64 = ludwie::pads::SLOT_SECS;

    /// Steps the demo until `done` says it is there, its events kept: the engine works on a thread of its own. The
    /// demo's clock stands still while the engine has answers to give and runs ahead while it has none: the engine's
    /// work takes no time in the demo, as on a computer fast enough for it, so that the demo's own timers (the minute
    /// it waits for samples) never run out behind an engine a busy computer slows down.
    fn until(mock: &mut Mock, now: &mut f64, done: impl Fn(&Mock) -> bool) -> Vec<Event> {
        let (t0, mut events) = (Instant::now(), Vec::new());
        loop {
            if mock.waiting == 0 {
                *now += 0.05;
            }
            events.extend(mock.update(*now));
            if done(mock) {
                return events;
            }
            assert!(t0.elapsed() < Duration::from_secs(180), "the demo never got there: {:#?}", mock.state.log);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// the whole song rendered as it is, not only its first bars
    fn rendered(m: &Mock) -> bool {
        let whole = |r: &ludwie_api::RenderView| r.version == m.state.song_version && r.url != ludwie_api::PREVIEW_URL;
        m.waiting == 0 && m.state.render.as_ref().is_some_and(whole)
    }

    fn replies(events: &[Event]) -> Vec<&Reply> {
        events.iter().filter_map(|e| if let Event::Reply { result: Ok(r), .. } = e { Some(r) } else { None }).collect()
    }

    #[test]
    fn a_phone_plays_along_through_the_relay() {
        use phone::Said;
        use serde_json::{Value, json};
        let (mut mock, mut now) = (Mock::new(None), 0.0);
        // once the engine is idle, so that the phone's questions are its next work
        until(&mut mock, &mut now, |m| rendered(m) && m.sounds.is_some());
        // the room, as the relay gives it, without its socket: what it brings goes in the inbox
        mock.relay = Some(phone::Relay::standing("https://ludwie.com/phone/?room=r"));
        let p = "0f0f0f0f-0f0f-0f0f-0f0f-0f0f0f0f0f0f";
        let ask = |m: &mut Mock, id: u64, method: &str, path: &str, body: Value| {
            let q = json!({ "id": id, "method": method, "path": path, "body": body });
            m.relay.as_mut().unwrap().inbox.push(format!("{p}\n{q}"));
        };
        let answer = |m: &Mock, want: u64| {
            m.relay.as_ref().unwrap().out.iter().find_map(|s| match s {
                Said::Answer { id, status, body, .. } if *id == want => Some((*status, body.clone())),
                Said::Sound { id, wav, .. } if *id == want => Some((200, json!(wav.len()))),
                _ => None,
            })
        };
        mock.relay.as_mut().unwrap().inbox.push(format!("{p}\n{{\"event\":\"joined\"}}"));
        mock.transport(Transport { playing: true, at: 3.0 });
        ask(&mut mock, 1, "GET", "api/clock", Value::Null);
        ask(&mut mock, 2, "GET", "api/song", Value::Null);
        ask(&mut mock, 3, "GET", "api/hits/kick", Value::Null);
        ask(&mut mock, 4, "POST", "api/take", json!({ "cmd": "set_tempo", "bpm": 90 }));
        ask(&mut mock, 5, "GET", "api/settings", Value::Null);
        until(&mut mock, &mut now, |m| answer(m, 3).is_some());
        let (_, clock) = answer(&mock, 1).unwrap();
        assert_eq!((clock["playing"].as_bool(), clock["at"].as_f64()), (Some(true), Some(3.0)));
        let (status, song) = answer(&mock, 2).unwrap();
        assert_eq!(status, 200);
        assert!(song["lanes"].as_array().unwrap().iter().any(|l| l == "kick"), "{song}");
        assert_eq!(song["slot"], json!(SLOT), "the phone's keys are laid out as the engine lays them");
        let hit = mock.relay.as_ref().unwrap().out.iter().find_map(|s| match s {
            Said::Sound { id: 3, wav, .. } => Some(wav.clone()),
            _ => None,
        });
        assert_eq!(&hit.unwrap()[..4], b"RIFF");
        assert_eq!(answer(&mock, 4).unwrap().0, 403, "a phone sends takes and nothing else");
        assert_eq!(answer(&mock, 5).unwrap().0, 404);
        assert_eq!(mock.phone_view().map(|v| v.phones), Some(1), "the studio sees the phone");
        // the phone plays the song in the studio, from a place, and stops it: each ask its own, for the studio to do
        ask(&mut mock, 8, "POST", "api/play", json!({ "playing": true, "at": 12.5 }));
        ask(&mut mock, 9, "POST", "api/play", json!({ "at": 3 }));
        mock.update(now);
        assert_eq!((answer(&mock, 8).unwrap().0, answer(&mock, 9).unwrap().0), (204, 400));
        let play = |id, playing, at| Some(ludwie_api::PlayAsk { id, playing, at });
        assert_eq!(mock.phone_view().and_then(|v| v.play), play(1, true, Some(12.5)));
        ask(&mut mock, 10, "POST", "api/play", json!({ "playing": false }));
        mock.update(now);
        assert_eq!(mock.phone_view().and_then(|v| v.play), play(2, false, None));
        // a song newer than this one is waited for; a take makes one
        let version = mock.state.song_version;
        ask(&mut mock, 6, "GET", &format!("api/song?after={version}"), Value::Null);
        let from = mock.state.song.as_ref().unwrap().sections[0].name.clone();
        let hits = json!([{ "lane": "kick", "t": 0 }, { "lane": "kick", "t": 2 }]);
        ask(&mut mock, 7, "POST", "api/take", json!({ "cmd": "add_hits", "from": from, "hits": hits, "bars": 1 }));
        mock.update(now);
        assert!(answer(&mock, 6).is_none(), "held until the song changes");
        let events = until(&mut mock, &mut now, |m| answer(m, 7).is_some() && answer(m, 6).is_some());
        let (status, reply) = answer(&mock, 7).unwrap();
        assert!(status == 200 && reply["ok"] == true, "{reply}");
        assert!(answer(&mock, 6).unwrap().1["version"].as_u64() > Some(version));
        assert!(
            events.iter().any(|e| matches!(e, Event::Said { text, ok: true } if text.starts_with("from the phone: ")))
        );
        assert!(replies(&events).is_empty(), "the phone's take is no answer to the person");
        mock.phone(false);
        assert_eq!(mock.phone_view(), None);
        // a sound still on its way when the page stopped answers nothing asked since it was served again
        mock.relay = Some(phone::Relay::standing("https://ludwie.com/phone/?room=r"));
        ask(&mut mock, 8, "GET", "api/record?track=kick&bar=0&bars=1", Value::Null);
        mock.update(now);
        mock.relay = Some(phone::Relay::standing("https://ludwie.com/phone/?room=r"));
        ask(&mut mock, 9, "GET", "api/keys?sound=epiano&low=59&high=65&step=3", Value::Null);
        until(&mut mock, &mut now, |m| answer(m, 9).is_some());
        assert!(answer(&mock, 8).is_none(), "the record went to no one");
        let keys = mock.relay.as_ref().unwrap().out.iter().find_map(|s| match s {
            Said::Sound { id: 9, wav, .. } => Some(wav.len()),
            _ => None,
        });
        // three notes a slot each, 16-bit stereo at 48 kHz: not the record of one bar
        assert_eq!(keys, Some(44 + (3.0 * SLOT * 48_000.0) as usize * 4));
        // the demo opened again in another tab took the room: this one lets it, and says so
        mock.relay.as_mut().unwrap().inbox.push("\n{\"event\":\"replaced\"}".into());
        let events = mock.update(now);
        assert_eq!(mock.phone_view(), None);
        assert!(events.iter().any(|e| matches!(e, Event::PhoneRefused(text) if text.contains("another tab"))));
    }

    #[test]
    fn the_demo_opens_with_a_song_of_the_engines_and_renders_judges_and_plays_it() {
        let (mut mock, mut now) = (Mock::new(None), 0.0);
        let events = until(&mut mock, &mut now, rendered);
        assert!(events.iter().any(|e| matches!(e, Event::Sounds(s) if !s.synths.is_empty())), "the engine's sounds");
        assert!(replies(&events).is_empty(), "the demo's own first song is no answer to the person");
        let s = &mock.state;
        let song = s.song.as_ref().unwrap();
        assert_eq!((song.genre.as_str(), song.seed), FIRST);
        assert!(song.tracks.len() >= 8, "a whole arrangement, not {} tracks", song.tracks.len());
        let r = s.render.as_ref().unwrap();
        let pcm = mock.audio(r.version).expect("the render's audio");
        assert!((pcm.frames() as f64 / 48_000.0 - r.seconds).abs() < 0.01 && r.seconds > 60.0, "{} s", r.seconds);
        assert!(s.verdict.as_ref().is_some_and(|v| v.total > 0.0));
        assert!(song.tracks.iter().any(|t| t.loudness.is_some()), "the meters read the render");
    }

    #[test]
    fn a_change_to_the_mix_while_the_song_plays_is_heard_by_the_engines_windows_before_its_render_comes() {
        let (mut mock, mut now) = (Mock::new(None), 0.0);
        until(&mut mock, &mut now, rendered);
        let track = mock.state.song.as_ref().unwrap().tracks[0].name.clone();
        let fader = serde_json::json!({ "cmd": "set_mix", "track": track, "level_db": -9.0 });
        // as the studio sends a command while the song plays
        mock.playhead(9.0, true);
        mock.send(serde_json::from_value(fader).unwrap());
        until(&mut mock, &mut now, |m| m.waiting == 0);
        let song = mock.state.song_version;
        // as the studio asks for one while the song plays: the render waits while windows play the change
        mock.window(10.0, 1.0);
        let t0 = Instant::now();
        let window = loop {
            now += 0.05;
            if let Some(w) =
                mock.update(now).into_iter().find_map(|e| if let Event::Window(w) = e { Some(w) } else { None })
            {
                break w;
            }
            assert!(t0.elapsed() < Duration::from_secs(120), "no window came: {:#?}", mock.state.log);
            std::thread::sleep(Duration::from_millis(10));
        };
        let (version, start, pcm) = window.expect("a window of the song as it is now");
        assert_eq!((version, start, pcm.frames(), pcm.rate), (song, 10.0, 48_000, 48_000));
        let older = mock.state.render.as_ref().is_some_and(|r| r.version < song);
        assert!(older, "neither a preview nor a render of the change while windows play it");
        // which comes by itself once the studio stops asking for windows
        until(&mut mock, &mut now, rendered);
    }

    #[test]
    fn an_address_naming_a_song_opens_the_demo_on_it_as_the_radio_links_one() {
        let address: std::collections::BTreeMap<&str, &str> =
            [("genre", "deep_house"), ("seed", "812"), ("bpm", "121.5"), ("key", "F minor"), ("sampled", "0")].into();
        let get = |a: &std::collections::BTreeMap<&str, &str>, k: &str| a.get(k).map(|v| v.to_string());
        let Some(Command::NewSong { genre, seed, bpm, key, sampled, .. }) = asked_song(|k| get(&address, k)) else {
            panic!("a song")
        };
        assert_eq!(
            (genre.as_str(), seed, bpm, key.as_deref(), sampled),
            ("deep_house", Some(812), Some(121.5), Some("F minor"), Some(false))
        );
        // a genre alone, and a fusion; what is not a number or out of range left to the engine to choose
        let fusion: std::collections::BTreeMap<&str, &str> =
            [("genre", "trip_hop+idm"), ("bpm", "900"), ("seed", "x")].into();
        let Some(Command::NewSong { genre, seed, bpm, key, sampled, .. }) = asked_song(|k| get(&fusion, k)) else {
            panic!("a fusion")
        };
        assert_eq!((genre.as_str(), seed, bpm, key, sampled), ("trip_hop+idm", None, None, None, None));
        // the same typed into the address: `genre=trip_hop+idm`, whose `+` the page's query reads as a space
        let typed: std::collections::BTreeMap<&str, &str> = [("genre", "trip_hop idm")].into();
        let Some(Command::NewSong { genre, .. }) = asked_song(|k| get(&typed, k)) else { panic!("a fusion typed") };
        assert_eq!(genre, "trip_hop+idm");
        // no genre, or one that is no name, opens the demo's own first song
        let none: std::collections::BTreeMap<&str, &str> = [("seed", "3")].into();
        assert!(asked_song(|k| get(&none, k)).is_none());
        let odd: std::collections::BTreeMap<&str, &str> = [("genre", "<script>")].into();
        assert!(asked_song(|k| get(&odd, k)).is_none());
    }

    #[test]
    fn an_address_hands_over_the_recordings_the_radios_song_sampled_each_with_its_role() {
        let f = |id: &str, title: &str| sample::tests::found(id, title, 6.0, &["drums"]);
        let given = serde_json::json!([
            {"role": "break", "found": {"id": "freesound:7", "provider": "freesound", "title": "Funk Break", "creator": "someone",
                "license": "by", "license_version": "4.0", "license_url": "https://creativecommons.org/licenses/by/4.0/",
                "page": "https://freesound.org/s/7/", "audio": "audio/1/7_1.ogg", "ext": "wav", "seconds": 6.0, "tags": ["drums"]}},
            {"role": "phrase", "found": {"id": "freesound:8", "provider": "freesound", "title": "Old Soul", "creator": "someone",
                "license": "by", "license_version": "4.0", "license_url": "https://creativecommons.org/licenses/by/4.0/",
                "page": "https://freesound.org/s/8/", "audio": "audio/1/8_1.ogg", "ext": "wav", "seconds": 6.0, "tags": ["drums"]}},
            {"role": "a role no song has", "found": {}}
        ])
        .to_string();
        let got = asked_recordings(|k| (k == "recordings").then(|| given.clone()));
        let want = vec![(sample::Role::Break, f("7", "Funk Break")), (sample::Role::Phrase, f("8", "Old Soul"))];
        assert_eq!(got, want, "each with its role, in order; one the demo cannot read is left out");
        assert!(asked_recordings(|_| None).is_empty());
        assert!(asked_recordings(|_| Some("not a list".into())).is_empty());
    }

    #[test]
    fn edits_scripts_and_undo_are_the_engines() {
        let (mut mock, mut now) = (Mock::new(None), 0.0);
        until(&mut mock, &mut now, |m| m.waiting == 0);
        let bpm = mock.state.song.as_ref().unwrap().bpm;
        mock.send(Command::SetTempo { bpm: 128.0 });
        until(&mut mock, &mut now, |m| m.waiting == 0);
        assert_eq!(mock.state.song.as_ref().unwrap().bpm, 128.0);
        assert_eq!(mock.state.undo_label.as_deref(), Some("tempo 128"));
        mock.send(Command::RunScript { code: "mix(\"bass\", #{ level: 2 });\nnope(".into() });
        let events = until(&mut mock, &mut now, |m| m.waiting == 0);
        let said = replies(&events);
        assert!(said.iter().any(|r| !r.ok && r.message.contains("line 2")), "a script's error says where");
        mock.send(Command::Undo);
        until(&mut mock, &mut now, |m| m.waiting == 0);
        assert_eq!(mock.state.song.as_ref().unwrap().bpm, bpm);
    }

    #[test]
    fn what_the_demo_cannot_do_it_says() {
        let mut mock = Mock::new(None);
        for (cmd, words) in [
            (Command::Save { path: None, stems: false }, "the download button"),
            (Command::InstallPacks { names: Vec::new() }, "install ludwie"),
        ] {
            mock.send(cmd);
            let events = mock.update(0.0);
            assert!(replies(&events).iter().any(|r| !r.ok && r.message.contains(words)), "{words}");
        }
    }

    /// a WAV file of `l` (mono, at 48 kHz), as a library would serve a recording
    fn wav(l: &[f32]) -> Vec<u8> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut out = std::io::Cursor::new(Vec::new());
        let mut w = hound::WavWriter::new(&mut out, spec).unwrap();
        for v in l {
            w.write_sample((v.clamp(-1.0, 1.0) * 32_000.0) as i16).unwrap();
        }
        w.finalize().unwrap();
        out.into_inner()
    }

    /// eight bars at 90 BPM of A minor and F major, a chord struck on each beat over a kick, as a record would play
    fn phrase() -> Vec<f32> {
        let (sr, beat) = (48_000.0, 60.0 / 90.0);
        let n = (32.0 * beat * sr) as usize;
        (0..n)
            .map(|i| {
                let t = i as f64 / sr;
                let (b, into) = ((t / beat) as usize, t % beat);
                let notes: &[f64] = if (b / 4) % 2 == 0 { &[57.0, 60.0, 64.0] } else { &[53.0, 57.0, 60.0] };
                let chord: f64 = notes
                    .iter()
                    .map(|m| (std::f64::consts::TAU * 440.0 * 2f64.powf((m - 69.0) / 12.0) * t).sin())
                    .sum();
                let kick = (std::f64::consts::TAU * 55.0 * t).sin() * (-into * 30.0).exp();
                (0.15 * chord * (-into * 3.0).exp() + 0.5 * kick) as f32
            })
            .collect()
    }

    fn noise(secs: f64, seed: u64) -> Vec<f32> {
        let mut rng = Rng::new(seed);
        (0..(secs * 48_000.0) as usize).map(|_| (rng.next() >> 40) as f32 / (1u64 << 24) as f32 * 0.4 - 0.2).collect()
    }

    /// answers what the sampler asks for, as the site would: a phrase in A minor at 90 BPM, a break and some crackle,
    /// each found for the searches of its role in the genre's sampling, as files the engine cuts
    fn feed_samples(mock: &mut Mock, now: &mut f64) {
        use sample::tests::found;
        let roles = mock.sampling_of("trip_hop").expect("trip-hop samples").roles;
        let of = |q: &str| roles.iter().find(|r| r.search.iter().any(|s| s == q)).map(|r| r.role.clone());
        let t0 = Instant::now();
        loop {
            *now += 0.05;
            mock.update(*now);
            for asked in mock.sampler.pending() {
                if let Some(q) = asked.strip_prefix("search:") {
                    let list = match of(q).as_deref() {
                        Some("phrase") => vec![found("p", "Orchestral Strings", 21.333, &[])],
                        Some("break") => vec![found("b", "drums 92 bpm", 2.6087, &[])],
                        // no voices here: the song goes without one
                        Some("vocal") => Vec::new(),
                        _ => vec![found("t", "Vinyl Crackle Analogue 1", 6.0, &[])],
                    };
                    mock.sampler.arrive_search(q, Ok(list));
                } else if let Some(a) = asked.strip_prefix("audio:") {
                    let file = match a {
                        "audio/1/p_1.ogg" => wav(&phrase()),
                        "audio/1/b_1.ogg" => wav(&noise(2.6087, 9)),
                        _ => wav(&noise(6.0, 11)),
                    };
                    mock.sampler.arrive_audio(a, Ok(file));
                }
            }
            if mock.sampling.is_none() {
                break;
            }
            assert!(t0.elapsed() < Duration::from_secs(120), "the gathering never ended: {:#?}", mock.state.log);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_song_of_a_genre_built_on_samples_is_built_on_what_the_sampler_finds() {
        let (mut mock, mut now) = (Mock::new(None), 0.0);
        until(&mut mock, &mut now, |m| m.waiting == 0);
        mock.sampler = sample::Sampler::by_hand();
        mock.send(Command::NewSong {
            genre: "trip_hop".into(),
            seed: Some(4),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        });
        let shown = mock.update(now);
        let busy = shown
            .iter()
            .find_map(|e| if let Event::State(s) = e { s.busy.clone().map(|b| (b, s.cancellable)) } else { None });
        assert!(
            busy.is_some_and(|(b, can)| b.starts_with("sampling") && can),
            "it says it is sampling, which may stop"
        );
        feed_samples(&mut mock, &mut now);
        until(&mut mock, &mut now, rendered);
        let song = mock.state.song.as_ref().unwrap();
        // the phrase's tempo, played at its own speed or a few semitones slower, in trip-hop's range
        assert_eq!(song.genre, "trip_hop");
        assert!((78.0..=94.0).contains(&song.bpm), "{}", song.bpm);
        for name in ["sample", "break", "texture"] {
            let t = song.tracks.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("a {name} track"));
            assert!(t.loudness.is_some(), "{name} plays");
        }
        // credited as the app credits a sample it cut
        assert!(mock.state.log.iter().any(|l| l.contains("\"Orchestral Strings\" by someone, CC BY 4.0")), "credited");
    }

    #[test]
    fn a_house_song_asked_for_samples_is_built_on_them_and_one_not_asked_is_not() {
        let (mut mock, mut now) = (Mock::new(None), 0.0);
        until(&mut mock, &mut now, |m| m.waiting == 0);
        mock.sampler = sample::Sampler::by_hand();
        let house = |sampled: Option<bool>, sample_search: Option<&str>| Command::NewSong {
            genre: "house".into(),
            seed: Some(4),
            bpm: None,
            key: None,
            loops: false,
            sampled,
            sample_search: sample_search.map(str::to_string),
            complexity: None,
        };
        mock.send(house(None, None));
        assert!(mock.sampling.is_none(), "house is not sampled unless asked");
        until(&mut mock, &mut now, |m| m.waiting == 0);
        mock.send(house(None, Some("70s soul")));
        assert!(mock.sampling.is_some(), "words of one's own ask for samples");
        mock.update(now);
        let words: Vec<String> = mock.sampler.pending();
        assert!(words.iter().any(|w| w == "search:70s soul"), "{words:?}");
    }

    #[test]
    fn a_song_asked_for_while_samples_are_gathered_for_another_is_the_song_made() {
        let (mut mock, mut now) = (Mock::new(None), 0.0);
        until(&mut mock, &mut now, |m| m.waiting == 0);
        mock.sampler = sample::Sampler::by_hand();
        mock.send(Command::NewSong {
            genre: "trip_hop".into(),
            seed: Some(4),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        });
        assert!(mock.sampling.is_some());
        mock.send(Command::Load { path: "elsewhere/song.json".into() });
        mock.send(Command::NewSong {
            genre: "polka".into(),
            seed: Some(2),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        });
        until(&mut mock, &mut now, |m| m.waiting == 0);
        assert!(mock.sampling.is_some(), "a song that could not be made takes nothing's place");
        mock.send(Command::NewSong {
            genre: "dnb".into(),
            seed: Some(2),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        });
        until(&mut mock, &mut now, |m| m.waiting == 0);
        assert!(mock.sampling.is_none(), "the gathering for the trip-hop song stops once the dnb song is made");
        feed_samples(&mut mock, &mut now);
        until(&mut mock, &mut now, |m| m.waiting == 0);
        assert_eq!(mock.state.song.as_ref().unwrap().genre, "dnb", "and its song never replaces the one asked for");
        assert!(mock.log.iter().any(|l| l.starts_with("stopped gathering the samples of a trip_hop song")));
    }

    #[test]
    fn without_anywhere_to_ask_a_genre_built_on_samples_plays_what_stands_in_for_them() {
        let (mut mock, mut now) = (Mock::new(None), 0.0);
        until(&mut mock, &mut now, |m| m.waiting == 0);
        assert!(!mock.sampler.on(), "no address for the samples");
        mock.send(Command::NewSong {
            genre: "trip_hop".into(),
            seed: Some(4),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        });
        until(&mut mock, &mut now, |m| m.waiting == 0);
        let song = mock.state.song.as_ref().unwrap();
        assert_eq!(song.genre, "trip_hop");
        assert!(!song.tracks.iter().any(|t| t.name == "sample"), "nothing sampled to play");
    }

    #[test]
    fn a_fusion_looks_for_no_break_its_drums_are_the_other_genres() {
        let (mut mock, mut now) = (Mock::new(None), 0.0);
        until(&mut mock, &mut now, |m| m.waiting == 0);
        let roles = |genre: &str| -> Vec<String> {
            mock.sampling_of(genre).map(|s| s.roles.into_iter().map(|r| r.role).collect()).unwrap_or_default()
        };
        assert!(roles("trip_hop").contains(&"break".to_string()));
        assert!(!roles("trip_hop+idm").contains(&"break".to_string()));
        assert!(roles("trip_hop+idm").contains(&"phrase".to_string()));
    }

    #[test]
    fn the_sites_worker_takes_every_search_a_genre_digs_with() {
        // the words the Worker passes on to the libraries, as it reads them (`WORDS` in site/worker/index.js)
        let worker = include_str!("../../../../site/worker/index.js");
        assert!(worker.contains(r"const WORDS = /^[\p{L}\p{N}][\p{L}\p{N} &'.-]{0,59}$/u;"), "the Worker's words");
        for g in ludwie::genres::all().unwrap() {
            for r in g.sampling.iter().flat_map(|s| [&s.drum_break, &s.phrase, &s.texture, &s.vocal]).flatten() {
                for q in &r.search {
                    let ok = q.chars().count() <= 60
                        && q.chars().next().is_some_and(char::is_alphanumeric)
                        && q.chars().all(|c| c.is_alphanumeric() || " &'.-".contains(c));
                    assert!(ok, "{} digs with '{q}', which the site's Worker would turn down", g.name);
                }
            }
        }
    }
}
