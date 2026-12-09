use crate::error::AudioError;
use crate::windows::ComGuard;
use crossbeam_channel::Sender;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use voise_core::EngineEvent;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_core::{HSTRING, Interface, PWSTR};

pub struct SessionWatcher {
    stop: Arc<AtomicBool>,
    virtual_capture_id: Arc<Mutex<Option<String>>>,
    handle: Option<JoinHandle<()>>,
}

impl SessionWatcher {
    pub fn start(event_tx: Sender<EngineEvent>) -> Result<Self, AudioError> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let virtual_capture_id = Arc::new(Mutex::new(None));
        let id_ref = Arc::clone(&virtual_capture_id);

        let handle = thread::Builder::new()
            .name("voise-sessions".to_string())
            .spawn(move || {
                let _com = ComGuard::new_mta();
                let enumerator: Option<IMMDeviceEnumerator> =
                    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
                let mut last_apps: Vec<String> = Vec::new();
                let own_pid = std::process::id();

                while !stop_flag.load(Ordering::Acquire) {
                    let target_id = id_ref.lock().ok().and_then(|g| g.clone());
                    let apps = match (&enumerator, target_id.as_deref()) {
                        (Some(enum_ref), Some(id)) => query_active_apps(enum_ref, id, own_pid),
                        _ => Vec::new(),
                    };

                    if apps != last_apps {
                        last_apps = apps.clone();
                        let _ = event_tx.try_send(EngineEvent::ConnectedAppsChanged(apps));
                    }

                    for _ in 0..10 {
                        if stop_flag.load(Ordering::Acquire) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(150));
                    }
                }
            })?;

        Ok(Self {
            stop,
            virtual_capture_id,
            handle: Some(handle),
        })
    }

    pub fn set_virtual_capture_id(&self, id: Option<String>) {
        if let Ok(mut guard) = self.virtual_capture_id.lock() {
            *guard = id;
        }
    }

    pub fn id_handle(&self) -> Arc<Mutex<Option<String>>> {
        Arc::clone(&self.virtual_capture_id)
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SessionWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn query_active_apps(enumerator: &IMMDeviceEnumerator, device_id: &str, own_pid: u32) -> Vec<String> {
    let h_id = HSTRING::from(device_id);
    let Ok(device) = (unsafe { enumerator.GetDevice(&h_id) }) else {
        return Vec::new();
    };
    let Ok(manager) = (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) }) else {
        return Vec::new();
    };
    let Ok(sessions) = (unsafe { manager.GetSessionEnumerator() }) else {
        return Vec::new();
    };
    let Ok(count) = (unsafe { sessions.GetCount() }) else {
        return Vec::new();
    };

    let mut apps = Vec::new();
    for idx in 0..count {
        let Ok(control) = (unsafe { sessions.GetSession(idx) }) else {
            continue;
        };
        let Ok(state) = (unsafe { control.GetState() }) else {
            continue;
        };
        if state != AudioSessionStateActive {
            continue;
        }
        let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let Ok(pid) = (unsafe { control2.GetProcessId() }) else {
            continue;
        };
        if pid == 0 || pid == own_pid {
            continue;
        }
        if let Some(name) = process_exe_name(pid) {
            apps.push(name);
        }
    }

    apps.sort();
    apps.dedup();
    apps
}

fn process_exe_name(pid: u32) -> Option<String> {
    let handle: HANDLE =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok();
    let _ = unsafe { CloseHandle(handle) };
    if !ok || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    Path::new(&full)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
}
