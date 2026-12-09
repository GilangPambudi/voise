use thiserror::Error;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("audio device not found: {0}")]
    DeviceNotFound(String),
    #[error("loopback conflict between virtual capture and virtual render")]
    LoopbackConflict,
    #[error("virtual audio cable render device not found")]
    VirtualCableMissing,
    #[error("failed to initialize audio stream: {0}")]
    StreamInit(String),
    #[error("windows COM/WASAPI error: {0}")]
    ComError(String),
    #[error("DSP error: {0}")]
    Dsp(#[from] voise_dsp::DspError),
    #[error("failed to spawn audio thread: {0}")]
    ThreadSpawn(#[from] std::io::Error),
}
