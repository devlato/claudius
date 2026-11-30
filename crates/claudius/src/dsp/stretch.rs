//! Time-stretching and pitch-shifting, in Rust: a port of Signalsmith Stretch 1.3.1 (MIT, Geraint Luff / Signalsmith
//! Audio Ltd, 2022) and of the self-normalising STFT of its `linear` library, so that the browser, which cannot build
//! the C++, stretches a recording as the app does (design 0002: what is written in another language is ported to Rust
//! before it is used).
//!
//! It is a phase vocoder that keeps the phase relations between neighbouring frequencies as well as through time: each
//! band's phase is predicted from the band itself a hop before and from its neighbours above and below, so that a
//! transient stays sharp and a tone stays clean. Spectral peaks are found to move the frequencies for a transpose, and
//! a formant envelope can be kept where it was (a voice moved into another key keeps its throat). Only the plain
//! computation is ported (a block processed whole as it comes, as the app uses it), not the C++ option of spreading a
//! block's work over the samples of the next.
//!
//! The FFT is the "modified" real FFT of the C++ (each bin half a bin up, so that a real signal's spectrum has no lone
//! DC or Nyquist bin), done here as a complex FFT of the frame twisted by half a bin.

use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

type C = Complex<f32>;

const NOISE_FLOOR: f32 = 1e-15;
/// how far a block is stretched before the phases of its bands are spread at random, so that a long stretch does not
/// ring as a metallic comb
const MAX_CLEAN_STRETCH: f32 = 2.0;
const ALMOST_ZERO: f32 = 1e-30;

fn norm(c: C) -> f32 {
    c.re * c.re + c.im * c.im
}

/// `a` times the conjugate of `b`
fn mul_conj(a: C, b: C) -> C {
    C::new(b.re * a.re + b.im * a.im, b.re * a.im - b.im * a.re)
}

/// the size of FFT the C++ uses for `size`: a power of two times 1 to 8, never 7
fn fast_size_above(size: usize) -> usize {
    let mut pow2 = 1;
    while pow2 < 16 && pow2 < size {
        pow2 *= 2;
    }
    while pow2 * 8 < size {
        pow2 *= 2;
    }
    let mut multiple = size.div_ceil(pow2);
    if multiple == 7 {
        multiple += 1;
    }
    multiple * pow2
}

/// The modified real FFT: `n` real samples to `n / 2` complex bins at half-integer frequencies, unnormalised (a
/// round trip gives the input times `n`), as the C++ `RealFFT<Sample, false, true>`.
struct HalfBinFft {
    n: usize,
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    /// e^(-iπk/n): the half-bin twist
    twist: Vec<C>,
    buffer: Vec<C>,
    scratch: Vec<C>,
}

impl HalfBinFft {
    fn new(n: usize) -> HalfBinFft {
        let mut planner = FftPlanner::new();
        let forward = planner.plan_fft_forward(n);
        let inverse = planner.plan_fft_inverse(n);
        let twist = (0..n).map(|k| C::from_polar(1.0, -std::f32::consts::PI * k as f32 / n as f32)).collect();
        let scratch_len = forward.get_inplace_scratch_len().max(inverse.get_inplace_scratch_len());
        HalfBinFft {
            n,
            forward,
            inverse,
            twist,
            buffer: vec![C::default(); n],
            scratch: vec![C::default(); scratch_len],
        }
    }

    fn fft(&mut self, time: &[f32], freq: &mut [C]) {
        for (k, b) in self.buffer.iter_mut().enumerate() {
            *b = self.twist[k] * time[k];
        }
        self.forward.process_with_scratch(&mut self.buffer, &mut self.scratch);
        freq[..self.n / 2].copy_from_slice(&self.buffer[..self.n / 2]);
    }

    /// the real signal of the bins `freq` (each with its mirror, the conjugate, in the upper half), times `n`
    fn ifft(&mut self, freq: &[C], time: &mut [f32]) {
        let h = self.n / 2;
        for k in 0..h {
            self.buffer[k] = freq[k];
            self.buffer[self.n - 1 - k] = freq[k].conj();
        }
        self.inverse.process_with_scratch(&mut self.buffer, &mut self.scratch);
        for (k, t) in time.iter_mut().enumerate().take(self.n) {
            // undo the twist: e^(+iπk/n), the conjugate of the forward's
            *t = (self.buffer[k] * self.twist[k].conj()).re;
        }
    }
}

/// a Kaiser window's value: the series of the zeroth-order modified Bessel function, to a ten-thousandth
fn bessel0(x: f64) -> f64 {
    let (mut result, mut term, mut m) = (0.0, 1.0, 0.0);
    while term > 1e-4 {
        result += term;
        m += 1.0;
        term *= (x * x) / (4.0 * m * m);
    }
    result
}

/// the Kaiser window of `size` for a block `bandwidth` intervals long, with the C++'s heuristic for the best beta
fn kaiser(bandwidth: f64, size: usize) -> Vec<f32> {
    let bw = bandwidth + 8.0 / ((bandwidth + 3.0) * (bandwidth + 3.0)) + 0.25 * (3.0 - bandwidth).max(0.0);
    let bw = bw.max(2.0);
    let beta = (bw * bw * 0.25 - 1.0).sqrt() * std::f64::consts::PI;
    let inv_b0 = 1.0 / bessel0(beta);
    (0..size)
        .map(|i| {
            let r = (2 * i + 1) as f64 / size as f64 - 1.0;
            (bessel0(beta * (1.0 - r * r).sqrt()) * inv_b0) as f32
        })
        .collect()
}

