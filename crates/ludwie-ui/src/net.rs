//! Talking to the ludwie server: a long-poll loop on `/api/state?since=N`, commands as JSON POSTs to
//! `/api/command`, the sound list from `/api/sounds`. `ehttp` runs the requests (threads natively, `fetch` on the
//! web) and hands results back through a channel; every arrival requests a repaint. `Backend` hides whether the
//! other side is a real server or the built-in mock.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use eframe::egui;
use ludwie_api::{Command, ExportFormat, RenderView, Reply, SoundList, State, Transport};

use crate::audio::Source;
use crate::keep::Delivery;
use crate::mock::Mock;

/// where the studio gets its state from
#[derive(Clone, Debug, PartialEq)]
pub enum Connection {
    /// a ludwie server at this base URL (`http://127.0.0.1:7878`)
    Server(String),
    /// the built-in demo
    Mock,
}

impl Connection {
    /// `mock` / `demo`, a URL, or `host:port`
    pub fn parse(s: &str) -> Connection {
        let s = s.trim();
        if s.eq_ignore_ascii_case("mock") || s.eq_ignore_ascii_case("demo") {
            return Connection::Mock;
        }
        let url = if s.contains("://") { s.to_string() } else { format!("http://{s}") };
        Connection::Server(url.trim_end_matches('/').to_string())
    }

    /// `server` (argument), else env `LUDWIE_SERVER`, else `http://127.0.0.1:7878`; env `LUDWIE_MOCK=1` (or a
    /// server of `mock`) selects the demo
    #[cfg(not(target_arch = "wasm32"))]
    pub fn native(server: Option<String>) -> Connection {
        let env = |k: &str| std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        if env("LUDWIE_MOCK").is_some_and(|v| v != "0" && !v.eq_ignore_ascii_case("false")) {
            return Connection::Mock;
        }
        let server = server.filter(|s| !s.trim().is_empty()).or_else(|| env("LUDWIE_SERVER"));
        Connection::parse(&server.unwrap_or_else(|| format!("http://127.0.0.1:{}", ludwie_api::DEFAULT_PORT)))
    }

    /// did the page choose a server or the demo itself (`?server=`, `?mock`)? If not, a page with no ludwie behind
    /// it falls back to the demo
    #[cfg(target_arch = "wasm32")]
    pub fn web_chosen() -> bool {
        let search = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
        search
            .trim_start_matches('?')
            .split('&')
            .any(|p| matches!(p.split('=').next(), Some("mock" | "demo" | "server")))
    }

    /// does the page open on the Record window (`?record=<id>`: the link an assistant gives for a take it asks for)?
    #[cfg(target_arch = "wasm32")]
    pub fn web_records() -> bool {
        let search = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
        search.trim_start_matches('?').split('&').any(|p| p.split('=').next() == Some("record"))
    }

    /// the page's own origin; `?mock` selects the demo, `?server=http://host:port` another server
    #[cfg(target_arch = "wasm32")]
    pub fn web() -> Connection {
        let Some(location) = web_sys::window().map(|w| w.location()) else {
            return Connection::Mock;
        };
        let search = location.search().unwrap_or_default();
        for pair in search.trim_start_matches('?').split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            match k {
                "mock" | "demo" => return Connection::Mock,
                "server" if !v.is_empty() => {
                    let v = js_sys::decode_uri_component(v).map(String::from).unwrap_or_else(|_| v.to_string());
                    return Connection::parse(&v);
                }
                _ => {}
            }
        }
        match location.origin() {
            Ok(origin) if origin.starts_with("http") => Connection::Server(origin),
            _ => Connection::Mock,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Connection::Server(url) => url.clone(),
            Connection::Mock => "the built-in demo".into(),
        }
    }
}

pub enum Event {
    State(Box<State>),
    /// the state request failed (server down, wrong address, not a ludwie server)
    PollFailed(String),
    Reply {
        what: String,
        result: Result<Reply, String>,
    },
    /// what was heard in a recording analyzed, as the studio shows it, which comes before the answer to `analyze`
    Listened(Box<ludwie_api::Listened>),
    Sounds(SoundList),
    /// what `/api/hello` says about the server: its name and version ("ludwie 0.1.0"), its version alone (empty
    /// when it does not say), and whether it has ears
    Hello {
        name: String,
        version: String,
        ears: Option<bool>,
    },
    /// the script reference (markdown)
    Reference(Result<String, String>),
    /// the release's artwork as a picture to show, for `ReleaseView.artwork_version`
    Preview {
        version: u64,
        image: Result<egui::ColorImage, String>,
    },
    /// news for the person that no request of theirs asked for: a take played on a phone, say
    Said {
        text: String,
        ok: bool,
    },
    /// the page a phone plays along on was not served, and why
    PhoneRefused(String),
    /// a file asked for to download, made since (`Backend::download`), or why there is none
    Delivered(Result<Delivery, String>),
    /// what the free libraries offered for a search, or why nothing
    Library(Result<Vec<ludwie_api::LibraryHit>, String>),
    /// the studio's actions the palette's words found
    Found(ludwie_intent::Answer),
    /// what a search field's words find among the genres or the sounds, by meaning too
    Searched(ludwie_api::Searched),
    /// a window of the song as it is now (`Backend::window`): the version of the song it is of, where it starts in
    /// seconds and its audio, or why the server has none (the next render is to be waited for)
    Window(Result<(u64, f64, Arc<crate::audio::Pcm>), String>),
    /// the server has no window of the song as it is (409: a track's own sound or the song's length changed, which
    /// the next render plays), unlike a window that failed to come (`Window(Err)`), which may come when asked again
    WindowRefused(String),
    /// what was said to the palette, heard (`Backend::hear`), or why it was not
    Heard(Result<ludwie_api::Heard, String>),
}

/// the `"cmd"` tag of a command ("set_tempo")
/// A window of the song as `/api/window` sends it: the song's version, its first sample and its rate, each 8 bytes
/// little-endian, then its samples, left and right in turn, as 32-bit floats. Its version, where it starts in seconds
/// and its audio.
pub fn window_of(bytes: &[u8]) -> Result<(u64, f64, Arc<crate::audio::Pcm>), String> {
    let word = |i: usize| bytes.get(i * 8..i * 8 + 8).and_then(|b| b.try_into().ok()).map(u64::from_le_bytes);
    let (Some(version), Some(start), Some(rate)) = (word(0), word(1), word(2)) else {
        return Err("a window too short to say what it is".into());
    };
    let samples: Vec<f32> = bytes[24..].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let rate = u32::try_from(rate).ok().filter(|r| *r > 0).ok_or("a window of no sample rate")?;
    let pcm = crate::audio::Pcm { rate, channels: 2, samples };
    Ok((version, start as f64 / f64::from(rate), Arc::new(pcm)))
}

