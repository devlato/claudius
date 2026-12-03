//! Takes: recordings for the song, sent by the studio as a file's bytes or named by path, kept with the song
//! (`ludwie::take`). And recordings the studio sends to be listened to (`analyze_bytes`, `remake_bytes`): what a
//! remake makes of one is kept with its song, and the last analyzed is kept only until another is.

use std::path::Path;
use std::sync::Arc;

use ludwie::audio::{self, Stereo};
use ludwie::{config, model, scratch, take};
use ludwie_api::Reply;
use ludwie_session::listen::{cut_to, kind};

use super::{App, no, ok};

/// the largest take the studio may send: about 13 minutes of 32-bit float stereo at 48 kHz
pub const MAX_TAKE: usize = 300 << 20;

/// A take sent as the file itself (`/api/takes`): the section it starts with, its track's name and its role, the take
/// request (`request_take`) it answers, the name of the file it is (which says its kind when its bytes do not), and the
/// span of it chosen by hand, which the take is cut to.
#[derive(Default)]
pub struct TakeSent<'a> {
    pub from: &'a str,
    pub name: Option<&'a str>,
    pub role: Option<&'a str>,
    pub request: Option<u64>,
    pub file: Option<&'a str>,
    pub span: Option<(f64, f64)>,
}

impl App {
    /// a recording sent as a file's bytes (WAV, FLAC, Ogg, MP3 or AIFF), added as a take, cut to the span of it chosen
    /// by hand when one was; it answers take request `t.request` when it was recorded for one
    pub fn add_take_bytes(self: &Arc<Self>, bytes: Vec<u8>, t: &TakeSent) -> Reply {
        // the file's own name says its kind first, as the demo reads it; its bytes, when it has none
        let named = t.file.and_then(|f| f.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase());
        let Some(ext) = named.or_else(|| kind(&bytes).map(str::to_string)) else {
            return no("send the take as a WAV, FLAC, Ogg, MP3, AAC or AIFF file", self.version());
        };
        let ext = ext.as_str();
        let x = audio::load_bytes(bytes, ext).map_err(|e| format!("cannot read the take: {e:#}"));
        match x.and_then(|x| cut_to(x, t.span)) {
            Ok(x) => self.answer(t.request, self.add_take(x, t.from, t.name, t.role, &take::Sources::default())),
            Err(e) => no(e, self.version()),
        }
    }

    /// the auto-sampler's pieces of a recording sent as the file itself, as `sample_pieces` offers a path's
    pub fn pieces_bytes(
        self: &Arc<Self>,
        bytes: Vec<u8>,
        name: &str,
        opt: ludwie::sampler::Options,
        seed: u64,
    ) -> Reply {
        match self.decode(bytes, name) {
            Ok(x) => self.offer_pieces(Arc::new(x), name, take::Sources::default(), opt, seed),
            Err(e) => no(e, self.version()),
        }
    }

    /// what ludwie hears in a recording sent as a file's bytes, named `name` (whose extension says its format, if it
    /// has one), kept with its audio until another is analyzed
    pub fn analyze_bytes(self: &Arc<Self>, bytes: Vec<u8>, name: &str) -> ludwie_api::Analyzed {
        match self.decode(bytes, name) {
            Ok(x) => self.analyze_audio(&x, name),
            Err(e) => ludwie_api::Analyzed { reply: no(e, self.version()), heard: None },
        }
    }

    /// a new song from a recording sent as a file's bytes, built on it as `how` says, as `remake` makes one from a
    /// path
    pub(crate) fn remake_bytes(self: &Arc<Self>, bytes: Vec<u8>, name: &str, ask: super::RemakeAsk) -> Reply {
        match self.decode(bytes, name) {
            Ok(x) => self.remake_audio(&x, name, ask),
            Err(e) => no(e, self.version()),
        }
    }

