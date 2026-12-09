use crate::denoiser::Denoiser;
use nnnoiseless::DenoiseState;
use voise_core::INTERNAL_FRAME_SAMPLES;

const RNNOISE_SCALE: f32 = 32768.0;

pub struct RnnoiseDenoiser {
    state: Box<DenoiseState<'static>>,
    in_scaled: [f32; INTERNAL_FRAME_SAMPLES],
    out_scaled: [f32; INTERNAL_FRAME_SAMPLES],
    speech_probability: f32,
}

impl Default for RnnoiseDenoiser {
    fn default() -> Self {
        Self::new()
    }
}

impl RnnoiseDenoiser {
    pub fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            in_scaled: [0.0; INTERNAL_FRAME_SAMPLES],
            out_scaled: [0.0; INTERNAL_FRAME_SAMPLES],
            speech_probability: 0.0,
        }
    }
}

impl Denoiser for RnnoiseDenoiser {
    fn process_frame(
        &mut self,
        input: &[f32; INTERNAL_FRAME_SAMPLES],
        output: &mut [f32; INTERNAL_FRAME_SAMPLES],
    ) {
        for (dst, src) in self.in_scaled.iter_mut().zip(input.iter()) {
            *dst = src.clamp(-1.0, 1.0) * RNNOISE_SCALE;
        }
        let vad = self
            .state
            .process_frame(&mut self.out_scaled, &self.in_scaled);
        self.speech_probability = if vad.is_finite() {
            vad.clamp(0.0, 1.0)
        } else {
            0.0
        };
        for (dst, src) in output.iter_mut().zip(self.out_scaled.iter()) {
            *dst = if src.is_finite() {
                (*src / RNNOISE_SCALE).clamp(-1.0, 1.0)
            } else {
                0.0
            };
        }
    }

    fn speech_probability(&self) -> f32 {
        self.speech_probability
    }

    fn reset(&mut self) {
        self.speech_probability = 0.0;
        self.in_scaled.fill(0.0);
        for _ in 0..2 {
            let _ = self
                .state
                .process_frame(&mut self.out_scaled, &self.in_scaled);
        }
        self.out_scaled.fill(0.0);
    }

    fn algorithmic_delay_samples(&self) -> usize {
        DenoiseState::FRAME_SIZE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;
    use voise_core::INTERNAL_SAMPLE_RATE;

    #[test]
    fn rnnoise_passes_1khz_sine_near_unity() {
        let mut denoiser = RnnoiseDenoiser::new();
        let amp = 10.0_f32.powf(-12.0 / 20.0);
        let mut input = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut output = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut total_in_sq = 0.0_f32;
        let mut total_out_sq = 0.0_f32;

        for frame_idx in 0..12 {
            for (i, sample) in input.iter_mut().enumerate() {
                let n = (frame_idx * INTERNAL_FRAME_SAMPLES + i) as f32;
                *sample = amp * (2.0 * PI * 1000.0 * n / INTERNAL_SAMPLE_RATE as f32).sin();
            }
            denoiser.process_frame(&input, &mut output);
            if frame_idx >= 6 {
                total_in_sq += input.iter().map(|s| s * s).sum::<f32>();
                total_out_sq += output.iter().map(|s| s * s).sum::<f32>();
            }
        }

        let in_rms = (total_in_sq / (6 * INTERNAL_FRAME_SAMPLES) as f32).sqrt();
        let out_rms = (total_out_sq / (6 * INTERNAL_FRAME_SAMPLES) as f32).sqrt();
        assert!(out_rms > in_rms * 0.5);
        assert!(output.iter().all(|s| s.abs() <= 1.0));
    }

    #[test]
    fn rnnoise_attenuates_stationary_noise() {
        let mut denoiser = RnnoiseDenoiser::new();
        let noise_amp = 10.0_f32.powf(-25.0 / 20.0);
        let mut rng: u32 = 0x1234_5678;
        let mut lp = 0.0_f32;
        let mut input = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut output = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut total_in_sq = 0.0_f32;
        let mut total_out_sq = 0.0_f32;

        for frame_idx in 0..80 {
            for sample in input.iter_mut() {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                let unit = (rng as f32 / u32::MAX as f32) * 2.0 - 1.0;
                lp = 0.85 * lp + 0.15 * unit;
                *sample = lp * noise_amp * 2.5;
            }
            denoiser.process_frame(&input, &mut output);
            if frame_idx >= 40 {
                total_in_sq += input.iter().map(|s| s * s).sum::<f32>();
                total_out_sq += output.iter().map(|s| s * s).sum::<f32>();
            }
        }

        let in_rms = (total_in_sq / (40 * INTERNAL_FRAME_SAMPLES) as f32).sqrt();
        let out_rms = (total_out_sq / (40 * INTERNAL_FRAME_SAMPLES) as f32)
            .sqrt()
            .max(1e-7);
        assert!(
            out_rms < in_rms,
            "expected stationary noise attenuation, got in_rms={in_rms:.6} out_rms={out_rms:.6}"
        );
        assert!(output.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }
}
