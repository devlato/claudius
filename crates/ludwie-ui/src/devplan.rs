//! A scripted run for checking the studio without a person at the screen: env `LUDWIE_UI_PLAN` is a `;`-separated
//! list of steps, e.g. `wait:4;shot:/tmp/a.png;tab:mixer;play;wait:2;shot:/tmp/b.png;exit`. A web build with the
//! `plan` feature (for tests only) takes the page's `?plan=` instead, and leaves out screenshots and pointer input.
//! What the Record window says goes to stderr (the browser's console), as `record: ...`, and that a take records (its
//! count-in over, not yet told to stop) as `recording: yes` (`await:recording` after `rec:start` waits for it), how far
//! into the take it was, as heard, when it was told to stop as `stopped: ...`, what ludwie said of the recording the
//! Add a recording window sent as `import: ...`, what it offers for MIDI keyboards as `midi: ...`, the last analysis as
//! `analysis: ...`, what the What ludwie hears window shows (its tempo, key and bars, and what plays where) as
//! `hears: ...`, each toast as `toast: ...`, the graph's node chosen as `graph: ...`, the page a phone plays along on
//! as `phone: ...`, with how many have it open as `phones: ...`, that the player holds the song as it is, ready to
//! play, as `audio: loaded` (said only then: `await:audio` first in a plan waits for it), and what the command palette
//! shows as `palette: ...` (that it listens, that it hears what was said, or the words in its field and the first row
//! they find).
//! Steps: `wait:<s>`, `await:<thing>` (on once the plan has said something new of it, as `analysis: ...`; two minutes
//! at most), `await:<thing>~<words>` (on once what it says of it holds those words, as `await:record~recorded`),
//! `tab:<sequencer|mixer|parts|harmony|script|sounds|graph|log>`, `section:<i>`, `play`, `pause`, `seek:<s>`,
//! `newsong`, `close`, `tour[:<step>]`, `assistants`, `publish`, `download[:<format>]`, `record` (the Record window), `phone`
//! (the Play from a phone window, which has ludwie serve the phone's page), `radio` (the Infinite Radio window),
//! `palette` (the command palette),
//! `palette:say` (its microphone clicked: it listens, or stops and sends what it heard),
//! `theme:<name>` (a theme added worn by its name; `theme:` the look again), `look:<dark|light|system>` (the look
//! chosen, as the Look menu chooses it, so that a run can shoot both),
//! `mic:<start|stop>` (New song's From the microphone: its recording started or stopped; what it holds goes out as
//! `mic: ...`),
//! `rec:<start|stop|measure>` (a take, or the latency), `rec:<play|keep|not-now>` (the take back, kept or sent; the
//! take an assistant asked for turned down), `rec:allow-midi`, `rec:midi:<input>` (a MIDI input chosen),
//! `rec:grid:<beats>` (its notes' grid, 0 as played), `rec:part:<role|drums>` (what its notes play), `pick:<song|audio|cover|recording>` (a file dialog, as its button opens
//! one), `listen:<analyze|remake>` (as the New song dialog's buttons, once the file chosen has come), `hears:<play|pause>` (the What ludwie hears
//! window's button), `audiopath:<file>` (a recording read as if
//! chosen for Analyze, in the app), `recordingpath:<file>` (one read as if chosen in the Add a recording window, in
//! the app), `import:whole` (the recording it holds added whole as a track), `import:search:<words>` (the free
//! libraries searched, as its Search button searches them; what they offer goes out as `library: ...`),
//! `import:use:<n>` (the nth of them chosen, from 0), `import:sample` (the recording held sampled, as its Sample its
//! vocals button samples it; the pieces offered go out as `pieces: ...`), `import:pieces` (every kind of piece of it
//! offered, as the Pieces of it card's button offers them), `import:hear:<n>[:treated]` (the Sample
//! window's piece n played, as its button plays it; that it plays, or why not, goes out as `hearing: ...`),
//! `genre:<name>` (the New song dialog's genre and those fused with it, `trip_hop+neo_soul+idm`, More options open
//! when fused), `changegenre` (the Change the genre window, on the song's genre), `addtrack:<kind>` (the Add a track
//! window on its `style`, `part`, `drum`, `sampled` or `recording` card),
//! `cmd:<command json>`, `size:<w>,<h>`, `script:<code; \n for a newline, %3B for ;>`
//! (into the editor), `run`, `reference`, `shot:<file.png>` (the window as rendered), `exit`, and synthetic pointer
//! input in points: `move:x,y`, `click:x,y`, `rclick:x,y`, `drag:x1,y1,x2,y2`, `sdrag:x1,y1,x2,y2` (with shift).

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui;
use ludwie_api::Command;

