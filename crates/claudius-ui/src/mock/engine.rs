//! The demo's link to the claudius engine: a Web Worker running `claudius-engine` in a page, a thread of its own with
//! the same `Host` in the app. Both carry the same messages: commands, the recordings fetched for a song built on
//! samples and a question for the script reference go out; replies, states, renders, what each recording was cut
//! into, the sounds and the reference come in.

use claudius_api::{ReleaseDetails, Reply, SoundList, State};

/// what the engine says
pub enum Heard {
    /// what the recording sent as `id` was cut into (the engine's `Prepared`, as JSON), or why nothing
    Sampled {
        id: u64,
        result: Result<serde_json::Value, String>,
    },
    /// its answer to a command sent as `what`, and the state after it
    Answer {
        what: String,
        reply: Reply,
        state: Box<State>,
    },
    /// what came of a mutation or an evolution (`what`, its command) once it ended, which no command waits for, and the
    /// state after it
    Bred {
        what: String,
        reply: Reply,
        state: Box<State>,
    },
    State(Box<State>),
    /// a render: the state with it, and the master, interleaved stereo at 48 kHz
    Rendered {
        state: Box<State>,
        samples: Vec<f32>,
    },
    Sounds(SoundList),
    Reference(String),
    /// the sounds asked for as `id` (`Link::sound`), named, each interleaved stereo at 48 kHz, or why there are none
    Sound {
        id: u64,
        sounds: Result<Vec<(String, Vec<f32>)>, String>,
    },
    /// the render asked for as `id` as a file (`Link::encode`), or why there is none
    Encoded {
        id: u64,
        file: Result<Encoded, String>,
    },
    /// what was heard in a recording analyzed, as the studio shows it, which comes before the answer to `analyze`
    Listened(Box<claudius_api::Listened>),
    /// a window of the song as it is now (`Link::window`): the version of the song it is of, where it starts in seconds
    /// and its audio, interleaved stereo at 48 kHz; or why it did not come
    Window(Result<(u64, f64, Vec<f32>), String>),
    /// the engine has no window of the song as it is now: a track's own sound or the song's length changed, which the
    /// next render plays
    WindowRefused(String),
    /// the release a project opened carried (`Host::take_opened_release`), which comes before the answer to opening
    /// it: its details, its artwork as the file itself, and what the engine made of the artwork as it opened, as
    /// `Artwork` says it (none: the page asks it, as for a picture given in Publish), so that the cover shows without
    /// waiting for the opened song's render, which the engine starts next
    Release {
        details: Box<ReleaseDetails>,
        artwork: Option<Vec<u8>>,
        described: Option<Described>,
    },
    /// the artwork sent as `version` (`Link::artwork`): what it is ("3000 × 3000 JPEG") and a preview of it, at most
    /// `publish::PREVIEW` pixels on a side as PNG; or why it is no picture claudius takes as artwork
    Artwork {
        version: u64,
        result: Described,
    },
}

/// what the engine made of a picture: what it is ("3000 × 3000 JPEG") and a PNG preview of it, or why it is no picture
/// claudius takes as artwork
pub type Described = Result<(String, Vec<u8>), String>;

/// a render as a file: its bytes, the extension of its name and its media type
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub extension: String,
    pub mime: String,
}

/// what the engine's answer to `encode` says: the file, or why there is none
#[cfg(any(target_arch = "wasm32", test))]
fn encoded(e: &serde_json::Value, bytes: Option<Vec<u8>>) -> Heard {
    let id = e["id"].as_u64().unwrap_or(0);
    let file = match (e["error"].as_str(), bytes) {
        (Some(why), _) => Err(why.to_string()),
        (None, Some(bytes)) => Ok(Encoded {
            bytes,
            extension: e["extension"].as_str().unwrap_or("bin").to_string(),
            mime: e["mime"].as_str().unwrap_or("application/octet-stream").to_string(),
        }),
        (None, None) => Err("the engine sent no file".into()),
    };
    Heard::Encoded { id, file }
}

