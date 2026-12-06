//! The MCP tools: what an assistant (Claude, ChatGPT, any MCP client) uses to make and edit songs. They work
//! through a `Backend`: the session in this process, or a ludwie app that is already running (through its HTTP
//! API), so an assistant connected with `ludwie mcp` edits the very song the person has open in the studio.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ludwie_api::{ChatMessage, Command, Reply, SoundList, State, TakeStatus};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ServerHandler, schemars, tool, tool_handler, tool_router};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::app::App;
use ludwie_session::views;

mod brief;
mod raw;

#[derive(Clone)]
pub enum Backend {
    /// the session in this process; `base` is where its HTTP server (audio, web UI) answers
    Local { app: Arc<App>, base: String },
    /// a ludwie app running elsewhere
    Remote { base: String, token: Option<String> },
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).http_status_as_error(false).build().into()
}

fn remote_get(base: &str, token: &Option<String>, path: &str, timeout: Duration) -> Result<String, String> {
    let mut req = agent(timeout).get(format!("{base}{path}"));
    if let Some(t) = token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    let mut res = req.call().map_err(|e| format!("cannot reach ludwie at {base}: {e}"))?;
    let ok = res.status().is_success();
    let body = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
    if ok { Ok(body) } else { Err(format!("ludwie at {base}: {body}")) }
}

