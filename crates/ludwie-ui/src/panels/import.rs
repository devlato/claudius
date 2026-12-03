//! The Add a recording window: a song or a sound of the person's own, chosen or dropped on the studio, or one a free
//! online library offers (searched for and heard first). What ludwie hears in it shows before anything is asked: its
//! length, tempo and key, whether a voice sings in it, its sections over its waveform and the phrases its voice sings
//! (each to hear). The ways it can go in are cards (added whole as a take, its sung phrases chosen first, a passage,
//! chops, a stab), and where it plays and how often are plain choices. The Sample window shows the phrases offered,
//! to hear and tick. Trimming a take is a window of its own (`Trim`), opened from its track's menu.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use ludwie_api::{Command, LibraryHit, Listened, PieceView};

use super::Cx;
use super::record::ROLES;
use crate::audio::{Player, Source};
use crate::pick::{self, Picked, Want};
use crate::theme::{self, ACCENT, LINE, RAISED, RAISED_HI, TEXT_DIM, TEXT_FAINT, WELL};
use crate::widgets::{self, Icon};

/// a file fetched, or why not
type Fetched = Result<Vec<u8>, String>;

/// how wide the window is
const WIDTH: f32 = 760.0;

/// The ways a recording goes into the song, as the window's cards offer them: by name ("whole", "pieces" for every kind
/// of piece of it to choose from, or one of `ludwie_api::SAMPLING_WAYS`), its icon, its name on the card, and what it
/// does.
const WAYS: [(&str, Icon, &str, &str); 7] = [
    (
        "vocals",
        Icon::Voice,
        "Its vocals",
        "its voice through the song: its verses over the song's verses, its choruses over its hooks",
    ),
    ("whole", Icon::Sample, "Whole", "all of it as a track, from the start of a section; trim it later"),
    ("phrases", Icon::Melody, "Its sung phrases", "the phrases its voice sings, each whole, to hear and pick first"),
    (
        "pieces",
        Icon::Pad,
        "Pieces of it",
        "its drums, its bass line, loops of it and its phrases, to hear and pick first",
    ),
    ("passage", Icon::Loop, "A passage", "a verse or a chorus of it, the song's chords following it there"),
    ("chops", Icon::Keys, "Chops", "its voice sliced and played in a new rhythm, like an instrument"),
    ("stabs", Icon::Drum, "A stab", "one short syllable struck on a few beats, like a drum"),
];

/// what "Its vocals" does to the song, said under the ways before it is done; and why the browser cannot
const VOCALS_DOES: &str = "The song's sections follow the recording's, bar for bar: its verses sing over the song's \
     verses and its choruses over its hooks, whole, at its tempo, in its key and on its chords. The song keeps its own \
     drums, sounds and mix; undo takes it all back.";
const VOCALS_IN_A_BROWSER: &str = "In a browser ludwie cannot take a voice apart from the band yet. The desktop app \
     can: it puts the recording's voice through the song, each verse and chorus where it belongs.";
/// what its sung phrases are in a browser, which cannot take the voice apart from the band (measured on JamendoLyrics'
/// 79 songs, 22 November: 46% of the boxes found in the whole mix were shorter than 1.5 s, the songs' lines 3 s long)
const PHRASES_IN_A_BROWSER: &str = "In a browser ludwie hears the voice inside the whole mix, so the phrases it finds \
     are rough, many shorter than a sung line. The desktop app takes the voice apart from the band first and finds its \
     phrases whole.";
/// where the desktop app is downloaded
pub(super) const GET_THE_APP: &str = "https://ludwie.com/#install";

/// How often a phrase comes round in its sections (`Command::KeepPieces`'s `every`): none as the song suits, by its
/// genre and what plays there; each with its words on the window and what it does.
const EVERY: [(Option<&str>, &str, &str); 5] = [
    (None, "As the song suits", "by its genre and what plays there"),
    (Some("once"), "Once, as it starts", "a phrase sung once as each section starts"),
    (Some("4"), "Every 4 bars", "a phrase sung once every 4 bars, silence between"),
    (Some("8"), "Every 8 bars", "a phrase sung once every 8 bars, silence between"),
    (Some("through"), "All through it", "its phrases sung all through each section"),
];

/// the window, and the recording it holds
#[derive(Default)]
pub struct Import {
    pub open: bool,
    pub file: Option<Arc<Picked>>,
    /// the library's recording it holds: what the song credits, and, with a ludwie, what it is added by
    hit: Option<LibraryHit>,
    /// what ludwie heard in the recording held, and why it could not hear it
    heard: Option<Box<Listened>>,
    heard_failed: Option<String>,
    /// The recording held, to send to be heard for the window (`next_to_hear`); which recording held it is, counted, so
    /// that what was heard in one held before is known for that; and the one sent and not answered yet, by its name and
    /// its count, and whether what was heard in it has come. One goes at a time, so that the answer to it, which says
    /// it is the window's (`hear_recording`) but not which recording it was, is known for it.
    hear_it: Option<Arc<Picked>>,
    held: u64,
    asked: Option<(String, u64, bool)>,
    /// what was heard in the recording the Sample window offers pieces of, and which held it was: its timeline
    offer_heard: Option<Box<Listened>>,
    offer_held: u64,
    /// the section it starts with (the song's first when empty), the role it plays and its track's name
    from: String,
    role: String,
    name: String,
    /// the recording on its way to ludwie, as a take
    pub upload: Option<super::record::Upload>,
    /// the recording on its way, whose answer is awaited: one chosen meanwhile stays when it is added
    sending: Option<Sent>,
    /// what ludwie said of the last one, and whether it was added
    said: Option<(bool, String)>,
    /// a take being trimmed
    pub trim: Option<Trim>,
    /// the recording is to be added whole now, as its button adds it (a scripted run's `import:whole`)
    pub whole: bool,
    /// the words to search the libraries for, and whether the search shows while a recording is held
    query: String,
    browse: bool,
    /// a search for the app to send, and whether one is out
    pub search: Option<String>,
    searching: bool,
    /// what the last search found, or why nothing
    hits: Option<Result<Vec<LibraryHit>, String>>,
    /// a library's recording being fetched: to hold, in the demo; to hear what is in it, with a ludwie, which holds
    /// it by its id already
    fetching: Option<(LibraryHit, Receiver<Fetched>, bool)>,
    /// what plays to be heard (a library's recording, a piece by its URL, or a phrase on the timeline), the words it
    /// goes by, and the player it plays in
    hearing: Option<String>,
    hearing_as: String,
    player: Option<Player>,
    /// the phrase heard on the timeline, from where to where in the recording, in seconds (it plays from the click,
    /// once the recording is here, and stops at its end); and what the player has of the recording
    span: Option<(f64, f64)>,
    span_source: Option<String>,
    /// why the last one to be heard did not play
    play_said: Option<String>,
    /// a recording to hear, fetched and decoded in the app, arriving: which one, and the decoding
    decoding: Option<(String, Receiver<Result<crate::audio::Pcm, String>>)>,
    /// the search's recording to use now, by its place in the list, as its Choose button chooses it (a scripted run's
    /// `import:use:<n>`)
    pub use_nth: Option<usize>,
    /// the first recording the search offers to be taken up once it is listed (+ Track's Sampled), until another search,
    /// a recording dropped in or chosen, or the window closing (`forget_sampled`)
    take_first: bool,
    /// a piece to hear now, by its id, treated or as it was cut, as its button plays it (a scripted run's
    /// `import:hear:<n>[:treated]`)
    pub hear_now: Option<(u32, bool)>,
    /// a recording held, to send for the auto-sampler's pieces (`/api/sample/pieces`)
    pub offer: Option<Offer>,
    /// whether the Sample window offers every kind of piece (the way Pieces of it), not its phrases alone
    every_kind: bool,
    /// the recording held is to be sampled now, as its Choose its phrases button samples it (a scripted run's
    /// `import:sample`)
    pub sample_now: bool,
    /// the way it goes in, by its name in `WAYS`; its sung phrases when none is chosen
    how: &'static str,
    /// the sections a sample of it plays in (those that suit it when none), and how often a phrase comes round there
    places: Vec<String>,
    every: Option<&'static str>,
    /// the Sample window, which shows the pieces offered: whether it is open, what ludwie said, and for each piece
    /// of the take it shows whether it goes into the song and whether treated
    pub sampling: bool,
    /// the Add a recording window was drawn this frame: its pieces, chosen in it, take its place from the next, so that
    /// one window holds its place in a frame (the two share it)
    drawn: bool,
    pub sample_said: Option<(bool, String)>,
    choices: (u64, Vec<Choice>),
    /// the offer asked for is on its way: the one ludwie holds meanwhile is the last one's, which is not shown; and
    /// the state's version it comes in, which the answer says (the state before it still holds the last one's)
    awaiting: bool,
    offer_version: u64,
    /// the pieces chosen are in the song: the window closes
    kept: bool,
    /// the span of the recording the person chose on its timeline to sample, from where to where in seconds, on its bar
    /// lines or beats (`snapped`); none: ludwie chooses
    pub chosen: Option<(f64, f64)>,
    /// where a drag on the timeline that chooses it is anchored, in seconds, while it is under way
    drag: Option<f64>,
    /// a span to choose once the recording held is heard (a scripted run's `import:span:<from>:<to>`): what is sampled
    /// meanwhile waits for it
    pub span_next: Option<(f64, f64)>,
    /// the span chosen plays round and round, as its Hear it button plays it
    looping: bool,
    /// the span the Sample window's pieces were cut from, when the person chose one: what its headings say
    offer_span: Option<(f64, f64)>,
}

/// A recording held, sent for the auto-sampler's pieces (`/api/sample/pieces`): the library's record of it, when a free
/// library offered it (which the demo's engine credits it by), the kinds of piece asked for (every kind it holds, when
/// none), and the span of it chosen by hand to offer pieces of (all of it, when none).
pub struct Offer {
    pub file: Arc<Picked>,
    pub found: Option<serde_json::Value>,
    pub kinds: Vec<String>,
    pub span: Option<(f64, f64)>,
}

/// what to do with a piece the auto-sampler offers
#[derive(Clone, Copy)]
struct Choice {
    used: bool,
    treated: bool,
    /// chopped onto pads rather than kept whole
    chopped: bool,
}

/// A menu of the ways to sample a recording (`ludwie_api::SAMPLING_WAYS`, or some of them), each in a few words and
/// what it does on hover; `how` holds the name of the one chosen, the first offered when it is none of them.
pub(super) fn way_menu(ui: &mut egui::Ui, id: &str, how: &mut &'static str, ways: &[(&'static str, &str, &str)]) {
    if !ways.iter().any(|w| w.0 == *how) {
        *how = ways[0].0;
    }
    let (words, about) = ways.iter().find(|w| w.0 == *how).map_or(("", ""), |w| (w.1, w.2));
    egui::ComboBox::from_id_salt(id)
        .selected_text(words)
        .width(210.0)
        .show_ui(ui, |ui| {
            for (name, words, about) in ways {
                ui.selectable_value(how, *name, *words).on_hover_text(*about);
            }
        })
        .response
        .on_hover_text(about);
}

/// what the window sent: a recording it holds, or a library's, by its id
enum Sent {
    File(Arc<Picked>),
    Hit(String),
}

/// a take's trim, as the window sets it: from where to where in its recording, in seconds
pub struct Trim {
    pub track: String,
    pub seconds: f64,
    pub start: f64,
    pub end: f64,
}

impl Trim {
    pub fn of(track: &str, seconds: f64) -> Trim {
        Trim { track: track.to_string(), seconds, start: 0.0, end: seconds }
    }
}

/// a span of the recording marked on the timeline: a phrase its voice sings, or a piece offered (numbered), lit when
/// it is chosen
struct Mark {
    from: f64,
    to: f64,
    number: Option<u32>,
    on: bool,
}

impl Import {
    /// a recording dropped on the studio or chosen, read, to add: what ludwie hears in it is asked for at once
    pub fn holds(&mut self, file: Picked) {
        self.forget_sampled();
        let file = Arc::new(file);
        (self.file, self.hit, self.open, self.said, self.browse) = (Some(file.clone()), None, true, None, false);
        self.heard_anew(file);
    }

    /// another recording is held: what was heard in the last one is forgotten, and `file`, when there is one, is to be
    /// heard for the window
    fn held_anew(&mut self, file: Option<Arc<Picked>>) {
        self.held += 1;
        (self.heard, self.heard_failed, self.hear_it) = (None, None, file);
        // a span chosen in another recording is not this one's
        (self.chosen, self.drag) = (None, None);
        self.stop_loop();
    }

