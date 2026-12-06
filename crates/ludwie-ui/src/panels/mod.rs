//! The studio's panels. Each draws from the current `State` and pushes `Command`s; the studio applies simple edits
//! optimistically and sends everything to the server once per frame.

pub mod arrange;
pub mod assistants;
pub mod chat;
pub mod feedback;
pub mod graph;
pub mod harmony;
pub mod hears;
pub mod import;
pub mod inspector;
pub mod keys;
pub mod lanes;
pub mod library;
pub mod log;
pub mod markdown;
pub mod mixer;
pub mod palette;
pub mod parts;
pub mod phone;
pub mod publish;
pub mod radio;
pub mod record;
pub mod roll;
pub mod script;
pub mod sequencer;
pub mod transport;
pub mod verdict;

use eframe::egui::{self, Color32, RichText, Ui};
use ludwie_api::{Command, GenreInfo, SongView, SoundChoice, SoundList, State, TrackView, words};
use serde::{Deserialize, Serialize};

use crate::audio::Player;
use crate::theme::{self, TEXT_DIM, TEXT_FAINT};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tab {
    #[default]
    Sequencer,
    Mixer,
    Parts,
    Notes,
    Harmony,
    Script,
    Sounds,
    Graph,
    Log,
}

impl Tab {
    /// in the dock's order: the tabs for making the song, then the log at its right end (`at_the_end`). The script and
    /// the signal flow were tabs once, and are views of the song now (`Main`); a setting that names them still reads.
    pub const ALL: [Tab; 7] = [Tab::Sequencer, Tab::Parts, Tab::Notes, Tab::Harmony, Tab::Mixer, Tab::Sounds, Tab::Log];

    /// the tab for looking at what ludwie did, at the dock's right end
    pub fn at_the_end(self) -> bool {
        matches!(self, Tab::Log)
    }

    /// the view a tab of earlier studios stood for (the script and the signal flow), opened in its place
    pub fn as_main(self) -> Option<Main> {
        match self {
            Tab::Script => Some(Main::Script),
            Tab::Graph => Some(Main::Flow),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tab::Sequencer => "Drums",
            Tab::Mixer => "Mixer",
            Tab::Parts => "Instruments",
            Tab::Notes => "Notes",
            Tab::Harmony => "Chords",
            Tab::Script => "Script",
            Tab::Sounds => "Sounds",
            Tab::Graph => "Signal flow",
            Tab::Log => "Log",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Tab::Sequencer => "each section's drum pattern, step by step",
            Tab::Mixer => "every track's level, pan, effects and sends",
            Tab::Parts => "each instrument's style, sound, range and how busy it plays",
            Tab::Notes => "an instrument's notes over a chord progression, as a piano roll",
            Tab::Harmony => "the song's chord progressions, and which section plays which",
            Tab::Script => "the whole song as a ludwie script, to read, change and run",
            Tab::Sounds => "the sounds and drum kits ludwie can use, and packs of more",
            Tab::Graph => "how every track runs through its effects to the master",
            Tab::Log => "what ludwie did and said, newest last",
        }
    }
}

/// The three views of a song, which the main area switches between: the arrangement (its sections and tracks, where
/// the dock edits them), the signal flow (every track through its effects, its bus and the master, to the finished
/// song) and the script (the whole song as a ludwie script).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Main {
    #[default]
    Arrangement,
    Flow,
    Script,
}

impl Main {
    pub const ALL: [Main; 3] = [Main::Arrangement, Main::Flow, Main::Script];

    pub fn label(self) -> &'static str {
        match self {
            Main::Arrangement => "Arrangement",
            Main::Flow => "Signal flow",
            Main::Script => "Script",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Main::Arrangement => {
                "the song's sections and tracks, each cell a track playing in a section (Escape from the others)"
            }
            Main::Flow => {
                "every track through its effects, its bus and the master to the finished song, to change in place (G or 8)"
            }
            Main::Script => "the whole song as a ludwie script, to read, change and run (7)",
        }
    }
}

/// The height of the bar over the main area that holds the switcher between the song's views: the same in all three,
/// so that the switcher stays where it is while the view changes under it.
pub const VIEW_BAR_H: f32 = 34.0;

/// The bar over the main area, in `rect`: the switcher between the song's views at its left, where it stands in all
/// three, then what the view itself puts beside it (`tools`). True when the view switched.
pub fn view_bar(
    ui: &mut Ui,
    rect: egui::Rect,
    main: &mut Main,
    scene: &mut egui::Rect,
    tools: impl FnOnce(&mut Ui),
) -> bool {
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(10.0, 0.0))).layout(layout));
    let switched = views(&mut bar, main, scene);
    bar.add_space(12.0);
    tools(&mut bar);
    switched
}

/// `view_bar` across the top of what is left of `ui`, the room it takes left behind it
pub fn view_bar_top(ui: &mut Ui, main: &mut Main, scene: &mut egui::Rect, tools: impl FnOnce(&mut Ui)) -> bool {
    let rect =
        egui::Rect::from_min_size(ui.available_rect_before_wrap().min, egui::vec2(ui.available_width(), VIEW_BAR_H));
    let switched = view_bar(ui, rect, main, scene, tools);
    ui.advance_cursor_after_rect(rect);
    switched
}

/// The switcher between the song's three views (`Main`), in the view bar (`view_bar`); true when it switched. The
/// signal flow opens with all of it in view (its `scene` afresh).
pub fn views(ui: &mut Ui, main: &mut Main, scene: &mut egui::Rect) -> bool {
    let before = *main;
    let choices: Vec<(Main, &str, &str)> = Main::ALL.iter().map(|m| (*m, m.label(), m.tip())).collect();
    crate::widgets::segmented_small(ui, main, &choices);
    if *main == Main::Flow && before != Main::Flow {
        *scene = egui::Rect::ZERO;
    }
    *main != before
}

/// app-level requests from the panels
pub enum Action {
    Retry,
    UseDemo,
    /// back to the server the studio was started with
    Connect,
}

/// a recording to send to ludwie: to listen to, or to make a new song of in a genre (with a seed)
pub struct Listen {
    pub file: std::sync::Arc<crate::pick::Picked>,
    pub remake: Option<(String, Option<u64>)>,
    /// the remake a flip of it, a new song on its hook and pieces of it, rather than a rework of all of it
    pub flip: bool,
    /// the remake a rebuild of it, the song itself on ludwie's sounds, rather than a rework or a flip
    pub rebuild: bool,
    /// its vocals are to be sampled into the open song instead (the auto-sampler), in one of
    /// `ludwie_api::SAMPLING_WAYS` (its phrases when none)
    pub sample: bool,
    pub how: Option<String>,
    /// the sections it is sampled into (those that suit it when none), and how often a phrase comes round in them (as
    /// the song suits when none)
    pub sections: Vec<String>,
    pub every: Option<String>,
    /// its groove is to be taken for the open song's drum lanes instead
    pub groove: bool,
    /// the library's record of it, when a free library offered it (`LibraryHit::found`): what the demo's engine
    /// credits it by
    pub found: Option<serde_json::Value>,
    /// heard for the Add a recording window: the answer is that window's (`hear_recording`), not the studio's
    pub recording: bool,
    /// a remake's ticket, which a stop names it by (`Command::StopRemake`)
    pub ticket: Option<u64>,
    /// the span of it the person chose to sample, from where to where in seconds (`Command::SampleSong`'s `start` and
    /// `end`); none: ludwie chooses
    pub span: Option<(f64, f64)>,
}

/// what the studio knows about its connection
#[derive(Default)]
pub struct Link {
    pub label: String,
    pub mock: bool,
    /// the last state request succeeded
    pub online: bool,
    /// a state has arrived at least once
    pub ever: bool,
    pub error: Option<String>,
    pub retry_in: Option<f64>,
    /// "ludwie 0.1.0" from `/api/hello`
    pub server: Option<String>,
    /// that server is older than this studio, which then may not know all it asks of it
    pub older: bool,
    /// whether that server has ears, from `/api/hello` (the state says when they are still loading)
    pub ears: Option<bool>,
}

/// The Change the genre window: whether it is open, the genre the song is to be played in and those fused with it, the
/// search over the genres, and a seed for another take of it
#[derive(Default)]
pub struct ChangeGenreForm {
    pub open: bool,
    pub genre: String,
    /// the genres fused with it, in the fusion's order after its first: the last plays the drums
    pub with: Vec<String>,
    pub search: String,
    pub seed: String,
    /// the genre the song is in, which the window was opened on, and that its search is to take the keyboard
    pub was: String,
    pub focus: bool,
}

