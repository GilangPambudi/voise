use crate::dsp_params::{DenoiserEngine, EqParams, MixerGains, NoiseGateParams, PresetId, ThemeMode};
use crate::shortcuts::ShortcutMap;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to serialize configuration: {0}")]
    Serialize(#[from] toml::ser::Error),
    #[error("failed to perform configuration I/O: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigLoadResult {
    pub config: VoiseConfig,
    pub recovered_from_corrupt: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiseConfig {
    pub theme: ThemeMode,
    pub input_device_id: Option<String>,
    pub monitor_device_id: Option<String>,
    pub virtual_device_id: Option<String>,
    pub virtual_sink_explicit: bool,
    pub engine_power: bool,
    pub noise_reduction_enabled: bool,
    pub denoiser_engine: DenoiserEngine,
    pub noise_gate: NoiseGateParams,
    pub bypass_windows_fx: bool,
    pub active_preset: PresetId,
    pub clean_mic_eq: EqParams,
    pub flat_eq: EqParams,
    pub mixer: MixerGains,
    pub launch_at_startup: bool,
    pub start_minimized: bool,
    pub close_to_tray: bool,
    pub mute_sound_cues: bool,
    pub guard_default_output: bool,
    pub shortcuts: ShortcutMap,
}

impl Default for VoiseConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            input_device_id: None,
            monitor_device_id: None,
            virtual_device_id: None,
            virtual_sink_explicit: false,
            engine_power: true,
            noise_reduction_enabled: true,
            denoiser_engine: DenoiserEngine::Rnnoise,
            noise_gate: NoiseGateParams::default(),
            bypass_windows_fx: false,
            active_preset: PresetId::CleanMic,
            clean_mic_eq: EqParams::clean_mic(),
            flat_eq: EqParams::flat(),
            mixer: MixerGains::default(),
            launch_at_startup: false,
            start_minimized: true,
            close_to_tray: true,
            mute_sound_cues: true,
            guard_default_output: true,
            shortcuts: ShortcutMap::default(),
        }
    }
}

impl VoiseConfig {
    pub fn default_config_path() -> Option<PathBuf> {
        ProjectDirs::from("dev", "pambudi", "Voise")
            .map(|dirs| dirs.config_dir().join("config.toml"))
    }

    pub fn sanitized(mut self) -> Self {
        self.noise_gate = self.noise_gate.clamped();
        self.clean_mic_eq = self.clean_mic_eq.clamped();
        self.flat_eq = self.flat_eq.clamped();
        self.mixer = self.mixer.clamped();
        self
    }

    pub fn active_eq(&self) -> EqParams {
        match self.active_preset {
            PresetId::CleanMic => self.clean_mic_eq,
            PresetId::Flat => self.flat_eq,
        }
    }

    pub fn active_eq_mut(&mut self) -> &mut EqParams {
        match self.active_preset {
            PresetId::CleanMic => &mut self.clean_mic_eq,
            PresetId::Flat => &mut self.flat_eq,
        }
    }

    pub fn reset_audio_defaults(&mut self) {
        self.noise_gate = NoiseGateParams::default();
        self.clean_mic_eq = EqParams::clean_mic();
        self.flat_eq = EqParams::flat();
        self.active_preset = PresetId::CleanMic;
        self.mixer = MixerGains::default();
    }

    pub fn load_from_path(path: &Path) -> ConfigLoadResult {
        if !path.exists() {
            return ConfigLoadResult {
                config: Self::default(),
                recovered_from_corrupt: None,
            };
        }
        match fs::read_to_string(path) {
            Ok(raw) => match toml::from_str::<Self>(&raw) {
                Ok(cfg) => ConfigLoadResult {
                    config: cfg.sanitized(),
                    recovered_from_corrupt: None,
                },
                Err(_) => {
                    let backup = path.with_extension("toml.corrupt");
                    let _ = fs::copy(path, &backup);
                    ConfigLoadResult {
                        config: Self::default(),
                        recovered_from_corrupt: Some(backup),
                    }
                }
            },
            Err(_) => ConfigLoadResult {
                config: Self::default(),
                recovered_from_corrupt: None,
            },
        }
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(&self.clone().sanitized())?;
        let tmp_path = path.with_extension("toml.tmp");
        fs::write(&tmp_path, body)?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcuts::{KeyCode, KeyCombo, ModifierMask, ShortcutAction};

    #[test]
    fn config_round_trip_with_shortcuts_and_presets() {
        let dir = std::env::temp_dir().join(format!("voise_cfg_rt_{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = fs::remove_dir_all(&dir);

        let mut cfg = VoiseConfig {
            theme: ThemeMode::Light,
            denoiser_engine: DenoiserEngine::Rnnoise,
            input_device_id: Some("mic-1".into()),
            ..VoiseConfig::default()
        };
        cfg.shortcuts.set_binding(
            ShortcutAction::SwapPreset,
            KeyCombo {
                modifiers: ModifierMask {
                    l_alt: true,
                    ..ModifierMask::NONE
                },
                key: KeyCode::F,
            },
        );
        cfg.shortcuts
            .set_binding(ShortcutAction::PushToTalk, KeyCombo::single(KeyCode::Q));

        cfg.save_to_path(&path).expect("save config");
        let loaded = VoiseConfig::load_from_path(&path);
        assert!(loaded.recovered_from_corrupt.is_none());
        assert_eq!(loaded.config, cfg);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nan_values_in_config_are_sanitized_on_load() {
        let dir = std::env::temp_dir().join(format!("voise_cfg_nan_{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(
            &path,
            "[mixer]\nmic_input = nan\n\n[noise_gate]\nthreshold_db = nan\n\n[clean_mic_eq]\nmid = inf\n",
        )
        .expect("write nan toml");

        let loaded = VoiseConfig::load_from_path(&path);
        assert!(loaded.recovered_from_corrupt.is_none());
        let cfg = loaded.config;
        assert!(cfg.mixer.mic_input.is_finite());
        assert!(cfg.noise_gate.threshold_db.is_finite());
        assert!(cfg.clean_mic_eq.mid.is_finite());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_toml_falls_back_and_creates_backup() {
        let dir = std::env::temp_dir().join(format!("voise_cfg_bad_{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(&path, "not = [valid toml").expect("write bad toml");

        let loaded = VoiseConfig::load_from_path(&path);
        assert_eq!(loaded.config, VoiseConfig::default());
        let backup = loaded.recovered_from_corrupt.expect("backup path");
        assert!(backup.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
