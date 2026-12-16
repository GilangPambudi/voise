use crate::dsp_params::{DenoiserEngine, EqParams, MixerGains, NoiseGateParams, PresetId, ThemeMode};
use crate::overlay::OverlayConfig;
use crate::shortcuts::ShortcutMap;
use crate::soundboard::{SoundEntry, sanitize_sounds};
use crate::voices::{VoiceId, VoiceParams};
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
    pub ptt_overrides_mute: bool,
    pub guard_default_output: bool,
    pub shortcuts: ShortcutMap,
    pub soundboard: Vec<SoundEntry>,
    pub active_voice: VoiceId,
    pub last_voice: VoiceId,
    pub voices: VoiceParams,
    pub overlay: OverlayConfig,
}

fn default_last_voice() -> VoiceId {
    VoiceId::Deep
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
            ptt_overrides_mute: true,
            guard_default_output: true,
            shortcuts: ShortcutMap::default(),
            soundboard: Vec::new(),
            active_voice: VoiceId::Clean,
            last_voice: default_last_voice(),
            voices: VoiceParams::default(),
            overlay: OverlayConfig::default(),
        }
    }
}

impl VoiseConfig {
    pub fn default_config_path() -> Option<PathBuf> {
        ProjectDirs::from("dev", "pambudi", "Voise")
            .map(|dirs| dirs.config_dir().join("config.toml"))
    }

    pub fn sounds_dir() -> Option<PathBuf> {
        Self::default_config_path()
            .and_then(|path| path.parent().map(|dir| dir.join("sounds")))
    }

    pub fn sound_images_dir() -> Option<PathBuf> {
        Self::sounds_dir().map(|dir| dir.join("images"))
    }

    pub fn sanitized(mut self) -> Self {
        self.noise_gate = self.noise_gate.clamped();
        self.clean_mic_eq = self.clean_mic_eq.clamped();
        self.flat_eq = self.flat_eq.clamped();
        self.mixer = self.mixer.clamped();
        self.voices = self.voices.clamped();
        self.overlay = self.overlay.clamped();
        if !self.active_voice.is_clean() {
            self.last_voice = self.active_voice;
        } else if self.last_voice.is_clean() {
            self.last_voice = default_last_voice();
        }
        self.soundboard = sanitize_sounds(self.soundboard);
        let known: Vec<&str> = self.soundboard.iter().map(|s| s.id.as_str()).collect();
        self.shortcuts
            .retain_sound_bindings(|id| known.contains(&id));
        self
    }

    pub fn set_active_voice(&mut self, voice: VoiceId) {
        if !voice.is_clean() {
            self.last_voice = voice;
        }
        self.active_voice = voice;
    }

    pub fn swap_voice_target(&self) -> VoiceId {
        if self.active_voice.is_clean() {
            if self.last_voice.is_clean() {
                default_last_voice()
            } else {
                self.last_voice
            }
        } else {
            VoiceId::Clean
        }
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
        self.input_device_id = None;
        self.monitor_device_id = None;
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
    use crate::soundboard::PlayMode;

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
    fn reset_audio_defaults_returns_devices_to_auto_and_mic_to_100() {
        let mut cfg = VoiseConfig {
            input_device_id: Some("mic-1".into()),
            monitor_device_id: Some("hp-1".into()),
            ..VoiseConfig::default()
        };
        cfg.mixer.mic_input = 40.0;
        cfg.reset_audio_defaults();
        assert_eq!(cfg.input_device_id, None);
        assert_eq!(cfg.monitor_device_id, None);
        assert_eq!(cfg.mixer.mic_input, 100.0);
    }

    #[test]
    fn config_round_trip_with_sounds_and_sound_shortcuts() {
        let dir = std::env::temp_dir().join(format!("voise_cfg_snd_{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = fs::remove_dir_all(&dir);

        let mut cfg = VoiseConfig {
            soundboard: vec![
                SoundEntry {
                    id: "snd-1".into(),
                    name: "Air horn".into(),
                    file: "Air horn.mp3".into(),
                    image: Some("horn.png".into()),
                    play_mode: PlayMode::StopOthers,
                    volume: 80.0,
                },
                SoundEntry {
                    id: "snd-2".into(),
                    name: "Clap".into(),
                    file: "clap.wav".into(),
                    image: None,
                    play_mode: PlayMode::Toggle,
                    volume: 100.0,
                },
            ],
            ..VoiseConfig::default()
        };
        cfg.shortcuts
            .sound_bindings
            .insert("snd-1".into(), KeyCombo::single(KeyCode::F5));

        cfg.save_to_path(&path).expect("save config");
        let loaded = VoiseConfig::load_from_path(&path);
        assert!(loaded.recovered_from_corrupt.is_none());
        assert_eq!(loaded.config, cfg);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_without_soundboard_loads_with_empty_list() {
        let dir = std::env::temp_dir().join(format!("voise_cfg_old_{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(&path, "theme = \"light\"\n\n[mixer]\nmic_input = 90.0\n").expect("write");

        let loaded = VoiseConfig::load_from_path(&path);
        assert!(loaded.recovered_from_corrupt.is_none());
        assert!(loaded.config.soundboard.is_empty());
        assert_eq!(loaded.config.mixer.mic_input, 90.0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_without_voice_fields_loads_with_voice_defaults() {
        let dir = std::env::temp_dir().join(format!("voise_cfg_voice_{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(&path, "theme = \"light\"\n\n[mixer]\nmic_input = 90.0\n").expect("write");

        let loaded = VoiseConfig::load_from_path(&path);
        assert!(loaded.recovered_from_corrupt.is_none());
        assert_eq!(loaded.config.active_voice, VoiceId::Clean);
        assert_eq!(loaded.config.last_voice, VoiceId::Deep);
        assert_eq!(loaded.config.voices, VoiceParams::default());
        assert!(loaded.config.shortcuts.voice_bindings.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn voice_swap_uses_last_voice_and_round_trips() {
        let dir = std::env::temp_dir().join(format!("voise_cfg_vswap_{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = fs::remove_dir_all(&dir);

        let mut cfg = VoiseConfig::default();
        assert_eq!(cfg.swap_voice_target(), VoiceId::Deep);
        cfg.set_active_voice(VoiceId::Robot);
        assert_eq!(cfg.swap_voice_target(), VoiceId::Clean);
        cfg.set_active_voice(VoiceId::Clean);
        assert_eq!(cfg.last_voice, VoiceId::Robot);
        assert_eq!(cfg.swap_voice_target(), VoiceId::Robot);
        cfg.voices.echo.delay_ms = 500.0;
        cfg.shortcuts
            .voice_bindings
            .insert(VoiceId::Echo, KeyCombo::single(KeyCode::F7));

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
