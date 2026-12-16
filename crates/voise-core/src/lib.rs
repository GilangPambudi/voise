#![forbid(unsafe_code)]

pub mod commands;
pub mod config;
pub mod devices;
pub mod dsp_params;
pub mod output_guard;
pub mod overlay;
pub mod shortcuts;
pub mod soundboard;
pub mod telemetry;
pub mod voices;

pub use commands::{EngineCommand, EngineEvent};
pub use config::{ConfigError, ConfigLoadResult, VoiseConfig};
pub use devices::{
    AudioDeviceInfo, DeviceInventory, DeviceKind, ModelLoadState, RouteStatus,
    VOISE_MICROPHONE_NAME, VOISE_VIRTUAL_OUTPUT_ID, VOISE_VIRTUAL_OUTPUT_NAME,
};
pub use dsp_params::{
    DenoiserEngine, EqParams, INTERNAL_FRAME_SAMPLES, INTERNAL_SAMPLE_RATE, MixerGains,
    NoiseGateParams, PresetId, ThemeMode,
};
pub use overlay::{
    OverlayAnchor, OverlayConfig, OverlayView, ScreenRect, overlay_position,
};
pub use shortcuts::{KeyCode, KeyCombo, ModifierMask, PressedModifiers, ShortcutAction, ShortcutMap};
pub use soundboard::{
    MAX_SOUND_SECONDS, MAX_SOUND_VOICES, PlayMode, SoundDef, SoundEntry, sound_id_hash,
};
pub use telemetry::{AtomicTelemetry, TelemetrySnapshot};
pub use voices::{
    AlienParams, CaveParams, ChipmunkParams, DeepParams, EchoParams, RadioParams, RobotParams,
    TelephoneParams, VoiceId, VoiceParams,
};
