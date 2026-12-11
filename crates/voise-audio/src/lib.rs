mod clip_budget;
pub mod cues;
pub mod diagnostic;
pub mod error;
pub mod runner;
pub mod sounds;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "windows")]
pub(crate) use self::windows as platform;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "linux")]
pub(crate) use self::linux as platform;

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub mod stub {}

pub use error::AudioError;
pub use runner::AudioEngineHandle;
pub use sounds::set_trim_hook;
