pub mod capture;
pub mod graph;
pub mod hotplug;
pub mod render;
pub mod sessions;
mod stream;

use crate::error::AudioError;
use pipewire as pw;
use pw::spa;
use voise_core::{DeviceInventory, VOISE_VIRTUAL_OUTPUT_ID};

pub use stream::StreamThread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Capture,
    Virtual,
    Monitor,
}

pub const INTERNAL_RATE: u32 = 48_000;
pub const STREAM_INIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);
pub const VIRTUAL_NODE_NAME: &str = "voise_microphone";

pub struct ComGuard;

impl ComGuard {
    pub fn new_mta() -> Self {
        Self
    }
}

pub struct MmcssGuard;

impl MmcssGuard {
    pub fn audio_normal() -> Self {
        Self
    }
}

pub fn enumerate_devices() -> Result<DeviceInventory, AudioError> {
    graph::collect_once().map(|state| state.to_inventory())
}

pub fn is_virtual_output(device_id: &str) -> bool {
    device_id == VOISE_VIRTUAL_OUTPUT_ID
}

pub(crate) fn audio_format_pod(rate: u32, channels: u32) -> Result<Vec<u8>, AudioError> {
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(rate);
    info.set_channels(channels);
    let mut position = [0u32; spa::param::audio::MAX_CHANNELS];
    if channels == 1 {
        position[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
    } else {
        position[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
        position[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
    }
    info.set_position(position);
    let object = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    };
    spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(object),
    )
    .map(|(cursor, _)| cursor.into_inner())
    .map_err(|e| AudioError::StreamInit(format!("format pod: {e:?}")))
}