/// `s` as a URL's query value
fn url_value(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn remote_json<T: DeserializeOwned>(
    base: &str,
    token: &Option<String>,
    path: &str,
    timeout: Duration,
) -> Result<T, String> {
    serde_json::from_str(&remote_get(base, token, path, timeout)?).map_err(|e| e.to_string())
}

/// what answers at an address
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Probe {
    /// a ludwie app that takes these credentials, and its version ("0.8.0"; empty when it does not say)
    Ludwie(String),
    /// a ludwie app that wants a token: none was given, or another one
    NeedsToken,
    /// nothing, or something that is not ludwie
    Nothing,
}

/// What the `version` tool says: these tools' version, the ludwie they drive, where it answers (`base`; their own
/// session when `own`) and what it says of itself (`hello`, as `/api/hello` answers), and whether a studio follows it:
/// one that asked for its song in the last minute, none, or, from a ludwie before 0.11 that does not say, unknown.
fn version_said(base: &str, own: bool, hello: &serde_json::Value) -> String {
    let tools = env!("CARGO_PKG_VERSION");
    let engine = hello["version"].as_str().unwrap_or_default();
    let at = if base.is_empty() { "in this process".to_string() } else { format!("at {base}") };
    let whose = if own { "a session of their own" } else { "the ludwie" };
    let which = if engine.is_empty() { "of an early version".to_string() } else { format!("ludwie {engine}") };
    let mut out = format!("ludwie {tools}: these tools.\nThey drive {whose} {at}, {which}.\n");
    out.push_str(&match hello.get("studio") {
        Some(serde_json::Value::Object(s)) => format!(
            "A studio follows it (ludwie {}, which asked for the song {} s ago): the person sees and hears what you \
             change.",
            s.get("version").and_then(|v| v.as_str()).unwrap_or("of an early version"),
            s.get("seconds").and_then(|v| v.as_u64()).unwrap_or(0)
        ),
        Some(_) => "No studio follows it now. If the person has the studio open, it runs another ludwie and does not \
                    show what you change: the studio says so in a banner when an older ludwie holds its port, and its \
                    Stop it and take port 7878 sets it right, after which the person restarts you. Otherwise ask them \
                    to connect you again from the studio (? menu, Connect an assistant) and restart you."
            .to_string(),
        None => "Whether a studio follows it, a ludwie this old does not say.".to_string(),
    });
    if !engine.is_empty() && ludwie_api::older(engine, tools) {
        out.push_str(
            "\nThat ludwie is older than these tools, which may drive some of it wrong: ask the person to update it.",
        );
    }
    out
}

/// What `status` says of the project (design 0026): the folder the open song is kept in and whether it has changes
/// that folder does not have yet, the projects worked on most recently, and a copy of a song that a session left
/// without saving, with what acts on each. `now` is seconds since 1970, as their times are.
fn project_said(st: &State, now: u64) -> String {
    let ago = |at: u64| match now.saturating_sub(at) {
        s if s < 90 => "just now".to_string(),
        s if s < 90 * 60 => format!("{} minutes ago", s / 60),
        s if s < 36 * 3600 => format!("{} hours ago", s / 3600),
        s => format!("{} days ago", s / 86_400),
    };
    let mut out = match (&st.folder, st.unsaved) {
        (Some(f), true) => format!("project: {f}, with changes not saved yet (save keeps them there)\n"),
        (Some(f), false) => format!("project: {f}, saved\n"),
        (None, true) => "project: none yet, as the song has never been saved (save makes its folder)\n".into(),
        (None, false) => String::new(),
    };
    if !st.recent.is_empty() {
        out.push_str("recent projects, newest first (open takes a folder):\n");
        for p in st.recent.iter().take(5) {
            let length = format!("{}:{:02}", (p.seconds / 60.0) as u64, (p.seconds % 60.0) as u64);
            let genre = p.genre.replace('_', " ");
            out.push_str(&format!("- {} ({genre}, {length}) in {}, {}\n", p.title, p.folder, ago(p.at)));
        }
    }
    if let Some(r) = &st.recovery {
        let of = r.folder.as_deref().map_or("a song never saved".to_string(), |f| format!("the project in {f}"));
        out.push_str(&format!(
            "a copy of \"{}\" ({of}) waits, left without saving {}: command {{\"cmd\": \"recover\", \"keep\": true}} \
             opens it again, and false throws it away\n",
            r.title,
            ago(r.at)
        ));
    }
    out
}

/// Whether a ludwie of `version` ("0.2.0") is older than this one, which its studio and its tools would drive wrong:
/// one an assistant set up before this version came may still be running. A ludwie that does not say is older.
pub fn older_than_this(version: &str) -> bool {
    ludwie_api::older(version, env!("CARGO_PKG_VERSION"))
}

/// what is answering at `base`?
pub fn probe(base: &str, token: &Option<String>) -> Probe {
    let mut req = agent(Duration::from_millis(800)).get(format!("{base}/api/hello"));
    if let Some(t) = token {
        req = req.header("Authorization", format!("Bearer {t}"));
    }
    let Ok(mut res) = req.call() else { return Probe::Nothing };
    let status = res.status();
    let body = res.body_mut().read_to_string().unwrap_or_default();
    // a claudius of 0.16 or earlier, still running, says "claudius" (design 0031)
    if status.is_success() && (body.contains("\"ludwie\"") || body.contains("\"claudius\"")) {
        let hello = serde_json::from_str::<serde_json::Value>(&body).ok();
        let version = hello.as_ref().and_then(|h| h.get("version")?.as_str()).unwrap_or_default();
        Probe::Ludwie(version.to_string())
    } else if status == 401 && (body.contains("ludwie needs its token") || body.contains("claudius needs its token")) {
        Probe::NeedsToken
    } else {
        Probe::Nothing
    }
}

impl Backend {
    pub fn base_url(&self) -> &str {
        match self {
            Backend::Local { base, .. } | Backend::Remote { base, .. } => base,
        }
    }

    pub async fn command(&self, c: Command) -> Result<Reply, String> {
        match self {
            Backend::Local { app, .. } => {
                let app = app.clone();
                tokio::task::spawn_blocking(move || app.command(c)).await.map_err(|e| e.to_string())
            }
            Backend::Remote { base, token } => {
                let (base, token) = (base.clone(), token.clone());
                tokio::task::spawn_blocking(move || -> Result<Reply, String> {
                    let mut req = agent(Duration::from_secs(600)).post(format!("{base}/api/command"));
                    if let Some(t) = &token {
                        req = req.header("Authorization", format!("Bearer {t}"));
                    }
                    let mut res = req
                        .header("Content-Type", "application/json")
                        .send_json(&c)
                        .map_err(|e| format!("cannot reach ludwie at {base}: {e}"))?;
                    let body = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
                    serde_json::from_str(&body).map_err(|_| format!("ludwie at {base}: {body}"))
                })
                .await
                .map_err(|e| e.to_string())?
            }
        }
    }

    /// The page a phone plays along on, opened for the person (`phone::start_for_an_assistant`: the studio shows its QR
    /// code, and a ludwie others reach refuses), or closed with `stop` (none then).
    pub async fn phone(&self, stop: bool) -> Result<Option<ludwie_api::PhoneView>, String> {
        match self {
            Backend::Local { app, .. } if stop => {
                app.set_phone(None);
                Ok(None)
            }
            Backend::Local { app, .. } => crate::phone::start_for_an_assistant(app).await.map(Some),
            Backend::Remote { base, token } => {
                let (base, token) = (base.clone(), token.clone());
                tokio::task::spawn_blocking(move || -> Result<Option<ludwie_api::PhoneView>, String> {
                    let url = format!("{base}/api/phone?by=assistant");
                    let auth = token.as_ref().map(|t| format!("Bearer {t}"));
                    let a = agent(Duration::from_secs(30));
                    let sent = if stop {
                        let mut req = a.delete(&url);
                        if let Some(h) = &auth {
                            req = req.header("Authorization", h);
                        }
                        req.call()
                    } else {
                        let mut req = a.post(&url);
                        if let Some(h) = &auth {
                            req = req.header("Authorization", h);
                        }
                        req.send_empty()
                    };
                    let mut res = sent.map_err(|e| format!("cannot reach ludwie at {base}: {e}"))?;
                    let ok = res.status().is_success();
                    let body = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
                    match (ok, stop) {
                        (false, _) => Err(body),
                        (true, true) => Ok(None),
                        (true, false) => serde_json::from_str(&body).map(Some).map_err(|e| e.to_string()),
                    }
                })
                .await
                .map_err(|e| e.to_string())?
            }
        }
    }

    pub async fn state(&self) -> Result<State, String> {
        match self {
            Backend::Local { app, .. } => Ok(app.state()),
            Backend::Remote { base, token } => {
                let (base, token) = (base.clone(), token.clone());
                tokio::task::spawn_blocking(move || remote_json(&base, &token, "/api/state", Duration::from_secs(30)))
                    .await
                    .map_err(|e| e.to_string())?
            }
        }
    }

    /// where the ludwie these tools drive answers (empty for a session of their own without a web studio), whether it
    /// is their own session, and what it says of itself (`http::hello_of`)
    pub async fn hello(&self) -> Result<(String, bool, serde_json::Value), String> {
        match self {
            Backend::Local { app, base } => Ok((base.clone(), true, crate::http::hello_of(app))),
            Backend::Remote { base, token } => {
                let (at, token) = (base.clone(), token.clone());
                let hello = tokio::task::spawn_blocking(move || {
                    remote_json::<serde_json::Value>(&at, &token, "/api/hello", Duration::from_secs(5))
                })
                .await
                .map_err(|e| e.to_string())??;
                Ok((base.clone(), false, hello))
            }
        }
    }

    /// the state once its version is past `since`, or after `timeout` with whatever it is then
    pub async fn state_after(&self, since: u64, timeout: Duration) -> Result<State, String> {
        match self {
            Backend::Local { app, .. } => Ok(app.state_after(Some(since), timeout).await),
            Backend::Remote { base, token } => {
                let (base, token) = (base.clone(), token.clone());
                let path = format!("/api/state?since={since}&timeout={}", timeout.as_secs().max(1));
                tokio::task::spawn_blocking(move || {
                    remote_json(&base, &token, &path, timeout + Duration::from_secs(30))
                })
                .await
                .map_err(|e| e.to_string())?
            }
        }
    }

    /// the state once no job runs and the render is of the current song
    pub async fn settled(&self, timeout: Duration) -> Result<State, String> {
        match self {
            Backend::Local { app, .. } => Ok(app.settled(timeout).await),
            Backend::Remote { base, token } => {
                let (base, token) = (base.clone(), token.clone());
                let path = format!("/api/state?settled=1&timeout={}", timeout.as_secs());
                tokio::task::spawn_blocking(move || {
                    remote_json(&base, &token, &path, timeout + Duration::from_secs(30))
                })
                .await
                .map_err(|e| e.to_string())?
            }
        }
    }

    pub async fn script(&self) -> Result<String, String> {
        match self {
            Backend::Local { app, .. } => Ok(app.script()),
            Backend::Remote { base, token } => {
                let (base, token) = (base.clone(), token.clone());
                tokio::task::spawn_blocking(move || remote_get(&base, &token, "/api/script", Duration::from_secs(30)))
                    .await
                    .map_err(|e| e.to_string())?
            }
        }
    }

    /// what the free libraries offer for `q`, at most `limit`
    pub async fn search_library(&self, q: &str, limit: usize) -> Result<Vec<ludwie_api::LibraryHit>, String> {
        match self {
            Backend::Local { app, .. } => {
                let (app, q) = (app.clone(), q.to_string());
                tokio::task::spawn_blocking(move || app.search_library(&q, limit)).await.map_err(|e| e.to_string())?
            }
            Backend::Remote { base, token } => {
                let (base, token) = (base.clone(), token.clone());
                let path = format!("/api/library/search?limit={limit}&q={}", url_value(q));
                tokio::task::spawn_blocking(move || remote_json(&base, &token, &path, Duration::from_secs(60)))
                    .await
                    .map_err(|e| e.to_string())?
            }
        }
    }

    pub async fn sounds(&self) -> Result<SoundList, String> {
        match self {
            Backend::Local { app, .. } => Ok(app.sounds()),
            Backend::Remote { base, token } => {
                let (base, token) = (base.clone(), token.clone());
                tokio::task::spawn_blocking(move || remote_json(&base, &token, "/api/sounds", Duration::from_secs(30)))
                    .await
                    .map_err(|e| e.to_string())?
            }
        }
    }
}

fn yes() -> bool {
    true
}
fn four() -> usize {
    4
}
fn three() -> usize {
    3
}
fn six() -> usize {
    6
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FindGenreArgs {
    /// what the person asks for: a genre's name or another name for it, an era, a scene, an artist or a sound
    /// ("90s", "west coast", "cloud rap", "r&b", "dusty")
    pub query: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FindSoundArgs {
    /// what the person asks for: a sound's name or what it is ("warm pad", "punchy kick", "dusty piano", "808",
    /// "strings")
    pub query: String,
}

/// a sound as find_sound tells it: its name, what kind of sound it is (with the roles a synth preset is made for), and
/// what it is in a few words when ludwie says
fn sound_line(s: &SoundList, name: &str) -> String {
    let is = |list: &[String]| list.iter().any(|x| x == name);
    let kind = if is(&s.drums) {
        "drum voice"
    } else if is(&s.synths) {
        "synth preset"
    } else if is(&s.kit) {
        "drum of a kit"
    } else if is(&s.instruments) {
        "instrument"
    } else {
        "sound"
    };
    let roles = s.synth_roles.iter().find(|(p, _)| p == name).filter(|(_, r)| !r.is_empty());
    let roles = roles.map_or(String::new(), |(_, r)| format!(", for {}", r.join(", ")));
    match s.sound_about(name) {
        Some(about) => format!("{name} ({kind}{roles}): {about}"),
        None => format!("{name} ({kind}{roles})"),
    }
}

/// a genre as catalog and find_genre tell it: its name, family, other names, tempo range and sound
fn genre_line(g: &ludwie_api::GenreInfo) -> String {
    let family = if g.family.is_empty() { String::new() } else { format!("{}; ", g.family) };
    let aliases = if g.aliases.is_empty() { String::new() } else { format!("; also {}", g.aliases.join(", ")) };
    format!("{} ({family}{:.0}-{:.0} BPM{aliases}): {}", g.name, g.bpm.0, g.bpm.1, g.description)
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct NewSongArgs {
    /// the genre: house, deep_house, techno, trap, lofi, dnb, future_bass, synthwave, trip_hop, big_beat,
    /// electro_house, nu_disco, filter_house, dance_pop, neo_psychedelia, art_rock, idm, dub_techno, boom_bap,
    /// uk_drill, dubstep, uk_garage, jungle, afrobeats, amapiano, reggaeton, trance, neo_soul, hip_hop, alt_hip_hop,
    /// rnb, funk, tech_house, ambient, grime, phonk, reggae, g_funk, gangsta_rap, jazz_rap, chipmunk_soul, crunk,
    /// cloud_rap, emo_rap, rage, plugg, ny_drill, chicago_drill, rnb_90s, new_jack_swing, alt_rnb, big_room,
    /// progressive_house, slap_house, hardstyle, hard_techno, gabber, hyperpop, jersey_club, afro_house,
    /// melodic_techno, baile_funk, breakcore, alt_rock, pop_punk or nu_metal (catalog lists
    /// them with their tempo ranges, and any genres of the person's own; find_genre finds them by an era, a scene or a
    /// sound), or another name of one's ("90s hip hop" is boom_bap); or any number fused, such as trip_hop+idm or
    /// trip_hop+neo_soul+dub_techno+idm: the first leads (tempo, harmony, form, parts, mix), the last plays the drums, and every
    /// one after the first lends its sounds and styles
    pub genre: String,
    /// random seed: the same seed and genre give the same song
    #[serde(default)]
    pub seed: Option<u64>,
    /// tempo in BPM (default: picked from the genre's range)
    #[serde(default)]
    pub bpm: Option<f64>,
    /// e.g. "A minor", "F#m", "Eb major", "D dorian" (default: picked from the genre)
    #[serde(default)]
    pub key: Option<String>,
    /// build the song around a family of Apple Loops recorded together (GarageBand style), when installed
    #[serde(default)]
    pub loops: bool,
    /// build it on samples from free libraries (CC0, public domain, CC BY): a phrase the song takes its key, tempo and
    /// chords from, played up or down by whole semitones as a sampler would, a drum break, a texture (default: as the
    /// genre does; trip_hop, boom_bap, lofi, jungle, big_beat and filter_house are, the others when asked)
    #[serde(default)]
    pub sampled: Option<bool>,
    /// what to search the libraries for the phrase with, a kind of record rather than the genre itself ("70s soul",
    /// "bossa nova guitar", "film score"); implies sampled (default: the records the genre's producers dig for)
    #[serde(default)]
    pub sample_search: Option<String>,
    /// how layered the song is, from 0 to 1: 0 its genre's core, sparse; 0.5 the genre as written; 1 instruments
    /// doubled on instruments (an octave up or in unison), a counter-melody, an arpeggio over the hooks, a pad, a clap
    /// on the snare, a shaker and percussion, more of the samples a sampled genre colours its songs with, and the
    /// drums a break stands in for played over it (default: the genre's own, 0.5 for most)
    #[serde(default)]
    pub complexity: Option<f64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ScriptArgs {
    /// a ludwie script (see script_reference), e.g. `tempo(124); track("hats", s("[~ hh]*4").gain(0.7));`
    pub code: String,
    /// render and judge after the change (default true; set false to batch several edits quickly)
    #[serde(default = "yes")]
    pub listen: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListenArgs {
    /// also render every track on its own (for stems in the studio or the saved folder)
    #[serde(default)]
    pub stems: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct QuickFixArgs {
    /// the issue to fix, by the target the verdict's quick fix names (time:sample, level:pad-, band:presence-);
    /// none: all of them
    #[serde(default)]
    pub target: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MutateArgs {
    /// how many variations to try (1 to 32)
    #[serde(default = "four")]
    #[schemars(range(min = 1, max = 32))]
    pub count: usize,
    /// keep the best variation when it beats the current song (false: only report the scores)
    #[serde(default = "yes")]
    pub keep_best: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct HistoryArgs {
    /// how many changes, the latest first (1 to 200)
    #[serde(default = "twenty")]
    #[schemars(range(min = 1, max = 200))]
    pub limit: usize,
}

fn twenty() -> usize {
    20
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FeedbackArgs {
    /// what the person says about ludwie, in their words: what works, what does not, what they wish it did
    pub text: String,
    /// where to answer them, when they want an answer: the email address they gave
    #[serde(default)]
    pub contact: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GoBackArgs {
    /// the change to go back to before: its id, as history lists it (`12@4f2a9c81d0e3b7a6`)
    pub to: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct EvolveArgs {
    /// generations (1 to 20)
    #[serde(default = "three")]
    #[schemars(range(min = 1, max = 20))]
    pub generations: usize,
    /// children per generation (2 to 32)
    #[serde(default = "six")]
    #[schemars(range(min = 2, max = 32))]
    pub children: usize,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PathArgs {
    /// a path on the computer running ludwie
    pub path: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SaveArgs {
    /// folder to write into (default: the folder the song lives in under Music/ludwie, else
    /// Music/ludwie/<genre>-<title>-<seed>)
    #[serde(default)]
    pub path: Option<String>,
    /// also write each track on its own into stems/, for mixing the song in another studio (32-bit WAV, about 120 MB a
    /// track for a five-minute song, so a gigabyte or more for a whole song); off unless asked for
    #[serde(default)]
    pub stems: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ExportArgs {
    /// the formats to write, each format[:quality][@rate]: "mp3", "mp3:v0", "wav:16", "flac", "aac", "opus:96"; or
    /// "project", the song itself as a .ludwie project file
    pub formats: Vec<String>,
    /// folder to write into (default: the song's folder, Music/ludwie/<genre>-<title>-<seed>)
    #[serde(default)]
    pub path: Option<String>,
}

/// What stores ask about a release. Give only what the person told you; what is left out stays as it was.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
pub struct PublishArgs {
    /// the name the song comes out under
    #[serde(default)]
    pub artist: Option<String>,
    /// the title, when it is not the song's
    #[serde(default)]
    pub title: Option<String>,
    /// a version of the song, such as "Extended Mix" or "Radio Edit"
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub featuring: Option<Vec<String>>,
    /// the album or EP the song is on; without one it is a single
    #[serde(default)]
    pub album: Option<String>,
    /// the store genre ("Dance", "Electronic", "Hip-Hop/Rap") and subgenre
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub subgenre: Option<String>,
    /// the release date, YYYY-MM-DD
    #[serde(default)]
    pub date: Option<String>,
    /// the record label (the artist when there is none)
    #[serde(default)]
    pub label: Option<String>,
    /// the songwriters' full legal names
    #[serde(default)]
    pub writers: Option<Vec<String>>,
    #[serde(default)]
    pub producers: Option<Vec<String>>,
    /// who owns the recording and the composition, for the ℗ and © lines (the artist when empty)
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub isrc: Option<String>,
    #[serde(default)]
    pub upc: Option<String>,
    #[serde(default)]
    pub explicit: Option<bool>,
    /// how the song was made, in the person's own answer: written (they wrote it), assisted (you or ludwie's
    /// generator wrote some of it and they shaped it) or generated (you or the generator wrote it). Never choose it
    #[serde(default)]
    pub made: Option<String>,
    /// the artwork file the person gave: a square JPEG or PNG, 3000 × 3000
    #[serde(default)]
    pub artwork: Option<String>,
    /// write the release kit (without it, only check)
    #[serde(default)]
    pub write: bool,
    /// the kit's folder (default: release/ in the song's folder)
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SongLikeArgs {
    /// the genre for the sounds and production, one of those new_song takes (default: the open song's)
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub seed: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ChangeGenreArgs {
    /// the genre to play the song in, as new_song takes it (find_genre finds one by a name, an era or a sound), or
    /// any number fused: trip_hop+idm or trip_hop+neo_soul+idm, the first leading and the last playing the drums
    pub genre: String,
    /// another take of it in that genre (none: a new one each time)
    #[serde(default)]
    pub seed: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RemakeArgs {
    /// the audio file to learn from
    pub path: String,
    /// the genre for the sounds and production, one of those new_song takes, a fusion of any number too (default: the
    /// open song's)
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub seed: Option<u64>,
    /// the tempo (default: the recording's, or double or half it when that is nearer the genre's range, half only where
    /// it holds its chords two bars; another stretches it)
    #[serde(default)]
    pub bpm: Option<f64>,
    /// whether the song is built on the recording's sound (default); false: a new song on its skeleton only (its
    /// tempo, key, form and chords), none of its sound
    #[serde(default)]
    pub sampled: Option<bool>,
    /// false (default): a rework, which keeps the recording the song it is: all of it plays through, its voice and
    /// its chords as they are, without its drums and its bass, in its own sections and on its chords, with the
    /// genre's drums and bass under it. true: a flip, a new song of the genre on its hook and passage after passage of
    /// it without its drums, each section on as many of its bars on end as it has, its voice singing in them, its
    /// drums as the break and a flip of it in pieces from all over it
    #[serde(default)]
    pub flip: Option<bool>,
    /// true: a rebuild, the song itself with every part of it played on ludwie's sounds, so that each note can be
    /// changed: its drums struck as it strikes them, its bass and the rest as the notes the ears hear them play, in
    /// its own sections and on its chords, its voice kept on a track of its own and its melody written out (before
    /// sampled and flip)
    #[serde(default)]
    pub rebuild: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TakeArgs {
    /// the recording, made at the song's tempo and starting on the section's downbeat: an audio file (WAV, FLAC, MP3,
    /// ...), library:<id> from search_recordings, take:<name> (a recording the open
    /// song keeps: a take, a rework's vocals or original, a phrase sampled into it) or stems:<part> (a part of the
    /// recording ludwie heard last: vocals, drums, bass, other, or the recording itself)
    pub path: String,
    /// the section it starts with, by name (get_song lists them)
    pub from: String,
    /// the track's name: letters, digits, - and _ (default take1, take2, ...)
    #[serde(default)]
    pub name: Option<String>,
    /// vocal, lead, chords, keys, bass, drums or texture: how loud the mix makes it (default lead)
    #[serde(default)]
    pub role: Option<String>,
    /// only the span of the recording from `start` to `end` seconds in, chosen by hand: the take is cut to it (both, or
    /// neither: all of it)
    #[serde(default)]
    pub start: Option<f64>,
    #[serde(default)]
    pub end: Option<f64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SearchRecordingsArgs {
    /// what to look for, in a few words: "a soul singer", "jazz drum break", "rain on a window"
    pub query: String,
    /// how many at most (default 12)
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PiecesArgs {
    /// the recording: an audio file (WAV, FLAC, MP3, AAC, Ogg, AIFF), library:<id> from search_recordings, take:<name> (a recording the open
    /// song keeps: a take, a rework's vocals or original, a phrase sampled into it) or stems:<part> (a part of the
    /// recording ludwie heard last: vocals, drums, bass, other, or the recording itself)
    pub path: String,
    /// the take: 0 (the default) for the best phrases, any other number for another draw of them
    #[serde(default)]
    pub seed: Option<u64>,
    /// how many pieces, 1 to 4 (default 2)
    #[serde(default)]
    pub count: Option<u32>,
    /// the bars each piece takes, 1 to 8: a phrase that fits in them, one longer parted at a rest (default: the fewest
    /// of 1, 2, 4 or 8 its phrase fits in)
    #[serde(default)]
    pub bars: Option<u32>,
    /// what the ears listen for (default "a person singing")
    #[serde(default)]
    pub find: Option<String>,
    /// the kinds of piece to offer: phrase, hook (a loop of its hook), passage (a loop of another passage), break (its
    /// drums), bass (its bass line); default every kind it holds
    #[serde(default)]
    pub kinds: Vec<String>,
    /// the span to offer pieces of, chosen by hand: from `start` to `end` seconds into the recording (both, or
    /// neither: the best of all of it). Each kind it holds there is offered once, cut there: its voice as a phrase, a
    /// loop of its instruments (a hook where the recording's hooks are, another passage elsewhere), its drums, its bass
    /// line and its hardest hit
    #[serde(default)]
    pub start: Option<f64>,
    #[serde(default)]
    pub end: Option<f64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RedrawArgs {
    /// the take to draw (default the one after the last)
    #[serde(default)]
    pub seed: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct KeepPieceArg {
    /// the piece, by the number sample_pieces gave it
    pub id: u32,
    /// kept with its treatment rather than as it was cut (default false)
    #[serde(default)]
    pub treated: bool,
    /// cut at its onsets onto pads, each hit that sounds alike on one, as drum lanes playing it as it was, rather than
    /// kept whole (default false)
    #[serde(default)]
    pub chopped: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct KeepArgs {
    /// the pieces to keep
    pub keep: Vec<KeepPieceArg>,
    /// the sections to put them in, by name or kind (those that suit each by default)
    #[serde(default)]
    pub sections: Vec<String>,
    /// how often each comes round in its sections: "once" (from the start of each), "2", "4", "8" or "16" (once
    /// every so many bars, silent between) or "through" (all through each); by default as the song's genre and what
    /// its sections play suit
    #[serde(default)]
    pub every: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct HarmonizeArgs {
    /// the part whose melody to harmonize, by name (get_song lists the parts): a lead, or a melody played or sung in
    /// and turned into notes
    pub part: String,
    /// block (the default): a chord under each of its notes, the melody on top; a chord part's rhythm: sustain (a pad
    /// held under it), half, stabs, offbeat, pump, syncopated, charleston; or a genre's comping idiom: skank, gospel,
    /// house_piano, scratch, strum, legato ...
    #[serde(default)]
    pub style: Option<String>,
    /// the sound: a synth preset or an installed instrument (default the melody's own for block, the genre's draw
    /// for the rest)
    #[serde(default)]
    pub sound: Option<String>,
    /// the new part's name (default <part>_chords)
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SwapArgs {
    /// the part or drum lane whose sound to swap, by name (get_song lists the tracks); none swaps the whole song
    #[serde(default)]
    pub track: Option<String>,
    /// the sound to swap to: one the reply lists, or any synth preset, installed instrument (pack:instrument) or drum
    /// sound (bd:2, tr909:bd); with only "drums", a kit. Default: the next that fits and no other part plays
    #[serde(default)]
    pub to: Option<String>,
    /// with no track: "drums" swaps only the drums onto another kit, "parts" only the parts' sounds
    #[serde(default)]
    pub only: Option<String>,
    /// render and judge after the change (default true; set false to swap several before listening)
    #[serde(default = "yes")]
    pub listen: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SetLayersArgs {
    /// the track several sounds play: a part or a drum lane by name (get_song lists the tracks), or a pattern track's
    /// sound by its label (beat.kick)
    pub track: String,
    /// its layers, 1 to 8, each playing the track's notes; the first is the one it plays on its own
    pub layers: Vec<LayerArg>,
    /// render and judge after the change (default true)
    #[serde(default = "yes")]
    pub listen: bool,
}

/// one of a rack's sounds
#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct LayerArg {
    /// what plays the notes: a synth preset (sub_bass, reese, supersaw, saw_lead ...), a drum sound (bd:2), an
    /// installed instrument (pack:instrument) or a file
    pub sound: String,
    /// a drum kit or sample pack to find `sound` in, as drum sounds take one (tr909)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank: Option<String>,
    /// the frequencies it keeps, [low, high] in Hz, 0 for no edge on that side: [0, 100] a sub, [100, 1000] a mid,
    /// [1000, 0] a top; bands that meet at an edge add up to the whole
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band: Option<[f32; 2]>,
    /// how loud against the other layers, in dB: each is first made as loud as the rest over its band
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<f32>,
    /// -1 left to 1 right
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pan: Option<f32>,
    /// semitones from the track's notes (12: an octave up)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transpose: Option<i32>,
    /// how far it ducks under the kick, 0 to 1, on its own: a sub that ducks under a top that holds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duck: Option<f32>,
    /// its own effects after its band, each {"fx": "saturate", ...} as set_fx takes them: a tremolo or a gate here
    /// pulses only this band
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GenerateArgs {
    /// what to write: drums, percussion, bass, chords, keys, pad, strings, lead or arp
    pub what: String,
    /// the genre whose way of playing it to write it in (find_genre names them); the song's own when left out
    #[serde(default)]
    pub genre: Option<String>,
    /// a part of the song to write again in that genre's way, in place of what it plays (its name, mix and sections
    /// stay); left out, a new track
    #[serde(default)]
    pub replace: Option<String>,
    /// the new track's name (default <genre>_<what>, or <what> in the song's own genre)
    #[serde(default)]
    pub name: Option<String>,
    /// render and judge after the change (default true)
    #[serde(default = "yes")]
    pub listen: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct VaryArgs {
    /// the part or drum lane to vary
    pub track: String,
    /// another take (a part's seed anew; a lane's patterns written again as the genre it was written as plays the
    /// lane) instead of a variation of the take it plays
    #[serde(default)]
    pub take: bool,
    /// render and judge after the change (default true)
    #[serde(default = "yes")]
    pub listen: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TrimArgs {
    /// the take, by its track's name (get_song lists the tracks)
    pub track: String,
    /// where the take now begins, in seconds into its recording in the recording's own time, which a take stretched to
    /// the song's tempo plays faster or slower than (default 0)
    #[serde(default)]
    pub start: f64,
    /// where it now ends, in seconds into the same recording (default its end)
    #[serde(default)]
    pub end: Option<f64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SampleArgs {
    /// the recording to sample: an audio file (WAV, FLAC, MP3, AAC, Ogg, AIFF), library:<id> from search_recordings, take:<name> (a recording the open
    /// song keeps: a take, a rework's vocals or original, a phrase sampled into it) or stems:<part> (a part of the
    /// recording ludwie heard last: vocals, drums, bass, other, or the recording itself)
    pub path: String,
    /// how many phrases, 1 to 4 (default 2)
    #[serde(default)]
    pub count: Option<u32>,
    /// how long each phrase is, in bars: 1, 2, 4 or 8 (default: the fewest that hold it sung whole); a passage 4, 8 or
    /// 16 (default 8 where a section has room, else 4), a phrase to chop 1, 2 or 4 (default 2)
    #[serde(default)]
    pub bars: Option<u32>,
    /// what to listen for (default "a person singing"; "a rap verse", "a choir" ...)
    #[serde(default)]
    pub find: Option<String>,
    /// the sections to put the phrases in, by name or kind (default: those that suit each phrase)
    #[serde(default)]
    pub sections: Vec<String>,
    /// how it goes in: "phrases" (default), "vocals" (its whole voice through the song, the song's sections following
    /// the recording's), "passage" (a verse or chorus of it), "chops" (its voice chopped into an instrument) or "stabs"
    /// (a syllable struck as a drum)
    #[serde(default)]
    pub how: Option<String>,
    /// how often each phrase comes round in its sections, as for keep_pieces: "once", "2", "4", "8", "16" or
    /// "through" (as the song suits by default)
    #[serde(default)]
    pub every: Option<String>,
    /// the kinds of piece to sample instead of only its voice: phrase, hook (a loop of its hook), passage (a loop of
    /// another passage), break (its drums), bass (its bass line), stab (a hit of its chords); `count` phrases and the
    /// best piece of each other kind, each kept as its kind plays, or chopped onto pads with how "chops"
    #[serde(default)]
    pub kinds: Vec<String>,
    /// the span of the recording to sample, chosen by hand: from `start` to `end` seconds into it (both, or neither:
    /// ludwie chooses). What is sampled is cut there and nowhere else, on the recording's own bar lines: a phrase in
    /// the bars the span falls in, silent outside it; a passage, a loop or a break in the whole bars nearest it; a stab
    /// the sharpest hit in it, or all of it when it is half a second or shorter. For when the person heard the part they
    /// want: analyze lists the recording's bars and sections, with where each starts
    #[serde(default)]
    pub start: Option<f64>,
    #[serde(default)]
    pub end: Option<f64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AssessVoiceArgs {
    /// a take of the song, by name (get_song lists the tracks; takes are kind "take")
    #[serde(default)]
    pub take: Option<String>,
    /// or an audio file of someone singing (WAV, FLAC, MP3, AAC, Ogg, AIFF)
    #[serde(default)]
    pub path: Option<String>,
    /// the key a file is sung in ("A minor"), which settles doubtful notes (a take is heard in the song's)
    #[serde(default)]
    pub key: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TuneArgs {
    /// the track to tune: a take, a sampled vocal, any track of one voice
    pub track: String,
    /// how much of the way to the notes, 0 to 1 (default 1)
    #[serde(default)]
    pub strength: Option<f32>,
    /// how fast a note is brought onto its pitch after it starts, ms: 40 is natural (the default), 10 tight, 0 the
    /// hard-tuned sound
    #[serde(default)]
    pub speed_ms: Option<f32>,
    /// the cents of the singer's own wandering around a note that stay, as expression (default 10; 0 for hard tuning)
    #[serde(default)]
    pub humanize: Option<f32>,
    /// how much of the vibrato stays, 0 to 1 (default 1; 0 for hard tuning)
    #[serde(default)]
    pub vibrato: Option<f32>,
    /// what the notes are read against: chords (the song's key and the chord under each note, the default), key,
    /// chromatic, or the notes to go to ("C D E G A")
    #[serde(default)]
    pub scale: Option<String>,
    /// take the tuner out
    #[serde(default)]
    pub off: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GrooveArgs {
    /// a recording with drums in it (a loop, a song, a break): WAV, FLAC, MP3, AAC, Ogg, AIFF
    pub path: String,
    /// what to call the groove in the song (default: the file's name)
    #[serde(default)]
    pub name: Option<String>,
    /// the drum lanes to put in it (default: all of them)
    #[serde(default)]
    pub lanes: Vec<String>,
    /// its tempo, when known (default: an Apple Loop's, or one written in the file's name such as "92bpm", or else
    /// heard; a loop's tempo heard can come out twice or half what it is)
    #[serde(default)]
    pub bpm: Option<f64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PitchCheckArgs {
    /// the lowest and highest notes played, MIDI (default 57 and 69, A3 to A4); the person sings them in whatever
    /// octave suits them, so the default suits most voices
    #[serde(default)]
    pub low: Option<i32>,
    #[serde(default)]
    pub high: Option<i32>,
    /// what to tell the person, shown in the window ("so that I know how to tune your takes")
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct WaitCheckArgs {
    /// the pitch check's id, as request_pitch_check gave it
    pub id: u64,
    /// how long to wait at most before saying the person is still at it, seconds (default 50)
    #[serde(default)]
    pub seconds: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PhoneArgs {
    /// close the phone page instead
    #[serde(default)]
    pub stop: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlayArgs {
    /// the section to play from, by its name ("drop 1"); none: from bar `bar`, else from the start
    #[serde(default)]
    pub section: Option<String>,
    /// the bar to play from, counted from 1
    #[serde(default)]
    pub bar: Option<f64>,
    /// stop playing instead
    #[serde(default)]
    pub stop: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RequestTakeArgs {
    /// the section the take starts with, by name (get_song lists them)
    pub from: String,
    /// vocal, lead, chords, keys, bass, drums or texture for a recording (how loud the mix makes it); keys, lead,
    /// chords, pad, arp or bass for a part played on a MIDI keyboard
    #[serde(default)]
    pub role: Option<String>,
    /// the track's name: letters, digits, - and _ (default take1, take2 ... or played)
    #[serde(default)]
    pub name: Option<String>,
    /// what to record, in a few words the Record window shows the person ("the chorus melody, sung softly")
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GuideArgs {
    /// what to read: songs, remix or setup (a skill), or script, verdict, genres or tools (the songs skill's
    /// references); none: the list of them
    #[serde(default)]
    pub topic: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct WaitMessageArgs {
    /// the id of the last message you saw (from the last wait_for_message or send_message): what the person writes
    /// after it comes back; none: what they write from now on
    #[serde(default)]
    pub after: Option<u64>,
    /// how long to wait at most, in seconds (default 50, at most 300)
    #[serde(default)]
    pub seconds: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SendMessageArgs {
    /// what to say to the person, in a few sentences
    pub text: String,
    /// the id of the message of theirs it answers
    #[serde(default)]
    pub reply_to: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct WaitTakeArgs {
    /// the request's id, as request_take gave it
    pub id: u64,
    /// how long to wait at most, in seconds (default 50, at most 300)
    #[serde(default)]
    pub seconds: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct NoteArg {
    /// where it starts, in beats from the section's start
    pub t: f64,
    /// how long it lasts, in beats
    pub d: f64,
    /// its MIDI pitch: 60 is middle C, 69 the A above it
    pub p: i32,
    /// how hard it is played, 0..1 (default 0.8)
    #[serde(default)]
    pub v: Option<f32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct NotesArgs {
    /// the section the notes start with, by name (get_song lists them)
    pub from: String,
    /// the notes, several at once for a chord
    pub notes: Vec<NoteArg>,
    /// what plays them, one new part each: synth presets or installed instruments (catalog lists them)
    pub sounds: Vec<String>,
    /// the first part's name: letters, digits, - and _ (default played)
    #[serde(default)]
    pub name: Option<String>,
    /// lead (default), keys, chords, pad, arp or bass
    #[serde(default)]
    pub role: Option<String>,
    /// what the notes become: line (as they are, the default), harmony (a third above), octaves (doubled below),
    /// chords (a triad under each note), bass (down in a bass's register), arp (each note broken into a rising
    /// arpeggio) or pad (a chord held through each bar the line sounds in)
    #[serde(default)]
    pub style: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TranscribeArgs {
    /// the take's name (get_song lists its tracks; a take's kind is "take")
    pub take: String,
    /// what plays the melody, one new part each: synth presets or installed instruments (catalog lists them)
    pub sounds: Vec<String>,
    /// the first part's name: letters, digits, - and _ (default melody; the next ones melody2, melody3 ...)
    #[serde(default)]
    pub name: Option<String>,
    /// lead (default), keys, chords, pad, arp or bass
    #[serde(default)]
    pub role: Option<String>,
    /// keep notes outside the song's key where they were sung (default: each goes to the key's nearest tone)
    #[serde(default)]
    pub chromatic: bool,
    /// let the take go on playing beside the new parts (default: it is muted)
    #[serde(default)]
    pub keep_take: bool,
    /// what the melody becomes: line (as sung, the default), harmony, octaves, chords, bass, arp or pad (as add_notes)
    #[serde(default)]
    pub style: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DrumsArgs {
    /// a take of the song with a beat in it, played or beatboxed (get_song lists its tracks; a take's kind is "take")
    #[serde(default)]
    pub take: Option<String>,
    /// or a recording with a beat in it (a drum loop, a break): WAV, FLAC, MP3, AAC, Ogg, AIFF
    #[serde(default)]
    pub path: Option<String>,
    /// the pattern's length in bars: 1, 2 or 4 (default: the recording's, up to 4)
    #[serde(default)]
    pub bars: Option<u32>,
    /// the lanes' variant to write (default main)
    #[serde(default)]
    pub variant: Option<String>,
    /// a recording's tempo, when known (default: one in its file name, such as "92bpm", or heard); a take's is the
    /// song's
    #[serde(default)]
    pub bpm: Option<f64>,
    /// let the take go on playing beside the drums (default: it is muted)
    #[serde(default)]
    pub keep_take: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CommandArgs {
    /// one command object, e.g. {"cmd": "add_section", "after": 2, "kind": "break", "bars": 8}
    pub command: serde_json::Value,
    /// render and judge after it (default true)
    #[serde(default = "yes")]
    pub listen: bool,
    /// only say what the command named in `command` takes, and send nothing (default false)
    #[serde(default)]
    pub explain: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ExamplesArgs {
    /// one example's name or title, to say how it is made and give its script; none: the list of them all
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct OpenExampleArgs {
    /// the example's name or title, as examples lists it ("midnight_overdrive", "Midnight Overdrive")
    pub name: String,
}

/// the example song asked for, or what there is to ask for
fn example(asked: &str) -> Result<&'static ludwie_api::examples::Example, String> {
    ludwie_api::examples::get(asked).ok_or_else(|| {
        let names: Vec<&str> = ludwie_api::examples::ALL.iter().map(|e| e.name).collect();
        format!("no example \"{asked}\": the examples are {}", names.join(", "))
    })
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ArrangeArgs {
    /// what the person asks of the song, in their words: "make the drop longer", "the hats quieter in the intro", "add a
    /// break before the last drop"
    pub brief: String,
    /// another of the readings an earlier call listed, by its number (default: the first, the surest)
    #[serde(default)]
    pub pick: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MakeSongArgs {
    /// what the person asked for, in their words: "a chill lo-fi beat around 80 bpm in D minor, minimal", "dark
    /// techno at 130", "trip hop with idm drums, lush"
    pub brief: String,
    /// random seed: the same brief and seed give the same song (default: a new one)
    pub seed: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PacksArgs {
    /// the packs to install, by the names `catalog` gives them; none: the default packs that are missing
    #[serde(default)]
    pub names: Vec<String>,
}

/// How long a tool waits for its work before it answers that the work goes on: an assistant's link gives up on a call
/// after a minute or so (the desktop app's after about 80 s), and remaking or sampling a long recording, or rendering a
/// long song, can take longer.
const CALL: Duration = Duration::from_secs(45);

/// A tool's work that went on past its call (`Studio::bounded`): what it is, since when, and the task doing it.
struct Pending {
    what: String,
    since: Instant,
    task: tokio::task::JoinHandle<Result<String, String>>,
}

#[derive(Clone)]
pub struct Studio {
    b: Backend,
    /// the tools' work that went on past their calls, in the order they were called, each one's answer for `status`
    /// to give
    pending: Arc<Mutex<Vec<Pending>>>,
}

/// a command's work in words, as its tool is called: `remake`, `sample_song`
fn doing(c: &Command) -> String {
    let name = serde_json::to_value(c).ok().and_then(|v| v.get("cmd").and_then(|n| n.as_str()).map(String::from));
    name.map_or_else(|| "the change".into(), |n| format!("`{n}`"))
}

/// what the assistant's client calls itself, as it said when it connected: its title, else its name
fn client_name(peer: &rmcp::Peer<rmcp::RoleServer>) -> String {
    let info = peer.peer_info();
    let named = info.as_ref().map(|i| i.client_info.title.clone().unwrap_or_else(|| i.client_info.name.clone()));
    named.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "an assistant".into())
}

/// a message of the chat as a line of a tool's answer: its id, who said it and what
fn said(m: &ChatMessage) -> String {
    let who = m.from.as_deref().unwrap_or("the person");
    let to = m.reply_to.map(|r| format!(", answering {r}")).unwrap_or_default();
    format!("{} ({who}{to}): {}\n", m.id, m.text)
}

fn new_lines(before: &[String], after: &[String]) -> Vec<String> {
    let start = match before.last() {
        Some(last) => after.iter().rposition(|l| l == last).map_or(0, |i| i + 1),
        None => 0,
    };
    after[start.min(after.len())..].to_vec()
}

impl Studio {
    pub fn new(b: Backend) -> Self {
        Studio { b, pending: Default::default() }
    }

    /// `work`, a tool's (`what`, in words), waited for up to `CALL`: its answer, or, when it goes on longer, an answer
    /// that says so. It goes on all the same, and `status` says how it goes and gives its answer once it has one.
    async fn bounded<F>(&self, what: String, work: F) -> Result<String, String>
    where
        F: std::future::Future<Output = Result<String, String>> + Send + 'static,
    {
        self.bounded_for(CALL, what, work).await
    }

    async fn bounded_for<F>(&self, limit: Duration, what: String, work: F) -> Result<String, String>
    where
        F: std::future::Future<Output = Result<String, String>> + Send + 'static,
    {
        let since = Instant::now();
        let mut task = tokio::spawn(work);
        match tokio::time::timeout(limit, &mut task).await {
            Ok(done) => done.map_err(|e| format!("{what} failed: {e}"))?,
            Err(_) => {
                let said = format!(
                    "{what} is still going after {} s, as it can on a long recording or a long song. Call status in a \
                     minute to see how it goes: its answer comes there once it is done. The person sees it in the \
                     studio meanwhile.",
                    limit.as_secs()
                );
                self.pending.lock().unwrap_or_else(|e| e.into_inner()).push(Pending { what, since, task });
                Ok(said)
            }
        }
    }

    /// what `status` says of the tools' work that went on past their calls, in the order they were called: the answer
    /// of each that has one (once), then how long each of the others has gone on. Those done are taken out of the list,
    /// and the others left in it, under one hold of it, so that work that outlasts its call meanwhile is kept too.
    async fn pending_said(&self) -> Option<String> {
        let (done, going) = {
            let mut list = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            if list.is_empty() {
                return None;
            }
            let (done, going): (Vec<Pending>, Vec<Pending>) =
                std::mem::take(&mut *list).into_iter().partition(|p| p.task.is_finished());
            let said: String = going
                .iter()
                .map(|p| format!("{} is still going ({} s so far)\n", p.what, p.since.elapsed().as_secs()))
                .collect();
            *list = going;
            (done, said)
        };
        let mut out = String::new();
        for p in done {
            let answer = match p.task.await {
                Ok(Ok(answer)) => answer,
                Ok(Err(why)) => format!("it failed: {why}"),
                Err(e) => format!("it failed: {e}"),
            };
            out.push_str(&format!("{} is done:\n{answer}\n\n", p.what));
        }
        out.push_str(&going);
        Some(out)
    }

    fn describe(&self, st: &State) -> String {
        let Some(song) = &st.song else { return "No song is open yet: start one with new_song.".into() };
        let mut out = views::summary(song, st.verdict.as_ref(), st.render.as_ref());
        if let Some(r) = &st.render {
            out.push_str(&format!(
                "audio: {}{} (the studio at {} plays it)\n",
                self.b.base_url(),
                r.url.replace(".mp3", ".wav"),
                self.b.base_url()
            ));
        }
        if let Some(b) = &st.busy {
            out.push_str(&format!(
                "still busy: {b}{}\n",
                st.progress.map(|p| format!(" ({:.0} %)", p * 100.0)).unwrap_or_default()
            ));
        }
        out
    }

    async fn heard(&self, stems: bool) -> Result<State, String> {
        let r = self.b.command(Command::Render { stems }).await?;
        if !r.ok {
            return Err(r.message);
        }
        self.b.settled(Duration::from_secs(240)).await
    }

    /// Reading `pick` (from 1; the first, the surest, by default) of what the palette read in `brief` (`answer`),
    /// made as one change named for the brief (with `listen`, rendered and judged), with what it read and the other
    /// readings numbered.
    async fn arranged(
        &self,
        brief: &str,
        answer: ludwie_intent::Answer,
        pick: Option<usize>,
        listen: bool,
    ) -> Result<String, String> {
        let proposed = answer.proposed;
        if proposed.is_empty() {
            let why = if answer.reading {
                "the small model on this computer is still reading it: call arrange again in a moment"
            } else {
                "ludwie reads no change to the song in it: say it as commands (command, run_script) instead"
            };
            return Err(format!("\"{brief}\": {why}"));
        }
        let n = pick.unwrap_or(1);
        let Some(chosen) = n.checked_sub(1).and_then(|i| proposed.get(i)) else {
            return Err(format!("there are {} readings of \"{brief}\"; pick one from 1 to {0}", proposed.len()));
        };
        let others: Vec<String> = proposed
            .iter()
            .enumerate()
            .filter(|(k, _)| k + 1 != n)
            .map(|(k, p)| {
                let detail = if p.detail.is_empty() { String::new() } else { format!(" ({})", p.detail) };
                format!("{}. {}{detail}", k + 1, p.said)
            })
            .collect();
        let said = format!("read as: {} ({:.0}% sure)", chosen.said, chosen.score * 100.0);
        // as the palette makes a reading: its edits as one change, which undo takes back whole and calls by the brief;
        // undo, redo and going back as they are, each a step of its own, which `together` does not take
        let commands = chosen.commands.clone();
        let done = if !commands.is_empty() && commands.iter().all(Command::is_edit) {
            self.edit(Command::Together { said: brief.to_string(), commands }, listen).await?
        } else {
            let last = commands.len().saturating_sub(1);
            let mut steps = Vec::new();
            for (i, c) in commands.into_iter().enumerate() {
                steps.push(self.edit(c, listen && i == last).await?);
            }
            steps.join("\n")
        };
        let mut out = format!("{said}\n{done}");
        if !others.is_empty() {
            out.push_str(&format!("\n\nother readings (undo, then arrange with `pick`):\n{}", others.join("\n")));
        }
        Ok(out)
    }

    /// a command, and with `listen` the song rendered and judged after it, within a call (`bounded`)
    async fn edit(&self, c: Command, listen: bool) -> Result<String, String> {
        let me = self.clone();
        self.bounded(doing(&c), async move { me.edit_now(c, listen).await }).await
    }

    async fn edit_now(&self, c: Command, listen: bool) -> Result<String, String> {
        let r = self.b.command(c).await?;
        if !r.ok {
            return Err(r.message);
        }
        if !listen {
            return Ok(r.message);
        }
        let st = self.heard(false).await?;
        Ok(format!("{}\n\n{}", r.message, self.describe(&st)))
    }

    /// pieces offered, with where to hear each, as the ludwie serving them names its files, within a call (`bounded`)
    async fn pieces(&self, c: Command) -> Result<String, String> {
        let me = self.clone();
        self.bounded(doing(&c), async move { me.pieces_now(c).await }).await
    }

    async fn pieces_now(&self, c: Command) -> Result<String, String> {
        let r = self.b.command(c).await?;
        if !r.ok {
            return Err(r.message);
        }
        let st = self.b.state().await?;
        let base = self.b.base_url().trim_end_matches('/').to_string();
        let files: Vec<String> = st
            .pieces
            .map(|p| {
                p.pieces
                    .iter()
                    .map(|x| format!("{}: {base}{} (as cut), {base}{} (treated)", x.id, x.raw, x.treated))
                    .collect()
            })
            .unwrap_or_default();
        Ok(format!("{}\nto hear:\n{}", r.message, files.join("\n")))
    }

    /// a job, followed for up to `timeout` seconds, within a call (`bounded`)
    async fn job(&self, c: Command, timeout: u64) -> Result<String, String> {
        let me = self.clone();
        self.bounded(doing(&c), async move { me.job_now(c, timeout).await }).await
    }

    /// the release kit made and checked (`publish`)
    async fn publish_now(&self, a: PublishArgs) -> Result<String, String> {
        let st = self.b.state().await?;
        let mut d = st.release.map(|r| r.details).ok_or("no song to release: make one first")?;
        let set = |field: &mut String, v: Option<String>| {
            if let Some(v) = v {
                *field = v;
            }
        };
        set(&mut d.artist, a.artist);
        set(&mut d.title, a.title);
        set(&mut d.version, a.version);
        set(&mut d.album, a.album);
        set(&mut d.genre, a.genre);
        set(&mut d.subgenre, a.subgenre);
        set(&mut d.date, a.date);
        set(&mut d.label, a.label);
        set(&mut d.owner, a.owner);
        set(&mut d.isrc, a.isrc);
        set(&mut d.upc, a.upc);
        for (list, given) in
            [(&mut d.featuring, a.featuring), (&mut d.writers, a.writers), (&mut d.producers, a.producers)]
        {
            if let Some(g) = given {
                *list = g;
            }
        }
        if let Some(e) = a.explicit {
            d.explicit = e;
        }
        if a.made.is_some() {
            d.made = a.made;
        }
        let r = self.b.command(Command::SetRelease { details: Box::new(d), artwork: a.artwork }).await?;
        if !r.ok {
            return Err(r.message);
        }
        let st = match st.render.as_ref().is_some_and(|r| r.version >= st.song_version) {
            true => self.b.state().await?,
            false => self.heard(false).await?,
        };
        let release = st.release.ok_or("no song to release")?;
        let problems = release.checks.iter().filter(|c| c.level == "problem").count();
        let mut text = match (release.checked, problems) {
            (0, _) => "not checked yet: the song has no render".to_string(),
            (_, 0) => "ready for a distributor".to_string(),
            (_, n) => format!("{n} problem(s), marked --, to fix before a distributor takes it"),
        };
        if !release.checks.is_empty() {
            text = format!("{text}\n{}", crate::app::report_lines(&release.checks));
        }
        if a.write {
            let r = self.b.command(Command::WriteKit { path: a.path }).await?;
            text = format!("{text}\n\n{}", r.message);
            if !r.ok {
                return Err(text);
            }
        }
        Ok(text)
    }

    async fn job_now(&self, c: Command, timeout: u64) -> Result<String, String> {
        let before = self.b.state().await?.log;
        let r = self.b.command(c).await?;
        if !r.ok {
            return Err(r.message);
        }
        let st = self.b.settled(Duration::from_secs(timeout)).await?;
        let lines = new_lines(&before, &st.log);
        let mut out = lines.join("\n");
        if st.busy.is_some() {
            out.push_str("\n\nThe job is still running: call status to follow it, or stop to end it.");
        } else {
            out.push_str("\n\n");
            out.push_str(&self.describe(&st));
        }
        Ok(out)
    }

    /// A command that makes or opens a song, and the song rendered and judged after it, answered with the song in plain
    /// words before what the tool says first (`about`) and the rest: all of it within a call (`bounded`), so that the
    /// answer `status` gives once work past the call is done is in plain words as well, and an answer that says the
    /// work goes on is never put in the words of the song open before it.
    async fn made(&self, c: Command, about: Option<String>) -> Result<String, String> {
        self.made_within(CALL, c, about, true).await
    }

    async fn made_within(
        &self,
        limit: Duration,
        c: Command,
        about: Option<String>,
        listen: bool,
    ) -> Result<String, String> {
        let me = self.clone();
        self.bounded_for(limit, doing(&c), async move {
            let out = me.edit_now(c, listen).await?;
            let out = match about {
                Some(about) => format!("{about}\n\n{out}"),
                None => out,
            };
            Ok(me.in_words(&out).await)
        })
        .await
    }

    /// an answer with the song in plain words before it, for the person, when one is open
    async fn in_words(&self, out: &str) -> String {
        match self.b.state().await {
            Ok(st) if st.song.is_some() => {
                let words = st.song.as_ref().map(|s| views::in_words(s, st.verdict.as_ref())).unwrap_or_default();
                format!("in plain words, for the person: {words}\n\n{out}")
            }
            _ => out.to_string(),
        }
    }
}

#[tool_router]
impl Studio {
    #[tool(
        description = "Start a new song: ludwie composes it in a genre the way a producer would (drums, bass, chords, pad, lead, arrangement with builds and drops, mix and master), renders it with real synthesized or recorded sounds, and judges it. Returns the song and the critic's verdict."
    )]
    async fn new_song(&self, Parameters(a): Parameters<NewSongArgs>) -> Result<String, String> {
        let song = Command::NewSong {
            genre: a.genre,
            seed: a.seed,
            bpm: a.bpm,
            key: a.key,
            loops: a.loops,
            sampled: a.sampled,
            sample_search: a.sample_search,
            complexity: a.complexity,
        };
        self.made(song, None).await
    }

    #[tool(
        description = "Change the song as the person asked in their own words, as the studio's palette (Cmd+K) reads them: \"make the drop longer\", \"the hats quieter in the intro\", \"add a break before the last drop\". ludwie reads the words into its own changes (by its rules, and its small model where they read nothing), makes the surest reading as one change that undo takes back whole, renders and judges it, and answers with what it read, what it did and the other readings, numbered: to make another instead, undo, then call arrange again with the same brief and `pick`. A brief it reads no change in is answered so; say it as commands or a script then."
    )]
    async fn arrange(&self, Parameters(a): Parameters<ArrangeArgs>) -> Result<String, String> {
        let st = self.b.state().await?;
        if st.song.is_none() {
            return Err("no song yet: start one with new_song or make_song".into());
        }
        // the palette's reading, with the model that finds by meaning fetched once, as the palette fetches it
        ludwie_session::meaning::fetch_in_background();
        let answer = ludwie_session::host::Host::find(&a.brief, 12, &st);
        self.arranged(&a.brief, answer, a.pick, true).await
    }

    #[tool(
        description = "Make a song from what the person asked for in their own words: \"a chill lo-fi beat around 80 bpm in D minor, minimal\", \"dark techno at 130\", \"trip hop with idm drums, lush\". ludwie reads the genre from it (genres named together are a fusion, \"trip hop with neo soul and idm\" trip_hop+neo_soul+idm: the first leads, the last plays the drums and the ones between lend their sounds; one named none gets the genre nearest what it describes), a tempo, a key, how full or sparse it is and whether it is built on samples, makes the song, renders and judges it, and answers with what it read, the song in plain words to pass on to the person, and the song as get_song gives it. Say what it read, so the person can correct it; new_song takes each of these exactly."
    )]
    async fn make_song(&self, Parameters(a): Parameters<MakeSongArgs>) -> Result<String, String> {
        let st = self.b.state().await?;
        let b = brief::read(&a.brief, &st.genres)?;
        let song = Command::NewSong {
            genre: b.genre,
            seed: a.seed,
            bpm: b.bpm,
            key: b.key,
            loops: false,
            sampled: b.sampled,
            sample_search: None,
            complexity: b.complexity,
        };
        self.made(song, Some(format!("read from the brief: {}", b.read.join("; ")))).await
    }

    #[tool(
        description = "The song that is open: first in plain words, to pass on to the person (what it is, how it goes, what plays, what the critic would fix first), then its tempo, key, progressions, the sections with the tracks playing in each, every track's sound and mix, the latest verdict, and the whole song as a ludwie script (running that script on the song changes nothing; edit a copy of it to change the song).",
        annotations(read_only_hint = true)
    )]
    async fn get_song(&self) -> Result<String, String> {
        let st = self.b.state().await?;
        let script = self.b.script().await?;
        let words = st.song.as_ref().map(|s| views::in_words(s, st.verdict.as_ref()));
        let words = words.map(|w| format!("in plain words, for the person: {w}\n\n")).unwrap_or_default();
        Ok(format!("{words}{}\nscript:\n```js\n{script}```", self.describe(&st)))
    }

    #[tool(
        description = "Edit the song with a ludwie script: Rhai with Strudel-style patterns. Song edits: tempo(), key(), swing(), prog(), bars_per_chord(), drum(), drum_sound(), part(), mix(), mute(), track(name, pattern), form([sec(...)]), section(), layer(). Patterns: s(\"bd*4, [~ cp]*2\"), note(\"<a1 f1>\").s(\"808\"), chord(\"prog\").voicing().s(\"epiano\"), chord(\"prog\").root().s(\"808\"), n(\"0 2 4\").scale(\"A:minor\") with .fast() .every() .sometimes() .struct() .gain() .room() .delay() and more. Read script_reference before the first script. Renders and judges the result unless listen is false."
    )]
    async fn run_script(&self, Parameters(a): Parameters<ScriptArgs>) -> Result<String, String> {
        self.edit(Command::RunScript { code: a.code }, a.listen).await
    }

    #[tool(
        description = "The ludwie script language reference: song edits, the pattern functions and mini-notation, sound names, examples.",
        annotations(read_only_hint = true)
    )]
    async fn script_reference(&self) -> String {
        ludwie::script::REFERENCE.to_string()
    }

    #[tool(
        description = "How to work well with ludwie, from the skills built into it: songs (making and editing songs: the genres, the script, the critic, the studio), remix (working from a recording: analyzing, remaking, sampling, flipping), setup (installing, connecting, troubleshooting), and the songs skill's references in full (script, verdict, genres, tools). Leave topic out for the list. Where the ludwie skills are not installed (Claude Desktop has them only once uploaded), read songs before the first song.",
        annotations(read_only_hint = true)
    )]
    async fn guide(&self, Parameters(a): Parameters<GuideArgs>) -> String {
        crate::skills::guide(a.topic.as_deref())
    }

    #[tool(
        description = "Render the song and judge it: loudness and true peak, scores (mix, arc, theory, genre, production, and time when a recording plays on it: whether each keeps the song's tempo and beat, which cuts the total when one does not), issues with where to fix them, and what earshot hears (genre fit against its usual confusions, production quality against typical flaws, what it sounds like). The person hears the render in the ludwie studio."
    )]
    async fn listen(&self, Parameters(a): Parameters<ListenArgs>) -> Result<String, String> {
        let me = self.clone();
        self.bounded("`listen`".into(), async move { me.heard(a.stems).await.map(|st| me.describe(&st)) }).await
    }

    #[tool(
        description = "Fix the verdict's issues that one change fixes outright, with no variations searched: the verdict lists them as 'quick fix (<target>): <what it does>'. A recording that keeps a tempo of its own is stretched from the tempo it keeps to the song's; a track mixed far from where its genre has it moves there (6 dB at once at most); a band of the master out of its range moves into it on an equalizer at the end of the master's chain. `target` fixes one (as the verdict names it, such as time:sample or band:presence-); none fixes all of them, as one edit that undo takes back. Then listens. Only while the verdict is of the song as it is: after an edit, let it render first. Try these before mutate and evolve."
    )]
    async fn quick_fix(&self, Parameters(a): Parameters<QuickFixArgs>) -> Result<String, String> {
        self.edit(Command::QuickFix { target: a.target }, true).await
    }

    #[tool(
        description = "Try a few variations of the song, the edits a producer would try (drum patterns, sounds, progressions, arrangement, mix), biased toward the critic's issues; judge each on a preview and keep the best one when it beats the current song."
    )]
    async fn mutate(&self, Parameters(a): Parameters<MutateArgs>) -> Result<String, String> {
        self.job(Command::Mutate { count: a.count, keep_best: a.keep_best }, 300).await
    }

    #[tool(
        description = "Evolve the song: generations of mutations and crossovers judged by the critic, keeping the best. About 10-40 s per generation; if it outlasts the call, follow it with status."
    )]
    async fn evolve(&self, Parameters(a): Parameters<EvolveArgs>) -> Result<String, String> {
        self.job(Command::Evolve { generations: a.generations, children: a.children }, 280).await
    }

    #[tool(
        description = "What ludwie is doing (the running job and its progress), the recent log and the latest verdict.",
        annotations(read_only_hint = true)
    )]
    async fn status(&self) -> Result<String, String> {
        let mut out = self.pending_said().await.unwrap_or_default();
        let st = self.b.state().await?;
        let log: Vec<String> = st.log.iter().rev().take(25).rev().cloned().collect();
        out.push_str(&match &st.busy {
            Some(b) => {
                format!("busy: {b}{}\n", st.progress.map(|p| format!(" ({:.0} %)", p * 100.0)).unwrap_or_default())
            }
            None => "idle\n".into(),
        });
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        out.push_str(&project_said(&st, now));
        out.push_str(&format!("log:\n{}\n", log.join("\n")));
        if let Some(v) = &st.verdict {
            out.push_str(&views::verdict_text(v));
        }
        Ok(out)
    }

    #[tool(
        description = "Which ludwie you are talking to: the version of these tools, the ludwie they drive and where it answers, and whether a studio window follows it, so that the person sees and hears what you change. Call it when the person says the studio does not show what you did, or when tools fail in ways they should not. A ludwie before 0.11 has no version tool at all: an assistant without it was set up with an older ludwie, which the person connects again from the studio (? menu, Connect an assistant) before restarting the assistant.",
        annotations(read_only_hint = true)
    )]
    async fn version(&self) -> Result<String, String> {
        let (base, own, hello) = self.b.hello().await?;
        Ok(version_said(&base, own, &hello))
    }

    #[tool(description = "Undo the last change to the song.")]
    async fn undo(&self) -> Result<String, String> {
        self.edit(Command::Undo, true).await
    }

    #[tool(description = "Redo the last undone change.")]
    async fn redo(&self) -> Result<String, String> {
        self.edit(Command::Redo, true).await
    }

    #[tool(
        description = "The changes made to the song, the latest first: each one's id, its kind (an edit, an undo or redo of one, or a going back), what undo calls it and what it changed, and whether go_back can still take the song back to before it.",
        annotations(read_only_hint = true)
    )]
    async fn history(&self, Parameters(a): Parameters<HistoryArgs>) -> Result<String, String> {
        let st = self.b.state().await?;
        if st.history.is_empty() {
            return Ok("no changes yet".into());
        }
        let line = |d: &ludwie_api::Done| {
            let reach = if d.kind == "edit" && !d.can_go_back { " (go_back cannot reach it)" } else { "" };
            format!("{} {}: {} ({}){reach}", d.id, d.kind, d.label, d.said)
        };
        Ok(st.history.iter().take(a.limit).map(line).collect::<Vec<_>>().join("\n"))
    }

    #[tool(
        description = "Go back to the song as it was before a change that history lists (its id): that change and every one since are undone, as that many undos would, and redo brings them back one at a time. Tell the person which change the song went back to before, and how many were undone."
    )]
    async fn go_back(&self, Parameters(a): Parameters<GoBackArgs>) -> Result<String, String> {
        self.edit(Command::GoBack { to: a.to }, true).await
    }

    #[tool(
        description = "Send what the person says about ludwie (a problem, an idea, what works or doesn't, what they wish it did) to the people who make it, in their words. Only with their yes: ask them first, and read them what you will send. With `contact` (an email address they gave) when they want an answer. ludwie's version, the system and the song's genre go with it; nothing else does (not the song, its files or their name). Says whether it went."
    )]
    async fn send_feedback(&self, Parameters(a): Parameters<FeedbackArgs>) -> Result<String, String> {
        let text = a.text.trim().to_string();
        if text.is_empty() {
            return Err("nothing to send: pass on what the person said".into());
        }
        if text.chars().count() > ludwie_api::FEEDBACK_MOST {
            return Err(format!("too long: {} characters at most; send the heart of it", ludwie_api::FEEDBACK_MOST));
        }
        let genre = self.b.state().await.ok().and_then(|s| s.song.map(|s| s.genre));
        let os = match std::env::consts::OS {
            "macos" => "macos",
            "windows" => "windows",
            _ => "linux",
        };
        let m = ludwie_api::feedback_message(
            &text,
            "assistant",
            a.contact.as_deref().unwrap_or(""),
            Some((os, genre.as_deref())),
        );
        let sent = tokio::task::spawn_blocking(move || {
            agent(Duration::from_secs(20))
                .post(ludwie_api::FEEDBACK_ENDPOINT)
                .header("content-type", "application/json")
                .send_json(&m)
                .map(|r| r.status().as_u16())
        })
        .await
        .map_err(|e| format!("it stopped halfway: {e}"))?;
        match sent {
            Ok(204 | 200) => Ok("sent to the people who make ludwie: thank the person for it".into()),
            Ok(429) => Err("not sent: too many at once; try again in a minute".into()),
            Ok(status) => Err(format!("not sent: it was not taken ({status})")),
            Err(e) => Err(format!("not sent: {e}")),
        }
    }

    #[tool(
        description = "Stop the running job after its current step: a mutation after the candidate in progress, an evolution after its generation, a pack download after the pack in progress. A render always finishes."
    )]
    async fn stop(&self) -> Result<String, String> {
        Ok(self.b.command(Command::Cancel).await?.message)
    }

    #[tool(
        description = "What there is to work with: the genres (with tempo ranges and descriptions), drum names, synth presets and installed instruments.",
        annotations(read_only_hint = true)
    )]
    async fn catalog(&self) -> Result<String, String> {
        let st = self.b.state().await?;
        let s = self.b.sounds().await?;
        let mut out = String::from("genres:\n");
        let mut families: Vec<&str> = st.genres.iter().map(|g| g.family.as_str()).collect();
        families.sort_by_key(|f| (f.is_empty(), *f));
        families.dedup();
        for family in families {
            out.push_str(&format!("  {}:\n", if family.is_empty() { "your own" } else { family }));
            for g in st.genres.iter().filter(|g| g.family == family) {
                out.push_str(&format!("    {}\n", genre_line(g)));
            }
        }
        out.push_str(&format!("drums: {}\nsynths: {}\n", s.drums.join(" "), s.synths.join(" ")));
        if !s.instruments.is_empty() {
            out.push_str(&format!("instruments: {}\n", s.instruments.join(" ")));
        }
        for p in &s.packs {
            let state = match (p.installed, p.lacks.as_slice()) {
                (false, _) => "not installed".to_string(),
                (true, []) => "installed".to_string(),
                (true, lacks) => {
                    format!("installed, lacking {} added since (install_packs fetches them)", lacks.join(" "))
                }
            };
            out.push_str(&format!(
                "  pack {} ({}, {state}{}): {}\n",
                p.name,
                p.license,
                if p.size_mb > 0.0 { format!(", {:.0} MB", p.size_mb) } else { String::new() },
                p.description
            ));
        }
        Ok(out)
    }

    #[tool(
        description = "Find the genres that answer what the person asks for: a genre's name or another name for it, an era, a scene, an artist or a sound (\"90s\", \"west coast\", \"cloud rap\", \"r&b\", \"dusty\"). Returns them best first, each with its family, its other names, its tempo range and its sound (those its words find first, then, when ludwie's embedding model is on this computer, those near what the words mean); new_song and remake take the name.",
        annotations(read_only_hint = true)
    )]
    async fn find_genre(&self, Parameters(a): Parameters<FindGenreArgs>) -> Result<String, String> {
        let st = self.b.state().await?;
        // by their words, then by what the words mean when the embedding model is there, as the studio's search finds
        let found = ludwie_session::host::Host::search(&a.query, "genres", 12, &st)?;
        let lines: Vec<String> =
            found.names.iter().filter_map(|n| st.genres.iter().find(|g| g.name == *n)).map(genre_line).collect();
        if lines.is_empty() {
            return Ok(format!("no genre answers \"{}\": catalog lists them all", a.query.trim()));
        }
        Ok(lines.join("\n"))
    }

    #[tool(
        description = "Find the sounds that answer what the person asks for: a sound's name or what it is (\"warm pad\", \"punchy kick\", \"dusty piano\", \"808\"). Returns them best first, each with what kind of sound it is (a drum voice, a synth preset with the roles it is made for, an installed instrument, a kit's drum) and what it is in a few words: those its words find first, then, when ludwie's embedding model is on this computer, those near what the words mean, as the studio's sound search finds them. swap_sound's to, add_track's sound and a script's sounds take the name.",
        annotations(read_only_hint = true)
    )]
    async fn find_sound(&self, Parameters(a): Parameters<FindSoundArgs>) -> Result<String, String> {
        let (st, sounds) = (self.b.state().await?, self.b.sounds().await?);
        // by their words, then by what the words mean when the embedding model is there, as the studio's search finds;
        // among the sounds of the ludwie the session runs in (its installed packs)
        let held = ludwie_session::meaning::held();
        let found =
            ludwie_intent::search::search(&a.query, "sounds", 12, &st.genres, Some(&sounds), held.model.as_deref())?;
        let lines: Vec<String> = found.names.iter().map(|n| sound_line(&sounds, n)).collect();
        if lines.is_empty() {
            return Ok(format!("no sound answers \"{}\": catalog lists them all", a.query.trim()));
        }
        Ok(lines.join("\n"))
    }

    #[tool(
        description = "Save the song into a folder: blueprint.json, song.rhai (the song as a script), song.wav, song.mp3 and the verdict; with stems, each track on its own in stems/ as well (a gigabyte or more). A save the disk has no room for is refused before it writes the audio, saying what it takes and what is free."
    )]
    async fn save(&self, Parameters(a): Parameters<SaveArgs>) -> Result<String, String> {
        self.job(Command::Save { path: a.path, stems: a.stems }, 240).await
    }

    #[tool(
        description = "Export the song as audio files: wav (24-bit, 48 kHz), wav:16 (CD: 16-bit, 44.1 kHz), wav:32 (float), aiff, flac, flac:16, alac (Apple Lossless), mp3 (320 kbps), mp3:v0, mp3:192, mp3:128, aac (256 kbps .m4a), opus (160 kbps, the smallest for the web), opus:96, ogg (Vorbis). Each is format[:quality][@rate]. Writes them into the song's folder (or path), named after the song, rendering first when the song changed since its last render. `project` writes the song itself as a .ludwie project file to open in ludwie anywhere: the song, the recordings it plays and its release (Publish's details and cover), with no render; Apple loops and a pack's sounds stay out of it, as their licences ask, and the answer says so."
    )]
    async fn export(&self, Parameters(a): Parameters<ExportArgs>) -> Result<String, String> {
        let me = self.clone();
        self.bounded("`export`".into(), async move {
            // a project file plays nothing, so the project alone needs no render; audio formats need the song heard as
            // it is now
            let audio = a.formats.iter().any(|f| !f.trim().eq_ignore_ascii_case(crate::app::PROJECT_FORMAT));
            let st = me.b.state().await?;
            if audio && st.render.as_ref().is_none_or(|r| r.version < st.song_version) {
                me.heard(false).await?;
            }
            let r = me.b.command(Command::Export { formats: a.formats, path: a.path }).await?;
            if r.ok { Ok(r.message) } else { Err(r.message) }
        })
        .await
    }

    #[tool(
        description = "Check the song for release as stores and distributors do (its artwork, its audio, the licences of its sounds, its details), and with write, write a release kit: the WAVs and the cover a distributor takes, and release.txt with the answers its form asks for. Give only what the person told you: the artist, the songwriters' full legal names, the artwork file, and how the song was made, which you must never choose for them. Renders first when the song changed. Problems (--) stop the kit."
    )]
    async fn publish(&self, Parameters(a): Parameters<PublishArgs>) -> Result<String, String> {
        let me = self.clone();
        self.bounded("`publish`".into(), async move { me.publish_now(a).await }).await
    }

    #[tool(
        description = "Open a saved song: a folder or blueprint.json written by save, a .rhai script, or a project \
                       the online demo saved (a .zip, unpacked into a song folder of its own under ~/Music/ludwie)."
    )]
    async fn open(&self, Parameters(a): Parameters<PathArgs>) -> Result<String, String> {
        self.edit(Command::Load { path: a.path }, true).await
    }

    #[tool(
        description = "The example songs: original songs in the style of the hits of each scene of the 1990s, 2000s, 2010s and 2020s (trip hop, big beat, boom bap, G-funk, house, French house, UK garage, trance, art rock, electropop, festival EDM, future bass, dubstep, trap, alternative R&B, 80s-revival synth-pop, disco-pop, afrobeats, reggaeton, amapiano, tech house), and classics in the public domain remade (Ode to Joy as festival EDM, Canon in D as lo-fi, In the Hall of the Mountain King as drum and bass), and three songs built of layered sounds (racks: a bass of a sub, a growl and a top; chords of a pad, a supersaw and a pluck; a snare of three hits), each a script whose comments say how its style is made. With no name, lists them: name, title, decade, style and the artists the style is heard on. With a name, says how that one is made and gives its script. None copies a record. open_example opens one, to show the person how a style is built or to start from.",
        annotations(read_only_hint = true)
    )]
    async fn examples(&self, Parameters(a): Parameters<ExamplesArgs>) -> Result<String, String> {
        let Some(asked) = a.name else {
            return Ok(ludwie_api::examples::ERAS
                .iter()
                .map(|era| {
                    let of = ludwie_api::examples::ALL.iter().filter(|e| e.era == *era);
                    let lines: Vec<String> = of
                        .map(|e| {
                            format!(
                                "  {}: \"{}\", {} ({}; genre {})",
                                e.name,
                                e.title,
                                e.style,
                                e.like_words(),
                                e.genre
                            )
                        })
                        .collect();
                    format!("{era}:\n{}", lines.join("\n"))
                })
                .collect::<Vec<_>>()
                .join("\n"));
        };
        let e = example(&asked)?;
        Ok(format!(
            "{}: \"{}\", {}\n\n{}\n\nscript:\n```js\n{}```",
            e.name,
            e.title,
            e.in_words(),
            ludwie_api::examples::notes(e),
            e.script
        ))
    }

    #[tool(
        description = "Open an example song (examples lists them) as the song, rendered and judged: the person hears it in the studio, and its script shows how its style is made. It is a song like any other from then on, to change or build on; the song open before is replaced, and undo brings it back."
    )]
    async fn open_example(&self, Parameters(a): Parameters<OpenExampleArgs>) -> Result<String, String> {
        let e = example(&a.name)?;
        let open = Command::OpenText { name: format!("{}.rhai", e.name), text: e.script.to_string() };
        self.made(open, Some(format!("opened the example \"{}\": {}", e.title, e.in_words()))).await
    }

    #[tool(
        description = "Analyze an audio file (any song or loop, any format ffmpeg reads): tempo, key, chord progression; its sections as the song's own, each found to the bar and named (intro, verse, pre-chorus, chorus, bridge, instrumental, outro; build, drop and break in a track no one sings in), with the letter of the music it plays (sections with the same letter repeat it), its energy, what plays in it and where it builds into the next; the phrases a voice sings, to the beat; the drum pattern and the bass style.",
        annotations(read_only_hint = true)
    )]
    async fn analyze(&self, Parameters(a): Parameters<PathArgs>) -> Result<String, String> {
        let b = self.b.clone();
        self.bounded("`analyze`".into(), async move {
            let r = b.command(Command::Analyze { path: a.path }).await?;
            if r.ok { Ok(r.message) } else { Err(r.message) }
        })
        .await
    }

    #[tool(
        description = "Make a song in a genre from an audio file, which stays recognizable: ludwie analyzes it (tempo, key, chords, sections, groove) and reworks it, playing all of it through, its voice and chords as they are without its drums and its bass (with the ears, the recording is separated into its vocals, drums, bass and the rest first, and its voice plays on a track of its own, vocals), in its own sections and on its chords, with the genre's drums, bass and mix under it. A band that speeds up and slows down is followed beat for beat. flip: true makes a new song of the genre on its hook and passage after passage of it instead, each section on as many of its bars on end as it has, so that the song goes through the recording, its voice singing in them and never sped up out of its key; rebuild: true the song itself, every part of it played on ludwie's sounds so that each note can be changed (its drums struck as it strikes them, its bass on bass and the rest on keys as the notes the ears hear them play, in its own sections and on its chords, its voice kept on vocals and the melody it sings written out on melody, which plays in no section until put in one); sampled: false a new song on its skeleton only."
    )]
    async fn remake(&self, Parameters(a): Parameters<RemakeArgs>) -> Result<String, String> {
        let cmd = Command::Remake {
            path: a.path,
            genre: a.genre,
            seed: a.seed,
            bpm: a.bpm,
            sampled: a.sampled,
            flip: a.flip,
            rebuild: a.rebuild,
        };
        self.edit(cmd, true).await
    }

    #[tool(
        description = "Make a new song like the recording analyzed last (with analyze, or in the studio): its tempo (halved or doubled into the genre's range when it is outside), key, chord progressions, form and swing, in a genre, and none of its sound. It works from what analyze heard, so it is quicker than remake with sampled: false, which listens to the file again."
    )]
    async fn song_like(&self, Parameters(a): Parameters<SongLikeArgs>) -> Result<String, String> {
        self.edit(Command::SongLike { genre: a.genre, seed: a.seed }, true).await
    }

    #[tool(
        description = "Change the open song's genre, keeping the song: its form (each section's name, kind, length, energy and transitions), its chords and key, the recordings it plays (takes, sampled phrases, loops), the notes written out on its parts, its lead's melody note for note, and its pattern tracks. The genre plays it: its drums, bass, chords, pads and other parts, their sounds, its swing and its mix, each section played by the genre's tracks of the kinds that played there (a kit's kick, backbeat and hats, a part's role), and the genre's kinds the song had none of where a section's energy calls for them. Its tempo stays when recordings play in it, as they keep time with it; otherwise it is the nearest of the song's, its half and its double that the genre plays, and at half its tempo two of its bars become one (at double, each bar two), so that it keeps its length and its pace. One change, which undo takes back; another seed is another take of it. Renders and judges it, and says what it kept."
    )]
    async fn change_genre(&self, Parameters(a): Parameters<ChangeGenreArgs>) -> Result<String, String> {
        self.edit(Command::ChangeGenre { genre: a.genre, seed: a.seed }, true).await
    }

    #[tool(
        description = "Add a recording to the song as a take: an audio file someone recorded for it (a vocal, a guitar, a sung melody), which plays once from the start of section `from` and on through the sections after it for as long as it lasts, at the song's tempo. Each section keeps its own stretch of it: a section added (which plays none of the takes), removed or moved leaves the others playing what they played, and get_song shows each section's place in each take (`takes`, bars from the take's start). ludwie keeps a copy with the song, mixes the take by its role and judges it with the rest. It turns off like any track (toggle_layer). With `start` and `end` (seconds into the recording), only that span of it goes in."
    )]
    async fn add_take(&self, Parameters(a): Parameters<TakeArgs>) -> Result<String, String> {
        let (start, end) = (a.start, a.end);
        self.edit(Command::AddTake { path: a.path, from: a.from, name: a.name, role: a.role, start, end }, true).await
    }

    #[tool(
        description = "Search the free online libraries (Openverse, which indexes Freesound, Wikimedia Commons and Jamendo; Wikimedia Commons itself; ccMixter) for recordings anyone may use to make and publish music: CC0, public domain or CC BY. Lists each as library:<id>, with its title, creator, licence, length and page. Give that library:<id> as the `path` of add_take (the whole recording as a track, then trim_take and effects as you like), sample_song (its vocals sampled into the song), analyze or remake: ludwie downloads it once and the song credits it. Let the person hear one first: its page plays it.",
        annotations(read_only_hint = true)
    )]
    async fn search_recordings(&self, Parameters(a): Parameters<SearchRecordingsArgs>) -> Result<String, String> {
        let hits = self.b.search_library(&a.query, a.limit.unwrap_or(12)).await?;
        if hits.is_empty() {
            return Ok(format!("nothing for \"{}\" under a licence that lets one publish music made with it", a.query));
        }
        let lines: Vec<String> = hits
            .iter()
            .map(|h| {
                let secs = h.seconds.map(|s| format!(", {s:.0} s")).unwrap_or_default();
                format!("library:{}  \"{}\" by {}, {}{secs} ({})", h.id, h.title, h.creator, h.licence, h.page)
            })
            .collect();
        Ok(lines.join("\n"))
    }

    #[tool(
        description = "Offer the auto-sampler's pieces of a recording before any goes into the song, as producers sample records: `count` phrases sung whole that sound most like a voice (or like `find`), each cut in the quiet before its first word and after its last note's release (never inside a word), in whole bars of its own beat grid that are silent outside the phrase, and cleaned of its drums; and the best piece of each other kind it holds, on its bars: a loop of its hook and of another passage (the instruments, without the drums, bass and voice), its drums as a break, its bass line, a stab of its chords (one hit of the instruments and a beat of it, kept struck as a drum); and up to two more of the kinds producers sample most (breaks and bass lines) and the song's genre samples, where they are good and unlike those offered (a sparse groove and a busy one, never two cuts of one); asked for one kind, up to four of it. Each piece is scored as its kind (how alone what it is cut from plays there, how well it loops, how busy a break is, how much a bass line moves, how often a hook comes back) and says why. `kinds` asks for some only (phrase, hook, passage, break, bass, stab); a recording no voice sings in offers the rest. Each piece comes as it was cut and through a treatment (dusty tape, a washed echo, lo-fi crushing, a phaser, a telephone band, a stutter, a reversed tail). Lists each with its number (the phrases numbered as they come in the recording), its kind, where it is in the recording, its treatment, and the two files to hear (the studio's Sample window shows them side by side). Then redraw_pieces for another take, or keep_pieces to sample the chosen ones into the song, each as it was or treated. With `start` and `end` (seconds into the recording), the span the person chose instead: each kind it holds there, once, cut there. path: a file, or library:<id> from search_recordings."
    )]
    async fn sample_pieces(&self, Parameters(a): Parameters<PiecesArgs>) -> Result<String, String> {
        let (path, seed, count, bars, find, kinds) = (a.path, a.seed, a.count, a.bars, a.find, a.kinds);
        self.pieces(Command::SamplePieces { path, seed, count, bars, find, kinds, start: a.start, end: a.end }).await
    }

    #[tool(
        description = "Draw the pieces of the recording sample_pieces offered again, for another take (`seed`, the next one by default): other phrases, loops, breaks and bass lines among the good ones of each kind, other than those it offered last where there are any, with other treatments."
    )]
    async fn redraw_pieces(&self, Parameters(a): Parameters<RedrawArgs>) -> Result<String, String> {
        self.pieces(Command::RedrawPieces { seed: a.seed }).await
    }

    #[tool(
        description = "Sample the pieces sample_pieces offered that the person chose into the song, each as it was cut or with its treatment (`treated`). A phrase is placed as the auto-sampler places phrases: in `sections` when given, else in those that suit each, from the bar where its notes agree best with the chords, moved to the song's key and tempo, and coming round as `every` says. By default the song chooses how often, and the reply says why: once from the start of each section where a lead or a voice already sings, every other time round in a genre built on a sampled phrase, once every 8 bars in one that is not. A piece of another kind loops all through `sections`, else where its kind plays: a break as a drum loop where the song's drums play, a bass line in place of the song's bass, a loop of the hook in the drops and hooks, of another passage in the rest; moved to the song's key (a break keeps its pitch) and tempo. Several of a kind kept without `sections` share the sections their kind plays in, the fuller in the louder, so that none plays over another. The song credits the recording. Then listen."
    )]
    async fn keep_pieces(&self, Parameters(a): Parameters<KeepArgs>) -> Result<String, String> {
        let keep = a
            .keep
            .into_iter()
            .map(|k| ludwie_api::KeptPiece { id: k.id, treated: k.treated, chopped: k.chopped })
            .collect();
        self.edit(Command::KeepPieces { keep, sections: a.sections, every: a.every }, true).await
    }

    #[tool(
        description = "Add chords under a melody: a new part that harmonizes a part of the song (a lead, or a melody played or sung in and turned into notes) with chords that fit its notes and the song's own harmony. The song's chord stays where the melody's notes are its chord tones or pleasant extensions (a 9th, a 6th, a 7th); a held note it clashes with gets the key's chord that holds it and shares most with the song's. In style block (the default) a chord sits under each of the melody's notes, voiced below it with smooth voice leading, on the melody's own sound, so the melody itself sounds in chords; the other styles play the chords in a chord part's rhythm (sustain makes a pad) or as a genre's players comp (skank, gospel, house_piano, scratch ...). The chords follow the melody as it changes, and play where it plays. Then listen, and set_mix the new part like any track."
    )]
    async fn harmonize(&self, Parameters(a): Parameters<HarmonizeArgs>) -> Result<String, String> {
        self.edit(Command::Harmonize { part: a.part, style: a.style, sound: a.sound, name: a.name }, true).await
    }

    #[tool(
        description = "Play a track with several sounds at once (a rack), as modern producers build a bass or a lead out of layers: a clean sine sub under 100 Hz that ducks under the kick, a distorted reese from 100 Hz to 1 kHz, a bright top above that pulsing in sixteenths. Each layer plays the track's notes with its own sound, keeps its own band of frequencies (crossovers that add up to the whole), and has its own level, pan, transpose, duck and effects; the rack sums them before the track's own effects and mix. Takes the place of the track's sound, keeping its notes, pattern and mix (undo brings the sound back): a part, a drum lane (a snare of three hits at once), or a pattern track's sound. get_song's script writes every rack as rack(track, [layers]), each layer in the form this takes, to read back and change one."
    )]
    async fn set_layers(&self, Parameters(a): Parameters<SetLayersArgs>) -> Result<String, String> {
        let layers = a.layers.iter().map(|l| serde_json::to_value(l).unwrap_or_default()).collect();
        self.edit(Command::SetLayers { track: a.track, layers }, a.listen).await
    }

    #[tool(
        description = "Swap a sound, as a producer swaps one: a part (bass, chords, pad, lead ...) or a drum lane onto the next sound that fits it, its genre's own first, then what its genre draws for the role, then further afield, and never one another part plays; or onto `to`, one the reply lists or any synth preset, installed instrument or drum sound. Block chords under a part change with it. With no track the whole song swaps: the drums onto the next kit and each part onto its next sound (only: \"drums\" or \"parts\"; with only \"drums\", `to` names a kit). Keeps every note, pattern and mix setting; undo swaps back. Says what changed and what else the track could play."
    )]
    async fn swap_sound(&self, Parameters(a): Parameters<SwapArgs>) -> Result<String, String> {
        let track = a.track.clone().filter(|t| !t.trim().is_empty());
        let said = self.edit(Command::SwapSound { track: a.track, to: a.to, only: a.only }, a.listen).await?;
        let st = self.b.state().await?;
        let Some(song) = st.song.as_ref() else { return Ok(said) };
        let more = match track.and_then(|t| song.tracks.iter().find(|x| x.name == t.trim())) {
            Some(t) => {
                let list: Vec<String> = t
                    .swaps
                    .iter()
                    .filter(|c| t.playing.as_ref() != Some(&c.name))
                    .take(12)
                    .map(|c| format!("{} ({}, {})", c.name, c.kind, c.group))
                    .collect();
                format!("Other sounds {} could play, best first: {}", t.name, list.join("; "))
            }
            None if !song.kits.is_empty() => format!(
                "Kits the drums swap through: {} (now {})",
                song.kits.join(", "),
                song.kit.as_deref().unwrap_or("a mix of kits")
            ),
            None => String::new(),
        };
        Ok(if more.is_empty() { said } else { format!("{said}\n\n{more}") })
    }

    #[tool(
        description = "Write a track the way a genre plays it, into the open song: drums (the genre's lanes from its templates and kits, in place of the song's lanes of their names and beside the others), percussion (its percussion lanes beside the song's drums), or a part (bass, chords, keys, pad, strings, lead, arp) written as that genre's own part of the role is: its idiom (reggae's one drop, funk's slap, the dembow, a jazz walk ...), a sound from its palette, its register, density, voicing and mix, fitted to the song's key, chords and form. The genre can be any (find_genre names them), so a song gets a reggae bass or trap hats; with replace, a part of the song is written again that way instead of a new track. Each call is another take; then vary_track for variations of it, and listen."
    )]
    async fn generate_track(&self, Parameters(a): Parameters<GenerateArgs>) -> Result<String, String> {
        let c = Command::GenerateTrack { what: a.what, genre: a.genre, replace: a.replace, name: a.name, seed: None };
        self.edit(c, a.listen).await
    }

    #[tool(
        description = "Vary a part or drum lane of the song: a variation of the take it plays (a part keeps its idiom's rhythm, its cells, and draws their details again: its ghosts, octaves, approaches, pushes; a drum lane is varied a step or two, its hits on the strong beats kept), or with take another take altogether (a part's new seed; a lane's patterns written again as the genre it was written as plays the lane: the song's, or the one its drums were generated from). Undo brings back the one before."
    )]
    async fn vary_track(&self, Parameters(a): Parameters<VaryArgs>) -> Result<String, String> {
        self.edit(Command::VaryTrack { track: a.track, take: a.take }, a.listen).await
    }

    #[tool(
        description = "Trim a take (a recording added with add_take, or recorded, or a whole song added as a track): keep its recording from `start` to `end` seconds in, counted in the recording's own time (a take stretched to the song's tempo plays faster or slower than that), so that it starts later in itself or stops sooner. It still plays from the start of its section, and the sections past its new end no longer play it. ludwie keeps the cut with the song and the recording it came from, so undo brings the take back as it was. Trim again to cut more; effects go on it as on any track (command set_fx with target track:<name>, or run_script with fx())."
    )]
    async fn trim_take(&self, Parameters(a): Parameters<TrimArgs>) -> Result<String, String> {
        self.edit(Command::TrimTake { track: a.track, start: a.start, end: a.end }, true).await
    }

    #[tool(
        description = "The song as a graph of its signal, in words: each track through its chain of effects into its bus (with its sends, its ducking under the kick, and the sections it plays in), each bus through its effects into the master, the reverb and delay returns, and the master's chain out at its loudness target. Each effect in a few words; get_song's script has every setting. To change the graph: run_script with fx(), bus(), master(#{ fx }) and send_fx(), or command with set_fx (a chain as JSON: target track:<name>, bus:<name>, master, send:reverb or send:delay) and set_mix (bus, sends, duck).",
        annotations(read_only_hint = true)
    )]
    async fn graph(&self) -> Result<String, String> {
        let st = self.b.state().await?;
        Ok(st.song.ok_or("no song yet: start one with new_song")?.graph_text())
    }

    #[tool(
        description = "Sample a recording into the song, in one of five ways (`how`). vocals: its whole voice, apart from the band (with the ears), sung through the song from its first downbeat to its end, so that its verses sing over the song's verses and its choruses over its hooks, whole: the song's sections follow the recording's bar for bar, each built from the song's own section of its kind (its drums, parts and mix stay), on the recording's chords, at its tempo or the multiple of it the genre plays, in its key (a track `vocals`; each section keeps its stretch of it); for putting a song's vocals over a beat, as a remix does. phrases (the default): the phrases of the recording that sample_pieces would offer first, those it sings whole that most sound like a voice singing (or `find`), each cut from the quiet before its first word to the quiet after its last, never inside a word or a held note, in the fewest of its bars that hold it, from its vocals apart (with the ears; else cleaned of its drums and of what plays to the sides); ludwie fits them to the song's tempo and key, places each in the sections that suit it (the drops and hooks, then the breaks ...) from the bar where its notes agree best with the song's chords, every so many bars, and mixes them as vocals (vox1, vox2 ...; a lead playing with them steps back 1.5 dB). passage: 4 to 16 bars (`bars`) of its best sung part played through as the verse or chorus of the drops and hooks (or `sections`), the song's chords there following the passage's; its voice when the ears take it apart, else the record as it plays with its lows out (`passage`): for a song built on a vocal, as trance and hip-hop producers do. chops: its best phrase cut in eighths, the slices with the voice played in a new syncopated rhythm, an instrument of the voice (`chops`). stabs: one short syllable of it struck on a few beats of every two bars, a drum lane of its own (`vox_stab`) whose steps set_drum_pattern changes. With `kinds` (as sample_pieces takes them), the best piece of each kind instead, as sample_pieces offers it first, each kept as keep_pieces keeps it (a break beside the song's drums, a bass line in place of its bass, a loop of the hook or of another passage where the song's chords play, a stab struck by a drum lane), or chopped onto pads when `how` is chops. With `start` and `end` (seconds into the recording), the span the person chose is sampled, whichever way: cut there and nowhere else, on the recording's own bar lines. Says what came of it in its first line (sampled 2 phrases of song.mp3 into the song: vox1, vox2), then where each piece came from and went, then listens. What it cut is kept with the song; undo takes it out."
    )]
    async fn sample_song(&self, Parameters(a): Parameters<SampleArgs>) -> Result<String, String> {
        let c = Command::SampleSong {
            path: a.path,
            count: a.count,
            bars: a.bars,
            find: a.find,
            sections: a.sections,
            how: a.how,
            every: a.every,
            kinds: a.kinds,
            start: a.start,
            end: a.end,
        };
        self.edit(c, true).await
    }

    #[tool(
        description = "How a take of the song or a recording is sung: the notes it means (read with the song's key and chords for a take, or `key` for a file, and with how this singer sings), how many land within 25 and 50 cents of the note meant, the furthest off, and the singer: their range, where they sing sharp or flat at the bottom, the middle and the top of it, how widely their held notes scatter, how fast they settle on a note, their vibrato. Changes nothing.",
        annotations(read_only_hint = true)
    )]
    async fn assess_voice(&self, Parameters(a): Parameters<AssessVoiceArgs>) -> Result<String, String> {
        let r = self.b.command(Command::AssessVoice { take: a.take, path: a.path, key: a.key }).await?;
        if r.ok { Ok(r.message) } else { Err(r.message) }
    }

    #[tool(
        description = "Tune a track (a take, a sampled vocal) to the notes it means: a tune effect first in its chain, or the one there changed. The tuner reads the notes the voice means against the song's key and the chord under each (or `scale`), learns from the take how its singer sings, and moves each note onto its pitch as far as the singer needs: their usual error goes, and of their scatter only `humanize` cents stay. `speed_ms` 40 keeps the scoop into each note, 0 snaps it (with humanize 0 and vibrato 0: the hard-tuned, robotic sound). The voice keeps its own character. `off` takes the tuner out. It sounds once the song renders; assess_voice says how the take was sung before it."
    )]
    async fn tune(&self, Parameters(a): Parameters<TuneArgs>) -> Result<String, String> {
        let c = Command::Tune {
            track: a.track,
            strength: a.strength,
            speed_ms: a.speed_ms,
            humanize: a.humanize,
            vibrato: a.vibrato,
            scale: a.scale,
            off: a.off,
        };
        self.edit(c, true).await
    }

    #[tool(
        description = "Play the song for the person in the studio, from a section (by its name) or a bar (counted from 1), from the start when neither is given, or stop it (stop: true): to let them hear what you changed. The studio plays its latest render, so listen first after a change for it to play the song as it is now. Says so when no studio follows this ludwie, since then nothing plays."
    )]
    async fn play(&self, Parameters(a): Parameters<PlayArgs>) -> Result<String, String> {
        let r = self.b.command(Command::Play { section: a.section, bar: a.bar, stop: a.stop }).await?;
        if r.ok { Ok(r.message) } else { Err(r.message) }
    }

    #[tool(
        description = "Open the page a phone plays along on, for the person: pads with the song's drums, keys with its instruments and a turntable for scratches. The studio opens its Play from a phone window with the page's QR code; the person scans it with a phone on the same Wi-Fi, and what they play there goes into the song as hits, notes or a scratch, as add_hits, add_notes and add_scratch add them (get_song then shows it). Returns the page's address, for when no studio is open. stop: true closes the page. Refused when others can reach this ludwie (it is shared, or reached through a tunnel), since the page listens on every network this computer is on."
    )]
    async fn phone(&self, Parameters(a): Parameters<PhoneArgs>) -> Result<String, String> {
        let Some(v) = self.b.phone(a.stop).await? else {
            return Ok("The phone page is closed.".into());
        };
        let open = match v.phones {
            0 => String::new(),
            1 => " One phone has it open now.".into(),
            n => format!(" {n} phones have it open now."),
        };
        Ok(format!(
            "The phone page is open at {}. The studio shows its QR code in its Play from a phone window: ask the person to \
             scan it with a phone on the same Wi-Fi (or to open that address on the phone).{open} What they play comes \
             into the song as they send it.",
            v.url
        ))
    }

    #[tool(
        description = "Ask the person to record a take for the song (a vocal, a guitar, a part on a MIDI keyboard ...) that starts with section `from`. The studio's Record window opens for it, showing `note`; the person records it over the song, listens back, records it again as often as they like, and sends it, or says not now. Returns at once with the request's id and the link that opens the studio, for when none is open; then call wait_for_take with the id until the take arrives. The take is added as add_take adds one (or, from a keyboard, as add_notes adds notes)."
    )]
    async fn request_take(&self, Parameters(a): Parameters<RequestTakeArgs>) -> Result<String, String> {
        let c = Command::RequestTake { from: a.from, role: a.role, name: a.name, note: a.note.unwrap_or_default() };
        let r = self.b.command(c).await?;
        if !r.ok {
            return Err(r.message);
        }
        let id = self.b.state().await?.take_request.map(|t| t.id).unwrap_or_default();
        Ok(format!(
            "{}. A studio that is open shows its Record window now; otherwise the person opens {}/?record={id} in a \
             browser, or runs ludwie studio. Call wait_for_take with id {id}: it returns when the take arrives, or \
             after a while to say the person is still at it.",
            r.message,
            self.b.base_url()
        ))
    }

    #[tool(
        description = "Take the groove of a recording's drums: ludwie finds its tempo and beat grid, measures where each sixteenth of the bar lands against the grid and how hard (its swing, a backbeat played behind the beat, its accents), keeps that as a groove of the song, and puts the drum lanes in it (`lanes`, or all of them). Says what it heard. Give `bpm` when the tempo is known: heard, a loop's can come out twice or half what it is. A lane's groove is a lane() setting afterwards: lane(\"hat\", #{ groove: \"name\", groove_amount: 0.5 }), or one of ludwie's own (straight, swing54 to swing71, shuffle, dilla, push, lazy)."
    )]
    async fn extract_groove(&self, Parameters(a): Parameters<GrooveArgs>) -> Result<String, String> {
        self.edit(Command::ExtractGroove { path: a.path, name: a.name, lanes: a.lanes, bpm: a.bpm }, true).await
    }

    #[tool(
        description = "Ask the person for a pitch check: the studio's Record window opens with six short phrases of four notes, each played and then sung back by the person in the gap after it, in any octave (about a minute). ludwie hears how near each note came and learns their voice: their range, where they go sharp or flat, how widely they scatter, steps against leaps, their vibrato; tune then sings their takes as it heard them. Returns at once with the check's id and the link that opens the studio; then call wait_for_pitch_check with the id."
    )]
    async fn request_pitch_check(&self, Parameters(a): Parameters<PitchCheckArgs>) -> Result<String, String> {
        let r = self
            .b
            .command(Command::RequestPitchCheck { low: a.low, high: a.high, note: a.note.unwrap_or_default() })
            .await?;
        if !r.ok {
            return Err(r.message);
        }
        let id = self.b.state().await?.pitch_check.map(|c| c.id).unwrap_or_default();
        Ok(format!(
            "{}. A studio that is open shows its Record window now; otherwise the person opens {}/?record=1 in a \
             browser, or runs ludwie studio. Call wait_for_pitch_check with id {id}.",
            r.message,
            self.b.base_url()
        ))
    }

    #[tool(
        description = "Wait for the pitch check asked for with request_pitch_check: returns what ludwie heard once the person has sung it (how many notes, how near, in which octave, steps against leaps, and their voice), says so if they will not do it now, or, after `seconds` (default 50), that they are still at it: call it again then.",
        annotations(read_only_hint = true)
    )]
    async fn wait_for_pitch_check(&self, Parameters(a): Parameters<WaitCheckArgs>) -> Result<String, String> {
        let deadline = std::time::Instant::now() + Duration::from_secs(a.seconds.unwrap_or(50).clamp(1, 300));
        let mut st = self.b.state().await?;
        loop {
            let Some(c) = st.pitch_check.clone().filter(|c| c.id == a.id) else {
                return Err(match st.pitch_check {
                    Some(newer) if newer.id > a.id => format!("pitch check {} gave way to check {}", a.id, newer.id),
                    _ => format!("no pitch check {}: ask with request_pitch_check", a.id),
                });
            };
            match c.status {
                TakeStatus::Taken => return Ok(format!("the pitch check is in: {}", c.answer.unwrap_or_default())),
                TakeStatus::Cancelled => {
                    return Ok(format!("the person will not do the pitch check now (check {})", a.id));
                }
                TakeStatus::Waiting => {}
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Ok(format!(
                    "the person has not sung the pitch check yet (check {}): call wait_for_pitch_check again",
                    a.id
                ));
            }
            st = self.b.state_after(st.version, left.min(Duration::from_secs(20))).await?;
        }
    }

    #[tool(
        description = "Wait for the take asked for with request_take: returns what ludwie made of it once the person sends it (then listen and set_mix as after add_take), says so if they will not record it, or, after `seconds` (default 50), that they are still at it: call it again then.",
        annotations(read_only_hint = true)
    )]
    async fn wait_for_take(&self, Parameters(a): Parameters<WaitTakeArgs>) -> Result<String, String> {
        let deadline = std::time::Instant::now() + Duration::from_secs(a.seconds.unwrap_or(50).clamp(1, 300));
        let mut st = self.b.state().await?;
        loop {
            let asked = st.take_request.clone();
            let Some(t) = asked.filter(|t| t.id == a.id) else {
                return Err(match st.take_request {
                    Some(newer) if newer.id > a.id => format!("request {} gave way to request {}", a.id, newer.id),
                    _ => format!("no take request {}: ask with request_take", a.id),
                });
            };
            match t.status {
                TakeStatus::Taken => return Ok(format!("the take arrived: {}", t.answer.unwrap_or_default())),
                TakeStatus::Cancelled => return Ok(format!("the person will not record it (request {})", a.id)),
                TakeStatus::Waiting => {}
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Ok(format!(
                    "the person has not sent the take yet (request {}): call wait_for_take again",
                    a.id
                ));
            }
            st = self.b.state_after(st.version, left.min(Duration::from_secs(20))).await?;
        }
    }

    #[tool(
        description = "Listen for what the person writes to you in the ludwie studio's chat: returns what they wrote after message `after` (the last id you saw; none: from now on) as soon as they write, with the chat's last few messages before it, or after `seconds` (default 50) that they have written nothing yet. While you wait, and for a little after, the studio's chat says you are listening and lets the person write: call it again at once to stay there. Answer with send_message.",
        annotations(read_only_hint = true)
    )]
    async fn wait_for_message(
        &self,
        peer: rmcp::Peer<rmcp::RoleServer>,
        Parameters(a): Parameters<WaitMessageArgs>,
    ) -> Result<String, String> {
        self.listen_for(client_name(&peer), a).await
    }

    /// `wait_for_message`, for the assistant called `who`
    async fn listen_for(&self, who: String, a: WaitMessageArgs) -> Result<String, String> {
        let seconds = a.seconds.unwrap_or(50).clamp(1, 300);
        let deadline = std::time::Instant::now() + Duration::from_secs(seconds);
        self.b.command(Command::ChatListen { from: Some(who), seconds: Some(seconds) }).await?;
        let mut st = self.b.state().await?;
        let after = a.after.unwrap_or_else(|| st.chat.messages.last().map_or(0, |m| m.id));
        loop {
            let chat = &st.chat.messages;
            let new: Vec<&ChatMessage> = chat.iter().filter(|m| m.id > after && m.from.is_none()).collect();
            if !new.is_empty() {
                let first = new[0].id;
                let earlier: Vec<&ChatMessage> = chat.iter().filter(|m| m.id < first).collect();
                let before = &earlier[earlier.len().saturating_sub(6)..];
                let mut out = String::new();
                if !before.is_empty() {
                    out.push_str("before it:\n");
                    out.extend(before.iter().map(|m| said(m)));
                    out.push('\n');
                }
                out.push_str("the person wrote:\n");
                out.extend(new.iter().map(|m| said(m)));
                let last = chat.last().map_or(after, |m| m.id);
                out.push_str(&format!(
                    "\nanswer with send_message (reply_to the id); then wait_for_message with after: {last}"
                ));
                return Ok(out);
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                let last = chat.last().map_or(after, |m| m.id);
                return Ok(format!("nothing yet: call wait_for_message with after: {last} to keep listening"));
            }
            // the studio says it listens for the whole wait, as the first chat_listen said: another would change the
            // state, which would end the next wait at once
            st = self.b.state_after(st.version, left.min(Duration::from_secs(20))).await?;
        }
    }

    #[tool(
        description = "Write to the person in the ludwie studio's chat: `text`, in answer to their message `reply_to` (from wait_for_message). They read it in the studio, and the app notifies them when its window is not in front. Returns the message's id; then wait_for_message with after: that id for their answer."
    )]
    async fn send_message(
        &self,
        peer: rmcp::Peer<rmcp::RoleServer>,
        Parameters(a): Parameters<SendMessageArgs>,
    ) -> Result<String, String> {
        let c = Command::ChatAnswer { text: a.text, from: Some(client_name(&peer)), reply_to: a.reply_to };
        let r = self.b.command(c).await?;
        if r.ok { Ok(r.message) } else { Err(r.message) }
    }

    #[tool(
        description = "Write notes into the song: a melody, a bass line or chords, note by note, in beats from the start of section `from` (t start, d length, p MIDI pitch with 60 middle C, v velocity 0..1; notes at the same t make a chord). They become the notes of new parts, one playing each of `sounds` (synth presets or installed instruments), on in the sections the notes reach; a section keeps the notes over it by its progression, and other sections with that progression play the same. The parts are ordinary parts afterwards: set_part changes their sound."
    )]
    async fn add_notes(&self, Parameters(a): Parameters<NotesArgs>) -> Result<String, String> {
        let notes =
            a.notes.iter().map(|n| ludwie_api::NoteView { t: n.t, d: n.d, p: n.p, v: n.v.unwrap_or(0.8) }).collect();
        let c = Command::AddNotes {
            from: a.from,
            notes,
            sounds: a.sounds,
            name: a.name,
            role: a.role,
            style: a.style,
            request: None,
        };
        self.edit(c, true).await
    }

    #[tool(
        description = "Turn a take's melody into notes: a take sung, hummed, whistled or played one note at a time becomes the notes of new parts, one playing each of `sounds` (synth presets or installed instruments, so several make a set of instruments on one melody), in the song's key and on its sixteenth-note grid, in the sections the take plays in. The take is muted unless keep_take. The parts are ordinary parts afterwards: set_part changes their sound."
    )]
    async fn transcribe_take(&self, Parameters(a): Parameters<TranscribeArgs>) -> Result<String, String> {
        let c = Command::TranscribeTake {
            take: a.take,
            sounds: a.sounds,
            name: a.name,
            role: a.role,
            chromatic: a.chromatic,
            keep_take: a.keep_take,
            style: a.style,
        };
        self.edit(c, true).await
    }

    #[tool(
        description = "Turn a beat into the song's drums: the kicks, snares and hats of a take (a beat played, or beatboxed into the microphone) or of a recording (`path`: a drum loop, a break), each struck on the song's sixteenth grid, folded into a pattern of `bars` bars and written into the song's kick, snare (or clap) and hat lanes as their `variant` patterns. A step hit only some of the times round plays with that chance (a trig). The take is muted unless keep_take. The lanes are ordinary lanes afterwards: trig(), lane() and drum() change them."
    )]
    async fn transcribe_drums(&self, Parameters(a): Parameters<DrumsArgs>) -> Result<String, String> {
        let c = Command::TranscribeDrums {
            take: a.take,
            path: a.path,
            bars: a.bars,
            variant: a.variant,
            bpm: a.bpm,
            keep_take: a.keep_take,
        };
        self.edit(c, true).await
    }

    #[tool(
        description = "Send one raw ludwie API command (JSON tagged by \"cmd\"): what the studio's own controls send, for an edit a script does not cover or says less directly. It is checked before it goes: a command ludwie has no name for, or a field the command does not take, is not sent, and the answer says what it takes and the name nearest the one written; with explain: true, nothing is sent and the answer only says what the command takes. The song: rename_song {title} (its title; a song saved in a folder ludwie named moves to the one its new title names, with its history, and is saved there), set_tempo {bpm}, set_key {key}, set_swing {swing}, set_progression {name, chords: [\"i\", \"VI\", ...]}, open_text {name, text} (a blueprint.json's or a script's text, opened as the song). Sections: add_section {after, kind, bars, like?} (set as the section named like, else as the song's nearest section of the kind, else as the genre writes the kind, else, for a bridge, under its neighbours with its drums thinned and chords of its own that lead into the next section, else as section `after` at the kind's energy; without the song's takes, so every other section plays what it played), remove_section {index}, move_section {from, to}, split_section {index, at} (the section in two, at bars in: the second plays on as it played, each take from where the section had reached it, and keeps its build-up and gap), toggle_layer {section, layer}, set_section {index, name?, bars?, energy?, layers?, prog?, variant?, build?, build_style? (classic, roll, sweep, riser or drop_out, or several stacked with +, as roll+riser; naming one turns the build-up on), build_amount? (0 to 1, how hard it builds), build_bars? (the bars at the section's end the build-up takes: its roll, riser and sweep over them; 0 for each part's own length), gap?, gap_beats? (how long the gap lasts, in beats; turns it on), impact?, fills?, filter_in?, source? (where it starts in the song's takes, in bars from their start, to the beat: 16.25 is a beat into the 17th bar; it plays them from there), take? (the take source is for; every take when not given)}. Drums: set_drum_step {lane, variant, step, velocity}, set_drum_pattern {lane, variant, steps} (a step string such as \"x...x...\"), set_trig {lane, variant, step, trig?: {prob, cond, ratchet, ramp, flam, nudge, pitch, decay, tone, pan}} (no trig: a plain step again), set_lane {lane, length?, speed?, swing?, groove?, groove_amount?, late_ms?}. Tracks: set_part {name, style?, preset?, register?, density?, reseed?}, add_track {name, kind: \"drum\" | \"part\", role?, sound?}, remove_track {name}, set_notes {part, prog, notes?: [{t, d, p, v}]} (a part's notes over a progression written out; no notes: the theory engine's again), set_mix {track, level_db?, pan?, reverb?, delay?, duck?, drive_db?, muted?, solo?, bus?}, set_fx {target, fx: [{\"fx\": \"reverb\", ...}]} (a track's, a bus's or \"master\"'s whole chain). Played on a phone: add_hits {from, hits: [{lane, t, v}], bars?, variant?, grid?, start?, beats?} (drums played on pads, t in beats from the section's start), add_scratch {from, track, moves: [{t, at, fader, press?}], bar?, bars?, name?, role?} (a scratch on bars of a track, kept as a take: t seconds into the scratch, at seconds into the record, fader 0 shut to 1 open, press how hard a finger pressed on the record, 0 none (the default) to 1, which judders a slow drag and scrapes the groove). Requests: cancel_take_request {id}, cancel_pitch_check {id} (one you asked for that is no longer wanted). A remake the studio sent: stop_remake {ticket} (the ticket it was sent with, the studio's own; it stops wherever it is, under way, its file still on its way or not arrived yet, and the song stays as it was). A copy a crash left: recover {keep} (the copy of a song that a session left without saving it, which the state offers as recovery; keep true opens it in its project with its changes not saved, false throws it away), drop_copy {} (the copy kept against a crash taken away: what the studio sends when the person closes without saving). The chat (wait_for_message and send_message are its tools): chat_say {text} (what the studio sends when the person writes), clear_chat {} (its history goes, when the person asks). As one change: together {said, commands: [{\"cmd\": \"set_mix\", ...}, ...]} (edits made as one, which the history records as one and undo takes back at once, calling it said; when one fails, none is made). Every other command has a tool of its own."
    )]
    async fn command(&self, Parameters(a): Parameters<CommandArgs>) -> Result<String, String> {
        if a.explain {
            let name = a.command.get("cmd").and_then(serde_json::Value::as_str).unwrap_or_default();
            return match raw::fields(name) {
                f if f.is_empty() => {
                    Err(format!("ludwie has no command \"{name}\"; it has: {}", raw::names().join(", ")))
                }
                f => Ok(f),
            };
        }
        let c = raw::check(a.command)?;
        self.edit(c, a.listen).await
    }

    #[tool(
        description = "Download and install sample packs, so the instruments, drum kits and loops in them play from recordings rather than synthesis (what the studio's Download the packs button does): `names` from catalog's packs, or none for the default packs that are missing (about 3 GB) and those installed before ludwie gained instruments in them (catalog says what each lacks; only those download). It runs in the background; status follows it, and the log says when each pack is in. A ludwie shared over a network does not download packs."
    )]
    async fn install_packs(&self, Parameters(a): Parameters<PacksArgs>) -> Result<String, String> {
        // a download takes the job slot (what `cancellable` says is taken; listening to a recording only says it is
        // busy), so one started only when the slot was free before and is taken after; packs already in start nothing
        let free = !self.b.state().await?.cancellable;
        let r = self.b.command(Command::InstallPacks { names: a.names }).await?;
        if !r.ok {
            return Err(r.message);
        }
        Ok(match free && self.b.state().await?.cancellable {
            true => format!("{}\nstatus follows the download; the log says when each pack is in.", r.message),
            false => r.message,
        })
    }
}

