//! How well the stems come apart, measured on mixes whose parts are known (dev tool).
//!
//!     cargo run --release -p earshot --example eval_stems -- prepare SOURCES.tsv OUT
//!     cargo run --release -p earshot --example eval_stems -- run OUT squares|wiener:K RESULTS.jsonl [tune|held-out]
//!
//! `prepare` reads `SOURCES.tsv` (a line a recording: `acappella` or `instrumental`, its rank, its id, its file, its
//! licence, its tags and, for a voice, its half, `tune` or `held-out`, tab apart, in order) and writes into `OUT` a mix
//! for each voice: the voice over the next instrumental kept, each as the 10 s of it with the most energy, the voice
//! `r_k` dB against the instrumental by RMS (`r_k` drawn evenly from -5 to +1 with the seed 84), the pair scaled so that
//! the mix peaks at 0.95. An instrumental is kept only if the stems as they are put 10% of its window or less into the
//! vocals: a voice in it would make the parts not known. It writes `k-mix.wav`, `k-voc.wav` and `k-acc.wav` for each
//! pair, `pairs.tsv` (k, the voice's half, the two ids, `r_k` and the voice's tags) and `sources.tsv` (each
//! recording's share in the vocals and whether it was kept).
//!
//! `run` separates each mix (or those of one half) with the stems sharing its bins as the second argument says and
//! writes a line of JSON a pair, as `cargo xtask bench compare` reads a run (its slices: the half, the voice, its style
//! and how loud it is against the instrumental, quiet under -3 dB, loud from -1 dB): the vocals' uSDR against the a cappella, the accompaniment's (drums, bass and other together) against the
//! instrumental, and the seconds the separation took. uSDR is the Music Demixing Challenge's SDR: 10 log10 of the
//! reference's energy over the error's, both channels.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use earshot::separate::{SR, Separator, Share, Stereo};

const WINDOW_S: usize = 10;

fn load(path: &Path) -> Result<Stereo> {
    let d = ludwie_decode::decode(path).with_context(|| format!("decoding {}", path.display()))?;
    let (l, r) = d.stereo();
    if d.rate == SR {
        return Ok((l, r));
    }
    Ok((earshot::dsp::resample::resample(&l, d.rate, SR), earshot::dsp::resample::resample(&r, d.rate, SR)))
}

/// the `WINDOW_S` seconds of `x` with the most energy, in steps of a second; none if `x` is shorter than that and a second
fn loudest(x: &Stereo) -> Option<Stereo> {
    let sec = SR as usize;
    let n = x.0.len();
    if n < (WINDOW_S + 1) * sec {
        return None;
    }
    let energy: Vec<f64> = (0..n / sec)
        .map(|s| (s * sec..(s + 1) * sec).map(|i| (x.0[i] as f64).powi(2) + (x.1[i] as f64).powi(2)).sum())
        .collect();
    let best = (0..=energy.len() - WINDOW_S)
        .max_by(|a, b| {
            let (ea, eb) = (energy[*a..*a + WINDOW_S].iter().sum::<f64>(), energy[*b..*b + WINDOW_S].iter().sum());
            ea.total_cmp(&eb).then(b.cmp(a))
        })
        .unwrap_or(0);
    let (a, b) = (best * sec, (best + WINDOW_S) * sec);
    Some((x.0[a..b].to_vec(), x.1[a..b].to_vec()))
}

fn energy(x: &Stereo) -> f64 {
    x.0.iter().chain(&x.1).map(|v| (*v as f64).powi(2)).sum()
}

fn rms(x: &Stereo) -> f64 {
    (energy(x) / (2 * x.0.len()).max(1) as f64).sqrt()
}

/// a 32-bit float WAV, two channels at `SR`
fn write_wav(path: &Path, x: &Stereo) -> Result<()> {
    let n = x.0.len();
    let data = (n * 2 * 4) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&SR.to_le_bytes());
    out.extend_from_slice(&(SR * 8).to_le_bytes());
    out.extend_from_slice(&8u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for i in 0..n {
        out.extend_from_slice(&x.0[i].to_le_bytes());
        out.extend_from_slice(&x.1[i].to_le_bytes());
    }
    std::fs::write(path, out).with_context(|| format!("writing {}", path.display()))
}