impl ChangeGenreForm {
    /// the window opened on the song's genre, `genre`: the one that leads it, and every one fused with it (as
    /// `trip_hop+idm` or `trip_hop+neo_soul+dub_techno+idm` says them), its search taking the keyboard
    pub fn open_on(&mut self, genre: &str) {
        let mut names = genre.split('+').map(str::to_string);
        self.genre = names.next().unwrap_or_default();
        self.with = names.collect();
        (self.open, self.search, self.seed, self.was, self.focus) =
            (true, String::new(), String::new(), genre.to_string(), true);
    }

    /// `genre` leading the song, no longer among those fused with it if it was
    pub fn lead(&mut self, genre: String) {
        self.with.retain(|g| *g != genre);
        self.genre = genre;
    }

    /// the genre as `Command::ChangeGenre` takes it: the one chosen, or it and those fused with it
    pub fn fused(&self) -> String {
        fusion(&self.genre, &self.with)
    }
}

/// `lead` and the genres fused with it as ludwie names the fusion (`trip_hop+neo_soul+idm`): each once, the lead first
pub fn fusion(lead: &str, with: &[String]) -> String {
    let mut names = vec![lead];
    for g in with {
        if !names.contains(&g.as_str()) {
            names.push(g);
        }
    }
    names.join("+")
}

pub struct NewSongForm {
    pub open: bool,
    pub genre: String,
    /// the genres fused with it, in order: each lends its sounds and styles, and the last plays the drums
    /// (`genres::get`)
    pub with: Vec<String>,
    /// More options opened (or closed) once, as a plan's step asks
    pub more: Option<bool>,
    pub seed: String,
    pub loops: bool,
    pub bpm: Option<f64>,
    pub key: Option<String>,
    /// build it on samples from free libraries, as asked here; none: as the genre does
    pub sampled: Option<bool>,
    /// what its phrase is searched for; empty: what the genre's producers dig for
    pub sample_search: String,
    /// how layered it is, from 0 to 1; none: as the genre is
    pub complexity: Option<f64>,
    /// what the genres shown are searched by (`ludwie_api::search_genres`); empty: all, by family
    pub genre_search: String,
    /// what the dialog starts the song from
    pub start: Start,
    /// what it does with a recording
    pub with_recording: WithRecording,
    /// how a recording is sampled into the song, by its name in `ludwie_api::SAMPLING_WAYS`
    pub sample_how: &'static str,
    /// the example song chosen, by its name (`ludwie_api::examples`)
    pub example: Option<&'static str>,
    /// a song this window asked for from a recording (a remake, a flip or a rebuild) is being made: the window closed
    /// meanwhile, by Cancel, its close button or Escape, stops it
    pub making: bool,
    /// the ticket of the remake it asked for (`Command::StopRemake`), which its stop names, so that a stop sent while the
    /// file is still on its way, or before the remake begins, still stops it
    pub ticket: Option<u64>,
}

/// what the New song dialog starts a song from
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Start {
    /// a genre, which the generator writes the song in
    #[default]
    Genre,
    /// a recording, remade, flipped, sampled or listened to
    Recording,
    /// a recording made at once from the microphone, which then goes as a recording chosen does
    Microphone,
    /// one of the example songs, as its script makes it
    Example,
}

/// what New song hears from the microphone while it records
pub struct Mic {
    pub hearing: crate::audio::record::Hearing,
    /// when it began (Record pressed, until the microphone opens: then the moment it opened, which its minute runs from),
    /// and whether it is stopping, its last audio still to come
    pub since: f64,
    pub stopping: bool,
    /// the loudest it heard, 0..1, and whether the input has opened
    pub loudest: f32,
    pub opened: bool,
}

/// what the New song dialog does with a recording
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WithRecording {
    #[default]
    Remake,
    Flip,
    Rebuild,
    Sample,
    Groove,
    Analyze,
}

impl NewSongForm {
    /// the genre as ludwie takes it: `trip_hop`, or `trip_hop+idm` (or `trip_hop+neo_soul+idm`) for a fusion
    pub fn genre_name(&self) -> String {
        fusion(&self.genre, &self.with)
    }

    /// set from a song's genre, every genre of a fusion included; it samples as that genre does until asked
    pub fn set_genre(&mut self, name: &str) {
        let mut parts = name.split('+');
        let genre = parts.next().unwrap_or(name).to_string();
        if genre != self.genre {
            self.sampled = None;
        }
        self.genre = genre;
        self.with = parts.map(String::from).collect();
    }

    /// `genre` leading the song, no longer among those fused with it if it was (as Change the genre's `lead`), and
    /// sampling as that genre does until asked otherwise
    pub fn lead(&mut self, genre: String) {
        self.with.retain(|g| *g != genre);
        self.genre = genre;
        self.sampled = None;
    }

    /// whether the song is built on samples, as the dialog shows it: as asked, else as the genre is by default
    pub fn sampling_on(&self, genres: &[GenreInfo]) -> bool {
        let sampling = genres.iter().find(|g| g.name == self.genre).and_then(|g| g.sampling.as_ref());
        sampling.is_some() && self.sampled.unwrap_or(sampling.is_some_and(|s| s.by_default))
    }

    /// the new song asked for: the words for its phrase go only with samples, as the dialog shows them
    pub fn command(&self, genres: &[GenreInfo]) -> Command {
        let words = self.sample_search.trim();
        Command::NewSong {
            genre: self.genre_name(),
            seed: self.seed.trim().parse().ok(),
            bpm: self.bpm,
            key: self.key.clone(),
            loops: self.loops,
            sampled: self.sampled,
            sample_search: Some(words.to_string()).filter(|w| !w.is_empty() && self.sampling_on(genres)),
            complexity: self.complexity,
        }
    }
}

#[derive(Default)]
pub struct ScriptEditor {
    pub text: String,
    /// the song's script the text started from
    pub base: String,
    pub dirty: bool,
    pub result: Option<(bool, String)>,
    pub cursor: Option<usize>,
    /// put the text cursor here next frame (after inserting a sound name)
    pub move_cursor: Option<usize>,
    pub awaiting: bool,
    /// the text the run awaited was sent with
    sent: Option<String>,
    pub filter: String,
    /// when a number was last nudged with the keys: the script runs once they rest
    pub nudged: Option<f64>,
    /// hide what the numbers set, at the end of each line
    pub no_hints: bool,
}

impl ScriptEditor {
    pub fn sync(&mut self, script: &str) {
        if !self.dirty {
            self.text = script.to_string();
            self.base = script.to_string();
        }
    }

    /// the run of the text as it is, awaited, which runs any number nudged before it too
    pub fn run(&mut self) -> Command {
        self.awaiting = true;
        self.result = None;
        self.sent = Some(self.text.clone());
        self.nudged = None;
        Command::RunScript { code: self.text.clone() }
    }

    /// what the run it awaited answered (none for a run that could not be sent): the text it ran is the song's now,
    /// and what was typed or nudged while it ran stays, for the next run
    pub fn ran(&mut self, answer: Result<(bool, String), String>) {
        self.awaiting = false;
        let sent = self.sent.take();
        self.result = Some(match answer {
            Ok((ok, message)) => {
                if ok && sent.is_none_or(|s| s == self.text) {
                    self.dirty = false;
                }
                (ok, message)
            }
            Err(e) => (false, e),
        });
    }
}

pub struct Toast {
    pub text: String,
    pub ok: bool,
    pub at: f64,
}

/// sequencer gesture in progress
pub enum Gesture {
    /// click-drag paints every touched cell on (or off)
    Paint { on: bool, touched: Vec<(usize, usize)> },
    /// shift-drag sets one cell's velocity
    Velocity { lane: usize, step: usize, start: f32, y0: f32 },
}