    /// the span chosen no longer plays round and round
    fn stop_loop(&mut self) {
        if std::mem::take(&mut self.looping)
            && let Some(player) = self.player.as_mut()
        {
            player.set_loop(None);
            player.pause();
            self.hearing = None;
        }
    }

    fn heard_anew(&mut self, file: Arc<Picked>) {
        self.held_anew(Some(file));
    }

    /// The recording to send to be heard for the window now: none while the last one sent is not answered yet, which
    /// it waits for.
    pub fn next_to_hear(&mut self) -> Option<Arc<Picked>> {
        if self.asked.is_some() {
            return None;
        }
        let file = self.hear_it.take()?;
        self.asked = Some((file.name.clone(), self.held, false));
        Some(file)
    }

    /// whether ludwie is still to say what it hears in the recording held
    fn listening(&self) -> bool {
        self.hear_it.is_some() || self.asked.as_ref().is_some_and(|(_, h, heard)| *h == self.held && !heard)
    }

    /// whether what ludwie heard in the recording named `name` is the window's, which asked for it
    pub fn wants(&self, name: &str) -> bool {
        self.asked.as_ref().is_some_and(|(n, _, heard)| n == name && !heard)
    }

    /// What ludwie heard in the recording the window asked about, which comes before the answer: kept when it is the
    /// one held, and the Sample window's timeline when it is the one it offers pieces of.
    pub fn heard_it(&mut self, heard: Box<Listened>) {
        let Some((name, held, got)) = self.asked.as_mut() else { return };
        if *name != heard.name || *got {
            return;
        }
        let held = *held;
        *got = true;
        if held == self.offer_held && self.sampling && self.offer_heard.is_none() {
            self.offer_heard = Some(heard.clone());
        }
        if held == self.held {
            self.heard = Some(heard);
        }
    }

    /// ludwie's answer to the recording the window sent to be heard (`hear_recording`), after what it heard in it:
    /// when nothing came, why, in the window, if it is the one still held
    pub fn hearing_answered(&mut self, ok: bool, message: &str) {
        let Some((_, held, heard)) = self.asked.take() else { return };
        if !heard && held == self.held {
            let why = if ok { "ludwie said nothing of what it heard in it" } else { message };
            self.heard_failed = Some(why.to_string());
        }
    }

    /// the window open, searching the libraries for `words`, as its Search button searches them (the "+ Track"
    /// menu's search, a scripted run's `import:search:<words>`)
    pub fn search_for(&mut self, words: &str) {
        self.forget_sampled();
        (self.open, self.browse) = (true, true);
        self.query = words.to_string();
        (self.search, self.searching, self.hits) = (Some(self.query.clone()), true, None);
    }

    /// The free libraries searched for `words` (+ Track's Sampled), the first recording they offer taken up as soon as
    /// it is listed, to go in as `how` says: the window then holds it, the way chosen, for its button to sample it.
    pub fn sample_for(&mut self, words: &str, how: &'static str) {
        self.search_for(words);
        (self.how, self.take_first) = (how, true);
    }

    /// what + Track's Sampled asked for is no longer wanted: the person searched or brought a recording themselves, or
    /// closed the window, so its search's first find is not taken up when it comes
    fn forget_sampled(&mut self) {
        (self.take_first, self.use_nth) = (false, None);
    }

    /// A frame with the window closed, however it closed (its close button, Cancel, or its flag set by anything else, as
    /// the toolbar's + did before it became Add): what + Track's Sampled asked for is no longer wanted, so the next
    /// search's first find is not taken up (Bugbot, on #478).
    fn while_closed(&mut self) {
        self.forget_sampled();
    }

    /// the first recording a search offered, taken up once it is listed, when + Track's Sampled asked for one
    fn took_first(&mut self) {
        if !self.take_first {
            return;
        }
        match &self.hits {
            Some(Ok(hits)) if !hits.is_empty() => (self.use_nth, self.take_first) = (Some(0), false),
            Some(_) => self.take_first = false,
            None => {}
        }
    }

    /// what the last search offered, for a scripted run to read: the titles, or why nothing
    #[cfg(any(not(target_arch = "wasm32"), feature = "plan"))]
    pub fn listed(&self) -> String {
        match &self.hits {
            Some(Ok(hits)) => hits.iter().map(|h| h.title.as_str()).collect::<Vec<_>>().join(" | "),
            Some(Err(e)) => e.clone(),
            None => String::new(),
        }
    }

    /// what the libraries offered for the search sent, or why nothing
    pub fn found(&mut self, hits: Result<Vec<LibraryHit>, String>) {
        (self.searching, self.hits) = (false, Some(hits));
    }

    /// ludwie's answer to the pieces asked for, drawn again or kept, and the state's version after it
    /// (`kept`: the answer to the pieces kept, which closes the window when they went in)
    pub fn pieces_answered(&mut self, ok: bool, message: String, kept: bool, version: u64) {
        self.kept |= ok && kept;
        // an offer that did not come leaves the last one's unshown; one that came shows from the state it is in, and
        // says itself, in the window
        if ok {
            (self.awaiting, self.offer_version) = (false, version);
        }
        self.sample_said = (!ok).then_some((ok, message));
    }

    /// every kind of piece of the recording held offered now, as the Pieces of it card's button offers them (a scripted
    /// run's `import:pieces`)
    #[cfg(any(not(target_arch = "wasm32"), feature = "plan"))]
    pub fn every_piece_now(&mut self) {
        (self.how, self.sample_now) = ("pieces", true);
    }

    /// the Sample window opened anew, as an offer is asked for, or closed: nothing chosen, nothing said
    fn sample_afresh(&mut self, open: bool) {
        (self.sampling, self.sample_said, self.choices, self.kept) = (open, None, (u64::MAX, Vec::new()), false);
        self.awaiting = open;
        // its timeline is the recording it offers pieces of, whatever is held after
        (self.offer_heard, self.offer_held) = (self.heard.clone().filter(|_| open), self.held);
        self.offer_span = self.chosen.filter(|_| open);
    }

    /// what plays to be heard, for a scripted run to read: that it plays, once it has played a moment, or why not
    #[cfg(any(not(target_arch = "wasm32"), feature = "plan"))]
    pub fn hearing_told(&self) -> String {
        let playing = self.player.as_ref().is_some_and(|p| p.is_playing() && p.position() > 0.25);
        match (&self.hearing, &self.play_said) {
            (Some(_), _) if playing => format!("{} plays", self.hearing_as),
            (None, Some(why)) => format!("{} did not play: {why}", self.hearing_as),
            _ => String::new(),
        }
    }

    /// whether an answer from ludwie is awaited
    pub fn waiting(&self) -> bool {
        self.sending.is_some()
    }

    /// what ludwie said of the last recording, for a scripted run to read
    #[cfg(any(not(target_arch = "wasm32"), feature = "plan"))]
    pub fn told(&self) -> String {
        self.said.as_ref().map(|(_, text)| text.clone()).unwrap_or_default()
    }

    /// ludwie's answer to the recording sent
    pub fn answered(&mut self, ok: bool, message: String) {
        let sent = self.sending.take();
        let same = match &sent {
            Some(Sent::File(s)) => self.file.as_ref().is_some_and(|f| Arc::ptr_eq(f, s)),
            Some(Sent::Hit(id)) => self.hit.as_ref().is_some_and(|h| &h.id == id),
            None => false,
        };
        if ok && same {
            (self.file, self.hit) = (None, None);
            self.held_anew(None);
            self.name.clear();
        }
        self.said = Some((ok, message));
    }

    /// what arrived meanwhile: a library's recording fetched to hold, a recording to hear decoded
    fn arrivals(&mut self) {
        if let Some((hit, rx, held)) = &self.fetching
            && let Ok(got) = rx.try_recv()
        {
            let hit = hit.clone();
            let (held, still) = (*held, self.hit.as_ref().is_some_and(|h| h.id == hit.id));
            self.fetching = None;
            match got {
                // one chosen instead meanwhile is the one held
                Ok(_) if held && !still => {}
                Ok(bytes) => {
                    let file = Arc::new(Picked { name: file_name(&hit), bytes, folder: None });
                    (self.file, self.hit, self.said, self.browse) = (Some(file.clone()), Some(hit), None, false);
                    // with a ludwie it was held as it was chosen, by its id (`take_up`): the same one, now heard
                    match held {
                        true => self.hear_it = Some(file),
                        false => self.heard_anew(file),
                    }
                }
                Err(e) if held => {
                    if still {
                        self.heard_failed = Some(format!("it did not arrive to listen to: {e}"));
                    }
                }
                Err(e) => self.said = Some((false, format!("{} did not arrive: {e}", hit.title))),
            }
        }
        if let Some((id, rx)) = &self.decoding
            && let Ok(got) = rx.try_recv()
        {
            // one stopped, or another asked for since, is not played
            let wanted = self.hearing.as_deref() == Some(id.as_str());
            self.decoding = None;
            match (got, self.player.as_mut()) {
                (Ok(pcm), Some(player)) if wanted => {
                    player.load(Source::Pcm(Arc::new(pcm)), false);
                    player.play();
                }
                (Err(e), _) if wanted => (self.hearing, self.play_said) = (None, Some(e)),
                _ => {}
            }
        }
        if let Some(player) = self.player.as_mut() {
            player.tick();
            if let Some((from, to)) = self.span {
                if player.error().is_some() {
                    self.span = None;
                } else if !player.is_loading()
                    && player.has_audio()
                    && (player.position() >= to || !player.is_playing() && player.position() > from + 0.25)
                {
                    player.pause();
                    (self.hearing, self.span) = (None, None);
                }
            }
            if self.hearing.is_some() && self.span.is_none() {
                if let Some(why) = player.error() {
                    (self.hearing, self.play_said) = (None, Some(why.to_string()));
                } else if self.decoding.is_none() && !player.is_loading() && !player.is_playing() && player.has_audio()
                {
                    self.hearing = None;
                }
            }
            // the span chosen stops going round once it no longer plays
            if self.looping && self.hearing.is_none() {
                self.looping = false;
                player.set_loop(None);
            }
        }
    }

    /// whether what goes by `id` is on its way to be heard, fetched or decoded
    fn loading(&self, id: &str) -> bool {
        self.hearing.as_deref() == Some(id)
            && (self.decoding.as_ref().is_some_and(|(d, _)| d == id)
                || self.player.as_ref().is_some_and(Player::is_loading))
    }

    /// plays the audio at `url` to be heard (a library's recording, or a piece), known by `id` and told as `told`, or
    /// stops it when it plays already
    fn hear(&mut self, ctx: &egui::Context, id: &str, told: &str, url: &str, server: Option<&str>) {
        let player = self.player.get_or_insert_with(|| Player::new(ctx));
        player.stop();
        (self.play_said, self.span, self.span_source) = (None, None, None);
        if self.hearing.as_deref() == Some(id) {
            self.hearing = None;
            return;
        }
        (self.hearing, self.hearing_as) = (Some(id.to_string()), told.to_string());
        // a browser plays any kind of file, and one handed over in its URL
        #[cfg(target_arch = "wasm32")]
        {
            player.load(Source::Url(absolute(url, server)), false);
            player.play();
        }
        // the app decodes it as ludwie does, before it is played: what played before does not play meanwhile
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = channel();
            if let Some(pcm) = decoded(url) {
                let _ = tx.send(pcm);
            } else {
                let ctx = ctx.clone();
                ehttp::fetch(ehttp::Request::get(absolute(url, server)), move |res| {
                    let pcm = fetched(res).and_then(|bytes| {
                        // a name without a kind: its bytes say what it is (a ludwie serves it by its id)
                        let x = ludwie_session::listen::decode(bytes, "the recording")?;
                        let samples = x.l.iter().zip(&x.r).flat_map(|(l, r)| [*l, *r]).collect();
                        Ok(crate::audio::Pcm { rate: ludwie::config::SR, channels: 2, samples })
                    });
                    let _ = tx.send(pcm);
                    ctx.request_repaint();
                });
            }
            self.decoding = Some((id.to_string(), rx));
        }
    }

    /// Plays the recording held from `from` to `to` seconds in (a phrase on the timeline), or stops it when that plays
    /// already: what ludwie kept of it, from the ludwie that heard it, or the file itself where it kept nothing
    /// (the demo's page, which plays any file a browser does). The recording is fetched once for all its phrases.
    fn hear_span(&mut self, ctx: &egui::Context, server: Option<&str>, from: f64, to: f64) {
        self.play(ctx, server, (from, to), false);
    }

    /// the span chosen on the timeline played round and round, as its Hear it button plays it; asked for again while
    /// it plays, it stops
    fn hear_chosen(&mut self, ctx: &egui::Context, server: Option<&str>) {
        if let Some(span) = self.chosen {
            self.play(ctx, server, span, true);
        }
    }

    /// `from` to `to` seconds of the recording held played once, stopping at `to`, or round and round (`round`); the
    /// same asked for again while it plays stops it
    fn play(&mut self, ctx: &egui::Context, server: Option<&str>, (from, to): (f64, f64), round: bool) {
        let id = if round { "chosen".to_string() } else { format!("span:{from:.2}") };
        let player = self.player.get_or_insert_with(|| Player::new(ctx));
        player.pause();
        player.set_loop(None);
        (self.play_said, self.looping) = (None, false);
        if self.hearing.as_deref() == Some(id.as_str()) {
            (self.hearing, self.span) = (None, None);
            return;
        }
        let kept =
            self.heard.as_ref().and_then(|h| h.audio.as_ref()).filter(|a| a.tracks.iter().any(|t| t == "recording"));
        let (source, key) = match (kept, server, &self.file) {
            (Some(a), Some(base), _) => {
                let url = format!("{base}/api/listened/{}/recording", a.id);
                (Source::Url(url.clone()), url)
            }
            (_, _, Some(f)) => (Source::File(f.clone()), format!("file:{}", f.name)),
            _ => return,
        };
        if self.span_source.as_deref() != Some(key.as_str()) || player.error().is_some() {
            player.load(source, false);
            self.span_source = Some(key);
        }
        // played as it is clicked, since a browser lets a page play what the person has just asked for and may not
        // later on; one still on its way plays from the phrase once it is here
        player.seek(from);
        if round {
            player.set_loop(Some((from, to)));
        }
        player.play();
        let named =
            if round { format!("your span from {}", clock(from)) } else { format!("the phrase at {}", clock(from)) };
        (self.hearing, self.hearing_as) = (Some(id), named);
        (self.span, self.looping) = ((!round).then_some((from, to)), round);
    }

    /// Holds `hit`: with a ludwie at once, by its id, which ludwie downloads once and credits, its audio fetched
    /// to hear what is in it; in the demo, whose engine needs its audio, once that has arrived.
    fn take_up(&mut self, ctx: &egui::Context, hit: &LibraryHit, server: Option<&str>) {
        let held = server.is_some();
        if held {
            (self.file, self.hit, self.said, self.browse) = (None, Some(hit.clone()), None, false);
            self.held_anew(None);
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        ehttp::fetch(ehttp::Request::get(absolute(&hit.audio, server)), move |res| {
            let _ = tx.send(fetched(res));
            ctx.request_repaint();
        });
        self.fetching = Some((hit.clone(), rx, held));
    }
}

