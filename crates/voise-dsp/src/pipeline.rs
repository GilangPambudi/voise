use crate::denoiser::DualDenoiser;
use crate::eq::VocalEq;
use crate::limiter::SoftLimiter;
use crate::mixer::MixerGraph;
use crate::noise_gate::NoiseGate;
use deep_filter_rt::tract::DfTract;
use voise_core::{
    AtomicTelemetry, EngineCommand, EqParams, INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE,
    MixerGains, NoiseGateParams, PresetId, VoiseConfig,
};

const GAIN_SMOOTH_MS: f32 = 7.0;

#[derive(Debug, Clone, Copy)]
struct GainSmoother {
    current: f32,
    target: f32,
    coeff: f32,
}

impl GainSmoother {
    fn new(initial: f32) -> Self {
        let coeff = (-1.0 / (GAIN_SMOOTH_MS * 0.001 * INTERNAL_SAMPLE_RATE as f32)).exp();
        Self {
            current: initial,
            target: initial,
            coeff,
        }
    }

    fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    fn snap(&mut self, value: f32) {
        self.current = value;
        self.target = value;
    }

    #[inline]
    fn next_sample(&mut self) -> f32 {
        self.current = self.coeff * self.current + (1.0 - self.coeff) * self.target;
        if (self.current - self.target).abs() < 1e-6 {
            self.current = self.target;
        }
        self.current
    }
}

pub struct VoicePipeline {
    engine_power: bool,
    muted: bool,
    ptt_mode_enabled: bool,
    ptt_active: bool,
    ptt_release_delay_ms: u32,
    ptt_hold_frames_remaining: u32,
    active_preset: PresetId,
    clean_mic_eq: EqParams,
    flat_eq: EqParams,
    input_gain: GainSmoother,
    voice_volume: GainSmoother,
    denoiser: DualDenoiser,
    noise_gate: NoiseGate,
    eq: VocalEq,
    limiter: SoftLimiter,
    mixer: MixerGraph,
    work_buf: [f32; INTERNAL_FRAME_SAMPLES],
    denoised_buf: [f32; INTERNAL_FRAME_SAMPLES],
}

impl VoicePipeline {
    pub fn new(initial_config: &VoiseConfig) -> Self {
        let cfg = initial_config.clone().sanitized();
        let active_eq = cfg.active_eq();
        let input_gain_lin = MixerGains::slider_to_linear(cfg.mixer.mic_input);
        let voice_vol_lin = MixerGains::slider_to_linear(active_eq.voice_volume);

        Self {
            engine_power: cfg.engine_power,
            muted: false,
            ptt_mode_enabled: false,
            ptt_active: false,
            ptt_release_delay_ms: 0,
            ptt_hold_frames_remaining: 0,
            active_preset: cfg.active_preset,
            clean_mic_eq: cfg.clean_mic_eq,
            flat_eq: cfg.flat_eq,
            input_gain: GainSmoother::new(input_gain_lin),
            voice_volume: GainSmoother::new(voice_vol_lin),
            denoiser: DualDenoiser::new(cfg.noise_reduction_enabled, cfg.denoiser_engine),
            noise_gate: NoiseGate::new(cfg.noise_gate),
            eq: VocalEq::new(active_eq),
            limiter: SoftLimiter::default(),
            mixer: MixerGraph::new(cfg.mixer, false, false),
            work_buf: [0.0; INTERNAL_FRAME_SAMPLES],
            denoised_buf: [0.0; INTERNAL_FRAME_SAMPLES],
        }
    }

    pub fn install_deep_filter(&mut self, df: Box<DfTract>) -> Option<Box<DfTract>> {
        self.denoiser.install_deep_filter(df)
    }

    pub fn has_deep_filter(&self) -> bool {
        self.denoiser.has_deep_filter()
    }

    fn current_eq(&self) -> EqParams {
        match self.active_preset {
            PresetId::CleanMic => self.clean_mic_eq,
            PresetId::Flat => self.flat_eq,
        }
    }

    fn sync_eq_targets(&mut self) {
        let eq = self.current_eq();
        self.eq.update(eq);
        self.voice_volume
            .set_target(MixerGains::slider_to_linear(eq.voice_volume));
    }

