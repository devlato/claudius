//! How near ludwie's scratches sound to real DJ scratches: the yardstick for a change to the turntable (x93 in the
//! contributor's plan; the contributor guide's Benchmarks). The real scratches are short clips, one file each in DIR
//! (CC0 and CC BY recordings of DJs scratching, from Freesound), named by their number: the even numbers are the tuning
//! half, the odd the held-out half (`--half tune|held`). ludwie's are the turntable's scratches with its physics and
//! without them (as it read a record before 24 November), each the same gestures on the same records, so that only the
//! turntable differs: records cut from bars of ludwie's own songs' tracks, as the phone remote cuts them, and
//! gestures as DJs scratch (the baby scratch, the forward, the chirp, the transformer and the flare), each at a
//! drawn hand speed and reach, with a person's unevenness.
//!
//! The ears (earshot's CLAP) hear every clip and every scratch; KAD (the kernel audio distance, as `eval_genres` measures
//! a genre) says how far each turntable's scratches are from the real ones, and a paired bootstrap over the real clips
//! and the scratches gives the difference its interval and its p (how often a resample finds the physics no nearer).
//! The guard: the physics' scratches are no louder than the old ones by more than 1 dB (a scratch is not nearer by
//! being louder noise), on the median integrated loudness.
//!
//!   cargo run --release -p ludwie --example eval_scratch -- DIR [--half tune|held] [--n 40] [--keep OUT]

use std::path::{Path, PathBuf};

use ludwie::ears::Ears;
use ludwie::rng::Rng;
use ludwie::scratch::{self, Move};
use ludwie::{audio::Stereo, compose, genres};

/// the genres whose songs the records are cut from: those whose songs DJs scratch over
const GENRES: [&str; 4] = ["boom_bap", "hip_hop", "trap", "house"];

/// the tracks a record is cut from, in order of preference, else the whole mix
const TRACKS: [&str; 5] = ["lead", "chords", "keys", "bass", "pad"];

/// how many paired resamples the interval and the p are drawn from
const RESAMPLES: usize = 2000;