pub fn command_name(cmd: &Command) -> String {
    serde_json::to_value(cmd)
        .ok()
        .and_then(|v| v.get("cmd").and_then(|c| c.as_str()).map(String::from))
        .unwrap_or_else(|| "command".into())
}

/// what sending a recording to listen to is: the reply it answers, the endpoint, and the query naming the file (and
/// the genre and seed of a remake)
fn listen_request(l: &crate::panels::Listen) -> (&'static str, &'static str, String) {
    let name = format!("name={}", query_value(&l.file.name));
    if l.sample {
        let how = l.how.as_deref().map_or_else(String::new, |h| format!("&how={}", query_value(h)));
        let sections = match l.sections.is_empty() {
            true => String::new(),
            false => format!("&sections={}", query_value(&l.sections.join(","))),
        };
        let every = l.every.as_deref().map_or_else(String::new, |e| format!("&every={}", query_value(e)));
        let span = span_query(l.span);
        return ("sample_song", "/api/sample", format!("{name}{how}{sections}{every}{span}"));
    }
    if l.groove {
        return ("extract_groove", "/api/groove", name);
    }
    match &l.remake {
        // the Add a recording window's, answered to it, as the demo's engine answers it (`Listen::what`)
        None if l.recording => ("hear_recording", "/api/analyze", name),
        None => ("analyze", "/api/analyze", name),
        Some((genre, seed)) => {
            let seed = seed.map_or_else(String::new, |s| format!("&seed={s}"));
            let flip = if l.flip { "&flip=true" } else { "" };
            let rebuild = if l.rebuild { "&rebuild=true" } else { "" };
            let ticket = l.ticket.map_or_else(String::new, |t| format!("&ticket={t}"));
            ("remake", "/api/remake", format!("{name}&genre={}{seed}{flip}{rebuild}{ticket}", query_value(genre)))
        }
    }
}

/// the span of a recording chosen by hand in a request's query: `&start=..&end=..`, in seconds; nothing without one
fn span_query(span: Option<(f64, f64)>) -> String {
    span.map_or_else(String::new, |(from, to)| format!("&start={from:.3}&end={to:.3}"))
}

/// a recording to listen to as the demo's engine takes it, which listens to it as the app does (`listen_request`)
fn demo_listen(l: &crate::panels::Listen) -> ludwie_api::Listen {
    use ludwie_api::Listen;
    let name = l.file.name.clone();
    if l.sample {
        return Listen::SampleSong {
            name,
            found: l.found.clone(),
            how: l.how.clone(),
            sections: l.sections.clone(),
            every: l.every.clone(),
            span: l.span.map(|(from, to)| [from, to]),
        };
    }
    if l.groove {
        return Listen::ExtractGroove { name };
    }
    match &l.remake {
        None => Listen::Analyze { name, recording: l.recording },
        Some((genre, seed)) => Listen::Remake {
            name,
            genre: Some(genre.clone()),
            seed: *seed,
            flip: l.flip,
            rebuild: l.rebuild,
            ticket: l.ticket,
        },
    }
}