/// a new track, as the arrangement's "+ Track" menu is filling it in
#[derive(Default)]
pub struct AddTrackForm {
    /// the Add a track window, open
    pub open: bool,
    pub kind: AddKind,
    /// what a generated track is (drums, bass, strings ...), and the genre it is written in (empty: the song's)
    pub what: String,
    pub genre: String,
    /// a generated part in place of the song's part of its role
    pub replace: bool,
    /// a part's role: bass, chords, pad, keys, lead or arp
    pub role: String,
    /// left empty, a name made from the role or the sound
    pub name: String,
    /// left empty, a part plays what its genre draws
    pub sound: String,
    pub filter: String,
    /// the words to search the free libraries for a recording
    pub query: String,
    /// what a sampled track samples: `break`, `phrase`, `texture`, `vocal` or `stab` (a phrase when none)
    pub sample: String,
}

/// what the Add a track window adds
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AddKind {
    /// a track written the way a genre plays it (`Command::GenerateTrack`)
    #[default]
    Style,
    /// a part of a role of your own, which the theory engine writes
    Part,
    /// a drum lane of your own, to fill in the step sequencer
    Drum,
    /// a recording: a file of yours, one a free library offers, or one recorded now, each through its window
    Recording,
    /// a recording the free libraries offer for the song's genre, found with its producers' words and sampled in
    Sampled,
}

/// The window closing while the song has changes not saved (design 0026): not asked to, being asked about it, saving
/// before it closes, taking the copy kept against a crash away before it closes, or let close. Only the app's window
/// asks: a browser keeps nothing to ask about.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Closing {
    #[default]
    No,
    Asking,
    Saving,
    /// let go of the changes: the copy kept against a crash being taken away first
    Dropping,
    Done,
}

pub struct View {
    pub tab: Tab,
    pub section: usize,
    pub variant: String,
    pub gesture: Option<Gesture>,
    pub cell_menu: Option<(usize, usize)>,
    /// the trig the step sequencer's menu is editing: its lane, variant and step, and the trig as it stands
    pub trig_edit: Option<(String, String, usize, ludwie_api::TrigView)>,
    pub script: ScriptEditor,
    pub new_song: NewSongForm,
    pub change_genre: ChangeGenreForm,
    pub mutate_count: usize,
    pub keep_best: bool,
    pub generations: usize,
    pub children: usize,
    pub looping: bool,
    /// loop the selected section rather than the whole render
    pub loop_section: bool,
    pub log_filter: String,
    /// the title being written when the song's title is clicked to rename it
    pub rename: String,
    pub add_kind: String,
    pub add_bars: u32,
    pub drag_section: Option<usize>,
    /// the track selected, by name, as a click on its row or one of its cells selects it (with `section`, the cell)
    pub track: Option<String>,
    /// the arrangement's paint tool: a press switches a cell, and dragging along its row paints the others the same
    pub paint: bool,
    /// the view of the song the main area shows (`Main`)
    pub main: Main,
    /// arrangement painting: (switch on?, row, sections touched)
    pub layer_paint: Option<(bool, usize, Vec<usize>)>,
    pub prog_text: Vec<(String, String)>,
    pub chip_edit: String,
    pub toast: Option<Toast>,
    /// a download asked for, handed over once a render of the song as it was then is here
    pub download: Option<Download>,
    /// the song as a project file asked for (Export's Project file), which needs no render (`Backend::project_file`)
    pub project_file: bool,
    /// a file of ludwie's to save, from the export menu in the app: its path on ludwie and the name to save it as
    pub save_file: Option<(String, String)>,
    /// the window closing while the song had changes not saved: asked about, saving first, or let go (design 0026)
    #[cfg(not(target_arch = "wasm32"))]
    pub closing: Closing,
    /// the script reference (markdown from `/api/reference`), its window, and whether it is on its way
    pub reference: Option<String>,
    pub reference_open: bool,
    pub reference_loading: bool,
    /// the recording chosen for Analyze / Remake, what is to be done with it (sent by the app), and the last analysis
    /// (ok, text)
    pub audio_file: Option<std::sync::Arc<crate::pick::Picked>>,
    /// New song recording from the microphone, and why the last recording came to nothing
    pub mic: Option<Mic>,
    pub mic_failed: Option<String>,
    pub listen: Option<Listen>,
    pub analysis: Option<(bool, String)>,
    /// how a take is sung, as the server heard it, until the window showing it is closed
    pub heard: Option<(bool, String)>,
    /// what ludwie heard in the recording analyzed last, in its window while it plays
    pub hears: hears::Hears,
    pub analyzing: bool,
    pub library_filter: String,
    /// the section name being typed (section index, text), so incoming states do not overwrite it
    pub name_edit: Option<(usize, String)>,
    pub volume: f32,
    /// the song muted with the player's speaker, its volume kept to come back to
    pub muted: bool,
    pub sevenths: bool,
    pub assistants: assistants::Assistants,
    pub publish: publish::Publish,
    pub record: record::Record,
    /// the Add a recording window, and a take being trimmed
    pub import: import::Import,
    /// the command palette (Cmd+K)
    pub palette: palette::Palette,
    /// what the engine finds by meaning for the search fields (genres, sounds)
    pub search: Search,
    /// the window of the keys the studio answers to
    pub keys: keys::Keys,
    /// the Send feedback window
    pub feedback: feedback::Feedback,
    /// the chat with the assistants
    pub chat: chat::Chat,
    pub phone: phone::Phone,
    /// the radio: its window, and in the app the station, which plays on while the window is closed
    pub radio: radio::RadioView,
    /// the graph tab: the node chosen, and where its canvas looks
    pub graph: graph::GraphView,
    /// what a take's melody becomes when it turns into notes (`ludwie_api::NOTE_STYLES`)
    pub melody_style: String,
    /// the arrangement row whose menu is open (the row right-clicked: the pointer's press is gone once it opens)
    pub row_menu: Option<usize>,
    /// the arrangement's "+ Track" form
    pub add_track: AddTrackForm,
    /// the piano roll's part, progression, grid and drag
    pub roll: roll::RollView,
    /// the tour's step on screen, and whether it was taken or skipped (kept between runs)
    pub tour: Option<usize>,
    pub tour_done: bool,
    /// the tour ends with the question about usage statistics (the app, when it has not been answered)
    pub tour_asks: bool,
    /// the look the studio wears (kept between runs)
    pub look: crate::theme::Look,
    /// a theme of the person's own worn instead, by its name (kept between runs), and the themes added
    pub theme: Option<String>,
    pub themes: Vec<crate::themes::Theme>,
    /// whether a page speaks what has the keyboard (kept between runs; the app's window has the system's screen reader)
    pub speak: bool,
    pub anchors: crate::tour::Anchors,
    /// the update whose banner was put off with Later (until the next start)
    pub update_dismissed: Option<String>,
    /// the banner for an older ludwie on the port was put off with Later (until the next start)
    pub older_dismissed: bool,
    /// the folder the older ludwie's song was saved in when the studio took its port, to open here
    pub taken_song: Option<String>,
    /// "Check for updates" was asked for: say what it found
    pub update_asked: bool,
    /// the windows open, by the names `closable` gives them, the one opened last at the end
    pub opened: Vec<&'static str>,
}

impl Default for View {
    fn default() -> Self {
        View {
            tab: Tab::Sequencer,
            section: 0,
            variant: "main".into(),
            gesture: None,
            cell_menu: None,
            trig_edit: None,
            script: ScriptEditor::default(),
            change_genre: ChangeGenreForm::default(),
            new_song: NewSongForm {
                open: false,
                genre: "house".into(),
                with: Vec::new(),
                more: None,
                seed: String::new(),
                loops: false,
                bpm: None,
                key: None,
                sampled: None,
                sample_search: String::new(),
                complexity: None,
                genre_search: String::new(),
                start: Start::default(),
                with_recording: WithRecording::default(),
                sample_how: ludwie_api::SAMPLING_WAYS[0].0,
                example: None,
                making: false,
                ticket: None,
            },
            mutate_count: 4,
            keep_best: true,
            generations: 3,
            children: 6,
            looping: false,
            loop_section: false,
            log_filter: String::new(),
            rename: String::new(),
            add_kind: "drop".into(),
            add_bars: 8,
            drag_section: None,
            track: None,
            paint: false,
            main: Main::Arrangement,
            layer_paint: None,
            prog_text: Vec::new(),
            chip_edit: String::new(),
            toast: None,
            download: None,
            project_file: false,
            save_file: None,
            #[cfg(not(target_arch = "wasm32"))]
            closing: Closing::No,
            reference: None,
            reference_open: false,
            reference_loading: false,
            audio_file: None,
            mic: None,
            mic_failed: None,
            listen: None,
            analysis: None,
            heard: None,
            hears: hears::Hears::default(),
            analyzing: false,
            library_filter: String::new(),
            name_edit: None,
            volume: 0.9,
            muted: false,
            sevenths: true,
            assistants: assistants::Assistants::default(),
            publish: publish::Publish::default(),
            record: record::Record::default(),
            import: import::Import::default(),
            palette: palette::Palette::default(),
            search: Search::default(),
            keys: keys::Keys::default(),
            feedback: feedback::Feedback::default(),
            chat: chat::Chat::default(),
            phone: phone::Phone::default(),
            radio: radio::RadioView::default(),
            graph: graph::GraphView::default(),
            melody_style: "line".into(),
            row_menu: None,
            add_track: AddTrackForm { what: "bass".into(), role: "lead".into(), ..Default::default() },
            roll: roll::RollView::default(),
            tour: None,
            tour_done: false,
            look: crate::theme::Look::default(),
            theme: None,
            themes: Vec::new(),
            speak: false,
            tour_asks: false,
            anchors: crate::tour::Anchors::default(),
            opened: Vec::new(),
            update_dismissed: None,
            older_dismissed: false,
            taken_song: None,
            update_asked: false,
        }
    }
}

