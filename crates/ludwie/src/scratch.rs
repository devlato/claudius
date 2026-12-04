//! Scratching: a record moved back and forth under the needle, its sound let through by a crossfader. The record is a
//! bar or a few of one of the song's own tracks, or of the whole mix (`record`), or of a sample from the library
//! (`sample_record`); the moves are played on a turntable (a phone's, a MIDI controller's jog wheel), and the scratch is
//! the record read along them (`render`), kept as a take.

use std::path::Path;

use crate::audio::Stereo;
use crate::config::SRF;
use crate::library::Library;
use crate::model::Blueprint;
use crate::take::Sources;
use crate::{compose, render};

/// the longest a scratch is, in seconds
pub const MAX_SECS: f64 = 120.0;

/// the most bars a record is
pub const MAX_BARS: u32 = 8;

/// the track a record of the whole mix is cut from
pub const MIX: &str = "*";

/// what the track a record of a sample from the library goes by starts with (`Sample::track`)
pub const LIBRARY: &str = "lib:";

/// the longest a record of a sample with no tempo (a vocal chop) is, in seconds
const SAMPLE_SECS: f64 = 30.0;

/// A sample of the library a turntable can put on as a record: a phrase, a vocal chop or a break gathered for the
/// song's genre, or a loop of the genre's (Apple Loops, your own folders).
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// what the turntable calls it: the recording's title, or what it is
    pub label: String,
    /// which of the turntable's records it goes with: `sample`, `voice` or `beat` (`ludwie_api::records`)
    pub kind: &'static str,
    pub path: String,
    /// its tempo (none for a vocal chop, which has none), and how many beats it is
    pub bpm: Option<f64>,
    pub beats: f64,
}

impl Sample {
    /// the track a record of it goes by: `LIBRARY` and its file's name, hashed
    pub fn track(&self) -> String {
        format!("{LIBRARY}{:016x}", crate::rng::hash_str(&self.path))
    }

    /// how many bars a record of it is: its own, 1 to `MAX_BARS`
    pub fn bars(&self) -> u32 {
        ((self.beats / 4.0).round() as u32).clamp(1, MAX_BARS)
    }
}

/// The library's samples a turntable can put on for a song of `genre` at `bpm`: those gathered for the genre (its
/// phrases, vocal chops and breaks, then those gathered for words asked), then the loops of the genre's kinds, each
/// kind nearest the song's tempo first; at most `n`, each called by its recording's title as `credited` gives it.
pub fn samples(lib: &Library, genre: &str, bpm: f64, n: usize, credited: impl Fn(&Path) -> Sources) -> Vec<Sample> {
    let mut all = candidates(lib, genre, bpm);
    all.truncate(n);
    for s in &mut all {
        if let Some(f) = credited(Path::new(&s.path)).recordings.first() {
            s.label = f.title.clone();
        }
    }
    all
}

/// the sample of the library `track` names (`Sample::track`), of those a song of `genre` at `bpm` can put on
pub fn sample(lib: &Library, genre: &str, bpm: f64, track: &str) -> Option<Sample> {
    candidates(lib, genre, bpm).into_iter().find(|s| s.track() == track)
}

fn candidates(lib: &Library, genre: &str, bpm: f64) -> Vec<Sample> {
    use crate::library::prepared::Role;
    let lead = genre.split('+').next().unwrap_or(genre);
    let far = |s: &Sample| matched_speed(bpm, s.bpm).ln().abs();
    let mut gathered: Vec<(u8, Sample)> = lib
        .gathered()
        .into_iter()
        .filter(|p| p.fits(lead, None) || p.asked.is_some())
        .filter_map(|p| {
            let (rank, kind, noun, bpm) = match p.role {
                Role::Phrase => (0, "sample", "a phrase", Some(p.bpm)),
                Role::Vocal => (1, "voice", "a vocal chop", None),
                Role::Break => (2, "beat", "a break", Some(p.bpm)),
                Role::Texture | Role::Bass => return None,
            };
            // what was gathered for words asked comes after the genre's own
            let rank = rank + if p.asked.is_some() { 3 } else { 0 };
            Some((
                rank,
                Sample { label: noun.into(), kind, path: p.path, bpm: bpm.filter(|b| *b > 0.0), beats: p.beats },
            ))
        })
        .collect();
    gathered.sort_by(|a, b| a.0.cmp(&b.0).then(far(&a.1).total_cmp(&far(&b.1))));
    let genres = crate::library::apple_genres(genre);
    let mut loops: Vec<Sample> = lib
        .loops
        .iter()
        .filter(|l| genres.contains(&l.genre.as_str()))
        .map(|l| {
            let what = l.instrument.to_lowercase();
            let kind = if what.contains("drum") || what.contains("beat") || what.contains("percussion") {
                "beat"
            } else if what.contains("vocal") || what.contains("voice") {
                "voice"
            } else {
                "sample"
            };
            let bpm = Some(l.tempo).filter(|t| *t > 0.0);
            Sample { label: l.name.clone(), kind, path: l.path.clone(), bpm, beats: l.beats }
        })
        .collect();
    loops.sort_by(|a, b| far(a).total_cmp(&far(b)));
    gathered.into_iter().map(|(_, s)| s).chain(loops).collect()
}

/// The speed a record of a sample at `bpm` turns at to play in time with a song at `song`, as a DJ sets the pitch: the
/// ratio of the tempos, by octaves into 1/√2 to √2, the least change of pitch (a loop at half the song's tempo plays in
/// time as half time). 1 for a sample with no tempo.
pub fn matched_speed(song: f64, bpm: Option<f64>) -> f64 {
    let Some(bpm) = bpm.filter(|b| *b > 0.0 && song > 0.0) else { return 1.0 };
    let mut r = song / bpm;
    while r > std::f64::consts::SQRT_2 {
        r /= 2.0;
    }
    while r < std::f64::consts::FRAC_1_SQRT_2 {
        r *= 2.0;
    }
    r
}

/// A record of sample `s`: its first `bars` bars at its tempo (all of it, up to half a minute, for a vocal chop),
/// mastered as loud as the song's own records are (`render::finalize`).
pub fn sample_record(bp: &Blueprint, s: &Sample, bars: u32) -> Result<Stereo, String> {
    if !(1..=MAX_BARS).contains(&bars) {
        return Err(format!("a record is 1 to {MAX_BARS} bars, not {bars}"));
    }
    let x = crate::audio::load(Path::new(&s.path)).map_err(|e| format!("cannot read {}: {e:#}", s.label))?;
    let secs = s.bpm.map_or(SAMPLE_SECS, |b| f64::from(bars) * 240.0 / b);
    let n = ((secs * SRF) as usize).min(x.len());
    let mut r = Stereo { l: x.l[..n].to_vec(), r: x.r[..n].to_vec() };
    if r.l.iter().chain(&r.r).all(|v| v.abs() < 1e-4) {
        return Err(format!("{} is silent", s.label));
    }
    render::finalize(&mut r, bp.mix.master.lufs, bp.mix.master.ceiling_db);
    Ok(r)
}

/// Where the record was under the needle `t` seconds into the scratch, `at` seconds into the record, how far the
/// crossfader let it through (0 shut, 1 open), and how hard a finger pressed on the record (`press`, 0 when none was on
/// it, as when it ran on by itself, to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub t: f64,
    pub at: f64,
    pub fader: f32,
    pub press: f32,
}