pub enum Step {
    Tab(String),
    Section(usize),
    Play,
    Pause,
    Seek(f64),
    NewSong,
    /// the New song dialog's genre and those fused with it, by the fusion's name (`trip_hop+neo_soul+idm`), its More
    /// options open when there are some fused, as choosing them there does
    Genre(String),
    /// the Change the genre window, opened on the song's genre, as the genre under its title opens it
    ChangeGenre,
    /// the Add a track window, on a kind of track (`style`, `part`, `drum`, `sampled`, `recording`), as + Add a track
    /// and its cards open it
    AddTrack(String),
    Close,
    Send(Command),
    Size(f32, f32),
    Script(String),
    AudioPath(String),
    RecordingPath(String),
    /// the Add a recording window's recording added whole as a track, as its button adds it
    ImportWhole,
    /// the free libraries searched for these words, as the Add a recording window's Search button searches them
    ImportSearch(String),
    /// the search's nth recording chosen, as its Choose button chooses it
    ImportUse(usize),
    /// the recording held sampled, as the Add a recording window's Sample its vocals button samples it
    ImportSample,
    /// every kind of piece of the recording held offered, as the Pieces of it card's button offers them
    ImportPieces,
    /// a span of the recording held chosen, from where to where in seconds, as a drag across its waveform chooses one
    /// (once it is heard; what is sampled after it waits for it)
    ImportSpan(f64, f64),
    /// a piece the Sample window offers played to be heard, by its id, treated or as it was cut, as its button plays it
    ImportHear(u32, bool),
    /// a file dialog, as the button for what it is for opens one
    Pick(crate::pick::Want),
    /// the chosen recording sent to be listened to (false) or remade (true), as the New song dialog's buttons do
    Listen(bool),
    /// the What ludwie hears window's play (true) or pause (false), as its button does
    Hears(bool),
    Run,
    Reference,
    /// the tour, at this step
    Tour(usize),
    /// the Connect an assistant dialog
    Assistants,
    /// the Publish dialog
    Publish,
    /// the song downloaded (or saved, in the app), as the download button does, once there is a song to download; in
    /// a format, as the export menu does (`download:mp3`)
    Download(Option<String>),
    /// New song from the microphone, its recording started (true) or stopped (false), as its buttons do
    Mic(bool),
    /// a theme added worn, by its name (none: the look again), as Look's menu wears one
    Theme(String),
    /// the dark look, the light one or the system's, chosen as Look's menu chooses one, so that a run can shoot both
    Look(crate::theme::Look),
    /// the Record window
    Record,
    /// the Play from a phone window, which has ludwie serve the phone's page
    Phone,
    /// the Infinite Radio window, as its button opens it
    Radio,
    /// the command palette, opened
    Palette,
    /// its microphone, clicked: it listens, or stops listening and sends what it heard
    PaletteSay,
    /// what the Record window's buttons do
    Rec(Rec),
    Exit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rec {
    /// a take starts, as the Record button starts one
    Start,
    /// it ends, as Space ends one
    Stop,
    /// the latency is measured, as the Measure button measures it
    Measure,
    /// the MIDI input of that name is chosen
    Midi(String),
    /// a MIDI take's notes go to a grid of this many beats (0: as played)
    Grid(f64),
    /// a MIDI take plays a part of this role, or the song's drums (`drums`)
    Part(String),
    /// the page asks the browser for MIDI keyboards, as choosing "let the page use them" does
    AllowMidi,
    /// the take that waits to be kept plays back, as Play it back plays it
    Play,
    /// it is kept (or sent to the assistant that asked for it), as Keep it keeps it
    Keep,
    /// the take an assistant asked for is turned down, as Not now turns it down
    NotNow,
    /// the pitch check waiting to be sung starts, as its Start button starts it
    Check,
}

pub struct Plan {
    steps: VecDeque<String>,
    until: f64,
    /// what was last told of each thing it tells
    told: std::collections::HashMap<&'static str, String>,
    /// the screenshot being taken: done flag, file, when it was asked for
    shot: Option<(Arc<AtomicBool>, String, f64)>,
    /// pointer events to feed in, one batch per frame
    input: VecDeque<(Vec<egui::Event>, egui::Modifiers)>,
    /// what the plan waits to hear of a thing (`await:<thing>`, `await:<thing>~<words>`)
    awaiting: Option<Awaiting>,
}

/// a thing the plan waits to hear of: anew, or in these words
struct Awaiting {
    thing: String,
    /// what it had said of it when it began to wait
    before: Option<String>,
    /// words what it says of it is to hold, if any; else anything new of it will do
    words: Option<String>,
    /// until when it waits at most
    until: f64,
}

impl Awaiting {
    fn heard(&self, said: Option<&String>) -> bool {
        match &self.words {
            Some(words) => said.is_some_and(|s| s.contains(words.as_str())),
            None => said != self.before.as_ref(),
        }
    }
}

/// a line for whoever runs the plan: stderr, or the browser's console
pub fn say(line: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{line}");
    #[cfg(target_arch = "wasm32")]
    web_sys::console::log_1(&line.into());
}

impl Plan {
    pub fn from_env() -> Option<Plan> {
        #[cfg(not(target_arch = "wasm32"))]
        let plan = std::env::var("LUDWIE_UI_PLAN").or_else(|_| std::env::var("CLAUDIUS_UI_PLAN")).ok()?;
        #[cfg(target_arch = "wasm32")]
        let plan =
            web_sys::UrlSearchParams::new_with_str(&web_sys::window()?.location().search().ok()?).ok()?.get("plan")?;
        Some(Plan {
            steps: plan.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
            until: 0.0,
            told: Default::default(),
            shot: None,
            input: VecDeque::new(),
            awaiting: None,
        })
    }

