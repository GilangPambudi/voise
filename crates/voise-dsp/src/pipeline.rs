use crate::denoiser::DualDenoiser;
use crate::eq::VocalEq;
use crate::limiter::SoftLimiter;
use crate::mixer::MixerGraph;
use crate::noise_gate::NoiseGate;
use crate::voice_dynamics::{DynamicsTuning, HighPass, VoiceDynamics};
use crate::voice_fx::VoiceChanger;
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
    ptt_overrides_mute: bool,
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
    high_pass: HighPass,
    dynamics: VoiceDynamics,
    voice: VoiceChanger,
    limiter: SoftLimiter,
    mixer: MixerGraph,
    last_power: bool,
    work_buf: [f32; INTERNAL_FRAME_SAMPLES],
    hp_buf: [f32; INTERNAL_FRAME_SAMPLES],
    denoised_buf: [f32; INTERNAL_FRAME_SAMPLES],
    blend_buf: [f32; INTERNAL_FRAME_SAMPLES],
}

impl VoicePipeline {
    pub fn new(initial_config: &VoiseConfig) -> Self {
        let cfg = initial_config.clone().sanitized();
        let active_eq = cfg.active_eq();
        let input_gain_lin = MixerGains::slider_to_linear(cfg.mixer.mic_input);
        let voice_vol_lin = if cfg.active_voice.is_clean() {
            MixerGains::slider_to_linear(active_eq.voice_volume)
        } else {
            1.0
        };

        Self {
            engine_power: cfg.engine_power,
            muted: false,
            ptt_mode_enabled: false,
            ptt_active: false,
            ptt_overrides_mute: cfg.ptt_overrides_mute,
            ptt_release_delay_ms: 0,
            ptt_hold_frames_remaining: 0,
            active_preset: cfg.active_preset,
            clean_mic_eq: cfg.clean_mic_eq,
            flat_eq: cfg.flat_eq,
            input_gain: GainSmoother::new(input_gain_lin),
            voice_volume: GainSmoother::new(voice_vol_lin),
            denoiser: DualDenoiser::new(cfg.noise_reduction_enabled, cfg.denoiser_engine),
            noise_gate: NoiseGate::new(cfg.noise_gate),
            eq: VocalEq::with_preset(active_eq, cfg.active_preset),
            high_pass: HighPass::default(),
            dynamics: VoiceDynamics::default(),
            voice: VoiceChanger::new(cfg.active_voice, &cfg.voices),
            limiter: SoftLimiter::default(),
            mixer: MixerGraph::new(cfg.mixer, false, false),
            last_power: cfg.engine_power,
            work_buf: [0.0; INTERNAL_FRAME_SAMPLES],
            hp_buf: [0.0; INTERNAL_FRAME_SAMPLES],
            denoised_buf: [0.0; INTERNAL_FRAME_SAMPLES],
            blend_buf: [0.0; INTERNAL_FRAME_SAMPLES],
        }
    }

    pub fn install_deep_filter(&mut self, df: Box<DfTract>) -> Option<Box<DfTract>> {
        self.denoiser.install_deep_filter(df)
    }

    pub fn has_deep_filter(&self) -> bool {
        self.denoiser.has_deep_filter()
    }

    pub fn set_dynamics_tuning(&mut self, tuning: DynamicsTuning) {
        self.dynamics.set_tuning(tuning);
    }

    pub fn algorithmic_delay_samples(&self) -> usize {
        self.denoiser.algorithmic_delay_samples()
    }

    fn current_eq(&self) -> EqParams {
        match self.active_preset {
            PresetId::CleanMic => self.clean_mic_eq,
            PresetId::Flat => self.flat_eq,
        }
    }

    fn sync_eq_targets(&mut self) {
        let eq = self.current_eq();
        self.eq.set_preset(self.active_preset);
        self.eq.update(eq);
        self.voice_volume.set_target(self.voice_volume_target());
    }

    fn voice_volume_target(&self) -> f32 {
        if self.voice.voice().is_clean() {
            MixerGains::slider_to_linear(self.current_eq().voice_volume)
        } else {
            1.0
        }
    }