/// A scratch on one of the song's tracks, or on the whole mix (`MIX`): the record, `bars` bars of track `track` from
/// bar `bar` (0 the first), and the moves made on it. With a `recording` (a WAV file's bytes), the record is that,
/// recorded off a microphone, instead.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub track: String,
    pub bar: u32,
    pub bars: u32,
    pub moves: Vec<Move>,
    pub recording: Option<Vec<u8>>,
}

/// the longest a record recorded off a microphone is, in seconds
pub const MAX_RECORDING: f64 = 10.0;

/// A record recorded off a microphone, from the WAV file a phone sent: at most `MAX_RECORDING` seconds, its peak at
/// the song's ceiling, where the phone puts it too. Its header is read first, so that a file whose rate or length is
/// out of bounds is refused before it is decoded and resampled to 48 kHz.
pub fn recorded(bp: &Blueprint, wav: &[u8]) -> Result<Stereo, String> {
    let (rate, secs) = wav_length(wav).ok_or("the recording is no WAV file ludwie reads")?;
    if !(8_000..=192_000).contains(&rate) {
        return Err(format!("a recording is at 8 to 192 kHz, not {rate} Hz"));
    }
    if secs > MAX_RECORDING + 0.05 {
        return Err(format!("a recording is {MAX_RECORDING:.0} s at most, not {secs:.1} s"));
    }
    let mut x =
        crate::audio::load_bytes(wav.to_vec(), "wav").map_err(|e| format!("cannot read the recording: {e:#}"))?;
    let peak = x.l.iter().chain(&x.r).fold(0.0f32, |m, v| m.max(v.abs()));
    if peak < 1e-3 {
        return Err("the recording is silent".into());
    }
    let gain = 10f32.powf(bp.mix.master.ceiling_db / 20.0) / peak;
    for v in x.l.iter_mut().chain(x.r.iter_mut()) {
        *v *= gain;
    }
    Ok(x)
}

