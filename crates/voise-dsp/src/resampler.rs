use crate::error::DspError;
use std::f64::consts::PI;
use voise_core::INTERNAL_SAMPLE_RATE;

const HALF_TAPS: usize = 8;
const MIN_DRIFT_RATIO: f64 = 0.995;
const MAX_DRIFT_RATIO: f64 = 1.005;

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

fn interpolate_windowed_sinc(buf: &[f32], pos: f64, cutoff: f64) -> f32 {
    let center = pos.floor() as isize;
    let start = center - (HALF_TAPS as isize) + 1;
    let end = center + (HALF_TAPS as isize);
    let half_w = HALF_TAPS as f64;
    let mut sum = 0.0_f64;
    let mut norm = 0.0_f64;

    for idx in start..=end {
        if idx >= 0 && (idx as usize) < buf.len() {
            let delta = pos - idx as f64;
            let weight = cutoff * sinc(cutoff * delta) * blackman_window(delta, half_w);
            sum += buf[idx as usize] as f64 * weight;
            norm += weight;
        }
    }

    if norm.abs() > 1e-12 {
        (sum / norm) as f32
    } else {
        0.0
    }
}

pub struct InputResampler {
    source_rate: u32,
    step: f64,
    cutoff: f64,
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
        let mut buf = Vec::with_capacity(4096);
        buf.resize(HALF_TAPS, 0.0);
        Ok(Self {
            source_rate,
            step,
            cutoff,
            phase: HALF_TAPS as f64,
            buf,
            mono_scratch: Vec::with_capacity(2048),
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
            self.mono_scratch.extend_from_slice(samples);
        } else if channels == 2 {
            for pair in samples.as_chunks::<2>().0 {
                self.mono_scratch.push(0.5 * (pair[0] + pair[1]));
            }
        } else {
            let inv = 1.0 / channels as f32;
            for frame in samples.chunks_exact(channels) {
                let sum: f32 = frame.iter().copied().sum();
                self.mono_scratch.push(sum * inv);
            }
        }

        if self.source_rate == INTERNAL_SAMPLE_RATE {
            out_48k_mono.extend_from_slice(&self.mono_scratch);
            return;
        }

        self.buf.extend_from_slice(&self.mono_scratch);
        let guard = HALF_TAPS as f64;
        while self.phase + guard < self.buf.len() as f64 {
            let sample = interpolate_windowed_sinc(&self.buf, self.phase, self.cutoff);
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
    phase: f64,
    buf: Vec<f32>,
}

impl SinkResampler {
    pub fn new(target_rate: u32) -> Result<Self, DspError> {
        if target_rate == 0 {
            return Err(DspError::InvalidSampleRate(target_rate));
        }
        let mut buf = Vec::with_capacity(4096);
        buf.resize(HALF_TAPS, 0.0);
        Ok(Self {
            target_rate,
            drift_ratio: 1.0,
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
                for _ in 0..target_channels {
                    out_interleaved.push(sample);
                }
            }
            return;
        }

        let step = (INTERNAL_SAMPLE_RATE as f64 / self.target_rate as f64) / self.drift_ratio;
        let cutoff = (1.0 / step).min(1.0) * 0.92;
        self.buf.extend_from_slice(input_48k_mono);
        let guard = HALF_TAPS as f64;

        while self.phase + guard < self.buf.len() as f64 {
            let sample = interpolate_windowed_sinc(&self.buf, self.phase, cutoff);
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
}