/// text as a value in a URL's query: letters, digits and `-_.~` as they are, every other byte as %XX
fn query_value(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub struct Remote {
    base: String,
    ctx: egui::Context,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    polling: bool,
    since: Option<u64>,
    retry_at: Option<f64>,
    failures: u32,
    sounds_requested: bool,
    /// after `install_packs`: Some(false) until its job is seen running, Some(true) until it ends, when the sound list
    /// is fetched again
    sounds_after_install: Option<bool>,
    /// the last state said the ears were loading: `/api/hello` is asked again when they are done
    ears_loading: bool,
}

impl Remote {
    fn new(base: String, ctx: &egui::Context) -> Remote {
        let (tx, rx) = channel();
        Remote {
            base,
            ctx: ctx.clone(),
            tx,
            rx,
            polling: false,
            since: None,
            retry_at: None,
            failures: 0,
            sounds_requested: false,
            sounds_after_install: None,
            ears_loading: false,
        }
    }

    pub fn url(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            path.to_string()
        } else if path.starts_with('/') {
            format!("{}{path}", self.base)
        } else {
            format!("{}/{path}", self.base)
        }
    }

    fn deliver(tx: &Sender<Event>, ctx: &egui::Context, ev: Event) {
        let _ = tx.send(ev);
        ctx.request_repaint();
    }

    fn poll_state(&mut self) {
        self.polling = true;
        // the studio says which it is, so that an assistant can tell the person sees what it changes (`version`)
        let studio = env!("CARGO_PKG_VERSION");
        let url = match self.since {
            Some(v) => self.url(&format!("/api/state?since={v}&studio={studio}")),
            None => self.url(&format!("/api/state?studio={studio}")),
        };
        let mut request = ehttp::Request::get(&url);
        request.timeout = Some(Duration::from_secs(45));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(request, move |res| {
            let ev = match res {
                Ok(r) if r.ok => match serde_json::from_slice::<State>(&r.bytes) {
                    Ok(s) => Event::State(Box::new(s)),
                    Err(e) => Event::PollFailed(format!("{url} did not answer with a ludwie state ({e})")),
                },
                Ok(r) => Event::PollFailed(format!("{url} answered {} {}", r.status, r.status_text)),
                Err(e) => Event::PollFailed(e),
            };
            Self::deliver(&tx, &ctx, ev);
        });
    }

    /// a window of the song as it is now, `secs` long from `from` seconds (the live mix), as `Event::Window`
    pub fn fetch_window(&self, from: f64, secs: f64) {
        let url = self.url(&format!("/api/window?from={from:.4}&secs={secs:.4}"));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(ehttp::Request::get(&url), move |res| {
            let said = |r: &ehttp::Response| {
                r.text().map_or_else(|| format!("{} {}", r.status, r.status_text), str::to_string)
            };
            let ev = match res {
                Ok(r) if r.ok => Event::Window(window_of(&r.bytes)),
                Ok(r) if r.status == 409 => Event::WindowRefused(said(&r)),
                Ok(r) => Event::Window(Err(said(&r))),
                Err(e) => Event::Window(Err(e)),
            };
            Self::deliver(&tx, &ctx, ev);
        });
    }

    fn fetch_hello(&self) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(ehttp::Request::get(self.url("/api/hello")), move |res| {
            if let Ok(r) = res
                && r.ok
                && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&r.bytes)
            {
                let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("ludwie");
                let version = v.get("version").and_then(|x| x.as_str()).unwrap_or("");
                let ears = v.get("ears").and_then(|x| x.as_bool());
                let hello = Event::Hello { name: format!("{name} {version}"), version: version.to_string(), ears };
                Self::deliver(&tx, &ctx, hello);
            }
        });
    }

    fn fetch_reference(&self) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(ehttp::Request::get(self.url("/api/reference")), move |res| {
            let result = match res {
                Ok(r) if r.ok => Ok(String::from_utf8_lossy(&r.bytes).into_owned()),
                Ok(r) => Err(format!("/api/reference answered {} {}", r.status, r.status_text)),
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Reference(result));
        });
    }

    fn fetch_sounds(&mut self) {
        self.sounds_requested = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(ehttp::Request::get(self.url("/api/sounds")), move |res| {
            if let Ok(r) = res
                && r.ok
                && let Ok(list) = serde_json::from_slice::<SoundList>(&r.bytes)
            {
                Self::deliver(&tx, &ctx, Event::Sounds(list));
            }
        });
    }

    fn upload_artwork(&mut self, bytes: Vec<u8>) {
        let mut request = ehttp::Request::post(self.url("/api/release/artwork"), bytes);
        request.headers =
            ehttp::Headers::new(&[("Accept", "application/json"), ("Content-Type", "application/octet-stream")]);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(request, move |res| {
            let result = match res {
                Ok(r) => {
                    serde_json::from_slice::<Reply>(&r.bytes).map_err(|_| format!("{} {}", r.status, r.status_text))
                }
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Reply { what: "artwork".into(), result });
        });
    }

    fn upload_take(&mut self, wav: Vec<u8>, query: &str, what: &'static str) {
        let mut request = ehttp::Request::post(self.url(&format!("/api/takes?{query}")), wav);
        request.headers = ehttp::Headers::new(&[("Accept", "application/json"), ("Content-Type", "audio/wav")]);
        request.timeout = Some(Duration::from_secs(300));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(request, move |res| {
            let result = match res {
                Ok(r) => {
                    serde_json::from_slice::<Reply>(&r.bytes).map_err(|_| format!("{} {}", r.status, r.status_text))
                }
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Reply { what: what.into(), result });
        });
    }

    /// a project to open, the zip itself, named `name`
    fn upload_project(&mut self, name: &str, zip: Vec<u8>) {
        let url = self.url(&format!("/api/project?name={}", query_value(name)));
        let mut request = ehttp::Request::post(url, zip);
        request.headers = ehttp::Headers::new(&[("Accept", "application/json"), ("Content-Type", "application/zip")]);
        request.timeout = Some(Duration::from_secs(300));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(request, move |res| {
            let result = match res {
                Ok(r) => {
                    serde_json::from_slice::<Reply>(&r.bytes).map_err(|_| format!("{} {}", r.status, r.status_text))
                }
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Reply { what: "open".into(), result });
        });
    }

    /// a recording to listen to or remake, the file itself, to `/api/analyze` or `/api/remake` with `query`
    fn listen(&mut self, bytes: Vec<u8>, path: &str, query: &str, what: &'static str) {
        let mut request = ehttp::Request::post(self.url(&format!("{path}?{query}")), bytes);
        request.headers =
            ehttp::Headers::new(&[("Accept", "application/json"), ("Content-Type", "application/octet-stream")]);
        request.timeout = Some(Duration::from_secs(300));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(request, move |res| {
            // an answer to `analyze` says what was heard besides; the others are replies alone
            let result = match res {
                Ok(r) => serde_json::from_slice::<ludwie_api::Analyzed>(&r.bytes)
                    .map_err(|_| format!("{} {}", r.status, r.status_text)),
                Err(e) => Err(e),
            };
            let result = result.map(|a| {
                if let Some(heard) = a.heard {
                    Self::deliver(&tx, &ctx, Event::Listened(Box::new(heard)));
                }
                a.reply
            });
            Self::deliver(&tx, &ctx, Event::Reply { what: what.into(), result });
        });
    }

    /// starts the agent `agent` (of `CHAT_AGENTS`) for the chat, or stops the one running
    fn chat_agent(&self, agent: Option<String>) {
        let url = self.url("/api/chat/agent");
        let mut request = match agent {
            Some(agent) => {
                let body = serde_json::to_vec(&ludwie_api::StartAgent { agent }).unwrap_or_default();
                ehttp::Request::post(url, body)
            }
            None => ehttp::Request::delete(&url),
        };
        request.headers = ehttp::Headers::new(&[("Accept", "application/json"), ("Content-Type", "application/json")]);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(request, move |res| {
            let result = match res {
                Ok(r) => {
                    serde_json::from_slice::<Reply>(&r.bytes).map_err(|_| format!("{} {}", r.status, r.status_text))
                }
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Reply { what: "chat_agent".into(), result });
        });
    }

    /// the page a phone plays along on: served (`on`), or stopped; the page itself comes with the state
    fn phone(&self, on: bool) {
        let url = self.url("/api/phone");
        let request = if on { ehttp::Request::post(url, Vec::new()) } else { ehttp::Request::delete(&url) };
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(request, move |res| {
            let refused = match res {
                Ok(r) if r.ok => return,
                Ok(r) => {
                    let text = String::from_utf8_lossy(&r.bytes).trim().to_string();
                    if text.is_empty() { format!("{} {}", r.status, r.status_text) } else { text }
                }
                Err(e) => e,
            };
            Self::deliver(&tx, &ctx, Event::PhoneRefused(refused));
        });
    }

    /// where the song is, for a phone playing along
    fn transport(&self, t: Transport) {
        let mut request = ehttp::Request::post(self.url("/api/transport"), serde_json::to_vec(&t).unwrap_or_default());
        request.headers = ehttp::Headers::new(&[("Content-Type", "application/json")]);
        ehttp::fetch(request, |_| {});
    }

    /// the studio's actions `q` finds, by name and by meaning (an old ludwie without `/api/find` answers nothing,
    /// and the palette keeps finding them by name itself)
    fn find(&self, q: &str, limit: usize) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let url = self.url(&format!("/api/find?q={}&limit={limit}", query_value(q)));
        ehttp::fetch(ehttp::Request::get(url), move |res| {
            if let Ok(r) = res
                && r.ok
                && let Ok(answer) = serde_json::from_slice::<ludwie_intent::Answer>(&r.bytes)
            {
                Self::deliver(&tx, &ctx, Event::Found(answer));
            }
        });
    }

    /// what a search field's words find among the genres or the sounds, by meaning too (an old ludwie without
    /// `/api/search` answers nothing, and the field finds them by its words alone)
    fn search(&self, among: &str, q: &str) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let url = self.url(&format!("/api/search?among={among}&q={}&limit=40", query_value(q)));
        ehttp::fetch(ehttp::Request::get(url), move |res| {
            if let Ok(r) = res
                && r.ok
                && let Ok(found) = serde_json::from_slice::<ludwie_api::Searched>(&r.bytes)
            {
                Self::deliver(&tx, &ctx, Event::Searched(found));
            }
        });
    }

    /// what was said to the palette, the WAV file of it, for the server to hear (an old ludwie without `/api/hear`
    /// cannot)
    fn hear(&self, wav: Vec<u8>) {
        let mut request = ehttp::Request::post(self.url("/api/hear"), wav);
        request.headers = ehttp::Headers::new(&[("Accept", "application/json"), ("Content-Type", "audio/wav")]);
        // the first time, the speech model downloads
        request.timeout = Some(Duration::from_secs(120));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(request, move |res| {
            let heard = match res {
                Ok(r) if r.ok => serde_json::from_slice(&r.bytes).map_err(|e| format!("what ludwie heard: {e}")),
                Ok(r) if r.status == 404 => Err("this ludwie cannot hear what is said: update it".into()),
                Ok(r) if !r.bytes.is_empty() => Err(String::from_utf8_lossy(&r.bytes).trim().to_string()),
                Ok(r) => Err(format!("{} {}", r.status, r.status_text)),
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Heard(heard));
        });
    }

    fn search_library(&self, q: &str) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let url = self.url(&format!("/api/library/search?q={}", query_value(q)));
        ehttp::fetch(ehttp::Request::get(url), move |res| {
            let hits = match res {
                Ok(r) if r.ok => serde_json::from_slice(&r.bytes).map_err(|e| format!("the search's answer: {e}")),
                Ok(r) if !r.bytes.is_empty() => Err(String::from_utf8_lossy(&r.bytes).trim().to_string()),
                Ok(r) => Err(format!("{} {}", r.status, r.status_text)),
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Library(hits));
        });
    }

    /// the song as a project file (`GET /api/project`), named `name` and `.ludwie`, as `Event::Delivered`; what stayed
    /// out of it (Apple loops, a pack's sounds) comes first as `Event::Said`
    fn fetch_project(&self, name: &str) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let file = format!("{name}.{}", ludwie_api::PROJECT_EXTENSION);
        ehttp::fetch(ehttp::Request::get(self.url("/api/project")), move |res| {
            let delivered = match res {
                Ok(r) if r.ok => {
                    if let Some(note) = r.headers.get("x-ludwie-note") {
                        Self::deliver(&tx, &ctx, Event::Said { text: note.to_string(), ok: true });
                    }
                    Ok(Delivery::Bytes { name: file, mime: "application/octet-stream".into(), bytes: r.bytes })
                }
                Ok(r) => match String::from_utf8_lossy(&r.bytes).trim() {
                    "" => Err(format!("{} {}", r.status, r.status_text)),
                    why => Err(why.to_string()),
                },
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Delivered(delivered));
        });
    }

    /// the file at `url` (ludwie's own address for it), fetched and handed over as `file` to be saved where the
    /// person chooses (`Event::Delivered`), as a project file is: the app saves what it is given rather than leaving it
    /// to a browser
    #[cfg(not(target_arch = "wasm32"))]
    fn fetch_file(&self, url: String, file: String) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(ehttp::Request::get(url), move |res| {
            let delivered = match res {
                Ok(r) if r.ok => {
                    Ok(Delivery::Bytes { name: file, mime: "application/octet-stream".into(), bytes: r.bytes })
                }
                Ok(r) => match String::from_utf8_lossy(&r.bytes).trim() {
                    "" => Err(format!("{} {}", r.status, r.status_text)),
                    why => Err(why.to_string()),
                },
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Delivered(delivered));
        });
    }

    fn fetch_preview(&self, version: u64) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let url = self.url(&format!("/api/release/preview.png?v={version}"));
        ehttp::fetch(ehttp::Request::get(url), move |res| {
            let image = match res {
                Ok(r) if r.ok => png_image(&r.bytes),
                Ok(r) => Err(format!("{} {}", r.status, r.status_text)),
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Preview { version, image });
        });
    }

    fn send(&mut self, cmd: &Command) {
        if matches!(cmd, Command::InstallPacks { .. }) {
            self.sounds_after_install = Some(false);
        }
        let what = command_name(cmd);
        let body = serde_json::to_vec(cmd).unwrap_or_default();
        let mut request = ehttp::Request::post(self.url("/api/command"), body);
        request.headers = ehttp::Headers::new(&[("Accept", "application/json"), ("Content-Type", "application/json")]);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        ehttp::fetch(request, move |res| {
            let result = match res {
                Ok(r) => match serde_json::from_slice::<Reply>(&r.bytes) {
                    Ok(reply) => Ok(reply),
                    Err(_) if !r.ok => {
                        let text = String::from_utf8_lossy(&r.bytes);
                        let text: String = text.trim().chars().take(300).collect();
                        Err(format!(
                            "{} {}{}",
                            r.status,
                            r.status_text,
                            if text.is_empty() { String::new() } else { format!(": {text}") }
                        ))
                    }
                    Err(e) => Err(format!("unexpected answer: {e}")),
                },
                Err(e) => Err(e),
            };
            Self::deliver(&tx, &ctx, Event::Reply { what, result });
        });
    }

    fn update(&mut self, now: f64) -> Vec<Event> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            match &ev {
                Event::State(s) => {
                    self.polling = false;
                    self.since = Some(s.version);
                    self.failures = 0;
                    self.retry_at = None;
                    if !self.sounds_requested {
                        self.fetch_sounds();
                        self.fetch_hello();
                    } else if self.ears_loading && !s.ears_loading {
                        self.fetch_hello();
                    }
                    self.ears_loading = s.ears_loading;
                    match (self.sounds_after_install, s.busy.is_some()) {
                        (Some(false), true) => self.sounds_after_install = Some(true),
                        (Some(true), false) => {
                            self.sounds_after_install = None;
                            self.fetch_sounds();
                        }
                        _ => {}
                    }
                }
                Event::PollFailed(_) => {
                    self.polling = false;
                    self.failures += 1;
                    self.since = None;
                    // a restarted server may have new sounds and settings
                    self.sounds_requested = false;
                    self.retry_at = Some(now + [1.0, 2.0, 3.0, 5.0][(self.failures as usize - 1).min(3)]);
                }
                _ => {}
            }
            out.push(ev);
        }
        if !self.polling && self.retry_at.is_none_or(|t| now >= t) {
            self.retry_at = None;
            self.poll_state();
        }
        out
    }
}