/// what the engine's answer to a recording says it was cut into, or why nothing
fn sampled(s: &serde_json::Value) -> Heard {
    let id = s["id"].as_u64().unwrap_or(0);
    let result = match s["ok"].as_bool() {
        Some(true) => Ok(s["prepared"].clone()),
        _ => Err(s["why"].as_str().unwrap_or("the engine cut nothing").to_string()),
    };
    Heard::Sampled { id, result }
}

/// what the engine's answer to `window` says: the window, or why there is none
#[cfg(any(target_arch = "wasm32", test))]
fn window(w: &serde_json::Value, audio: Option<Vec<f32>>) -> Heard {
    if let Some(why) = w["refused"].as_str() {
        return Heard::WindowRefused(why.to_string());
    }
    let rate = w["rate"].as_f64().filter(|r| *r > 0.0).unwrap_or(48_000.0);
    match (w["version"].as_u64(), w["start"].as_f64(), audio) {
        (Some(version), Some(start), Some(samples)) => Heard::Window(Ok((version, start / rate, samples))),
        _ => Heard::Window(Err("the engine sent no window".into())),
    }
}

/// what the engine's answer to `artwork` says: what the picture is and its preview, or why it is none
#[cfg(any(target_arch = "wasm32", test))]
fn artwork(a: &serde_json::Value, bytes: Option<Vec<u8>>) -> Heard {
    let version = a["version"].as_u64().unwrap_or(0);
    let result = match (a["error"].as_str(), a["label"].as_str(), bytes) {
        (Some(why), ..) => Err(why.to_string()),
        (None, Some(label), Some(png)) => Ok((label.to_string(), png)),
        _ => Err("the engine sent no preview".into()),
    };
    Heard::Artwork { version, result }
}

/// what a message from the engine says: its JSON, and the audio or the file it hands over
#[cfg(any(target_arch = "wasm32", test))]
fn heard(json: &str, audio: Option<Vec<f32>>, bytes: Option<Vec<u8>>) -> Vec<Heard> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(w) = v.get("window") {
        out.push(window(w, audio));
        return out;
    }
    if let Some(a) = v.get("artwork") {
        out.push(artwork(a, bytes));
        return out;
    }
    if let Some(e) = v.get("encoded") {
        out.push(encoded(e, bytes));
        return out;
    }
    if let Some(s) = v.get("sampled") {
        out.push(sampled(s));
    }
    if let Some(r) = v["reference"].as_str() {
        out.push(Heard::Reference(r.to_string()));
    }
    if let Ok(s) = serde_json::from_value::<SoundList>(v["sounds"].clone()) {
        out.push(Heard::Sounds(s));
    }
    if let Some(s) = v.get("sound") {
        let id = s["id"].as_u64().unwrap_or(0);
        let sounds = match (s["error"].as_str(), audio) {
            (Some(e), _) => Err(e.to_string()),
            (None, Some(samples)) => {
                let names = s["names"].as_array().cloned().unwrap_or_default();
                let frames = s["frames"].as_array().cloned().unwrap_or_default();
                let mut at = 0;
                Ok(names
                    .iter()
                    .zip(&frames)
                    .map(|(n, f)| {
                        let len = (f.as_u64().unwrap_or(0) as usize * 2).min(samples.len() - at);
                        let one = samples[at..at + len].to_vec();
                        at += len;
                        (n.as_str().unwrap_or_default().to_string(), one)
                    })
                    .collect())
            }
            (None, None) => Err("the engine sent no sound".into()),
        };
        out.push(Heard::Sound { id, sounds });
        return out;
    }
    let Ok(state) = serde_json::from_value::<State>(v["state"].clone()).map(Box::new) else { return out };
    if let Ok(l) = serde_json::from_value::<claudius_api::Listened>(v["heard"].clone()) {
        out.push(Heard::Listened(Box::new(l)));
    }
    // a project opened, with the release it carries: its artwork is the message's bytes
    if let Ok(details) = serde_json::from_value::<ReleaseDetails>(v["release"].clone())
        && !v["release"].is_null()
    {
        out.push(Heard::Release { details: Box::new(details), artwork: bytes, described: None });
    }
    out.push(match (v["what"].as_str(), serde_json::from_value::<Reply>(v["reply"].clone()), audio) {
        (_, Ok(reply), _) if let Some(what) = v["bred"].as_str() => {
            Heard::Bred { what: what.to_string(), reply, state }
        }
        (Some(what), Ok(reply), _) => Heard::Answer { what: what.to_string(), reply, state },
        (_, _, Some(samples)) => Heard::Rendered { state, samples },
        _ => Heard::State(state),
    });
    out
}