/// the Music Demixing Challenge's SDR of `est` against `reference`, in dB
fn usdr(reference: &Stereo, est: &Stereo) -> f64 {
    let n = reference.0.len().min(est.0.len());
    let (mut num, mut den) = (1e-7f64, 1e-7f64);
    for (r, e) in [(&reference.0, &est.0), (&reference.1, &est.1)] {
        for i in 0..n {
            num += (r[i] as f64).powi(2);
            den += (r[i] as f64 - e[i] as f64).powi(2);
        }
    }
    10.0 * (num / den).log10()
}

fn separator() -> Result<Separator> {
    Separator::load(&earshot::models::default_cache_dir(), true, earshot::models::default_threads())
}

struct Source {
    id: String,
    tags: String,
    half: String,
    window: Stereo,
}

fn prepare(list: &Path, out: &Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let mut sep = separator()?;
    let mut sources = std::fs::File::create(out.join("sources.tsv"))?;
    writeln!(sources, "kind\tid\tvocal_share\tkept\twhy")?;
    let (mut voices, mut music): (Vec<Source>, Vec<Source>) = (Vec::new(), Vec::new());
    for line in std::fs::read_to_string(list)?.lines().filter(|l| !l.trim().is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 7 {
            bail!("a line of {} needs seven fields: {line}", list.display());
        }
        let (kind, id, path, tags, half) = (f[0], f[2], PathBuf::from(f[3]), f[5], f[6]);
        if kind != "acappella" && kind != "instrumental" {
            bail!("a kind of recording neither acappella nor instrumental: {kind}");
        }
        let window = match load(&path).map(|x| loudest(&x)) {
            Ok(Some(w)) => w,
            Ok(None) => {
                writeln!(sources, "{kind}\t{id}\t\tno\tshorter than {} s", WINDOW_S + 1)?;
                continue;
            }
            Err(e) => {
                writeln!(sources, "{kind}\t{id}\t\tno\t{}", format!("{e:#}").replace(['\t', '\n'], " "))?;
                continue;
            }
        };
        let source = Source { id: id.to_string(), tags: tags.to_string(), half: half.to_string(), window };
        if kind == "acappella" {
            writeln!(sources, "{kind}\t{id}\t\tyes\t")?;
            voices.push(source);
            continue;
        }
        let stems = sep.separate_sharing(&source.window, SR, Share::Squares, &mut |_| {})?;
        let all: f64 = stems.iter().map(energy).sum();
        let share = energy(&stems[0]) / all.max(1e-12);
        let kept = share <= 0.10;
        writeln!(sources, "{kind}\t{id}\t{share:.3}\t{}\t", if kept { "yes" } else { "no" })?;
        eprintln!("{kind} {id}: vocals {share:.3}{}", if kept { "" } else { " (left out)" });
        if kept {
            music.push(source);
        }
    }
    let n = voices.len().min(music.len());
    if n < 40 {
        bail!("only {n} pairs: {} voices and {} instrumentals kept", voices.len(), music.len());
    }
    let mut pairs = std::fs::File::create(out.join("pairs.tsv"))?;
    writeln!(pairs, "k\thalf\tacappella\tinstrumental\tr_db\ttags")?;
    let mut rng = 84u64;
    let mut uniform = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 11) as f64 / (1u64 << 53) as f64
    };
    for k in 0..n {
        let r_db = -5.0 + 6.0 * uniform();
        let (v, a) = (&voices[k].window, &music[k].window);
        let gain = (rms(a) / rms(v).max(1e-9)) * 10f64.powf(r_db / 20.0);
        let voc: Stereo =
            (v.0.iter().map(|s| s * gain as f32).collect(), v.1.iter().map(|s| s * gain as f32).collect());
        let mix: Stereo = (
            voc.0.iter().zip(&a.0).map(|(x, y)| x + y).collect(),
            voc.1.iter().zip(&a.1).map(|(x, y)| x + y).collect(),
        );
        let peak = mix.0.iter().chain(&mix.1).fold(0.0f32, |m, s| m.max(s.abs())).max(1e-9);
        let scale = 0.95 / peak;
        let scaled = |x: &Stereo| -> Stereo {
            (x.0.iter().map(|s| s * scale).collect(), x.1.iter().map(|s| s * scale).collect())
        };
        write_wav(&out.join(format!("{k}-mix.wav")), &scaled(&mix))?;
        write_wav(&out.join(format!("{k}-voc.wav")), &scaled(&voc))?;
        write_wav(&out.join(format!("{k}-acc.wav")), &scaled(a))?;
        let (voice, backing) = (&voices[k], &music[k]);
        writeln!(pairs, "{k}\t{}\t{}\t{}\t{r_db:.2}\t{}", voice.half, voice.id, backing.id, voice.tags)?;
    }
    eprintln!("{n} pairs in {}", out.display());
    Ok(())
}