pub enum Backend {
    Remote(Remote),
    Mock(Box<Mock>),
}

impl Backend {
    pub fn new(connection: &Connection, ctx: &egui::Context) -> Backend {
        match connection {
            Connection::Server(url) => Backend::Remote(Remote::new(url.clone(), ctx)),
            Connection::Mock => Backend::Mock(Box::new(Mock::new(Some(ctx.clone())))),
        }
    }

    pub fn is_mock(&self) -> bool {
        matches!(self, Backend::Mock(_))
    }

    pub fn label(&self) -> String {
        match self {
            Backend::Remote(r) => r.base.clone(),
            Backend::Mock(_) => "the built-in demo".into(),
        }
    }

    pub fn send(&mut self, cmd: &Command) {
        match self {
            Backend::Remote(r) => r.send(cmd),
            Backend::Mock(m) => m.send(cmd.clone()),
        }
    }

    /// where the playhead is, in seconds, and whether the song plays: the demo's engine previews an edit there, or
    /// plays an edit to the mix by windows while the song plays
    pub fn playhead(&mut self, secs: f64, playing: bool) {
        if let Backend::Mock(m) = self {
            m.playhead(secs, playing);
        }
    }

    /// new events; keeps the long-poll running (or steps the mock's jobs)
    pub fn update(&mut self, now: f64) -> Vec<Event> {
        match self {
            Backend::Remote(r) => r.update(now),
            Backend::Mock(m) => m.update(now),
        }
    }

