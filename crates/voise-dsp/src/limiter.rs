use voise_core::INTERNAL_FRAME_SAMPLES;

const KNEE_DB: f32 = -3.0;
const CEILING_DB: f32 = -0.5;

#[derive(Debug, Clone, Copy)]
pub struct SoftLimiter {
    threshold: f32,
    ceiling: f32,
    headroom: f32,
}

impl Default for SoftLimiter {
    fn default() -> Self {
        let threshold = 10.0_f32.powf(KNEE_DB / 20.0);
        let ceiling = 10.0_f32.powf(CEILING_DB / 20.0);
        Self {
            threshold,
            ceiling,
            headroom: ceiling - threshold,
        }
    }
}

impl SoftLimiter {
    #[inline]
    pub fn process_sample(&self, x: f32) -> f32 {
        if !x.is_finite() {
            return 0.0;
        }
        let abs_x = x.abs();
        if abs_x <= self.threshold {
            return x;
        }
        let excess = abs_x - self.threshold;
        let compressed = self.threshold + self.headroom * (excess / self.headroom).tanh();
        let out = compressed.min(self.ceiling);
        if x.is_sign_negative() { -out } else { out }
    }

    pub fn process_frame(&self, samples: &mut [f32; INTERNAL_FRAME_SAMPLES]) {
        for sample in samples.iter_mut() {
            *sample = self.process_sample(*sample);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_enforces_ceiling_and_preserves_quiet_signals() {
        let limiter = SoftLimiter::default();
        assert!((limiter.process_sample(0.25) - 0.25).abs() < 1e-6);

        let mut loud = [3.5_f32; INTERNAL_FRAME_SAMPLES];
        for (i, sample) in loud.iter_mut().enumerate() {
            if i % 2 == 1 {
                *sample = -3.5;
            }
        }
        limiter.process_frame(&mut loud);
        let ceiling = 10.0_f32.powf(-0.5 / 20.0);
        for sample in loud {
            assert!(sample.abs() <= ceiling + 1e-6);
        }
    }

    #[test]
    fn limiter_maps_non_finite_input_to_silence() {
        let limiter = SoftLimiter::default();
        assert_eq!(limiter.process_sample(f32::NAN), 0.0);
        assert_eq!(limiter.process_sample(f32::INFINITY), 0.0);
        assert_eq!(limiter.process_sample(f32::NEG_INFINITY), 0.0);

        let mut frame = [0.1_f32; INTERNAL_FRAME_SAMPLES];
        frame[3] = f32::NAN;
        limiter.process_frame(&mut frame);
        assert_eq!(frame[3], 0.0);
        assert!(frame.iter().all(|s| s.is_finite()));
    }
}
