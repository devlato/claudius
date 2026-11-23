//! Stems: a recording apart, as its vocals, its drums, its bass and the rest (`other`), by Deezer's Spleeter (4 stems).
//! Its weights are MIT, as the paper releasing them says (Hennequin et al., JOSS 5(50):2154, 2020), trained on Deezer's
//! own licensed catalogue; the ONNX export (`REPO`, Apache-2.0) is pinned at a revision and each file by its SHA-256.
//!
//! Spleeter works on the magnitudes of the spectrum: for each stem a U-Net estimates the stem's magnitudes from the
//! recording's, up to 16 kHz (1536 of the 2049 bins of a 4096-point frame at 44.1 kHz). The stems then share the
//! recording's bins as Spleeter's own MWF option has them do (`SHARE`): by the multichannel Wiener filter of norbert
//! (MIT), which learns where each stem sits between the two channels and takes it from both, so that a voice in the
//! centre leaves less of itself in the band's stems and takes less of the band (on mixes whose parts are known, the
//! vocals 0.4 dB closer to the voice than by a ratio mask, `baselines/stems-confirm.jsonl`). The stems still add up to
//! the recording. Above 16 kHz each frame's mean ratio mask carries on, by the estimates' squares; and the stems go back
//! into sound by an overlap-add of the frames under the same periodic Hann window.

use std::path::Path;

use anyhow::{Result, anyhow};
use ort::session::Session;
use ort::value::Tensor;
use realfft::RealFftPlanner;
use realfft::num_complex::Complex;

use crate::dsp::resample::resample;
use crate::models::{self, ox};

pub const REPO: &str = "Best-Practice/spleeter-4stems-onnx";
pub const REV: &str = "486643021f18a4d057d282fff1d11b89a30e9887";
/// the stems, in the order `separate` gives them
pub const STEMS: [&str; 4] = ["vocals", "drums", "bass", "other"];
/// each stem's net: the export that models 16 kHz rather than 11
pub const FILES: [&str; 4] = ["vocals.wide.onnx", "drums.wide.onnx", "bass.wide.onnx", "other.wide.onnx"];

/// what the nets were trained on: 44.1 kHz, frames of 4096 a hop of 1024 apart under a periodic Hann window, 512
/// frames to a split, and the first 1536 bins
pub const SR: u32 = 44_100;
const N_FFT: usize = 4096;
const HOP: usize = 1024;
const T: usize = 512;
const F: usize = 1536;
const BINS: usize = N_FFT / 2 + 1;
/// splits through the nets at once: about 24 seconds
const BATCH: usize = 2;

/// How the four stems share each bin of the recording's spectrum, up to 16 kHz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    /// Each channel's bins by the squares of the four estimates: a ratio mask on the recording's own spectrum.
    Squares,
    /// Spleeter's multichannel Wiener filter (its MWF option), norbert's `wiener` with this many iterations of its
    /// expectation-maximization: a mask by the estimates' magnitudes first, then each stem's power and the way it sits
    /// between the two channels (a 2 × 2 covariance a bin) learnt over the batch, and each stem's bins taken from both
    /// channels of the recording by the Wiener gain those give.
    Wiener(usize),
}

/// How ludwie's stems share the recording: the Wiener filter with one iteration, which measured best of one to three
/// on mixes whose parts are known (more iterations took more of the band out with the voice).
pub const SHARE: Share = Share::Wiener(1);

/// a stereo recording, left and right
pub type Stereo = (Vec<f32>, Vec<f32>);

/// What estimates the stems' magnitudes: for `splits` splits of the recording's (`[2, splits, 512, 1536]`, channel
/// first), each stem's of the same shape, in the order of `STEMS`.
pub trait Nets {
    fn estimate(&mut self, magnitudes: &[f32], splits: usize) -> Result<[Vec<f32>; 4]>;
}

/// Spleeter's four nets
pub struct Separator {
    nets: Vec<Session>,
}

impl Separator {
    /// the four nets, from `cache` (downloaded into it first, unless `offline`), on `threads` threads
    pub fn load(cache: &Path, offline: bool, threads: usize) -> Result<Separator> {
        let mut nets = Vec::with_capacity(FILES.len());
        for f in FILES {
            let path = models::fetch(cache, REPO, REV, f, offline)?;
            nets.push(models::session(&path, threads)?);
        }
        Ok(Separator { nets })
    }