/// A DJ's gesture on a record of `len` seconds, `secs` long, as moves 5 ms apart: where the record is under the needle
/// and how far the crossfader lets it through, from the technique and a hand speed and reach drawn by `rng`.
fn gesture(rng: &mut Rng, len: f64, secs: f64) -> Vec<Move> {
    let technique = rng.below(5);
    // strokes a second (a forward and a back each), how far a stroke moves the record, and where it starts
    let rate = match technique {
        3 => rng.range(0.5, 1.2),
        _ => rng.range(1.2, 4.0),
    };
    let reach = rng.range(0.12, 0.45).min(len * 0.8);
    let start = rng.range(0.0, (len - reach).max(0.0));
    let press = rng.range(0.4, 0.9) as f32;
    // a person's hand: each stroke a little faster or slower, a little longer or shorter
    let wobble: Vec<(f64, f64)> = (0..64).map(|_| (rng.range(0.85, 1.15), rng.range(0.85, 1.15))).collect();
    let clicks = rng.range(8.0, 16.0);
    let step = 0.005;
    let mut moves = Vec::new();
    let (mut phase, mut t) = (0.0f64, 0.0f64);
    while t <= secs {
        let stroke = (phase.floor() as usize).min(wobble.len() - 1);
        let (speed, depth) = wobble[stroke];
        let within = phase.fract();
        // the hand's path: out and back again, eased at each turn as a hand slows to turn
        let at = start + reach * depth * 0.5 * (1.0 - (std::f64::consts::TAU * within).cos());
        let forward = within < 0.5;
        let fader = match technique {
            // baby: open all through
            0 => 1.0,
            // forward: open on the push, shut on the pull back
            1 => {
                if forward {
                    1.0
                } else {
                    0.0
                }
            }
            // chirp: open from the turn's middle of the pull to the middle of the push, shut around the far turn
            2 => {
                if !(0.3..0.7).contains(&within) {
                    1.0
                } else {
                    0.0
                }
            }
            // transformer: the fader clicked open and shut over a slow stroke
            3 => {
                if (t * clicks).fract() < 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
            // flare: open, clicked shut for a moment once in each push and each pull
            _ => {
                let w = (within * 2.0).fract();
                if (0.45..0.6).contains(&w) { 0.0 } else { 1.0 }
            }
        };
        moves.push(Move { t, at, fader, press });
        phase += rate * speed * step;
        t += step;
    }
    moves
}

/// The records the scratches are made on: bars of the tracks of ludwie's songs of `GENRES`, one record a song, `n`
/// in all (seeds 1, 2, ...), each a bar long at the song's tempo.
fn records(n: usize) -> Result<Vec<Stereo>, String> {
    let mut out = Vec::new();
    let mut seed = 1;
    while out.len() < n && seed < 10 * n as u64 + 10 {
        let g = genres::get(GENRES[(seed as usize) % GENRES.len()]).map_err(|e| format!("{e:#}"))?;
        let bp = compose::generate(&g, seed, &compose::Options { sampled: Some(false), ..Default::default() }, None);
        // the first bar after the intro, where the parts play
        let bar = bp.form.first().map_or(0, |s| s.bars);
        let names: Vec<String> = bp.parts.iter().map(|p| p.name.clone()).collect();
        let track = TRACKS.iter().find(|t| names.iter().any(|n| n == *t)).map_or(scratch::MIX, |t| t);
        match scratch::record(&bp, track, bar, 1).or_else(|_| scratch::record(&bp, scratch::MIX, bar, 1)) {
            Ok(r) => out.push(r),
            Err(e) => eprintln!("{} {seed}: no record ({e})", g.name),
        }
        seed += 1;
    }
    Ok(out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let Some(dir) = args.first().filter(|a| !a.starts_with("--")).map(PathBuf::from) else {
        eprintln!("eval_scratch DIR [--half tune|held] [--n 40] [--keep OUT]");
        std::process::exit(2);
    };
    let parity = match flag("--half").as_deref().unwrap_or("tune") {
        "tune" => 0,
        "held" => 1,
        other => {
            eprintln!("--half is tune or held, not {other}");
            std::process::exit(2);
        }
    };
    let n: usize = flag("--n").and_then(|v| v.parse().ok()).unwrap_or(40);
    if let Err(e) = run(&dir, parity, n, flag("--keep").map(PathBuf::from)) {
        eprintln!("eval_scratch: {e}");
        std::process::exit(1);
    }
}

fn run(dir: &Path, parity: u64, n: usize, keep: Option<PathBuf>) -> Result<(), String> {
    let mut real: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.parse::<u64>().ok())
                .is_some_and(|id| id % 2 == parity)
        })
        .collect();
    real.sort();
    if real.len() < 10 {
        return Err(format!("{} real clips in this half: too few", real.len()));
    }
    let out = keep.unwrap_or_else(|| std::env::temp_dir().join(format!("eval-scratch-{}", std::process::id())));
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let recs = records(n)?;
    let mut rng = Rng::new(93);
    let (mut old, mut new, mut lufs_old, mut lufs_new) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (i, rec) in recs.iter().enumerate() {
        let len = rec.len() as f64 / ludwie::config::SRF;
        let secs = rng.range(1.5, 4.0);
        let moves = gesture(&mut rng, len, secs);
        for (physics, paths, lufs) in [(false, &mut old, &mut lufs_old), (true, &mut new, &mut lufs_new)] {
            let x = scratch::render_with(rec, &moves, physics)?;
            lufs.push(ludwie::loudness::integrated(&x));
            let path = out.join(format!("{}-{i}.wav", if physics { "physics" } else { "before" }));
            ludwie::audio::save_wav(&path, &x, false).map_err(|e| format!("{e:#}"))?;
            paths.push(path);
        }
    }
    let ears = Ears::load(false).map_err(|e| format!("the ears: {e:#}"))?;
    let hear = |paths: &[PathBuf]| -> Result<Vec<Vec<f64>>, String> {
        let e = ears.embed_refs(paths).map_err(|e| format!("{e:#}"))?;
        Ok(e.iter().map(|v| v.iter().map(|x| f64::from(*x)).collect()).collect())
    };
    let (r, a, b) = (hear(&real)?, hear(&old)?, hear(&new)?);
    let sigma = width(&r);
    let (ka, kb) = (kad(&a, &r, sigma), kad(&b, &r, sigma));
    // paired resamples: the real clips with replacement, and the scratches (each before and with physics together)
    let mut boot = Rng::new(9393);
    let mut diffs = Vec::with_capacity(RESAMPLES);
    for _ in 0..RESAMPLES {
        let rr: Vec<Vec<f64>> = (0..r.len()).map(|_| r[boot.below(r.len())].clone()).collect();
        let idx: Vec<usize> = (0..a.len()).map(|_| boot.below(a.len())).collect();
        let aa: Vec<Vec<f64>> = idx.iter().map(|&i| a[i].clone()).collect();
        let bb: Vec<Vec<f64>> = idx.iter().map(|&i| b[i].clone()).collect();
        let s = width(&rr);
        diffs.push(kad(&bb, &rr, s) - kad(&aa, &rr, s));
    }
    diffs.sort_by(f64::total_cmp);
    let (low, high) = (diffs[RESAMPLES / 40], diffs[RESAMPLES - RESAMPLES / 40 - 1]);
    let p = diffs.iter().filter(|d| **d >= 0.0).count() as f64 / RESAMPLES as f64;
    let (lo, ln) = (median(lufs_old), median(lufs_new));
    println!(
        "{{\"half\": \"{}\", \"real\": {}, \"scratches\": {}, \"kad_before\": {ka:.3}, \"kad_physics\": {kb:.3}, \"difference\": {:.3}, \"low\": {low:.3}, \"high\": {high:.3}, \"p\": {p:.4}, \"lufs_before\": {lo:.2}, \"lufs_physics\": {ln:.2}, \"louder_by\": {:.2}}}",
        if parity == 0 { "tune" } else { "held" },
        r.len(),
        a.len(),
        kb - ka,
        ln - lo
    );
    Ok(())
}

