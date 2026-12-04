//! Scratches to hear: the moves of a scratch DJ's standard scratches (baby scratches, chirps, a transformer, a scribble,
//! a tear and a slow drag under a firm finger), each played on a sung "ahh" and on a horn stab, as `scratch::render`
//! reads them with the turntable's physics and without (as ludwie read scratches before), written as two files to
//! hear one after the other.
//!
//!   cargo run --release -p ludwie --example scratch_demo -- OUT_DIR

use std::f64::consts::TAU;
use std::path::PathBuf;

use ludwie::audio::Stereo;
use ludwie::config::SRF;
use ludwie::export;
use ludwie::scratch::{self, Move};

/// a sung "ahh": a pulse at 160 Hz with a little vibrato through three formants (800, 1150 and 2900 Hz), swelling in
/// and dying away over 0.6 s, then 0.4 s of silence, as a record of a scratch sample is cut
fn ahh() -> Stereo {
    let n = SRF as usize;
    let mut x = vec![0.0f32; n];
    let mut phase = 0.0f64;
    let mut formants = [(800.0, 80.0, 1.0), (1150.0, 90.0, 0.5), (2900.0, 120.0, 0.25)].map(|(f, bw, g)| {
        let r = (-std::f64::consts::PI * bw / SRF).exp();
        (2.0 * r * (TAU * f / SRF).cos(), -r * r, g, 0.0f64, 0.0f64)
    });
    for (i, out) in x.iter_mut().enumerate() {
        let t = i as f64 / SRF;
        if t > 0.6 {
            break;
        }
        let f0 = 160.0 * (1.0 + 0.01 * (TAU * 5.5 * t).sin());
        phase = (phase + f0 / SRF).fract();
        let pulse = 1.0 - 2.0 * phase;
        let env = (t / 0.03).min(1.0) * (1.0 - ((t - 0.4) / 0.2).clamp(0.0, 1.0));
        let mut y = 0.0;
        for (a1, a2, g, z1, z2) in &mut formants {
            let v = pulse + *a1 * *z1 + *a2 * *z2;
            (*z2, *z1) = (*z1, v);
            y += *g * v;
        }
        *out = (0.03 * y * env) as f32;
    }
    peak(Stereo { l: x.clone(), r: x })
}

/// a horn stab: three detuned saws on a minor chord through a closing low-pass, 0.35 s, then silence
fn stab() -> Stereo {
    let n = SRF as usize;
    let mut x = vec![0.0f32; n];
    let notes = [220.0, 261.63, 329.63];
    let mut lp = 0.0f64;
    for (i, out) in x.iter_mut().enumerate() {
        let t = i as f64 / SRF;
        if t > 0.35 {
            break;
        }
        let mut y = 0.0;
        for f in notes {
            for d in [-0.004, 0.0, 0.004] {
                y += 1.0 - 2.0 * (t * f * (1.0 + d)).fract();
            }
        }
        let cutoff = 4000.0 * (-t / 0.12).exp() + 600.0;
        lp += (y - lp) * (1.0 - (-TAU * cutoff / SRF).exp());
        let env = (t / 0.005).min(1.0) * (1.0 - ((t - 0.25) / 0.1).clamp(0.0, 1.0));
        *out = (lp * env * 0.1) as f32;
    }
    peak(Stereo { l: x.clone(), r: x })
}

/// `x` with its peak at -1 dBFS
fn peak(mut x: Stereo) -> Stereo {
    let p = x.l.iter().chain(&x.r).fold(0.0f32, |p, v| p.max(v.abs())).max(1e-9);
    let g = 0.891 / p;
    x.l.iter_mut().chain(x.r.iter_mut()).for_each(|v| *v *= g);
    x
}

/// moves along `path` (seconds into the scratch to where on the record, the fader, and the press) every 128 samples, as
/// a phone sends them, for `secs`
fn moves(secs: f64, path: impl Fn(f64) -> (f64, f32, f32)) -> Vec<Move> {
    let every = 128.0 / SRF;
    let k = (secs / every).ceil() as usize;
    (0..=k)
        .map(|j| {
            let t = (j as f64 * every).min(secs);
            let (at, fader, press) = path(t);
            Move { t, at, fader, press }
        })
        .collect()
}