fn run(dir: &Path, share: &str, results: &Path, only: Option<&str>) -> Result<()> {
    let share = match share.split_once(':') {
        None if share == "squares" => Share::Squares,
        Some(("wiener", k)) => Share::Wiener(k.parse().context("wiener:K needs a number of iterations")?),
        _ => bail!("the way of sharing is squares or wiener:K, not {share}"),
    };
    let mut sep = separator()?;
    let mut out = std::fs::File::create(results)?;
    // as `cargo xtask bench compare` reads a run: the metrics' directions first, then a line an item
    let head = serde_json::json!({"better": {"vocals": "higher", "accompaniment": "higher", "seconds": "lower"},
        "primary": ["vocals"], "shown": ["seconds"]});
    writeln!(out, "{head}")?;
    let pairs = std::fs::read_to_string(dir.join("pairs.tsv"))?;
    for line in pairs.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 6 {
            bail!("a line of pairs.tsv needs six fields: {line}");
        }
        let (k, half, r_db, tags) = (f[0], f[1], f[4].parse::<f64>().unwrap_or(0.0), f[5]);
        if only.is_some_and(|h| h != half) {
            continue;
        }
        let mix = load(&dir.join(format!("{k}-mix.wav")))?;
        let (voc, acc) = (load(&dir.join(format!("{k}-voc.wav")))?, load(&dir.join(format!("{k}-acc.wav")))?);
        let t = Instant::now();
        let stems = sep.separate_sharing(&mix, SR, share, &mut |_| {})?;
        let secs = t.elapsed().as_secs_f64();
        let n = mix.0.len();
        let accomp: Stereo = (
            (0..n).map(|i| stems[1].0[i] + stems[2].0[i] + stems[3].0[i]).collect(),
            (0..n).map(|i| stems[1].1[i] + stems[2].1[i] + stems[3].1[i]).collect(),
        );
        let (v, a) = (usdr(&voc, &stems[0]), usdr(&acc, &accomp));
        let tag = |prefix: &str| tags.split(',').find_map(|t| t.strip_prefix(prefix)).unwrap_or("unknown");
        let voice = if tags.contains("female_vocals") {
            "female"
        } else if tags.contains("male_vocals") {
            "male"
        } else {
            "unknown"
        };
        let level = if r_db < -3.0 {
            "quiet"
        } else if r_db < -1.0 {
            "middle"
        } else {
            "loud"
        };
        let round = |x: f64| (x * 1000.0).round() / 1000.0;
        let line = serde_json::json!({"item": format!("{}+{}", f[2], f[3]),
            "slice": {"half": half, "voice": voice, "style": tag("style_"), "level": level},
            "metrics": {"vocals": round(v), "accompaniment": round(a), "seconds": round(secs)}});
        writeln!(out, "{line}")?;
        eprintln!("{k} ({half}): vocals {v:.2} dB, accompaniment {a:.2} dB, {secs:.2} s");
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["prepare", list, out] => prepare(Path::new(list), Path::new(out)),
        ["run", dir, share, results] => run(Path::new(dir), share, Path::new(results), None),
        ["run", dir, share, results, half @ ("tune" | "held-out")] => {
            run(Path::new(dir), share, Path::new(results), Some(half))
        }
        _ => Err(anyhow!(
            "eval_stems prepare SOURCES.tsv OUT | eval_stems run OUT squares|wiener:K RESULTS.jsonl [tune|held-out]"
        )),
    }
}
