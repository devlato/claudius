//! The guitar cabinet's responses (`data/cabs/4x12.json`, `fx::Cab`), measured again from EG-IPT, the Electric Guitar
//! Instrument Playing Techniques dataset (<https://zenodo.org/records/15205644>, CC BY 4.0), which recorded a guitar's
//! direct signal and the mics on its amplifier's 4x12 cabinet at the same moments (dev tool).
//!
//! It fetches what it needs from the dataset's one archive by byte ranges, with curl, into DIR (the archive's paths
//! without their first folder; files already there are not fetched again): the bridge pickup's recordings of 30 picked
//! notes and 10 scratches (drawn by a fixed seed), each as the direct signal (`DI`) and as three mics heard it (`dyn`, an SM57 close; `cond`, a C414 close; `rib`, a ribbon about 24 cm back). For each mic,
//! the response is the Welch cross-spectral estimate H = sum(conj(X) Y) / (sum(|X|^2) + eps) of the mic signal Y on
//! the direct signal X over 32 of the pairs (8192-point Hann frames at 48 kHz, half overlapped; eps a thousandth of the
//! median of sum(|X|^2)), brought back to time from a millisecond before its peak, faded out from 40 to 80 ms, tapered
//! above 7 kHz (where the guitar gives too little to measure and the speaker rolls off), cut to 25 ms with a fade over
//! its second half, and scaled to unit energy. It reports each mic's coherence by band and how near the other 8 pairs'
//! mic signals come to their direct signals through it, and writes the responses as `data/cabs/4x12.json` holds them.
//!
//!   cargo run --release -p ludwie --example cab_responses -- DIR [--out FILE]

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;

use ludwie::dsp::filter::Butter;
use ludwie::rng::Rng;
use realfft::RealFftPlanner;
use realfft::num_complex::Complex;

const RECORD: &str = "https://zenodo.org/api/records/15205644";
const SR: f64 = 48_000.0;
const N: usize = 8192;
const MICS: [(&str, &str); 3] = [("dyn", "sm57"), ("cond", "c414"), ("rib", "ribbon")];

/// the archive, read by byte ranges through curl a megabyte or more at a time, the last of them kept: the zip reader
/// seeks back and forth within an entry's header, and each seek of a `BufReader` would fetch its megabyte again
struct Ranges {
    url: String,
    size: u64,
    pos: u64,
    /// where the last fetch began, and its bytes
    kept: (u64, Vec<u8>),
}

impl Ranges {
    fn new(url: &str, size: u64) -> Self {
        Ranges { url: url.to_string(), size, pos: 0, kept: (0, Vec::new()) }
    }
}

