//! Tone shaping: gain, EQ, resonant filters with automation, saturation (2x oversampled), a guitar amp (4x oversampled)
//! and its cabinet, bitcrushing, tape, vinyl.

use super::{CabMic, Ctx, EqBand, SatKind, blend};
use crate::audio::{Stereo, db_to_gain};
use crate::dsp::env::Param;
use crate::dsp::filter::{self, Biquad, BiquadKind, FilterMode};
use crate::dsp::osc;
use crate::rng::Rng;
use std::sync::{Arc, Mutex, OnceLock};

pub fn gain(x: &mut Stereo, db: &Param, ctx: &Ctx) {
    match db {
        Param::Const(d) => x.scale(db_to_gain(*d)),
        _ => {
            let spb = ctx.spb();
            for i in 0..x.len() {
                let g = db_to_gain(db.at((ctx.start + i) as f64 / spb, false));
                x.l[i] *= g;
                x.r[i] *= g;
            }
        }
    }
}

pub fn eq(x: &mut Stereo, bands: &[EqBand], ctx: &Ctx) {
    for b in bands {
        for ch in x.channels_mut() {
            Biquad::new(b.kind, b.freq as f64, ctx.sr, b.q as f64, b.gain_db as f64).process(ch);
        }
    }
}

/// Only the frequencies from `low_hz` to `high_hz` (0, or past half the sample rate: no edge on that side), each
/// edge a Linkwitz-Riley crossover (a 2nd-order Butterworth twice, 24 dB an octave): a band that ends where another
/// starts adds up with it to the whole again, without a bump or a dip at the edge.
pub fn band(x: &mut Stereo, low_hz: f32, high_hz: f32, sr: f64) {
    let nyquist = sr as f32 / 2.0;
    // a Linkwitz-Riley edge: the same 2nd-order Butterworth twice over
    let edge = |ch: &mut [f32], highpass: bool, f: f32| {
        let (mut a, mut b) =
            (filter::Butter::<1>::new(highpass, f as f64, sr), filter::Butter::<1>::new(highpass, f as f64, sr));
        ch.iter_mut().for_each(|v| *v = b.tick(a.tick(*v)));
    };
    for ch in x.channels_mut() {
        if low_hz > 0.0 && low_hz < nyquist {
            edge(ch, true, low_hz);
        }
        if high_hz > 0.0 && high_hz < nyquist {
            edge(ch, false, high_hz);
        }
    }
}

pub fn filter(x: &mut Stereo, mode: FilterMode, cutoff: &Param, res: &Param, drive: f32, mix: f32, ctx: &Ctx) {
    let dry = if mix < 0.999 { Some(x.clone()) } else { None };
    let (cut, res) = (ctx.values(cutoff, x.len(), true), ctx.values(res, x.len(), false));
    let (f, r) = (|i: usize| cut.at(i) as f64, |i: usize| res.at(i) as f64);
    for ch in x.channels_mut() {
        filter::run_filter(ch, &f, ctx.sr, &r, mode, drive as f64);
    }
    if let Some(d) = dry {
        blend(&d, x, mix);
    }
}

#[inline]
fn shape(kind: SatKind, v: f64) -> f64 {
    match kind {
        SatKind::Tanh => v.tanh(),
        SatKind::Tube => (v + 0.25).tanh() - 0.25f64.tanh(),
        SatKind::Tape => v / (1.0 + v.abs()),
        SatKind::Hard => v.clamp(-1.0, 1.0),
        SatKind::Fold => (v * std::f64::consts::FRAC_PI_2).sin(),
    }
}

/// waveshaper at 2x oversampling; drive maps full scale to full scale, so quieter material gets denser
pub fn saturate(x: &mut Stereo, kind: SatKind, drive_db: &Param, mix: f32, ctx: &Ctx) {
    let sr = ctx.sr;
    let drive = ctx.values(drive_db, x.len(), false);
    // the gain and what full scale shapes to, again only when the drive moves
    let (mut last, mut g, mut norm) = (f32::NAN, 1.0, 1.0);
    let mut at = |i: usize| {
        let d = drive.at(i);
        if d != last {
            last = d;
            g = db_to_gain(d) as f64;
            norm = shape(kind, g).abs().max(1e-6);
        }
        (g, norm)
    };
    let dry = if mix < 0.999 { Some(x.clone()) } else { None };
    let wave = |v: f32, (g, norm): (f64, f64)| (shape(kind, v as f64 * g) / norm) as f32;
    for ch in x.channels_mut() {
        // a zero after each sample, lowpassed, shaped, lowpassed and every other sample kept, a sample at a time
        let mut up = filter::Butter::<4>::new(false, 0.45 * sr, 2.0 * sr);
        let mut down = up;
        for (i, v) in ch.iter_mut().enumerate() {
            let shaping = at(i);
            let kept = down.tick(wave(up.tick(*v * 2.0), shaping));
            down.tick(wave(up.tick(0.0), shaping));
            *v = kept;
        }
        if kind == SatKind::Tube {
            filter::dc_block(ch, sr);
        }
    }
    if let Some(d) = dry {
        blend(&d, x, mix);
    }
}

