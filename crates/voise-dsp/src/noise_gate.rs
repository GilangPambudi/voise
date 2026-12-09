use voise_core::{INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE, NoiseGateParams};

const HYSTERESIS_DB: f32 = 4.0;
const ATTACK_MS: f32 = 5.0;
const HOLD_MS: f32 = 80.0;
const RELEASE_MS: f32 = 120.0;
const RMS_SMOOTH_MS: f32 = 5.0;
const FLOOR_GAIN: f32 = 0.0001;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GateState {
    Closed,
    Open,
    Hold,
}

#[derive(Debug, Clone)]
pub struct NoiseGate {
    enabled: bool,
    open_threshold_db: f32,
    close_threshold_db: f32,
    state: GateState,
    hold_samples_remaining: usize,
    hold_samples_total: usize,
    envelope: f32,
    rms_sq_smoothed: f32,
    attack_coeff: f32,
    release_coeff: f32,
    rms_coeff: f32,
}

impl Default for NoiseGate {
    fn default() -> Self {
        Self::new(NoiseGateParams::default())
    }
}

impl NoiseGate {
    pub fn new(params: NoiseGateParams) -> Self {
        let clamped = params.clamped();
        let sr = INTERNAL_SAMPLE_RATE as f32;
        Self {
            enabled: clamped.enabled,
            open_threshold_db: clamped.threshold_db,
            close_threshold_db: clamped.threshold_db - HYSTERESIS_DB,
            state: GateState::Closed,
            hold_samples_remaining: 0,
            hold_samples_total: ((HOLD_MS * 0.001) * sr) as usize,
            envelope: if clamped.enabled { 0.0 } else { 1.0 },
            rms_sq_smoothed: 0.0,
            attack_coeff: (-1.0 / (ATTACK_MS * 0.001 * sr)).exp(),
            release_coeff: (-1.0 / (RELEASE_MS * 0.001 * sr)).exp(),
            rms_coeff: (-1.0 / (RMS_SMOOTH_MS * 0.001 * sr)).exp(),
        }
    }

    pub fn update(&mut self, params: NoiseGateParams) {
        let clamped = params.clamped();
        self.enabled = clamped.enabled;
        self.open_threshold_db = clamped.threshold_db;
        self.close_threshold_db = clamped.threshold_db - HYSTERESIS_DB;
    }

    pub fn reset(&mut self) {
        self.state = GateState::Closed;
        self.hold_samples_remaining = 0;
        self.envelope = if self.enabled { 0.0 } else { 1.0 };
        self.rms_sq_smoothed = 0.0;
    }