fn dist2(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum()
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.is_empty() { 0.0 } else { v[v.len() / 2] }
}

/// the kernel's width: the median distance between the real clips, as `eval_genres` takes a genre's real songs'
fn width(reals: &[Vec<f64>]) -> f64 {
    let mut d = Vec::new();
    for (i, a) in reals.iter().enumerate() {
        for b in &reals[i + 1..] {
            d.push(dist2(a, b).sqrt());
        }
    }
    median(d).max(1e-6)
}

/// The unbiased maximum mean discrepancy between `x` and `y` with a Gaussian kernel of width `sigma`, times 100 (the
/// kernel audio distance, Chung et al. 2025), as `eval_genres` computes it.
fn kad(x: &[Vec<f64>], y: &[Vec<f64>], sigma: f64) -> f64 {
    let k = |a: &[f64], b: &[f64]| (-dist2(a, b) / (2.0 * sigma * sigma)).exp();
    let within = |s: &[Vec<f64>]| {
        let n = s.len() as f64;
        let mut t = 0.0;
        for (i, a) in s.iter().enumerate() {
            for b in &s[i + 1..] {
                t += 2.0 * k(a, b);
            }
        }
        t / (n * (n - 1.0)).max(1.0)
    };
    let mut across = 0.0;
    for a in x {
        for b in y {
            across += k(a, b);
        }
    }
    across /= (x.len() * y.len()).max(1) as f64;
    100.0 * (within(x) + within(y) - 2.0 * across)
}
