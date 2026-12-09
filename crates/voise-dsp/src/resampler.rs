use crate::error::DspError;
use std::f64::consts::PI;
use voise_core::INTERNAL_SAMPLE_RATE;

const HALF_TAPS: usize = 8;
const TAPS: usize = 2 * HALF_TAPS;
const PHASES: usize = 512;
const MIN_DRIFT_RATIO: f64 = 0.995;
const MAX_DRIFT_RATIO: f64 = 1.005;
const BUF_CAPACITY: usize = 8192;

#[inline]
fn blackman_window(offset: f64, half_width: f64) -> f64 {
    let x = (offset + half_width) / (2.0 * half_width);
    if !(0.0..=1.0).contains(&x) {
        return 0.0;
    }
    0.42 - 0.5 * (2.0 * PI * x).cos() + 0.08 * (4.0 * PI * x).cos()
}

#[inline]
fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        let px = PI * x;
        px.sin() / px
    }
}

fn build_table(cutoff: f64) -> Vec<f32> {
    let half_w = HALF_TAPS as f64;
    let mut table = Vec::with_capacity((PHASES + 1) * TAPS);
    let mut row = [0.0_f64; TAPS];
    for phase in 0..=PHASES {
        let frac = phase as f64 / PHASES as f64;
        let mut norm = 0.0_f64;
        for (k, weight) in row.iter_mut().enumerate() {
            let delta = frac + (HALF_TAPS as f64 - 1.0) - k as f64;
            *weight = cutoff * sinc(cutoff * delta) * blackman_window(delta, half_w);
            norm += *weight;
        }
        let inv = if norm.abs() > 1e-12 { 1.0 / norm } else { 0.0 };
        table.extend(row.iter().map(|w| (w * inv) as f32));
    }
    table
}

#[inline]
fn interpolate_table(buf: &[f32], pos: f64, table: &[f32]) -> f32 {
    let center = pos as usize;
    let scaled = ((pos - center as f64) * PHASES as f64) as f32;
    let index = (scaled as usize).min(PHASES - 1);
    let rem = scaled - index as f32;
    let start = center + 1 - HALF_TAPS;
    let window = &buf[start..start + TAPS];
    let (row0, row1) = table[index * TAPS..(index + 2) * TAPS].split_at(TAPS);
    let mut a = 0.0_f32;
    let mut b = 0.0_f32;
    for ((s, w0), w1) in window.iter().zip(row0).zip(row1) {
        a += s * w0;
        b += s * w1;
    }
    let out = a + (b - a) * rem;
    if out.is_finite() {
        out
    } else {
        0.0
    }
}

#[inline]
fn sanitize(sample: f32) -> f32 {
    if sample.is_finite() {
        sample
    } else {
        0.0
    }
}

pub struct InputResampler {
    source_rate: u32,
    step: f64,
    table: Vec<f32>,
    phase: f64,
    buf: Vec<f32>,
    mono_scratch: Vec<f32>,
}

impl InputResampler {
    pub fn new(source_rate: u32) -> Result<Self, DspError> {
        if source_rate == 0 {
            return Err(DspError::InvalidSampleRate(source_rate));
        }
        let step = source_rate as f64 / INTERNAL_SAMPLE_RATE as f64;
        let cutoff = (1.0 / step).min(1.0) * 0.92;
        let mut buf = Vec::with_capacity(BUF_CAPACITY);
        buf.resize(HALF_TAPS, 0.0);
        Ok(Self {
            source_rate,
            step,
            table: build_table(cutoff),
            phase: HALF_TAPS as f64,
            buf,
            mono_scratch: Vec::with_capacity(BUF_CAPACITY),
        })
    }

    pub fn push_interleaved(
        &mut self,
        samples: &[f32],
        channels: usize,
        out_48k_mono: &mut Vec<f32>,
    ) {
        if channels == 0 || samples.is_empty() {
            return;
        }

        self.mono_scratch.clear();
        if channels == 1 {
            self.mono_scratch.extend(samples.iter().map(|&s| sanitize(s)));
        } else if channels == 2 {
            for pair in samples.as_chunks::<2>().0 {
                self.mono_scratch.push(sanitize(0.5 * (pair[0] + pair[1])));
            }
        } else {
            let inv = 1.0 / channels as f32;
            for frame in samples.chunks_exact(channels) {
                let sum: f32 = frame.iter().copied().sum();
                self.mono_scratch.push(sanitize(sum * inv));
            }
        }

        if self.source_rate == INTERNAL_SAMPLE_RATE {
            out_48k_mono.extend_from_slice(&self.mono_scratch);
            return;
        }

        self.buf.extend_from_slice(&self.mono_scratch);
        let guard = HALF_TAPS as f64;
        while self.phase + guard < self.buf.len() as f64 {
            let sample = interpolate_table(&self.buf, self.phase, &self.table);
            out_48k_mono.push(sample);
            self.phase += self.step;
        }

        let keep_from = (self.phase.floor() as usize).saturating_sub(HALF_TAPS);
        if keep_from > 0 {
            self.buf.drain(0..keep_from);
            self.phase -= keep_from as f64;
        }
    }