    /// open a project the demo saved, the zip itself, named `name`: ludwie unpacks it into a song folder of its own
    /// (the answer arrives as a reply to "open")
    pub fn open_project(&mut self, name: &str, zip: Vec<u8>) {
        match self {
            Backend::Remote(r) => r.upload_project(name, zip),
            Backend::Mock(m) => m.listen(ludwie_api::Listen::OpenProject { name: name.to_string() }, &zip),
        }
    }

    /// send the release's artwork, the file itself (the answer arrives as a reply to "artwork")
    pub fn upload_artwork(&mut self, bytes: Vec<u8>) {
        match self {
            Backend::Remote(r) => r.upload_artwork(bytes),
            Backend::Mock(m) => m.set_artwork(bytes),
        }
    }

    /// Sends a take, the file itself, to play from the start of its section, for the take request it answers if one
    /// asked for it. The answer arrives as a reply to "take", or to "add_recording" for one the Add a recording window
    /// added (`recording`). A recording a free library offered carries its record (`found`), which the demo's engine
    /// credits it by; a ludwie adds those by their id instead.
    pub fn upload_take(&mut self, t: crate::panels::record::Upload, recording: bool) {
        let crate::panels::record::Upload { wav, from, name, role, request, file, found, span } = t;
        let mut query = format!("from={}&role={}", query_value(&from), query_value(&role));
        if let Some(name) = &name {
            query.push_str(&format!("&name={}", query_value(name)));
        }
        if let Some(id) = request {
            query.push_str(&format!("&request={id}"));
        }
        if let Some(file) = &file {
            query.push_str(&format!("&file={}", query_value(file)));
        }
        query.push_str(&span_query(span));
        let what = if recording { "add_recording" } else { "take" };
        match self {
            Backend::Remote(r) => r.upload_take(wav, &query, what),
            // the demo's engine keeps it in memory, as the app keeps it with the song
            Backend::Mock(m) => {
                // the file's own name says its kind; without one, its bytes do, as ludwie reads them
                let take = ludwie_api::Listen::Take {
                    name: file.unwrap_or_else(|| "the take".into()),
                    from,
                    track: name,
                    role,
                    recording,
                    found,
                    span: span.map(|(from, to)| [from, to]),
                };
                m.listen(take, &wav)
            }
        }
    }

    /// Sends a recording held, the file itself, for the auto-sampler's pieces of it of `kinds` (every kind it holds,
    /// when none; the answer arrives as a reply to "sample_pieces", the pieces in the state).
    /// (`found`: the library's record of it, when a free library offered it, which the demo's engine credits the
    /// pieces kept by; a ludwie samples those by their id)
    /// With `span`, the pieces of the span of it the person chose, from where to where in seconds.
    pub fn offer_pieces(
        &mut self,
        bytes: Vec<u8>,
        name: &str,
        found: Option<serde_json::Value>,
        kinds: Vec<String>,
        span: Option<(f64, f64)>,
    ) {
        match self {
            Backend::Remote(r) => {
                let kinds = if kinds.is_empty() { String::new() } else { format!("&kinds={}", kinds.join(",")) };
                let query = format!("name={}&count=4{kinds}{}", query_value(name), span_query(span));
                r.listen(bytes, "/api/sample/pieces", &query, "sample_pieces")
            }
            Backend::Mock(m) => {
                let (name, span) = (name.to_string(), span.map(|(from, to)| [from, to]));
                let offer = ludwie_api::Listen::SamplePieces { name, seed: None, count: Some(4), found, kinds, span };
                m.listen(offer, &bytes)
            }
        }
    }

    /// what the free libraries offer for `q` (the answer arrives as `Event::Library`): a ludwie searches them, the
    /// demo asks ludwie's site
    pub fn search_library(&mut self, q: &str) {
        match self {
            Backend::Remote(r) => r.search_library(q),
            Backend::Mock(m) => m.search_library(q),
        }
    }

    /// Asks which of the studio's actions `q` finds, by name and by meaning (the answer arrives as `Event::Found`).
    pub fn find(&mut self, q: &str, limit: usize) {
        match self {
            Backend::Remote(r) => r.find(q, limit),
            Backend::Mock(m) => m.find(q, limit),
        }
    }

    /// Asks what a search field's words find among the genres or the sounds (`among`), by meaning too (the answer
    /// arrives as `Event::Searched`).
    pub fn search(&mut self, among: &str, q: &str) {
        match self {
            Backend::Remote(r) => r.search(among, q),
            Backend::Mock(m) => m.search(among, q),
        }
    }

    /// whether what is said to the palette can be heard: by a server, and by the demo in the app, not in a page
    pub fn can_hear(&self) -> bool {
        matches!(self, Backend::Remote(_)) || cfg!(not(target_arch = "wasm32"))
    }

    /// Sends what was said to the palette, the WAV file of it, to be heard (the answer arrives as `Event::Heard`).
    pub fn hear(&mut self, wav: Vec<u8>) {
        match self {
            Backend::Remote(r) => r.hear(wav),
            Backend::Mock(m) => m.hear(wav),
        }
    }