    pub fn process_frame(&mut self, samples: &mut [f32; INTERNAL_FRAME_SAMPLES]) {
        for sample in samples.iter_mut() {
            if !sample.is_finite() {
                *sample = 0.0;
            }
            let sq = *sample * *sample;
            self.rms_sq_smoothed =
                self.rms_coeff * self.rms_sq_smoothed + (1.0 - self.rms_coeff) * sq;
            if !self.rms_sq_smoothed.is_finite() || !self.envelope.is_finite() {
                self.reset();
            }

            if !self.enabled {
                self.envelope = self.attack_coeff * self.envelope + (1.0 - self.attack_coeff);
                if self.envelope > 0.9999 {
                    self.envelope = 1.0;
                }
                *sample *= self.envelope;
                continue;
            }

            let level = self.rms_sq_smoothed.sqrt().max(1e-7);
            let level_db = 20.0 * level.log10();

            match self.state {
                GateState::Closed => {
                    if level_db >= self.open_threshold_db {
                        self.state = GateState::Open;
                    }
                }
                GateState::Open => {
                    if level_db < self.close_threshold_db {
                        self.state = GateState::Hold;
                        self.hold_samples_remaining = self.hold_samples_total;
                    }
                }
                GateState::Hold => {
                    if level_db >= self.open_threshold_db {
                        self.state = GateState::Open;
                    } else if self.hold_samples_remaining > 0 {
                        self.hold_samples_remaining -= 1;
                    } else {
                        self.state = GateState::Closed;
                    }
                }
            }

            let target = match self.state {
                GateState::Open | GateState::Hold => 1.0,
                GateState::Closed => 0.0,
            };

            let coeff = if target > self.envelope {
                self.attack_coeff
            } else {
                self.release_coeff
            };
            self.envelope = coeff * self.envelope + (1.0 - coeff) * target;
            if self.envelope < FLOOR_GAIN && target == 0.0 {
                self.envelope = 0.0;
            }
            *sample *= self.envelope;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_gate_hysteresis_attenuates_quiet_and_passes_loud() {
        let mut gate = NoiseGate::new(NoiseGateParams {
            enabled: true,
            threshold_db: -40.0,
        });

        let quiet_amp = 10.0_f32.powf(-60.0 / 20.0);
        let mut quiet_frame = [quiet_amp; INTERNAL_FRAME_SAMPLES];
        for _ in 0..20 {
            quiet_frame.fill(quiet_amp);
            gate.process_frame(&mut quiet_frame);
        }
        let quiet_out_rms =
            (quiet_frame.iter().map(|s| s * s).sum::<f32>() / INTERNAL_FRAME_SAMPLES as f32).sqrt();
        assert!(quiet_out_rms < 1e-4);

        let loud_amp = 10.0_f32.powf(-20.0 / 20.0);
        let mut loud_frame = [loud_amp; INTERNAL_FRAME_SAMPLES];
        for _ in 0..5 {
            loud_frame.fill(loud_amp);
            gate.process_frame(&mut loud_frame);
        }
        let loud_out_rms =
            (loud_frame.iter().map(|s| s * s).sum::<f32>() / INTERNAL_FRAME_SAMPLES as f32).sqrt();
        assert!(loud_out_rms > loud_amp * 0.9);
    }

    #[test]
    fn noise_gate_survives_nan_input_and_recovers() {
        let mut gate = NoiseGate::new(NoiseGateParams {
            enabled: true,
            threshold_db: -40.0,
        });

        let mut poisoned = [f32::NAN; INTERNAL_FRAME_SAMPLES];
        gate.process_frame(&mut poisoned);
        assert!(poisoned.iter().all(|s| s.is_finite()));

        let loud_amp = 10.0_f32.powf(-20.0 / 20.0);
        let mut frame = [loud_amp; INTERNAL_FRAME_SAMPLES];
        for _ in 0..5 {
            frame.fill(loud_amp);
            gate.process_frame(&mut frame);
        }
        let out_rms =
            (frame.iter().map(|s| s * s).sum::<f32>() / INTERNAL_FRAME_SAMPLES as f32).sqrt();
        assert!(out_rms.is_finite());
        assert!(out_rms > loud_amp * 0.9);
    }

    #[test]
    fn noise_gate_resets_latched_non_finite_state() {
        let mut gate = NoiseGate::new(NoiseGateParams {
            enabled: true,
            threshold_db: -40.0,
        });
        gate.rms_sq_smoothed = f32::NAN;
        gate.envelope = f32::NAN;

        let loud_amp = 10.0_f32.powf(-20.0 / 20.0);
        let mut frame = [loud_amp; INTERNAL_FRAME_SAMPLES];
        for _ in 0..5 {
            frame.fill(loud_amp);
            gate.process_frame(&mut frame);
        }
        assert!(frame.iter().all(|s| s.is_finite()));
        assert!(frame[INTERNAL_FRAME_SAMPLES - 1] > loud_amp * 0.9);
    }

    #[test]
    fn noise_gate_holds_through_hysteresis_band() {
        let mut gate = NoiseGate::new(NoiseGateParams {
            enabled: true,
            threshold_db: -40.0,
        });

        let loud_amp = 10.0_f32.powf(-20.0 / 20.0);
        let mut frame = [loud_amp; INTERNAL_FRAME_SAMPLES];
        for _ in 0..5 {
            frame.fill(loud_amp);
            gate.process_frame(&mut frame);
        }

        let mid_amp = 10.0_f32.powf(-42.0 / 20.0);
        frame.fill(mid_amp);
        gate.process_frame(&mut frame);
        let out_rms =
            (frame.iter().map(|s| s * s).sum::<f32>() / INTERNAL_FRAME_SAMPLES as f32).sqrt();
        assert!(out_rms > mid_amp * 0.85);
    }
}
