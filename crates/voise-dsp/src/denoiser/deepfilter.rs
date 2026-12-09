use crate::denoiser::{lsnr_to_probability, Denoiser};
use crate::error::DspError;
use deep_filter_rt::tract::{DfParams, DfTract, RuntimeParams};
use ndarray::Array2;
use voise_core::INTERNAL_FRAME_SAMPLES;

const ATTEN_LIM_DB: f32 = 30.0;

pub fn load_deep_filter_model() -> Result<Box<DfTract>, DspError> {
    let params = RuntimeParams::default_with_ch(1).with_atten_lim(ATTEN_LIM_DB);
    let df = DfTract::new(DfParams::default(), &params)
        .map_err(|e| DspError::DeepFilterInit(e.to_string()))?;
    Ok(Box::new(df))
}

pub struct DeepFilterDenoiser {
    df: Box<DfTract>,
    noisy: Array2<f32>,
    enhanced: Array2<f32>,
    delay_samples: usize,
    speech_probability: f32,
}

impl DeepFilterDenoiser {
    pub fn new(df: Box<DfTract>) -> Self {
        let delay_samples = df.delay();
        Self {
            speech_probability: 0.0,
            df,
            noisy: Array2::<f32>::zeros((1, INTERNAL_FRAME_SAMPLES)),
            enhanced: Array2::<f32>::zeros((1, INTERNAL_FRAME_SAMPLES)),
            delay_samples,
        }
    }

    pub fn into_inner(self) -> Box<DfTract> {
        self.df
    }
}

impl Denoiser for DeepFilterDenoiser {
    fn process_frame(
        &mut self,
        input: &[f32; INTERNAL_FRAME_SAMPLES],
        output: &mut [f32; INTERNAL_FRAME_SAMPLES],
    ) {
        for (i, &sample) in input.iter().enumerate() {
            self.noisy[[0, i]] = sample.clamp(-1.0, 1.0);
        }
        let result = self.df.process(self.noisy.view(), self.enhanced.view_mut());
        if let Ok(lsnr) = result {
            self.speech_probability = lsnr_to_probability(lsnr);
            for (i, dst) in output.iter_mut().enumerate() {
                let sample = self.enhanced[[0, i]];
                *dst = if sample.is_finite() {
                    sample.clamp(-1.0, 1.0)
                } else {
                    0.0
                };
            }
        } else {
            self.speech_probability = 1.0;
            output.copy_from_slice(input);
        }
    }

    fn speech_probability(&self) -> f32 {
        self.speech_probability
    }

    fn reset(&mut self) {
        self.speech_probability = 0.0;
        self.noisy.fill(0.0);
        for _ in 0..4 {
            let _ = self.df.process(self.noisy.view(), self.enhanced.view_mut());
        }
        self.enhanced.fill(0.0);
    }

    fn algorithmic_delay_samples(&self) -> usize {
        self.delay_samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;
    use voise_core::INTERNAL_SAMPLE_RATE;

    #[test]
    fn low_snr_speech_never_yields_a_run_of_exact_zeros() {
        let model = load_deep_filter_model().expect("load deep filter model");
        let mut denoiser = DeepFilterDenoiser::new(model);

        let noise_amp = 10.0_f32.powf(-18.0 / 20.0);
        let voice_amp = 10.0_f32.powf(-28.0 / 20.0);
        let mut rng: u32 = 0x2468_ace1;
        let mut input = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut output = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut run = 0usize;
        let mut longest = 0usize;

        for frame_idx in 0..150 {
            for (i, sample) in input.iter_mut().enumerate() {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                let unit = (rng as f32 / u32::MAX as f32) * 2.0 - 1.0;
                let n = (frame_idx * INTERNAL_FRAME_SAMPLES + i) as f32;
                let t = n / INTERNAL_SAMPLE_RATE as f32;
                let envelope = 0.5 + 0.5 * (2.0 * PI * 3.0 * t).sin();
                let voice = voice_amp
                    * envelope
                    * ((2.0 * PI * 180.0 * t).sin() + 0.5 * (2.0 * PI * 900.0 * t).sin());
                *sample = voice + unit * noise_amp;
            }
            denoiser.process_frame(&input, &mut output);
            if frame_idx >= 20 {
                for &s in output.iter() {
                    if s == 0.0 {
                        run += 1;
                        longest = longest.max(run);
                    } else {
                        run = 0;
                    }
                }
            }
        }
        assert!(longest < 48, "longest exact-zero run {longest}");
    }

    #[test]
    fn deep_filter_processes_frames_and_attenuates_noise() {
        let model = load_deep_filter_model().expect("load deep filter model");
        let mut denoiser = DeepFilterDenoiser::new(model);
        assert!(denoiser.algorithmic_delay_samples() >= INTERNAL_FRAME_SAMPLES);

        let noise_amp = 10.0_f32.powf(-25.0 / 20.0);
        let mut rng: u32 = 0x8765_4321;
        let mut input = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut output = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut total_in_sq = 0.0_f32;
        let mut total_out_sq = 0.0_f32;

        for frame_idx in 0..20 {
            for sample in input.iter_mut() {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                let unit = (rng as f32 / u32::MAX as f32) * 2.0 - 1.0;
                *sample = unit * noise_amp;
            }
            denoiser.process_frame(&input, &mut output);
            if frame_idx >= 10 {
                total_in_sq += input.iter().map(|s| s * s).sum::<f32>();
                total_out_sq += output.iter().map(|s| s * s).sum::<f32>();
            }
        }

        let in_rms = (total_in_sq / (10 * INTERNAL_FRAME_SAMPLES) as f32).sqrt();
        let out_rms = (total_out_sq / (10 * INTERNAL_FRAME_SAMPLES) as f32).sqrt().max(1e-7);
        assert!(out_rms < in_rms);

        denoiser.reset();
        let sine_amp = 0.25_f32;
        for frame_idx in 0..8 {
            for (i, sample) in input.iter_mut().enumerate() {
                let n = (frame_idx * INTERNAL_FRAME_SAMPLES + i) as f32;
                *sample = sine_amp * (2.0 * PI * 440.0 * n / INTERNAL_SAMPLE_RATE as f32).sin();
            }
            denoiser.process_frame(&input, &mut output);
        }
        assert!(output.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }
}