/// a piece the demo's engine hands over as a file in its URL, decoded as ludwie decodes one, in the app (a browser
/// plays the URL as it is); none for one to fetch
#[cfg(not(target_arch = "wasm32"))]
fn decoded(url: &str) -> Option<Result<crate::audio::Pcm, String>> {
    Some(ludwie_session::listen::mp3_of(url)?.and_then(|bytes| ludwie_session::listen::decode(bytes, "piece.mp3")).map(
        |x| crate::audio::Pcm {
            rate: ludwie::config::SR,
            channels: 2,
            samples: x.l.iter().zip(&x.r).flat_map(|(l, r)| [*l, *r]).collect(),
        },
    ))
}

/// what a fetch brought: the file, or why not
fn fetched(res: Result<ehttp::Response, String>) -> Fetched {
    match res {
        Ok(r) if r.ok => Ok(r.bytes),
        Ok(r) => Err(format!("{} {}", r.status, r.status_text)),
        Err(e) => Err(e),
    }
}

/// a library recording's file name, after its title, with the kind of file its audio is
fn file_name(hit: &LibraryHit) -> String {
    match hit.audio.rsplit('.').next().filter(|e| e.len() <= 4 && !e.contains(['/', '?', '='])) {
        Some(ext) => format!("{}.{ext}", hit.title),
        // its bytes say what it is
        None => hit.title.clone(),
    }
}

/// `audio` as a URL to fetch: as it is, or on the ludwie the studio talks to
fn absolute(audio: &str, server: Option<&str>) -> String {
    match server {
        Some(base) if audio.starts_with('/') => format!("{base}{audio}"),
        _ => audio.to_string(),
    }
}