    fn is_effectively_muted(&self) -> bool {
        let ptt_allows =
            !self.ptt_mode_enabled || self.ptt_active || self.ptt_hold_frames_remaining > 0;
        self.muted || !ptt_allows
    }

    pub fn apply_command(&mut self, cmd: &EngineCommand) {
        match cmd {
            EngineCommand::SetEnginePower(power) => {
                self.engine_power = *power;
            }
            EngineCommand::SetMuted(muted) => {
                self.muted = *muted;
                self.mixer.set_muted(self.is_effectively_muted());
            }
            EngineCommand::SetPushToTalkActive(active) => {
                if *active {
                    self.ptt_active = true;
                    self.ptt_hold_frames_remaining = 0;
                } else {
                    if self.ptt_active && self.ptt_mode_enabled {
                        self.ptt_hold_frames_remaining = self.ptt_release_delay_ms.div_ceil(10);
                    }
                    self.ptt_active = false;
                }
                self.mixer.set_muted(self.is_effectively_muted());
            }
            EngineCommand::SetPushToTalkMode {
                enabled,
                release_delay_ms,
            } => {
                self.ptt_mode_enabled = *enabled;
                self.ptt_release_delay_ms = *release_delay_ms;
                if !*enabled {
                    self.ptt_hold_frames_remaining = 0;
                }
                self.mixer.set_muted(self.is_effectively_muted());
            }
            EngineCommand::SetHearMyself(hear) => {
                self.mixer.set_hear_myself(*hear);
            }
            EngineCommand::SetNoiseReductionEnabled(enabled) => {
                self.denoiser.set_enabled(*enabled);
            }
            EngineCommand::SetDenoiserEngine(engine) => {
                self.denoiser.set_engine(*engine);
            }
            EngineCommand::SetNoiseGate {
                enabled,
                threshold_db,
            } => {
                self.noise_gate.update(NoiseGateParams {
                    enabled: *enabled,
                    threshold_db: *threshold_db,
                });
            }
            EngineCommand::SetPreset(preset) => {
                self.active_preset = *preset;
                self.sync_eq_targets();
            }
            EngineCommand::SetEq(eq_params) => {
                let clamped = eq_params.clamped();
                match self.active_preset {
                    PresetId::CleanMic => self.clean_mic_eq = clamped,
                    PresetId::Flat => self.flat_eq = clamped,
                }
                self.sync_eq_targets();
            }
            EngineCommand::SetMixerGains(gains) => {
                let clamped = gains.clamped();
                self.input_gain
                    .set_target(MixerGains::slider_to_linear(clamped.mic_input));
                self.mixer.set_gains(clamped);
            }
            EngineCommand::SetInputDevice(_)
            | EngineCommand::SetVirtualOutputDevice(_)
            | EngineCommand::SetMonitorOutputDevice(_)
            | EngineCommand::SetBypassWindowsFx(_)
            | EngineCommand::RefreshDevices
            | EngineCommand::Shutdown => {}
        }
    }

