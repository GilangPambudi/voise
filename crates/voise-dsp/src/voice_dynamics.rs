use std::f32::consts::PI;
use crate::eq::Biquad;
use voise_core::{INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE};

const SAMPLE_RATE: f32 = INTERNAL_SAMPLE_RATE as f32;

const HIGH_PASS_HZ: f32 = 100.0;
const DENORMAL_GUARD: f32 = 1e-24;

const AIR_SHELF_HZ: f32 = 9000.0;
const AIR_SHELF_SLOPE: f32 = 0.707;
const AIR_SHELF_GAIN_DB: f32 = 3.0;

const TARGET_RMS_DB: f32 = -13.0;
const MAX_GAIN_DB: f32 = 12.0;
const SPEECH_THRESHOLD_DB: f32 = -45.0;
const PAUSE_GAIN_CAP_DB: f32 = 4.0;
const LEVEL_WINDOW_MS: f32 = 50.0;
const GAIN_ATTACK_MS: f32 = 10.0;
const GAIN_RISE_MS: f32 = 350.0;
const PAUSE_DECAY_MS: f32 = 600.0;

const COMP_THRESHOLD_DB: f32 = -17.0;
const COMP_RATIO: f32 = 2.5;
const COMP_KNEE_DB: f32 = 6.0;
const COMP_ATTACK_MS: f32 = 5.0;
const COMP_RELEASE_MS: f32 = 120.0;
const COMP_POWER_FLOOR: f32 = 1e-12;

fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

fn time_coeff(ms: f32) -> f32 {
    1.0 - (-1.0 / (ms * 0.001 * SAMPLE_RATE)).exp()
}