/// seconds as a clock: 3:42
fn clock(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// a kind of section as a name starts: "verse" is "Verse"
fn capital(word: &str) -> String {
    let mut c = word.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// the sections of a recording heard, from where to where in seconds, each named as the window shows it: its kind,
/// counted when there are more of that kind ("Intro", "Verse 1", "Chorus 1", "Verse 2")
fn sections_of(l: &Listened) -> Vec<(f64, f64, String)> {
    let start = |b: usize| l.bars.get(b).map_or(l.end, |bar| bar.start);
    let mut seen: Vec<(&str, usize)> = Vec::new();
    l.sections
        .iter()
        .map(|s| {
            let of_kind = l.sections.iter().filter(|o| o.kind == s.kind).count();
            let n = match seen.iter_mut().find(|(k, _)| *k == s.kind) {
                Some((_, n)) => {
                    *n += 1;
                    *n
                }
                None => {
                    seen.push((&s.kind, 1));
                    1
                }
            };
            let name = if of_kind > 1 { format!("{} {n}", capital(&s.kind)) } else { capital(&s.kind) };
            (start(s.start_bar), start(s.start_bar + s.bars), name)
        })
        .collect()
}

/// what ludwie heard in it, in a line: "3:42 · 92 BPM · A minor · a voice sings in it"
fn facts(l: &Listened) -> String {
    let voice = if l.phrases.is_empty() { "no voice heard in it" } else { "a voice sings in it" };
    format!("{} · {:.0} BPM · {} · {voice}", clock(l.secs), l.bpm, l.key)
}

/// `text` in `cell`, from its left, when it fits; whether it did
fn fit(p: &egui::Painter, cell: Rect, text: &str, size: f32, color: impl Into<Color32>) -> bool {
    let color = color.into();
    let galley = p.layout_no_wrap(text.to_string(), FontId::proportional(size), color);
    let fits = galley.size().x + 8.0 <= cell.width();
    if fits {
        p.galley(pos2(cell.left() + 4.0, cell.center().y - galley.size().y / 2.0), galley, color);
    }
    fits
}

/// The times a drag on a recording's timeline snaps to: its bar lines (`lines`: each bar's start, then where its last
/// ends), bars as long as its first before them and as its last after them, so that they cover all of it (`secs`
/// long); and its beats, four a bar, with `beats`.
fn grid(lines: &[f64], secs: f64, beats: bool) -> Vec<f64> {
    let (Some(&first), Some(&last)) = (lines.first(), lines.last()) else { return vec![0.0, secs] };
    let long = |a: usize, b: usize| lines.get(b).zip(lines.get(a)).map_or(2.0, |(y, x)| (y - x).max(0.05));
    let (head, tail) = (long(0, 1), long(lines.len().saturating_sub(2), lines.len() - 1));
    let mut bars: Vec<f64> = Vec::new();
    let mut t = first;
    while t > 0.0 {
        t -= head;
    }
    while t < first - 1e-9 {
        bars.push(t);
        t += head;
    }
    bars.extend_from_slice(lines);
    let mut t = last + tail;
    while t < secs + tail {
        bars.push(t);
        t += tail;
    }
    if !beats {
        return bars;
    }
    let quarters = bars.windows(2).flat_map(|w| (0..4).map(move |k| w[0] + (w[1] - w[0]) * k as f64 / 4.0));
    quarters.chain(bars.last().copied()).collect()
}

/// A drag on a recording's timeline from `a` to `b` seconds (either way), as the span it chooses: on the nearest bar
/// lines when it covers three quarters of a bar or more, else on the nearest beats, a beat at least; as it was dragged
/// with `free` (a tenth of a second at least); within the recording, `secs` long. `lines` as `grid` takes them.
fn snapped(lines: &[f64], secs: f64, a: f64, b: f64, free: bool) -> (f64, f64) {
    let (lo, hi) = (a.min(b).clamp(0.0, secs), a.max(b).clamp(0.0, secs));
    if free {
        return (lo.min((secs - 0.1).max(0.0)), hi.max(lo + 0.1).min(secs));
    }
    let bars = grid(lines, secs, false);
    let bar = bars.windows(2).find(|w| w[1] > lo).map_or(2.0, |w| w[1] - w[0]);
    let points = if hi - lo >= 0.75 * bar { bars } else { grid(lines, secs, true) };
    let near = |t: f64| points.iter().copied().min_by(|x, y| (x - t).abs().total_cmp(&(y - t).abs())).unwrap_or(t);
    // both ends within the recording: a line past its end would put the start after the end
    let (mut from, mut to) = (near(lo).clamp(0.0, secs), near(hi).clamp(0.0, secs));
    if to <= from + 1e-6 {
        match points.iter().copied().find(|&p| p > from + 1e-6 && p <= secs) {
            Some(p) => to = p,
            None => {
                to = secs;
                from = points.iter().copied().rev().find(|&p| p < secs - 1e-6).unwrap_or(0.0).max(0.0);
            }
        }
    }
    (from, to)
}

/// a moment of a recording to the tenth of a second: 1:12.4
fn clock_tenths(secs: f64) -> String {
    let t = (secs.max(0.0) * 10.0).round() / 10.0;
    format!("{}:{:04.1}", (t / 60.0) as u64, t % 60.0)
}

/// A span chosen on a recording's timeline in words: its bars and how many when it falls on its bar lines (`lines`, as
/// `grid` takes them), else how many beats, and from when to when: "bars 33-36 · 4 bars · 1:12.0 to 1:20.0".
fn span_words(lines: &[f64], (from, to): (f64, f64)) -> String {
    let at = |t: f64| lines.iter().position(|&l| (l - t).abs() < 0.02);
    let times = format!("{} to {}", clock_tenths(from), clock_tenths(to));
    match (at(from), at(to)) {
        (Some(i), Some(j)) if j == i + 1 => format!("bar {} · 1 bar · {times}", i + 1),
        (Some(i), Some(j)) if j > i => format!("bars {}-{j} · {} bars · {times}", i + 1, j - i),
        _ => {
            let bar = lines.windows(2).find(|w| w[1] > from).map_or(2.0, |w| w[1] - w[0]);
            let beats = (to - from) / (bar / 4.0);
            match (beats - beats.round()).abs() < 0.05 && beats.round() >= 1.0 {
                true if beats.round() == 1.0 => format!("1 beat · {times}"),
                true => format!("{} beats · {times}", beats.round()),
                false => format!("{:.2} s · {times}", to - from),
            }
        }
    }
}

/// a recording's bar lines as the window's timeline snaps to them: each bar's start, then where its last ends
fn bar_lines(l: &Listened) -> Vec<f64> {
    l.bars.iter().map(|b| b.start).chain(std::iter::once(l.end)).collect()
}

/// The span the person chooses on a timeline that lets them (the Add a recording window's): the span chosen (none
/// yet), where a drag that chooses it was anchored (its other edge, or where it began), and whether it snaps to
/// nothing (Alt held).
struct Pick<'a> {
    chosen: &'a mut Option<(f64, f64)>,
    drag: &'a mut Option<f64>,
    free: bool,
}

/// what was pressed on a timeline: a mark, by its place among the marks, or the span chosen
#[derive(Debug, PartialEq)]
enum Pressed {
    Mark(usize),
    Chosen,
}

/// The recording's sections over its waveform, with `marks` on it, and the playhead at `at` seconds when it plays:
/// what was pressed. With `pick`, a drag across it chooses a span to sample (`snapped`), shown over it, whose edges a
/// drag moves.
fn timeline(ui: &mut Ui, l: &Listened, marks: &[Mark], at: Option<f64>, pick: Option<Pick>) -> Option<Pressed> {
    let total = l.secs.max(l.end).max(1e-3);
    let width = ui.available_width();
    let (strip, _) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
    let x = |t: f64| strip.left() + (t / total).clamp(0.0, 1.0) as f32 * width;
    let p = ui.painter_at(strip);
    for (t0, t1, name) in sections_of(l) {
        let cell = Rect::from_min_max(pos2(x(t0), strip.top()), pos2(x(t1), strip.bottom())).shrink2(vec2(1.0, 0.0));
        p.rect(cell, 3.0, RAISED_HI, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
        fit(&p, cell, &name, 11.0, TEXT_DIM);
    }
    ui.add_space(2.0);
    let sense = if pick.is_some() { Sense::click_and_drag() } else { Sense::click() };
    let (wave, r) = ui.allocate_exact_size(vec2(width, 64.0), sense);
    let p = ui.painter_at(wave);
    p.rect_filled(wave, 5.0, WELL);
    let mid = wave.center().y;
    let n = l.waveform.len().max(1);
    for (i, peak) in l.waveform.iter().enumerate() {
        let wx = wave.left() + (i as f32 + 0.5) / n as f32 * width;
        let h = (peak.clamp(0.0, 1.0) * (wave.height() / 2.0 - 4.0)).max(0.5);
        p.vline(wx, mid - h..=mid + h, Stroke::new(1.0, theme::alpha(TEXT_FAINT, 0.55)));
    }
    let pointer = r.hover_pos();
    let mut over = None;
    for (i, m) in marks.iter().enumerate() {
        let cell = Rect::from_min_max(
            pos2(x(m.from), wave.top() + 4.0),
            pos2(x(m.to).max(x(m.from) + 3.0), wave.bottom() - 4.0),
        );
        let hovered = pointer.is_some_and(|q| cell.expand2(vec2(2.0, 0.0)).contains(q));
        over = over.or(hovered.then_some(i));
        let fill = theme::alpha(
            ACCENT,
            if m.on {
                0.4
            } else if hovered {
                0.3
            } else {
                0.18
            },
        );
        p.rect_filled(cell, 3.0, fill);
        p.rect_stroke(cell, 3.0, Stroke::new(1.0, theme::alpha(ACCENT, 0.85)), egui::StrokeKind::Inside);
        if let Some(number) = m.number {
            let font = FontId::proportional(10.5);
            p.text(
                cell.left_top() + vec2(4.0, 2.0),
                Align2::LEFT_TOP,
                number.to_string(),
                font,
                theme::lit(ACCENT, 0.4),
            );
        }
    }
    let Some(pick) = pick else {
        if let Some(t) = at {
            p.vline(x(t), wave.y_range(), Stroke::new(2.0, ACCENT));
        }
        let r = match over.and_then(|i| marks.get(i)) {
            Some(m) => r.on_hover_text(format!("hear it: {} to {}", clock(m.from), clock(m.to))),
            None => r,
        };
        if over.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        return over.filter(|_| r.clicked()).map(Pressed::Mark);
    };
    let lines = bar_lines(l);
    let at_x = |px: f32| ((px - wave.left()) / width).clamp(0.0, 1.0) as f64 * total;
    // a drag from an edge of the span chosen moves that edge, the other one its anchor; from anywhere else it
    // chooses a span anew from where it began
    if r.drag_started()
        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
    {
        *pick.drag = Some(match *pick.chosen {
            Some((a, b)) if (origin.x - x(a)).abs() <= EDGE => b,
            Some((a, b)) if (origin.x - x(b)).abs() <= EDGE => a,
            _ => at_x(origin.x),
        });
    }
    if let (Some(anchor), Some(q)) = (*pick.drag, r.interact_pointer_pos().filter(|_| r.dragged())) {
        *pick.chosen = Some(snapped(&lines, total, anchor, at_x(q.x), pick.free));
    }
    if r.drag_stopped() {
        *pick.drag = None;
    }
    // the keys, once Tab reaches the waveform: a span a bar at a time (`span_keys`); the arrows (and Esc, while a span is
    // chosen) are the waveform's then, not what moves the focus on
    if r.has_focus() {
        let escape = pick.chosen.is_some();
        let filter = egui::EventFilter { horizontal_arrows: true, escape, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
    }
    let heard_by_key = r.has_focus() && span_keys(ui, &lines, total, pick.chosen);
    // the bar lines, faint, for the span to be chosen on them
    let tick = Stroke::new(1.0, theme::alpha(TEXT_FAINT, 0.35));
    for &t in lines.iter().filter(|&&t| t > 0.0 && t < total) {
        p.vline(x(t), wave.bottom() - 6.0..=wave.bottom() - 1.0, tick);
    }
    let mut inside = false;
    if let Some((from, to)) = *pick.chosen {
        let cell =
            Rect::from_min_max(pos2(x(from), wave.top() + 1.0), pos2(x(to).max(x(from) + 2.0), wave.bottom() - 1.0));
        inside = pointer.is_some_and(|q| cell.contains(q));
        p.rect_filled(cell, 3.0, theme::alpha(theme::INFO, if inside { 0.28 } else { 0.2 }));
        p.rect_stroke(cell, 3.0, Stroke::new(1.5, theme::INFO), egui::StrokeKind::Inside);
        // a grip on each edge, which a drag moves
        for edge in [cell.left() + 1.5, cell.right() - 1.5] {
            p.vline(edge, cell.center().y - 8.0..=cell.center().y + 8.0, Stroke::new(3.0, theme::INFO));
        }
    }
    if let Some(t) = at {
        p.vline(x(t), wave.y_range(), Stroke::new(2.0, ACCENT));
    }
    let near_edge =
        pointer.zip(*pick.chosen).is_some_and(|(q, (a, b))| (q.x - x(a)).abs() <= EDGE || (q.x - x(b)).abs() <= EDGE);
    let tip = match (*pick.chosen, over.and_then(|i| marks.get(i))) {
        (Some(c), _) if inside => format!("hear your span: {}; drag an edge to move it", span_words(&lines, c)),
        (_, Some(m)) => {
            format!("hear it: {} to {} · drag across to choose a span yourself", clock(m.from), clock(m.to))
        }
        _ => "drag across to choose a span to sample: it snaps to the bars, under a bar to the beats (hold Alt for \
              neither). With the keys: Tab to it, the arrows move a span a bar, Shift with them changes its length, \
              Space hears it, Esc lets it go"
            .to_string(),
    };
    let r = r.on_hover_text(tip);
    let cursor = match () {
        _ if pick.drag.is_some() || near_edge => egui::CursorIcon::ResizeHorizontal,
        _ if inside || over.is_some() => egui::CursorIcon::PointingHand,
        _ => egui::CursorIcon::Crosshair,
    };
    if pointer.is_some() || pick.drag.is_some() {
        ui.ctx().set_cursor_icon(cursor);
    }
    match r.clicked() {
        _ if heard_by_key => Some(Pressed::Chosen),
        true if inside => Some(Pressed::Chosen),
        true => over.map(Pressed::Mark),
        false => None,
    }
}

/// The keys of a timeline that lets a span be chosen (`timeline`'s `pick`), while it has the focus: the arrows move the
/// span `chosen` a bar (the first bar of the recording, `lines` as `grid` takes them, when none is chosen yet), Shift
/// with them moves its end a bar, a bar long at least, and Esc, Delete or Backspace lets it go; within the recording,
/// `secs` long. Whether Space or Enter asked to hear it.
fn span_keys(ui: &mut Ui, lines: &[f64], secs: f64, chosen: &mut Option<(f64, f64)>) -> bool {
    use egui::{Key, Modifiers};
    let (mut moved, mut longer, mut hear, mut clear) = (0i32, 0i32, false, false);
    ui.input_mut(|i| {
        for (key, by) in [(Key::ArrowRight, 1), (Key::ArrowLeft, -1)] {
            while i.consume_key(Modifiers::SHIFT, key) {
                longer += by;
            }
            while i.consume_key(Modifiers::NONE, key) {
                moved += by;
            }
        }
        // Space and Enter are the span's only when there is one to hear
        hear = chosen.is_some()
            && (i.consume_key(Modifiers::NONE, Key::Space) || i.consume_key(Modifiers::NONE, Key::Enter));
        // Esc lets a span go first, then closes the window as it does
        clear = chosen.is_some()
            && [Key::Escape, Key::Delete, Key::Backspace].into_iter().any(|k| i.consume_key(Modifiers::NONE, k));
    });
    let bars: Vec<f64> = grid(lines, secs, false).into_iter().filter(|&t| t >= 0.0 && t <= secs + 1e-6).collect();
    if bars.len() < 2 {
        return false;
    }
    // the place among the bar lines of the one nearest `t`, `by` bars on, within them
    let line = |t: f64, by: i32| {
        let at = (0..bars.len()).min_by(|&i, &j| (bars[i] - t).abs().total_cmp(&(bars[j] - t).abs())).unwrap_or(0);
        (at as i32 + by).clamp(0, bars.len() as i32 - 1) as usize
    };
    if clear {
        *chosen = None;
    } else if moved != 0 || longer != 0 {
        let (a, b) = match *chosen {
            Some((from, to)) => (line(from, 0), line(to, 0).max(line(from, 0) + 1)),
            None => (0, 1),
        };
        // a span moved keeps its length and stays within the recording
        let by = if chosen.is_none() { 0 } else { moved.clamp(-(a as i32), (bars.len() - 1 - b) as i32) };
        let (a, b) = ((a as i32 + by) as usize, (b as i32 + by) as usize);
        let b = (b as i32 + longer).clamp(a as i32 + 1, bars.len() as i32 - 1) as usize;
        *chosen = Some((bars[a], bars[b]));
    }
    hear && chosen.is_some()
}

/// how near the pointer is to an edge of the span chosen on the timeline, in points, for a drag to move that edge
const EDGE: f32 = 6.0;

/// a card for each way the recording can go in, the one chosen lit
fn ways(ui: &mut Ui, how: &mut &'static str) {
    // its vocals across the window, the way most asked for; then the others three a row, each card with room for what
    // it says
    ways_row(ui, &WAYS[..1], how);
    ui.add_space(8.0);
    for row in WAYS[1..].chunks(3) {
        ways_row(ui, row, how);
        ui.add_space(8.0);
    }
}

fn ways_row(ui: &mut Ui, row: &[(&'static str, Icon, &str, &str)], how: &mut &'static str) {
    let gap = 8.0;
    let w = (ui.available_width() - gap * (row.len() - 1) as f32) / row.len() as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for &(name, icon, title, about) in row {
            if widgets::option_card(ui, vec2(w, 92.0), *how == name, icon, title, about).clicked() {
                *how = name;
            }
        }
    });
}

/// a row of the "Where and how often" choices: its name, then what is chosen in it
fn choice_row(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(140.0, 22.0), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, name, theme::prop(12.5), TEXT_DIM.into());
        add(ui);
    });
}

/// how often a phrase comes round, as chips, and under them what the one chosen does
fn every_row(ui: &mut Ui, every: &mut Option<&'static str>, after: &str) {
    choice_row(ui, "Each time", |ui| {
        for (value, words, about) in EVERY {
            if widgets::chip(ui, *every == value, words, ACCENT).on_hover_text(about).clicked() {
                *every = value;
            }
        }
    });
    let about = EVERY.iter().find(|e| e.0 == *every).map_or("", |e| e.2);
    ui.horizontal(|ui| {
        ui.add_space(140.0);
        ui.label(RichText::new(format!("{about}{after}")).size(11.5).color(TEXT_FAINT));
    });
}