#[tool_handler(
    name = "ludwie",
    instructions = "ludwie is a music producer that works as one does in a DAW: synthesized and recorded sounds (never General MIDI), music theory, effects, mixing and mastering, and a critic with ears (earshot, a CLAP model). Typical session: get_song (see what is open) or new_song; read the verdict; edit with run_script (read script_reference once) or try mutate/evolve; listen again; undo a change that made it worse; save. The person you work with hears every change live in the ludwie studio, so describe what you changed in musical terms.

What it does, and the tools for it:
- A song in any of its genres, or several fused (trip_hop+idm, trip_hop+neo_soul+idm): find_genre finds one by a name, an era, a scene or a sound; catalog lists them all, with the drums, synths and instruments, and find_sound finds a sound by what it is (a warm pad); new_song starts one; make_song makes one from the person's own words; examples and open_example open the example songs.
- Changing it: run_script, add_notes, generate_track and vary_track for a part, harmonize, set_layers, swap_sound; arrange makes a change asked for in the person's words, as the studio's palette reads it; change_genre plays the whole song in another genre, keeping its form, chords, melody and recordings; mutate, evolve and quick_fix let the critic search; undo, redo, history and go_back.
- Hearing it: listen renders and judges it (the scores, the issues worst first, what earshot hears); play plays it for the person in the studio, from a section or a bar, or stops it; graph says its signal flow in words.
- From a recording: analyze hears its tempo, key, chords, sections and groove; song_like makes a new song on them; remake makes it again in a genre, recognizably (or flips its hook into a new song); sample_song samples it into the song (its whole voice through the song, its phrases, a passage, chops or stabs), and sample_pieces, redraw_pieces and keep_pieces let the person choose the pieces first; extract_groove takes its drums' feel; search_recordings finds recordings anyone may use.
- The person's voice and playing: request_take, then wait_for_take; assess_voice, tune, trim_take, transcribe_take, transcribe_drums; request_pitch_check, then wait_for_pitch_check; phone opens the page a phone plays along on (pads, keys, a turntable).
- Out: save, open, export (WAV, FLAC, ALAC, MP3, AAC, Opus, Vorbis), publish (checks it for release and writes a release kit).
- The studio's chat: wait_for_message, called again whenever it returns, and send_message.
- status and stop follow a running job; install_packs downloads the sample packs; version says which ludwie you drive and whether the person's studio follows it (call it when they say the studio does not show what you did).
- send_feedback passes on what the person says about ludwie (a problem, an idea) to the people who make it, in their words, once they say yes.
- A call whose work takes longer than 45 s (remaking or sampling a long recording, rendering a long song) answers that it is still going instead of waiting on; status says how it goes, and gives its answer once it is done.