impl View {
    /// The answer to a recording sent to be listened to (`what`: "analyze", "remake", "sample_song" or
    /// "extract_groove"), shown under the buttons it was sent with. One that changed the song (or made one) closes the
    /// window too, so that the song shows with what changed in it: the toast every answer gets says what in its first
    /// line, and the render the change starts is on the busy line. What was heard in a recording analyzed shows in a
    /// window of its own (`hears`), which the words of the answer go with.
    pub fn listened(&mut self, what: &str, ok: bool, message: String) {
        self.analyzing = false;
        self.new_song.making = false;
        if ok && what == "analyze" && self.hears.is_open() {
            self.hears.said(&message);
            self.new_song.open = false;
            return;
        }
        if ok && what != "analyze" {
            self.new_song.open = false;
        }
        self.analysis = Some((ok, message));
    }

    /// the windows Escape closes, each by a name, and whether it is open
    fn closable(&mut self) -> [(&'static str, &mut bool); 11] {
        [
            ("keys", &mut self.keys.open),
            ("chat", &mut self.chat.open),
            ("reference", &mut self.reference_open),
            ("assistants", &mut self.assistants.open),
            ("phone", &mut self.phone.open),
            ("publish", &mut self.publish.open),
            ("import", &mut self.import.open),
            ("record", &mut self.record.open),
            ("new song", &mut self.new_song.open),
            ("change genre", &mut self.change_genre.open),
            ("add track", &mut self.add_track.open),
        ]
    }

    /// Keeps the order the windows were opened in (`opened`): once a frame, so that Escape knows the one in front.
    pub fn note_opened(&mut self) {
        let open: Vec<&'static str> = self.closable().into_iter().filter(|(_, o)| **o).map(|(w, _)| w).collect();
        self.opened.retain(|w| open.contains(w));
        for w in open {
            if !self.opened.contains(&w) {
                self.opened.push(w);
            }
        }
    }

    /// A window over the studio that takes its keys while it is open (New song, Change the genre, Add a track): the song
    /// behind it does not move, and the catalogue's keys do nothing.
    pub fn takes_the_keys(&self) -> bool {
        self.new_song.open || self.change_genre.open || self.add_track.open
    }

    /// Closes the window on top, as Escape does: the one opened last; one that records a take stays. Whether one was
    /// open.
    pub fn close_top(&mut self) -> bool {
        self.note_opened();
        let recording = self.record.recording();
        let Some(top) = self.opened.iter().rev().copied().find(|w| !(*w == "record" && recording)) else {
            return false;
        };
        for (w, open) in self.closable() {
            if w == top {
                *open = false;
            }
        }
        self.opened.retain(|w| *w != top);
        true
    }
}

/// what every panel gets for a frame
pub struct Cx<'a> {
    pub state: &'a mut State,
    pub view: &'a mut View,
    pub player: &'a mut Player,
    pub out: &'a mut Vec<Command>,
    pub sounds: Option<&'a SoundList>,
    /// the server's base URL (None in the demo)
    pub server: Option<&'a str>,
    pub now: f64,
}

impl Cx<'_> {
    /// tempo of what is playing: the render's, else the song's
    pub fn audio_bpm(&self) -> f64 {
        self.state
            .render
            .as_ref()
            .map(|r| r.bpm)
            .filter(|b| *b > 0.0)
            .or(self.state.song.as_ref().map(|s| s.bpm))
            .unwrap_or(120.0)
    }

    /// the playhead in bars (fractional)
    pub fn playhead_bar(&self) -> f64 {
        self.player.position() * self.audio_bpm() / 240.0
    }

    /// is the render older than the song (the server's `song_version` moved past it)
    pub fn render_stale(&self) -> bool {
        render_stale(self.state)
    }

    /// is any track soloed (then only soloed tracks play)
    pub fn any_solo(&self) -> bool {
        self.state.song.as_ref().is_some_and(any_solo)
    }
}

/// is the render older than the song, or only its first bars (the demo's preview while the rest renders)
pub fn render_stale(state: &State) -> bool {
    state.song.is_some()
        && state.render.as_ref().is_some_and(|r| r.version < state.song_version || r.url == ludwie_api::PREVIEW_URL)
}

/// A download asked for: the song's version when it was, and when, and which song it was (its title, genre and seed).
#[derive(Clone, Debug, PartialEq)]
pub struct Download {
    pub version: u64,
    pub asked: f64,
    pub song: Option<(String, String, u64)>,
    /// the format asked for (an `ExportFormat`'s spec), or None for the backend's own
    pub format: Option<String>,
}

/// what a download waits for
pub enum Due {
    /// a render of the song as it was asked for
    Wait,
    /// this one
    Render(ludwie_api::RenderView),
    /// none will come: why
    Off(&'static str),
}

impl Download {
    pub fn of(state: &State, now: f64, format: Option<String>) -> Download {
        Download { version: state.song_version, asked: now, song: state.song.as_ref().map(song_id), format }
    }

    /// Whether it is due: a render of the song asked for, once that song's version then is rendered; off when another
    /// song took its place, or no render came for `wait` seconds.
    pub fn due(&self, state: &State, now: f64, wait: f64) -> Due {
        if state.song.as_ref().map(song_id) != self.song {
            return Due::Off("another song took the place of the one asked for: download again");
        }
        match state.render.as_ref().filter(|r| r.version >= self.version && r.url != ludwie_api::PREVIEW_URL) {
            Some(r) => Due::Render(r.clone()),
            None if now - self.asked > wait => {
                Due::Off("no render came for it: render the song, then download it again")
            }
            None => Due::Wait,
        }
    }
}

fn song_id(s: &SongView) -> (String, String, u64) {
    (s.title.clone(), s.genre.clone(), s.seed)
}

pub fn any_solo(song: &SongView) -> bool {
    song.tracks.iter().any(|t| t.solo)
}

/// a sampled instrument rather than a synth preset (synths are the ones the server lists as such)
pub fn is_sampled(name: &str, sounds: Option<&SoundList>) -> bool {
    match sounds {
        Some(s) if !s.synths.is_empty() => !s.synths.iter().any(|x| x == name),
        _ => name.contains(':'),
    }
}

/// when default packs are missing, or lack instruments ludwie gained after they were installed: a line that says
/// so, and a button that downloads them
pub fn missing_packs(ui: &mut Ui, cx: &mut Cx) {
    let Some(list) = cx.sounds else { return };
    let wanted: Vec<&ludwie_api::PackInfo> = list.packs.iter().filter(|p| p.default && p.wanted()).collect();
    if wanted.is_empty() {
        return;
    }
    let downloading = cx.state.busy.as_deref().is_some_and(|b| b.starts_with("downloading"));
    let absent = wanted.iter().filter(|p| !p.installed).count();
    let lacking: usize = wanted.iter().map(|p| p.lacks.len()).sum();
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(packs_wanted(absent, lacking)).color(theme::TEXT_DIM));
        let size = download_size(wanted.iter().map(|p| p.download_mb()).sum());
        let what = if absent > 0 { "the packs" } else { "the instruments" };
        let button = egui::Button::new(format!("Download {what} ({size})"));
        if ui.add_enabled(!downloading, button).on_disabled_hover_text("downloading…").clicked() {
            cx.out.push(Command::InstallPacks { names: Vec::new() });
        }
    });
    ui.add_space(8.0);
}