#[derive(Debug, Clone, Copy)]
pub struct HighPass {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for HighPass {
    fn default() -> Self {
        Self::new(HIGH_PASS_HZ)
    }
}

impl HighPass {
    pub fn new(freq_hz: f32) -> Self {
        let w0 = 2.0 * PI * freq_hz / SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;
        Self {
            b0: (1.0 + cos_w0) * 0.5 * inv_a0,
            b1: -(1.0 + cos_w0) * inv_a0,
            b2: (1.0 + cos_w0) * 0.5 * inv_a0,
            a1: -2.0 * cos_w0 * inv_a0,
            a2: (1.0 - alpha) * inv_a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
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

    pub fn process_frame(
        &mut self,
        input: &[f32; INTERNAL_FRAME_SAMPLES],
        output: &mut [f32; INTERNAL_FRAME_SAMPLES],
    ) {
        for (dst, &src) in output.iter_mut().zip(input.iter()) {
            *dst = self.process_sample(src);
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LevelGain {
    mean_square: f32,
    gain: f32,
    target_ms: f32,
    speech_ms: f32,
    max_gain: f32,
    pause_cap: f32,
    level_coeff: f32,
    attack_coeff: f32,
    rise_coeff: f32,
    pause_coeff: f32,
}

impl Default for LevelGain {
    fn default() -> Self {
        let target = db_to_linear(TARGET_RMS_DB);
        let speech = db_to_linear(SPEECH_THRESHOLD_DB);
        Self {
            mean_square: 0.0,
            gain: 1.0,
            target_ms: target * target,
            speech_ms: speech * speech,
            max_gain: db_to_linear(MAX_GAIN_DB),
            pause_cap: db_to_linear(PAUSE_GAIN_CAP_DB),
            level_coeff: time_coeff(LEVEL_WINDOW_MS),
            attack_coeff: time_coeff(GAIN_ATTACK_MS),
            rise_coeff: time_coeff(GAIN_RISE_MS),
            pause_coeff: time_coeff(PAUSE_DECAY_MS),
        }
    }
}

impl LevelGain {
    pub fn reset(&mut self) {
        self.mean_square = 0.0;
        self.gain = 1.0;
    }

    pub fn current_gain(&self) -> f32 {
        self.gain
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        self.mean_square += self.level_coeff * (x * x - self.mean_square);
        if !self.mean_square.is_finite() {
            self.mean_square = 0.0;
        }

        if self.mean_square >= self.speech_ms {
            let desired = (self.target_ms / self.mean_square)
                .sqrt()
                .clamp(1.0, self.max_gain);
            let coeff = if desired < self.gain {
                self.attack_coeff
            } else {
                self.rise_coeff
            };
            self.gain += coeff * (desired - self.gain);
        } else if self.gain > self.pause_cap {
            self.gain += self.pause_coeff * (self.pause_cap - self.gain);
        }

        x * self.gain
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SoftKneeCompressor {
    mean_square: f32,
    attack_coeff: f32,
    release_coeff: f32,
    slope: f32,
}

impl Default for SoftKneeCompressor {
    fn default() -> Self {
        Self {
            mean_square: 0.0,
            attack_coeff: time_coeff(COMP_ATTACK_MS),
            release_coeff: time_coeff(COMP_RELEASE_MS),
            slope: 1.0 / COMP_RATIO - 1.0,
        }
    }
}

impl SoftKneeCompressor {
    pub fn reset(&mut self) {
        self.mean_square = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let power = x * x;
        let coeff = if power > self.mean_square {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.mean_square += coeff * (power - self.mean_square);
        if !self.mean_square.is_finite() {
            self.mean_square = 0.0;
        }

        let level_db = 10.0 * self.mean_square.max(COMP_POWER_FLOOR).log10();
        let over = level_db - COMP_THRESHOLD_DB;
        let reduction_db = if 2.0 * over < -COMP_KNEE_DB {
            0.0
        } else if 2.0 * over.abs() <= COMP_KNEE_DB {
            let t = over + COMP_KNEE_DB * 0.5;
            self.slope * t * t / (2.0 * COMP_KNEE_DB)
        } else {
            self.slope * over
        };
        x * db_to_linear(reduction_db)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct VoiceDynamics {
    air: Biquad,
    level_gain: LevelGain,
    compressor: SoftKneeCompressor,
}

impl Default for VoiceDynamics {
    fn default() -> Self {
        let mut air = Biquad::default();
        air.set_high_shelf(AIR_SHELF_HZ, AIR_SHELF_SLOPE, AIR_SHELF_GAIN_DB);
        Self {
            air,
            level_gain: LevelGain::default(),
            compressor: SoftKneeCompressor::default(),
        }
    }
}

impl VoiceDynamics {
    pub fn reset(&mut self) {
        self.air.reset();
        self.level_gain.reset();
        self.compressor.reset();
    }

    #[inline]
    pub fn process_sample(&mut self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let shaped = self.air.process_sample(x);
        let leveled = self.level_gain.process_sample(shaped);
        self.compressor.process_sample(leveled)
    }

    pub fn process_frame(&mut self, samples: &mut [f32; INTERNAL_FRAME_SAMPLES]) {
        for sample in samples.iter_mut() {
            *sample = self.process_sample(*sample);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limiter::SoftLimiter;

    const SECOND: usize = INTERNAL_SAMPLE_RATE as usize;

    fn sine(rms_db: f32, hz: f32, n: usize) -> Vec<f32> {
        let amp = db_to_linear(rms_db) * std::f32::consts::SQRT_2;
        (0..n)
            .map(|i| amp * (2.0 * PI * hz * i as f32 / SAMPLE_RATE).sin())
            .collect()
    }

    fn noise(rms_db: f32, n: usize) -> Vec<f32> {
        let amp = db_to_linear(rms_db) * 3.0_f32.sqrt();
        let mut rng: u32 = 0x1357_9bdf;
        (0..n)
            .map(|_| {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                ((rng as f32 / u32::MAX as f32) * 2.0 - 1.0) * amp
            })
            .collect()
    }

    fn rms_db(samples: &[f32]) -> f32 {
        let ms = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
        10.0 * ms.max(1e-20).log10()
    }

    fn tail(samples: &[f32]) -> &[f32] {
        &samples[samples.len() - SECOND / 2..]
    }

    #[test]
    fn quiet_speech_level_sine_gets_maximum_gain() {
        let input = sine(-30.0, 300.0, 4 * SECOND);
        let mut gain = LevelGain::default();
        let output: Vec<f32> = input.iter().map(|&x| gain.process_sample(x)).collect();
        let lift = rms_db(tail(&output)) - rms_db(tail(&input));
        assert!((lift - MAX_GAIN_DB).abs() < 1.0, "lift {lift}");
    }

    #[test]
    fn target_level_sine_is_left_near_unity() {
        let input = sine(TARGET_RMS_DB, 300.0, 3 * SECOND);
        let mut gain = LevelGain::default();
        let output: Vec<f32> = input.iter().map(|&x| gain.process_sample(x)).collect();
        let lift = rms_db(tail(&output)) - rms_db(tail(&input));
        assert!(lift.abs() < 1.0, "lift {lift}");
    }

    #[test]
    fn loud_sine_is_never_amplified() {
        let input = sine(-9.0, 300.0, 2 * SECOND);
        let mut gain = LevelGain::default();
        for &x in &input {
            gain.process_sample(x);
        }
        assert!((gain.current_gain() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn pause_level_noise_gains_at_most_four_db() {
        let input = noise(-55.0, 5 * SECOND);
        let mut gain = LevelGain::default();
        let output: Vec<f32> = input.iter().map(|&x| gain.process_sample(x)).collect();
        let lift = rms_db(&output) - rms_db(&input);
        assert!(lift <= PAUSE_GAIN_CAP_DB + 0.5, "lift {lift}");
    }

    #[test]
    fn gain_decays_to_pause_cap_after_speech_ends() {
        let mut gain = LevelGain::default();
        for x in sine(-30.0, 300.0, 3 * SECOND) {
            gain.process_sample(x);
        }
        assert!(gain.current_gain() > db_to_linear(11.0));
        for x in noise(-55.0, 8 * SECOND) {
            gain.process_sample(x);
        }
        let final_db = 20.0 * gain.current_gain().log10();
        assert!(final_db <= PAUSE_GAIN_CAP_DB + 0.5, "gain {final_db}");
        assert!(final_db >= 0.0);
    }

    #[test]
    fn loud_sine_is_compressed_and_stays_under_limiter_ceiling() {
        let input = sine(-3.0, 300.0, 2 * SECOND);
        let mut dynamics = VoiceDynamics::default();
        let limiter = SoftLimiter::default();
        let output: Vec<f32> = input
            .iter()
            .map(|&x| limiter.process_sample(dynamics.process_sample(x)))
            .collect();
        let peak_in = tail(&input).iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        let peak_out = tail(&output).iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        assert!(peak_out < peak_in * 0.6, "in {peak_in} out {peak_out}");
        let ceiling = db_to_linear(-0.5);
        assert!(output.iter().all(|s| s.abs() <= ceiling + 1e-6));
    }

    #[test]
    fn compressor_leaves_quiet_signal_untouched() {
        let input = sine(-40.0, 300.0, SECOND);
        let mut comp = SoftKneeCompressor::default();
        let output: Vec<f32> = input.iter().map(|&x| comp.process_sample(x)).collect();
        let diff = rms_db(tail(&output)) - rms_db(tail(&input));
        assert!(diff.abs() < 0.1, "diff {diff}");
    }

    #[test]
    fn high_pass_attenuates_low_rumble_and_passes_voice_band() {
        let mut hp = HighPass::default();
        let low = sine(-20.0, 30.0, 2 * SECOND);
        let low_out: Vec<f32> = low.iter().map(|&x| hp.process_sample(x)).collect();
        let attenuation = rms_db(tail(&low)) - rms_db(tail(&low_out));
        assert!(attenuation > 12.0, "attenuation {attenuation}");

        hp.reset();
        let voice = sine(-20.0, 1000.0, SECOND);
        let voice_out: Vec<f32> = voice.iter().map(|&x| hp.process_sample(x)).collect();
        let diff = rms_db(tail(&voice_out)) - rms_db(tail(&voice));
        assert!(diff.abs() < 0.2, "diff {diff}");
    }

    fn air_gain_db(hz: f32) -> f32 {
        let mut air = Biquad::default();
        air.set_high_shelf(AIR_SHELF_HZ, AIR_SHELF_SLOPE, AIR_SHELF_GAIN_DB);
        let input = sine(-20.0, hz, SECOND);
        let output: Vec<f32> = input.iter().map(|&x| air.process_sample(x)).collect();
        rms_db(tail(&output)) - rms_db(tail(&input))
    }

    #[test]
    fn air_shelf_lifts_highs_and_leaves_midrange_alone() {
        let high = air_gain_db(14_000.0);
        assert!((high - AIR_SHELF_GAIN_DB).abs() < 0.5, "high {high}");
        let mid = air_gain_db(1000.0);
        assert!(mid.abs() < 0.2, "mid {mid}");
    }

    #[test]
    fn loud_peak_with_boosted_mid_stays_under_limiter_ceiling() {
        use crate::eq::VocalEq;
        use voise_core::EqParams;

        let mut eq = VocalEq::new(EqParams::clean_mic());
        let mut dynamics = VoiceDynamics::default();
        let limiter = SoftLimiter::default();
        let ceiling = db_to_linear(-0.5);
        let peak_db = -6.0_f32;
        for hz in [300.0_f32, 1800.0, 3000.0] {
            eq.reset();
            dynamics.reset();
            let amp = db_to_linear(peak_db);
            let mut worst = 0.0_f32;
            let mut frame = [0.0_f32; INTERNAL_FRAME_SAMPLES];
            for f in 0..(2 * SECOND / INTERNAL_FRAME_SAMPLES) {
                for (i, s) in frame.iter_mut().enumerate() {
                    let n = (f * INTERNAL_FRAME_SAMPLES + i) as f32;
                    *s = amp * (2.0 * PI * hz * n / SAMPLE_RATE).sin();
                }
                eq.process_frame(&mut frame);
                dynamics.process_frame(&mut frame);
                for s in frame.iter() {
                    worst = worst.max(limiter.process_sample(*s).abs());
                }
            }
            assert!(worst <= ceiling + 1e-6, "hz {hz} worst {worst}");
        }
    }

    #[test]
    fn non_finite_input_yields_finite_output() {
        let mut dynamics = VoiceDynamics::default();
        let mut hp = HighPass::default();
        let mut frame = [0.1_f32; INTERNAL_FRAME_SAMPLES];
        frame[5] = f32::NAN;
        frame[6] = f32::INFINITY;
        let mut filtered = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        hp.process_frame(&frame, &mut filtered);
        dynamics.process_frame(&mut frame);
        assert!(frame.iter().all(|s| s.is_finite()));
        assert!(filtered.iter().all(|s| s.is_finite()));
    }
}