guide reads the skills built into ludwie: songs (how to make songs well), remix, setup, and the script, the verdict, the genres and the tools in full. Where the ludwie skills are not installed, read guide songs before the first song. The scores guide; the person's taste decides."
)]
impl ServerHandler for Studio {}

/// the MCP endpoint of a running app (Streamable HTTP)
pub fn http_service(app: Arc<App>, public: bool) -> StreamableHttpService<Studio, LocalSessionManager> {
    let mut config = StreamableHttpServerConfig::default();
    if public {
        config = config.disable_allowed_hosts();
    }
    let base = app.base_url();
    StreamableHttpService::new(
        move || Ok(Studio::new(Backend::Local { app: app.clone(), base: base.clone() })),
        Arc::new(LocalSessionManager::default()),
        config,
    )
}

/// MCP over stdin/stdout (what desktop assistants launch)
pub async fn serve_stdio(b: Backend) -> anyhow::Result<()> {
    use rmcp::ServiceExt;
    let service = Studio::new(b).serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_that_only_look_say_so() {
        let mut read_only: Vec<String> = Studio::tool_router()
            .list_all()
            .into_iter()
            .filter(|t| t.annotations.as_ref().and_then(|a| a.read_only_hint) == Some(true))
            .map(|t| t.name.to_string())
            .collect();
        read_only.sort();
        assert_eq!(
            read_only,
            [
                "analyze",
                "assess_voice",
                "catalog",
                "examples",
                "find_genre",
                "find_sound",
                "get_song",
                "graph",
                "guide",
                "history",
                "script_reference",
                "search_recordings",
                "status",
                "version",
                "wait_for_message",
                "wait_for_pitch_check",
                "wait_for_take"
            ]
        );
    }

    #[test]
    fn the_version_tool_says_which_ludwie_it_drives_and_whether_a_studio_follows_it() {
        let app = App::new(crate::Settings { library: false, ears: false, auto_render: false, ..Default::default() });
        let none = version_said("http://127.0.0.1:7878", true, &crate::http::hello_of(&app));
        let tools = env!("CARGO_PKG_VERSION");
        assert!(
            none.starts_with(&format!("ludwie {tools}: these tools.\nThey drive a session of their own")),
            "{none}"
        );
        assert!(none.contains("No studio follows it now") && none.contains("Stop it and take port 7878"), "{none}");
        // a studio asks for the song as it follows it
        app.studio_asked("0.11.0");
        let follows = version_said("http://127.0.0.1:7878", true, &crate::http::hello_of(&app));
        assert!(follows.contains("A studio follows it (ludwie 0.11.0, which asked for the song 0 s ago)"), "{follows}");
        // a ludwie before 0.11 says nothing of a studio, and is older than these tools
        let old = serde_json::json!({ "name": "ludwie", "version": "0.8.0", "state": 3 });
        let said = version_said("http://127.0.0.1:7878", false, &old);
        assert!(said.contains("They drive the ludwie at http://127.0.0.1:7878, ludwie 0.8.0."), "{said}");
        assert!(said.contains("a ludwie this old does not say") && said.contains("older than these tools"), "{said}");
    }

    /// A sound find_sound finds is told by its name, its kind (a synth preset with the roles it is made for) and what
    /// it is, when ludwie says.
    #[test]
    fn a_sound_found_says_what_kind_of_sound_it_is_and_what_it_is() {
        let s = SoundList {
            drums: vec!["kick".into()],
            synths: vec!["pad".into()],
            instruments: vec!["piano".into()],
            kit: vec!["tr909:bd".into()],
            synth_roles: vec![("pad".into(), vec!["pad".into(), "chords".into()])],
            about: vec![("pad".into(), "a soft, slow pad".into()), ("kick".into(), "a deep kick".into())],
            ..Default::default()
        };
        assert_eq!(sound_line(&s, "pad"), "pad (synth preset, for pad, chords): a soft, slow pad");
        assert_eq!(sound_line(&s, "kick"), "kick (drum voice): a deep kick");
        assert_eq!(sound_line(&s, "piano"), "piano (instrument)");
        assert_eq!(sound_line(&s, "tr909:bd"), "tr909:bd (drum of a kit)");
    }

    #[test]
    fn a_studio_asking_for_the_song_is_said_to_follow_the_ludwie() {
        let app = App::new(crate::Settings { library: false, ears: false, auto_render: false, ..Default::default() });
        let at = crate::spawn(app, std::net::SocketAddr::from(([127, 0, 0, 1], 0)), Default::default()).unwrap();
        let base = format!("http://{at}");
        let hello = || remote_json::<serde_json::Value>(&base, &None, "/api/hello", Duration::from_secs(5)).unwrap();
        assert!(hello()["studio"].is_null(), "no studio has asked");
        remote_get(&base, &None, "/api/state?studio=0.11.0", Duration::from_secs(5)).unwrap();
        assert_eq!(hello()["studio"]["version"], "0.11.0");
    }

    #[test]
    fn a_probe_says_the_version_of_the_ludwie_it_finds_and_an_older_one_is_told_apart() {
        let app = App::new(crate::Settings { library: false, ears: false, auto_render: false, ..Default::default() });
        let at = crate::spawn(app, std::net::SocketAddr::from(([127, 0, 0, 1], 0)), Default::default()).unwrap();
        assert_eq!(probe(&format!("http://{at}"), &None), Probe::Ludwie(env!("CARGO_PKG_VERSION").into()));
        assert!(!older_than_this(env!("CARGO_PKG_VERSION")) && older_than_this("0.2.0") && older_than_this(""));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn arrange_makes_a_reading_that_undoes_as_the_palette_does_a_step_of_its_own() {
        let app = App::new(crate::Settings { library: false, ears: false, auto_render: false, ..Default::default() });
        let song = Command::NewSong {
            genre: "house".into(),
            seed: Some(3),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        };
        assert!(app.command(song).ok);
        let before = app.state().song.unwrap().bpm;
        let studio = Studio::new(Backend::Local { app: app.clone(), base: "http://127.0.0.1:0".into() });
        let reading = |said: &str, commands: Vec<Command>| ludwie_intent::Proposal {
            said: said.into(),
            detail: String::new(),
            commands,
            reading: Default::default(),
            score: 0.9,
        };
        // a change, then a brief read as undo: undo is made, which `together` would refuse
        let faster = ludwie_intent::Answer {
            proposed: vec![reading("tempo 131", vec![Command::SetTempo { bpm: 131.0 }])],
            ..Default::default()
        };
        studio.arranged("faster", faster, None, false).await.unwrap();
        assert_eq!(app.state().song.unwrap().bpm, 131.0);
        let undo = ludwie_intent::Answer { proposed: vec![reading("undo", vec![Command::Undo])], ..Default::default() };
        let said = studio.arranged("take that back", undo, None, false).await.unwrap();
        assert!(said.starts_with("read as: undo"), "{said}");
        assert_eq!(app.state().song.unwrap().bpm, before, "the tempo as it was");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn arrange_makes_the_reading_picked_as_one_change_and_lists_the_others() {
        let app = App::new(crate::Settings { library: false, ears: false, auto_render: false, ..Default::default() });
        let song = Command::NewSong {
            genre: "house".into(),
            seed: Some(3),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        };
        assert!(app.command(song).ok);
        let studio = Studio::new(Backend::Local { app: app.clone(), base: "http://127.0.0.1:0".into() });
        let reading = |said: &str, bpm: f64, score: f32| ludwie_intent::Proposal {
            said: said.into(),
            detail: String::new(),
            commands: vec![Command::SetTempo { bpm }, Command::SetSwing { swing: 0.55 }],
            reading: Default::default(),
            score,
        };
        let answer = ludwie_intent::Answer {
            proposed: vec![reading("tempo 126", 126.0, 0.9), reading("tempo 132", 132.0, 0.6)],
            ..Default::default()
        };
        let brief = "a bit faster and with more swing";
        let said = studio.arranged(brief, answer.clone(), None, false).await.unwrap();
        assert!(said.starts_with("read as: tempo 126 (90% sure)"), "{said}");
        assert!(said.contains("other readings (undo, then arrange with `pick`):\n2. tempo 132"), "{said}");
        let st = app.state();
        assert_eq!((st.song.as_ref().unwrap().bpm, st.undo_label.as_deref()), (126.0, Some(brief)), "one change");
        // another reading picked, after undo
        assert!(app.command(Command::Undo).ok);
        let said = studio.arranged(brief, answer.clone(), Some(2), false).await.unwrap();
        assert!(said.starts_with("read as: tempo 132") && said.contains("1. tempo 126"), "{said}");
        assert_eq!(app.state().song.unwrap().bpm, 132.0);
        // a reading that is not there, and a brief read as nothing
        let none = studio.arranged(brief, answer, Some(3), false).await.unwrap_err();
        assert!(none.contains("there are 2 readings"), "{none}");
        let nothing = studio.arranged("hmm", Default::default(), None, false).await.unwrap_err();
        assert!(nothing.contains("reads no change to the song"), "{nothing}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_call_whose_work_outlasts_it_says_so_and_status_gives_the_answer_once_it_is_done() {
        let app = App::new(crate::Settings { library: false, ears: false, auto_render: false, ..Default::default() });
        let studio = Studio::new(Backend::Local { app, base: "http://127.0.0.1:0".into() });
        // work done within the call answers in it
        let quick = studio.bounded_for(Duration::from_millis(500), "`quick`".into(), async { Ok("done".into()) });
        assert_eq!(quick.await.unwrap(), "done");
        assert!(studio.pending_said().await.is_none(), "nothing goes on");
        // work that goes on: the call says so, and status says how it goes, then gives its answer, once (the work is
        // held until the test lets it go, so that a slow computer cannot finish it within its call)
        let (go, held) = tokio::sync::oneshot::channel::<()>();
        let slow = studio.bounded_for(Duration::from_millis(50), "`remake`".into(), async move {
            let _ = held.await;
            Ok("remade song.mp3 as house".into())
        });
        let said = slow.await.unwrap();
        // the seconds are the wall clock's: a slow computer can let a second pass before the bound is polled
        let seconds = |rest: Option<&str>, until: &str| {
            rest.and_then(|r| r.split_once(until)).is_some_and(|(n, _)| n.parse::<u64>().is_ok())
        };
        assert!(
            seconds(said.strip_prefix("`remake` is still going after "), " s") && said.contains("Call status"),
            "{said}"
        );
        let going = studio.status().await.unwrap();
        assert!(seconds(going.strip_prefix("`remake` is still going ("), " s so far)\nidle"), "{going}");
        go.send(()).unwrap();
        finished(&studio, "`remake`").await;
        let done = studio.status().await.unwrap();
        assert!(done.starts_with("`remake` is done:\nremade song.mp3 as house\n\nidle"), "{done}");
        assert!(!studio.status().await.unwrap().contains("remade"), "given once");
        // and work that fails says why
        let (go, held) = tokio::sync::oneshot::channel::<()>();
        let failing = studio.bounded_for(Duration::from_millis(10), "`analyze`".into(), async move {
            let _ = held.await;
            Err("cannot open song.mp3".into())
        });
        assert!(failing.await.is_ok(), "the call itself answers");
        go.send(()).unwrap();
        finished(&studio, "`analyze`").await;
        let failed = studio.status().await.unwrap();
        assert!(failed.starts_with("`analyze` is done:\nit failed: cannot open song.mp3"), "{failed}");
    }

    /// waits until the work a bounded call left going as `what` has finished, without taking its answer
    async fn finished(studio: &Studio, what: &str) {
        for _ in 0..2000 {
            if studio.pending.lock().unwrap().iter().any(|p| p.what == what && p.task.is_finished()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("{what} did not finish in 10 s");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn two_calls_whose_work_outlasts_them_each_keep_their_answer_for_status() {
        let app = App::new(crate::Settings { library: false, ears: false, auto_render: false, ..Default::default() });
        let studio = Studio::new(Backend::Local { app, base: "http://127.0.0.1:0".into() });
        // each piece of work held until the test lets it go, so that a slow computer cannot finish it within its call
        let work = |answer: &'static str| {
            let (go, held) = tokio::sync::oneshot::channel::<()>();
            let work = async move {
                let _ = held.await;
                Ok::<String, String>(answer.into())
            };
            (go, work)
        };
        let (go_first, first) = work("remade a.mp3");
        let first = studio.bounded_for(Duration::from_millis(20), "`remake`".into(), first);
        assert!(first.await.unwrap().starts_with("`remake` is still going"));
        let (go_second, second) = work("sampled b.mp3");
        let second = studio.bounded_for(Duration::from_millis(20), "`sample_song`".into(), second);
        assert!(second.await.unwrap().starts_with("`sample_song` is still going"));
        go_first.send(()).unwrap();
        finished(&studio, "`remake`").await;
        // the first done, the second still going: both said, in the order they were called
        let one = studio.status().await.unwrap();
        assert!(
            one.starts_with("`remake` is done:\nremade a.mp3\n\n`sample_song` is still going ("),
            "the first answer is kept: {one}"
        );
        go_second.send(()).unwrap();
        finished(&studio, "`sample_song`").await;
        let two = studio.status().await.unwrap();
        assert!(two.starts_with("`sample_song` is done:\nsampled b.mp3\n\nidle"), "{two}");
        assert!(!two.contains("remade"), "each answer given once: {two}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_song_made_past_its_call_comes_in_plain_words_through_status_and_never_in_the_words_of_the_one_before() {
        let app = App::new(crate::Settings { library: false, ears: false, auto_render: false, ..Default::default() });
        let studio = Studio::new(Backend::Local { app: app.clone(), base: "http://127.0.0.1:0".into() });
        let song = |seed| Command::NewSong {
            genre: "house".into(),
            seed: Some(seed),
            bpm: None,
            key: None,
            loops: false,
            sampled: None,
            sample_search: None,
            complexity: None,
        };
        // a song open before, whose words an answer saying the new one is still being made must not give
        assert!(app.command(song(3)).ok);
        let about = Some("read from the brief: house".to_string());
        // the new song held back until it is said to be still going: a wait of nothing races it otherwise, and a quick
        // song is done by the first look where the clock is coarse (Windows'), as it was on CI
        let (release, released) = std::sync::mpsc::channel::<()>();
        let (held, holding) = std::sync::mpsc::channel::<()>();
        let holder = {
            let app = app.clone();
            std::thread::spawn(move || {
                let _session = app.held();
                held.send(()).ok();
                released.recv().ok();
            })
        };
        holding.recv().unwrap();
        let early = studio.made_within(Duration::ZERO, song(4), about, false).await.unwrap();
        release.send(()).ok();
        holder.join().unwrap();
        assert!(early.starts_with("`new_song` is still going") && !early.contains("in plain words"), "{early}");
        for _ in 0..1500 {
            if studio.pending.lock().unwrap().iter().all(|p| p.task.is_finished()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let done = studio.status().await.unwrap();
        assert!(done.starts_with("`new_song` is done:\nin plain words, for the person: "), "{done}");
        assert!(done.contains("read from the brief: house"), "{done}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_assistant_waiting_is_said_to_listen_and_hears_what_the_person_writes() {
        let app = App::new(crate::Settings { library: false, ears: false, auto_render: false, ..Default::default() });
        let studio = Studio::new(Backend::Local { app: app.clone(), base: "http://127.0.0.1:0".into() });
        let args = WaitMessageArgs { after: None, seconds: Some(30) };
        let waiting = tokio::spawn(async move { studio.listen_for("Claude Code".into(), args).await });
        for _ in 0..200 {
            if app.state().chat.listening.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(app.state().chat.listening.as_deref(), Some("Claude Code"), "the studio says it listens");
        // another assistant writes meanwhile: the wait goes on, without changing the state itself
        let other =
            Command::ChatAnswer { text: "and a riser before it".into(), from: Some("Codex".into()), reply_to: None };
        assert!(app.command(other).ok);
        let v = app.version();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(app.version() <= v + 1, "the wait spins: version {} after {v}", app.version());
        assert!(app.command(Command::ChatSay { text: "make the drop hit harder".into() }).ok);
        let heard = waiting.await.unwrap().unwrap();
        assert!(heard.contains("2 (the person): make the drop hit harder") && heard.contains("after: 2"), "{heard}");
        let answer = Command::ChatAnswer {
            text: "a crash on the one".into(),
            from: Some("Claude Code".into()),
            reply_to: Some(2),
        };
        assert!(app.command(answer).ok);
        let said: Vec<(u64, Option<String>, Option<u64>)> =
            app.state().chat.messages.iter().map(|m| (m.id, m.from.clone(), m.reply_to)).collect();
        let (codex, claude) = (Some("Codex".to_string()), Some("Claude Code".to_string()));
        assert_eq!(said, [(1, codex, None), (2, None, None), (3, claude, Some(2))]);
        assert!(app.command(Command::ClearChat).ok);
        assert!(app.state().chat.messages.is_empty());
    }

    #[test]
    fn new_song_names_every_genre() {
        let schema = serde_json::to_value(schemars::schema_for!(NewSongArgs)).unwrap();
        let text = schema["properties"]["genre"]["description"].as_str().unwrap();
        for genre in ludwie::genres::builtin_names() {
            assert!(text.contains(genre), "{genre} is missing from: {text}");
        }
    }

    /// commands a tool of another name sends
    const SENT_BY: [(&str, &str); 7] = [
        ("load", "open"),
        ("render", "listen"),
        ("cancel", "stop"),
        ("set_release", "publish"),
        ("write_kit", "publish"),
        ("chat_listen", "wait_for_message"),
        ("chat_answer", "send_message"),
    ];

    #[test]
    fn every_command_the_studio_sends_an_assistant_can_send_and_the_skill_says_how() {
        let tools = Studio::tool_router().list_all();
        let names: Vec<&str> = tools.iter().map(|t| t.name.as_ref()).collect();
        let raw = tools.iter().find(|t| t.name == "command").and_then(|t| t.description.as_deref()).unwrap_or_default();
        let skill = include_str!("../../../skills/ludwie-songs/references/tools.md");
        for cmd in raw::names() {
            let own = names.contains(&cmd) || SENT_BY.iter().any(|(c, tool)| *c == cmd && names.contains(tool));
            assert!(
                own || raw.contains(&format!("{cmd} {{")),
                "no tool sends {cmd}, and the command tool's description does not name it"
            );
            assert!(skill.contains(&format!("`{cmd}`")), "skills/ludwie-songs/references/tools.md does not name {cmd}");
        }
    }

    /// `status` says which project the song is kept in and whether it has changes not saved, the recent projects, and a
    /// copy a session left without saving with the command that acts on it; nothing of a project before there is a song.
    #[test]
    fn status_says_the_project_the_recent_ones_and_a_copy_left_unsaved() {
        let now = 1_000_000;
        let recent = ludwie_api::RecentProject {
            folder: "/songs/glass-garden".into(),
            title: "Glass Garden".into(),
            genre: "trip_hop".into(),
            seconds: 205.0,
            at: now - 3 * 3600,
        };
        let copy =
            ludwie_api::RecoveryView { title: "Night Bus".into(), at: now - 600, folder: None, copy: "/c".into() };
        let st = State {
            folder: Some("/songs/glass-garden".into()),
            unsaved: true,
            recent: vec![recent],
            recovery: Some(copy),
            ..Default::default()
        };
        let said = project_said(&st, now);
        assert!(said.contains("project: /songs/glass-garden, with changes not saved yet"), "{said}");
        assert!(said.contains("- Glass Garden (trip hop, 3:25) in /songs/glass-garden, 3 hours ago"), "{said}");
        assert!(
            said.contains("a copy of \"Night Bus\" (a song never saved) waits, left without saving 10 minutes ago")
        );
        assert!(said.contains("{\"cmd\": \"recover\", \"keep\": true}"), "{said}");
        let saved = State { folder: Some("/songs/glass-garden".into()), ..Default::default() };
        assert_eq!(project_said(&saved, now), "project: /songs/glass-garden, saved\n");
        assert_eq!(project_said(&State::default(), now), "", "no song, no project");
    }

    #[test]
    fn the_counts_say_their_range() {
        let schema = serde_json::to_value(schemars::schema_for!(EvolveArgs)).unwrap();
        let children = &schema["properties"]["children"];
        assert_eq!((children["minimum"].as_u64(), children["maximum"].as_u64()), (Some(2), Some(32)));
    }
}