/// The self-normalising STFT, as `signalsmith::linear::DynamicSTFT<Sample, false, true>`: input and output rings, a
/// frame analysed from the input's past, a frame added into the output under the synthesis window, and the output read
/// divided by the sum of the windows' products laid there, so that it has the gain of the input whatever the hops.
struct Stft {
    channels: usize,
    block: usize,
    fft_samples: usize,
    bins: usize,
    interval: usize,
    input_len: usize,
    in_pos: usize,
    in_buf: Vec<f32>,
    out_pos: usize,
    out_buf: Vec<f32>,
    products: Vec<f32>,
    spectrum: Vec<C>,
    time: Vec<f32>,
    analysis_window: Vec<f32>,
    synthesis_window: Vec<f32>,
    analysis_offset: usize,
    synthesis_offset: usize,
    fft: HalfBinFft,
}

impl Stft {
    fn new(channels: usize, block: usize, extra_history: usize) -> Stft {
        // the C++: fft.fastSizeAbove((block + 1) / 2) * 2, where RealFFT::fastSizeAbove(s) is
        // ComplexFFT::fastSizeAbove((s + 1) / 2) * 2
        let fft_samples = fast_size_above(block.div_ceil(2).div_ceil(2)) * 4;
        let input_len = block + extra_history;
        Stft {
            channels,
            block,
            fft_samples,
            bins: fft_samples / 2,
            interval: block / 4,
            input_len,
            in_pos: block,
            in_buf: vec![0.0; input_len * channels],
            out_pos: 0,
            out_buf: vec![0.0; block * channels],
            products: vec![0.0; block],
            spectrum: vec![C::default(); fft_samples / 2 * channels],
            time: vec![0.0; fft_samples],
            analysis_window: vec![1.0; block],
            synthesis_window: vec![1.0; block],
            analysis_offset: block / 2,
            synthesis_offset: block / 2,
            fft: HalfBinFft::new(fft_samples),
        }
    }

    /// the hop between frames, and the Kaiser windows for it, made to reconstruct perfectly
    fn set_interval(&mut self, interval: usize) {
        self.interval = interval;
        self.analysis_offset = self.block / 2;
        self.synthesis_offset = self.block / 2;
        let mut w = kaiser(self.block as f64 / interval as f64, self.block);
        for i in 0..interval {
            let sum2: f64 = (i..self.block).step_by(interval).map(|j| (w[j] as f64) * (w[j] as f64)).sum();
            let factor = 1.0 / sum2.sqrt();
            for j in (i..self.block).step_by(interval) {
                w[j] = (w[j] as f64 * factor) as f32;
            }
        }
        self.synthesis_window = w.clone();
        self.analysis_window = w;
    }

    fn analysis_latency(&self) -> usize {
        self.block - self.analysis_offset
    }

    fn synthesis_latency(&self) -> usize {
        self.synthesis_offset
    }

    fn bin_to_freq(&self, b: f32) -> f32 {
        (b + 0.5) / self.fft_samples as f32
    }

    fn freq_to_bin(&self, f: f32) -> f32 {
        f * self.fft_samples as f32 - 0.5
    }

    fn reset(&mut self, product_weight: f32) {
        self.in_pos = self.block;
        self.out_pos = 0;
        self.in_buf.iter_mut().for_each(|v| *v = 0.0);
        self.out_buf.iter_mut().for_each(|v| *v = 0.0);
        self.spectrum.iter_mut().for_each(|v| *v = C::default());
        self.products.iter_mut().for_each(|v| *v = 0.0);
        self.add_window_product();
        for i in (0..self.block.saturating_sub(self.interval)).rev() {
            self.products[i] += self.products[i + self.interval];
        }
        for v in &mut self.products {
            *v = *v * product_weight + ALMOST_ZERO;
        }
        self.move_output(self.interval);
    }

    fn write_input(&mut self, channel: usize, data: &[f32]) {
        let base = channel * self.input_len;
        for (i, &v) in data.iter().enumerate() {
            self.in_buf[base + (self.in_pos + i) % self.input_len] = v;
        }
    }

    fn move_input(&mut self, samples: usize) {
        self.in_pos = (self.in_pos + samples) % self.input_len;
    }

    fn finish_output(&mut self, strength: f32) {
        let mut max = 0.0f32;
        for i in 0..self.block {
            let idx = (self.out_pos + i) % self.block;
            let wp = &mut self.products[idx];
            max = max.max(*wp);
            *wp += (max - *wp) * strength;
        }
    }

    fn read_output(&self, channel: usize, offset: usize, out: &mut [f32]) {
        let base = channel * self.block;
        for (i, o) in out.iter_mut().enumerate() {
            let idx = (self.out_pos + offset + i) % self.block;
            *o = self.out_buf[base + idx] / self.products[idx];
        }
    }

    fn move_output(&mut self, samples: usize) {
        for i in 0..samples {
            let idx = (self.out_pos + i) % self.block;
            for c in 0..self.channels {
                self.out_buf[c * self.block + idx] = 0.0;
            }
            self.products[idx] = ALMOST_ZERO;
        }
        self.out_pos = (self.out_pos + samples) % self.block;
    }

    fn spectrum(&mut self, channel: usize) -> &mut [C] {
        &mut self.spectrum[channel * self.bins..(channel + 1) * self.bins]
    }

    /// channel `channel`'s frame `samples_in_past` before the input's end, windowed and analysed into its spectrum
    fn analyse(&mut self, channel: usize, samples_in_past: usize) {
        let offset_pos = (self.input_len * 2 + self.in_pos - self.block - samples_in_past) % self.input_len;
        let base = channel * self.input_len;
        let (fft, off) = (self.fft_samples, self.analysis_offset);
        for i in 0..self.block {
            let v = self.in_buf[base + (offset_pos + i) % self.input_len];
            if i < off {
                // the window's first half wraps to the frame's end, negated: half a bin up, the frame is anti-periodic
                self.time[i + fft - off] = -self.analysis_window[i] * v;
            } else {
                self.time[i - off] = self.analysis_window[i] * v;
            }
        }
        for i in (self.block - off)..(fft - off) {
            self.time[i] = 0.0;
        }
        let bins = self.bins;
        let mut spectrum = std::mem::take(&mut self.spectrum);
        self.fft.fft(&self.time, &mut spectrum[channel * bins..(channel + 1) * bins]);
        self.spectrum = spectrum;
    }

