use crate::windows::ComGuard;
use crate::windows::hotplug::{sleep_unless_stopped, try_register};
use crate::windows::policy_config::PolicyConfig;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use voise_core::output_guard::{
    OutputCandidate, SwitchGovernor, SwitchPermit, choose_real_output, is_virtual_cable_endpoint,
};
use wasapi::{Device, DeviceEnumerator, Direction, Role};
use windows::Win32::Media::Audio::{ERole, PKEY_AudioEndpoint_FormFactor};
use windows::Win32::System::Com::STGM_READ;
use windows::Win32::System::Com::StructuredStorage::PropVariantToUInt32;

const ROLES: [Role; 3] = [Role::Console, Role::Multimedia, Role::Communications];
const RECHECK_FIRST: Duration = Duration::from_millis(300);
const RECHECK_SECOND: Duration = Duration::from_millis(1500);
const RETRY_REGISTER_MS: u64 = 2000;
const TICK: Duration = Duration::from_millis(50);
const MAX_PENDING: usize = 8;
const DEDUPE_WINDOW: Duration = Duration::from_millis(100);

#[derive(Default)]
struct GuardContext {
    preferred_id: Option<String>,
    voise_sink_id: Option<String>,
}

pub struct GuardShared {
    enabled: AtomicBool,
    dirty: Arc<AtomicBool>,
    context: Mutex<GuardContext>,
}

impl GuardShared {
    pub fn set_enabled(&self, enabled: bool) {
        let was = self.enabled.swap(enabled, Ordering::AcqRel);
        if enabled && !was {
            self.dirty.store(true, Ordering::Release);
        }
    }

    pub fn set_preferred_output(&self, id: Option<String>) {
        if let Ok(mut ctx) = self.context.lock() {
            ctx.preferred_id = id;
        }
    }

    pub fn set_voise_sink(&self, id: Option<String>) {
        let changed = match self.context.lock() {
            Ok(mut ctx) => {
                let changed = ctx.voise_sink_id != id;
                ctx.voise_sink_id = id;
                changed
            }
            Err(_) => false,
        };
        if changed && self.enabled.load(Ordering::Acquire) {
            self.dirty.store(true, Ordering::Release);
        }
    }

    fn snapshot(&self) -> (Option<String>, Option<String>) {
        match self.context.lock() {
            Ok(ctx) => (ctx.preferred_id.clone(), ctx.voise_sink_id.clone()),
            Err(_) => (None, None),
        }
    }
}