    /// whether every net is in `cache`
    pub fn cached(cache: &Path) -> bool {
        FILES.iter().all(|f| models::model_path(cache, REPO, REV, f).is_file())
    }

    /// `x` at `sr` Hz as its four stems (`STEMS`), each as long as it at `sr`, sharing its bins as `SHARE` says;
    /// `progress` hears the share done
    pub fn separate(&mut self, x: &Stereo, sr: u32, progress: &mut dyn FnMut(f64)) -> Result<[Stereo; 4]> {
        separate_with(self, x, sr, progress)
    }

    /// as `separate`, the stems sharing each bin as `share` says
    pub fn separate_sharing(
        &mut self,
        x: &Stereo,
        sr: u32,
        share: Share,
        progress: &mut dyn FnMut(f64),
    ) -> Result<[Stereo; 4]> {
        separate_sharing(self, x, sr, share, progress)
    }
}

impl Nets for Separator {
    fn estimate(&mut self, magnitudes: &[f32], splits: usize) -> Result<[Vec<f32>; 4]> {
        let mut out: Vec<Vec<f32>> = Vec::with_capacity(4);
        for net in &mut self.nets {
            let t = ox(Tensor::from_array(([2, splits, T, F], magnitudes.to_vec())))?;
            let res = ox(net.run(ort::inputs!["x" => t]))?;
            let (_, y) = ox(res["y"].try_extract_tensor::<f32>())?;
            if y.len() != magnitudes.len() {
                return Err(anyhow!("a stem's net gave {} values for {}", y.len(), magnitudes.len()));
            }
            out.push(y.to_vec());
        }
        out.try_into().map_err(|_| anyhow!("four nets"))
    }
}

/// a periodic Hann window, as the nets were trained under (`np.hanning(n + 1)[:-1]`)
fn window() -> Vec<f32> {
    (0..N_FFT).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / N_FFT as f64).cos()) as f32).collect()
}

fn wide(z: Complex<f32>) -> Complex<f64> {
    Complex::new(z.re as f64, z.im as f64)
}

/// norbert's `wiener` (sigsep's norbert, MIT: the multichannel Wiener filter of Nugraha, Liutkus and Vincent, 2016) as
/// Spleeter's MWF option calls it, over `frames` frames of the first `F` bins: `v[k][c]` stem `k`'s estimated
/// magnitudes in channel `c` and `x[c]` the recording's spectrum, each `[frame * F + bin]`. Gives each stem's spectrum
/// in both channels, `[stem][channel][frame * F + bin]`, which add up to the recording's but for the regularization.
fn wiener(
    v: &[[Vec<f32>; 2]; 4],
    x: &[Vec<Complex<f32>>; 2],
    frames: usize,
    iterations: usize,
) -> [[Vec<Complex<f32>>; 2]; 4] {
    let n = frames * F;
    let eps = f32::EPSILON;
    // the recording scaled down for the inversions, and the stems scaled back at the end, as norbert does
    let scale = (x.iter().flatten().map(|z| z.norm()).fold(0.0f32, f32::max) / 10.0).max(1.0);
    let x: [Vec<Complex<f32>>; 2] = std::array::from_fn(|c| x[c].iter().map(|z| z / scale).collect());
    // first each channel's bins shared by the estimates' magnitudes
    let mut y: [[Vec<Complex<f32>>; 2]; 4] = std::array::from_fn(|k| {
        std::array::from_fn(|c| {
            (0..n)
                .map(|i| {
                    let total: f32 = (0..4).map(|q| v[q][c][i]).sum();
                    x[c][i] * (v[k][c][i] / (eps + total))
                })
                .collect()
        })
    });
    let reg = eps.sqrt();
    let mut power = vec![vec![0.0f32; n]; 4];
    for _ in 0..iterations {
        // each stem's power in each bin of each frame, the mean of its two channels', and how it sits between the two
        // channels in each bin over the frames: the sum of y y^H over the sum of the power, a 2 × 2 matrix row by row
        let mut cov = vec![[Complex::<f64>::default(); 4]; 4 * F];
        for k in 0..4 {
            let mut weight = vec![eps as f64; F];
            for i in 0..n {
                let (a, b) = (y[k][0][i], y[k][1][i]);
                let p = (a.norm_sqr() + b.norm_sqr()) / 2.0;
                power[k][i] = p;
                let j = i % F;
                let r = &mut cov[k * F + j];
                r[0] += wide(a * a.conj());
                r[1] += wide(a * b.conj());
                r[2] += wide(b * a.conj());
                r[3] += wide(b * b.conj());
                weight[j] += p as f64;
            }
            for j in 0..F {
                for e in &mut cov[k * F + j] {
                    *e /= weight[j];
                }
            }
        }
        let cov: Vec<[Complex<f32>; 4]> =
            cov.iter().map(|r| r.map(|z| Complex::new(z.re as f32, z.im as f32))).collect();
        // in each bin of each frame, the recording's covariance as the stems model it, inverted, and each stem as its
        // Wiener gain (its power times its covariance times that inverse) takes it from both channels
        for i in 0..n {
            let j = i % F;
            let mut m = [Complex::<f32>::default(); 4];
            for k in 0..4 {
                for (e, me) in m.iter_mut().enumerate() {
                    *me += cov[k * F + j][e] * power[k][i];
                }
            }
            m[0] += reg;
            m[3] += reg;
            let inv_det = Complex::new(1.0, 0.0) / (m[0] * m[3] - m[1] * m[2] + eps);
            let inv = [m[3] * inv_det, -m[1] * inv_det, -m[2] * inv_det, m[0] * inv_det];
            let (x0, x1) = (x[0][i], x[1][i]);
            for k in 0..4 {
                let (r, p) = (&cov[k * F + j], power[k][i]);
                let g = [
                    (r[0] * inv[0] + r[1] * inv[2]) * p,
                    (r[0] * inv[1] + r[1] * inv[3]) * p,
                    (r[2] * inv[0] + r[3] * inv[2]) * p,
                    (r[2] * inv[1] + r[3] * inv[3]) * p,
                ];
                y[k][0][i] = g[0] * x0 + g[1] * x1;
                y[k][1][i] = g[2] * x0 + g[3] * x1;
            }
        }
    }
    for z in y.iter_mut().flatten().flatten() {
        *z *= scale;
    }
    y
}