    pub fn process_frame(
        &mut self,
        input_48k_mono: &[f32; INTERNAL_FRAME_SAMPLES],
        sfx_48k_mono: Option<&[f32; INTERNAL_FRAME_SAMPLES]>,
        out_virtual_48k_mono: &mut [f32; INTERNAL_FRAME_SAMPLES],
        out_monitor_48k_mono: &mut [f32; INTERNAL_FRAME_SAMPLES],
        telemetry: &AtomicTelemetry,
    ) {
        let effectively_muted = self.is_effectively_muted();
        self.mixer.set_muted(effectively_muted);

        if self.ptt_hold_frames_remaining > 0 && !self.ptt_active {
            self.ptt_hold_frames_remaining -= 1;
        }

        let mut in_sq = 0.0_f32;
        let mut in_peak = 0.0_f32;
        for (dst, &src) in self.work_buf.iter_mut().zip(input_48k_mono.iter()) {
            let gained = src * self.input_gain.next_sample();
            *dst = gained;
            in_sq += gained * gained;
            let abs = gained.abs();
            if abs > in_peak {
                in_peak = abs;
            }
        }

        if effectively_muted {
            telemetry.set_input_levels(0.0, 0.0);
        } else {
            let in_rms = (in_sq / INTERNAL_FRAME_SAMPLES as f32).sqrt();
            telemetry.set_input_levels(in_rms, in_peak);
        }

        if self.engine_power {
            self.denoiser
                .process_frame(&self.work_buf, &mut self.denoised_buf);
            self.noise_gate.process_frame(&mut self.denoised_buf);
            self.eq.process_frame(&mut self.denoised_buf);

            for sample in self.denoised_buf.iter_mut() {
                *sample *= self.voice_volume.next_sample();
            }
            self.limiter.process_frame(&mut self.denoised_buf);

            self.mixer.process_frame(
                &self.denoised_buf,
                sfx_48k_mono,
                out_virtual_48k_mono,
                out_monitor_48k_mono,
            );
        } else {
            let target_vol = MixerGains::slider_to_linear(self.current_eq().voice_volume);
            self.voice_volume.snap(target_vol);
            self.mixer.process_frame(
                &self.work_buf,
                sfx_48k_mono,
                out_virtual_48k_mono,
                out_monitor_48k_mono,
            );
        }

        let out_sq: f32 = out_virtual_48k_mono.iter().map(|s| s * s).sum();
        let out_rms = (out_sq / INTERNAL_FRAME_SAMPLES as f32).sqrt();
        telemetry.set_output_rms(out_rms);
    }

    pub fn active_algorithmic_latency_ms(&self) -> u32 {
        if !self.engine_power {
            return 0;
        }
        ((self.denoiser.algorithmic_delay_samples() as u32) * 1000) / INTERNAL_SAMPLE_RATE
    }

    pub fn reset(&mut self) {
        self.ptt_hold_frames_remaining = 0;
        self.denoiser.reset();
        self.noise_gate.reset();
        self.eq.reset();
        self.mixer.reset(self.is_effectively_muted());
        self.work_buf.fill(0.0);
        self.denoised_buf.fill(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_meter_reports_levels_when_power_off_and_zero_when_muted() {
        let cfg = VoiseConfig {
            engine_power: false,
            mixer: MixerGains {
                mic_input: 100.0,
                ..MixerGains::default()
            },
            ..VoiseConfig::default()
        };
        let mut pipeline = VoicePipeline::new(&cfg);
        let tel = AtomicTelemetry::new();

        let input = [0.25_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_v = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_m = [0.0_f32; INTERNAL_FRAME_SAMPLES];

        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        let snap = tel.snapshot();
        assert!(snap.input_rms > 0.2);
        assert!(snap.input_peak > 0.2);

        pipeline.apply_command(&EngineCommand::SetMuted(true));
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        let snap_muted = tel.snapshot();
        assert_eq!(snap_muted.input_rms, 0.0);
        assert_eq!(snap_muted.input_peak, 0.0);
    }

    #[test]
    fn push_to_talk_release_delay_holds_before_muting() {
        let cfg = VoiseConfig {
            engine_power: false,
            mixer: MixerGains {
                mic_input: 100.0,
                ..MixerGains::default()
            },
            ..VoiseConfig::default()
        };
        let mut pipeline = VoicePipeline::new(&cfg);
        let tel = AtomicTelemetry::new();

        let input = [0.4_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_v = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_m = [0.0_f32; INTERNAL_FRAME_SAMPLES];

        pipeline.apply_command(&EngineCommand::SetPushToTalkMode {
            enabled: true,
            release_delay_ms: 20,
        });
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert_eq!(tel.snapshot().input_rms, 0.0);

        pipeline.apply_command(&EngineCommand::SetPushToTalkActive(true));
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert!(tel.snapshot().input_rms > 0.3);

        pipeline.apply_command(&EngineCommand::SetPushToTalkActive(false));
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert!(tel.snapshot().input_rms > 0.3);
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert!(tel.snapshot().input_rms > 0.3);
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert_eq!(tel.snapshot().input_rms, 0.0);
    }
}