pub struct OutputGuard {
    shared: Arc<GuardShared>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl OutputGuard {
    pub fn start(
        enabled: bool,
        preferred_id: Option<String>,
        voise_sink_id: Option<String>,
    ) -> Self {
        let shared = Arc::new(GuardShared {
            enabled: AtomicBool::new(enabled),
            dirty: Arc::new(AtomicBool::new(false)),
            context: Mutex::new(GuardContext {
                preferred_id,
                voise_sink_id,
            }),
        });
        let stop = Arc::new(AtomicBool::new(false));

        let thread_shared = Arc::clone(&shared);
        let thread_stop = Arc::clone(&stop);
        let spawned = thread::Builder::new()
            .name("voise-output-guard".to_string())
            .spawn(move || guard_loop(&thread_shared, &thread_stop));

        let handle = match spawned {
            Ok(handle) => Some(handle),
            Err(e) => {
                log::warn!("output guard thread failed to start: {e}");
                None
            }
        };

        Self {
            shared,
            stop,
            handle,
        }
    }

    pub fn shared(&self) -> Arc<GuardShared> {
        Arc::clone(&self.shared)
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for OutputGuard {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn instants_close(a: Instant, b: Instant) -> bool {
    a.max(b).duration_since(a.min(b)) < DEDUPE_WINDOW
}

fn schedule(pending: &mut Vec<Instant>, base: Instant, immediate: bool) {
    let mut add = |at: Instant| {
        if pending.len() < MAX_PENDING && !pending.iter().any(|p| instants_close(*p, at)) {
            pending.push(at);
        }
    };
    if immediate {
        add(base);
    }
    add(base + RECHECK_FIRST);
    add(base + RECHECK_SECOND);
}

fn guard_loop(shared: &GuardShared, stop: &AtomicBool) {
    let _com = ComGuard::new_mta();
    let mut registered = None;
    let mut pending: Vec<Instant> = Vec::with_capacity(MAX_PENDING);
    let mut runtime = GuardRuntime::new();

    while !stop.load(Ordering::Acquire) {
        if registered.is_none() {
            registered = try_register(&shared.dirty);
            if registered.is_none() {
                sleep_unless_stopped(stop, RETRY_REGISTER_MS);
                continue;
            }
            shared.dirty.store(false, Ordering::Release);
            schedule(&mut pending, Instant::now(), true);
        }

        if shared.dirty.swap(false, Ordering::AcqRel)
            && shared.enabled.load(Ordering::Acquire)
        {
            schedule(&mut pending, Instant::now(), false);
        }

        let now = Instant::now();
        if pending.iter().any(|due| *due <= now) {
            pending.retain(|due| *due > now);
            if shared.enabled.load(Ordering::Acquire)
                && let Some(retry_at) = runtime.check(shared)
                && pending.len() < MAX_PENDING
            {
                pending.push(retry_at);
            }
        }

        thread::sleep(TICK);
    }

    if let Some((enumerator, client)) = registered {
        let _ = unsafe { enumerator.UnregisterEndpointNotificationCallback(&client) };
    }
}

struct GuardRuntime {
    epoch: Instant,
    governor: SwitchGovernor,
    logged_enumerator_failure: bool,
    logged_no_output: bool,
    logged_switch_failure: bool,
    logged_backoff: bool,
    policy_unavailable: bool,
}

impl GuardRuntime {
    fn new() -> Self {
        Self {
            epoch: Instant::now(),
            governor: SwitchGovernor::default(),
            logged_enumerator_failure: false,
            logged_no_output: false,
            logged_switch_failure: false,
            logged_backoff: false,
            policy_unavailable: false,
        }
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn check(&mut self, shared: &GuardShared) -> Option<Instant> {
        if self.policy_unavailable {
            return None;
        }

        let enumerator = match DeviceEnumerator::new() {
            Ok(enumerator) => enumerator,
            Err(e) => {
                if !self.logged_enumerator_failure {
                    self.logged_enumerator_failure = true;
                    log::warn!("output guard cannot enumerate audio devices: {e}");
                }
                return None;
            }
        };

        let (preferred, sink) = shared.snapshot();

        let mut virtual_roles: Vec<Role> = Vec::with_capacity(ROLES.len());
        for role in ROLES {
            let Ok(device) = enumerator.get_default_device_for_role(Direction::Render, role)
            else {
                continue;
            };
            let Ok(id) = device.get_id() else {
                continue;
            };
            if is_virtual_cable_endpoint(&id, &endpoint_label(&device), sink.as_deref()) {
                virtual_roles.push(role);
            }
        }
        if virtual_roles.is_empty() {
            self.logged_no_output = false;
            return None;
        }

        let candidates = list_candidates(&enumerator);
        let Some(target) = choose_real_output(&candidates, preferred.as_deref(), sink.as_deref())
        else {
            if !self.logged_no_output {
                self.logged_no_output = true;
                log::warn!(
                    "default output is a virtual cable but no real output device is active"
                );
            }
            return None;
        };
        self.logged_no_output = false;

        let now_ms = self.now_ms();
        match self.governor.permit(now_ms) {
            SwitchPermit::Allowed => {}
            SwitchPermit::RetryAt(at_ms) => {
                return Some(self.epoch + Duration::from_millis(at_ms));
            }
            SwitchPermit::BackedOff { .. } => return None,
        }

        let policy = match PolicyConfig::new() {
            Ok(policy) => policy,
            Err(e) => {
                self.policy_unavailable = true;
                log::warn!("output guard disabled, cannot reach the Windows audio policy: {e}");
                return None;
            }
        };

        let mut failure = None;
        for role in &virtual_roles {
            if let Err(e) = policy.set_default(&target.id, ERole::from(*role)) {
                failure = Some(e);
                break;
            }
        }

        match failure {
            None => log::info!(
                "output guard moved the default output from a virtual cable to \"{}\"",
                target.name
            ),
            Some(e) => {
                if !self.logged_switch_failure {
                    self.logged_switch_failure = true;
                    log::warn!("output guard could not change the default output: {e}");
                }
            }
        }

        let backing_off = self.governor.record_switch(now_ms);
        if backing_off && !self.logged_backoff {
            self.logged_backoff = true;
            log::info!("output guard paused for 5 minutes after repeated default output changes");
        }
        None
    }
}

fn endpoint_label(device: &Device) -> String {
    let friendly = device.get_friendlyname().unwrap_or_default();
    let description = device.get_description().unwrap_or_default();
    if description.is_empty() || friendly.contains(&description) {
        friendly
    } else {
        format!("{friendly} {description}")
    }
}

fn read_form_factor(device: &Device) -> Option<u32> {
    let store = unsafe { device.as_immdevice().OpenPropertyStore(STGM_READ) }.ok()?;
    let value = unsafe { store.GetValue(&PKEY_AudioEndpoint_FormFactor) }.ok()?;
    unsafe { PropVariantToUInt32(&value) }.ok()
}

fn list_candidates(enumerator: &DeviceEnumerator) -> Vec<OutputCandidate> {
    let Ok(collection) = enumerator.get_device_collection(Direction::Render) else {
        return Vec::new();
    };
    let Ok(count) = collection.get_nbr_devices() else {
        return Vec::new();
    };
    let mut candidates = Vec::with_capacity(count as usize);
    for index in 0..count {
        let Ok(device) = collection.get_device_at_index(index) else {
            continue;
        };
        let Ok(id) = device.get_id() else {
            continue;
        };
        candidates.push(OutputCandidate {
            name: endpoint_label(&device),
            form_factor: read_form_factor(&device),
            id,
        });
    }
    candidates
}