pub fn dialog(ctx: &egui::Context, cx: &mut Cx) {
    if let Some(got) = pick::chosen(Want::Recording) {
        match got {
            Ok(file) => cx.view.import.holds(file),
            Err(e) => (cx.view.import.open, cx.view.import.said) = (true, Some((false, e))),
        }
    }
    cx.view.import.arrivals();
    trim(ctx, cx);
    if !cx.view.publish.open && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop-recording"));
        let painter = ctx.layer_painter(layer);
        let rect = ctx.content_rect();
        painter.rect_filled(rect, 0.0, egui::Color32::from_black_alpha(170));
        let words = "Drop it to add the recording to the song";
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            words,
            egui::FontId::proportional(22.0),
            egui::Color32::WHITE,
        );
    }
    // a recording playing, or loading to play, in this window or in its next step, is drawn as it goes
    if cx.view.import.player.as_ref().is_some_and(|p| p.is_playing() || p.is_loading()) {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
    // closed, however it closed, what + Track's Sampled asked for goes with it
    if !cx.view.import.open {
        cx.view.import.while_closed();
        return;
    }
    // its phrases or pieces being chosen take the window's place (`pieces`): one window, its steps one after another
    if cx.view.import.sampling {
        return;
    }
    let demo = cx.server.is_none();
    let server = cx.server.map(str::to_string);
    let im = &mut cx.view.import;
    im.took_first();
    if let Some(n) = im.use_nth.take_if(|_| im.hits.is_some())
        && let Some(Ok(hits)) = im.hits.clone()
        && let Some(h) = hits.get(n)
    {
        im.take_up(ctx, h, server.as_deref());
    }
    im.drawn = true;
    let sections: Vec<String> =
        cx.state.song.as_ref().map(|s| s.sections.iter().map(|s| s.name.clone()).collect()).unwrap_or_default();
    let mut open = true;
    let mut cancel = false;
    let mut listen = None;
    egui::Window::new("Add a recording")
        .id(egui::Id::unique("add-a-recording"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .pivot(Align2::CENTER_TOP)
        .default_pos(ctx.content_rect().center_top() + vec2(0.0, 70.0))
        .default_height(f32::INFINITY)
        .show(ctx, |ui| {
            crate::widgets::fit(ui, |ui| {
                ui.set_width(WIDTH);
                let im = &mut cx.view.import;
                let held =
                    im.hit.as_ref().map(|h| h.title.clone()).or_else(|| im.file.as_ref().map(|f| f.name.clone()));
                let Some(held) = held else {
                    ui.add_space(4.0);
                    ui.label(
                        "A song or a sound of your own, or one from a free library: ludwie listens to it first, then \
                     it goes in whole as a track, or as its sung phrases, a passage, chops or a stab.",
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let tip = "WAV, MP3, FLAC, AAC, AIFF, Ogg or Opus";
                        if widgets::primary(ui, "Choose a file...", true).on_hover_text(tip).clicked() {
                            pick::choose(ui.ctx(), Want::Recording);
                        }
                        ui.weak("or drop one on the studio");
                        if im.fetching.is_some() {
                            ui.spinner();
                            ui.weak("fetching it ...");
                        }
                    });
                    ui.add_space(8.0);
                    library(ui, im, server.as_deref());
                    said(ui, &im.said);
                    return;
                };
                recording(ui, im, &held);
                if im.heard.is_some()
                    && let Some(span) = im.span_next.take()
                {
                    im.chosen = Some(span);
                }
                if im.browse {
                    ui.add_space(6.0);
                    library(ui, im, server.as_deref());
                }
                ui.add_space(8.0);
                if let Some(l) = im.heard.clone() {
                    let marks: Vec<Mark> = l
                        .phrases
                        .iter()
                        .map(|[from, to]| Mark { from: *from, to: *to, number: None, on: false })
                        .collect();
                    let playing = im.span.is_some() || im.looping;
                    let at = im.player.as_ref().filter(|p| playing && !p.is_loading()).map(Player::position);
                    let free = ui.input(|i| i.modifiers.alt);
                    let pick = Pick { chosen: &mut im.chosen, drag: &mut im.drag, free };
                    match timeline(ui, &l, &marks, at, Some(pick)) {
                        Some(Pressed::Mark(i)) => im.hear_span(ui.ctx(), server.as_deref(), marks[i].from, marks[i].to),
                        Some(Pressed::Chosen) => im.hear_chosen(ui.ctx(), server.as_deref()),
                        None => {}
                    }
                    // the span going round follows a change of it, by a drag or by the keys
                    if im.looping
                        && let (Some(span), Some(player)) = (im.chosen, im.player.as_mut())
                    {
                        player.set_loop(Some(span));
                    }
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        ui.painter().rect(
                            dot,
                            2.0,
                            theme::alpha(ACCENT, 0.3),
                            Stroke::new(1.0, ACCENT),
                            egui::StrokeKind::Inside,
                        );
                        let words = if l.phrases.is_empty() {
                            "no phrase sung whole heard in it".to_string()
                        } else {
                            "a phrase it sings, cut whole · click a phrase to hear it".to_string()
                        };
                        ui.label(RichText::new(words).size(11.5).color(TEXT_FAINT));
                        if let Some(why) = &im.play_said {
                            ui.label(RichText::new(format!("could not play it: {why}")).size(11.5).color(theme::BAD));
                        }
                    });
                    chosen_row(ui, im, &l, server.as_deref());
                }
                if sections.is_empty() {
                    ui.add_space(8.0);
                    ui.label("Start a song first: the recording goes into it.");
                    return;
                }
                // a take starts with the song's first section, as a vocal, until chosen otherwise, whatever way is shown:
                // its vocals show no sections, and a scripted run adds it whole without choosing the way
                if !sections.contains(&im.from) {
                    im.from = sections[0].clone();
                }
                if im.role.is_empty() {
                    im.role = "vocal".into();
                }
                ui.add_space(10.0);
                ui.label(RichText::new("How should it go in?").strong());
                ui.add_space(4.0);
                // its vocals first where ludwie can take them apart; in a browser, its phrases
                if !WAYS.iter().any(|w| w.0 == im.how) {
                    im.how = if demo { "phrases" } else { "vocals" };
                }
                ways(ui, &mut im.how);
                ui.add_space(12.0);
                if im.how == "vocals" {
                    // the song follows the recording: there is no "where" to choose
                    let says = if demo { VOCALS_IN_A_BROWSER } else { VOCALS_DOES };
                    ui.label(RichText::new(says).size(12.0).color(TEXT_DIM));
                    if demo {
                        ui.hyperlink_to(RichText::new("Get the desktop app").color(ACCENT), GET_THE_APP);
                    }
                    if im.chosen.is_some() {
                        let words = "Its vocals take its whole voice: your span goes in the other ways.";
                        ui.label(RichText::new(words).size(11.5).color(TEXT_FAINT));
                    }
                } else {
                    if demo && im.how == "phrases" {
                        ui.label(RichText::new(PHRASES_IN_A_BROWSER).size(12.0).color(TEXT_DIM));
                        ui.hyperlink_to(RichText::new("Get the desktop app").color(ACCENT), GET_THE_APP);
                        ui.add_space(8.0);
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Where and how often").strong());
                        ui.label(
                            RichText::new("you can change both in the arrangement later").size(11.5).color(TEXT_FAINT),
                        );
                    });
                    ui.add_space(4.0);
                    placing(ui, im, &sections);
                }
                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    let words =
                        if im.browse { "Hide the free libraries" } else { "Search the free libraries instead..." };
                    if ui.link(RichText::new(words).color(ACCENT)).clicked() {
                        im.browse = !im.browse;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // in a browser its voice cannot be taken apart: the button waits for the app
                        let free = im.sending.is_none() && !(demo && im.how == "vocals");
                        // a span chosen on the timeline goes in whichever way is chosen, but its vocals
                        let label = match (im.how, im.chosen.is_some()) {
                            ("vocals", _) => "Put its vocals in the song",
                            ("whole", false) => "Add it whole",
                            ("whole", true) => "Add your span",
                            ("phrases", false) => "Choose its phrases \u{2192}",
                            ("phrases", true) => "Sample your span",
                            ("pieces", false) => "Choose its pieces \u{2192}",
                            ("pieces", true) => "Choose pieces of your span \u{2192}",
                            ("passage", false) => "Sample a passage",
                            ("passage", true) => "Sample your span as a passage",
                            ("chops", false) => "Chop it",
                            ("chops", true) => "Chop your span",
                            (_, false) => "Sample a stab",
                            (_, true) => "Sample a stab of your span",
                        };
                        let go = widgets::primary(ui, label, free).clicked();
                        cancel = ui.add(egui::Button::new("Cancel").min_size(vec2(0.0, 30.0))).clicked();
                        // with a ludwie, a library's recording goes by its id, which it downloads once and credits
                        let by_id = im.hit.as_ref().filter(|_| !demo).map(|h| format!("library:{}", h.id));
                        let found = im.hit.as_ref().and_then(|h| h.found.clone());
                        // what a scripted run asked for waits for the span it chose, which waits for the recording to be heard
                        let asked = free && im.span_next.is_none();
                        let whole = asked && std::mem::take(&mut im.whole);
                        let phrases = asked && std::mem::take(&mut im.sample_now);
                        // its phrases are heard and chosen first, but a span chosen by hand is its phrase
                        let pick_first = im.how == "pieces" || im.how == "phrases" && im.chosen.is_none();
                        if whole || go && im.how == "whole" {
                            add_whole(cx.out, im, by_id.as_deref(), found.clone());
                        } else if phrases || go && pick_first {
                            // its phrases alone, or every kind of piece it holds
                            let kinds: Vec<String> = match im.how {
                                "pieces" => Vec::new(),
                                _ => vec!["phrase".into()],
                            };
                            im.every_kind = kinds.is_empty();
                            let span = im.chosen;
                            match (&by_id, &im.file) {
                                (Some(path), _) => cx.out.push(Command::SamplePieces {
                                    path: path.clone(),
                                    seed: None,
                                    count: Some(4),
                                    bars: None,
                                    find: None,
                                    kinds,
                                    start: span.map(|s| s.0),
                                    end: span.map(|s| s.1),
                                }),
                                (None, Some(file)) => {
                                    im.offer = Some(Offer { file: file.clone(), found: found.clone(), kinds, span })
                                }
                                (None, None) => {}
                            }
                            im.sample_afresh(true);
                        } else if go {
                            listen = sample(cx.out, im, by_id.as_deref(), found);
                        }
                    });
                });
                let im = &cx.view.import;
                if im.sending.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.weak("ludwie is at it ...");
                    });
                }
                said(ui, &im.said);
            })
        });
    if let Some(l) = listen {
        cx.view.listen = Some(l);
    }
    if !open || cancel {
        let im = &mut cx.view.import;
        im.open = false;
        im.forget_sampled();
        if let Some(player) = im.player.as_mut() {
            player.stop();
        }
        (im.hearing, im.span) = (None, None);
    }
}

/// The span chosen on the timeline, under it: its bars (or beats) and where it is, a button that plays it round and
/// round and one that lets ludwie choose again; before one is chosen, how to choose one.
fn chosen_row(ui: &mut Ui, im: &mut Import, l: &Listened, server: Option<&str>) {
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        let (fill, edge) = (theme::alpha(theme::INFO, 0.25), Stroke::new(1.0, theme::INFO));
        ui.painter().rect(dot, 2.0, fill, edge, egui::StrokeKind::Inside);
        let Some(span) = im.chosen else {
            let words = "or drag across the waveform to choose what to sample yourself · it snaps to the bars";
            ui.label(RichText::new(words).size(11.5).color(TEXT_FAINT));
            return;
        };
        ui.label(RichText::new(format!("your span: {}", span_words(&bar_lines(l), span))).size(11.5).color(TEXT_DIM));
        let (icon, words) = if im.looping { (Icon::Stop, "Stop") } else { (Icon::Loop, "Hear it") };
        let tip = "play your span round and round, as a loop of it would play";
        if widgets::tool_button(ui, icon, words, true, false).on_hover_text(tip).clicked() {
            im.hear_chosen(ui.ctx(), server);
        }
        let tip = "let ludwie choose what to sample again";
        if widgets::tool_button(ui, Icon::Cancel, "Clear", true, false).on_hover_text(tip).clicked() {
            im.stop_loop();
            im.chosen = None;
        }
    });
}

/// the recording held: its name, what ludwie heard in it (or that it is listening), and another to choose instead
fn recording(ui: &mut Ui, im: &mut Import, held: &str) {
    egui::Frame::new().fill(RAISED.into()).corner_radius(8.0).inner_margin(10.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (tile, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
            ui.painter().rect_filled(tile, 6.0, WELL);
            widgets::paint_icon(ui.painter(), tile.shrink(10.0), Icon::Sample, ACCENT);
            ui.vertical(|ui| {
                ui.label(RichText::new(held).strong().size(14.0));
                let size = im.file.as_ref().map(|f| format!(" · {:.1} MB", f.bytes.len() as f64 / 1_048_576.0));
                let credit = im.hit.as_ref().map(|h| format!(" · {}", h.credit));
                let more = format!("{}{}", size.unwrap_or_default(), credit.unwrap_or_default());
                match (&im.heard, &im.heard_failed) {
                    (Some(l), _) => {
                        _ = ui.label(RichText::new(format!("{}{more}", facts(l))).size(12.0).color(TEXT_DIM))
                    }
                    (None, Some(why)) => {
                        let words = format!("ludwie could not listen to it: {why}");
                        ui.label(RichText::new(words).size(12.0).color(theme::BAD));
                    }
                    (None, None) if im.listening() || im.fetching.is_some() => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            let words = format!("ludwie listens to it: its tempo, key, sections and phrases{more}");
                            ui.label(RichText::new(words).size(12.0).color(TEXT_DIM));
                        });
                    }
                    (None, None) => {
                        _ = ui.label(RichText::new(more.trim_start_matches(" · ")).size(12.0).color(TEXT_DIM))
                    }
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Choose another...").on_hover_text("WAV, MP3, FLAC, AAC, AIFF, Ogg or Opus").clicked() {
                    pick::choose(ui.ctx(), Want::Recording);
                }
            });
        });
    });
}