    /// Sends the answers to pitch check `id`, sung from its first beat (the answer arrives as a reply to "pitch_check").
    pub fn upload_pitch_check(&mut self, wav: Vec<u8>, id: u64) {
        match self {
            Backend::Remote(r) => r.listen(wav, "/api/pitch-check", &format!("id={id}"), "pitch_check"),
            Backend::Mock(m) => m.listen(ludwie_api::Listen::PitchCheck { id }, &wav),
        }
    }

    /// Sends a recording chosen on this computer, the file itself, to be listened to, remade or sampled (the answer
    /// arrives as a reply to "analyze", "remake" or "sample_song").
    pub fn listen(&mut self, l: &crate::panels::Listen) {
        match self {
            Backend::Remote(r) => {
                let (what, path, query) = listen_request(l);
                r.listen(l.file.bytes.clone(), path, &query, what)
            }
            // the demo's engine listens to the file itself, as the app does
            Backend::Mock(m) => m.listen(demo_listen(l), &l.file.bytes),
        }
    }

    /// starts an agent for the chat (`Some`, of `CHAT_AGENTS`) or stops it: ludwie runs it, and the demo has none
    /// to offer (its state says it starts none); whether it was asked
    pub fn chat_agent(&mut self, agent: Option<String>) -> bool {
        match self {
            Backend::Remote(r) => {
                r.chat_agent(agent);
                true
            }
            Backend::Mock(_) => false,
        }
    }

    /// the page a phone plays along on, served or stopped
    pub fn phone(&mut self, on: bool) {
        match self {
            Backend::Remote(r) => r.phone(on),
            Backend::Mock(m) => m.phone(on),
        }
    }

    /// where the song is, while a phone plays along
    pub fn transport(&mut self, t: Transport) {
        match self {
            Backend::Remote(r) => r.transport(t),
            Backend::Mock(m) => m.transport(t),
        }
    }

    /// The song as a project file named `name` (and `.ludwie`), to save: ludwie packs it (`GET /api/project`), the
    /// demo's engine makes it. It arrives as `Event::Delivered`, with what stayed out of it as `Event::Said` first.
    /// In the app, the file at ludwie's `path` (an export of the song, a track's stem), fetched and saved where the
    /// person chooses, named `file`; false where a browser downloads it itself (the web studio, the demo)
    pub fn save_file(&mut self, path: &str, file: &str) -> bool {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Backend::Remote(r) => {
                r.fetch_file(r.url(path), file.to_string());
                true
            }
            _ => {
                let _ = (path, file);
                false
            }
        }
    }

    pub fn project_file(&mut self, name: &str) -> Result<(), String> {
        match self {
            Backend::Remote(r) => {
                r.fetch_project(name);
                Ok(())
            }
            Backend::Mock(m) => m.download(0, name, Some(crate::mock::PROJECT)),
        }
    }

    /// ask for the artwork as a picture to show (arrives as `Event::Preview`): the server's, or the demo's engine's
    pub fn fetch_preview(&mut self, version: u64) {
        match self {
            Backend::Remote(r) => r.fetch_preview(version),
            Backend::Mock(m) => m.preview(version),
        }
    }

    /// ask for the script reference (arrives as `Event::Reference`)
    pub fn fetch_reference(&mut self) {
        match self {
            Backend::Remote(r) => r.fetch_reference(),
            Backend::Mock(m) => m.reference(),
        }
    }

    /// poll at once instead of waiting for the next retry
    pub fn retry(&mut self) {
        if let Backend::Remote(r) = self
            && !r.polling
        {
            r.retry_at = None;
        }
    }

    /// Asks for a window of the song as it is now (the live mix), `secs` long from `from` seconds, which comes as
    /// `Event::Window` (or `Event::WindowRefused`), from the server or the demo's engine.
    pub fn window(&mut self, from: f64, secs: f64) {
        match self {
            Backend::Remote(r) => r.fetch_window(from, secs),
            Backend::Mock(m) => m.window(from, secs),
        }
    }

    /// seconds until the next automatic retry while the server is unreachable
    pub fn retry_in(&self, now: f64) -> Option<f64> {
        match self {
            Backend::Remote(r) => r.retry_at.map(|t| (t - now).max(0.0)),
            Backend::Mock(_) => None,
        }
    }

    /// how soon the backend wants another frame without any input (mock jobs, retries)
    pub fn next_wake(&self, now: f64) -> Option<f64> {
        match self {
            Backend::Remote(r) => r.retry_at.map(|t| (t - now).max(0.05)),
            Backend::Mock(m) => m.busy().then_some(0.03),
        }
    }

    /// what the player should load for a render
    pub fn audio(&self, render: &RenderView) -> Option<Source> {
        match self {
            Backend::Remote(r) => {
                #[cfg(target_arch = "wasm32")]
                let url = render.url.clone();
                #[cfg(not(target_arch = "wasm32"))]
                let url = match render.url.strip_suffix(".mp3") {
                    Some(stem) => format!("{stem}.wav"),
                    None => render.url.clone(),
                };
                Some(Source::Url(r.url(&url)))
            }
            Backend::Mock(m) => m.audio(render.version).map(Source::Pcm),
        }
    }
    /// What downloading the song as rendered in `render` hands over, named `name` and its extension, in `format` (a
    /// spec of `exports`) when one is asked for: a server's file, else its MP3, else its WAV, else the audio the player
    /// plays. The demo makes the file in its engine, which hands it over later as `Event::Delivered`: None.
    pub fn download(
        &mut self,
        render: &RenderView,
        exports: &[ExportFormat],
        name: &str,
        format: Option<&str>,
    ) -> Result<Option<Delivery>, String> {
        let asked = format.and_then(|s| exports.iter().find(|f| f.spec == s && f.unavailable.is_none()));
        match self {
            Backend::Mock(m) => m.download(render.version, name, format).map(|()| None),
            Backend::Remote(r) if format == Some(crate::mock::PROJECT) => {
                r.fetch_project(name);
                Ok(None)
            }
            Backend::Remote(r) => Ok(Some(match asked.or_else(|| download_format(exports)) {
                Some(f) => {
                    let file = format!("{name}.{}", f.extension);
                    let url = r.url(&format!("/api/export/{}/{file}?format={}", render.version, f.spec));
                    Delivery::Url { name: file, url }
                }
                None => {
                    let extension = render.url.rsplit_once('.').map_or("mp3", |(_, e)| e);
                    Delivery::Url { name: format!("{name}.{extension}"), url: r.url(&render.url) }
                }
            })),
        }
    }
}

