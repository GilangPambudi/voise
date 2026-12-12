use serde::{Deserialize, Serialize};

pub const INTERNAL_SAMPLE_RATE: u32 = 48_000;
pub const INTERNAL_FRAME_SAMPLES: usize = 480;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DenoiserEngine {
    Rnnoise,
    #[default]
    DeepFilterNet3,
}

impl DenoiserEngine {
    pub fn toggled(self) -> Self {
        match self {
            Self::Rnnoise => Self::DeepFilterNet3,
            Self::DeepFilterNet3 => Self::Rnnoise,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Rnnoise => "RNNoise",
            Self::DeepFilterNet3 => "DeepFilterNet3",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetId {
    #[default]
    CleanMic,
    Flat,
}

impl PresetId {
    pub fn swapped(self) -> Self {
        match self {
            Self::CleanMic => Self::Flat,
            Self::Flat => Self::CleanMic,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::CleanMic => "Clean mic",
            Self::Flat => "Flat",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoiseGateParams {
    pub enabled: bool,
    pub threshold_db: f32,
}

impl Default for NoiseGateParams {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_db: -50.0,
        }
    }
}

impl NoiseGateParams {
    pub const MIN_DB: f32 = -80.0;
    pub const MAX_DB: f32 = -10.0;

    pub fn clamped(self) -> Self {
        Self {
            enabled: self.enabled,
            threshold_db: clamp_finite(
                self.threshold_db,
                Self::MIN_DB,
                Self::MAX_DB,
                Self::default().threshold_db,
            ),
        }
    }
}

pub(crate) fn clamp_finite(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EqParams {
    pub voice_volume: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
}

impl Default for EqParams {
    fn default() -> Self {
        Self::clean_mic()
    }
}

impl EqParams {
    pub fn clean_mic() -> Self {
        Self {
            voice_volume: 100.0,
            bass: 50.0,
            mid: 79.0,
            treble: 50.0,
        }
    }

    pub fn flat() -> Self {
        Self {
            voice_volume: 100.0,
            bass: 50.0,
            mid: 50.0,
            treble: 50.0,
        }
    }

    pub fn clamped(self) -> Self {
        Self {
            voice_volume: clamp_finite(self.voice_volume, 0.0, 150.0, 100.0),
            bass: clamp_finite(self.bass, 0.0, 100.0, 50.0),
            mid: clamp_finite(self.mid, 0.0, 100.0, 50.0),
            treble: clamp_finite(self.treble, 0.0, 100.0, 50.0),
        }
    }

    pub fn slider_to_db(slider: f32) -> f32 {
        let slider = clamp_finite(slider, 0.0, 100.0, 50.0);
        ((slider - 50.0) / 50.0) * 6.0
    }

    pub fn bass_db(self) -> f32 {
        Self::slider_to_db(self.bass)
    }

    pub fn mid_db(self) -> f32 {
        Self::slider_to_db(self.mid)
    }

    pub fn treble_db(self) -> f32 {
        Self::slider_to_db(self.treble)
    }

    pub fn is_eq_flat(self) -> bool {
        (self.bass - 50.0).abs() < 0.05
            && (self.mid - 50.0).abs() < 0.05
            && (self.treble - 50.0).abs() < 0.05
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MixerGains {
    pub mic_input: f32,
    pub voice_monitor: f32,
    pub voice_virtual: f32,
    pub sfx_monitor: f32,
    pub sfx_virtual: f32,
    pub master_monitor: f32,
    pub master_virtual: f32,
}

impl Default for MixerGains {
    fn default() -> Self {
        Self {
            mic_input: 100.0,
            voice_monitor: 100.0,
            voice_virtual: 100.0,
            sfx_monitor: 50.0,
            sfx_virtual: 50.0,
            master_monitor: 100.0,
            master_virtual: 100.0,
        }
    }
}

impl MixerGains {
    pub fn clamped(self) -> Self {
        let d = Self::default();
        Self {
            mic_input: clamp_finite(self.mic_input, 0.0, 150.0, d.mic_input),
            voice_monitor: clamp_finite(self.voice_monitor, 0.0, 100.0, d.voice_monitor),
            voice_virtual: clamp_finite(self.voice_virtual, 0.0, 100.0, d.voice_virtual),
            sfx_monitor: clamp_finite(self.sfx_monitor, 0.0, 100.0, d.sfx_monitor),
            sfx_virtual: clamp_finite(self.sfx_virtual, 0.0, 100.0, d.sfx_virtual),
            master_monitor: clamp_finite(self.master_monitor, 0.0, 100.0, d.master_monitor),
            master_virtual: clamp_finite(self.master_virtual, 0.0, 100.0, d.master_virtual),
        }
    }

    pub fn slider_to_linear(percent: f32) -> f32 {
        let clamped = clamp_finite(percent, 0.0, 150.0, 0.0);
        if clamped <= 0.0 {
            0.0
        } else if clamped <= 100.0 {
            let norm = clamped / 100.0;
            norm * norm
        } else {
            clamped / 100.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_mic_defaults_match_spec() {
        let eq = EqParams::clean_mic();
        assert_eq!(eq.voice_volume, 100.0);
        assert_eq!(eq.bass, 50.0);
        assert_eq!(eq.mid, 79.0);
        assert_eq!(eq.treble, 50.0);
        assert!(!eq.is_eq_flat());
        assert!((eq.mid_db() - 3.48).abs() < 0.01);
        assert!(EqParams::flat().is_eq_flat());
    }

    #[test]
    fn slider_to_linear_endpoints() {
        assert_eq!(MixerGains::slider_to_linear(0.0), 0.0);
        assert!((MixerGains::slider_to_linear(50.0) - 0.25).abs() < 1e-6);
        assert!((MixerGains::slider_to_linear(100.0) - 1.0).abs() < 1e-6);
        assert!((MixerGains::slider_to_linear(150.0) - 1.5).abs() < 1e-6);
    }

    #[test]
    fn non_finite_params_are_sanitized() {
        let gate = NoiseGateParams {
            enabled: true,
            threshold_db: f32::NAN,
        }
        .clamped();
        assert_eq!(gate.threshold_db, -50.0);

        let eq = EqParams {
            voice_volume: f32::NAN,
            bass: f32::INFINITY,
            mid: f32::NEG_INFINITY,
            treble: 500.0,
        }
        .clamped();
        assert_eq!(eq.voice_volume, 100.0);
        assert_eq!(eq.bass, 50.0);
        assert_eq!(eq.mid, 50.0);
        assert_eq!(eq.treble, 100.0);
        assert_eq!(EqParams::slider_to_db(f32::NAN), 0.0);

        let gains = MixerGains {
            mic_input: f32::NAN,
            master_virtual: f32::NAN,
            ..MixerGains::default()
        }
        .clamped();
        assert!(gains.mic_input.is_finite());
        assert!(gains.master_virtual.is_finite());
        assert_eq!(MixerGains::slider_to_linear(f32::NAN), 0.0);
    }

    #[test]
    fn denoiser_and_preset_toggles() {
        assert_eq!(
            DenoiserEngine::Rnnoise.toggled(),
            DenoiserEngine::DeepFilterNet3
        );
        assert_eq!(
            DenoiserEngine::DeepFilterNet3.toggled(),
            DenoiserEngine::Rnnoise
        );
        assert_eq!(PresetId::CleanMic.swapped(), PresetId::Flat);
        assert_eq!(PresetId::Flat.swapped(), PresetId::CleanMic);
    }
}
