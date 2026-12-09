use thiserror::Error;

#[derive(Debug, Error)]
pub enum DspError {
    #[error("invalid sample rate: {0} Hz")]
    InvalidSampleRate(u32),
    #[error("invalid channel count: {0}")]
    InvalidChannelCount(usize),
    #[error("deep filter model initialization failed: {0}")]
    DeepFilterInit(String),
    #[error("resampler error: {0}")]
    Resampler(String),
}