/// where it plays and how often, as the way it goes in asks: the section a take starts with, its role and its name;
/// the sections a sample plays in, and how often a phrase comes round in them
fn placing(ui: &mut Ui, im: &mut Import, sections: &[String]) {
    if im.how == "whole" {
        choice_row(ui, "Starts with", |ui| {
            for s in sections {
                if widgets::chip(ui, im.from == *s, s, ACCENT).clicked() {
                    im.from = s.clone();
                }
            }
        });
        choice_row(ui, "As", |ui| {
            egui::ComboBox::from_id_salt("import-role").selected_text(format!("a {}", im.role)).show_ui(ui, |ui| {
                for r in ROLES {
                    ui.selectable_value(&mut im.role, r.to_string(), format!("a {r}"));
                }
            });
            ui.add(egui::TextEdit::singleline(&mut im.name).hint_text("track: take1").desired_width(140.0));
            ui.label(
                RichText::new("it plays once from there, on for as long as it lasts").size(11.5).color(TEXT_FAINT),
            );
        });
        return;
    }
    im.places.retain(|p| sections.contains(p));
    choice_row(ui, "Plays in", |ui| {
        for s in sections {
            let on = im.places.contains(s);
            if widgets::chip(ui, on, s, ACCENT).clicked() {
                match on {
                    true => im.places.retain(|p| p != s),
                    false => im.places.push(s.clone()),
                }
            }
        }
        if im.places.is_empty() {
            ui.label(RichText::new("none chosen: where it suits").size(11.5).color(TEXT_FAINT));
        }
    });
    if matches!(im.how, "phrases" | "pieces") {
        every_row(ui, &mut im.every, "");
    }
}

/// the recording held added to the song whole, as a take
fn add_whole(out: &mut Vec<Command>, im: &mut Import, by_id: Option<&str>, found: Option<serde_json::Value>) {
    let name = Some(im.name.trim().to_string()).filter(|n| !n.is_empty());
    let role = if im.role.is_empty() { "vocal".to_string() } else { im.role.clone() };
    match (by_id, &im.file) {
        (Some(path), _) => {
            let (start, end) = (im.chosen.map(|s| s.0), im.chosen.map(|s| s.1));
            out.push(Command::AddTake {
                path: path.to_string(),
                from: im.from.clone(),
                name,
                role: Some(role),
                start,
                end,
            });
            im.sending = im.hit.as_ref().map(|h| Sent::Hit(h.id.clone()));
        }
        (None, Some(file)) => {
            im.upload = Some(super::record::Upload {
                wav: file.bytes.clone(),
                from: im.from.clone(),
                name,
                role,
                request: None,
                file: Some(file.name.clone()),
                found,
                span: im.chosen,
            });
            im.sending = Some(Sent::File(file.clone()));
        }
        (None, None) => {}
    }
    im.said = None;
}

/// the recording held sampled into the song as a passage, chops or a stab, in the sections chosen; a file chosen on
/// this computer is sent as it is, to listen to
fn sample(
    out: &mut Vec<Command>,
    im: &mut Import,
    by_id: Option<&str>,
    found: Option<serde_json::Value>,
) -> Option<super::Listen> {
    let how = Some(im.how.to_string());
    im.said = None;
    match (by_id, &im.file) {
        (Some(path), _) => {
            out.push(Command::SampleSong {
                path: path.to_string(),
                count: None,
                bars: None,
                find: None,
                sections: im.places.clone(),
                how,
                every: None,
                kinds: Vec::new(),
                start: im.chosen.map(|s| s.0),
                end: im.chosen.map(|s| s.1),
            });
            im.sending = im.hit.as_ref().map(|h| Sent::Hit(h.id.clone()));
            None
        }
        (None, Some(file)) => {
            im.sending = Some(Sent::File(file.clone()));
            Some(super::Listen {
                file: file.clone(),
                remake: None,
                flip: false,
                rebuild: false,
                sample: true,
                how,
                sections: im.places.clone(),
                every: None,
                groove: false,
                found,
                recording: false,
                ticket: None,
                span: im.chosen,
            })
        }
        (None, None) => None,
    }
}

/// The Sample window, while it is open: the phrases the auto-sampler offers, numbered as they come in the recording and
/// marked on its timeline, each to hear as it was cut and treated and ticked to go into the song either way; how often
/// they come round, another take of them, and the ticked put in the song.
pub fn pieces(ctx: &egui::Context, cx: &mut Cx) {
    // in the frame its phrases were chosen in, the Add a recording window was drawn: this step takes its place in the next
    if std::mem::take(&mut cx.view.import.drawn) && cx.view.import.sampling {
        ctx.request_repaint();
        return;
    }
    if !cx.view.import.sampling {
        return;
    }
    let im = &cx.view.import;
    let current = !im.awaiting && cx.state.version >= im.offer_version;
    let offered = cx.state.pieces.clone().filter(|_| current);
    let server = cx.server.map(str::to_string);
    let mut open = true;
    let mut cancel = false;
    let what = if im.every_kind { "its pieces" } else { "its sung phrases" };
    let title = offered.as_ref().map_or_else(|| capital(what), |p| format!("{} · {what}", p.recording));
    // in the Add a recording window's place, as its next step: back goes to the ways it could go in
    egui::Window::new(title)
        .id(egui::Id::unique("add-a-recording"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .pivot(Align2::CENTER_TOP)
        .default_pos(ctx.content_rect().center_top() + vec2(0.0, 70.0))
        .default_height(f32::INFINITY)
        .show(ctx, |ui| {
            crate::widgets::fit(ui, |ui| {
                ui.set_width(WIDTH);
                let im = &mut cx.view.import;
                let Some(offered) = offered else {
                    if im.sample_said.as_ref().is_none_or(|(ok, _)| *ok) {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.weak(match (im.offer_span.is_some(), im.every_kind) {
                                (true, _) => "the auto-sampler is cutting your span ...",
                                (false, true) => {
                                    "the auto-sampler is cutting what it holds: its drums, its bass, loops, phrases ..."
                                }
                                (false, false) => "the auto-sampler is listening for the phrases it sings best ...",
                            });
                        });
                    }
                    said(ui, &im.sample_said);
                    ui.add_space(6.0);
                    cancel = ui.button("Cancel").clicked();
                    return;
                };
                if im.choices.0 != offered.seed || im.choices.1.len() != offered.pieces.len() {
                    // the best two phrases, as they were cut, to start with: the phrases come numbered as they come in
                    // the recording, and their scores say which sing best; a piece of another kind is the person's to tick
                    let mut best: Vec<usize> =
                        (0..offered.pieces.len()).filter(|&i| phrase(&offered.pieces[i])).collect();
                    best.sort_by(|a, b| offered.pieces[*b].sung.total_cmp(&offered.pieces[*a].sung));
                    let choices = (0..offered.pieces.len()).map(|i| Choice {
                        used: best.iter().take(2).any(|b| *b == i),
                        treated: false,
                        chopped: false,
                    });
                    im.choices = (offered.seed, choices.collect());
                }
                if ui.small_button("\u{2190} back").on_hover_text("the other ways to put it in").clicked() {
                    cancel = true;
                }
                ui.add_space(4.0);
                if let Some(l) = im.offer_heard.clone() {
                    let marks: Vec<Mark> = offered
                        .pieces
                        .iter()
                        .zip(&im.choices.1)
                        .filter(|(p, _)| p.to > p.from)
                        .map(|(p, c)| Mark { from: p.from, to: p.to, number: Some(p.id), on: c.used })
                        .collect();
                    if let Some(Pressed::Mark(i)) = timeline(ui, &l, &marks, None, None) {
                        let id = marks[i].number;
                        if let Some(c) = offered.pieces.iter().position(|p| Some(p.id) == id) {
                            im.choices.1[c].used = !im.choices.1[c].used;
                        }
                    }
                    ui.add_space(8.0);
                }
                let hear_now = im.hear_now.take();
                let sung = offered.pieces.iter().filter(|p| phrase(p)).count();
                let others = offered.pieces.len() - sung;
                if sung > 0 {
                    ui.horizontal(|ui| {
                        let n = sung;
                        let words = match (n, im.offer_span.is_some()) {
                            (_, true) => "The phrase in your span".to_string(),
                            (1, false) => "1 phrase it sings best".to_string(),
                            _ => format!("{n} phrases it sings best"),
                        };
                        ui.label(RichText::new(words).strong());
                        ui.label(RichText::new("numbered as they come in the recording").size(11.5).color(TEXT_FAINT));
                    });
                    ui.add_space(4.0);
                }
                if sung == 0 && !offered.no_phrase.is_empty() {
                    let why = format!("no phrase to offer: {}", offered.no_phrase);
                    ui.label(RichText::new(why).size(12.0).color(TEXT_FAINT));
                    ui.add_space(4.0);
                }
                // the window's other rows take about 360 points; the pieces scroll in what the window may hold besides
                let room = (crate::widgets::fit_height(ui) - 360.0).max(180.0);
                // as tall whatever is offered, so that the window keeps its height as the pieces come
                egui::ScrollArea::vertical().max_height(room).auto_shrink([false, false]).show(ui, |ui| {
                    for (i, p) in offered.pieces.iter().enumerate() {
                        if i == sung && others > 0 {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Its drums, bass and loops").strong());
                                let more = match im.offer_span {
                                    Some(_) => "each kind your span holds, cut there",
                                    None => "the best of each kind it holds, and more where they differ",
                                };
                                ui.label(RichText::new(more).size(11.5).color(TEXT_FAINT));
                            });
                            ui.add_space(4.0);
                        }
                        piece(ui, im, p, i, hear_now, server.as_deref());
                        ui.add_space(6.0);
                    }
                });
                if let Some(why) = &im.play_said {
                    ui.label(RichText::new(format!("could not play it: {why}")).color(ui.visuals().error_fg_color));
                }
                let places = if im.places.is_empty() {
                    "where each suits".to_string()
                } else {
                    format!("in {}", im.places.join(", "))
                };
                if sung > 0 {
                    every_row(ui, &mut im.every, &format!(" · {places}"));
                    ui.add_space(6.0);
                }
                egui::Frame::new()
                .fill(theme::alpha(theme::GOOD, 0.1))
                .stroke(Stroke::new(1.0, theme::alpha(theme::GOOD, 0.45)))
                .corner_radius(6.0)
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let note = match (sung > 0, others > 0) {
                        (true, false) => {
                            "Each piece is cut in the quiet before its first word and after its last note dies away: \
                             none starts or ends inside a word."
                        }
                        (true, true) => {
                            "Each phrase is cut in the quiet before its first word and after its last note dies away; \
                             each other piece on the recording's bars, to loop all through the sections it goes in."
                        }
                        _ => "Each piece is cut on the recording's bars, to loop all through the sections it goes in.",
                    };
                    ui.label(RichText::new(note).size(12.0).color(theme::lit(theme::GOOD, 0.35)));
                });
                ui.add_space(6.0);
                ui.separator();
                let keep: Vec<ludwie_api::KeptPiece> = offered
                    .pieces
                    .iter()
                    .zip(&im.choices.1)
                    .filter(|(_, c)| c.used)
                    .map(|(p, c)| ludwie_api::KeptPiece { id: p.id, treated: c.treated, chopped: c.chopped })
                    .collect();
                ui.horizontal(|ui| {
                    let (again, tip) = match others > 0 {
                        true => {
                            ("\u{21bb} Another take", "other pieces of each kind among the good ones, other treatments")
                        }
                        false => ("\u{21bb} Other phrases", "other phrases among the good ones, other treatments"),
                    };
                    let another = ui.add(egui::Button::new(again).min_size(vec2(0.0, 30.0))).on_hover_text(tip);
                    if another.clicked() {
                        cx.out.push(Command::RedrawPieces { seed: None });
                        (im.sample_said, im.awaiting) = (None, true);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let one = if others > 0 { "piece" } else { "phrase" };
                        let label = match keep.len() {
                            0 => "Put them in the song".to_string(),
                            1 => format!("Put 1 {one} in the song"),
                            n => format!("Put {n} {one}s in the song"),
                        };
                        let put = widgets::primary(ui, &label, !keep.is_empty())
                            .on_disabled_hover_text(format!("tick a {one} first"));
                        if put.clicked() {
                            let every = im.every.map(str::to_string);
                            cx.out.push(Command::KeepPieces { keep: keep.clone(), sections: im.places.clone(), every });
                            im.sample_said = None;
                        }
                        if ui.add(egui::Button::new("Cancel").min_size(vec2(0.0, 30.0))).clicked() {
                            cancel = true;
                        }
                    });
                });
                said(ui, &im.sample_said);
            })
        });
    let im = &mut cx.view.import;
    // kept or closed, the offer goes, and so does the window; back, the window shows the ways again
    if !open || cancel || im.kept {
        if im.kept || !open {
            im.open = false;
            im.forget_sampled();
        }
        im.sample_afresh(false);
        if let Some(player) = im.player.as_mut() {
            player.stop();
        }
        (im.hearing, im.span) = (None, None);
    }
}

/// whether a piece offered is a phrase sung whole (a ludwie before 0.11 says no kind: each of its pieces is one)
fn phrase(p: &PieceView) -> bool {
    p.kind.is_empty() || p.kind == "phrase"
}