    pub fn reset(&mut self) {
        self.buf.clear();
        self.buf.resize(HALF_TAPS, 0.0);
        self.phase = HALF_TAPS as f64;
        self.mono_scratch.clear();
    }
}

pub struct SinkResampler {
    target_rate: u32,
    drift_ratio: f64,
    nominal_step: f64,
    table: Vec<f32>,
    phase: f64,
    buf: Vec<f32>,
}

impl SinkResampler {
    pub fn new(target_rate: u32) -> Result<Self, DspError> {
        if target_rate == 0 {
            return Err(DspError::InvalidSampleRate(target_rate));
        }
        let nominal_step = INTERNAL_SAMPLE_RATE as f64 / target_rate as f64;
        let cutoff = (1.0 / nominal_step).min(1.0) * 0.92;
        let mut buf = Vec::with_capacity(BUF_CAPACITY);
        buf.resize(HALF_TAPS, 0.0);
        Ok(Self {
            target_rate,
            drift_ratio: 1.0,
            nominal_step,
            table: build_table(cutoff),
            phase: HALF_TAPS as f64,
            buf,
        })
    }

    pub fn set_drift_ratio(&mut self, relative_ratio: f64) {
        if relative_ratio.is_finite() {
            self.drift_ratio = relative_ratio.clamp(MIN_DRIFT_RATIO, MAX_DRIFT_RATIO);
        }
    }

    pub fn process_mono_to_interleaved(
        &mut self,
        input_48k_mono: &[f32],
        target_channels: usize,
        out_interleaved: &mut Vec<f32>,
    ) {
        if target_channels == 0 || input_48k_mono.is_empty() {
            return;
        }

        if self.target_rate == INTERNAL_SAMPLE_RATE
            && (self.drift_ratio - 1.0).abs() < 1e-7
            && self.buf.len() == HALF_TAPS
        {
            for &sample in input_48k_mono {
                let sample = sanitize(sample);
                for _ in 0..target_channels {
                    out_interleaved.push(sample);
                }
            }
            return;
        }

        let step = self.nominal_step / self.drift_ratio;
        self.buf
            .extend(input_48k_mono.iter().map(|&s| sanitize(s)));
        let guard = HALF_TAPS as f64;

        while self.phase + guard < self.buf.len() as f64 {
            let sample = interpolate_table(&self.buf, self.phase, &self.table);
            for _ in 0..target_channels {
                out_interleaved.push(sample);
            }
            self.phase += step;
        }

        let keep_from = (self.phase.floor() as usize).saturating_sub(HALF_TAPS);
        if keep_from > 0 {
            self.buf.drain(0..keep_from);
            self.phase -= keep_from as f64;
        }
    }