/// what `missing_packs` says: `absent` default packs not installed, `lacking` instruments the installed ones lack
fn packs_wanted(absent: usize, lacking: usize) -> String {
    let (instruments, are, they) = if lacking == 1 {
        ("1 instrument".to_string(), "is", "it is")
    } else {
        (format!("{lacking} instruments"), "are", "they are")
    };
    match (absent, lacking) {
        (a, 0) => format!("{a} of the default sample packs are not installed, so their instruments are synthesized."),
        (0, _) => format!(
            "{instruments} added to the sample packs since you installed them {are} not downloaded, so {they} \
             synthesized."
        ),
        (a, _) => format!(
            "{a} of the default sample packs are not installed, and {instruments} added to the others since {are} \
             not downloaded, so they are synthesized."
        ),
    }
}

/// a download's size as a person reads it: in GB from one, else in MB
fn download_size(mb: f64) -> String {
    if mb >= 1000.0 { format!("{:.1} GB", mb / 1000.0) } else { format!("{:.0} MB", mb.max(1.0)) }
}

/// A sound a track may swap to, as a person reads it: a kit by its name, a synthesized drum by its tuning, an
/// instrument by its name with its pack's, a synth by its preset.
pub fn choice_label(c: &SoundChoice) -> String {
    match c.group.as_str() {
        "the genre's kits" | "other kits" => c.kind.clone(),
        "synthesized" => match c.name.rsplit_once(':') {
            Some((_, "0")) => "synthesized, as it is".into(),
            Some((_, n)) => format!("synthesized, tuned {n}"),
            None => c.name.clone(),
        },
        _ => words::name_in_words(&c.name),
    }
}

/// What the sound named `name` (a part's `preset`, a name a script writes) is, in a few words: a synth preset or a
/// drum voice as the engine says it, a recording by its pack.
pub fn sound_about(name: &str, sounds: Option<&SoundList>) -> Option<String> {
    if let Some(about) = sounds.and_then(|s| s.sound_about(name)) {
        return Some(about.to_string());
    }
    match name.split_once(':') {
        Some((pack, _)) => Some(format!("a recording from the {pack} pack")),
        None if sounds.is_some() && is_sampled(name, sounds) => Some("a recording from the installed packs".into()),
        None => None,
    }
}

/// How often a field's words go to the engine again while it found them by name only (a server answers so until its
/// model has downloaded, the demo until it has fetched its own), and for how long after they were typed, in seconds:
/// as the palette asks again
const AGAIN: (f64, f64) = (1.0, 60.0);
/// What the engine finds by meaning for the studio's search fields (`ludwie_intent::search`, through `GET
/// /api/search` or the demo's engine): the words to send, and each field's own words, answer and clock, so that a field
/// keeps its answer and asks again on its own however the others are typed in, and an answer for words a field no
/// longer shows (one typed a keystroke before, arriving late) is no field's.
#[derive(Default)]
pub struct Search {
    /// what to search among ("genres" or "sounds") and the words, for the app to send, oldest first
    pub asks: Vec<(String, String)>,
    fields: std::collections::HashMap<String, Field>,
    /// a field waits for the engine's model: the studio looks again in a second (`again`)
    waiting: bool,
}

/// One search field's words, what it searches among, the engine's answer for those words when it has come, and when
/// they were typed and last asked about (the studio's clock, in seconds)
#[derive(Default)]
struct Field {
    among: String,
    query: String,
    answer: Option<ludwie_api::Searched>,
    typed_at: f64,
    asked_at: f64,
}

impl Search {
    /// the engine's answer for some words (`Event::Searched`): every field that shows those words, among that list,
    /// keeps it
    pub fn heard(&mut self, found: ludwie_api::Searched) {
        let q = found.query.trim();
        for f in self.fields.values_mut().filter(|f| f.among == found.among && f.query == q) {
            f.answer = Some(found.clone());
        }
    }

    /// The names, best first, that the engine's answer for the words of the field `field` (`query`, among `among`)
    /// adds to `found`, what the field finds by its words itself: those near what the words mean. Asks the engine
    /// about the words when they change, and again every second for a minute while it found them by name only, until
    /// its model has come. Nothing until the answer for these very words is in, or when nothing is typed. `now` is the
    /// studio's clock.
    pub fn more(&mut self, field: &str, among: &str, query: &str, found: &[&str], now: f64) -> Vec<String> {
        let q = query.trim();
        let f = self.fields.entry(field.to_string()).or_default();
        if q.is_empty() {
            *f = Field::default();
            return Vec::new();
        }
        if f.query != q || f.among != among {
            *f = Field { among: among.to_string(), query: q.to_string(), answer: None, typed_at: now, asked_at: now };
            self.asks.push((among.to_string(), q.to_string()));
        }
        let Some(a) = &f.answer else { return Vec::new() };
        let names = a.names.iter().filter(|n| !found.contains(&n.as_str())).cloned().collect();
        if !a.by_meaning && now - f.typed_at < AGAIN.1 {
            self.waiting = true;
            if now - f.asked_at >= AGAIN.0 {
                f.asked_at = now;
                self.asks.push((among.to_string(), q.to_string()));
            }
        }
        names
    }

    /// How soon the studio should draw again, without input, for a field still waiting for the engine's model to ask
    /// its words again; none when no field waits. Once a frame, after the fields are drawn.
    pub fn again(&mut self) -> Option<f64> {
        std::mem::take(&mut self.waiting).then_some(AGAIN.0)
    }
}

/// what a search field calls the things it finds by meaning, past those its words find
pub const NEAR_MEANING: &str = "near what you mean";

/// Whether a search (in lower case; empty finds everything) finds the sound named `name`: by that name, by its name
/// in words as the studio shows it, or by what the engine says it is ("string ensemble" finds string_ensemble, "piano"
/// epiano, "hi-hat" hh).
pub fn finds_sound(query: &str, name: &str, sounds: Option<&SoundList>) -> bool {
    query.is_empty()
        || name.to_lowercase().contains(query)
        || words::name_in_words(name).to_lowercase().contains(query)
        || sounds.and_then(|s| s.sound_about(name)).is_some_and(|a| a.to_lowercase().contains(query))
}

/// A tooltip for something a script names: what it is, then the name a script writes for it.
pub fn named(about: Option<&str>, name: &str) -> String {
    match about.filter(|a| !a.is_empty()) {
        Some(about) => format!("{about}\nin a script: \"{name}\""),
        None => format!("in a script: \"{name}\""),
    }
}

/// a genre, or genres fused (`trip_hop+idm`), as a person reads it
pub fn genre_words(genre: &str) -> String {
    genre.split('+').map(words::name_in_words).collect::<Vec<_>>().join(" + ")
}

/// a pan typed or shown ("30% left", "L30", "centre", "-0.3") as the -1 (left) to 1 (right) it stands for
pub fn parse_pan(text: &str) -> Option<f64> {
    let t = text.trim().to_lowercase();
    if matches!(t.as_str(), "c" | "centre" | "center" | "middle") {
        return Some(0.0);
    }
    let amount = |s: &str| s.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| (v / 100.0).min(1.0));
    for (side, sign) in [("left", -1.0), ("right", 1.0)] {
        if let Some(how_far) = t.strip_suffix(side) {
            return if how_far.contains("all the way") { Some(sign) } else { amount(how_far).map(|v| sign * v) };
        }
    }
    for (side, sign) in [('l', -1.0), ('r', 1.0)] {
        if let Some(v) = t.strip_prefix(side).and_then(amount) {
            return Some(sign * v);
        }
    }
    t.parse::<f64>().ok().map(|v| v.clamp(-1.0, 1.0))
}

/// the sound a swap of `t` with none named gives it, as `choice_label` reads it
pub fn next_label(t: &TrackView) -> Option<String> {
    let next = t.next_swap.as_ref()?;
    Some(t.swaps.iter().find(|c| c.name == *next).map_or_else(|| next.clone(), choice_label))
}

/// The swap for track `t` onto `to`, or onto its next sound.
pub fn swap(t: &str, to: Option<&str>) -> Command {
    Command::SwapSound { track: Some(t.to_string()), to: to.map(str::to_string), only: None }
}