/// A guitar amplifier, as rock and metal play through one (`Effect::Amp`). The input is high-passed at 90 Hz, so that the
/// low strings stay tight, and pushed 6 dB around 800 Hz before the gain, as a boost pedal does. Two gain stages clip it
/// softly, the first unevenly as a valve does, four times oversampled so that the harmonics they make fold back as
/// nothing; the coupling between them takes off what is under 30 Hz and over 9 kHz, and the power stage what is over 7
/// kHz. Then the tone stack (`tone`: bass at 120 Hz, middle at 650 Hz, treble at 2.8 kHz and presence at 5 kHz, each a
/// boost or a cut in dB) and `level_db`. The gain is spread over the two stages, three fifths in the first, and full
/// scale at 800 Hz, pushed the most, comes out at full scale whatever the gain, on the half of the wave the uneven
/// first stage lets through louder: no tone comes out over full scale, more gain is more distortion, quieter playing
/// driven denser, and not a louder guitar.
pub fn amp(x: &mut Stereo, gain_db: &Param, tone: [f32; 4], level_db: f32, ctx: &Ctx) {
    let (sr, os) = (ctx.sr, 4.0 * ctx.sr);
    let gains = ctx.values(gain_db, x.len(), false);
    // each stage's gain, and what full scale pushed by the 6 dB peak comes out as through both on its louder half,
    // again only when the gain moves
    let (mut last, mut g1, mut g2, mut norm) = (f32::NAN, 1.0f64, 1.0f64, 1.0f64);
    let stage1 = |v: f64, g: f64| (v * g + 0.2).tanh() - 0.2f64.tanh();
    let pushed = db_to_gain(6.0) as f64;
    let level = db_to_gain(level_db);
    for ch in x.channels_mut() {
        let mut tight = Biquad::new(BiquadKind::Highpass, 90.0, sr, 0.707, 0.0);
        let mut push = Biquad::new(BiquadKind::Peak, 800.0, sr, 0.8, 6.0);
        let mut up = filter::Butter::<4>::new(false, 0.45 * sr, os);
        let mut down = up;
        let mut couple_low = Biquad::new(BiquadKind::Highpass, 30.0, os, 0.707, 0.0);
        let mut couple_high = Biquad::new(BiquadKind::Lowpass, 9000.0, os, 0.707, 0.0);
        let mut power = Biquad::new(BiquadKind::Lowpass, 7000.0, os, 0.707, 0.0);
        for (i, v) in ch.iter_mut().enumerate() {
            let g = gains.at(i);
            if g != last {
                last = g;
                (g1, g2) = (db_to_gain(0.6 * g) as f64, db_to_gain(0.4 * g) as f64);
                norm = [pushed, -pushed].map(|v| (stage1(v, g1) * g2).tanh().abs()).into_iter().fold(1e-6, f64::max);
            }
            let input = push.tick(tight.tick(*v));
            // a sample and three zeros after it, lowpassed, through both stages, lowpassed and the first kept
            let mut kept = 0.0;
            for k in 0..4 {
                let u = up.tick(if k == 0 { 4.0 * input } else { 0.0 }) as f64;
                let coupled = couple_high.tick(couple_low.tick(stage1(u, g1) as f32)) as f64;
                let out = down.tick(power.tick(((coupled * g2).tanh() / norm) as f32));
                if k == 0 {
                    kept = out;
                }
            }
            *v = kept * level;
        }
        filter::dc_block(ch, sr);
        let [bass, mid, treble, presence] = tone;
        for (kind, f, db) in [
            (BiquadKind::Lowshelf, 120.0, bass),
            (BiquadKind::Peak, 650.0, mid),
            (BiquadKind::Highshelf, 2800.0, treble),
            (BiquadKind::Highshelf, 5000.0, presence),
        ] {
            if db.abs() > 1e-3 {
                Biquad::new(kind, f, sr, 0.707, db as f64).process(ch);
            }
        }
    }
}

