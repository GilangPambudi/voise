pub mod bench_io;
pub mod capture;
pub mod endpoint_name;
pub mod hotplug;
pub mod output_guard;
pub mod policy_config;
pub mod render;
pub mod sessions;

use crate::error::AudioError;
use voise_core::{AudioDeviceInfo, DeviceInventory, DeviceKind};
use wasapi::{Device, DeviceEnumerator, Direction};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{
    AVRT_PRIORITY_NORMAL, AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
    AvSetMmThreadPriority,
};
use windows_core::w;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Capture,
    Virtual,
    Monitor,
}

pub const STREAM_WATCHDOG_MS: u128 = 1000;
pub const WAIT_ERROR_SLEEP: std::time::Duration = std::time::Duration::from_millis(5);
pub const MAX_PACKETS_PER_WAKE: usize = 64;
pub const STREAM_INIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

pub struct ComGuard {
    initialized: bool,
}

impl ComGuard {
    pub fn new_mta() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            initialized: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { CoUninitialize() };
        }
    }
}

pub struct MmcssGuard {
    handle: Option<HANDLE>,
}

impl MmcssGuard {
    pub fn pro_audio() -> Self {
        let mut task_index = 0u32;
        let handle = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task_index) };
        match handle {
            Ok(h) if !h.is_invalid() => Self { handle: Some(h) },
            _ => Self { handle: None },
        }
    }

    pub fn audio_normal() -> Self {
        let mut task_index = 0u32;
        let handle = unsafe { AvSetMmThreadCharacteristicsW(w!("Audio"), &mut task_index) };
        match handle {
            Ok(h) if !h.is_invalid() => {
                let _ = unsafe { AvSetMmThreadPriority(h, AVRT_PRIORITY_NORMAL) };
                Self { handle: Some(h) }
            }
            _ => Self { handle: None },
        }
    }
}

impl Drop for MmcssGuard {
    fn drop(&mut self) {
        if let Some(h) = self.handle {
            let _ = unsafe { AvRevertMmThreadCharacteristics(h) };
        }
    }
}

pub fn enumerate_devices() -> Result<DeviceInventory, AudioError> {
    let _com = ComGuard::new_mta();
    let enumerator =
        DeviceEnumerator::new().map_err(|e| AudioError::ComError(e.to_string()))?;

    let default_cap_id = enumerator
        .get_default_device(Direction::Capture)
        .ok()
        .and_then(|d| d.get_id().ok());
    let default_ren_id = enumerator
        .get_default_device(Direction::Render)
        .ok()
        .and_then(|d| d.get_id().ok());

    let capture = collect_direction(
        &enumerator,
        Direction::Capture,
        DeviceKind::Capture,
        default_cap_id.as_deref(),
    )?;
    let render = collect_direction(
        &enumerator,
        Direction::Render,
        DeviceKind::Render,
        default_ren_id.as_deref(),
    )?;

    Ok(DeviceInventory { capture, render })
}

fn collect_direction(
    enumerator: &DeviceEnumerator,
    direction: Direction,
    kind: DeviceKind,
    default_id: Option<&str>,
) -> Result<Vec<AudioDeviceInfo>, AudioError> {
    let collection = enumerator
        .get_device_collection(direction)
        .map_err(|e| AudioError::ComError(e.to_string()))?;
    let count = collection
        .get_nbr_devices()
        .map_err(|e| AudioError::ComError(e.to_string()))?;

    let mut devices = Vec::with_capacity(count as usize);
    for idx in 0..count {
        let Ok(dev) = collection.get_device_at_index(idx) else {
            continue;
        };
        if let Some(info) = inspect_device(&dev, kind, default_id) {
            devices.push(info);
        }
    }
    Ok(devices)
}

fn inspect_device(
    device: &Device,
    kind: DeviceKind,
    default_id: Option<&str>,
) -> Option<AudioDeviceInfo> {
    let id = device.get_id().ok()?;
    let name = device
        .get_friendlyname()
        .unwrap_or_else(|_| id.clone());
    let client = device.get_iaudioclient().ok()?;
    let fmt = client.get_mixformat().ok()?;
    Some(AudioDeviceInfo {
        is_default: default_id == Some(id.as_str()),
        id,
        name,
        kind,
        sample_rate: fmt.get_samplespersec(),
        channels: fmt.get_nchannels(),
    })
}