    /// says `what` of `thing` when it is not what was said of it last
    pub fn tell(&mut self, thing: &'static str, what: &str) {
        if self.told.get(thing).is_none_or(|t| t != what) {
            if !what.is_empty() {
                say(&format!("{thing}: {what}"));
            }
            self.told.insert(thing, what.to_string());
        }
    }

    /// feeds the next batch of synthetic input (call from `App::raw_input_hook`)
    #[cfg(not(target_arch = "wasm32"))]
    pub fn feed(&mut self, raw: &mut egui::RawInput) {
        if let Some((events, modifiers)) = self.input.pop_front() {
            raw.events.push(egui::Event::ModifiersChanged(modifiers));
            raw.events.extend(events);
        }
    }

    fn pointer(&mut self, button: egui::PointerButton, from: egui::Pos2, to: egui::Pos2, modifiers: egui::Modifiers) {
        use egui::Event::{PointerButton, PointerMoved};
        let press = |pos, pressed| PointerButton { pos, button, pressed, modifiers };
        self.input.push_back((vec![PointerMoved(from)], modifiers));
        self.input.push_back((vec![press(from, true)], modifiers));
        for i in 1..=8 {
            self.input.push_back((vec![PointerMoved(from + (to - from) * (i as f32 / 8.0))], modifiers));
        }
        self.input.push_back((vec![press(to, false)], modifiers));
        self.input.push_back((Vec::new(), egui::Modifiers::NONE));
    }