impl Read for Ranges {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.size || buf.is_empty() {
            return Ok(0);
        }
        let held = |(start, bytes): &(u64, Vec<u8>), pos: u64| pos >= *start && pos < start + bytes.len() as u64;
        if !held(&self.kept, self.pos) {
            let end = (self.pos + (buf.len() as u64).max(1 << 20)).min(self.size) - 1;
            let out = Command::new("curl")
                .args(["-fsL", "--retry", "5", "-A", "ludwie-dev", "-r", &format!("{}-{end}", self.pos), &self.url])
                .output()?;
            if !out.status.success() || out.stdout.is_empty() {
                return Err(std::io::Error::other(format!("curl could not fetch bytes {}-{end}", self.pos)));
            }
            self.kept = (self.pos, out.stdout);
        }
        let (start, bytes) = &self.kept;
        let at = (self.pos - start) as usize;
        let n = (bytes.len() - at).min(buf.len());
        buf[..n].copy_from_slice(&bytes[at..at + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Ranges {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.pos = match to {
            SeekFrom::Start(p) => p,
            SeekFrom::Current(d) => self.pos.saturating_add_signed(d),
            SeekFrom::End(d) => self.size.saturating_add_signed(d),
        };
        Ok(self.pos)
    }
}

/// where an entry of the archive is kept in `dir`: its path without the archive's top folder
fn local(dir: &Path, name: &str) -> PathBuf {
    dir.join(name.split_once('/').map_or(name, |(_, rest)| rest))
}

/// the recordings to measure from, fetched into `dir` where they are not there already: the direct signal of 30 picked
/// notes and 10 scratches that all three mics recorded too, as the archive names them
fn fetch(dir: &Path) -> Result<Vec<String>, String> {
    let json = Command::new("curl").args(["-fsL", "-A", "ludwie-dev", RECORD]).output().map_err(|e| e.to_string())?;
    let record: serde_json::Value = serde_json::from_slice(&json.stdout).map_err(|e| format!("the record: {e}"))?;
    let file = &record["files"][0];
    let (url, size) =
        (file["links"]["self"].as_str().unwrap_or_default().to_string(), file["size"].as_u64().unwrap_or(0));
    let open = || zip::ZipArchive::new(Ranges::new(&url, size)).map_err(|e| format!("the archive: {e}"));
    let zip = open()?;
    let names: std::collections::BTreeSet<String> = zip
        .file_names()
        .map(|n| n.map(std::borrow::Cow::into_owned))
        .collect::<Result<_, _>>()
        .map_err(|e| format!("the archive's names: {e}"))?;
    let pick = |technique: &str, count: usize, seed: u64| -> Vec<String> {
        let prefix = format!("EG-IPT/HB-bridge/DI/{technique}/");
        // the notes every mic recorded, in the archive's order, then shuffled by the seed
        let mut di: Vec<String> = names
            .iter()
            .filter(|n| n.starts_with(&prefix) && n.ends_with("_DI.wav"))
            .filter(|n| MICS.iter().all(|(mic, _)| names.contains(&heard_by(n, mic))))
            .cloned()
            .collect();
        Rng::new(seed).shuffle(&mut di);
        di.truncate(count);
        di
    };
    let directs: Vec<String> = pick("ordinario", 30, 1).into_iter().chain(pick("scratch", 10, 2)).collect();
    let wanted: Vec<String> = directs
        .iter()
        .flat_map(|di| std::iter::once(di.clone()).chain(MICS.iter().map(|(mic, _)| heard_by(di, mic))))
        .filter(|name| !local(dir, name).exists())
        .collect();
    // four at a time, each over an archive of its own, as one connection to Zenodo gives a quarter of a megabyte a second
    let share = wanted.len().div_ceil(4).max(1);
    std::thread::scope(|s| {
        let workers: Vec<_> = wanted
            .chunks(share)
            .map(|names| {
                let open = &open;
                s.spawn(move || -> Result<(), String> {
                    let mut zip = open()?;
                    for name in names {
                        let mut entry = zip.by_name(name).map_err(|e| format!("{name}: {e}"))?;
                        let mut bytes = Vec::new();
                        entry.read_to_end(&mut bytes).map_err(|e| format!("{name}: {e}"))?;
                        ludwie::config::write_whole(&local(dir, name), |part| Ok(std::fs::write(part, &bytes)?))
                            .map_err(|e| format!("{e:#}"))?;
                        eprintln!("fetched {name}");
                    }
                    Ok(())
                })
            })
            .collect();
        workers.into_iter().try_for_each(|w| w.join().map_err(|_| "a fetch stopped".to_string())?)
    })?;
    Ok(directs)
}

/// the same note as `mic` heard it
fn heard_by(direct: &str, mic: &str) -> String {
    direct.replace("/DI/", &format!("/{mic}/")).replace("_DI.wav", &format!("_{mic}.wav"))
}

/// a recording's samples at 48 kHz, its channels averaged: low-passed at 20 kHz and every other sample kept where it is
/// at 96 kHz
fn read(path: &Path) -> Result<Vec<f32>, String> {
    let mut wav = hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec = wav.spec();
    let full = (1i64 << (spec.bits_per_sample - 1)) as f32;
    let all: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => wav.samples::<f32>().map(|s| s.unwrap_or(0.0)).collect(),
        hound::SampleFormat::Int => wav.samples::<i32>().map(|s| s.unwrap_or(0) as f32 / full).collect(),
    };
    let ch = spec.channels.max(1) as usize;
    let mono: Vec<f32> = all.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect();
    match spec.sample_rate {
        48_000 => Ok(mono),
        96_000 => {
            let mut lp = Butter::<4>::new(false, 20_000.0, 96_000.0);
            Ok(mono.iter().map(|v| lp.tick(*v)).step_by(2).collect())
        }
        r => Err(format!("{}: {r} Hz, not 48 or 96 kHz", path.display())),
    }
}

/// the summed cross- and auto-spectra of `pairs` (direct, mic) over half-overlapped Hann frames
fn spectra(pairs: &[(Vec<f32>, Vec<f32>)]) -> (Vec<Complex<f64>>, Vec<f64>, Vec<f64>) {
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(N);
    let win: Vec<f64> = (0..N).map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / N as f64).cos()).collect();
    let bins = N / 2 + 1;
    let (mut sxy, mut sxx, mut syy) = (vec![Complex::new(0.0, 0.0); bins], vec![0.0; bins], vec![0.0; bins]);
    let spectrum = |s: &[f32]| -> Vec<Complex<f64>> {
        let mut input: Vec<f64> = s.iter().zip(&win).map(|(v, w)| *v as f64 * w).collect();
        let mut out = fft.make_output_vec();
        fft.process(&mut input, &mut out).expect("a frame's spectrum");
        out
    };
    for (x, y) in pairs {
        let n = x.len().min(y.len());
        for i in (0..n.saturating_sub(N)).step_by(N / 2) {
            let (xs, ys) = (spectrum(&x[i..i + N]), spectrum(&y[i..i + N]));
            for k in 0..bins {
                sxy[k] += xs[k].conj() * ys[k];
                sxx[k] += xs[k].norm_sqr();
                syy[k] += ys[k].norm_sqr();
            }
        }
    }
    (sxy, sxx, syy)
}