/// back and forth: where the record is `t` seconds in, pushed `depth` seconds of it from `from` over `half` seconds and
/// pulled back as long, again and again, a smooth stroke each way as a hand's is; and which way it goes (1 forward, -1
/// back)
fn strokes(t: f64, from: f64, depth: f64, half: f64) -> (f64, f64) {
    let cycle = (t / (2.0 * half)).fract();
    let w = 0.5 - 0.5 * (TAU * cycle).cos();
    let forward = cycle < 0.5;
    (from + depth * w, if forward { 1.0 } else { -1.0 })
}

/// the scratches, each a name and its moves
fn scratches() -> Vec<(&'static str, Vec<Move>)> {
    let cue = 0.02;
    vec![
        // baby scratches: forward and back over 0.15 s of the record, about four a second, the fader open
        ("baby", moves(2.0, |t| (strokes(t, cue, 0.15, 0.12).0, 1.0, 0.7))),
        // chirps: the fader open on the push, cut at the turn, so only the forward stroke sounds, clipped short
        (
            "chirp",
            moves(2.0, |t| {
                let (at, way) = strokes(t, cue, 0.18, 0.13);
                let open = if way > 0.0 && (t / 0.26).fract() < 0.4 { 1.0 } else { 0.0 };
                (at, open, 0.7)
            }),
        ),
        // a transformer: the record pushed slowly over half a second of it and pulled back, the fader cutting it in
        // and out on every sixteenth at 120 BPM
        (
            "transformer",
            moves(2.4, |t| {
                let (at, _) = strokes(t, cue, 0.5, 0.6);
                let open = if (t / 0.125).fract() < 0.5 { 1.0 } else { 0.0 };
                (at, open, 0.6)
            }),
        ),
        // a scribble: the arm tensed, the record shaken fast over a hair of it while it drifts on
        ("scribble", moves(2.0, |t| (cue + 0.1 * t + 0.012 * (TAU * 16.0 * t).sin(), 1.0, 0.9))),
        // a tear: pushed in two jerks with a stop between, pulled back in one stroke
        (
            "tear",
            moves(2.4, |t| {
                let c = (t / 0.6).fract();
                let at = if c < 0.15 {
                    0.1 * (0.5 - 0.5 * (std::f64::consts::PI * c / 0.15).cos())
                } else if c < 0.25 {
                    0.1
                } else if c < 0.4 {
                    0.1 + 0.1 * (0.5 - 0.5 * (std::f64::consts::PI * (c - 0.25) / 0.15).cos())
                } else {
                    0.2 * (0.5 + 0.5 * (std::f64::consts::PI * (c - 0.4) / 0.6).cos())
                };
                (cue + at, 1.0, 0.7)
            }),
        ),
        // a drag: the record pulled forward slowly under a firm finger, then let go to run on at its own speed
        ("drag", moves(2.4, |t| if t < 1.6 { (cue + 0.25 * t, 1.0, 1.0) } else { (cue + 0.4 + (t - 1.6), 1.0, 0.0) })),
    ]
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "scratch-demo".into()));
    std::fs::create_dir_all(&out).expect("the folder");
    let records = [("ahh", ahh()), ("stab", stab())];
    for physics in [false, true] {
        let mut all = Stereo::zeros(0);
        for (record, x) in &records {
            for (name, m) in scratches() {
                let heard = scratch::render_with(x, &m, physics).unwrap_or_else(|e| panic!("{record} {name}: {e}"));
                eprintln!(
                    "{} {record} {name}: {:.2} s, peak {:.2}",
                    if physics { "new" } else { "old" },
                    heard.len() as f64 / SRF,
                    heard.l.iter().fold(0.0f32, |p, v| p.max(v.abs()))
                );
                all.l.extend(&heard.l);
                all.r.extend(&heard.r);
                all.l.extend(std::iter::repeat_n(0.0, (0.6 * SRF) as usize));
                all.r.extend(std::iter::repeat_n(0.0, (0.6 * SRF) as usize));
            }
        }
        let which = if physics { "new-physics" } else { "old" };
        let spec: export::Spec = "mp3:192".parse().expect("a spec");
        let bytes = export::encode(&all, &spec, &export::tags(&format!("scratches, {which}"))).expect("an MP3");
        let path = out.join(format!("scratches-{which}.mp3"));
        std::fs::write(&path, bytes).expect("written");
        eprintln!("wrote {}", path.display());
    }
}
