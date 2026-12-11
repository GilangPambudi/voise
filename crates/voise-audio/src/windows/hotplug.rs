use crate::error::AudioError;
use crate::windows::ComGuard;
use crossbeam_channel::Sender;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows_core::{PCWSTR, implement};

#[implement(IMMNotificationClient)]
struct NotificationClient {
    dirty: Arc<AtomicBool>,
}

impl IMMNotificationClient_Impl for NotificationClient_Impl {
    fn OnDeviceStateChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _dwnewstate: DEVICE_STATE,
    ) -> windows_core::Result<()> {
        self.dirty.store(true, Ordering::Release);
        Ok(())
    }

    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> windows_core::Result<()> {
        self.dirty.store(true, Ordering::Release);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> windows_core::Result<()> {
        self.dirty.store(true, Ordering::Release);
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        _flow: EDataFlow,
        _role: ERole,
        _pwstrdefaultdeviceid: &PCWSTR,
    ) -> windows_core::Result<()> {
        self.dirty.store(true, Ordering::Release);
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> windows_core::Result<()> {
        self.dirty.store(true, Ordering::Release);
        Ok(())
    }
}

const DEBOUNCE_QUIET_MS: u64 = 300;
const DEBOUNCE_MAX: Duration = Duration::from_secs(2);
const RETRY_REGISTER_MS: u64 = 2000;
const MIN_NOTIFY_GAP_MS: u64 = 1000;

pub(super) fn try_register(
    dirty: &Arc<AtomicBool>,
) -> Option<(IMMDeviceEnumerator, IMMNotificationClient)> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()?;
    let client: IMMNotificationClient = NotificationClient {
        dirty: Arc::clone(dirty),
    }
    .into();
    unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }.ok()?;
    Some((enumerator, client))
}

pub(super) fn sleep_unless_stopped(stop: &AtomicBool, total_ms: u64) {
    let mut slept = 0;
    while slept < total_ms && !stop.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(100));
        slept += 100;
    }
}

pub struct HotplugWatcher {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl HotplugWatcher {
    pub fn start(notify_tx: Sender<()>) -> Result<Self, AudioError> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);

        let handle = thread::Builder::new()
            .name("voise-hotplug".to_string())
            .spawn(move || {
                let _com = ComGuard::new_mta();
                let dirty = Arc::new(AtomicBool::new(false));
                let mut registered: Option<(IMMDeviceEnumerator, IMMNotificationClient)> = None;

                while !stop_flag.load(Ordering::Acquire) {
                    if registered.is_none() {
                        registered = try_register(&dirty);
                        if registered.is_none() {
                            sleep_unless_stopped(&stop_flag, RETRY_REGISTER_MS);
                            continue;
                        }
                        dirty.store(true, Ordering::Release);
                    }

                    if dirty.swap(false, Ordering::AcqRel) {
                        let started = Instant::now();
                        let mut quiet_ms = 0u64;
                        while quiet_ms < DEBOUNCE_QUIET_MS
                            && started.elapsed() < DEBOUNCE_MAX
                            && !stop_flag.load(Ordering::Acquire)
                        {
                            thread::sleep(Duration::from_millis(50));
                            if dirty.swap(false, Ordering::AcqRel) {
                                quiet_ms = 0;
                            } else {
                                quiet_ms += 50;
                            }
                        }
                        if !stop_flag.load(Ordering::Acquire) {
                            let _ = notify_tx.try_send(());
                            sleep_unless_stopped(&stop_flag, MIN_NOTIFY_GAP_MS);
                        }
                    } else {
                        thread::sleep(Duration::from_millis(100));
                    }
                }

                if let Some((enumerator, client)) = registered {
                    let _ =
                        unsafe { enumerator.UnregisterEndpointNotificationCallback(&client) };
                }
            })?;

        Ok(Self {
            stop,
            handle: Some(handle),
        })
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for HotplugWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