/// The sounds `t` may swap to, under how near its genre each is (those further afield in a menu of their own), the
/// one it plays ticked; the swap clicked.
pub fn swap_list(ui: &mut Ui, t: &TrackView) -> Option<Command> {
    let mut picked = None;
    let mut item = |ui: &mut Ui, c: &SoundChoice| {
        let playing = t.playing.as_ref() == Some(&c.name);
        let r = ui.selectable_label(playing, choice_label(c)).on_hover_text(format!("{} · {}", c.name, c.kind));
        if r.clicked() && !playing {
            picked = Some(swap(&t.name, Some(&c.name)));
            ui.close();
        }
    };
    let mut groups: Vec<&str> = Vec::new();
    for c in &t.swaps {
        if !groups.contains(&c.group.as_str()) {
            groups.push(&c.group);
        }
    }
    for g in groups {
        let of = t.swaps.iter().filter(|c| c.group == g);
        if g == "further afield" {
            ui.menu_button(g, |ui| {
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| of.for_each(|c| item(ui, c)));
            });
        } else {
            ui.label(small(g));
            of.for_each(|c| item(ui, c));
        }
    }
    picked
}

/// a centred hint for empty panels
pub fn empty(ui: &mut Ui, text: &str) {
    ui.add_space(24.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(text).color(TEXT_FAINT).size(13.0));
    });
}

/// the colour of a layer: its track's role when known, else its name
pub fn layer_color(song: &SongView, layer: &str) -> Color32 {
    let role = song
        .tracks
        .iter()
        .find(|t| t.name == layer)
        .map(|t| t.role.as_str())
        .or_else(|| song.parts.iter().find(|p| p.name == layer).map(|p| p.role.as_str()))
        .unwrap_or(layer);
    theme::role_color(role)
}

/// the synth presets offered to play a melody or a part played in
const MELODIC: &[&str] = &[
    "pluck",
    "bell",
    "epiano",
    "keys",
    "square_lead",
    "supersaw",
    "strings",
    "organ",
    "chip",
    "stab",
    "pad",
    "saw_lead",
    "pwm_lead",
    "whistle",
    "soft_lead",
    "glide_lead",
    "brass_lead",
    "fm_lead",
    "vox_lead",
    "tine_piano",
    "clav",
    "house_piano",
    "rock_organ",
    "brass_stab",
    "solina",
    "glass_pad",
    "pwm_pad",
    "vowel_pad",
    "fm_marimba",
    "fm_kalimba",
    "harp_pluck",
    "mallet",
    "cowbell_lead",
    "acid",
];

/// what may play a melody: the installed instruments (not a drum machine's hits), and the synths made for a line
pub fn melodic_sounds(sounds: Option<&SoundList>) -> (Vec<String>, Vec<String>) {
    let Some(s) = sounds else { return (Vec::new(), Vec::new()) };
    let instruments = s.instruments.iter().filter(|i| !i.contains(':')).cloned().collect();
    let synths = s.synths.iter().filter(|p| MELODIC.contains(&p.as_str())).cloned().collect();
    (instruments, synths)
}

pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).size(11.5).color(TEXT_DIM)
}

/// a percent typed or shown ("46", "46%", "1%") as the 0..1 it stands for, for a 0..1 a slider shows as a percent
pub fn percent(text: &str) -> Option<f64> {
    text.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0)
}

pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0);
    format!("{}:{:04.1}", (s / 60.0) as u64, s % 60.0)
}