/// what a piece of `kind` is, as the Sample window names it (`ludwie_api::PIECE_KINDS`)
fn kind_words(kind: &str) -> &'static str {
    match kind {
        "hook" => "Loop of its hook",
        "passage" => "Loop of another passage",
        "break" => "Drum break",
        "bass" => "Bass line",
        "stab" => "Stab of its chords",
        _ => "Phrase",
    }
}

/// A piece offered, as a row: ticked to go in, what it is and where (a phrase how sung, a piece of another kind what
/// it scored for), to hear as it was cut and treated, and which of the two goes in.
fn piece(ui: &mut Ui, im: &mut Import, p: &PieceView, i: usize, hear_now: Option<(u32, bool)>, server: Option<&str>) {
    let cut = if phrase(p) { "as it was cut, cleaned of the recording's drums" } else { "as it was cut" };
    let used = im.choices.1[i].used;
    let stroke = if used { Stroke::new(1.0, theme::alpha(ACCENT, 0.9)) } else { Stroke::new(1.0, LINE) };
    let fill = if used { theme::mix(RAISED, ACCENT, 0.08) } else { RAISED.into() };
    egui::Frame::new().fill(fill).stroke(stroke).corner_radius(8.0).inner_margin(10.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.checkbox(&mut im.choices.1[i].used, "").on_hover_text("tick it to put it in the song");
            ui.vertical(|ui| {
                // "bars 12-13, 0:31": the bars go after its section, the time with how long and how sung it is
                let (bars, at) = p.place.split_once(", ").unwrap_or((p.place.as_str(), ""));
                let section = if p.section.is_empty() { String::new() } else { format!("{}, ", capital(&p.section)) };
                ui.horizontal(|ui| {
                    let what = if phrase(p) { String::new() } else { format!("{} · ", kind_words(&p.kind)) };
                    ui.label(RichText::new(format!("{} · {what}{section}{bars}", p.id)).strong());
                    let bars_long = if p.bars == 1 { "1 bar".to_string() } else { format!("{} bars", p.bars) };
                    let at = if at.is_empty() { String::new() } else { format!("{at} · ") };
                    let words = match phrase(p) {
                        true => format!("{at}{bars_long} · {:.0}% sung", p.sung * 100.0),
                        false => format!("{at}{bars_long}"),
                    };
                    ui.label(RichText::new(words).size(11.5).color(TEXT_DIM));
                });
                // what it scored for: "the drums alone, busy, it loops cleanly"
                if !phrase(p) && !p.about.is_empty() {
                    ui.label(RichText::new(&p.about).size(11.5).color(TEXT_FAINT));
                }
                if im.choices.1[i].used {
                    ui.horizontal(|ui| {
                        let choice = &mut im.choices.1[i];
                        if widgets::chip(ui, !choice.treated, "as cut", ACCENT).on_hover_text(cut).clicked() {
                            choice.treated = false;
                        }
                        // "washed: an echo on the dotted eighth into a long hall" is "washed", the rest on hover
                        let named = p.treatment.split_once(':').map_or(p.treatment.as_str(), |(name, _)| name);
                        if widgets::chip(ui, choice.treated, named, ACCENT)
                            .on_hover_text(format!("through its treatment: {}", p.treatment))
                            .clicked()
                        {
                            choice.treated = true;
                        }
                        // whole, or cut at its hits onto pads (a stab is one hit already)
                        if p.kind != "stab" {
                            ui.add_space(10.0);
                            let whole = if phrase(p) { "as a phrase, whole" } else { "as a loop, whole" };
                            if widgets::chip(ui, !choice.chopped, "whole", ACCENT).on_hover_text(whole).clicked() {
                                choice.chopped = false;
                            }
                            let pads = "chopped at its hits onto pads, each a drum lane playing it as it was: play them \
                                        otherwise in the Drums tab, or from a phone";
                            if widgets::chip(ui, choice.chopped, "on pads", ACCENT).on_hover_text(pads).clicked() {
                                choice.chopped = true;
                            }
                        }
                    });
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (treated, label, url, tip) in
                    [(true, "treated", &p.treated, p.treatment.as_str()), (false, "as cut", &p.raw, cut)]
                {
                    let button = if im.loading(url) {
                        format!("\u{2026} {label}")
                    } else if im.hearing.as_deref() == Some(url.as_str()) {
                        "\u{25a0} stop".to_string()
                    } else {
                        format!("\u{25b6} {label}")
                    };
                    let asked = hear_now == Some((p.id, treated));
                    if ui.add(egui::Button::new(button).min_size(vec2(0.0, 26.0))).on_hover_text(tip).clicked() || asked
                    {
                        im.hear(ui.ctx(), url, &format!("{} {label}", p.id), url, server);
                    }
                }
            });
        });
    });
}

/// the search of the free libraries: words, what they offer, each to hear and to use
fn library(ui: &mut egui::Ui, im: &mut Import, server: Option<&str>) {
    ui.label("Search the free libraries (CC0, public domain, CC BY):");
    ui.horizontal(|ui| {
        let words = ui.add(
            egui::TextEdit::singleline(&mut im.query)
                .hint_text("a soul singer, a jazz drum break")
                .desired_width(300.0),
        );
        let enter = words.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let go = ui.add_enabled(!im.searching && !im.query.trim().is_empty(), egui::Button::new("Search"));
        if (go.clicked() || enter) && !im.query.trim().is_empty() && !im.searching {
            (im.search, im.searching, im.hits) = (Some(im.query.trim().to_string()), true, None);
        }
    });
    if im.searching {
        ui.weak("searching ...");
    }
    let Some(hits) = im.hits.clone() else { return };
    let hits = match hits {
        Ok(hits) if hits.is_empty() => {
            ui.weak("nothing under a licence that lets you publish music made with it: try other words");
            return;
        }
        Ok(hits) => hits,
        Err(e) => {
            ui.label(RichText::new(e).color(ui.visuals().error_fg_color));
            return;
        }
    };
    // as tall whatever the search finds, so that the window keeps its height as the hits come
    egui::ScrollArea::vertical().max_height(220.0).auto_shrink([true, false]).id_salt("library-hits").show(ui, |ui| {
        for h in &hits {
            ui.horizontal(|ui| {
                let (glyph, tip) = if im.loading(&h.id) {
                    ("\u{2026}", "on its way: it plays as it arrives")
                } else if im.hearing.as_deref() == Some(h.id.as_str()) {
                    ("\u{25a0}", "stop")
                } else {
                    ("\u{25b6}", "hear it")
                };
                if ui.small_button(glyph).on_hover_text(tip).clicked() {
                    im.hear(ui.ctx(), &h.id, &h.title, &h.audio, server);
                }
                let fetching = im.fetching.as_ref().is_some_and(|(f, _, held)| f.id == h.id && !held);
                let chosen = im.hit.as_ref().is_some_and(|c| c.id == h.id);
                let label = if fetching {
                    "fetching"
                } else if chosen {
                    "chosen"
                } else {
                    "Choose"
                };
                let choose = ui.add_enabled(!fetching && !chosen, egui::Button::new(label).small());
                if choose.on_hover_text("hold it here: ludwie listens to it, then it goes in as you choose").clicked() {
                    im.take_up(ui.ctx(), h, server);
                }
                let secs = h.seconds.map(|s| format!(", {}", clock(s))).unwrap_or_default();
                ui.label(RichText::new(&h.title).strong());
                ui.weak(format!("{}, {}{secs}", h.creator, h.licence)).on_hover_text(&h.page);
            });
        }
    });
    if let Some(why) = im.play_said.as_ref().filter(|_| !im.sampling) {
        ui.label(RichText::new(format!("could not play it: {why}")).color(ui.visuals().error_fg_color));
    }
}

/// what ludwie said of the last recording
fn said(ui: &mut egui::Ui, said: &Option<(bool, String)>) {
    if let Some((ok, text)) = said {
        let color = if *ok { ui.visuals().text_color() } else { ui.visuals().error_fg_color };
        ui.label(RichText::new(text).color(color));
    }
}