/// the response from the spectra (the module's doc says how), at unit energy
fn response(sxy: &[Complex<f64>], sxx: &[f64]) -> Vec<f32> {
    let inverse = RealFftPlanner::<f64>::new().plan_fft_inverse(N);
    let mut sorted = sxx.to_vec();
    sorted.sort_by(f64::total_cmp);
    let eps = 1e-3 * sorted[sorted.len() / 2];
    let to_time = |h: &mut Vec<Complex<f64>>| -> Vec<f64> {
        h[0].im = 0.0;
        h[N / 2].im = 0.0;
        let mut out = inverse.make_output_vec();
        inverse.process(h, &mut out).expect("back to time");
        out.iter().map(|v| v / N as f64).collect()
    };
    let mut h: Vec<Complex<f64>> = sxy.iter().zip(sxx).map(|(c, x)| c / (x + eps)).collect();
    let t = to_time(&mut h);
    let peak = (0..N / 2).max_by(|a, b| t[*a].abs().total_cmp(&t[*b].abs())).unwrap_or(0);
    let start = peak.saturating_sub(48);
    let (fade_from, len) = (1920, 3840);
    let mut cut: Vec<f64> = (0..len)
        .map(|i| {
            let v = t.get(start + i).copied().unwrap_or(0.0);
            if i < fade_from {
                v
            } else {
                v * 0.5 * (1.0 + (std::f64::consts::PI * (i - fade_from) as f64 / (len - fade_from) as f64).cos())
            }
        })
        .collect();
    cut.resize(N, 0.0);
    // tapered above 7 kHz
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(N);
    let mut spec = fft.make_output_vec();
    fft.process(&mut cut, &mut spec).expect("the cut's spectrum");
    for (k, c) in spec.iter_mut().enumerate() {
        let f = k as f64 * SR / N as f64;
        *c /= (1.0 + (f / 7000.0).powi(8)).sqrt();
    }
    let tapered = to_time(&mut spec);
    let keep = 1200;
    let mut ir: Vec<f64> = (0..keep)
        .map(|i| {
            let v = tapered[i];
            if i < keep / 2 {
                v
            } else {
                v * 0.5 * (1.0 + (std::f64::consts::PI * (i - keep / 2) as f64 / (keep / 2) as f64).cos())
            }
        })
        .collect();
    let energy = ir.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
    ir.iter_mut().for_each(|v| *v /= energy);
    ir.iter().map(|v| *v as f32).collect()
}