/// `x` at `sr` Hz as the four stems `nets` estimate, each as long as it at `sr`, sharing its bins as `SHARE` says
/// (`Separator::separate`)
pub fn separate_with(nets: &mut dyn Nets, x: &Stereo, sr: u32, progress: &mut dyn FnMut(f64)) -> Result<[Stereo; 4]> {
    separate_sharing(nets, x, sr, SHARE, progress)
}

/// as `separate_with`, the stems sharing each bin as `share` says
pub fn separate_sharing(
    nets: &mut dyn Nets,
    x: &Stereo,
    sr: u32,
    share: Share,
    progress: &mut dyn FnMut(f64),
) -> Result<[Stereo; 4]> {
    let len = x.0.len();
    let input = [resample(&x.0, sr, SR), resample(&x.1, sr, SR)];
    let n = input[0].len();
    // the frames start a frame less a hop before the recording, so that its first samples are in as many frames as
    // the rest and the overlap-add has the window's whole weight there
    let pad = N_FFT - HOP;
    let frames = (pad + n).div_ceil(HOP).max(1);
    let total = (frames - 1) * HOP + N_FFT;
    let padded: Vec<Vec<f32>> = input
        .iter()
        .map(|c| {
            let mut p = vec![0.0f32; total];
            p[pad..pad + c.len()].copy_from_slice(c);
            p
        })
        .collect();
    let w = window();
    let mut planner = RealFftPlanner::<f32>::new();
    let (fwd, inv) = (planner.plan_fft_forward(N_FFT), planner.plan_fft_inverse(N_FFT));
    let (mut buf, mut sp) = (fwd.make_input_vec(), fwd.make_output_vec());
    let mut out = vec![vec![vec![0.0f32; total]; 2]; 4];
    let mut weight = vec![0.0f32; total];
    let splits = frames.div_ceil(T);
    for b0 in (0..splits).step_by(BATCH) {
        let b1 = (b0 + BATCH).min(splits);
        let s = b1 - b0;
        let (f0, f1) = (b0 * T, (b1 * T).min(frames));
        // these frames' spectra, both channels
        let mut spec = vec![vec![Complex::<f32>::default(); (f1 - f0) * BINS]; 2];
        for (c, ch) in padded.iter().enumerate() {
            for f in f0..f1 {
                let a = f * HOP;
                for (i, v) in buf.iter_mut().enumerate() {
                    *v = ch[a + i] * w[i];
                }
                fwd.process(&mut buf, &mut sp).map_err(|e| anyhow!("{e}"))?;
                spec[c][(f - f0) * BINS..(f - f0 + 1) * BINS].copy_from_slice(&sp);
            }
        }
        // the nets hear the magnitudes of the first bins, silence past the last frame
        let at = |c: usize, f: usize| ((c * s + (f - f0) / T) * T + (f - f0) % T) * F;
        let mut mag = vec![0.0f32; 2 * s * T * F];
        for (c, sc) in spec.iter().enumerate() {
            for f in f0..f1 {
                let (m, z) = (at(c, f), (f - f0) * BINS);
                for j in 0..F {
                    mag[m + j] = sc[z + j].norm();
                }
            }
        }
        let est = nets.estimate(&mag, s)?;
        // by the Wiener filter, each stem's bins up to 16 kHz, both channels: [stem][channel][frame * F + bin]
        let filtered = match share {
            Share::Squares => None,
            Share::Wiener(iterations) => {
                let v: [[Vec<f32>; 2]; 4] = std::array::from_fn(|k| {
                    std::array::from_fn(|c| {
                        (f0..f1).flat_map(|f| est[k][at(c, f)..at(c, f) + F].iter().copied()).collect()
                    })
                });
                let x: [Vec<Complex<f32>>; 2] = std::array::from_fn(|c| {
                    (0..f1 - f0).flat_map(|t| spec[c][t * BINS..t * BINS + F].iter().copied()).collect()
                });
                Some(wiener(&v, &x, f1 - f0, iterations))
            }
        };
        let mut mask = vec![[0.0f32; 4]; F];
        for (c, sc) in spec.iter().enumerate() {
            for f in f0..f1 {
                let (m, z) = (at(c, f), (f - f0) * BINS);
                // each stem's share of a bin, by the squares of the four estimates, which add up to one
                let mut mean = [0.0f32; 4];
                for (j, mj) in mask.iter_mut().enumerate() {
                    let sq: [f32; 4] = std::array::from_fn(|k| est[k][m + j] * est[k][m + j]);
                    let all = sq.iter().sum::<f32>() + 1e-10;
                    for k in 0..4 {
                        mj[k] = (sq[k] + 1e-10 / 4.0) / all;
                        mean[k] += mj[k] / F as f32;
                    }
                }
                let a = f * HOP;
                for (k, stem) in out.iter_mut().enumerate() {
                    for (j, v) in sp.iter_mut().enumerate() {
                        *v = match &filtered {
                            Some(y) if j < F => y[k][c][(f - f0) * F + j],
                            _ => sc[z + j] * if j < F { mask[j][k] } else { mean[k] },
                        };
                    }
                    sp[0].im = 0.0;
                    sp[BINS - 1].im = 0.0;
                    inv.process(&mut sp, &mut buf).map_err(|e| anyhow!("{e}"))?;
                    for (i, v) in buf.iter().enumerate() {
                        stem[c][a + i] += v / N_FFT as f32 * w[i];
                    }
                }
                if c == 0 {
                    for (i, wi) in w.iter().enumerate() {
                        weight[a + i] += wi * wi;
                    }
                }
            }
        }
        progress(b1 as f64 / splits as f64);
    }
    // each sample over the weight the windows gave it, without the pad, and back at `sr`, as long as `x`
    let back = |c: &[f32]| -> Vec<f32> {
        let even: Vec<f32> = (pad..pad + n).map(|i| if weight[i] > 1e-8 { c[i] / weight[i] } else { 0.0 }).collect();
        let mut y = resample(&even, SR, sr);
        y.resize(len, 0.0);
        y
    };
    Ok(std::array::from_fn(|k| (back(&out[k][0]), back(&out[k][1]))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// nets that hear vocals in the bins under 1 kHz, drums above 4 kHz, bass under 200 Hz and the rest between
    struct Bands;

    impl Nets for Bands {
        fn estimate(&mut self, magnitudes: &[f32], _: usize) -> Result<[Vec<f32>; 4]> {
            let hz = |j: usize| j as f64 * SR as f64 / N_FFT as f64;
            let pick = |keep: &dyn Fn(f64) -> bool| -> Vec<f32> {
                magnitudes.iter().enumerate().map(|(i, m)| if keep(hz(i % F)) { *m } else { 0.0 }).collect()
            };
            Ok([
                pick(&|f| (200.0..1000.0).contains(&f)),
                pick(&|f| f >= 4000.0),
                pick(&|f| f < 200.0),
                pick(&|f| (1000.0..4000.0).contains(&f)),
            ])
        }
    }

    #[test]
    fn by_a_ratio_mask_the_stems_add_up_to_the_recording_and_each_holds_what_its_net_heard() {
        // three seconds at 48 kHz: a 100 Hz bass, a 440 Hz voice and a 6 kHz hiss, louder on the left
        let sr = 48_000u32;
        let n = 3 * sr as usize;
        let tone = |f: f64, a: f32, i: usize| a * (std::f64::consts::TAU * f * i as f64 / sr as f64).sin() as f32;
        let l: Vec<f32> = (0..n).map(|i| tone(100.0, 0.3, i) + tone(440.0, 0.3, i) + tone(6000.0, 0.1, i)).collect();
        let r: Vec<f32> = l.iter().map(|v| v * 0.5).collect();
        let mut heard = Vec::new();
        let x = (l.clone(), r.clone());
        let stems = separate_sharing(&mut Bands, &x, sr, Share::Squares, &mut |p| heard.push(p)).unwrap();
        assert_eq!(heard.last().copied(), Some(1.0));
        for (k, (sl, sr_)) in stems.iter().enumerate() {
            assert_eq!((sl.len(), sr_.len()), (n, n), "{}", STEMS[k]);
        }
        // the four add up to the recording (away from its first and last few milliseconds, where resampling rings)
        let edge = 2400;
        let power = |v: &[f32]| v[edge..n - edge].iter().map(|x| (*x as f64).powi(2)).sum::<f64>();
        let sum: Vec<f32> = (0..n).map(|i| stems.iter().map(|s| s.0[i]).sum::<f32>() - l[i]).collect();
        let residual = 10.0 * (power(&sum) / power(&l)).log10();
        assert!(residual < -50.0, "the stems add up to the recording within {residual:.1} dB");
        // each stem holds its band: the voice's 440 Hz in the vocals, the bass's 100 Hz in the bass, the hiss in the drums
        let level = |v: &[f32], f: f64| {
            let (mut c, mut s) = (0.0, 0.0);
            for (i, x) in v.iter().enumerate().take(n - edge).skip(edge) {
                let p = std::f64::consts::TAU * f * i as f64 / sr as f64;
                (c, s) = (c + *x as f64 * p.cos(), s + *x as f64 * p.sin());
            }
            2.0 * (c * c + s * s).sqrt() / (n - 2 * edge) as f64
        };
        let ((voc, _), (drm, _), (bas, _), (oth, _)) = (&stems[0], &stems[1], &stems[2], &stems[3]);
        assert!(level(voc, 440.0) > 0.25 && level(oth, 440.0) < 0.03, "{} {}", level(voc, 440.0), level(oth, 440.0));
        assert!(level(bas, 100.0) > 0.25 && level(voc, 100.0) < 0.03);
        assert!(level(drm, 6000.0) > 0.08 && level(voc, 6000.0) < 0.01);
        // the right channel is its own: half as loud
        assert!((level(&stems[0].1, 440.0) / level(voc, 440.0) - 0.5).abs() < 0.02);
    }

    /// the amplitude of the tone at `f` Hz in `v` at `sr` Hz, away from its first and last `edge` samples
    fn level(v: &[f32], f: f64, sr: u32, edge: usize) -> f64 {
        let n = v.len();
        let (mut c, mut s) = (0.0, 0.0);
        for (i, x) in v.iter().enumerate().take(n - edge).skip(edge) {
            let p = std::f64::consts::TAU * f * i as f64 / sr as f64;
            (c, s) = (c + *x as f64 * p.cos(), s + *x as f64 * p.sin());
        }
        2.0 * (c * c + s * s).sqrt() / (n - 2 * edge) as f64
    }

    #[test]
    fn by_the_wiener_filter_the_stems_still_add_up_and_each_holds_its_band_in_each_channel() {
        let sr = 48_000u32;
        let n = 3 * sr as usize;
        let tone = |f: f64, a: f32, i: usize| a * (std::f64::consts::TAU * f * i as f64 / sr as f64).sin() as f32;
        let l: Vec<f32> = (0..n).map(|i| tone(100.0, 0.3, i) + tone(440.0, 0.3, i) + tone(6000.0, 0.1, i)).collect();
        let r: Vec<f32> = l.iter().map(|v| v * 0.5).collect();
        for iterations in [1, 3] {
            let mut heard = Vec::new();
            let x = (l.clone(), r.clone());
            let stems =
                separate_sharing(&mut Bands, &x, sr, Share::Wiener(iterations), &mut |p| heard.push(p)).unwrap();
            assert_eq!(heard.last().copied(), Some(1.0));
            let edge = 2400;
            let power = |v: &[f32]| v[edge..n - edge].iter().map(|x| (*x as f64).powi(2)).sum::<f64>();
            let sum: Vec<f32> = (0..n).map(|i| stems.iter().map(|s| s.0[i]).sum::<f32>() - l[i]).collect();
            let residual = 10.0 * (power(&sum) / power(&l)).log10();
            assert!(residual < -40.0, "{iterations}: the stems add up to the recording within {residual:.1} dB");
            let ((voc, _), (drm, _), (bas, _), (oth, _)) = (&stems[0], &stems[1], &stems[2], &stems[3]);
            assert!(level(voc, 440.0, sr, edge) > 0.25 && level(oth, 440.0, sr, edge) < 0.03, "{iterations}");
            assert!(level(bas, 100.0, sr, edge) > 0.25 && level(voc, 100.0, sr, edge) < 0.03, "{iterations}");
            assert!(level(drm, 6000.0, sr, edge) > 0.08 && level(voc, 6000.0, sr, edge) < 0.01, "{iterations}");
            let half = level(&stems[0].1, 440.0, sr, edge) / level(voc, 440.0, sr, edge);
            assert!((half - 0.5).abs() < 0.02, "{iterations}: the right channel's voice is {half:.3} of the left's");
        }
    }

    /// nets that hear the right channel as all voice, and the left as half voice and half the rest
    struct Centre;

    impl Nets for Centre {
        fn estimate(&mut self, magnitudes: &[f32], splits: usize) -> Result<[Vec<f32>; 4]> {
            let per = splits * T * F;
            let voice = magnitudes.iter().enumerate().map(|(i, m)| if i < per { m * 0.5 } else { *m }).collect();
            let rest = magnitudes.iter().enumerate().map(|(i, m)| if i < per { m * 0.5 } else { 0.0 }).collect();
            Ok([voice, vec![0.0; magnitudes.len()], vec![0.0; magnitudes.len()], rest])
        }
    }

    #[test]
    fn the_wiener_filter_takes_each_stem_from_where_it_sits_between_the_channels() {
        // a voice at 1 kHz in the centre and a guitar at 1,010 Hz on the left alone, in the same bins: in the left
        // channel the nets cannot tell them apart, but the right channel holds the voice alone
        let sr = 48_000u32;
        let n = 3 * sr as usize;
        let tone = |f: f64, i: usize| 0.3 * (std::f64::consts::TAU * f * i as f64 / sr as f64).sin() as f32;
        let l: Vec<f32> = (0..n).map(|i| tone(1000.0, i) + tone(1010.0, i)).collect();
        let r: Vec<f32> = (0..n).map(|i| tone(1000.0, i)).collect();
        let edge = 2400;
        // how loud the voice is in the rest's left channel, against the voice itself
        let leak = |share: Share| {
            let stems = separate_sharing(&mut Centre, &(l.clone(), r.clone()), sr, share, &mut |_| {}).unwrap();
            20.0 * (level(&stems[3].0, 1000.0, sr, edge) / level(&r, 1000.0, sr, edge)).log10()
        };
        // the ratio mask splits the left channel half and half (-6 dB); only the right channel can tell the filter
        // that the voice is there too, and it takes about 1.3 dB more of it out, with one iteration or three
        let (squares, once, thrice) = (leak(Share::Squares), leak(Share::Wiener(1)), leak(Share::Wiener(3)));
        assert!((-7.0..-5.0).contains(&squares), "the ratio mask leaves the voice at {squares:.1} dB in the rest");
        assert!(once < squares - 1.0, "the Wiener filter leaves it at {once:.1} dB, the ratio mask at {squares:.1}");
        assert!(thrice < squares - 1.0, "three iterations leave it at {thrice:.1} dB, the ratio mask at {squares:.1}");
    }
}