    pub fn reset(&mut self) {
        self.buf.clear();
        self.buf.resize(HALF_TAPS, 0.0);
        self.phase = HALF_TAPS as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    fn reference_resample(input: &[f32], step: f64, cutoff: f64) -> Vec<f32> {
        let mut buf = vec![0.0_f32; HALF_TAPS];
        buf.extend_from_slice(input);
        let mut out = Vec::new();
        let mut phase = HALF_TAPS as f64;
        while phase + (HALF_TAPS as f64) < buf.len() as f64 {
            let center = phase.floor() as isize;
            let mut sum = 0.0_f64;
            let mut norm = 0.0_f64;
            for idx in (center - HALF_TAPS as isize + 1)..=(center + HALF_TAPS as isize) {
                let delta = phase - idx as f64;
                let weight =
                    cutoff * sinc(cutoff * delta) * blackman_window(delta, HALF_TAPS as f64);
                sum += buf[idx as usize] as f64 * weight;
                norm += weight;
            }
            out.push((sum / norm) as f32);
            phase += step;
        }
        out
    }

    fn sine(freq: f32, rate: f32, amp: f32, len: usize) -> Vec<f32> {
        (0..len)
            .map(|n| amp * (2.0 * PI * freq * n as f32 / rate).sin())
            .collect()
    }

    fn rms(samples: &[f32]) -> f32 {
        let sum: f32 = samples.iter().map(|s| s * s).sum();
        (sum / samples.len() as f32).sqrt()
    }

    fn rising_crossings(samples: &[f32]) -> usize {
        samples
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count()
    }

    #[test]
    fn input_resampler_converts_44100_stereo_to_48000_mono() {
        let mut resampler = InputResampler::new(44_100).expect("valid rate");
        let frames = 4410;
        let mut interleaved = Vec::with_capacity(frames * 2);
        for n in 0..frames {
            let s = 0.5 * (2.0 * PI * 1000.0 * n as f32 / 44_100.0).sin();
            interleaved.push(s);
            interleaved.push(s);
        }

        let mut out = Vec::new();
        resampler.push_interleaved(&interleaved, 2, &mut out);
        assert!(out.len() > 4750 && out.len() <= 4800);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.05));
    }

    #[test]
    fn sink_resampler_duplicates_channels_and_applies_drift() {
        let mut sink = SinkResampler::new(48_000).expect("valid rate");
        let input = vec![0.25_f32; 480];
        let mut out = Vec::new();
        sink.process_mono_to_interleaved(&input, 2, &mut out);
        assert_eq!(out.len(), 960);
        assert!((out[0] - 0.25).abs() < 1e-6);
        assert!((out[1] - 0.25).abs() < 1e-6);

        sink.set_drift_ratio(1.005);
        out.clear();
        for _ in 0..10 {
            sink.process_mono_to_interleaved(&input, 2, &mut out);
        }
        assert!(out.len() > 9600);
    }

    #[test]
    fn sink_drift_keeps_1khz_sine_rms_and_finite() {
        let mut sink = SinkResampler::new(48_000).expect("valid rate");
        sink.set_drift_ratio(1.0005);
        let input = sine(1000.0, 48_000.0, 0.5, 480 * 100);
        let mut out = Vec::new();
        for block in input.chunks(480) {
            sink.process_mono_to_interleaved(block, 1, &mut out);
        }
        assert!(out.iter().all(|s| s.is_finite()));
        let expected = 0.5 / 2.0_f32.sqrt();
        let measured = rms(&out[64..]);
        assert!(
            (measured - expected).abs() / expected < 0.01,
            "rms {measured} vs {expected}"
        );
    }

    #[test]
    fn input_44100_to_48000_matches_reference_and_analytic_sine() {
        let frames = 44_100;
        let input = sine(1000.0, 44_100.0, 0.5, frames);
        let mut resampler = InputResampler::new(44_100).expect("valid rate");
        let mut out = Vec::new();
        resampler.push_interleaved(&input, 1, &mut out);

        let step = 44_100.0 / 48_000.0;
        let reference = reference_resample(&input, step, (1.0 / step).min(1.0) * 0.92);
        assert_eq!(out.len(), reference.len());
        let max_diff = out
            .iter()
            .zip(&reference)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(max_diff < 1e-3, "max diff {max_diff}");

        let expected = 0.5 / 2.0_f32.sqrt();
        let measured = rms(&out[64..out.len() - 64]);
        assert!((measured - expected).abs() / expected < 0.01);
        let crossings = rising_crossings(&out[64..out.len() - 64]);
        let seconds = (out.len() - 128) as f32 / 48_000.0;
        assert!(((crossings as f32 / seconds) - 1000.0).abs() < 15.0);
    }

    #[test]
    fn sink_output_length_tracks_ratio_without_drift() {
        let input = vec![0.1_f32; 480];
        for ratio in [0.995_f64, 1.0005, 1.004] {
            let mut sink = SinkResampler::new(48_000).expect("valid rate");
            sink.set_drift_ratio(ratio);
            let mut out = Vec::new();
            for _ in 0..500 {
                sink.process_mono_to_interleaved(&input, 1, &mut out);
            }
            let mid = out.len();
            for _ in 0..500 {
                sink.process_mono_to_interleaved(&input, 1, &mut out);
            }
            let produced = (out.len() - mid) as f64;
            let expected = 480.0 * 500.0 * ratio;
            assert!(
                (produced - expected).abs() <= 2.0,
                "ratio {ratio}: {produced} vs {expected}"
            );
        }
    }

    #[test]
    fn input_output_length_tracks_rate_ratio() {
        let mut resampler = InputResampler::new(44_100).expect("valid rate");
        let input = vec![0.1_f32; 441];
        let mut out = Vec::new();
        for _ in 0..500 {
            resampler.push_interleaved(&input, 1, &mut out);
        }
        let mid = out.len();
        for _ in 0..500 {
            resampler.push_interleaved(&input, 1, &mut out);
        }
        let produced = (out.len() - mid) as f64;
        let expected = 441.0 * 500.0 * 48_000.0 / 44_100.0;
        assert!((produced - expected).abs() <= 2.0, "{produced} vs {expected}");
    }

    #[test]
    fn non_finite_input_never_produces_non_finite_output() {
        let mut sink = SinkResampler::new(48_000).expect("valid rate");
        sink.set_drift_ratio(1.001);
        let mut input = sine(1000.0, 48_000.0, 0.5, 480);
        input[10] = f32::NAN;
        input[200] = f32::INFINITY;
        input[300] = f32::NEG_INFINITY;
        let mut out = Vec::new();
        for _ in 0..4 {
            sink.process_mono_to_interleaved(&input, 2, &mut out);
        }
        assert!(out.iter().all(|s| s.is_finite()));

        let mut resampler = InputResampler::new(44_100).expect("valid rate");
        let mut mono = Vec::new();
        resampler.push_interleaved(&input, 1, &mut mono);
        assert!(mono.iter().all(|s| s.is_finite()));
    }
}
