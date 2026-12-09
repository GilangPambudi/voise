use std::f32::consts::PI;
use voise_core::{EqParams, INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE};

const LOW_SHELF_HZ: f32 = 120.0;
const LOW_SHELF_SLOPE: f32 = 0.707;
const MID_PEAK_HZ: f32 = 1800.0;
const MID_PEAK_Q: f32 = 0.9;
const HIGH_SHELF_HZ: f32 = 8000.0;
const HIGH_SHELF_SLOPE: f32 = 0.707;
const DENORMAL_GUARD: f32 = 1e-24;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for Biquad {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }
}

impl Biquad {
    pub(crate) fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    fn set_low_shelf(&mut self, freq_hz: f32, slope: f32, gain_db: f32) {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / INTERNAL_SAMPLE_RATE as f32;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = (sin_w0 / 2.0) * ((a + 1.0 / a) * (1.0 / slope - 1.0) + 2.0).max(0.0).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        self.normalize(b0, b1, b2, a0, a1, a2);
    }

    fn set_peaking(&mut self, freq_hz: f32, q: f32, gain_db: f32) {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / INTERNAL_SAMPLE_RATE as f32;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        self.normalize(b0, b1, b2, a0, a1, a2);
    }

    pub(crate) fn set_high_shelf(&mut self, freq_hz: f32, slope: f32, gain_db: f32) {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / INTERNAL_SAMPLE_RATE as f32;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = (sin_w0 / 2.0) * ((a + 1.0 / a) * (1.0 / slope - 1.0) + 2.0).max(0.0).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        self.normalize(b0, b1, b2, a0, a1, a2);
    }

    fn normalize(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let inv_a0 = 1.0 / a0;
        self.b0 = b0 * inv_a0;
        self.b1 = b1 * inv_a0;
        self.b2 = b2 * inv_a0;
        self.a1 = a1 * inv_a0;
        self.a2 = a2 * inv_a0;
    }

    #[inline]
    pub(crate) fn process_sample(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        let mut z1 = self.b1 * x - self.a1 * y + self.z2;
        let mut z2 = self.b2 * x - self.a2 * y;

        if !z1.is_finite() || z1.abs() < DENORMAL_GUARD {
            z1 = 0.0;
        }
        if !z2.is_finite() || z2.abs() < DENORMAL_GUARD {
            z2 = 0.0;
        }
        self.z1 = z1;
        self.z2 = z2;

        if y.is_finite() { y } else { 0.0 }
    }
}

#[derive(Debug, Clone)]
pub struct VocalEq {
    params: EqParams,
    bypassed: bool,
    low: Biquad,
    mid: Biquad,
    high: Biquad,
}

impl Default for VocalEq {
    fn default() -> Self {
        Self::new(EqParams::default())
    }
}

impl VocalEq {
    pub fn new(params: EqParams) -> Self {
        let mut eq = Self {
            params: params.clamped(),
            bypassed: true,
            low: Biquad::default(),
            mid: Biquad::default(),
            high: Biquad::default(),
        };
        eq.recompute();
        eq
    }

    pub fn update(&mut self, params: EqParams) {
        let clamped = params.clamped();
        if (clamped.bass - self.params.bass).abs() > 1e-4
            || (clamped.mid - self.params.mid).abs() > 1e-4
            || (clamped.treble - self.params.treble).abs() > 1e-4
        {
            self.params = clamped;
            self.recompute();
        } else {
            self.params = clamped;
        }
    }

    fn recompute(&mut self) {
        self.bypassed = self.params.is_eq_flat();
        self.low
            .set_low_shelf(LOW_SHELF_HZ, LOW_SHELF_SLOPE, self.params.bass_db());
        self.mid
            .set_peaking(MID_PEAK_HZ, MID_PEAK_Q, self.params.mid_db());
        self.high
            .set_high_shelf(HIGH_SHELF_HZ, HIGH_SHELF_SLOPE, self.params.treble_db());
    }

    pub fn reset(&mut self) {
        self.low.reset();
        self.mid.reset();
        self.high.reset();
    }

    pub fn process_frame(&mut self, samples: &mut [f32; INTERNAL_FRAME_SAMPLES]) {
        if self.bypassed {
            return;
        }
        for sample in samples.iter_mut() {
            let s1 = self.low.process_sample(*sample);
            let s2 = self.mid.process_sample(s1);
            *sample = self.high.process_sample(s2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_rms_after_eq(eq: &mut VocalEq, freq_hz: f32) -> f32 {
        let mut buf = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut total_sq = 0.0_f32;
        let total_frames = 10;
        for frame_idx in 0..total_frames {
            for (i, sample) in buf.iter_mut().enumerate() {
                let n = (frame_idx * INTERNAL_FRAME_SAMPLES + i) as f32;
                *sample = 0.25 * (2.0 * PI * freq_hz * n / INTERNAL_SAMPLE_RATE as f32).sin();
            }
            eq.process_frame(&mut buf);
            if frame_idx >= 4 {
                total_sq += buf.iter().map(|s| s * s).sum::<f32>();
            }
        }
        (total_sq / ((total_frames - 4) * INTERNAL_FRAME_SAMPLES) as f32).sqrt()
    }

    #[test]
    fn flat_eq_bypasses_bit_identically() {
        let mut eq = VocalEq::new(EqParams::flat());
        let original = [0.123_f32; INTERNAL_FRAME_SAMPLES];
        let mut buf = original;
        eq.process_frame(&mut buf);
        assert_eq!(buf, original);
    }

    #[test]
    fn clean_mic_boosts_1800_hz_presence() {
        let mut flat = VocalEq::new(EqParams::flat());
        let mut clean = VocalEq::new(EqParams::clean_mic());

        let flat_rms = sine_rms_after_eq(&mut flat, 1800.0);
        let clean_rms = sine_rms_after_eq(&mut clean, 1800.0);

        let boost_db = 20.0 * (clean_rms / flat_rms).log10();
        assert!(boost_db > 2.5 && boost_db < 4.5, "boost {boost_db}");
    }

    #[test]
    fn slider_extremes_stay_within_six_db() {
        assert!((EqParams::slider_to_db(0.0) + 6.0).abs() < 1e-6);
        assert!((EqParams::slider_to_db(100.0) - 6.0).abs() < 1e-6);
        assert!((EqParams::slider_to_db(80.0) - 3.6).abs() < 1e-5);
    }
}