    fn is_effectively_muted(&self) -> bool {
        let ptt_held =
            self.ptt_mode_enabled && (self.ptt_active || self.ptt_hold_frames_remaining > 0);
        if ptt_held && self.ptt_overrides_mute {
            return false;
        }
        self.muted || (self.ptt_mode_enabled && !ptt_held)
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
            EngineCommand::SetPttOverridesMute(enabled) => {
                self.ptt_overrides_mute = *enabled;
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
                if self.active_preset != *preset {
                    self.high_pass.reset();
                    self.dynamics.reset();
                }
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
            EngineCommand::SetVoice(voice) => {
                self.voice.set_voice(*voice);
                self.voice_volume.set_target(self.voice_volume_target());
            }
            EngineCommand::SetVoiceParams(params) => {
                self.voice.set_params(params);
            }
            EngineCommand::SetInputDevice(_)
            | EngineCommand::SetVirtualOutputDevice(_)
            | EngineCommand::SetMonitorOutputDevice(_)
            | EngineCommand::SetBypassWindowsFx(_)
            | EngineCommand::SetMuteSoundCues(_)
            | EngineCommand::SetGuardDefaultOutput(_)
            | EngineCommand::SetSounds(_)
            | EngineCommand::PreloadSound(_)
            | EngineCommand::PlaySound(_)
            | EngineCommand::StopAllSounds
            | EngineCommand::RefreshDevices
            | EngineCommand::StartDiagnosticCapture { .. }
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
            let src = if src.is_finite() { src } else { 0.0 };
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

        let power_changed = self.engine_power != self.last_power;

        if self.engine_power || power_changed {
            let clean_mic = self.active_preset == PresetId::CleanMic;
            if clean_mic {
                self.high_pass.process_frame(&self.work_buf, &mut self.hp_buf);
                self.denoiser
                    .process_frame(&self.hp_buf, &mut self.denoised_buf);
            } else {
                self.denoiser
                    .process_frame(&self.work_buf, &mut self.denoised_buf);
            }
            self.noise_gate.process_frame(&mut self.denoised_buf);
            self.eq.process_frame(&mut self.denoised_buf);
            if clean_mic {
                let probability = self
                    .denoiser
                    .speech_probability_available()
                    .then(|| self.denoiser.last_speech_probability());
                self.dynamics
                    .process_frame_with_probability(&mut self.denoised_buf, probability);
            }

            if self.denoised_buf.iter().any(|s| !s.is_finite()) {
                self.denoised_buf.fill(0.0);
                self.denoiser.reset();
                self.noise_gate.reset();
                self.eq.reset();
                self.high_pass.reset();
                self.dynamics.reset();
                self.voice.reset();
            }

            for sample in self.denoised_buf.iter_mut() {
                *sample *= self.voice_volume.next_sample();
            }

            self.voice.process_frame(&mut self.denoised_buf);
        }

        if power_changed {
            let step = 1.0 / INTERNAL_FRAME_SAMPLES as f32;
            for i in 0..INTERNAL_FRAME_SAMPLES {
                let t = (i + 1) as f32 * step;
                let (wet_gain, dry_gain) = if self.engine_power {
                    (t, 1.0 - t)
                } else {
                    (1.0 - t, t)
                };
                self.blend_buf[i] = self.denoised_buf[i] * wet_gain + self.work_buf[i] * dry_gain;
            }
            self.mixer.process_frame(
                &self.blend_buf,
                sfx_48k_mono,
                out_virtual_48k_mono,
                out_monitor_48k_mono,
            );
        } else if self.engine_power {
            self.mixer.process_frame(
                &self.denoised_buf,
                sfx_48k_mono,
                out_virtual_48k_mono,
                out_monitor_48k_mono,
            );
        } else {
            let target_vol = self.voice_volume_target();
            self.voice_volume.snap(target_vol);
            self.mixer.process_frame(
                &self.work_buf,
                sfx_48k_mono,
                out_virtual_48k_mono,
                out_monitor_48k_mono,
            );
        }
        self.last_power = self.engine_power;

        self.limiter.process_frame(out_virtual_48k_mono);
        self.limiter.process_frame(out_monitor_48k_mono);

        let out_sq: f32 = out_virtual_48k_mono.iter().map(|s| s * s).sum();
        let out_rms = (out_sq / INTERNAL_FRAME_SAMPLES as f32).sqrt();
        telemetry.set_output_rms(out_rms);
    }

    pub fn active_algorithmic_latency_ms(&self) -> u32 {
        if !self.engine_power {
            return 0;
        }
        let samples = self.denoiser.algorithmic_delay_samples() + self.voice.algorithmic_delay_samples();
        ((samples as u32) * 1000) / INTERNAL_SAMPLE_RATE
    }

    pub fn reset(&mut self) {
        self.ptt_hold_frames_remaining = 0;
        self.denoiser.reset();
        self.noise_gate.reset();
        self.eq.reset();
        self.voice.reset();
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
    fn power_off_path_is_limited_on_both_buses() {
        let cfg = VoiseConfig {
            engine_power: false,
            mixer: MixerGains {
                mic_input: 150.0,
                ..MixerGains::default()
            },
            ..VoiseConfig::default()
        };
        let mut pipeline = VoicePipeline::new(&cfg);
        pipeline.apply_command(&EngineCommand::SetHearMyself(true));
        let tel = AtomicTelemetry::new();

        let input = [0.95_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_v = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_m = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        for _ in 0..30 {
            pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        }
        let ceiling = 10.0_f32.powf(-0.5 / 20.0);
        assert!(out_v.iter().all(|s| s.abs() <= ceiling + 1e-6));
        assert!(out_m.iter().all(|s| s.abs() <= ceiling + 1e-6));
        assert!(out_v[0] > 0.9);
    }

    #[test]
    fn nan_input_never_reaches_outputs_in_either_power_state() {
        for power in [true, false] {
            let cfg = VoiseConfig {
                engine_power: power,
                ..VoiseConfig::default()
            };
            let mut pipeline = VoicePipeline::new(&cfg);
            let tel = AtomicTelemetry::new();
            let mut out_v = [0.0_f32; INTERNAL_FRAME_SAMPLES];
            let mut out_m = [0.0_f32; INTERNAL_FRAME_SAMPLES];

            let mut bad = [0.3_f32; INTERNAL_FRAME_SAMPLES];
            bad[10] = f32::NAN;
            bad[11] = f32::INFINITY;
            bad[12] = f32::NEG_INFINITY;
            pipeline.process_frame(&bad, None, &mut out_v, &mut out_m, &tel);
            assert!(out_v.iter().all(|s| s.is_finite() && s.abs() < 1.0));
            assert!(out_m.iter().all(|s| s.is_finite()));

            let good = [0.3_f32; INTERNAL_FRAME_SAMPLES];
            for _ in 0..20 {
                pipeline.process_frame(&good, None, &mut out_v, &mut out_m, &tel);
            }
            assert!(out_v.iter().all(|s| s.is_finite()));
            assert!(tel.snapshot().input_rms.is_finite());
        }
    }

    #[test]
    fn toggling_power_crossfades_without_a_step() {
        let cfg = VoiseConfig {
            engine_power: false,
            noise_reduction_enabled: false,
            ..VoiseConfig::default()
        };
        let mut pipeline = VoicePipeline::new(&cfg);
        let tel = AtomicTelemetry::new();
        let mut out_v = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_m = [0.0_f32; INTERNAL_FRAME_SAMPLES];

        let input = [0.2_f32; INTERNAL_FRAME_SAMPLES];
        for _ in 0..10 {
            pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        }
        pipeline.apply_command(&EngineCommand::SetEnginePower(true));
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert!(out_v.iter().all(|s| s.is_finite()));
        let max_step = out_v
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0_f32, f32::max);
        assert!(max_step < 0.05);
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

    fn muted_ptt_pipeline(overrides: bool) -> VoicePipeline {
        let cfg = VoiseConfig {
            engine_power: false,
            ptt_overrides_mute: overrides,
            mixer: MixerGains {
                mic_input: 100.0,
                ..MixerGains::default()
            },
            ..VoiseConfig::default()
        };
        let mut pipeline = VoicePipeline::new(&cfg);
        pipeline.apply_command(&EngineCommand::SetPushToTalkMode {
            enabled: true,
            release_delay_ms: 0,
        });
        pipeline.apply_command(&EngineCommand::SetMuted(true));
        pipeline
    }

    #[test]
    fn push_to_talk_passes_through_mute_while_held_and_mute_returns_on_release() {
        let mut pipeline = muted_ptt_pipeline(true);
        let tel = AtomicTelemetry::new();
        let input = [0.4_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_v = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_m = [0.0_f32; INTERNAL_FRAME_SAMPLES];

        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert_eq!(tel.snapshot().input_rms, 0.0);

        pipeline.apply_command(&EngineCommand::SetPushToTalkActive(true));
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert!(tel.snapshot().input_rms > 0.3);

        pipeline.apply_command(&EngineCommand::SetPushToTalkActive(false));
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert_eq!(tel.snapshot().input_rms, 0.0);
    }

    #[test]
    fn mute_wins_over_push_to_talk_when_override_is_off() {
        let mut pipeline = muted_ptt_pipeline(false);
        let tel = AtomicTelemetry::new();
        let input = [0.4_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_v = [0.0_f32; INTERNAL_FRAME_SAMPLES];
        let mut out_m = [0.0_f32; INTERNAL_FRAME_SAMPLES];

        pipeline.apply_command(&EngineCommand::SetPushToTalkActive(true));
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert_eq!(tel.snapshot().input_rms, 0.0);

        pipeline.apply_command(&EngineCommand::SetPttOverridesMute(true));
        pipeline.process_frame(&input, None, &mut out_v, &mut out_m, &tel);
        assert!(tel.snapshot().input_rms > 0.3);
    }
}