/// the cabinet's three responses (`data/cabs/4x12.json`: a 4x12 of Celestion V30s and the valve amp before it, its
/// controls flat, as an SM57, a C414 and a ribbon heard them, 25 ms each at 48 kHz, unit energy; how they were measured
/// is in `data/cabs/README.md`)
fn cabinets() -> &'static std::collections::HashMap<String, Vec<f32>> {
    static IRS: OnceLock<std::collections::HashMap<String, Vec<f32>>> = OnceLock::new();
    IRS.get_or_init(|| serde_json::from_str(include_str!("../../data/cabs/4x12.json")).expect("the cabinet responses"))
}

/// `mic`'s response at `sr`: as measured at 48 kHz, else stretched to `sr` between its samples
fn cabinet(mic: CabMic, sr: f64) -> Vec<f32> {
    let ir = &cabinets()[mic.name()];
    if (sr - 48_000.0).abs() < 1.0 {
        return ir.clone();
    }
    let n = ((ir.len() as f64) * sr / 48_000.0).round() as usize;
    let scale = (48_000.0 / sr) as f32;
    (0..n)
        .map(|i| {
            let t = i as f64 * 48_000.0 / sr;
            let (a, f) = (t.floor() as usize, (t - t.floor()) as f32);
            let at = |j: usize| ir.get(j).copied().unwrap_or(0.0);
            (at(a) + (at(a + 1) - at(a)) * f) * scale.sqrt()
        })
        .collect()
}

/// A guitar cabinet (`Effect::Cab`): the signal convolved with a 4x12's response as `mic` heard it (`cabinets`), at unit
/// energy, so that it colours the guitar (the cone's low resonance, its presence, the fall above 6 kHz) rather than
/// making it louder or quieter.
pub fn cab(x: &mut Stereo, mic: CabMic, mix: f32, ctx: &Ctx) {
    let ir = cabinet(mic, ctx.sr);
    let dry = if mix < 0.999 { Some(x.clone()) } else { None };
    for ch in x.channels_mut() {
        let wet = crate::dsp::fft::convolve(ch, &ir);
        let n = ch.len();
        ch.copy_from_slice(&wet[..n]);
    }
    if let Some(d) = dry {
        blend(&d, x, mix);
    }
}

pub fn bitcrush(x: &mut Stereo, bits: &Param, downsample: f32, mix: f32, ctx: &Ctx) {
    let dry = if mix < 0.999 { Some(x.clone()) } else { None };
    let bits = ctx.values(bits, x.len(), false);
    let (mut last, mut levels) = (f32::NAN, 1.0);
    let mut levels_at = |i: usize| {
        let b = bits.at(i);
        if b != last {
            (last, levels) = (b, 2f32.powf(b.clamp(1.0, 24.0) - 1.0));
        }
        levels
    };
    let step = downsample.max(1.0) as f64;
    // where the hold's count stands at the buffer's start, as the whole's first samples left it
    let mut from = 0.0f64;
    for _ in 0..ctx.start {
        from += 1.0;
        if from >= step {
            from -= step;
        }
    }
    for ch in x.channels_mut() {
        let mut acc = from;
        let mut held = 0.0f32;
        for (i, v) in ch.iter_mut().enumerate() {
            acc += 1.0;
            if acc >= step {
                acc -= step;
                let levels = levels_at(i);
                held = (*v * levels).round() / levels;
            }
            *v = held;
        }
    }
    if let Some(d) = dry {
        blend(&d, x, mix);
    }
}

