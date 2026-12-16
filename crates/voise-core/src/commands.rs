use crate::devices::{DeviceInventory, ModelLoadState, RouteStatus};
use crate::dsp_params::{DenoiserEngine, EqParams, MixerGains, PresetId};
use crate::soundboard::SoundDef;
use crate::voices::{VoiceId, VoiceParams};

#[derive(Debug, Clone, PartialEq)]
pub enum EngineCommand {
    SetInputDevice(Option<String>),
    SetVirtualOutputDevice(Option<String>),
    SetMonitorOutputDevice(Option<String>),
    SetEnginePower(bool),
    SetMuted(bool),
    SetMuteSoundCues(bool),
    SetGuardDefaultOutput(bool),
    SetPushToTalkActive(bool),
    SetPttOverridesMute(bool),
    SetPushToTalkMode {
        enabled: bool,
        release_delay_ms: u32,
    },
    SetHearMyself(bool),
    SetNoiseReductionEnabled(bool),
    SetDenoiserEngine(DenoiserEngine),
    SetNoiseGate {
        enabled: bool,
        threshold_db: f32,
    },
    SetBypassWindowsFx(bool),
    SetPreset(PresetId),
    SetEq(EqParams),
    SetMixerGains(MixerGains),
    SetVoice(VoiceId),
    SetVoiceParams(VoiceParams),
    SetSounds(Vec<SoundDef>),
    PreloadSound(String),
    PlaySound(String),
    StopAllSounds,
    RefreshDevices,
    StartDiagnosticCapture {
        dir: String,
    },
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    DevicesUpdated(DeviceInventory),
    RouteStatusChanged(RouteStatus),
    DeepFilterLoadState(ModelLoadState),
    ConnectedAppsChanged(Vec<String>),
    RawModeFallbackNotice(String),
    DiagnosticFinished(String),
    DenoiserFallback {
        from: DenoiserEngine,
        to: DenoiserEngine,
        reason: String,
    },
    SoundError {
        id: String,
        message: String,
    },
}