/// a PNG (the artwork's preview) as a picture egui shows
pub(crate) fn png_image(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let rgba = img.into_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// the format a download is in: MP3, which plays anywhere, else WAV, of those this machine can write
fn download_format(exports: &[ExportFormat]) -> Option<&ExportFormat> {
    ["mp3", "wav"].iter().find_map(|ext| exports.iter().find(|f| f.extension == *ext && f.unavailable.is_none()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::Listen;
    use crate::pick::Picked;

    /// the file the demo's engine makes of `render` for a download, in `format`, once it hands it over
    fn delivered(
        backend: &mut Backend,
        render: &RenderView,
        exports: &[ExportFormat],
        format: Option<&str>,
    ) -> Delivery {
        let made = backend.download(render, exports, "glass-garden", format);
        assert!(matches!(made, Ok(None)), "the demo's engine makes the file");
        let (mut now, t0) = (1000.0, std::time::Instant::now());
        while t0.elapsed() < Duration::from_secs(60) {
            now += 0.05;
            for ev in backend.update(now) {
                if let Event::Delivered(file) = ev {
                    return file.expect("a file");
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the demo's engine made no file")
    }

    #[test]
    fn the_demo_hands_over_its_render_as_a_flac_named_after_the_song_or_in_the_format_asked_for() {
        let mut backend = Backend::Mock(Box::new(Mock::new(None)));
        let (mut now, mut render, mut exports, t0) = (0.0, None, Vec::new(), std::time::Instant::now());
        // the demo's engine renders on a thread of its own
        while render.is_none() && t0.elapsed() < Duration::from_secs(180) {
            now += 0.05;
            for ev in backend.update(now) {
                if let Event::State(s) = ev {
                    exports = s.exports.clone();
                    render = render.or(s.render.filter(|r| r.url != ludwie_api::PREVIEW_URL));
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let render = render.expect("the demo renders its song");
        assert!(exports.iter().any(|f| f.spec == crate::mock::DOWNLOAD && f.unavailable.is_none()), "{exports:?}");
        let Delivery::Bytes { name, mime, bytes } = delivered(&mut backend, &render, &exports, None) else {
            panic!("the demo hands over bytes")
        };
        assert_eq!((name.as_str(), mime.as_str(), &bytes[..4]), ("glass-garden.flac", "audio/flac", &b"fLaC"[..]));
        let Backend::Mock(m) = &backend else { unreachable!() };
        let wav = m.audio(render.version).unwrap().samples.len() * 2 * 44_100 / 48_000;
        assert!(bytes.len() < wav * 85 / 100, "{} bytes, where a 16-bit WAV takes {wav}", bytes.len());
        let Delivery::Bytes { name, bytes, .. } = delivered(&mut backend, &render, &exports, Some("mp3:192")) else {
            panic!("the demo hands over bytes")
        };
        assert_eq!(name, "glass-garden.mp3");
        assert!(bytes.starts_with(b"ID3") || (bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0), "an MP3");
        let project = delivered(&mut backend, &render, &exports, Some(crate::mock::PROJECT));
        let Delivery::Bytes { name, mime, bytes } = project else { panic!("the demo hands over bytes") };
        // a zip by a name of its own, which a browser keeps whole (Safari unpacks a `.zip`)
        assert_eq!((name.as_str(), mime.as_str()), ("glass-garden.ludwie", "application/octet-stream"));
        let songs = std::env::temp_dir().join(format!("ludwie-ui-project-{}", std::process::id()));
        let dir = ludwie::song::unpack_project(&bytes, &name, &songs).expect("a project ludwie opens");
        assert!(ludwie::song::read_blueprint(&dir.join("blueprint.json")).is_ok() && dir.join("song.rhai").is_file());
        let _ = std::fs::remove_dir_all(&songs);
        let later = RenderView { version: render.version + 1, ..render };
        assert!(backend.download(&later, &exports, "glass-garden", None).is_err(), "a render the demo does not hold");
    }

    #[test]
    fn the_demos_project_carries_the_release_given_in_publish_and_opening_it_brings_it_back() {
        let png = {
            let img = image::RgbImage::from_pixel(8, 8, image::Rgb([200, 40, 90]));
            let mut out = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
            out
        };
        let details = ludwie_api::ReleaseDetails {
            artist: "Mira".into(),
            title: "Glass Garden".into(),
            made: Some("written".into()),
            ..Default::default()
        };
        let render = RenderView::default();
        let mut backend = Backend::Mock(Box::new(Mock::new(None)));
        backend.send(&Command::SetRelease { details: Box::new(details.clone()), artwork: None });
        backend.upload_artwork(b"GIF89a, not a cover".to_vec());
        backend.upload_artwork(png.clone());
        // the engine says what each picture is, in the order they were given
        let (mut now, t0, mut replies) = (0.0, std::time::Instant::now(), Vec::<Reply>::new());
        while replies.len() < 2 && t0.elapsed() < Duration::from_secs(60) {
            now += 0.05;
            replies.extend(backend.update(now).into_iter().filter_map(|e| match e {
                Event::Reply { what, result: Ok(r) } if what == "artwork" => Some(r),
                _ => None,
            }));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(matches!(replies.as_slice(), [no, yes] if !no.ok && yes.ok), "{replies:?}");
        assert!(replies[0].message.contains("choose a JPEG or a PNG"), "{}", replies[0].message);
        let Delivery::Bytes { name, bytes, .. } = delivered(&mut backend, &render, &[], Some(crate::mock::PROJECT))
        else {
            panic!("the demo hands over bytes")
        };
        let (_, files) = ludwie::song::read_project(&bytes, &name).unwrap();
        assert_eq!(files.get("artwork.png"), Some(&png), "the artwork, as a song folder keeps it");
        let kept: ludwie::publish::Release = serde_json::from_slice(&files["release.json"]).unwrap();
        assert_eq!((kept.artist.as_str(), kept.title.as_str()), ("Mira", "Glass Garden"));

        // a demo given nothing for its release packs none, so that ludwie begins one as it would for any song
        let mut fresh = Backend::Mock(Box::new(Mock::new(None)));
        let Delivery::Bytes { bytes: plain, .. } = delivered(&mut fresh, &render, &[], Some(crate::mock::PROJECT))
        else {
            panic!("the demo hands over bytes")
        };
        let (_, files) = ludwie::song::read_project(&plain, "plain.ludwie").unwrap();
        assert!(!files.contains_key("release.json") && !files.contains_key("artwork.png"), "{:?}", files.keys());

        // the demo renders its opening song on its engine's thread, and a project opened meanwhile waits behind that
        // render: the release is looked for once it is done (the FLAC test above allows a render as long)
        let t0 = std::time::Instant::now();
        while !matches!(&fresh, Backend::Mock(m) if m.song_rendered()) && t0.elapsed() < Duration::from_secs(180) {
            now += 0.05;
            let _ = fresh.update(now);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(matches!(&fresh, Backend::Mock(m) if m.song_rendered()), "the demo renders its opening song");
        // opened in the demo again, the release is the song's: its details, and the artwork Publish shows
        fresh.open_project(&name, bytes);
        let (t0, mut release) = (std::time::Instant::now(), None);
        while release.is_none() && t0.elapsed() < Duration::from_secs(60) {
            now += 0.05;
            for ev in fresh.update(now) {
                if let Event::State(s) = ev
                    && let Some(r) = s.release.filter(|r| r.details.artist == "Mira" && r.artwork.is_some())
                {
                    release = Some(r);
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let release = release.expect("the project's release");
        assert_eq!(release.details, details);
        assert!(release.artwork.as_deref().is_some_and(|a| a.contains("8 × 8")), "{:?}", release.artwork);
        fresh.fetch_preview(release.artwork_version);
        let (t0, mut shown) = (std::time::Instant::now(), None);
        while shown.is_none() && t0.elapsed() < Duration::from_secs(60) {
            now += 0.05;
            for ev in fresh.update(now) {
                if let Event::Preview { version, image } = ev {
                    shown = Some((version, image));
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let (version, image) = shown.expect("a preview");
        assert_eq!(version, release.artwork_version);
        // a square cover, shown at the preview's size (scaled up or down to it, as ludwie shows any)
        let side = ludwie::publish::PREVIEW as usize;
        assert_eq!(image.map(|i| i.size), Ok([side, side]), "the artwork as Publish shows it");
    }

    #[test]
    fn a_server_hands_over_its_mp3_else_its_wav_else_what_the_player_plays() {
        let mut backend = Backend::Remote(Remote::new("http://127.0.0.1:7878".into(), &egui::Context::default()));
        let render = RenderView { version: 7, url: "/api/audio/7.mp3".into(), ..Default::default() };
        let format = |spec: &str, extension: &str, unavailable: Option<&str>| ExportFormat {
            spec: spec.into(),
            label: spec.into(),
            extension: extension.into(),
            lossless: extension == "wav",
            unavailable: unavailable.map(Into::into),
        };
        let all = [format("wav:24", "wav", None), format("mp3", "mp3", None), format("opus", "opus", None)];
        let url = |name: &str, url: &str| Delivery::Url { name: name.into(), url: url.into() };
        assert_eq!(
            backend.download(&render, &all, "glass-garden", None),
            Ok(Some(url("glass-garden.mp3", "http://127.0.0.1:7878/api/export/7/glass-garden.mp3?format=mp3")))
        );
        assert_eq!(
            backend.download(&render, &all, "glass-garden", Some("opus")),
            Ok(Some(url("glass-garden.opus", "http://127.0.0.1:7878/api/export/7/glass-garden.opus?format=opus"))),
            "the format asked for"
        );
        let no_mp3 = [format("mp3", "mp3", Some("no encoder")), format("wav:24", "wav", None)];
        assert_eq!(
            backend.download(&render, &no_mp3, "glass-garden", Some("mp3")),
            Ok(Some(url("glass-garden.wav", "http://127.0.0.1:7878/api/export/7/glass-garden.wav?format=wav:24"))),
            "one it cannot write: the WAV"
        );
        assert_eq!(
            backend.download(&render, &[], "glass-garden", None),
            Ok(Some(url("glass-garden.mp3", "http://127.0.0.1:7878/api/audio/7.mp3")))
        );
        // (a project file is fetched from ludwie, `fetch_project`, which a test leaves to the server's own tests)
    }

    #[test]
    fn a_recording_to_listen_to_is_named_in_the_query() {
        let file =
            std::sync::Arc::new(Picked { name: "My Song (live) #2.m4a".into(), bytes: vec![1, 2], folder: None });
        let base = || Listen {
            file: file.clone(),
            remake: None,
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
        };
        let name = "name=My%20Song%20%28live%29%20%232.m4a";
        assert_eq!(listen_request(&base()), ("analyze", "/api/analyze", name.into()));
        // what the Add a recording window hears in one is the same analysis, answered to that window
        let held = listen_request(&Listen { recording: true, ..base() });
        assert_eq!(held, ("hear_recording", "/api/analyze", name.into()));
        assert_eq!(demo_listen(&Listen { recording: true, ..base() }).what(), "hear_recording");
        let remake = listen_request(&Listen { remake: Some(("drum_and_bass".into(), Some(42))), ..base() });
        assert_eq!(remake.0, "remake");
        assert_eq!(remake.1, "/api/remake");
        assert!(remake.2.ends_with("&genre=drum_and_bass&seed=42"), "{}", remake.2);
        let unseeded = listen_request(&Listen { remake: Some(("house".into(), None)), ..base() });
        assert!(unseeded.2.ends_with("&genre=house"), "a random seed is ludwie's to pick");
        let flipped = listen_request(&Listen { remake: Some(("house".into(), None)), flip: true, ..base() });
        assert!(flipped.2.ends_with("&genre=house&flip=true"), "{}", flipped.2);
        let rebuilt = listen_request(&Listen { remake: Some(("house".into(), None)), rebuild: true, ..base() });
        assert!(rebuilt.2.ends_with("&genre=house&rebuild=true"), "{}", rebuilt.2);
        let groove = listen_request(&Listen { groove: true, ..base() });
        assert_eq!(groove, ("extract_groove", "/api/groove", name.into()));
        assert_eq!(listen_request(&Listen { sample: true, ..base() }), ("sample_song", "/api/sample", name.into()));
        let chopped = listen_request(&Listen { sample: true, how: Some("chops".into()), ..base() });
        assert_eq!(chopped.2, format!("{name}&how=chops"));
        let placed = Listen {
            sample: true,
            sections: vec!["verse".into(), "Chorus 2".into()],
            every: Some("4".into()),
            ..base()
        };
        assert_eq!(listen_request(&placed).2, format!("{name}&sections=verse%2CChorus%202&every=4"));
        // a span chosen by hand, to the app's ludwie and to the demo's engine alike
        let spanned = Listen { sample: true, span: Some((72.25, 80.0)), ..base() };
        assert_eq!(listen_request(&spanned).2, format!("{name}&start=72.250&end=80.000"));
        let demo = demo_listen(&spanned);
        assert!(matches!(demo, ludwie_api::Listen::SampleSong { span: Some([a, b]), .. } if a == 72.25 && b == 80.0));
    }
}