/// tape: wow (slow pitch wander) + flutter (fast), soft saturation, gentle lowpass
pub fn tape(x: &mut Stereo, wow: f32, flutter: f32, drive_db: f32, lowpass_hz: f32, ctx: &Ctx) {
    let sr = ctx.sr;
    let base = 0.004 * sr;
    let n = x.len();
    let mut rng = Rng::new(ctx.seed ^ 0x7a9e);
    let mut drift = osc::Drift::new(rng.fork("wow"), 1.0, 0.5, sr);
    let ph = rng.f64();
    // the wow as far as the whole had wandered by the buffer's start
    for _ in 0..ctx.start {
        drift.next();
    }
    let d: Vec<f64> = (0..n)
        .map(|i| {
            let t = (ctx.start + i) as f64 / sr;
            let w = (drift.next().log2() * 1200.0) * wow as f64 * 0.0015 * sr;
            let f = (2.0 * std::f64::consts::PI * (6.3 * t + ph)).sin() * flutter as f64 * 0.00012 * sr;
            (base + w + f).max(1.0)
        })
        .collect();
    for ch in x.channels_mut() {
        let src = ch.clone();
        for i in 0..n {
            let p = i as f64 - d[i];
            if p < 0.0 {
                ch[i] = 0.0;
                continue;
            }
            let i0 = p.floor() as usize;
            let fr = (p - i0 as f64) as f32;
            let a = src[i0];
            let b = if i0 + 1 < n { src[i0 + 1] } else { a };
            ch[i] = a + (b - a) * fr;
        }
    }
    // the modulated delay line above starts `base` samples late: realign
    let shift = base.round() as usize;
    for ch in x.channels_mut() {
        let len = ch.len();
        ch.rotate_left(shift.min(len));
        for v in ch[len.saturating_sub(shift)..].iter_mut() {
            *v = 0.0;
        }
    }
    if drive_db > 0.0 {
        saturate(x, SatKind::Tape, &drive_db.into(), 1.0, ctx);
    }
    if lowpass_hz > 0.0 {
        for ch in x.channels_mut() {
            filter::butter(ch, false, lowpass_hz as f64, sr, 2);
        }
    }
}

/// vinyl surface: sparse crackles (short filtered impulses) and hiss, as they lie in the whole (made for all of it,
/// and kept for the next part of it a window asks for)
pub fn vinyl(x: &mut Stereo, crackle: f32, hiss_db: f32, ctx: &Ctx) {
    let surface = if ctx.start == 0 && ctx.total <= x.len() {
        Arc::new(surface(crackle, hiss_db, ctx.seed, x.len(), ctx.sr))
    } else {
        type Kept = Mutex<Vec<((u32, u32, u64, usize), Arc<Vec<f32>>)>>;
        static KEPT: OnceLock<Kept> = OnceLock::new();
        let key = (crackle.to_bits(), hiss_db.to_bits(), ctx.seed, ctx.total);
        let mut kept = KEPT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        match kept.iter().find(|(k, _)| *k == key) {
            Some((_, s)) => s.clone(),
            None => {
                let s = Arc::new(surface(crackle, hiss_db, ctx.seed, ctx.total.max(x.len()), ctx.sr));
                kept.insert(0, (key, s.clone()));
                kept.truncate(2);
                s
            }
        }
    };
    let from = ctx.start.min(surface.len());
    for (i, &v) in surface[from..].iter().take(x.len()).enumerate() {
        x.l[i] += v;
        x.r[i] += v * 0.92;
    }
}

/// the noise of a vinyl surface `n` samples long: hiss under its crackles
fn surface(crackle: f32, hiss_db: f32, seed: u64, n: usize, sr: f64) -> Vec<f32> {
    let mut rng = Rng::new(seed ^ 0x51ab);
    let mut hiss = osc::noise(n, &mut rng, "pink");
    filter::butter(&mut hiss, true, 1500.0, sr, 2);
    filter::butter(&mut hiss, false, 9000.0, sr, 2);
    let hg = db_to_gain(hiss_db);
    let rate = (crackle as f64 * 18.0).max(0.0);
    let mut clicks = vec![0.0f32; n];
    let mut t = 0usize;
    while rate > 0.0 && t < n {
        t += (-(rng.f64().max(1e-9)).ln() / rate * sr) as usize + 1;
        if t >= n {
            break;
        }
        let amp = (rng.f64().powi(3) * 0.35) as f32;
        let sign = if rng.chance(0.5) { 1.0 } else { -1.0 };
        for k in 0..((0.0006 * sr) as usize) {
            if t + k < n {
                clicks[t + k] += sign * amp * (-(k as f32) / (0.00012 * sr as f32)).exp();
            }
        }
    }
    let mut bq = Biquad::new(BiquadKind::Bandpass, 2500.0, sr, 0.7, 0.0);
    bq.process(&mut clicks);
    (0..n).map(|i| hiss[i] * hg + clicks[i]).collect()
}