#[cfg(target_arch = "wasm32")]
pub use web::Link;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use claudius_api::Command;
    use eframe::egui;
    use js_sys::{Array, Float32Array, Object, Reflect, Uint8Array};
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;

    use super::Heard;
    use claudius_api::ReleaseDetails;

    /// where trunk puts the engine's worker, beside the page
    const WORKER: &str = "./claudius-engine_loader.js";

    pub struct Link {
        worker: Option<web_sys::Worker>,
        heard: Rc<RefCell<VecDeque<Heard>>>,
        /// the worker has said something, so it listens: before then a message to it would be lost, since it starts
        /// listening only once its WebAssembly is loaded
        listening: Rc<std::cell::Cell<bool>>,
        /// what waits for it to listen
        held: Vec<(serde_json::Value, Option<Payload>)>,
    }

    /// what a message hands over besides its JSON: a file's bytes, or audio
    enum Payload {
        Bytes(Uint8Array),
        Audio(Float32Array),
    }

    impl Link {
        /// starts the engine; `ctx` is woken when it says something
        pub fn new(ctx: Option<egui::Context>) -> Link {
            let heard = Rc::new(RefCell::new(VecDeque::new()));
            let worker = match web_sys::Worker::new(WORKER) {
                Ok(w) => w,
                Err(e) => {
                    web_sys::console::error_2(&"the demo's engine did not start:".into(), &e);
                    return Link { worker: None, heard, listening: Default::default(), held: Vec::new() };
                }
            };
            let (into, listening) = (heard.clone(), Rc::new(std::cell::Cell::new(false)));
            let heard_from = listening.clone();
            let onmessage = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |m: web_sys::MessageEvent| {
                heard_from.set(true);
                let data = m.data();
                let json = Reflect::get(&data, &"json".into()).ok().and_then(|j| j.as_string()).unwrap_or_default();
                let audio = Reflect::get(&data, &"audio".into()).ok().and_then(|a| a.dyn_into::<Float32Array>().ok());
                let bytes = Reflect::get(&data, &"bytes".into()).ok().and_then(|b| b.dyn_into::<Uint8Array>().ok());
                into.borrow_mut().extend(super::heard(&json, audio.map(|a| a.to_vec()), bytes.map(|b| b.to_vec())));
                if let Some(c) = &ctx {
                    c.request_repaint();
                }
            });
            worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
            onmessage.forget();
            Link { worker: Some(worker), heard, listening, held: Vec::new() }
        }

        pub fn command(&mut self, what: &str, cmd: &Command) {
            self.post(&serde_json::json!({ "what": what, "command": cmd }), None);
        }

        /// a recording the person chose, the file itself, for the engine to listen to as `l` asks; its answer comes
        /// as `Heard::Answer` for `l.what()`
        pub fn listen(&mut self, l: &claudius_api::Listen, bytes: &[u8]) {
            self.post(&serde_json::json!({ "listen": l }), Some(Payload::Bytes(Uint8Array::from(bytes))));
        }

        /// a recording fetched for a song built on samples (`claudius_session::host::Recording`, as JSON), and the
        /// file's bytes, for the engine to cut; its answer comes as `Heard::Sampled` with `id`
        pub fn recording(&mut self, id: u64, recording: serde_json::Value, bytes: &[u8]) {
            let json = serde_json::json!({ "recording": recording, "id": id });
            self.post(&json, Some(Payload::Bytes(Uint8Array::from(bytes))));
        }

        pub fn reference(&mut self) {
            self.post(&serde_json::json!({ "reference": true }), None);
        }

        /// where the studio's playhead is, in seconds, and whether it plays
        pub fn playhead(&mut self, secs: f64, playing: bool) {
            self.post(&serde_json::json!({ "playhead": secs, "playing": playing }), None);
        }

        /// a window of the song as it is now, `secs` long from `from` seconds (the live mix), which comes as
        /// `Heard::Window`, or `Heard::WindowRefused` when the engine has none
        pub fn window(&mut self, from: f64, secs: f64) {
            self.post(&serde_json::json!({ "window": { "from": from, "secs": secs } }), None);
        }

        /// a sound of the song for a phone, as `claudius_session::host::SoundAsk` asks for it, answered as `id`
        pub fn sound(&mut self, id: u64, ask: serde_json::Value) {
            let mut ask = ask;
            ask["id"] = id.into();
            self.post(&serde_json::json!({ "sound": ask }), None);
        }

        /// a render (interleaved stereo at 48 kHz) to make a file of, as `spec` (`flac:16`), tagged with the song's
        /// `title`; the file comes as `Heard::Encoded` with `id`
        pub fn encode(&mut self, id: u64, spec: &str, title: &str, samples: &[f32]) {
            let json = serde_json::json!({ "encode": { "id": id, "spec": spec, "title": title } });
            self.post(&json, Some(Payload::Audio(Float32Array::from(samples))));
        }

        /// the song as a project to open in claudius, with `release` (the details the page keeps for it, and its
        /// artwork) in it when there is one; the file comes as `Heard::Encoded` with `id`
        pub fn project(&mut self, id: u64, release: Option<(&ReleaseDetails, Option<&[u8]>)>) {
            let json = serde_json::json!({ "project": { "id": id, "release": release.map(|(d, _)| d) } });
            let artwork = release.and_then(|(_, a)| a).map(|a| Payload::Bytes(Uint8Array::from(a)));
            self.post(&json, artwork);
        }

        /// the artwork, the file itself, for the engine to say what it is and make the picture Publish shows; it
        /// comes as `Heard::Artwork` with `version`
        pub fn artwork(&mut self, version: u64, artwork: &[u8]) {
            let json = serde_json::json!({ "artwork": { "version": version } });
            self.post(&json, Some(Payload::Bytes(Uint8Array::from(artwork))));
        }

        pub fn take(&mut self) -> Vec<Heard> {
            if self.listening.get() {
                for (json, bytes) in std::mem::take(&mut self.held) {
                    self.post(&json, bytes);
                }
            }
            self.heard.borrow_mut().drain(..).collect()
        }

        fn post(&mut self, json: &serde_json::Value, payload: Option<Payload>) {
            if !self.listening.get() {
                self.held.push((json.clone(), payload));
                return;
            }
            let Some(worker) = &self.worker else { return };
            let msg = Object::new();
            let _ = Reflect::set(&msg, &"json".into(), &json.to_string().into());
            let sent = match payload {
                Some(Payload::Bytes(b)) => {
                    let _ = Reflect::set(&msg, &"bytes".into(), &b);
                    worker.post_message_with_transfer(&msg, &Array::of1(&b.buffer()))
                }
                Some(Payload::Audio(a)) => {
                    let _ = Reflect::set(&msg, &"audio".into(), &a);
                    worker.post_message_with_transfer(&msg, &Array::of1(&a.buffer()))
                }
                None => worker.post_message(&msg),
            };
            if let Err(e) = sent {
                web_sys::console::error_1(&e);
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::Link;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};

    use claudius_api::{Command, ReleaseDetails};
    use claudius_session::host::{Host, Recording};
    use eframe::egui;

    use super::Heard;

    enum Ask {
        Command(String, Command),
        Listen(claudius_api::Listen, Vec<u8>),
        Playhead(f64, bool),
        Recording(u64, serde_json::Value, Vec<u8>),
        Reference,
        Sound(u64, serde_json::Value),
        Encode(u64, String, String, Vec<f32>),
        Project(u64, Option<(ReleaseDetails, Option<Vec<u8>>)>),
        Artwork(u64, Vec<u8>),
        Window(f64, f64),
    }

    pub struct Link {
        tx: Sender<Ask>,
        rx: Receiver<Heard>,
    }

    impl Link {
        /// starts the engine on a thread of its own; `ctx` is woken when it says something
        pub fn new(ctx: Option<egui::Context>) -> Link {
            let (tx, asks) = mpsc::channel::<Ask>();
            let (says, rx) = mpsc::channel::<Heard>();
            std::thread::spawn(move || {
                let say = |h: Heard| {
                    let _ = says.send(h);
                    if let Some(c) = &ctx {
                        c.request_repaint();
                    }
                };
                let mut host = Host::new(seed());
                say(Heard::State(Box::new(host.state())));
                say(Heard::Sounds(Host::sounds()));
                loop {
                    // what is asked comes first; once nothing is, a song newer than its render is rendered, then the
                    // next candidate of a mutation or an evolution is judged. After a change only to the mix the render
                    // waits until the changes have stopped a moment (`Host::waits`), while windows play them
                    let ask = if let Some(wait) = host.waits() {
                        match asks.recv_timeout(wait) {
                            Ok(a) => Some(a),
                            Err(RecvTimeoutError::Timeout) => continue,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    } else if host.stale() || host.breeding() {
                        match asks.try_recv() {
                            Ok(a) => Some(a),
                            Err(TryRecvError::Empty) => None,
                            Err(TryRecvError::Disconnected) => return,
                        }
                    } else {
                        match asks.recv() {
                            Ok(a) => Some(a),
                            Err(_) => return,
                        }
                    };
                    match ask {
                        Some(Ask::Command(what, c)) => {
                            let reply = host.command(c);
                            say(Heard::Answer { what, reply, state: Box::new(host.state()) });
                        }
                        Some(Ask::Listen(l, bytes)) => {
                            let reply = host.listen(&l, bytes);
                            if let Some(heard) = host.take_listened() {
                                say(Heard::Listened(Box::new(heard)));
                            }
                            if let Some((details, artwork)) = host.take_opened_release() {
                                // the artwork is described here, before the opened song renders: asked afterwards, it
                                // would wait for the whole render
                                let described = artwork.as_ref().map(|a| claudius_session::release::artwork(a));
                                say(Heard::Release { details: Box::new(details), artwork, described });
                            }
                            say(Heard::Answer { what: l.what().into(), reply, state: Box::new(host.state()) });
                        }
                        Some(Ask::Recording(id, r, bytes)) => {
                            let made = serde_json::from_value::<Recording>(r)
                                .map_err(|e| format!("no recording the engine knows: {e}"))
                                .and_then(|r| host.sample(r, bytes));
                            let ok = made.as_ref().is_ok();
                            let s = match made {
                                Ok(p) => serde_json::json!({ "id": id, "ok": ok, "prepared": p }),
                                Err(why) => serde_json::json!({ "id": id, "ok": ok, "why": why }),
                            };
                            say(super::sampled(&s));
                            say(Heard::State(Box::new(host.state())));
                        }
                        Some(Ask::Reference) => say(Heard::Reference(Host::reference().to_string())),
                        Some(Ask::Playhead(secs, playing)) => host.set_playhead(secs, playing),
                        Some(Ask::Window(from, secs)) => say(match host.live_window(from, secs) {
                            Ok((version, start, x)) => {
                                Heard::Window(Ok((version, start as f64 / claudius::config::SRF, x.interleaved())))
                            }
                            Err(why) => Heard::WindowRefused(why),
                        }),
                        Some(Ask::Sound(id, ask)) => {
                            let sounds = serde_json::from_value::<claudius_session::host::SoundAsk>(ask)
                                .map_err(|e| e.to_string())
                                .and_then(|a| host.sound(&a))
                                .map(|s| s.into_iter().map(|(n, x)| (n, x.interleaved())).collect());
                            say(Heard::Sound { id, sounds });
                        }
                        Some(Ask::Encode(id, spec, title, samples)) => say(encode(id, &spec, &title, &samples)),
                        Some(Ask::Artwork(version, artwork)) => {
                            say(Heard::Artwork { version, result: claudius_session::release::artwork(&artwork) })
                        }
                        Some(Ask::Project(id, release)) => {
                            // a zip by a name of its own (`song::PROJECT_EXTENSION`), which a browser keeps whole:
                            // Safari unpacks a `.zip` it downloads, and the person is left with a folder
                            let release = release.as_ref().map(|(d, a)| (d, a.as_deref()));
                            let file = host.project(release).map(|bytes| super::Encoded {
                                bytes,
                                extension: claudius::song::PROJECT_EXTENSION.into(),
                                mime: "application/octet-stream".into(),
                            });
                            say(Heard::Encoded { id, file });
                        }
                        None if !host.stale() => {
                            let what = host.breeding_command().unwrap_or_default().to_string();
                            match host.step() {
                                Some(reply) => say(Heard::Bred { what, reply, state: Box::new(host.state()) }),
                                None => say(Heard::State(Box::new(host.state()))),
                            }
                        }
                        // the song's first bars first, to play while the rest renders
                        None => match host.preview().map(Ok).or_else(|| host.render()) {
                            Some(Ok(a)) => say(Heard::Rendered { state: Box::new(host.state()), samples: a.samples }),
                            _ => say(Heard::State(Box::new(host.state()))),
                        },
                    }
                }
            });
            Link { tx, rx }
        }

        pub fn command(&mut self, what: &str, cmd: &Command) {
            let _ = self.tx.send(Ask::Command(what.to_string(), cmd.clone()));
        }

        /// a recording the person chose, for the engine to listen to (`web::Link::listen`)
        pub fn listen(&mut self, l: &claudius_api::Listen, bytes: &[u8]) {
            let _ = self.tx.send(Ask::Listen(l.clone(), bytes.to_vec()));
        }

        /// a recording fetched for a song built on samples, for the engine to cut (`web::Link::recording`)
        pub fn recording(&mut self, id: u64, recording: serde_json::Value, bytes: &[u8]) {
            let _ = self.tx.send(Ask::Recording(id, recording, bytes.to_vec()));
        }

        pub fn reference(&mut self) {
            let _ = self.tx.send(Ask::Reference);
        }

        pub fn playhead(&mut self, secs: f64, playing: bool) {
            let _ = self.tx.send(Ask::Playhead(secs, playing));
        }

        /// a window of the song as it is now (`web::Link::window`)
        pub fn window(&mut self, from: f64, secs: f64) {
            let _ = self.tx.send(Ask::Window(from, secs));
        }

        pub fn sound(&mut self, id: u64, ask: serde_json::Value) {
            let _ = self.tx.send(Ask::Sound(id, ask));
        }

        /// a render to make a file of (`web::Link::encode`)
        pub fn encode(&mut self, id: u64, spec: &str, title: &str, samples: &[f32]) {
            let _ = self.tx.send(Ask::Encode(id, spec.to_string(), title.to_string(), samples.to_vec()));
        }

        /// the song as a project to open in claudius, with the release the page keeps (`web::Link::project`)
        pub fn project(&mut self, id: u64, release: Option<(&ReleaseDetails, Option<&[u8]>)>) {
            let _ = self.tx.send(Ask::Project(id, release.map(|(d, a)| (d.clone(), a.map(<[u8]>::to_vec)))));
        }

        /// the artwork said and shown (`web::Link::artwork`)
        pub fn artwork(&mut self, version: u64, artwork: &[u8]) {
            let _ = self.tx.send(Ask::Artwork(version, artwork.to_vec()));
        }

        pub fn take(&mut self) -> Vec<Heard> {
            self.rx.try_iter().collect()
        }
    }

    /// a render as a file, as the worker makes it in a page
    fn encode(id: u64, spec: &str, title: &str, samples: &[f32]) -> Heard {
        use claudius::export;
        let file = spec
            .parse::<export::Spec>()
            .and_then(|s| {
                let master = claudius::audio::Stereo::from_interleaved(samples);
                export::encode(&master, &s, &export::tags(title)).map(|bytes| (s, bytes))
            })
            .map(|(s, bytes)| super::Encoded { bytes, extension: s.extension().into(), mime: s.mime().into() })
            .map_err(|e| format!("{e:#}"));
        Heard::Encoded { id, file }
    }

    fn seed() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_the_worker_sends_is_read_as_it_means() {
        let state = serde_json::to_value(State { version: 3, ..Default::default() }).unwrap();
        let reply = serde_json::to_value(Reply { ok: true, message: "tempo 100".into(), version: 3 }).unwrap();
        let answer = heard(&json!({ "what": "set_tempo", "reply": reply, "state": state }).to_string(), None, None);
        assert!(
            matches!(answer.as_slice(), [Heard::Answer { what, reply, .. }] if what == "set_tempo" && reply.ok),
            "an answer to a command"
        );
        let rendered = heard(&json!({ "state": state }).to_string(), Some(vec![0.5, -0.5]), None);
        assert!(matches!(rendered.as_slice(), [Heard::Rendered { samples, .. }] if samples.len() == 2), "a render");
        let first = heard(&json!({ "state": state, "sounds": SoundList::default() }).to_string(), None, None);
        assert!(matches!(first.as_slice(), [Heard::Sounds(_), Heard::State(_)]), "the first, with the sounds");
        let reference = heard(&json!({ "reference": "# claudius script" }).to_string(), None, None);
        assert!(matches!(reference.as_slice(), [Heard::Reference(r)] if r.starts_with("# claudius")));
        let file = json!({ "encoded": { "id": 4, "extension": "flac", "mime": "audio/flac" } }).to_string();
        let encoded = heard(&file, None, Some(b"fLaC".to_vec()));
        assert!(
            matches!(encoded.as_slice(), [Heard::Encoded { id: 4, file: Ok(f) }]
                if f.bytes == b"fLaC" && f.extension == "flac" && f.mime == "audio/flac"),
            "a file"
        );
        let refused = heard(&json!({ "encoded": { "id": 5, "error": "no such format" } }).to_string(), None, None);
        assert!(matches!(refused.as_slice(), [Heard::Encoded { id: 5, file: Err(why) }] if why == "no such format"));
        // a window of the live mix: where it starts, in samples at its rate, said in seconds
        let window = json!({ "window": { "version": 7, "start": 96_000, "rate": 48_000 } }).to_string();
        let w = heard(&window, Some(vec![0.25; 4]), None);
        assert!(
            matches!(w.as_slice(), [Heard::Window(Ok((7, start, samples)))] if *start == 2.0 && samples.len() == 4),
            "a window"
        );
        assert!(matches!(heard(&window, None, None).as_slice(), [Heard::Window(Err(_))]), "one without its audio");
        let why = "bass changed its sound: the next render plays it";
        let refused = heard(&json!({ "window": { "refused": why } }).to_string(), None, None);
        assert!(matches!(refused.as_slice(), [Heard::WindowRefused(w)] if w == why), "none to be had");
        // the artwork said, with its preview, or why it is none
        let said = json!({ "artwork": { "version": 3, "label": "8 × 8 PNG" } }).to_string();
        let shown = heard(&said, None, Some(b"\x89PNG".to_vec()));
        assert!(matches!(shown.as_slice(), [Heard::Artwork { version: 3, result: Ok((l, p)) }]
                if l == "8 × 8 PNG" && p == b"\x89PNG"));
        let none = heard(&json!({ "artwork": { "version": 4, "error": "no picture" } }).to_string(), None, None);
        assert!(matches!(none.as_slice(), [Heard::Artwork { version: 4, result: Err(why) }] if why == "no picture"));
        // a project opened: the release it carries, its artwork the bytes, before the answer
        let release = json!({ "artist": "Mira", "title": "Glass Garden" });
        let opened = json!({ "what": "open", "reply": reply, "state": state, "release": release }).to_string();
        let read = heard(&opened, None, Some(b"cover".to_vec()));
        assert!(
            matches!(read.as_slice(), [Heard::Release { details, artwork: Some(a), described: None }, Heard::Answer { .. }]
                if details.artist == "Mira" && a == b"cover"),
            "the release, then the answer"
        );
        let plain = json!({ "what": "open", "reply": reply, "state": state }).to_string();
        assert!(matches!(heard(&plain, None, None).as_slice(), [Heard::Answer { .. }]), "none without one");
        assert!(heard("not json", None, None).is_empty());
    }
}