    #[cfg(target_arch = "wasm32")]
    fn shoot(&mut self, _ctx: &egui::Context, path: String, _now: f64) {
        say(&format!("no screenshot {path}: screenshots are the app's"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn shoot(&mut self, ctx: &egui::Context, path: String, now: f64) {
        let done = Arc::new(AtomicBool::new(false));
        self.shot = Some((done.clone(), path.clone(), now));
        ctx.request_screenshot(move |image| {
            if done.swap(true, Ordering::Relaxed) {
                return;
            }
            match std::fs::write(&path, png(&image)) {
                Ok(()) => eprintln!("screenshot {path} ({}x{})", image.size[0], image.size[1]),
                Err(e) => eprintln!("could not write {path}: {e}"),
            }
        });
        ctx.request_repaint();
    }

    /// the next step to apply now, if any (screenshots and waits are handled here)
    /// puts `step` back, to be taken again a quarter second from now: what it waits for has not happened yet
    pub fn again(&mut self, step: &str, now: f64) {
        self.steps.push_front(step.to_string());
        self.until = now + 0.25;
    }

    pub fn next(&mut self, ctx: &egui::Context, now: f64) -> Option<Step> {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        if let Some((done, path, at)) = &self.shot {
            if !done.load(Ordering::Relaxed) {
                // a request can get lost with a discarded frame: ask again
                if now - at > 3.0 {
                    let path = path.clone();
                    self.shoot(ctx, path, now);
                }
                return None;
            }
            self.shot = None;
        }
        if now < self.until || !self.input.is_empty() {
            return None;
        }
        // waiting to hear of a thing (an analysis, a take), anew or in some words: on once it is said, or after two
        // minutes at most
        if let Some(awaiting) = &self.awaiting {
            let said = self.told.iter().find(|(k, _)| **k == awaiting.thing.as_str()).map(|(_, v)| v);
            if !awaiting.heard(said) && now < awaiting.until {
                return None;
            }
            self.awaiting = None;
        }
        let step = self.steps.pop_front()?;
        let (verb, arg) = step.split_once(':').unwrap_or((step.as_str(), ""));
        match verb {
            "wait" => {
                self.until = now + arg.parse::<f64>().unwrap_or(1.0);
                None
            }
            "await" => {
                let (thing, words) = arg.split_once('~').map_or((arg, None), |(t, w)| (t, Some(w.to_string())));
                let before = self.told.iter().find(|(k, _)| **k == thing).map(|(_, v)| v.clone());
                self.awaiting = Some(Awaiting { thing: thing.to_string(), before, words, until: now + 120.0 });
                None
            }
            "shot" => {
                self.shoot(ctx, arg.to_string(), now);
                None
            }
            "tab" => Some(Step::Tab(arg.to_string())),
            "section" => Some(Step::Section(arg.parse().unwrap_or(0))),
            "play" => Some(Step::Play),
            "pause" => Some(Step::Pause),
            "seek" => Some(Step::Seek(arg.parse().unwrap_or(0.0))),
            "newsong" => Some(Step::NewSong),
            "genre" => Some(Step::Genre(arg.to_string())),
            "changegenre" => Some(Step::ChangeGenre),
            "addtrack" => Some(Step::AddTrack(arg.to_string())),
            "tour" => Some(Step::Tour(arg.parse().unwrap_or(0))),
            "assistants" => Some(Step::Assistants),
            "publish" => Some(Step::Publish),
            "download" => Some(Step::Download((!arg.is_empty()).then(|| arg.to_string()))),
            "record" => Some(Step::Record),
            "theme" => Some(Step::Theme(arg.to_string())),
            "look" => match crate::theme::Look::ALL.into_iter().find(|l| l.word().eq_ignore_ascii_case(arg)) {
                Some(look) => Some(Step::Look(look)),
                None => {
                    say(&format!("a plan's look is look:dark, look:light or look:system, not '{step}'"));
                    None
                }
            },
            "mic" => match arg {
                "start" => Some(Step::Mic(true)),
                "stop" => Some(Step::Mic(false)),
                _ => {
                    say(&format!("a plan's mic is mic:start or mic:stop, not '{step}'"));
                    None
                }
            },
            "phone" => Some(Step::Phone),
            "radio" => Some(Step::Radio),
            "palette" => match arg {
                "" => Some(Step::Palette),
                "say" => Some(Step::PaletteSay),
                _ => None,
            },
            "rec" => match arg {
                "start" => Some(Step::Rec(Rec::Start)),
                "stop" => Some(Step::Rec(Rec::Stop)),
                "measure" => Some(Step::Rec(Rec::Measure)),
                "allow-midi" => Some(Step::Rec(Rec::AllowMidi)),
                "play" => Some(Step::Rec(Rec::Play)),
                "keep" => Some(Step::Rec(Rec::Keep)),
                "check" => Some(Step::Rec(Rec::Check)),
                "not-now" => Some(Step::Rec(Rec::NotNow)),
                other => match (other.strip_prefix("midi:"), other.strip_prefix("grid:").map(str::parse)) {
                    (Some(name), _) => Some(Step::Rec(Rec::Midi(name.to_string()))),
                    (_, Some(Ok(beats))) => Some(Step::Rec(Rec::Grid(beats))),
                    _ if other.starts_with("part:") => Some(Step::Rec(Rec::Part(other["part:".len()..].to_string()))),
                    _ => {
                        say(&format!(
                            "a plan's rec is rec:start, rec:stop, rec:measure, rec:play, rec:keep, rec:check, rec:not-now, \
                             rec:allow-midi, rec:midi:<input>, rec:grid:<beats> or rec:part:<role>, not '{step}'"
                        ));
                        None
                    }
                },
            },
            "close" => Some(Step::Close),
            "cmd" => match serde_json::from_str(arg) {
                Ok(c) => Some(Step::Send(c)),
                Err(e) => {
                    say(&format!("bad command in plan: {e}"));
                    None
                }
            },
            "click" | "rclick" | "drag" | "sdrag" | "move" if cfg!(target_arch = "wasm32") => {
                say(&format!("'{step}' skipped: pointer input is the app's"));
                None
            }
            "click" | "rclick" | "drag" | "sdrag" => {
                let n: Vec<f32> = arg.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                let (from, to) = match n.as_slice() {
                    [x, y] => (egui::pos2(*x, *y), egui::pos2(*x, *y)),
                    [x1, y1, x2, y2] => (egui::pos2(*x1, *y1), egui::pos2(*x2, *y2)),
                    _ => {
                        say(&format!("bad coordinates in '{step}'"));
                        return None;
                    }
                };
                let button =
                    if verb == "rclick" { egui::PointerButton::Secondary } else { egui::PointerButton::Primary };
                let modifiers = if verb == "sdrag" { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
                self.pointer(button, from, to, modifiers);
                None
            }
            "script" => Some(Step::Script(arg.replace("\\n", "\n").replace("%3B", ";"))),
            "run" => Some(Step::Run),
            "audiopath" => Some(Step::AudioPath(arg.to_string())),
            "recordingpath" => Some(Step::RecordingPath(arg.to_string())),
            "import" if arg == "whole" => Some(Step::ImportWhole),
            "import" if arg == "sample" => Some(Step::ImportSample),
            "import" if arg == "pieces" => Some(Step::ImportPieces),
            "import" if arg.starts_with("span:") => {
                let span =
                    arg["span:".len()..].split_once(':').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
                span.map(|(a, b)| Step::ImportSpan(a, b))
            }
            "import" if arg.starts_with("search:") => Some(Step::ImportSearch(arg["search:".len()..].to_string())),
            "import" if arg.starts_with("use:") => arg["use:".len()..].parse().ok().map(Step::ImportUse),
            "import" if arg.starts_with("hear:") => {
                let piece = &arg["hear:".len()..];
                let (id, treated) = piece.strip_suffix(":treated").map_or((piece, false), |id| (id, true));
                id.parse().ok().map(|id| Step::ImportHear(id, treated))
            }
            "pick" => match arg {
                "song" => Some(Step::Pick(crate::pick::Want::Song)),
                "audio" => Some(Step::Pick(crate::pick::Want::Audio)),
                "cover" => Some(Step::Pick(crate::pick::Want::Cover)),
                "recording" => Some(Step::Pick(crate::pick::Want::Recording)),
                _ => {
                    say(&format!("a plan's pick is pick:song, pick:audio, pick:cover or pick:recording, not '{step}'"));
                    None
                }
            },
            "listen" => Some(Step::Listen(arg == "remake")),
            "hears" => Some(Step::Hears(arg == "play")),
            "reference" => Some(Step::Reference),
            "move" => {
                let n: Vec<f32> = arg.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                if let [x, y] = n.as_slice() {
                    self.input.push_back((vec![egui::Event::PointerMoved(egui::pos2(*x, *y))], egui::Modifiers::NONE));
                }
                None
            }
            "size" => {
                match arg.split_once(',').and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?))) {
                    Some((w, h)) => Some(Step::Size(w, h)),
                    None => {
                        say(&format!("plan step size:{arg} is not width,height (size:1000,520)"));
                        None
                    }
                }
            }
            "exit" => Some(Step::Exit),
            other => {
                say(&format!("unknown plan step '{other}'"));
                None
            }
        }
    }
}

/// an uncompressed RGBA PNG
#[cfg(not(target_arch = "wasm32"))]
fn png(image: &egui::ColorImage) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    }
    let [w, h] = image.size;
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for row in image.pixels.chunks(w) {
        raw.push(0);
        for p in row {
            raw.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let len = block.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::Awaiting;

    #[test]
    fn a_plan_waits_for_something_new_of_a_thing_or_for_the_words_it_names() {
        let finishing = "finishing ...".to_string();
        let recorded = "6.0 s recorded: play it back, record it again, or keep it".to_string();
        let anew = Awaiting { thing: "record".into(), before: Some(finishing.clone()), words: None, until: 0.0 };
        assert!(!anew.heard(Some(&finishing)));
        assert!(anew.heard(Some(&recorded)));
        let words = Awaiting { words: Some("recorded".into()), ..anew };
        assert!(!words.heard(None));
        assert!(!words.heard(Some(&finishing)));
        assert!(words.heard(Some(&recorded)));
    }
}
