use crate::error::AudioError;
use crate::windows::ComGuard;
use crossbeam_channel::Sender;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;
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
                let enumerator: IMMDeviceEnumerator =
                    match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
                        Ok(e) => e,
                        Err(_) => return,
                    };

                let dirty = Arc::new(AtomicBool::new(false));
                let client: IMMNotificationClient = NotificationClient {
                    dirty: Arc::clone(&dirty),
                }
                .into();

                if unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }.is_err() {
                    return;
                }

                while !stop_flag.load(Ordering::Acquire) {
                    if dirty.swap(false, Ordering::AcqRel) {
                        thread::sleep(Duration::from_millis(250));
                        dirty.store(false, Ordering::Release);
                        if !stop_flag.load(Ordering::Acquire) {
                            let _ = notify_tx.try_send(());
                        }
                    } else {
                        thread::sleep(Duration::from_millis(100));
                    }
                }

                let _ = unsafe { enumerator.UnregisterEndpointNotificationCallback(&client) };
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