    /// the gain a pure analysis and synthesis of this frame would give, laid into the output's window products
    fn add_window_product(&mut self) {
        let fft = self.fft_samples as f32;
        for i in 0..self.block {
            let idx = (self.out_pos + i) % self.block;
            self.products[idx] += self.analysis_window[i] * self.synthesis_window[i] * fft;
        }
    }

    /// every channel's spectrum turned back into a frame and added into the output under the synthesis window
    fn synthesise(&mut self) {
        self.add_window_product();
        let (fft, off, bins) = (self.fft_samples, self.synthesis_offset, self.bins);
        for c in 0..self.channels {
            let spectrum = std::mem::take(&mut self.spectrum);
            self.fft.ifft(&spectrum[c * bins..(c + 1) * bins], &mut self.time);
            self.spectrum = spectrum;
            let base = c * self.block;
            for i in 0..self.block {
                let idx = base + (self.out_pos + i) % self.block;
                self.out_buf[idx] += if i < off {
                    self.time[i + fft - off] * -self.synthesis_window[i]
                } else {
                    self.time[i - off] * self.synthesis_window[i]
                };
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Band {
    input: C,
    prev_input: C,
    output: C,
    input_energy: f32,
}

#[derive(Clone, Copy, Default)]
struct Prediction {
    energy: f32,
    input: C,
}

impl Prediction {
    fn make_output(&self, mut phase: C) -> C {
        let mut phase_norm = norm(phase);
        if phase_norm <= NOISE_FLOOR {
            phase = self.input;
            phase_norm = norm(self.input) + NOISE_FLOOR;
        }
        phase * (self.energy / phase_norm).sqrt()
    }
}

#[derive(Clone, Copy)]
struct Peak {
    input: f32,
    output: f32,
}

#[derive(Clone, Copy, Default)]
struct MapPoint {
    input_bin: f32,
    freq_grad: f32,
}

/// the random spread of a long stretch's phases: a small generator of its own, seeded, so a render is the same twice
struct Random(u64);

impl Random {
    fn uniform(&mut self, lo: f32, hi: f32) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        lo + (hi - lo) * ((self.0 >> 40) as f32 / (1u64 << 24) as f32)
    }
}

/// The stretcher, channel by channel (`Stretch` below takes interleaved audio, as the C++ binding does).
struct Engine {
    stft: Stft,
    channels: usize,
    bands: usize,
    buffer: Vec<f32>,
    channel_bands: Vec<Band>,
    predictions: Vec<Prediction>,
    peaks: Vec<Peak>,
    energy: Vec<f32>,
    smoothed: Vec<f32>,
    output_map: Vec<MapPoint>,
    formant_metric: Vec<f32>,
    random: Random,
    samples_since_last: usize,
    prev_input_offset: isize,
    did_seek: bool,
    seek_time_factor: f32,
    silence_counter: usize,
    silence_first: bool,
    freq_multiplier: f32,
    freq_tonality_limit: f32,
    formant_compensation: bool,
    formant_multiplier: f32,
    inv_formant_multiplier: f32,
    formant_base_freq: f32,
    freq_estimate: f32,
    freq_estimate_weighted: f32,
    freq_estimate_weight: f32,
}

impl Engine {
    fn new(channels: usize, block: usize, interval: usize) -> Engine {
        let mut stft = Stft::new(channels, block, interval + 1);
        stft.set_interval(interval);
        stft.reset(0.1);
        let bands = stft.bins;
        Engine {
            stft,
            channels,
            bands,
            buffer: Vec::with_capacity(block + interval),
            channel_bands: vec![Band::default(); bands * channels],
            predictions: vec![Prediction::default(); bands * channels],
            peaks: Vec::with_capacity(bands / 2),
            energy: vec![0.0; bands],
            smoothed: vec![0.0; bands],
            output_map: vec![MapPoint::default(); bands],
            formant_metric: vec![0.0; bands + 2],
            random: Random(0x9e37_79b9_7f4a_7c15),
            samples_since_last: usize::MAX,
            prev_input_offset: -1,
            did_seek: false,
            seek_time_factor: 1.0,
            silence_counter: 0,
            silence_first: true,
            freq_multiplier: 1.0,
            freq_tonality_limit: 0.5,
            formant_compensation: false,
            formant_multiplier: 1.0,
            inv_formant_multiplier: 1.0,
            formant_base_freq: 0.0,
            freq_estimate: 0.0,
            freq_estimate_weighted: 0.0,
            freq_estimate_weight: 0.0,
        }
    }

    fn input_latency(&self) -> usize {
        self.stft.analysis_latency()
    }

    fn output_latency(&self) -> usize {
        self.stft.synthesis_latency()
    }

    fn set_transpose_factor(&mut self, multiplier: f32, tonality_limit: f32) {
        self.freq_multiplier = multiplier;
        self.freq_tonality_limit = if tonality_limit > 0.0 { tonality_limit / multiplier.sqrt() } else { 1.0 };
    }

    fn set_formant_factor(&mut self, multiplier: f32, compensate_pitch: bool) {
        self.formant_multiplier = multiplier;
        self.inv_formant_multiplier = 1.0 / multiplier;
        self.formant_compensation = compensate_pitch;
    }

    fn band(&self, channel: usize, index: isize) -> Band {
        if index < 0 || index >= self.bands as isize {
            return Band::default();
        }
        self.channel_bands[channel * self.bands + index as usize]
    }

    fn fractional<T: Copy + std::ops::Add<Output = T> + std::ops::Sub<Output = T> + std::ops::Mul<f32, Output = T>>(
        &self,
        channel: usize,
        index: f32,
        get: impl Fn(&Band) -> T,
    ) -> T {
        let low = index.floor();
        let frac = index - low;
        let (a, b) = (get(&self.band(channel, low as isize)), get(&self.band(channel, low as isize + 1)));
        a + (b - a) * frac
    }

    /// pre-roll: input before what is processed, which positions the stretch without counting towards its speed
    fn seek(&mut self, inputs: &[&[f32]], playback_rate: f64) {
        let n = self.stft.block + self.stft.interval;
        let samples = inputs.first().map_or(0, |c| c.len());
        let start = samples.saturating_sub(n);
        let pad = n + start - samples;
        let mut total = 0.0f32;
        let mut tmp = vec![0.0f32; n];
        for (c, input) in inputs.iter().enumerate() {
            for i in start..samples {
                let s = input[i];
                total += s * s;
                tmp[i - start + pad] = s;
            }
            self.stft.write_input(c, &tmp);
        }
        self.stft.move_input(n);
        if total >= NOISE_FLOOR {
            self.silence_counter = 0;
            self.silence_first = true;
        }
        self.did_seek = true;
        let interval = self.stft.interval as f64;
        self.seek_time_factor =
            if playback_rate * interval > 1.0 { (1.0 / playback_rate) as f32 } else { interval as f32 };
    }

    /// `inputs` (each channel `input_samples` long, read through `sample`) stretched into `outputs`
    fn process(&mut self, input: &dyn Fn(usize, usize) -> f32, input_samples: usize, outputs: &mut [&mut [f32]]) {
        let output_samples = outputs.first().map_or(0, |o| o.len());
        let mut prev_copied = 0usize;
        let interval = self.stft.interval;
        let block = self.stft.block;
        let mut copy_input = |engine: &mut Engine, to: usize| {
            let length = (block + interval).min(to.saturating_sub(prev_copied));
            let offset = to - length;
            for c in 0..engine.channels {
                engine.buffer.clear();
                engine.buffer.extend((0..length).map(|i| input(c, i + offset)));
                let data = std::mem::take(&mut engine.buffer);
                engine.stft.write_input(c, &data);
                engine.buffer = data;
            }
            engine.stft.move_input(length);
            prev_copied = to;
        };

        let mut total = 0.0f32;
        for c in 0..self.channels {
            for i in 0..input_samples {
                let s = input(c, i);
                total += s * s;
            }
        }
        if total < NOISE_FLOOR {
            if self.silence_counter >= 2 * block {
                if self.silence_first {
                    self.silence_first = false;
                    self.samples_since_last = usize::MAX;
                    for b in &mut self.channel_bands {
                        b.input = C::default();
                        b.prev_input = C::default();
                        b.output = C::default();
                        b.input_energy = 0.0;
                    }
                }
                for (c, out) in outputs.iter_mut().enumerate() {
                    for (i, o) in out.iter_mut().enumerate() {
                        *o = if input_samples > 0 { input(c, i % input_samples) } else { 0.0 };
                    }
                }
                copy_input(self, input_samples);
                return;
            }
            self.silence_counter += input_samples;
        } else {
            self.silence_counter = 0;
            self.silence_first = true;
        }

        for output_index in 0..output_samples {
            if self.samples_since_last >= interval {
                self.samples_since_last = 0;
                // time to process a spectrum: where in the input it comes from
                let input_offset =
                    (output_index as f32 * input_samples as f32 / output_samples as f32).round() as isize;
                let input_interval = input_offset - self.prev_input_offset;
                self.prev_input_offset = input_offset;
                copy_input(self, input_offset.max(0) as usize);

                let new_spectrum = self.did_seek || input_interval > 0;
                let mapped = self.freq_multiplier != 1.0;
                let formants = self.formant_multiplier != 1.0 || (self.formant_compensation && mapped);
                let time_factor = if self.did_seek {
                    self.seek_time_factor
                } else {
                    interval as f32 / (input_interval.max(1) as f32)
                };
                let reanalyse_prev = self.did_seek || (input_interval - interval as isize).abs() > 1;
                self.did_seek = false;

                if new_spectrum {
                    if reanalyse_prev {
                        // the input an interval before, analysed again: the phase vocoder's previous frame
                        for c in 0..self.channels {
                            self.stft.analyse(c, interval);
                        }
                        for c in 0..self.channels {
                            for b in 0..self.bands {
                                let v = self.stft.spectrum(c)[b];
                                self.channel_bands[c * self.bands + b].prev_input = v;
                            }
                        }
                    }
                    for c in 0..self.channels {
                        self.stft.analyse(c, 0);
                    }
                    for c in 0..self.channels {
                        for b in 0..self.bands {
                            let v = self.stft.spectrum(c)[b];
                            self.channel_bands[c * self.bands + b].input = v;
                        }
                    }
                }
                self.process_spectrum(new_spectrum, mapped, formants, time_factor);
                for c in 0..self.channels {
                    for b in 0..self.bands {
                        let v = self.channel_bands[c * self.bands + b].output;
                        self.stft.spectrum(c)[b] = v;
                    }
                }
                self.stft.synthesise();
            }
            self.samples_since_last += 1;
            for (c, out) in outputs.iter_mut().enumerate() {
                let mut v = [0.0f32];
                self.stft.read_output(c, 0, &mut v);
                out[output_index] = v[0];
            }
            self.stft.move_output(1);
        }
        copy_input(self, input_samples);
        self.prev_input_offset -= input_samples as isize;
    }

    fn process_spectrum(&mut self, new_spectrum: bool, mapped: bool, formants: bool, time_factor: f32) {
        let interval = self.stft.interval as f32;
        let smoothing_bins = self.stft.fft_samples as f32 / interval;
        let long_vertical_step = smoothing_bins.round() as isize;
        let time_factor = time_factor.max(1.0 / MAX_CLEAN_STRETCH);
        let random_time_factor = time_factor > MAX_CLEAN_STRETCH;
        let random_lo = MAX_CLEAN_STRETCH * 2.0 * (random_time_factor as u8 as f32) - time_factor;
        let bands = self.bands;

        if new_spectrum {
            // the previous output and input turned forward by a hop, band by band, as a steady tone would turn
            let tau = std::f32::consts::TAU;
            let freq_step = self.stft.bin_to_freq(1.0) - self.stft.bin_to_freq(0.0);
            for c in 0..self.channels {
                let mut rot = C::from_polar(1.0, self.stft.bin_to_freq(0.0) * interval * tau);
                let rot_step = C::from_polar(1.0, freq_step * interval * tau);
                for b in 0..bands {
                    let bin = &mut self.channel_bands[c * bands + b];
                    bin.output *= rot;
                    bin.prev_input *= rot;
                    rot *= rot_step;
                }
            }
        }
        if mapped {
            self.smooth_energy(smoothing_bins);
            self.find_peaks();
            self.update_output_map();
        } else {
            for b in &mut self.channel_bands {
                b.input_energy = norm(b.input);
            }
            for (b, m) in self.output_map.iter_mut().enumerate() {
                *m = MapPoint { input_bin: b as f32, freq_grad: 1.0 };
            }
        }
        if formants {
            self.update_formants();
        }
        // the phase vocoder's first prediction: each band's output turned on by how its input turned since the last
        for c in 0..self.channels {
            for b in 0..bands {
                let map = self.output_map[b];
                let prev_energy = self.predictions[c * bands + b].energy;
                let energy = self.fractional(c, map.input_bin, |x| x.input_energy) * map.freq_grad.max(0.0);
                let input = self.fractional(c, map.input_bin, |x| x.input);
                let prev_input = self.fractional(c, map.input_bin, |x| x.prev_input);
                self.predictions[c * bands + b] = Prediction { energy, input };
                let freq_twist = mul_conj(input, prev_input);
                let out = &mut self.channel_bands[c * bands + b];
                let phase = out.output * freq_twist;
                out.output = phase / (prev_energy.max(energy) + NOISE_FLOOR);
            }
        }
        // then each band again from its neighbours below and above, in the channel where it is loudest; the other
        // channels keep their phase relation to it
        for b in 0..bands {
            let mut max_channel = 0;
            let mut max_energy = self.predictions[b].energy;
            for c in 1..self.channels {
                let e = self.predictions[c * bands + b].energy;
                if e > max_energy {
                    max_channel = c;
                    max_energy = e;
                }
            }
            let mc = max_channel;
            let prediction = self.predictions[mc * bands + b];
            let map = self.output_map[b];
            let mut phase = C::default();
            let bi = b as isize;
            if b > 0 {
                let tf = if random_time_factor { self.random.uniform(random_lo, time_factor) } else { time_factor };
                let down_input = self.fractional(mc, map.input_bin - tf, |x| x.input);
                let short_twist = mul_conj(prediction.input, down_input);
                phase += self.channel_bands[mc * bands + b - 1].output * short_twist;
                if bi >= long_vertical_step {
                    let long_down = self.fractional(mc, map.input_bin - long_vertical_step as f32 * tf, |x| x.input);
                    let long_twist = mul_conj(prediction.input, long_down);
                    phase += self.channel_bands[mc * bands + b - long_vertical_step as usize].output * long_twist;
                }
            }
            if b + 1 < bands {
                let up_prediction = self.predictions[mc * bands + b + 1];
                let up_map = self.output_map[b + 1];
                let tf = if random_time_factor { self.random.uniform(random_lo, time_factor) } else { time_factor };
                let down_input = self.fractional(mc, up_map.input_bin - tf, |x| x.input);
                let short_twist = mul_conj(up_prediction.input, down_input);
                phase += mul_conj(self.channel_bands[mc * bands + b + 1].output, short_twist);
                if bi < bands as isize - long_vertical_step {
                    let step = long_vertical_step as usize;
                    let long_up_prediction = self.predictions[mc * bands + b + step];
                    let long_up_map = self.output_map[b + step];
                    let long_down =
                        self.fractional(mc, long_up_map.input_bin - long_vertical_step as f32 * tf, |x| x.input);
                    let long_twist = mul_conj(long_up_prediction.input, long_down);
                    phase += mul_conj(self.channel_bands[mc * bands + b + step].output, long_twist);
                }
            }
            let output = prediction.make_output(phase);
            self.channel_bands[mc * bands + b].output = output;
            for c in 0..self.channels {
                if c != mc {
                    let cp = self.predictions[c * bands + b];
                    let channel_twist = mul_conj(cp.input, prediction.input);
                    let channel_phase = output * channel_twist;
                    self.channel_bands[c * bands + b].output = cp.make_output(channel_phase);
                }
            }
        }
        if new_spectrum {
            for bin in &mut self.channel_bands {
                bin.prev_input = bin.input;
            }
        }
    }

    /// the spectrum's energy across the channels, and that smoothed across frequency, down and up twice over
    fn smooth_energy(&mut self, smoothing_bins: f32) {
        let slew = 1.0 / (1.0 + smoothing_bins * 0.5);
        let bands = self.bands;
        self.energy.iter_mut().for_each(|e| *e = 0.0);
        for c in 0..self.channels {
            for b in 0..bands {
                let bin = &mut self.channel_bands[c * bands + b];
                let e = norm(bin.input);
                bin.input_energy = e;
                self.energy[b] += e;
            }
        }
        self.smoothed.copy_from_slice(&self.energy);
        let mut e = 0.0f32;
        for _ in 0..2 {
            for b in (0..bands).rev() {
                e += (self.smoothed[b] - e) * slew;
                self.smoothed[b] = e;
            }
            for b in 0..bands {
                e += (self.smoothed[b] - e) * slew;
                self.smoothed[b] = e;
            }
        }
    }

    fn map_freq(&self, freq: f32) -> f32 {
        if freq > self.freq_tonality_limit {
            freq + (self.freq_multiplier - 1.0) * self.freq_tonality_limit
        } else {
            freq * self.freq_multiplier
        }
    }

    /// the spectrum's peaks, each where its run of bands above the smoothed energy has its centre of energy
    fn find_peaks(&mut self) {
        self.peaks.clear();
        let mut start = 0;
        while start < self.bands {
            if self.energy[start] > self.smoothed[start] {
                let mut end = start;
                let (mut band_sum, mut energy_sum) = (0.0f32, 0.0f32);
                while end < self.bands && self.energy[end] > self.smoothed[end] {
                    band_sum += end as f32 * self.energy[end];
                    energy_sum += self.energy[end];
                    end += 1;
                }
                let avg_band = band_sum / energy_sum;
                let avg_freq = self.stft.bin_to_freq(avg_band);
                let output = self.stft.freq_to_bin(self.map_freq(avg_freq));
                self.peaks.push(Peak { input: avg_band, output });
                start = end;
            }
            start += 1;
        }
    }

    /// for each output band, the input band it comes from, the peaks moved and the bands between them eased along
    fn update_output_map(&mut self) {
        let bands = self.bands;
        if self.peaks.is_empty() {
            for (b, m) in self.output_map.iter_mut().enumerate() {
                *m = MapPoint { input_bin: b as f32, freq_grad: 1.0 };
            }
            return;
        }
        let first = self.peaks[0];
        let bottom_offset = first.input - first.output;
        for b in 0..bands.min(first.output.ceil().max(0.0) as usize) {
            self.output_map[b] = MapPoint { input_bin: b as f32 + bottom_offset, freq_grad: 1.0 };
        }
        for p in 1..self.peaks.len() {
            let (prev, next) = (self.peaks[p - 1], self.peaks[p]);
            let range_scale = 1.0 / (next.output - prev.output);
            let out_offset = prev.input - prev.output;
            let out_scale = next.input - next.output - prev.input + prev.output;
            let grad_scale = out_scale * range_scale;
            let start = prev.output.ceil().max(0.0) as usize;
            let end = (next.output.ceil().max(0.0) as usize).min(bands);
            for b in start..end {
                let r = (b as f32 - prev.output) * range_scale;
                let h = r * r * (3.0 - 2.0 * r);
                let grad_h = 6.0 * r * (1.0 - r);
                self.output_map[b] =
                    MapPoint { input_bin: b as f32 + out_offset + h * out_scale, freq_grad: 1.0 + grad_h * grad_scale };
            }
        }
        let last = *self.peaks.last().expect("peaks");
        let top_offset = last.input - last.output;
        for b in (last.output.max(0.0) as usize)..bands {
            self.output_map[b] = MapPoint { input_bin: b as f32 + top_offset, freq_grad: 1.0 };
        }
    }

    fn inv_map_formant(&self, freq: f32) -> f32 {
        if freq * self.inv_formant_multiplier > self.freq_tonality_limit {
            freq + (1.0 - self.formant_multiplier) * self.freq_tonality_limit
        } else {
            freq * self.inv_formant_multiplier
        }
    }

    /// a very rough fundamental, in bands, from the three highest peaks of the formant metric, smoothed over time
    fn estimate_frequency(&mut self) -> f32 {
        let m = &self.formant_metric;
        let mut peaks = [0usize; 3];
        for b in 1..self.bands - 1 {
            let e = m[b];
            if e < m[b - 1] || e <= m[b + 1] {
                continue;
            }
            if e > m[peaks[0]] {
                if e > m[peaks[1]] {
                    if e > m[peaks[2]] {
                        peaks = [peaks[1], peaks[2], b];
                    } else {
                        peaks = [peaks[1], b, peaks[2]];
                    }
                } else {
                    peaks[0] = b;
                }
            }
        }
        let mut estimate = peaks[2];
        if m[peaks[1]] > m[peaks[2]] * 0.1 {
            let diff = estimate.abs_diff(peaks[1]);
            if diff > estimate / 8 && diff < estimate * 7 / 8 {
                estimate %= diff;
            }
            if m[peaks[0]] > m[peaks[2]] * 0.01 {
                let diff = estimate.abs_diff(peaks[0]);
                if diff > estimate / 8 && diff < estimate * 7 / 8 {
                    estimate %= diff;
                }
            }
        }
        let weight = m[peaks[2]];
        self.freq_estimate_weighted += (estimate as f32 * weight - self.freq_estimate_weighted) * 0.25;
        self.freq_estimate_weight += (weight - self.freq_estimate_weight) * 0.25;
        self.freq_estimate_weighted / (self.freq_estimate_weight + 1e-30)
    }

    /// the spectral envelope, and each band's energy moved so that the envelope stays where it was (or moves by the
    /// formant factor) while the frequencies move
    fn update_formants(&mut self) {
        let bands = self.bands;
        self.formant_metric.iter_mut().for_each(|e| *e = 0.0);
        for c in 0..self.channels {
            for b in 0..bands {
                self.formant_metric[b] += self.channel_bands[c * bands + b].input_energy;
            }
        }
        self.freq_estimate = self.stft.freq_to_bin(self.formant_base_freq);
        if self.formant_base_freq <= 0.0 {
            self.freq_estimate = self.estimate_frequency();
        }
        for e in self.formant_metric.iter_mut().take(bands) {
            *e = e.sqrt();
        }
        let slew = 1.0 / (self.freq_estimate * 0.5 + 1.0);
        let mut e = 0.0f32;
        for _ in 0..2 {
            for b in (0..bands).rev() {
                e += (self.formant_metric[b] - e) * slew;
                self.formant_metric[b] = e;
            }
            for b in 0..bands {
                e += (self.formant_metric[b] - e) * slew;
                self.formant_metric[b] = e;
            }
        }
        let formant = |m: &[f32], band: f32| -> f32 {
            if band < 0.0 {
                return 0.0;
            }
            let band = band.min(bands as f32);
            let floor = band.floor() as usize;
            let frac = band - floor as f32;
            let (low, high) = (m[floor], m[floor + 1]);
            low + (high - low) * frac
        };
        for b in 0..bands {
            let input_f = self.stft.bin_to_freq(b as f32);
            let output_f = if self.formant_compensation { self.map_freq(input_f) } else { input_f };
            let output_f = self.inv_map_formant(output_f);
            let input_e = self.formant_metric[b];
            let target_e = formant(&self.formant_metric, self.stft.freq_to_bin(output_f));
            let ratio = target_e / (input_e + 1e-30);
            for c in 0..self.channels {
                self.channel_bands[c * bands + b].input_energy *= ratio * ratio;
            }
        }
    }

    /// the output still in the STFT, with no more input: its first `block` samples plain, the rest folded back
    fn flush(&mut self, outputs: &mut [&mut [f32]]) {
        let output_samples = outputs.first().map_or(0, |o| o.len());
        let plain = output_samples.min(self.stft.block);
        let folded = output_samples.min(self.stft.block - plain);
        self.stft.finish_output(1.0);
        let mut tmp = vec![0.0f32; plain.max(folded)];
        for (c, out) in outputs.iter_mut().enumerate() {
            self.stft.read_output(c, 0, &mut tmp[..plain]);
            out[..plain].copy_from_slice(&tmp[..plain]);
            self.stft.read_output(c, plain, &mut tmp[..folded]);
            for i in 0..folded {
                out[output_samples - 1 - i] -= tmp[i];
            }
        }
        self.stft.reset(0.1);
        for b in &mut self.channel_bands {
            b.prev_input = C::default();
            b.output = C::default();
        }
    }
}

/// A stretcher of interleaved audio, as the C++ binding `signalsmith_stretch::Stretch` takes it: the same presets,
/// latencies, pre-roll (`seek`), streaming (`process`, `flush`) and whole-buffer (`exact`) use.
pub struct Stretch {
    engine: Engine,
}

impl Stretch {
    /// a block of 0.12 s and a hop of 0.03 s, as the C++'s default preset
    pub fn preset_default(channel_count: u32, sample_rate: u32) -> Stretch {
        let sr = sample_rate as f32;
        Stretch { engine: Engine::new(channel_count as usize, (sr * 0.12) as usize, (sr * 0.03) as usize) }
    }

    /// a block of 0.1 s and a hop of 0.04 s, as the C++'s cheaper preset
    pub fn preset_cheaper(channel_count: u32, sample_rate: u32) -> Stretch {
        let sr = sample_rate as f32;
        Stretch { engine: Engine::new(channel_count as usize, (sr * 0.1) as usize, (sr * 0.04) as usize) }
    }

    pub fn input_latency(&self) -> usize {
        self.engine.input_latency()
    }

    pub fn output_latency(&self) -> usize {
        self.engine.output_latency()
    }

    /// moves every frequency by `semitones`, those above `tonality_limit` (a fraction of the sample rate) by the
    /// semitones' change in hertz there rather than by their ratio
    pub fn set_transpose_factor_semitones(&mut self, semitones: f32, tonality_limit: Option<f32>) {
        self.engine.set_transpose_factor(2f32.powf(semitones / 12.0), tonality_limit.unwrap_or(0.0));
    }

    /// moves the spectral envelope by `multiplier`, or keeps it where it was against a transpose (`compensate_pitch`)
    pub fn set_formant_factor(&mut self, multiplier: f32, compensate_pitch: bool) {
        self.engine.set_formant_factor(multiplier, compensate_pitch);
    }

    fn channels(&self) -> usize {
        self.engine.channels
    }

    /// interleaved audio as channels
    fn split(&self, interleaved: &[f32]) -> Vec<Vec<f32>> {
        let n = self.channels();
        (0..n).map(|c| interleaved.iter().skip(c).step_by(n).copied().collect()).collect()
    }

    fn join(&self, channels: &[Vec<f32>], interleaved: &mut [f32]) {
        let n = self.channels();
        for (c, ch) in channels.iter().enumerate() {
            for (i, v) in ch.iter().enumerate() {
                interleaved[i * n + c] = *v;
            }
        }
    }

    /// pre-roll: `input` before what is processed next, positioning the stretch at `playback_rate`
    pub fn seek(&mut self, input: impl AsRef<[f32]>, playback_rate: f64) {
        let channels = self.split(input.as_ref());
        let refs: Vec<&[f32]> = channels.iter().map(Vec::as_slice).collect();
        self.engine.seek(&refs, playback_rate);
    }

    /// `input` stretched into `output`, as long as `output` is
    pub fn process(&mut self, input: impl AsRef<[f32]>, mut output: impl AsMut<[f32]>) {
        let n = self.channels();
        let input = self.split(input.as_ref());
        let input_samples = input.first().map_or(0, Vec::len);
        let output = output.as_mut();
        let mut out: Vec<Vec<f32>> = vec![vec![0.0; output.len() / n]; n];
        {
            let mut refs: Vec<&mut [f32]> = out.iter_mut().map(Vec::as_mut_slice).collect();
            self.engine.process(&|c, i| input[c][i], input_samples, &mut refs);
        }
        self.join(&out, output);
    }

    /// the output still held, with no more input to come
    pub fn flush(&mut self, mut output: impl AsMut<[f32]>) {
        let n = self.channels();
        let output = output.as_mut();
        let mut out: Vec<Vec<f32>> = vec![vec![0.0; output.len() / n]; n];
        {
            let mut refs: Vec<&mut [f32]> = out.iter_mut().map(Vec::as_mut_slice).collect();
            self.engine.flush(&mut refs);
        }
        self.join(&out, output);
    }

    /// all of `input` stretched into all of `output`, the latencies taken care of; false when `output` is too short
    /// for it (shorter than twice the output latency)
    pub fn exact(&mut self, input: impl AsRef<[f32]>, mut output: impl AsMut<[f32]>) -> bool {
        let n = self.channels();
        let input = self.split(input.as_ref());
        let input_samples = input.first().map_or(0, Vec::len);
        let output = output.as_mut();
        let output_samples = output.len() / n;
        let lat_out = self.output_latency();
        if output_samples < lat_out * 2 {
            return false;
        }
        let lat_in = self.input_latency();
        // positioned on the centre of the input
        let pre: Vec<&[f32]> = input.iter().map(|c| &c[..lat_in.min(c.len())]).collect();
        self.engine.seek(&pre, input_samples as f64 / output_samples as f64);
        let mut out: Vec<Vec<f32>> = vec![vec![0.0; output_samples]; n];
        {
            let mut refs: Vec<&mut [f32]> = out.iter_mut().map(Vec::as_mut_slice).collect();
            let padded = |c: usize, i: usize| input[c].get(lat_in + i).copied().unwrap_or(0.0);
            self.engine.process(&padded, input_samples, &mut refs);
        }
        for ch in &mut out {
            // the first bit folded back onto itself, then everything moved along by the output latency
            for i in 0..(output_samples - lat_out).min(lat_out) {
                ch[i + lat_out] -= ch[lat_out - 1 - i];
            }
            ch.copy_within(lat_out.., 0);
        }
        {
            let mut tails: Vec<&mut [f32]> = out.iter_mut().map(|c| &mut c[output_samples - lat_out..]).collect();
            self.engine.flush(&mut tails);
        }
        self.join(&out, output);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fft_size_is_the_cpp_one() {
        assert_eq!(fast_size_above(1440), 1536);
        assert_eq!(fast_size_above(1536), 1536);
        assert_eq!(fast_size_above(1537), 2048, "seven 256s, never seven");
        // 0.12 s at 44.1 kHz and at 48 kHz
        assert_eq!(Stft::new(2, 5292, 1324).fft_samples, 6144);
        assert_eq!(Stft::new(2, 5760, 1441).fft_samples, 6144);
    }

    #[test]
    fn a_round_trip_of_the_half_bin_fft_gives_the_frame_times_its_length() {
        let n = 64;
        let mut fft = HalfBinFft::new(n);
        let x: Vec<f32> = (0..n).map(|i| ((i * 7 % 13) as f32 - 6.0) / 6.0).collect();
        let mut spectrum = vec![C::default(); n / 2];
        fft.fft(&x, &mut spectrum);
        let mut y = vec![0.0f32; n];
        fft.ifft(&spectrum, &mut y);
        for (a, b) in x.iter().zip(&y) {
            assert!((a * n as f32 - b).abs() < 1e-3, "{a} {b}");
        }
    }

    /// a tone stretched to half again its length keeps its pitch, and its level
    #[test]
    fn a_tone_stretched_keeps_its_pitch_and_level() {
        let sr = 48_000u32;
        let n = sr as usize;
        let f = 440.0f32;
        let input: Vec<f32> = (0..n)
            .flat_map(|i| {
                let v = 0.5 * (std::f32::consts::TAU * f * i as f32 / sr as f32).sin();
                [v, v]
            })
            .collect();
        let mut st = Stretch::preset_default(2, sr);
        let out_len = n * 3 / 2;
        let mut out = vec![0.0f32; out_len * 2];
        assert!(st.exact(&input, &mut out));
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        // the middle of it, away from the ends: its zero crossings say its pitch, its peak its level
        let mid = &left[out_len / 4..out_len * 3 / 4];
        let crossings = mid.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32;
        let pitch = crossings / (mid.len() as f32 / sr as f32);
        assert!((pitch - f).abs() < 4.0, "{pitch} Hz");
        let peak = mid.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.5).abs() < 0.05, "{peak}");
    }

    /// The port and the C++ it was ported from give the same output, to rounding, on a chord stretched longer and
    /// shorter and transposed up and down (on a whole recording a phase vocoder's rounding grows into other phases,
    /// as the C++'s own does for an input changed by a millionth, so a chord is what can be compared sample by sample).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_port_gives_what_the_cpp_gives() {
        let sr = 48_000u32;
        let n = 3 * sr as usize;
        let chord: Vec<f32> = (0..n)
            .flat_map(|i| {
                let t = i as f32 / sr as f32;
                let v: f32 =
                    [261.63f32, 329.63, 392.0].iter().map(|f| 0.2 * (std::f32::consts::TAU * f * t).sin()).sum();
                [v, 0.8 * v]
            })
            .collect();
        for (ratio, semis) in [(1.25, 0.0), (0.8, 0.0), (1.0, 3.0), (1.0, -5.0)] {
            let out_frames = (n as f64 * ratio) as usize;
            let mut cpp = signalsmith_stretch::Stretch::preset_default(2, sr);
            let mut rust = Stretch::preset_default(2, sr);
            cpp.set_transpose_factor_semitones(semis, None);
            rust.set_transpose_factor_semitones(semis, None);
            let (mut a, mut b) = (vec![0.0f32; out_frames * 2], vec![0.0f32; out_frames * 2]);
            assert!(cpp.exact(&chord, &mut a) && rust.exact(&chord, &mut b));
            let s: f64 = a.iter().map(|v| (*v as f64).powi(2)).sum();
            let e: f64 = a.iter().zip(&b).map(|(x, y)| ((*x - *y) as f64).powi(2)).sum();
            let snr = 10.0 * (s / e.max(1e-20)).log10();
            assert!(snr > 60.0, "x{ratio} {semis:+} semitones: {snr:.1} dB");
        }
    }

    /// moved up a fifth, a tone sounds a fifth up for as long as it did
    #[test]
    fn a_tone_transposed_moves_by_the_semitones() {
        let sr = 48_000u32;
        let n = sr as usize;
        let f = 220.0f32;
        let input: Vec<f32> = (0..n).map(|i| 0.5 * (std::f32::consts::TAU * f * i as f32 / sr as f32).sin()).collect();
        let mut st = Stretch::preset_default(1, sr);
        st.set_transpose_factor_semitones(7.0, None);
        let mut out = vec![0.0f32; n];
        assert!(st.exact(&input, &mut out));
        let mid = &out[n / 4..n * 3 / 4];
        let crossings = mid.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32;
        let pitch = crossings / (mid.len() as f32 / sr as f32);
        let fifth = f * 2f32.powf(7.0 / 12.0);
        assert!((pitch - fifth).abs() < 4.0, "{pitch} Hz against {fifth}");
    }
}