/// the rate a WAV file's header says it is at, and how many seconds its data holds (none: no WAV header)
fn wav_length(wav: &[u8]) -> Option<(u32, f64)> {
    if wav.len() < 12 || &wav[..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return None;
    }
    let u16_at = |i: usize| Some(u16::from_le_bytes(wav.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |i: usize| Some(u32::from_le_bytes(wav.get(i..i + 4)?.try_into().ok()?));
    let (mut at, mut format, mut data) = (12usize, None, None);
    while at + 8 <= wav.len() {
        let size = u32_at(at + 4)? as usize;
        let body = at + 8;
        match &wav[at..at + 4] {
            b"fmt " => format = Some((u16_at(body + 2)?, u32_at(body + 4)?, u16_at(body + 14)?)),
            b"data" => data = Some(size.min(wav.len() - body)),
            _ => {}
        }
        // chunks start on even bytes
        at = body.checked_add(size)?.checked_add(size % 2)?;
    }
    let ((channels, rate, bits), data) = (format?, data?);
    let frame = usize::from(channels) * usize::from(bits).div_ceil(8);
    (frame > 0 && rate > 0).then(|| (rate, data as f64 / frame as f64 / f64::from(rate)))
}

/// What scratch `t` sounds like, and what its record was cut from, each file's credits as `credited` says
/// (`take::credited`): a record of the song's (`record`), of a sample of `lib` (`sample_record`), or one recorded off a
/// microphone (`recorded`), which is the person's own and credits nothing.
pub fn take(
    bp: &Blueprint,
    t: &Take,
    lib: Option<&Library>,
    credited: impl Fn(&Path) -> Sources,
) -> Result<(Stereo, Sources), String> {
    if let Some(wav) = &t.recording {
        return Ok((render(&recorded(bp, wav)?, &t.moves)?, Sources::default()));
    }
    if t.track.starts_with(LIBRARY) {
        let s = lib
            .and_then(|l| sample(l, &bp.genre, bp.bpm, &t.track))
            .ok_or_else(|| format!("the library has no sample '{}' for a {} song", t.track, bp.genre))?;
        let record = sample_record(bp, &s, t.bars)?;
        return Ok((render(&record, &t.moves)?, credited(Path::new(&s.path))));
    }
    let record = record(bp, &t.track, t.bar, t.bars)?;
    Ok((render(&record, &t.moves)?, sources(bp, &t.track, t.bar, t.bars, credited)?))
}

/// the name of the song's next scratch: scratch1, scratch2, ...
pub fn name(bp: &Blueprint) -> String {
    let taken = bp.layer_names();
    (1..).map(|k| format!("scratch{k}")).find(|n| !taken.contains(n)).unwrap_or_default()
}

/// Track `track` of the song alone (or every track, for `MIX`) over `bars` bars from bar `bar` (0 the first), as the
/// record a scratch moves; a track muted, or left out while others are soloed, is heard all the same.
pub fn record(bp: &Blueprint, track: &str, bar: u32, bars: u32) -> Result<Stereo, String> {
    let slice = cut(bp, track, bar, bars)?;
    let r = render::render(&slice, &render::Options { stems: false, tail_secs: 0.0 }).map_err(|e| format!("{e:#}"))?;
    if r.master.l.iter().chain(&r.master.r).all(|s| s.abs() < 1e-4) {
        return Err(format!("{track} is silent in bars {} to {}: cut the record where it plays", bar + 1, bar + bars));
    }
    Ok(r.master)
}

/// What a record of `track` (or of the whole mix) over `bars` bars from `bar` was cut from, each file's as `credited`
/// says (`take::credited`): what a take of a scratch on it credits.
pub fn sources(
    bp: &Blueprint,
    track: &str,
    bar: u32,
    bars: u32,
    credited: impl Fn(&std::path::Path) -> crate::take::Sources,
) -> Result<crate::take::Sources, String> {
    Ok(crate::song::sources(&cut(bp, track, bar, bars)?, credited))
}

/// the song arranged with every track heard, then `track` alone (or every track, for `MIX`) over the bars of the record
fn cut(bp: &Blueprint, track: &str, bar: u32, bars: u32) -> Result<crate::model::Project, String> {
    let mut p = compose::arrange(&crate::pads::heard(bp));
    if track != MIX && !p.tracks.iter().any(|t| t.name == track) {
        let names: Vec<&str> = p.tracks.iter().map(|t| t.name.as_str()).collect();
        return Err(format!("no track '{track}' to scratch (tracks: {})", names.join(" ")));
    }
    if !(1..=MAX_BARS).contains(&bars) {
        return Err(format!("a record is 1 to {MAX_BARS} bars, not {bars}"));
    }
    if bar + bars > p.bars {
        return Err(format!("the song has {} bars (counted from 0), so {bars} from bar {bar} go past its end", p.bars));
    }
    if track != MIX {
        p.tracks.retain(|t| t.name == track);
    }
    Ok(p.slice(bar, bar + bars))
}

/// The record read along `moves` (in time order) through the crossfader: what the scratch sounds like. Past its end the
/// record goes round to its start (a record cut from the song is whole bars, so its end leads into its start); before
/// its start the needle is in its lead-in groove, which is silent, so a record pulled back past its first sound plays
/// nothing there, as a vinyl record does, rather than a blip of its end; held still, it is silent.
pub fn render(record: &Stereo, moves: &[Move]) -> Result<Stereo, String> {
    render_with(record, moves, true)
}

/// `render`, with the turntable's physics (`physics`: the needle's output following its speed, the playback
/// equalizer, the hand's judder and scrape, the needle mistracking) or without them, the record read as samples are
/// (as ludwie read it before 24 November)
pub fn render_with(record: &Stereo, moves: &[Move], physics: bool) -> Result<Stereo, String> {
    let mut x = read(record, moves, physics)?;
    // a still record holds a sample, which is no sound: a high-pass at about 10 Hz takes it out
    let pole = 1.0 - (2.0 * std::f64::consts::PI * 10.0 / SRF) as f32;
    for side in [&mut x.l, &mut x.r] {
        let (mut was, mut out) = (0.0, 0.0);
        for s in side.iter_mut() {
            out = *s - was + pole * out;
            was = *s;
            *s = out;
        }
    }
    let n = x.len();
    x.fade(64.min(n), 256.min(n));
    Ok(x)
}

/// the crossfader's travel over which it opens, as a scratch DJ's does: a hair of it lets the whole record through
pub const CUT_IN: f32 = 0.08;

/// how much of the record a crossfader set to `f` (0 shut, 1 at the other end) lets through: all of it once it is past
/// `CUT_IN`, on a smooth curve up to there
pub fn opening(f: f32) -> f32 {
    let x = (f / CUT_IN).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// how long the record's first sound takes to come in out of the lead-in groove's silence, in seconds: a record cut
/// on a bar line can start on a sample far from nothing, which the needle crossing into it would click on
pub const LEAD_IN: f64 = 0.002;

/// The record at the bandwidths a needle reads it at: the whole of it, and low-passed under a quarter, an eighth and a
/// sixteenth of the rate (at 9.6, 4.8 and 2.4 kHz), so that a record moved at two, four or eight times its speed does
/// not alias, its highs carried past half the rate and folded back as a scratch's whistle. Its first `LEAD_IN` comes
/// in out of silence.
fn levels(record: &Stereo, physics: bool) -> Vec<Stereo> {
    let mut first = record.clone();
    if physics {
        engrave(&mut first);
    }
    let fade = ((LEAD_IN * SRF) as usize).min(first.len());
    for i in 0..fade {
        let g = i as f32 / fade as f32;
        first.l[i] *= g;
        first.r[i] *= g;
    }
    let mut out = vec![first];
    // the record as cut carries its treble some 30 dB up, which a gentler slope would let fold back
    let order = if physics { 8 } else { 4 };
    for k in 2..=4 {
        let mut x = out[out.len() - 1].clone();
        for side in [&mut x.l, &mut x.r] {
            crate::dsp::filter::butter(side, false, 0.8 * SRF / 2f64.powi(k), SRF, order);
        }
        out.push(x);
    }
    out
}

/// The RIAA curve records are cut and played back with: its time constants (3180, 318 and 75 µs), and the 3.18 µs one
/// a cutting lathe adds, which keeps the cut's treble boost finite.
const RIAA: [f64; 4] = [3180e-6, 318e-6, 75e-6, 3.18e-6];

/// a second-order filter, as a record's equalizer is (transposed direct form II)
#[derive(Clone, Copy, Debug)]
struct Iir2 {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Iir2 {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// The RIAA playback equalizer at the audio's rate, or with `cutting` the equalizer a record is cut with, its inverse:
/// the analog curves through the bilinear transform. A record cut with one and played through the other at its own
/// speed comes back as it was.
fn riaa(cutting: bool) -> Iir2 {
    let k = 2.0 * SRF;
    let [t1, t2, t3, t4] = RIAA;
    let term = |t: f64| (1.0 + k * t, 1.0 - k * t);
    let ((n0, n1), (m0, m1), (d0, d1), (e0, e1)) = (term(t2), term(t4), term(t1), term(t3));
    let mut num = [n0 * m0, n0 * m1 + n1 * m0, n1 * m1];
    let mut den = [d0 * e0, d0 * e1 + d1 * e0, d1 * e1];
    if cutting {
        std::mem::swap(&mut num, &mut den);
    }
    Iir2 { b: num.map(|c| c / den[0]), a: [den[1] / den[0], den[2] / den[0]], z: [0.0; 2] }
}

/// `record` as its groove holds it, engraved through the cutting equalizer, which playback undoes. A record goes round,
/// so the equalizer first hears its last tenth of a second, as the needle would come round to its start.
fn engrave(record: &mut Stereo) {
    let n = record.len();
    let warm = n.min((0.1 * SRF) as usize);
    for side in [&mut record.l, &mut record.r] {
        let mut eq = riaa(true);
        for v in &side[n - warm..] {
            eq.run(f64::from(*v));
        }
        side.iter_mut().for_each(|v| *v = eq.run(f64::from(*v)) as f32);
    }
}

/// How fast a record runs under the needle before the needle starts to mistrack, in times its own speed: past it, the
/// stylus skates over the groove's walls, its output squashed more the faster it goes, up to `MISTRACK_FULL`.
const MISTRACK_FROM: f64 = 1.5;
const MISTRACK_FULL: f64 = 4.5;

/// a needle's output `y` as it mistracks at `speed` times the record's own: as it is up to `MISTRACK_FROM`, then more and
/// more squashed (a soft clip)
fn mistrack(y: f64, speed: f64) -> f64 {
    let e = ((speed.abs() - MISTRACK_FROM) / (MISTRACK_FULL - MISTRACK_FROM)).clamp(0.0, 1.0);
    if e == 0.0 { y } else { y + e * ((1.5 * y).tanh() / 1.5 - y) }
}

/// The deepest judder of a record dragged slowly under a firm finger, in seconds of the record: the finger sticks and
/// slips, so the record goes in jerks a few dozen times a second rather than smoothly. None once it moves at
/// `JUDDER_UNDER` of its speed or faster.
const JUDDER: f64 = 0.0006;
const JUDDER_UNDER: f64 = 0.6;
/// how loud the needle scrapes in the groove under a full press, at the record's own speed
const SCRAPE: f64 = 0.05;

/// What a hand on the record adds to what the needle reads (devlato, 24 November: "the needle vibrating too much + the
/// sound of needle physically scratching/damaging the surface of the vinyl due to applied pressure"): the judder of a
/// record dragged slowly under a pressing finger, and the scrape of the needle forced along the groove, louder the
/// harder the press and the faster the record moves.
struct Hand {
    seed: u64,
    /// the judder: white noise through two one-pole low-passes at about 35 Hz, and where it was a sample ago
    j: [f64; 2],
    was: f64,
    /// the scrape: white noise through a band-pass round 2.8 kHz
    band: crate::dsp::filter::Biquad,
}

impl Hand {
    fn new() -> Hand {
        let band = crate::dsp::filter::Biquad::new(crate::dsp::filter::BiquadKind::Bandpass, 2800.0, SRF, 0.7, 0.0);
        Hand { seed: 0x9E37_79B9_7F4A_7C15, j: [0.0; 2], was: 0.0, band }
    }

    /// white noise, -1 to 1
    fn noise(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    /// how far the judder moves the record from where the hand takes it, in seconds of it, and how fast it moves it
    /// then (seconds of the record a second), under a finger pressing `press` on a record moving at `speed`
    fn judder(&mut self, press: f32, speed: f64) -> (f64, f64) {
        let g = 1.0 - (-2.0 * std::f64::consts::PI * 35.0 / SRF).exp();
        let n = self.noise();
        self.j[0] += (n - self.j[0]) * g;
        self.j[1] += (self.j[0] - self.j[1]) * g;
        // two such low-passes leave white noise of variance v with v g / 4 of it (uniform noise: v = 1/3), brought back
        // to a deviation of 1
        let unit = 1.0 / (g / 12.0).sqrt();
        let depth = JUDDER * f64::from(press) * (1.0 - speed.abs() / JUDDER_UNDER).max(0.0);
        let off = depth * unit * self.j[1];
        let moved = (off - self.was) * SRF;
        self.was = off;
        (off, moved)
    }

    /// the needle's scrape in the groove under a finger pressing `press` on a record moving at `speed`
    fn scrape(&mut self, press: f32, speed: f64) -> f64 {
        let n = self.noise() as f32;
        let level = SCRAPE * f64::from(press).powf(1.3) * speed.abs().min(4.0).powf(0.7);
        level * f64::from(self.band.tick(n))
    }
}

/// Where the record is at `t`, in seconds of it, and how fast it moves (seconds of it a second), between moves `k` and
/// `k + 1`: along a curve through the moves that keeps its speed as a hand changes it (Catmull-Rom's), rather than in
/// straight lines whose speed jumps at each move.
fn place(moves: &[Move], k: usize, t: f64) -> (f64, f64) {
    let (a, b) = (moves[k], moves[k + 1]);
    let dt = b.t - a.t;
    if dt <= 0.0 {
        return (b.at, 0.0);
    }
    let slope = |p: Move, q: Move| if q.t > p.t { (q.at - p.at) / (q.t - p.t) } else { (b.at - a.at) / dt };
    let m0 = if k > 0 { slope(moves[k - 1], b) } else { (b.at - a.at) / dt };
    let m1 = moves.get(k + 2).map_or((b.at - a.at) / dt, |&c| slope(a, c));
    let w = ((t - a.t) / dt).clamp(0.0, 1.0);
    let (w2, w3) = (w * w, w * w * w);
    let at = (2.0 * w3 - 3.0 * w2 + 1.0) * a.at
        + (w3 - 2.0 * w2 + w) * dt * m0
        + (3.0 * w2 - 2.0 * w3) * b.at
        + (w3 - w2) * dt * m1;
    let speed = ((6.0 * w2 - 6.0 * w) * a.at
        + (3.0 * w2 - 4.0 * w + 1.0) * dt * m0
        + (6.0 * w - 6.0 * w2) * b.at
        + (3.0 * w2 - 2.0 * w) * dt * m1)
        / dt;
    (at, speed)
}

/// the record under the needle at `pos` seconds of it, read at `speed` times its own speed: from the bandwidth that
/// leaves it unaliased (`levels`), between the two nearest; nothing before its start, in the lead-in groove
fn needle(levels: &[Stereo], pos: f64, speed: f64) -> (f32, f32) {
    if pos < 0.0 {
        return (0.0, 0.0);
    }
    let len = levels[0].len();
    let at = (pos * SRF).rem_euclid(len as f64);
    let (j, f) = ((at as usize).min(len - 1), (at - at.floor()) as f32);
    let k = (j + 1) % len;
    let level = speed.max(1.0).log2().min((levels.len() - 1) as f64);
    let (lo, mix) = (level.floor() as usize, (level - level.floor()) as f32);
    let hi = (lo + 1).min(levels.len() - 1);
    let read = |x: &Stereo| (x.l[j] + (x.l[k] - x.l[j]) * f, x.r[j] + (x.r[k] - x.r[j]) * f);
    let (a, b) = (read(&levels[lo]), read(&levels[hi]));
    (a.0 + (b.0 - a.0) * mix, a.1 + (b.1 - a.1) * mix)
}

/// The record read along `moves` through the crossfader, as it is under the needle. With `physics`, as a turntable
/// reads it: the needle's cartridge sends as much as the needle moves, so the groove (the record as cut) is read at the
/// record's speed times that speed, then through the playback equalizer; at its own speed the record comes back as it
/// was, slower it is quieter in its middle and duller, and still it is silent; a pressing finger judders it and scrapes
/// the groove, and a record run fast mistracks.
fn read(record: &Stereo, moves: &[Move], physics: bool) -> Result<Stereo, String> {
    if moves.len() < 2 {
        return Err("a scratch needs the record to move: two moves at least".into());
    }
    let fine = |m: &Move| {
        m.t.is_finite() && m.at.is_finite() && (0.0..=1.0).contains(&m.fader) && (0.0..=1.0).contains(&m.press)
    };
    if let Some(m) = moves.iter().find(|m| !fine(m)) {
        return Err(format!(
            "a move has a time, a place on the record, and a fader and a press from 0 to 1, not {m:?}"
        ));
    }
    if moves.windows(2).any(|w| w[1].t < w[0].t) || moves[0].t < 0.0 {
        return Err("the moves go in time order, from 0 s on".into());
    }
    let end = moves[moves.len() - 1].t;
    if end > MAX_SECS {
        return Err(format!("the scratch is {end:.0} s long, and one is {MAX_SECS:.0} s at most"));
    }
    if record.is_empty() {
        return Err("the record is silent: it has no sound to scratch".into());
    }
    let levels = levels(record, physics);
    let n = (end * SRF).round() as usize;
    let mut out = Stereo::zeros(n);
    // the fader moves in about 2 ms, as a crossfader's does, so cutting the sound does not click
    let slew = 1.0 - (-1.0 / (0.002 * SRF)).exp() as f32;
    let mut fader = opening(moves[0].fader);
    let mut k = 0;
    let (mut eq, mut hand) = ([riaa(false), riaa(false)], Hand::new());
    for i in 0..n {
        let t = i as f64 / SRF;
        while k + 2 < moves.len() && moves[k + 1].t <= t {
            k += 1;
        }
        let (a, b) = (moves[k], moves[k + 1]);
        let w = if b.t > a.t { ((t - a.t) / (b.t - a.t)).clamp(0.0, 1.0) } else { 1.0 };
        fader += (opening(a.fader + (b.fader - a.fader) * w as f32) - fader) * slew;
        let (pos, speed) = place(moves, k, t);
        if !physics {
            let (l, r) = needle(&levels, pos, speed.abs());
            out.l[i] = l * fader;
            out.r[i] = r * fader;
            continue;
        }
        let press = a.press + (b.press - a.press) * w as f32;
        let (off, moved) = hand.judder(press, speed);
        let v = (speed + moved).abs();
        let (l, r) = needle(&levels, pos + off, v);
        let (l, r) = (eq[0].run(f64::from(l) * v), eq[1].run(f64::from(r) * v));
        let scrape = hand.scrape(press, speed);
        out.l[i] = (mistrack(l, v) + scrape) as f32 * fader;
        out.r[i] = (mistrack(r, v) + scrape) as f32 * fader;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(secs: f64) -> Stereo {
        let n = (secs * SRF) as usize;
        let mut x = Stereo::zeros(n);
        for i in 0..n {
            x.l[i] = i as f32 / n as f32;
            x.r[i] = -x.l[i];
        }
        x
    }

    fn at(x: &Stereo, secs: f64) -> f32 {
        x.l[(secs * SRF) as usize]
    }

    #[test]
    fn a_record_moved_at_its_speed_plays_as_it_is() {
        let rec = ramp(2.0);
        let moves =
            [Move { t: 0.0, at: 0.0, fader: 1.0, press: 0.0 }, Move { t: 2.0, at: 2.0, fader: 1.0, press: 0.0 }];
        let out = read(&rec, &moves, true).unwrap();
        assert_eq!(out.len(), rec.len());
        for s in [0.25, 0.5, 1.0, 1.5] {
            assert!((at(&out, s) - at(&rec, s)).abs() < 1e-3, "{s} s: {} vs {}", at(&out, s), at(&rec, s));
        }
        assert!((out.r[22_050] + out.l[22_050]).abs() < 1e-6, "both sides are read");
    }

    #[test]
    fn a_record_pulled_back_slows_through_the_turn_and_plays_backwards() {
        let rec = ramp(2.0);
        // forward over a second, then back over half a second
        let moves = [(0.0, 0.0), (1.0, 1.0), (1.5, 0.0)].map(|(t, at)| Move { t, at, fader: 1.0, press: 0.0 });
        let out = read(&rec, &moves, true).unwrap();
        assert!(at(&out, 1.1) > at(&out, 1.4), "it goes backwards");
        assert!((at(&out, 1.499) - at(&rec, 0.0)).abs() < 0.01, "to where the hand took it");
        // a hand turning a record back slows it to a stop first: its speed takes no step at the turn
        let speed = |t: f64| place(&moves, usize::from(t >= 1.0), t).1;
        assert!(speed(0.999).abs() < 0.05 && speed(1.001).abs() < 0.05, "{} {}", speed(0.999), speed(1.001));
    }

    #[test]
    fn a_record_moved_fast_whistles_no_highs_folded_back() {
        // a 10 kHz tone moved at four times its speed would sound at 40 kHz, past half the rate, folded back to 8 kHz:
        // the needle reads it from the record low-passed at 4.8 kHz, where it is not
        let n = SRF as usize;
        let mut rec = Stereo::zeros(n);
        for i in 0..n {
            let v = (0.5 * (i as f64 * 10_000.0 * std::f64::consts::TAU / SRF).sin()) as f32;
            (rec.l[i], rec.r[i]) = (v, v);
        }
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let fast = [Move { t: 0.0, at: 0.0, fader: 1.0, press: 0.0 }, Move { t: 0.2, at: 0.8, fader: 1.0, press: 0.0 }];
        let out = read(&rec, &fast, true).unwrap();
        assert!(rms(&out.l[960..8640]) < 0.02, "{}", rms(&out.l[960..8640]));
        let plain =
            [Move { t: 0.0, at: 0.0, fader: 1.0, press: 0.0 }, Move { t: 0.5, at: 0.5, fader: 1.0, press: 0.0 }];
        assert!(rms(&read(&rec, &plain, true).unwrap().l[960..]) > 0.3, "at its own speed it plays");
    }

    #[test]
    fn a_take_of_moves_a_few_milliseconds_apart_plays_the_scratch_as_it_was_played() {
        // a baby scratch: the record pushed forward and pulled back eight times a second over a tenth of a second of it
        let n = (2.0 * SRF) as usize;
        let mut rec = Stereo::zeros(n);
        for i in 0..n {
            let t = i as f64 / SRF;
            let v = (0.4 * (t * 180.0 * std::f64::consts::TAU).sin() + 0.2 * (t * 530.0 * std::f64::consts::TAU).sin())
                as f32;
            (rec.l[i], rec.r[i]) = (v, v);
        }
        let path = |t: f64| 0.5 + 0.08 * (t * 8.0 * std::f64::consts::TAU).sin();
        let secs = 1.0;
        let moves = |every: usize| -> Vec<Move> {
            let k = (secs * SRF) as usize / every;
            (0..=k).map(|j| (j * every) as f64 / SRF).map(|t| Move { t, at: path(t), fader: 1.0, press: 0.0 }).collect()
        };
        // the record under the needle along the path itself: a move at every sample
        let truth: Vec<f32> = read(&rec, &moves(1), true).unwrap().l;
        let snr = |every: usize| {
            let out = read(&rec, &moves(every), true).unwrap();
            let (a, b) = (2400, truth.len() - 2400);
            let signal: f64 = truth[a..b].iter().map(|v| (*v as f64).powi(2)).sum();
            let noise: f64 = truth[a..b].iter().zip(&out.l[a..b]).map(|(t, o)| (*t as f64 - *o as f64).powi(2)).sum();
            10.0 * (signal / noise.max(1e-12)).log10()
        };
        // a move each 128 samples, as the phone sends them, against one each audio block of 1024
        let (dense, blocks) = (snr(128), snr(1024));
        assert!(dense > 35.0, "a move every 2.7 ms plays it as played: {dense:.1} dB");
        assert!(dense > blocks + 15.0, "far nearer than a move every 21 ms: {dense:.1} against {blocks:.1} dB");
    }

    /// a tone of `hz` at amplitude 0.5, `secs` long
    fn tone(hz: f64, secs: f64) -> Stereo {
        let n = (secs * SRF) as usize;
        let mut x = Stereo::zeros(n);
        for i in 0..n {
            let v = (0.5 * (i as f64 * hz * std::f64::consts::TAU / SRF).sin()) as f32;
            (x.l[i], x.r[i]) = (v, v);
        }
        x
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
    }

    /// the record read for `secs` at `speed` times its own, a finger pressing `press`
    fn run(rec: &Stereo, speed: f64, secs: f64, press: f32) -> Stereo {
        let moves =
            [Move { t: 0.0, at: 0.1, fader: 1.0, press }, Move { t: secs, at: 0.1 + speed * secs, fader: 1.0, press }];
        read(rec, &moves, true).unwrap()
    }

    #[test]
    fn a_record_cut_and_played_back_at_its_own_speed_comes_back_as_it_was() {
        let x = tone(1000.0, 0.5).l;
        let (mut cutting, mut playing) = (riaa(true), riaa(false));
        let back: Vec<f64> = x.iter().map(|v| playing.run(cutting.run(f64::from(*v)))).collect();
        let worst = x.iter().zip(&back).skip(4800).map(|(a, b)| (f64::from(*a) - b).abs()).fold(0.0, f64::max);
        assert!(worst < 1e-6, "{worst}");
        // the groove holds its treble up and its bass down, as a record is cut
        let groove = |hz: f64| {
            let mut eq = riaa(true);
            rms(&tone(hz, 0.5).l.iter().map(|v| eq.run(f64::from(*v)) as f32).collect::<Vec<_>>()[4800..])
        };
        // (the RIAA cutting curve: 13.7 dB up at 10 kHz, 16.9 dB down at 50 Hz, against 1 kHz)
        let (high, mid, low) = (groove(10_000.0), groove(1000.0), groove(50.0));
        assert!(high > 4.0 * mid && high < 6.0 * mid && low < 0.2 * mid && low > 0.1 * mid, "{high} {mid} {low}");
    }

    #[test]
    fn a_record_moved_slower_than_its_speed_is_quieter_and_nearly_still_it_is_nearly_silent() {
        // a velocity cartridge sends as much as its needle moves: half as fast, the middle of the record (here a 1 kHz
        // tone, heard at 500 Hz) comes out quieter; nearly still (1 kHz heard at 10 Hz), it is nearly silent
        let rec = tone(1000.0, 4.0);
        let level = |speed: f64| rms(&run(&rec, speed, 1.0, 0.0).l[9600..43_200]);
        let (own, half, still) = (level(1.0), level(0.5), level(0.01));
        let db = |x: f64| 20.0 * (x / own).log10();
        assert!((-7.0..=-1.0).contains(&db(half)), "half speed: {:.1} dB", db(half));
        assert!(db(still) < -15.0, "nearly still: {:.1} dB", db(still));
    }

    #[test]
    fn a_finger_pressing_on_a_moving_record_scrapes_the_groove_and_none_scrapes_without_one() {
        // a 300 Hz tone moved at one and a half times its speed (450 Hz): above 1.5 kHz there is only the scrape
        let rec = tone(300.0, 4.0);
        let highs = |press: f32| {
            let mut x = run(&rec, 1.5, 1.0, press).l;
            crate::dsp::filter::butter(&mut x, true, 1500.0, SRF, 8);
            rms(&x[9600..43_200])
        };
        let (none, firm) = (highs(0.0), highs(0.9));
        assert!(none < 1e-3, "no finger, no scrape: {none}");
        assert!(firm > 0.005 && firm > 10.0 * none, "a firm finger scrapes: {firm} against {none}");
    }

    #[test]
    fn a_record_dragged_slowly_under_a_firm_finger_judders_and_nothing_else_does() {
        let deviation = |press: f32, speed: f64| {
            let mut hand = Hand::new();
            let offs: Vec<f64> = (0..SRF as usize).map(|_| hand.judder(press, speed).0).collect();
            (offs.iter().map(|o| o * o).sum::<f64>() / offs.len() as f64).sqrt()
        };
        let slow = deviation(1.0, 0.1);
        let want = JUDDER * (1.0 - 0.1 / JUDDER_UNDER);
        assert!((0.6 * want..1.4 * want).contains(&slow), "{slow} against {want}");
        assert_eq!(deviation(0.0, 0.1), 0.0, "no finger, no judder");
        assert_eq!(deviation(1.0, 0.7), 0.0, "moving at its speed, none");
    }

    #[test]
    fn a_needle_mistracks_only_on_a_record_run_fast() {
        assert_eq!(mistrack(0.9, 1.0), 0.9);
        assert_eq!(mistrack(0.9, -1.4), 0.9);
        assert!(mistrack(0.9, 4.5) < 0.6 && mistrack(0.9, 3.0) < 0.9 && mistrack(0.9, 3.0) > mistrack(0.9, 4.5));
    }

    #[test]
    fn without_the_physics_a_record_is_read_as_samples_are() {
        // a record still held under the needle reads its sample there (the high-pass of `render` takes it out), at the
        // record's own level whatever the speed
        let rec = tone(1000.0, 4.0);
        let moves =
            [Move { t: 0.0, at: 0.1, fader: 1.0, press: 0.0 }, Move { t: 1.0, at: 0.6, fader: 1.0, press: 0.0 }];
        let plain = rms(&read(&rec, &moves, false).unwrap().l[9600..43_200]);
        assert!((plain - 0.5 / 2f64.sqrt()).abs() < 0.02, "{plain}");
    }

    #[test]
    fn a_crossfader_opens_within_a_hair_of_its_travel() {
        assert_eq!((opening(0.0), opening(CUT_IN), opening(0.5), opening(1.0)), (0.0, 1.0, 1.0, 1.0));
        assert!((opening(CUT_IN / 2.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_shut_fader_cuts_the_sound_without_a_click() {
        let mut rec = Stereo::zeros((2.0 * SRF) as usize);
        rec.l.iter_mut().chain(rec.r.iter_mut()).for_each(|s| *s = 0.5);
        let moves = [
            Move { t: 0.0, at: 0.0, fader: 1.0, press: 0.0 },
            Move { t: 0.5, at: 0.5, fader: 1.0, press: 0.0 },
            Move { t: 0.5, at: 0.5, fader: 0.0, press: 0.0 },
            Move { t: 1.0, at: 1.0, fader: 0.0, press: 0.0 },
        ];
        let out = read(&rec, &moves, true).unwrap();
        assert!((at(&out, 0.25) - 0.5).abs() < 1e-3);
        assert!(at(&out, 0.75).abs() < 1e-4, "shut: {}", at(&out, 0.75));
        let jump = out.l.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.05, "the cut is a short fade, not a step: {jump}");
    }

    #[test]
    fn the_record_goes_round_and_bad_moves_are_refused() {
        // where the needle reads, past the record's end and before its start, read as samples are (the physics' own
        // tests are below)
        let rec = ramp(1.0);
        let moves =
            [Move { t: 0.0, at: 0.75, fader: 1.0, press: 0.0 }, Move { t: 0.5, at: 1.25, fader: 1.0, press: 0.0 }];
        let out = read(&rec, &moves, false).unwrap();
        assert!((at(&out, 0.1) - at(&rec, 0.85)).abs() < 1e-3, "before its end");
        assert!((at(&out, 0.4) - at(&rec, 0.15)).abs() < 1e-3, "past its end, from its start");
        // pulled back past its start, the needle is in the lead-in groove: silent there, not the record's end
        let back =
            [Move { t: 0.0, at: 0.25, fader: 1.0, press: 0.0 }, Move { t: 0.5, at: -0.25, fader: 1.0, press: 0.0 }];
        let pulled = read(&rec, &back, false).unwrap();
        assert!((at(&pulled, 0.1) - at(&rec, 0.15)).abs() < 1e-3, "after its start, the record");
        assert!(at(&pulled, 0.4).abs() < 1e-6, "before its start, the lead-in's silence: {}", at(&pulled, 0.4));
        // through the turntable's physics too: the playback curve undoes the cut exactly only forwards, and leaves the
        // record pulled back a few milliseconds behind (its phase), as a record played backwards is
        let pulled = read(&rec, &back, true).unwrap();
        assert!((at(&pulled, 0.1) - at(&rec, 0.15)).abs() < 0.01, "pulled back, the record: {}", at(&pulled, 0.1));
        assert!(at(&pulled, 0.4).abs() < 1e-6, "and the lead-in's silence: {}", at(&pulled, 0.4));
        assert!(render(&rec, &moves[..1]).is_err());
        assert!(render(&Stereo::zeros(0), &moves).is_err());
        let back = [Move { t: 1.0, at: 0.0, fader: 1.0, press: 0.0 }, Move { t: 0.5, at: 0.5, fader: 1.0, press: 0.0 }];
        assert!(render(&rec, &back).is_err());
        let loud = [Move { t: 0.0, at: 0.0, fader: 2.0, press: 0.0 }, Move { t: 0.5, at: 0.5, fader: 1.0, press: 0.0 }];
        assert!(render(&rec, &loud).is_err());
    }

    #[test]
    fn a_record_held_still_is_silent_and_one_moving_sounds() {
        let n = (1.0 * SRF) as usize;
        let mut rec = Stereo::zeros(n);
        for i in 0..n {
            rec.l[i] = (i as f32 * 440.0 * std::f32::consts::TAU / SRF as f32).sin() * 0.5 + 0.3;
            rec.r[i] = rec.l[i];
        }
        let held = [Move { t: 0.0, at: 0.5, fader: 1.0, press: 0.0 }, Move { t: 1.0, at: 0.5, fader: 1.0, press: 0.0 }];
        let still = render(&rec, &held).unwrap();
        assert!(still.l[24_000..].iter().all(|s| s.abs() < 0.01), "held still, it is silent");
        let moving =
            [Move { t: 0.0, at: 0.0, fader: 1.0, press: 0.0 }, Move { t: 1.0, at: 1.0, fader: 1.0, press: 0.0 }];
        let played = render(&rec, &moving).unwrap();
        let peak = played.l[24_000..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak - 0.5).abs() < 0.05, "it plays the tone, without the offset: {peak}");
    }

    #[test]
    fn a_record_is_one_track_of_the_song() {
        let g = crate::genres::get("house").unwrap();
        let o = compose::Options { short: true, samples: 0.0, loops: false, ..Default::default() };
        let bp = compose::generate(&g, 3, &o, None);
        let lane = bp.drums[0].name.clone();
        let rec = record(&bp, &lane, 0, 1).unwrap();
        let bar = 4.0 * 60.0 / bp.bpm;
        assert!((rec.secs() - bar).abs() < 0.01, "{} s, a bar is {bar} s", rec.secs());
        assert!(rec.l.iter().any(|s| s.abs() > 0.01), "the lane sounds");
        assert!(record(&bp, "nothing", 0, 1).unwrap_err().contains("tracks:"));
        let mut quiet = bp.clone();
        quiet.drums[0].patterns.values_mut().for_each(Vec::clear);
        let silent = record(&quiet, &lane, 0, 1).unwrap_err();
        assert!(silent.contains("is silent in bars 1 to 1"), "not a silent record: {silent}");
        assert!(record(&bp, &lane, 10_000, 1).is_err());
        let last = compose::arrange(&bp).bars - 1;
        assert!(record(&bp, &lane, last, 1).is_ok());
        assert!(record(&bp, &lane, last, 2).unwrap_err().contains("go past its end"), "not a shorter record");
        assert!(record(&bp, &lane, 0, 0).is_err());
    }

    #[test]
    fn a_record_of_the_whole_mix_holds_every_track() {
        let g = crate::genres::get("house").unwrap();
        let o = compose::Options { short: true, samples: 0.0, loops: false, ..Default::default() };
        let bp = compose::generate(&g, 3, &o, None);
        let at = bp.form.iter().take_while(|s| s.kind != crate::model::SectionKind::Drop).map(|s| s.bars).sum();
        let mix = record(&bp, MIX, at, 1).unwrap();
        let lane = record(&bp, &bp.drums[0].name, at, 1).unwrap();
        assert_eq!(mix.len(), lane.len());
        // each record is mastered to the same loudness, so the mix is told from its kick by what else it holds
        let dot = |a: &Stereo, b: &Stereo| a.l.iter().zip(&b.l).map(|(x, y)| *x as f64 * *y as f64).sum::<f64>();
        let corr = dot(&mix, &lane) / (dot(&mix, &mix) * dot(&lane, &lane)).sqrt();
        assert!(corr < 0.9, "the mix is more than its kick: {corr}");
    }

    #[test]
    fn a_sample_from_the_library_is_a_record_that_turns_in_time_with_the_song() {
        use crate::library::prepared::{Prepared, Role};
        let dir = std::env::temp_dir().join(format!("ludwie-scratch-library-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tone = |secs: f64| {
            Stereo::from_mono(&(0..(secs * SRF) as usize).map(|i| (i as f32 * 0.03).sin() * 0.3).collect::<Vec<_>>())
        };
        let file = |name: &str, secs: f64| {
            let p = dir.join(name);
            std::fs::write(&p, crate::audio::wav_bytes(&tone(secs))).unwrap();
            p.display().to_string()
        };
        let prep = |path: String, role: Role, genre: &str, bpm: f64, beats: f64, asked: Option<&str>| Prepared {
            path,
            role,
            genre: genre.into(),
            bpm,
            beats,
            key: None,
            minor: false,
            kick: None,
            snare: None,
            hat: None,
            chords: Vec::new(),
            z: None,
            source: "freesound:1".into(),
            asked: asked.map(str::to_string),
            second: None,
            root: None,
            pulse: None,
        };
        let brk = file("break.wav", 6.0);
        let found = serde_json::json!({"id": "freesound:3", "source": "openverse", "provider": "freesound",
            "title": "Funky Break", "creator": "someone", "licence": "by", "licence_name": "CC BY 4.0",
            "licence_url": "https://creativecommons.org/licenses/by/4.0/", "page": "https://freesound.org/s/3/",
            "audio": "", "filetype": "mp3", "seconds": 6.0});
        std::fs::write(format!("{brk}.json"), found.to_string()).unwrap();
        let lib = Library::with_prepared(vec![
            prep(brk, Role::Break, "boom_bap", 90.0, 8.0, None),
            prep(file("phrase.wav", 10.0), Role::Phrase, "boom_bap", 100.0, 16.0, None),
            prep(file("far.wav", 10.0), Role::Phrase, "boom_bap", 70.0, 16.0, None),
            prep(file("vocal.wav", 1.5), Role::Vocal, "boom_bap", 90.0, 2.0, None),
            prep(file("noise.wav", 10.0), Role::Texture, "boom_bap", 90.0, 16.0, None),
            prep(file("house.wav", 10.0), Role::Phrase, "house", 124.0, 16.0, None),
            prep(file("asked.wav", 10.0), Role::Phrase, "house", 95.0, 16.0, Some("70s soul")),
        ]);
        // the genre's own phrases first, the nearest its tempo first, then its vocal chops and its breaks, then what was
        // gathered for words asked; never a texture, nor another genre's own
        let all = samples(&lib, "boom_bap", 92.0, 10, crate::take::credited);
        let files: Vec<String> =
            all.iter().map(|s| Path::new(&s.path).file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(files, ["phrase.wav", "far.wav", "vocal.wav", "break.wav", "asked.wav"]);
        assert_eq!(all.iter().map(|s| s.kind).collect::<Vec<_>>(), ["sample", "sample", "voice", "beat", "sample"]);
        assert_eq!((all[3].label.as_str(), all[0].label.as_str()), ("Funky Break", "a phrase"), "by its title");
        assert_eq!(all[2].bpm, None, "a vocal chop has no tempo");
        assert_eq!(sample(&lib, "boom_bap", 92.0, &all[3].track()).map(|s| s.path), Some(all[3].path.clone()));
        assert_eq!(samples(&lib, "boom_bap", 92.0, 2, crate::take::credited).len(), 2);
        // it turns at the speed that plays it in time, by octaves the least change of pitch
        assert!((matched_speed(92.0, Some(90.0)) - 92.0 / 90.0).abs() < 1e-12);
        assert_eq!(matched_speed(140.0, Some(70.0)), 1.0, "half the tempo plays in time as half time");
        assert!((matched_speed(150.0, Some(100.0)) - 0.75).abs() < 1e-12);
        assert_eq!(matched_speed(92.0, None), 1.0);
        // a record of its first bars at its own tempo, mastered as loud as the song (a song the samples were gathered for)
        let g = crate::genres::get("house").unwrap();
        let o = compose::Options { short: true, samples: 0.0, loops: false, ..Default::default() };
        let bp = Blueprint { genre: "boom_bap".into(), ..compose::generate(&g, 3, &o, None) };
        let beat = &all[3];
        assert_eq!(beat.bars(), 2);
        let r = sample_record(&bp, beat, 2).unwrap();
        assert!((r.secs() - 2.0 * 240.0 / 90.0).abs() < 0.01, "two bars at 90 BPM: {} s", r.secs());
        let lufs = crate::loudness::integrated(&r);
        assert!((lufs - f64::from(bp.mix.master.lufs)).abs() < 1.5, "{lufs} LUFS for {}", bp.mix.master.lufs);
        assert!((sample_record(&bp, &all[2], 1).unwrap().secs() - 1.5).abs() < 0.01, "a vocal chop whole");
        // a scratch on it credits it
        let moves =
            vec![Move { t: 0.0, at: 0.0, fader: 1.0, press: 0.0 }, Move { t: 0.5, at: 0.6, fader: 1.0, press: 0.0 }];
        let t = Take { track: beat.track(), bar: 0, bars: 2, moves, recording: None };
        let (x, cut) = take(&bp, &t, Some(&lib), crate::take::credited).unwrap();
        assert!(x.secs() > 0.4);
        assert_eq!(cut.recordings.iter().map(|f| f.title.as_str()).collect::<Vec<_>>(), ["Funky Break"]);
        assert!(take(&bp, &t, None, crate::take::credited).unwrap_err().contains("has no sample"), "no library");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_record_recorded_off_a_microphone_is_scratched_as_loud_as_the_songs_ceiling() {
        let g = crate::genres::get("house").unwrap();
        let o = compose::Options { short: true, samples: 0.0, loops: false, ..Default::default() };
        let bp = compose::generate(&g, 3, &o, None);
        let wav = |secs: f64, level: f32| {
            let x: Vec<f32> = (0..(secs * SRF) as usize).map(|i| (i as f32 * 0.05).sin() * level).collect();
            crate::audio::wav_bytes(&Stereo::from_mono(&x))
        };
        let x = recorded(&bp, &wav(1.0, 0.2)).unwrap();
        let peak = x.l.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 10f32.powf(bp.mix.master.ceiling_db / 20.0)).abs() < 1e-3, "its peak at the ceiling: {peak}");
        assert!((x.secs() - 1.0).abs() < 0.01);
        let moves =
            vec![Move { t: 0.0, at: 0.0, fader: 1.0, press: 0.0 }, Move { t: 0.5, at: 0.4, fader: 1.0, press: 0.0 }];
        let t = Take { track: "mic".into(), bar: 0, bars: 1, moves, recording: Some(wav(1.0, 0.2)) };
        let (scratched, cut) = take(&bp, &t, None, crate::take::credited).unwrap();
        assert!(scratched.secs() > 0.4 && cut.is_empty(), "a person's own recording credits nothing");
        let long = recorded(&bp, &wav(MAX_RECORDING + 1.0, 0.2)).unwrap_err();
        assert!(long.contains("at most"), "{long}");
        assert!(recorded(&bp, &wav(1.0, 0.0)).unwrap_err().contains("silent"));
        assert!(recorded(&bp, b"not a wav").unwrap_err().contains("no WAV file"));
        // a header that says a rate a resampling to 48 kHz would blow up is refused before the file is decoded, as is
        // one that says more seconds than a recording is
        let mut slow = wav(1.0, 0.2);
        slow[24..28].copy_from_slice(&1u32.to_le_bytes());
        assert!(recorded(&bp, &slow).unwrap_err().contains("8 to 192 kHz"));
        assert_eq!(
            wav_length(&wav(1.0, 0.2)).map(|(rate, secs)| (rate, (secs * 100.0).round())),
            Some((48_000, 100.0))
        );
        let mut endless = wav(1.0, 0.2);
        let data = endless.windows(4).position(|w| w == b"data").unwrap();
        endless[data + 4..data + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(wav_length(&endless).unwrap().1 < 1.01, "a data chunk past the file's end is the file's");
    }

    #[test]
    fn a_take_of_a_scratch_credits_what_its_record_was_cut_from_once_the_song_plays_it_no_more() {
        use crate::take;
        let dir = std::env::temp_dir().join(format!("ludwie-scratch-credits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // a phrase from an online library, under CC BY, with its credit beside it
        let tone = Stereo::from_mono(&(0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect::<Vec<_>>());
        let phrase = dir.join("phrase.wav");
        std::fs::write(&phrase, crate::audio::wav_bytes(&tone)).unwrap();
        let found = serde_json::json!({"id": "freesound:2", "source": "openverse", "provider": "freesound",
            "title": "Keys", "creator": "someone", "licence": "by", "licence_name": "CC BY 4.0",
            "licence_url": "https://creativecommons.org/licenses/by/4.0/", "page": "https://freesound.org/s/2/",
            "audio": "", "filetype": "mp3", "seconds": 1.0});
        std::fs::write(dir.join("phrase.wav.json"), found.to_string()).unwrap();
        let g = crate::genres::get("house").unwrap();
        let o = compose::Options { short: true, samples: 0.0, loops: false, ..Default::default() };
        let mut bp = compose::generate(&g, 3, &o, None);
        let keys = bp.parts[0].name.clone();
        let path = phrase.display().to_string();
        bp.parts[0].sound = crate::model::Sound::Sample { path, root: 60, start: 0.0, end: None, label: "keys".into() };
        // the keys rest in the first section, and play in a later one
        bp.form[0].layers.retain(|l| *l != keys);
        let arranged = compose::arrange(&crate::pads::heard(&bp));
        let notes = &arranged.tracks.iter().find(|t| t.name == keys).unwrap().notes;
        let plays = |bar: u32| notes.iter().any(|n| n.t >= f64::from(bar) * 4.0 && n.t < f64::from(bar + 1) * 4.0);
        assert!(!plays(0));
        let on = (0..arranged.bars).find(|b| plays(*b)).expect("the keys play");
        let cut = sources(&bp, MIX, on, 1, take::credited).unwrap();
        assert_eq!(cut.recordings.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["freesound:2"]);
        let rest = sources(&bp, MIX, 0, 1, take::credited).unwrap();
        assert!(rest.recordings.is_empty(), "a record of bars the keys rest in holds none of them");
        let kick = sources(&bp, &bp.drums[0].name, on, 1, take::credited).unwrap();
        assert!(kick.recordings.is_empty(), "a record of the kick was cut from no recording");
        // the take of a scratch on the mix, kept with what it was cut from, credits the phrase with the keys gone
        let file = take::store(&tone, &dir).unwrap();
        take::keep_sources(&file, &cut).unwrap();
        let from = bp.form[0].name.clone();
        take::add(&mut bp, &file, 1.0, &from, Some("scratch1"), None).unwrap();
        bp.parts.retain(|p| p.name != keys);
        for s in bp.form.iter_mut() {
            s.layers.retain(|l| *l != keys);
        }
        let credits = crate::song::credits(&compose::arrange(&bp));
        assert!(credits.contains("\"Keys\" by someone"), "{credits}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