/// a frame for one tab page
pub fn page_frame() -> egui::Frame {
    egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8))
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_tab_of_earlier_studios_opens_as_the_view_it_is_now() {
        assert_eq!(Tab::Script.as_main(), Some(Main::Script));
        assert_eq!(Tab::Graph.as_main(), Some(Main::Flow));
        assert!(Tab::ALL.iter().all(|t| t.as_main().is_none()), "the dock holds no view");
    }

    use super::*;
    use ludwie_api::{GenreSampling, RenderView};

    fn searched(among: &str, query: &str, names: &[&str], by_meaning: bool) -> ludwie_api::Searched {
        ludwie_api::Searched {
            query: query.into(),
            among: among.into(),
            names: names.iter().map(|n| n.to_string()).collect(),
            by_meaning,
        }
    }

    #[test]
    fn a_genre_chosen_to_lead_a_new_song_leaves_the_fusion_and_stays_out_of_it_when_another_leads() {
        let mut f = View::default().new_song;
        f.set_genre("house+trip_hop+idm");
        f.sampled = Some(true);
        f.lead("trip_hop".into());
        assert_eq!((f.genre_name(), f.sampled), ("trip_hop+idm".to_string(), None), "it leads, once");
        f.lead("dnb".into());
        assert_eq!(f.genre_name(), "dnb+idm", "the earlier lead does not come back into the fusion");
    }

    #[test]
    fn a_search_field_asks_once_its_words_change_and_adds_what_the_engine_found_for_those_very_words() {
        let mut search = Search::default();
        assert!(
            search.more("new", "genres", "jamaican vibes", &[], 0.0).is_empty(),
            "nothing until the engine answers"
        );
        assert_eq!(search.asks, [("genres".to_string(), "jamaican vibes".to_string())]);
        search.asks.clear();
        assert!(search.more("new", "genres", "jamaican vibes", &[], 0.1).is_empty() && search.asks.is_empty());
        search.heard(searched("genres", "jamaican vibes", &["reggae", "dancehall"], true));
        // what the field found itself is not offered again
        assert_eq!(search.more("new", "genres", "jamaican vibes ", &["dancehall"], 0.2), ["reggae"]);
        assert!(
            search.more("new", "genres", "jamaican", &[], 0.3).is_empty(),
            "new words: nothing until they are answered"
        );
        assert_eq!(search.asks, [("genres".to_string(), "jamaican".to_string())]);
        search.asks.clear();
        assert!(
            search.more("new", "genres", "", &[], 0.4).is_empty() && search.asks.is_empty(),
            "nothing typed asks nothing"
        );
        assert_eq!(search.again(), None, "nothing waits: the engine found them by meaning");
    }

    #[test]
    fn a_fields_answer_is_its_own_whatever_is_typed_in_another_or_arrives_late() {
        let mut search = Search::default();
        search.more("script", "sounds", "warm pad", &[], 0.0);
        search.heard(searched("sounds", "warm pad", &["pad_warm"], true));
        // a keystroke at a time in another field, each answered: the first field keeps its answer
        let typed = "jamaican vibes, roots";
        for (i, n) in (1..=typed.len()).enumerate() {
            search.more("new", "genres", &typed[..n], &[], 0.1 * i as f64);
            search.heard(searched("genres", &typed[..n], &["reggae"], true));
        }
        assert_eq!(search.more("script", "sounds", "warm pad", &[], 3.0), ["pad_warm"]);
        // an answer for words typed before arrives after the one for the words shown: it is no field's
        search.more("new", "genres", "dub", &[], 3.1);
        search.heard(searched("genres", "dub", &["dub"], true));
        search.heard(searched("genres", "du", &["dubstep"], true));
        assert_eq!(search.more("new", "genres", "dub", &[], 3.2), ["dub"]);
        // two fields showing the same words both take the answer for them
        search.more("change", "genres", "dub", &[], 3.3);
        assert_eq!(
            search.more("change", "genres", "dub", &[], 3.4),
            Vec::<String>::new(),
            "asked afresh for this field"
        );
        search.heard(searched("genres", "dub", &["dub", "reggae"], true));
        assert_eq!(search.more("change", "genres", "dub", &[], 3.5), ["dub", "reggae"]);
    }

    #[test]
    fn words_found_by_name_only_are_asked_about_again_every_second_until_the_engine_has_its_model() {
        let mut search = Search::default();
        search.more("script", "sounds", "glassy bell", &[], 10.0);
        search.asks.clear();
        search.heard(searched("sounds", "glassy bell", &[], false));
        assert!(search.more("script", "sounds", "glassy bell", &[], 10.5).is_empty());
        assert!(search.asks.is_empty(), "not again within the second");
        assert_eq!(search.again(), Some(AGAIN.0), "the studio looks again in a second");
        assert_eq!(search.again(), None, "once a frame");
        search.more("script", "sounds", "glassy bell", &[], 11.1);
        assert_eq!(search.asks, [("sounds".to_string(), "glassy bell".to_string())], "asked again");
        assert_eq!(search.again(), Some(AGAIN.0), "and still waiting, at the end of that frame");
        search.asks.clear();
        // the model has come: the answer by meaning is the field's, and nothing is asked again
        search.heard(searched("sounds", "glassy bell", &["bell_glass"], true));
        assert_eq!(search.more("script", "sounds", "glassy bell", &[], 12.5), ["bell_glass"]);
        assert_eq!((search.asks.is_empty(), search.again()), (true, None));
        // a minute after the words were typed, they are no longer asked about
        search.heard(searched("sounds", "glassy bell", &[], false));
        search.more("script", "sounds", "glassy bell", &[], 10.0 + AGAIN.1 + 1.0);
        assert_eq!((search.asks.is_empty(), search.again()), (true, None));
    }

    #[test]
    fn two_fields_waiting_for_the_model_each_ask_again_on_their_own_clock() {
        let mut search = Search::default();
        search.more("script", "sounds", "glassy bell", &[], 0.0);
        search.more("new", "genres", "jamaican vibes", &[], 0.5);
        search.asks.clear();
        search.heard(searched("sounds", "glassy bell", &[], false));
        search.heard(searched("genres", "jamaican vibes", &[], false));
        search.more("script", "sounds", "glassy bell", &[], 1.2);
        search.more("new", "genres", "jamaican vibes", &[], 1.2);
        assert_eq!(
            search.asks,
            [("sounds".to_string(), "glassy bell".to_string())],
            "only the field a second past its ask"
        );
        search.asks.clear();
        search.more("script", "sounds", "glassy bell", &[], 1.6);
        search.more("new", "genres", "jamaican vibes", &[], 1.6);
        assert_eq!(search.asks, [("genres".to_string(), "jamaican vibes".to_string())], "the other on its own clock");
    }

    /// one frame of a dialog on a screen of 1280 by 900, with `events`: its output
    #[cfg(not(target_arch = "wasm32"))]
    fn dialog_frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        show: fn(&egui::Context, &mut Cx),
        (state, view, player): (&mut State, &mut View, &mut Player),
    ) -> egui::FullOutput {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0));
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let mut out = Vec::new();
        let mut full = ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            let (state, view, player) = (&mut *state, &mut *view, &mut *player);
            let mut cx = Cx { state, view, player, out: &mut out, sounds: None, server: None, now: 0.0 };
            show(&ctx, &mut cx);
        });
        // the fonts' textures, which nothing draws here
        full.textures_delta.clear();
        full
    }

    /// The catalogue's keys reach nothing behind a window that takes them (Bugbot, on #445): ? pressed while Add a
    /// track is open does nothing, and opens the keys once it is closed.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_key_of_the_catalogue_does_nothing_behind_a_window_that_takes_the_keys() {
        let press = || {
            let (key, modifiers) = (egui::Key::Questionmark, egui::Modifiers::NONE);
            vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]
        };
        for add_track in [true, false] {
            let ctx = egui::Context::default();
            let (mut state, mut view, mut player) = (State::default(), View::default(), Player::new(&ctx));
            view.add_track.open = add_track;
            assert_eq!(view.takes_the_keys(), add_track);
            let answer: fn(&egui::Context, &mut Cx) = |ctx, cx| {
                keys::answer(ctx, cx);
            };
            dialog_frame(&ctx, press(), answer, (&mut state, &mut view, &mut player));
            assert_eq!(view.keys.open, !add_track, "? with Add a track open: {add_track}");
        }
    }

    /// Each dialog with a title band (`widgets::head`) closes from its close button: found as a screen reader finds
    /// it, by its name, and clicked.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn every_dialog_closes_from_the_close_button_of_its_title_band() {
        use egui::Role;
        // how a window is shown, and the flag that holds it open
        type Shown = fn(&egui::Context, &mut Cx);
        type Open = fn(&mut View) -> &mut bool;
        let dialogs: [(&str, Open, Shown); 4] = [
            ("Change the genre", |v| &mut v.change_genre.open, transport::change_genre_dialog),
            ("New song", |v| &mut v.new_song.open, transport::new_song_dialog),
            ("Publish", |v| &mut v.publish.open, publish::dialog),
            (
                "Connect an assistant",
                |v| &mut v.assistants.open,
                |ctx, cx| assistants::dialog(ctx, &mut cx.view.assistants, None),
            ),
        ];
        for (name, open, show) in dialogs {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let (mut state, mut view, mut player) = (State::default(), View::default(), Player::new(&ctx));
            *open(&mut view) = true;
            let mut frame = |events| dialog_frame(&ctx, events, show, (&mut state, &mut view, &mut player));
            // a window is laid out over its first frames before it is shown where it stays
            let mut shown = frame(Vec::new());
            for _ in 0..3 {
                shown = frame(Vec::new());
            }
            let tree = shown.platform_output.accesskit_update.expect("the screen reader's tree");
            let close = tree
                .nodes
                .iter()
                .filter(|(_, n)| n.role() == Role::Button && n.label() == Some("Close"))
                .filter_map(|(_, n)| n.bounds())
                .min_by(|a, b| a.y0.total_cmp(&b.y0))
                .unwrap_or_else(|| panic!("{name}: no close button"));
            let at = egui::pos2(((close.x0 + close.x1) / 2.0) as f32, ((close.y0 + close.y1) / 2.0) as f32);
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(at), button(true)]);
            frame(vec![button(false)]);
            assert!(!*open(&mut view), "{name}: still open after its close button was clicked");
        }
    }

    #[test]
    fn escape_closes_the_window_opened_last_first() {
        let mut v = View::default();
        v.new_song.open = true;
        v.note_opened();
        v.keys.open = true;
        v.note_opened();
        v.assistants.open = true;
        assert!(v.close_top() && !v.assistants.open && v.keys.open, "the one in front, opened since a frame");
        assert!(v.close_top() && !v.keys.open && v.new_song.open);
        assert!(v.close_top() && !v.new_song.open);
        assert!(!v.close_top(), "none open");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_change_genre_window_keeps_every_genre_of_a_fusion_and_none_twice() {
        let mut f = ChangeGenreForm::default();
        f.open_on("trip_hop+neo_soul+dub_techno+idm");
        assert_eq!((f.genre.as_str(), f.fused()), ("trip_hop", "trip_hop+neo_soul+dub_techno+idm".to_string()));
        assert_eq!(f.with, ["neo_soul", "dub_techno", "idm"]);
        // a genre of the fusion chosen to lead it leads the rest
        f.lead("idm".into());
        assert_eq!(f.fused(), "idm+neo_soul+dub_techno");
        f.lead("house".into());
        assert_eq!(f.fused(), "house+neo_soul+dub_techno");
        f.open_on("trip_hop+idm");
        assert_eq!(f.fused(), "trip_hop+idm");
        // a genre named twice, or the lead among those fused, is named once
        f.with = vec!["idm".into(), "trip_hop".into(), "idm".into()];
        assert_eq!(f.fused(), "trip_hop+idm");
        let mut n = View::default().new_song;
        n.set_genre("trip_hop+neo_soul+dub_techno+idm");
        assert_eq!((n.genre.as_str(), n.genre_name()), ("trip_hop", "trip_hop+neo_soul+dub_techno+idm".to_string()));
    }

    #[test]
    fn a_tracks_sound_reads_in_words_as_the_engine_describes_it() {
        use ludwie::model::{Layer, Sound};
        use ludwie::synth::drums::{DrumParams, DrumVoice};
        let synth = |p: &str| Sound::Synth { preset: p.into(), patch: ludwie::synth::presets::get(p).unwrap() };
        let words = |s: Sound| words::sound_in_words(&s.describe());
        assert_eq!(words(synth("deep_bass")), "deep bass");
        assert_eq!(words(Sound::Instrument { name: "tr909:bd".into(), label: "bd".into() }), "kick (TR-909)");
        assert_eq!(
            words(Sound::Instrument { name: "salamander:piano".into(), label: String::new() }),
            "piano (salamander)"
        );
        let hat = DrumVoice::ClosedHat;
        assert_eq!(words(Sound::Drum { voice: hat, params: DrumParams::default_for(hat) }), "synthesized closed hat");
        let rack = Sound::Rack {
            layers: vec![
                Layer { band: Some([0.0, 90.0]), ..Layer::of(synth("sub_bass")) },
                Layer { band: Some([90.0, 1200.0]), ..Layer::of(synth("reese")) },
            ],
        };
        assert_eq!(words(rack), "layers: sub bass under 90 Hz + reese from 90 Hz to 1.2 kHz");
    }

    #[test]
    fn a_sound_is_found_by_its_name_by_its_words_or_by_what_it_is() {
        let list = SoundList {
            synths: vec!["epiano".into()],
            drums: vec!["hh".into()],
            about: vec![("epiano".into(), "FM tine electric piano".into()), ("hh".into(), "closed hi-hat".into())],
            ..Default::default()
        };
        let finds = |query: &str, name: &str| finds_sound(query, name, Some(&list));
        assert!(finds("", "anything"));
        assert!(finds("string_ens", "string_ensemble"), "by its name");
        assert!(finds("string ensemble", "string_ensemble"), "by its words");
        assert!(finds("ensemble (vsco", "vsco2:string_ensemble"), "a pack's with its pack");
        assert!(finds("tine", "epiano"), "by what it is");
        assert!(finds("hi-hat", "hh"));
        assert!(!finds("bass", "epiano"));
    }

    #[test]
    fn a_pan_reads_back_from_its_words_and_numbers() {
        for (typed, pan) in
            [("centre", 0.0), ("30% left", -0.3), ("25% right", 0.25), ("all the way left", -1.0), ("L40", -0.4)]
        {
            assert_eq!(parse_pan(typed), Some(pan), "{typed}");
        }
        assert_eq!(parse_pan("-0.5"), Some(-0.5));
        assert_eq!(parse_pan(&words::pan_in_words(0.7)), Some(0.7));
        assert_eq!(parse_pan("somewhere"), None);
    }

    #[test]
    fn a_percent_reads_as_the_percent_it_shows() {
        assert_eq!(percent("46"), Some(0.46));
        assert_eq!(percent("46%"), Some(0.46));
        assert_eq!(percent(" 1 % "), Some(0.01));
        assert_eq!(percent("100%"), Some(1.0));
        assert_eq!(percent("loud"), None);
    }

    #[test]
    fn a_number_nudged_while_the_script_runs_stays_for_the_next_run() {
        let mut ed = ScriptEditor { text: "tempo(120);".into(), dirty: true, ..Default::default() };
        assert!(matches!(ed.run(), Command::RunScript { code } if code == "tempo(120);"));
        ed.text = "tempo(121);".into();
        ed.ran(Ok((true, "ran".into())));
        assert!(ed.dirty && !ed.awaiting);
        ed.sync("tempo(120);");
        assert_eq!(ed.text, "tempo(121);", "the song the earlier run made does not take the nudge back");
        ed.run();
        ed.ran(Ok((true, "ran".into())));
        assert!(!ed.dirty);
        ed.sync("tempo(121);");
        assert_eq!(ed.text, "tempo(121);");
        // one refused, or not sent, leaves the text to fix
        ed.text = "nope(".into();
        ed.dirty = true;
        ed.run();
        ed.ran(Ok((false, "nope is not a function".into())));
        assert!(ed.dirty && ed.result == Some((false, "nope is not a function".into())));
        ed.run();
        ed.ran(Err("offline".into()));
        assert!(ed.dirty && ed.result == Some((false, "offline".into())) && !ed.awaiting);
        // a run made by hand after a nudge runs it, and the nudge waits to run no more
        ed.nudged = Some(1.0);
        ed.run();
        assert_eq!(ed.nudged, None);
    }

    #[test]
    fn the_tabs_at_the_end_of_the_dock_come_last() {
        let first = Tab::ALL.iter().position(|t| t.at_the_end()).unwrap_or(Tab::ALL.len());
        assert!(Tab::ALL[first..].iter().all(|t| t.at_the_end()), "{:?}", Tab::ALL);
        // the log: the script and the signal flow are the song's views now, not tabs (`Main`)
        assert_eq!(Tab::ALL.iter().filter(|t| t.at_the_end()).collect::<Vec<_>>(), [&Tab::Log]);
    }

    #[test]
    fn an_answer_that_changed_the_song_closes_the_window_it_came_from_and_an_analysis_or_a_refusal_keeps_it_open() {
        let mut v = View::default();
        let answers = [
            ("analyze", true, true),
            ("sample_song", false, true),
            ("sample_song", true, false),
            ("extract_groove", true, false),
            ("remake", true, false),
        ];
        for (what, ok, open) in answers {
            (v.new_song.open, v.analyzing) = (true, true);
            v.listened(what, ok, format!("{what}: what came of it\nwhere each piece went"));
            assert_eq!((v.new_song.open, v.analyzing), (open, false), "{what} {ok}");
            assert_eq!(v.analysis, Some((ok, format!("{what}: what came of it\nwhere each piece went"))));
        }
    }

    #[test]
    fn every_synth_made_for_a_line_is_offered_to_play_a_melody() {
        use ludwie::synth::presets;
        for p in presets::for_role("lead").into_iter().chain(presets::for_role("arp")) {
            assert!(MELODIC.contains(&p), "{p} is made for a line, but the melody pickers leave it out");
        }
    }

    #[test]
    fn the_new_song_asked_for_samples_as_the_dialog_shows_it() {
        let genre = |name: &str, by_default: bool| GenreInfo {
            name: name.into(),
            sampling: Some(GenreSampling { by_default, roles: Vec::new() }),
            ..Default::default()
        };
        let genres =
            [genre("house", false), genre("trip_hop", true), GenreInfo { name: "mine".into(), ..Default::default() }];
        let mut f = View::default().new_song;
        let asked = |f: &NewSongForm| match f.command(&genres) {
            Command::NewSong { sampled, sample_search, .. } => (sampled, sample_search),
            _ => unreachable!("a new song"),
        };
        // house as it is: no samples, and words typed under another genre do not ask for them
        f.sample_search = " 70s soul ".into();
        assert_eq!(asked(&f), (None, None));
        f.sampled = Some(true);
        assert_eq!(asked(&f), (Some(true), Some("70s soul".into())));
        // another genre samples as it does: trip-hop is, with the words
        f.set_genre("trip_hop");
        assert_eq!(asked(&f), (None, Some("70s soul".into())));
        f.sampled = Some(false);
        assert_eq!(asked(&f), (Some(false), None));
        // a genre that says nothing of what it samples sends no words
        f.set_genre("mine");
        assert!(!f.sampling_on(&genres) && asked(&f).1.is_none());
    }

    #[test]
    fn a_download_waits_for_its_songs_render_and_is_off_when_another_song_comes() {
        let song = |title: &str| SongView { title: title.into(), genre: "trap".into(), seed: 1, ..Default::default() };
        let render = |version| Some(RenderView { version, ..Default::default() });
        let mut state =
            State { song: Some(song("Liquid Signal")), song_version: 4, render: render(3), ..Default::default() };
        let d = Download::of(&state, 10.0, None);
        assert!(matches!(d.due(&state, 11.0, 300.0), Due::Wait), "render 3 is from before the click");
        state.render = render(4);
        assert!(matches!(d.due(&state, 12.0, 300.0), Due::Render(r) if r.version == 4));
        state.render = render(3);
        assert!(matches!(d.due(&state, 400.0, 300.0), Due::Off(why) if why.contains("no render came")));
        state.song = Some(song("Static Haze"));
        state.render = render(9);
        assert!(
            matches!(d.due(&state, 12.0, 300.0), Due::Off(why) if why.contains("another song")),
            "a newer render, of another song"
        );
    }

    #[test]
    fn the_packs_line_says_what_is_not_downloaded_and_how_much_downloading_it_takes() {
        assert_eq!(
            packs_wanted(8, 0),
            "8 of the default sample packs are not installed, so their instruments are synthesized."
        );
        assert_eq!(
            packs_wanted(0, 1),
            "1 instrument added to the sample packs since you installed them is not downloaded, so it is synthesized."
        );
        assert_eq!(
            packs_wanted(2, 22),
            "2 of the default sample packs are not installed, and 22 instruments added to the others since are not \
             downloaded, so they are synthesized."
        );
        assert_eq!(download_size(3240.0), "3.2 GB");
        assert_eq!(download_size(31.4), "31 MB");
        assert_eq!(download_size(0.2), "1 MB");
    }
}