/// the Trim window, while a take is being trimmed
fn trim(ctx: &egui::Context, cx: &mut Cx) {
    let Some(t) = cx.view.import.trim.as_mut() else { return };
    let mut open = true;
    let mut done = false;
    egui::Window::new(format!("Trim {}", t.track)).open(&mut open).resizable(false).collapsible(false).show(
        ctx,
        |ui| {
            ui.label(format!("{} is {:.2} s of its recording. Keep:", t.track, t.seconds));
            egui::Grid::new("trim-take").num_columns(2).show(ui, |ui| {
                ui.label("from");
                ui.add(egui::Slider::new(&mut t.start, 0.0..=t.seconds).suffix(" s").max_decimals(2));
                ui.end_row();
                ui.label("to");
                ui.add(egui::Slider::new(&mut t.end, 0.0..=t.seconds).suffix(" s").max_decimals(2));
                ui.end_row();
            });
            t.end = t.end.max(t.start);
            ui.weak("It still plays from the start of its section; undo brings the whole of it back.");
            let keeps = t.end - t.start >= 0.1 && (t.start > 0.0 || t.end < t.seconds);
            if ui.add_enabled(keeps, egui::Button::new("Trim")).clicked() {
                let end = (t.end < t.seconds).then_some(t.end);
                cx.out.push(ludwie_api::Command::TrimTake { track: t.track.clone(), start: t.start, end });
                done = true;
            }
        },
    );
    if done || !open {
        cx.view.import.trim = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ludwie_api::{BarHeard, SectionHeard};

    fn heard() -> Listened {
        let bar = |b: usize| BarHeard { start: 1.0 + b as f64 * 2.0, chord: "Am".into(), numeral: "i".into() };
        let section = |start_bar: usize, bars: usize, kind: &str| SectionHeard {
            start_bar,
            bars,
            kind: kind.into(),
            ..Default::default()
        };
        Listened {
            name: "Tranquilize.mp3".into(),
            secs: 222.0,
            bpm: 92.4,
            key: "A minor".into(),
            bars: (0..12).map(bar).collect(),
            end: 25.0,
            sections: vec![
                section(0, 2, "intro"),
                section(2, 4, "verse"),
                section(6, 4, "chorus"),
                section(10, 2, "verse"),
            ],
            phrases: vec![[3.2, 6.9]],
            ..Default::default()
        }
    }

    #[test]
    fn a_recording_heard_says_its_length_tempo_key_and_voice_and_names_its_sections_as_they_come() {
        let l = heard();
        assert_eq!(facts(&l), "3:42 · 92 BPM · A minor · a voice sings in it");
        let names: Vec<String> = sections_of(&l).into_iter().map(|s| s.2).collect();
        assert_eq!(names, ["Intro", "Verse 1", "Chorus", "Verse 2"]);
        let (from, to, _) = &sections_of(&l)[1];
        assert_eq!((*from, *to), (5.0, 13.0));
        assert_eq!(facts(&Listened { phrases: Vec::new(), ..l }), "3:42 · 92 BPM · A minor · no voice heard in it");
    }

    #[test]
    fn what_was_heard_goes_to_the_window_that_asked_and_so_does_the_answer_after_it() {
        let file = |name: &str| Picked { name: name.into(), bytes: vec![1, 2, 3], folder: None };
        let mut im = Import::default();
        im.holds(file("Tranquilize.mp3"));
        assert!(im.listening() && !im.wants("Tranquilize.mp3"), "held, not sent yet");
        assert_eq!(im.next_to_hear().map(|f| f.name.clone()).as_deref(), Some("Tranquilize.mp3"));
        assert!(im.wants("Tranquilize.mp3") && !im.wants("another.mp3") && im.next_to_hear().is_none());
        im.heard_it(Box::new(heard()));
        assert!(!im.wants("Tranquilize.mp3") && !im.listening() && im.heard.is_some(), "what was heard came");
        // the next goes once the answer after it has come, which is the first one's
        im.holds(file("broken.mp3"));
        assert!(im.next_to_hear().is_none(), "it waits for the answer");
        im.hearing_answered(true, "analyzed Tranquilize.mp3");
        assert!(im.heard_failed.is_none() && im.next_to_hear().is_some());
        // one that could not be heard says why, in the window
        im.hearing_answered(false, "cannot decode broken.mp3");
        assert_eq!(im.heard_failed.as_deref(), Some("cannot decode broken.mp3"));
        assert!(!im.listening());
    }

    #[test]
    fn what_was_heard_in_one_held_before_is_the_windows_but_not_shown_and_the_next_goes_after_its_answer() {
        let file = |name: &str| Picked { name: name.into(), bytes: vec![1, 2, 3], folder: None };
        let mut im = Import::default();
        im.holds(file("Tranquilize.mp3"));
        im.next_to_hear();
        // another chosen while the first is heard: what comes of the first stays in the window, unshown, and the
        // other goes once the first is answered
        im.holds(file("another.mp3"));
        assert!(im.listening() && im.next_to_hear().is_none());
        im.heard_it(Box::new(heard()));
        assert!(im.heard.is_none() && im.listening());
        im.hearing_answered(true, "analyzed Tranquilize.mp3");
        assert_eq!(im.next_to_hear().map(|f| f.name.clone()).as_deref(), Some("another.mp3"));
        im.heard_it(Box::new(Listened { name: "another.mp3".into(), ..heard() }));
        assert_eq!(im.heard.as_ref().map(|h| h.name.as_str()), Some("another.mp3"));
        im.hearing_answered(true, "analyzed another.mp3");
        // one held before that could not be heard says nothing of the one held now, which goes next
        im.holds(file("broken.mp3"));
        im.next_to_hear();
        im.holds(file("fine.mp3"));
        im.hearing_answered(false, "cannot decode broken.mp3");
        assert!(im.heard_failed.is_none() && im.listening(), "not the one held");
        assert_eq!(im.next_to_hear().map(|f| f.name.clone()).as_deref(), Some("fine.mp3"));
        // what is heard in a recording of another name, the studio's own, is not the window's
        assert!(!im.wants("Tranquilize.mp3"));
    }

    #[test]
    fn the_sample_windows_timeline_is_the_recording_it_offers_pieces_of() {
        let file = |name: &str| Picked { name: name.into(), bytes: vec![1, 2, 3], folder: None };
        let mut im = Import::default();
        im.holds(file("Tranquilize.mp3"));
        im.next_to_hear();
        // the pieces asked for before ludwie has said what it hears: the timeline comes when it does
        im.sample_afresh(true);
        im.heard_it(Box::new(heard()));
        assert_eq!(im.offer_heard.as_ref().map(|h| h.name.as_str()), Some("Tranquilize.mp3"));
        im.hearing_answered(true, "analyzed Tranquilize.mp3");
        im.holds(file("another.mp3"));
        im.next_to_hear();
        im.heard_it(Box::new(Listened { name: "another.mp3".into(), ..heard() }));
        assert_eq!(im.offer_heard.as_ref().map(|h| h.name.as_str()), Some("Tranquilize.mp3"), "another held after");
        im.sample_afresh(false);
        assert!(im.offer_heard.is_none());
    }

    #[test]
    fn a_library_recording_held_by_its_id_is_the_same_one_when_its_audio_arrives_to_be_heard() {
        let hit = LibraryHit {
            id: "freesound:629052".into(),
            title: "Tranquilize".into(),
            audio: "/api/library/audio?id=freesound%3A629052&ext=.mp3".into(),
            ..LibraryHit::default()
        };
        let mut im = Import::default();
        // held at once by its id, as a ludwie holds it (`take_up`), and the Sample window opened before its audio
        // has arrived to be heard
        (im.hit, im.open) = (Some(hit.clone()), true);
        im.held_anew(None);
        let (tx, rx) = std::sync::mpsc::channel();
        im.fetching = Some((hit, rx, true));
        im.sample_afresh(true);
        tx.send(Ok(vec![1, 2, 3])).unwrap();
        im.arrivals();
        let file = im.next_to_hear().expect("its audio, to hear");
        im.heard_it(Box::new(Listened { name: file.name.clone(), ..heard() }));
        assert!(im.heard.is_some(), "what was heard in the one held");
        assert_eq!(im.offer_heard.as_ref().map(|h| &h.name), Some(&file.name), "and the Sample window's timeline");
    }

    /// Closed by any way but its own buttons (its flag alone, as the toolbar's + closed it before it became Add) while +
    /// Track's Sampled waited for a find, the window forgets it: opened again, its search's first find is the person's
    /// to choose (Bugbot, on #478).
    #[test]
    fn a_sampled_track_closed_by_any_way_takes_nothing_up_when_the_window_opens_again() {
        let hit = |id: &str| LibraryHit { id: id.into(), title: id.into(), ..LibraryHit::default() };
        let mut im = Import::default();
        im.sample_for("funk drum break", "pieces");
        // closed by its flag alone, as no button of the window's ran
        im.open = false;
        im.while_closed();
        im.open = true;
        im.hits = Some(Ok(vec![hit("freesound:1")]));
        im.took_first();
        assert_eq!(im.use_nth, None, "nothing taken up after the window closed");
    }

    #[test]
    fn a_sampled_track_takes_up_the_first_recording_its_search_offers_once_and_goes_in_as_asked() {
        let hit = |id: &str| LibraryHit { id: id.into(), title: id.into(), ..LibraryHit::default() };
        let mut im = Import::default();
        im.sample_for("funk drum break", "pieces");
        assert!(im.open && im.browse && im.searching, "the window opens on the search");
        assert_eq!((im.query.as_str(), im.how), ("funk drum break", "pieces"));
        im.took_first();
        assert_eq!(im.use_nth, None, "nothing listed yet");
        im.hits = Some(Ok(vec![hit("freesound:1"), hit("freesound:2")]));
        im.took_first();
        assert_eq!(im.use_nth, Some(0), "the first find, as its Choose button takes it");
        im.use_nth = None;
        im.took_first();
        assert_eq!(im.use_nth, None, "once");
        // a search that found nothing takes nothing, and leaves nothing waiting for the next search
        im.sample_for("nothing at all", "stabs");
        im.hits = Some(Ok(Vec::new()));
        im.took_first();
        assert!(!im.take_first && im.use_nth.is_none());
        im.hits = Some(Ok(vec![hit("freesound:3")]));
        im.took_first();
        assert_eq!(im.use_nth, None, "a later search by hand is the person's to choose from");
        // asked for, then searched by hand before anything was listed: the hand search's finds are the person's
        im.sample_for("funk drum break", "pieces");
        im.search_for("rain on a window");
        im.hits = Some(Ok(vec![hit("freesound:4")]));
        im.took_first();
        assert_eq!(im.use_nth, None, "a search by hand takes nothing up");
        // asked for, then a recording dropped in: the window keeps the recording, and the search's first find stays
        // unchosen
        im.sample_for("funk drum break", "pieces");
        im.holds(Picked { name: "take.wav".into(), bytes: vec![0; 4], folder: None });
        im.hits = Some(Ok(vec![hit("freesound:5")]));
        im.took_first();
        assert!(im.use_nth.is_none() && im.file.is_some(), "the dropped recording stays held");
        // asked for, then the window closed before the search answered
        im.sample_for("funk drum break", "pieces");
        im.forget_sampled();
        im.open = true;
        im.hits = Some(Ok(vec![hit("freesound:6")]));
        im.took_first();
        assert_eq!(im.use_nth, None, "nothing is taken up in a window opened again");
    }

    #[test]
    fn a_span_dragged_on_the_timeline_snaps_to_the_bars_and_under_a_bar_to_the_beats() {
        // bars of 2 s from 1 s in, beats of half a second
        let l = heard();
        let lines = bar_lines(&l);
        // most of a bar or more: the nearest bar lines, whichever way it was dragged
        assert_eq!(snapped(&lines, l.secs, 5.3, 12.6, false), (5.0, 13.0));
        assert_eq!(snapped(&lines, l.secs, 12.6, 5.3, false), (5.0, 13.0));
        // under a bar: the nearest beats, a beat at least
        assert_eq!(snapped(&lines, l.secs, 7.1, 7.9, false), (7.0, 8.0));
        assert_eq!(snapped(&lines, l.secs, 7.1, 7.2, false), (7.0, 7.5));
        // before the first bar and after the last, bars as long as those
        assert_eq!(snapped(&lines, l.secs, 0.2, 2.8, false), (1.0, 3.0));
        assert_eq!(snapped(&lines, l.secs, 30.1, 33.9, false), (31.0, 33.0));
        // at the recording's end: a span within it and the right way round, however near the end it starts
        for (a, b) in
            [(l.secs - 0.1, l.secs), (l.secs, l.secs), (l.secs - 1.6, l.secs + 3.0), (l.secs - 0.2, l.secs - 1.9)]
        {
            let (from, to) = snapped(&lines, l.secs, a, b, false);
            assert!(0.0 <= from && from < to && to <= l.secs, "{a}-{b}: {from}-{to}");
        }
        // with Alt held, as dragged: a tenth of a second at least
        assert_eq!(snapped(&lines, l.secs, 7.13, 7.71, true), (7.13, 7.71));
        let (from, to) = snapped(&lines, l.secs, 7.13, 7.15, true);
        assert!(from == 7.13 && (to - 7.23).abs() < 1e-9, "{to}");
        // in words, as the row under the timeline says it
        assert_eq!(span_words(&lines, (5.0, 13.0)), "bars 3-6 · 4 bars · 0:05.0 to 0:13.0");
        assert_eq!(span_words(&lines, (5.0, 7.0)), "bar 3 · 1 bar · 0:05.0 to 0:07.0");
        assert_eq!(span_words(&lines, (7.0, 8.0)), "2 beats · 0:07.0 to 0:08.0");
        assert_eq!(span_words(&lines, (7.0, 7.5)), "1 beat · 0:07.0 to 0:07.5");
        assert_eq!(span_words(&lines, (7.13, 7.71)), "0.58 s · 0:07.1 to 0:07.7");
    }

    #[test]
    fn a_span_chosen_goes_in_whichever_way_is_chosen_and_another_recording_lets_it_go() {
        let mut im = Import::default();
        im.holds(Picked { name: "song.mp3".into(), bytes: vec![1, 2, 3], folder: None });
        (im.chosen, im.how) = (Some((5.0, 13.0)), "passage");
        let span = |c: &Command| match c {
            Command::SampleSong { start, end, .. } | Command::AddTake { start, end, .. } => start.zip(*end),
            _ => None,
        };
        // a library's recording, by its id, with a ludwie
        let mut out = Vec::new();
        assert!(sample(&mut out, &mut im, Some("library:freesound:1"), None).is_none());
        assert_eq!(span(&out[0]), Some((5.0, 13.0)), "{:?}", out[0]);
        assert!(matches!(&out[0], Command::SampleSong { how: Some(h), .. } if h == "passage"));
        // a file of this computer's, sent to be listened to
        let sent = sample(&mut out, &mut im, None, None).expect("the file, to listen to");
        assert_eq!(sent.span, Some((5.0, 13.0)));
        // added whole: the take cut to it
        add_whole(&mut out, &mut im, Some("library:freesound:1"), None);
        assert_eq!(out.last().and_then(span), Some((5.0, 13.0)));
        add_whole(&mut out, &mut im, None, None);
        assert_eq!(im.upload.as_ref().and_then(|u| u.span), Some((5.0, 13.0)));
        // another recording held: the span was the last one's
        im.holds(Picked { name: "other.mp3".into(), bytes: vec![4], folder: None });
        assert_eq!(im.chosen, None);
    }

    /// The keyboard reaches a span as a drag does: Tab to the waveform, the arrows move a span a bar (the first bar
    /// when none is chosen), Shift with them changes its length, Space hears it, Esc lets it go.
    #[test]
    fn the_keys_choose_a_span_a_bar_at_a_time_once_tab_reaches_the_waveform() {
        let (l, ctx) = (heard(), egui::Context::default());
        let (mut chosen, mut drag) = (None, None);
        let key = |key: egui::Key, modifiers: egui::Modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let mut frame = |events: Vec<egui::Event>| {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0));
            let mut pressed = None;
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut full = ctx.run_ui(input, |ui| {
                let pick = Pick { chosen: &mut chosen, drag: &mut drag, free: false };
                pressed = timeline(ui, &l, &[], None, Some(pick));
            });
            // the fonts' textures, which nothing draws here
            full.textures_delta.clear();
            (chosen, pressed)
        };
        let none = egui::Modifiers::NONE;
        frame(vec![key(egui::Key::Tab, none)]);
        assert_eq!(frame(vec![key(egui::Key::ArrowRight, none)]).0, Some((1.0, 3.0)), "the first bar");
        assert_eq!(frame(vec![key(egui::Key::ArrowRight, egui::Modifiers::SHIFT)]).0, Some((1.0, 5.0)), "two bars");
        assert_eq!(frame(vec![key(egui::Key::ArrowRight, none)]).0, Some((3.0, 7.0)), "moved a bar, as long");
        assert_eq!(frame(vec![key(egui::Key::ArrowLeft, egui::Modifiers::SHIFT)]).0, Some((3.0, 5.0)), "a bar again");
        assert_eq!(
            frame(vec![key(egui::Key::ArrowLeft, egui::Modifiers::SHIFT)]).0,
            Some((3.0, 5.0)),
            "a bar at least"
        );
        assert_eq!(frame(vec![key(egui::Key::Space, none)]).1, Some(Pressed::Chosen), "heard");
        assert_eq!(frame(vec![key(egui::Key::Escape, none)]).0, None, "let go");
    }
}