/// how near a held-out pair's mic signal comes to its direct signal through `ir` (scaled to fit, aligned within 5 ms):
/// the error's power under the signal's, in dB
fn held_out_error(ir: &[f32], (x, y): &(Vec<f32>, Vec<f32>)) -> f64 {
    let n = x.len().min(y.len());
    let yhat = ludwie::dsp::fft::convolve(&x[..n], ir);
    let lag = 240;
    let (a, b) = (lag, n.saturating_sub(lag));
    let dot = |d: isize| -> f64 { (a..b).map(|i| yhat[i] as f64 * y[(i as isize + d) as usize] as f64).sum::<f64>() };
    let best = (-(lag as isize)..=lag as isize).max_by(|p, q| dot(*p).total_cmp(&dot(*q))).unwrap_or(0);
    let yy: f64 = (a..b).map(|i| (y[(i as isize + best) as usize] as f64).powi(2)).sum();
    let hh: f64 = (a..b).map(|i| (yhat[i] as f64).powi(2)).sum();
    let scale = dot(best) / hh.max(1e-20);
    let err: f64 = (a..b).map(|i| (y[(i as isize + best) as usize] as f64 - scale * yhat[i] as f64).powi(2)).sum();
    10.0 * (err / yy.max(1e-20)).log10()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(dir) = args.first().filter(|a| !a.starts_with("--")).map(PathBuf::from) else {
        eprintln!("cab_responses DIR [--out FILE]");
        std::process::exit(2);
    };
    let out = args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let directs = match fetch(&dir) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("cab_responses: {e}");
            std::process::exit(1);
        }
    };
    let mut irs = serde_json::Map::new();
    for (mic, name) in MICS {
        let pairs: Vec<(Vec<f32>, Vec<f32>)> = directs
            .iter()
            .filter_map(|d| Some((read(&local(&dir, d)).ok()?, read(&local(&dir, &heard_by(d, mic))).ok()?)))
            .collect();
        let held: Vec<&(Vec<f32>, Vec<f32>)> = pairs.iter().step_by(5).collect();
        let train: Vec<(Vec<f32>, Vec<f32>)> =
            pairs.iter().enumerate().filter(|(i, _)| i % 5 != 0).map(|(_, p)| p.clone()).collect();
        let (sxy, sxx, syy) = spectra(&train);
        let band = |lo: f64, hi: f64| {
            let mut c: Vec<f64> = (0..sxy.len())
                .filter(|k| (lo..hi).contains(&(*k as f64 * SR / N as f64)))
                .map(|k| sxy[k].norm_sqr() / (sxx[k] * syy[k]).max(1e-30))
                .collect();
            c.sort_by(f64::total_cmp);
            c.get(c.len() / 2).copied().unwrap_or(0.0)
        };
        let ir = response(&sxy, &sxx);
        let mut errors: Vec<f64> = held.iter().map(|p| held_out_error(&ir, p)).collect();
        errors.sort_by(f64::total_cmp);
        println!(
            "{name}: {} pairs measured, {} held out; coherence 80-200 Hz {:.3}, 200-1000 {:.3}, 1-3 kHz {:.3}, 3-5 kHz {:.3}, \
             5-8 kHz {:.3}; held-out error median {:.1} dB",
            train.len(),
            held.len(),
            band(80.0, 200.0),
            band(200.0, 1000.0),
            band(1000.0, 3000.0),
            band(3000.0, 5000.0),
            band(5000.0, 8000.0),
            errors.get(errors.len() / 2).copied().unwrap_or(0.0)
        );
        let rounded: Vec<serde_json::Value> =
            ir.iter().map(|v| serde_json::json!((*v as f64 * 1e7).round() / 1e7)).collect();
        irs.insert(name.to_string(), serde_json::Value::Array(rounded));
    }
    let text = serde_json::to_string(&serde_json::Value::Object(irs)).expect("the responses");
    match out {
        Some(path) => std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
        None => println!("{text}"),
    }
}