    /// a recording sent as a file's bytes, its vocals sampled into the song, as `sample_song` samples a path's
    /// The recording sent for pitch check `id`, sung over its phrases from their first beat: what ludwie hears in
    /// it, which answers the check, and the voice it hears, which becomes the person's (and is kept, when the app
    /// keeps one).
    pub fn pitch_check_bytes(self: &Arc<Self>, bytes: Vec<u8>, id: u64) -> Reply {
        let v = self.version();
        let check = match &self.lock().pitch_check {
            Some((c, view)) if view.id == id && view.status == ludwie_api::TakeStatus::Waiting => c.clone(),
            Some((_, view)) if view.id == id => return no(format!("pitch check {id} is answered already"), v),
            _ => return no(format!("no pitch check {id}: ask for one with request_pitch_check"), v),
        };
        let Some(ext) = kind(&bytes) else {
            return no("send the pitch check as a WAV, FLAC, Ogg, MP3 or AIFF file", v);
        };
        let x = match audio::load_bytes(bytes, ext) {
            Ok(x) => x,
            Err(e) => return no(format!("cannot read the pitch check: {e:#}"), v),
        };
        let heard = check.hear(&x);
        let said = heard.describe();
        if heard.answers.iter().all(|a| a.sung.is_none()) {
            return no(said, v);
        }
        if let Some(path) = &self.voice_file {
            let earlier = std::fs::read_to_string(path).unwrap_or_default();
            let kept = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|_| std::fs::write(path, super::voice::written(&heard.voice, &earlier)));
            if let Err(e) = kept {
                self.update(|s| s.say(format!("cannot keep the voice in {}: {e}", path.display())));
            }
        }
        let v = self.update(|s| {
            // the check these answers are for, while it waits: one asked for since keeps waiting for its own
            if let Some((_, view)) = &mut s.pitch_check
                && view.id == id
                && view.status == ludwie_api::TakeStatus::Waiting
            {
                (view.status, view.answer) = (ludwie_api::TakeStatus::Taken, Some(said.clone()));
            }
            s.voice = Some(heard.voice.clone());
            s.say(format!("heard the pitch check: {said}"));
            s.version + 1
        });
        ok(said, v)
    }

    /// a recording sent as the file itself (`name`: the file's name), whose groove to take, as `extract_groove` takes
    /// one from a path
    pub fn groove_bytes(
        self: &Arc<Self>,
        bytes: Vec<u8>,
        name: &str,
        groove: Option<String>,
        lanes: &[String],
        bpm: Option<f64>,
    ) -> Reply {
        match self.decode(bytes, name) {
            Ok(x) => {
                let groove = groove.filter(|g| !g.trim().is_empty()).unwrap_or_else(|| super::groove_name(name));
                self.groove_audio(&x, name, &groove, lanes, bpm)
            }
            Err(e) => no(e, self.version()),
        }
    }

    pub fn sample_bytes(self: &Arc<Self>, bytes: Vec<u8>, name: &str, opt: &ludwie::sampler::Options) -> Reply {
        match self.decode(bytes, name) {
            Ok(x) => self.sample_audio(&x, name, opt, &take::Sources::default()),
            Err(e) => no(e, self.version()),
        }
    }

    /// the vocals of recording `x`, called `name`, sampled into the song: the phrases kept with its takes
    /// (`sources`: what the recording credits, which each phrase cut from it credits too)
    pub(super) fn sample_audio(
        self: &Arc<Self>,
        x: &Stereo,
        name: &str,
        opt: &ludwie::sampler::Options,
        sources: &take::Sources,
    ) -> Reply {
        let v = self.version();
        if self.blueprint().is_none() {
            return no("no song yet: start one with new_song, then sample a recording into it", v);
        }
        let dir = take::dir(self.lock().folder.as_deref());
        if !config::write_allowed(&dir, self.roots.as_deref()) {
            return no(format!("{} is outside the folders this ludwie may write", dir.display()), v);
        }
        let ears = self.ears.get().and_then(|e| e.as_ref());
        // taken apart first, so that the studio shows how far that has got: the sampler finds its stems kept
        self.listening(&format!("taking {name} apart into its voice, drums, bass and the rest"), |done| {
            ludwie::stems::of(x, done)
        });
        let sampled = super::pieces::sampled;
        let before = sampled(self.blueprint().as_ref());
        let r = self.listening(&format!("sampling the voice of {name}"), |_| {
            self.edit_with(|bp| ludwie::sampler::sample(bp, x, name, ears, opt, &dir).map(|s| s.said(name)))
        });
        // the phrases are in the song by now: a credit not kept is said, not taken for a failure
        let mut r = r;
        if r.ok && !sources.is_empty() {
            for file in sampled(self.blueprint().as_ref()).difference(&before) {
                if let Err(e) = take::keep_sources(Path::new(file), sources) {
                    r.message.push_str(&format!("\ncannot keep what {file} credits: {e:#}"));
                }
            }
        }
        r
    }

    /// the voice of a recording sent as its bytes, called `name`, sung through the song (`vocals_audio`): what the
    /// studio sends of a file chosen on its computer, as `sample_bytes` sends one to sample
    pub fn vocals_bytes(self: &Arc<Self>, bytes: Vec<u8>, name: &str) -> Reply {
        match self.decode(bytes, name) {
            Ok(x) => self.vocals_audio(&x, name, &take::Sources::default()),
            Err(e) => no(e, self.version()),
        }
    }

    /// The voice of recording `x`, called `name`, sung through the song (`remix::vocals_into`): the song's sections
    /// follow the recording's, its verses and choruses over the song's own, and its voice is kept with the song's takes
    /// (`sources`: what the recording credits, which the voice credits too).
    pub(super) fn vocals_audio(self: &Arc<Self>, x: &Stereo, name: &str, sources: &take::Sources) -> Reply {
        let v = self.version();
        let Some(bp) = self.blueprint() else {
            return no("no song yet: start one with new_song, then put a recording's voice through it", v);
        };
        let dir = take::dir(self.lock().folder.as_deref());
        if !config::write_allowed(&dir, self.roots.as_deref()) {
            return no(format!("{} is outside the folders this ludwie may write", dir.display()), v);
        }
        let g = match ludwie::genres::get(&bp.genre) {
            Ok(g) => g,
            Err(e) => return no(format!("{e:#}"), v),
        };
        let (stems, a) = self.listen_to(x, name);
        let sampled = super::pieces::sampled;
        let before = sampled(self.blueprint().as_ref());
        let src = ludwie::remix::Source { x, name, a: &a, stems: stems.as_deref() };
        let mut r = self.listening(&format!("singing the voice of {name} through the song"), |_| {
            self.edit_with(|bp| ludwie::remix::vocals_into(bp, &src, &g, &dir))
        });
        if r.ok && !sources.is_empty() {
            for file in sampled(self.blueprint().as_ref()).difference(&before) {
                if let Err(e) = take::keep_sources(Path::new(file), sources) {
                    r.message.push_str(&format!("\ncannot keep what {file} credits: {e:#}"));
                }
            }
        }
        r
    }

    /// a recording's bytes decoded (`listen::decode`)
    fn decode(&self, bytes: Vec<u8>, name: &str) -> Result<Stereo, String> {
        ludwie_session::listen::decode(bytes, name)
    }

    /// the recording at `path` added as a take, cut to the span of it chosen by hand when one was; the song keeps a copy
    /// of it
    pub(super) fn add_take_file(self: &Arc<Self>, path: &Path, t: &TakeSent) -> Reply {
        if let Err(e) = self.readable(path) {
            return no(e, self.version());
        }
        // a recording downloaded from a library credits it (the `.json` beside it)
        let x = audio::load_once(path).map_err(|e| format!("cannot read {}: {e:#}", path.display()));
        match x.and_then(|x| cut_to(x, t.span)) {
            Ok(x) => self.add_take(x, t.from, t.name, t.role, &take::credited(path)),
            Err(e) => no(e, self.version()),
        }
    }

    /// a scratch on a bar or a few of one of the song's tracks, or of the whole mix, kept as a take that plays from
    /// section `from`
    pub(super) fn add_scratch(
        self: &Arc<Self>,
        from: &str,
        s: &scratch::Take,
        name: Option<&str>,
        role: Option<&str>,
    ) -> Reply {
        let Some(bp) = self.blueprint() else {
            return no("no song yet: start one with new_song, then scratch one of its tracks", self.version());
        };
        match scratch::take(&bp, s, self.library().as_deref(), take::credited) {
            Ok((x, sources)) => {
                let name = name.map_or_else(|| scratch::name(&bp), str::to_string);
                self.add_take(x, from, Some(&name), role, &sources)
            }
            Err(e) => no(e, self.version()),
        }
    }

    /// a take, and what it was cut from, kept beside it for the credits of the song
    fn add_take(
        self: &Arc<Self>,
        x: Stereo,
        from: &str,
        name: Option<&str>,
        role: Option<&str>,
        sources: &take::Sources,
    ) -> Reply {
        let v = self.version();
        if self.blueprint().is_none() {
            return no("no song yet: start one with new_song, then add the take", v);
        }
        let secs = x.len() as f64 / config::SRF;
        if secs > model::MAX_SECONDS {
            return no(format!("the take is {:.0} s long, longer than a song may be", secs), v);
        }
        let dir = take::dir(self.lock().folder.as_deref());
        if !config::write_allowed(&dir, self.roots.as_deref()) {
            return no(format!("{} is outside the folders this ludwie may write", dir.display()), v);
        }
        let file = match take::store(&x, &dir) {
            Ok(f) => f,
            Err(e) => return no(format!("cannot keep the take: {e:#}"), v),
        };
        if let Err(e) = take::keep_sources(&file, sources) {
            return no(format!("cannot keep what the take was cut from: {e:#}"), v);
        }
        self.edit_with(|bp| take::add(bp, &file, secs, from, name, role))
    }
}
