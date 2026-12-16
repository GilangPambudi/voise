#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod hotkeys;
mod icons;
mod memory;
mod overlay;
mod pixel_v;
mod startup;
mod tray;

use crossbeam_channel::{Receiver, Sender, never, select, tick};
use directories::ProjectDirs;
use hotkeys::{HotkeyEvent, HotkeyListener};
use log::{LevelFilter, error, info, warn};
use simplelog::{Config as LogConfig, WriteLogger};
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};

const QUIT_UI_GRACE: Duration = Duration::from_secs(2);
const QUIT_WATCHDOG: Duration = Duration::from_secs(5);
const OVERLAY_SOUND_POLL: Duration = Duration::from_millis(150);
const OVERLAY_SOUND_START_GRACE: Duration = Duration::from_millis(1500);
use tray::{
    MENU_ID_ENGINE_DF3, MENU_ID_ENGINE_RNNOISE, MENU_ID_MUTE, MENU_ID_NOISE_REDUCTION,
    MENU_ID_QUIT, MENU_ID_SHOW_HIDE, TrayHandle, TrayVisualState,
};
use tray_icon::menu::MenuEvent;
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
use voise_audio::AudioEngineHandle;
use voise_core::{
    AtomicTelemetry, DenoiserEngine, EngineCommand, EngineEvent, KeyCombo, ShortcutAction,
    VOISE_MICROPHONE_NAME, VoiseConfig,
};
use voise_ui::{BundledFonts, HostUiSync, UiOutboundAction, VoiseUiApp};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const BUNDLED_FONTS: BundledFonts = BundledFonts {
    figtree_regular: include_bytes!("../assets/fonts/Figtree-Regular.ttf"),
    figtree_medium: include_bytes!("../assets/fonts/Figtree-Medium.ttf"),
    figtree_semibold: include_bytes!("../assets/fonts/Figtree-SemiBold.ttf"),
    figtree_bold: include_bytes!("../assets/fonts/Figtree-Bold.ttf"),
    jetbrains_mono_regular: include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    jetbrains_mono_medium: include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
};

#[cfg(target_os = "windows")]
fn find_main_window() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    use windows_core::PCWSTR;

    let class: Vec<u16> = "Window Class\0".encode_utf16().collect();
    let title: Vec<u16> = "Voise\0".encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR(title.as_ptr())) }.ok()?;
    (!hwnd.is_invalid()).then_some(hwnd)
}

#[cfg(target_os = "windows")]
fn main_window_visible() -> Option<bool> {
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

    let hwnd = find_main_window()?;
    Some(unsafe { IsWindowVisible(hwnd) }.as_bool())
}

#[cfg(not(target_os = "windows"))]
fn main_window_visible() -> Option<bool> {
    None
}

#[cfg(target_os = "windows")]
struct SingleInstanceGuard {
    handle: windows::Win32::Foundation::HANDLE,
}

#[cfg(target_os = "windows")]
impl SingleInstanceGuard {
    fn acquire() -> Option<Self> {
        use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows::Win32::UI::WindowsAndMessaging::{
            SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
        };
        use windows_core::PCWSTR;

        let mutex_name: Vec<u16> = "Local\\VoiseSingleInstanceMutex\0".encode_utf16().collect();
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) }.ok()?;
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            let _ = unsafe { CloseHandle(handle) };
            if let Some(hwnd) = find_main_window() {
                let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
                let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
                let _ = unsafe { SetForegroundWindow(hwnd) };
            }
            return None;
        }
        Some(Self { handle })
    }
}

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.handle) };
    }
}

#[cfg(target_os = "linux")]
struct SingleInstanceGuard {
    path: PathBuf,
    _listener: std::os::unix::net::UnixListener,
}

#[cfg(target_os = "linux")]
impl SingleInstanceGuard {
    fn acquire() -> Option<Self> {
        use std::os::unix::net::{UnixListener, UnixStream};

        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let path = dir.join("voise.instance.sock");
        let listener = match UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(_) if UnixStream::connect(&path).is_ok() => return None,
            Err(_) => {
                let _ = fs::remove_file(&path);
                UnixListener::bind(&path).ok()?
            }
        };
        Some(Self {
            path,
            _listener: listener,
        })
    }
}

#[cfg(target_os = "linux")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
struct SingleInstanceGuard;

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
impl SingleInstanceGuard {
    fn acquire() -> Option<Self> {
        Some(Self)
    }
}

const RENAME_ENDPOINT_FLAG: &str = "--rename-endpoint";

#[cfg(target_os = "windows")]
fn rename_endpoint_elevated_mode() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    let pos = args.iter().position(|a| a == RENAME_ENDPOINT_FLAG)?;
    let (Some(endpoint_id), Some(name)) = (args.get(pos + 1), args.get(pos + 2)) else {
        return Some(1);
    };
    match voise_audio::windows::endpoint_name::rename_endpoint(endpoint_id, name) {
        Ok(()) => Some(0),
        Err(_) => Some(1),
    }
}

#[cfg(not(target_os = "windows"))]
fn rename_endpoint_elevated_mode() -> Option<i32> {
    std::env::args()
        .any(|a| a == RENAME_ENDPOINT_FLAG)
        .then_some(1)
}

#[cfg(target_os = "windows")]
fn run_elevated_rename(endpoint_id: &str, name: &str) -> Result<u32, String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows_core::{PCWSTR, w};

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let file: Vec<u16> = exe
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let params: Vec<u16> = format!("{RENAME_ENDPOINT_FLAG} \"{endpoint_id}\" \"{name}\"")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| e.to_string())?;
    if info.hProcess.is_invalid() {
        return Err("elevated process handle unavailable".to_owned());
    }
    unsafe {
        WaitForSingleObject(info.hProcess, 30_000);
        let mut code = 0u32;
        let result = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        result.map_err(|e| e.to_string())?;
        Ok(code)
    }
}

#[cfg(not(target_os = "windows"))]
fn run_elevated_rename(_endpoint_id: &str, _name: &str) -> Result<u32, String> {
    Err("unsupported platform".to_owned())
}

fn logs_dir() -> Option<std::path::PathBuf> {
    let dirs = ProjectDirs::from("dev", "pambudi", "Voise")?;
    Some(dirs.data_local_dir().join("logs"))
}

fn init_logging() {
    let Some(dirs) = ProjectDirs::from("dev", "pambudi", "Voise") else {
        return;
    };
    let log_dir = dirs.data_local_dir().join("logs");
    if fs::create_dir_all(&log_dir).is_err() {
        return;
    }
    let log_path = log_dir.join("voise.log");
    let truncate = fs::metadata(&log_path)
        .map(|m| m.len() > 5 * 1024 * 1024)
        .unwrap_or(false);
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(!truncate)
        .truncate(truncate)
        .open(&log_path);
    if let Ok(f) = file {
        let inner = WriteLogger::new(LevelFilter::Info, LogConfig::default(), f);
        let logger = QuietDependencyLogger { inner };
        if log::set_boxed_logger(Box::new(logger)).is_ok() {
            log::set_max_level(LevelFilter::Info);
        }
    }
}

struct QuietDependencyLogger {
    inner: Box<WriteLogger<fs::File>>,
}

impl QuietDependencyLogger {
    fn is_noisy_target(target: &str) -> bool {
        target.starts_with("deep_filter")
            || target.starts_with("df::")
            || target == "df"
            || target.starts_with("tract")
    }
}

impl log::Log for QuietDependencyLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        if Self::is_noisy_target(metadata.target()) && metadata.level() > log::Level::Error {
            return false;
        }
        self.inner.enabled(metadata)
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            self.inner.log(record);
        }
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_owned());
        let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_owned()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_owned()
        };
        error!("panic in thread '{name}' at {location}: {message}");
        log::logger().flush();
        previous(info);
    }));
}

fn guard_ptt_mode(cmd: EngineCommand, hotkeys_available: bool) -> EngineCommand {
    match cmd {
        EngineCommand::SetPushToTalkMode {
            enabled: true,
            release_delay_ms,
        } if !hotkeys_available => EngineCommand::SetPushToTalkMode {
            enabled: false,
            release_delay_ms,
        },
        other => other,
    }
}

struct CoordinatorArgs {
    config: VoiseConfig,
    config_path: Option<PathBuf>,
    window_visible: bool,
    ui_visible: Arc<AtomicBool>,
    telemetry: Arc<AtomicTelemetry>,
    shared_shortcuts: Arc<RwLock<voise_core::ShortcutMap>>,
    recording_shortcut: Arc<AtomicBool>,
    hotkeys_available: bool,
    audio: Option<AudioEngineHandle>,
    tray: Option<TrayHandle>,
    egui_ctx: egui::Context,
    outbound_rx: Receiver<UiOutboundAction>,
    hotkey_rx: Receiver<HotkeyEvent>,
    host_sync_tx: Sender<HostUiSync>,
    shutdown_rx: Receiver<()>,
}

fn spawn_coordinator(args: CoordinatorArgs) -> thread::JoinHandle<()> {
    thread::Builder::new()
        .name("voise-coordinator".to_owned())
        .spawn(move || {
            let mut config = args.config;
            let config_path = args.config_path;
            let mut window_visible = args.window_visible;
            let mut muted = false;
            let mut hear_myself = false;
            let mut ptt_held = false;
            let mut trim_countdown: u8 = 3;
            let audio = args.audio;
            let tray = args.tray;
            let egui_ctx = args.egui_ctx;
            let tray_events = TrayIconEvent::receiver();
            let menu_events = MenuEvent::receiver();
            let mem_tick = tick(Duration::from_secs(1));
            let (rename_done_tx, rename_done_rx) = crossbeam_channel::bounded::<()>(1);
            let mut rename_in_flight = false;

            let send_audio = |cmd: EngineCommand| {
                if let Some(engine) = audio.as_ref() {
                    engine.send(cmd);
                }
            };

            let persist_config = |cfg: &VoiseConfig| {
                if let Some(path) = config_path.as_deref()
                    && let Err(err) = cfg.save_to_path(path)
                {
                    warn!("failed to save config: {err}");
                }
            };

            let sync_tray = |cfg: &VoiseConfig, is_muted: bool| {
                if let Some(handle) = tray.as_ref() {
                    handle.sync(TrayVisualState {
                        engine_power: cfg.engine_power,
                        muted: is_muted,
                        noise_reduction_enabled: cfg.noise_reduction_enabled,
                        denoiser_engine: cfg.denoiser_engine,
                    });
                }
            };

            let ui_visible = args.ui_visible;
            let mut quit_requested_at: Option<Instant> = None;
            let mut force_exit = false;
            let mut visibility_mismatch: u8 = 0;

            let show_window = |visible: &mut bool| {
                if !*visible {
                    send_audio(EngineCommand::RefreshDevices);
                }
                *visible = true;
                ui_visible.store(true, Ordering::Release);
                egui_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                egui_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                egui_ctx.request_repaint();
            };

            let hide_window = |visible: &mut bool| {
                *visible = false;
                ui_visible.store(false, Ordering::Release);
                egui_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                memory::trim_allocator();
            };

            let request_quit = |sync_tx: &Sender<HostUiSync>, at: &mut Option<Instant>| {
                if at.is_none() {
                    *at = Some(Instant::now());
                    thread::Builder::new()
                        .name("voise-quit-watchdog".to_owned())
                        .spawn(|| {
                            thread::sleep(QUIT_WATCHDOG);
                            std::process::exit(0);
                        })
                        .ok();
                }
                let _ = sync_tx.try_send(HostUiSync::ForceQuit);
                egui_ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                egui_ctx.request_repaint();
            };

            args.telemetry.set_working_set_mb(memory::working_set_mb());

            let mut overlay_host = overlay::OverlayHost::default();
            let mut sound_watch_until: Option<Instant> = None;

            loop {
                let sound_playing =
                    overlay_host.is_enabled() && args.telemetry.any_sound_playing();
                if sound_watch_until.is_some_and(|until| Instant::now() >= until) {
                    sound_watch_until = None;
                }
                let shown_muted = muted && !(ptt_held && config.ptt_overrides_mute);
                overlay_host.sync(&config, shown_muted, sound_playing);
                let overlay_poll = if overlay_host.is_enabled()
                    && (sound_playing || sound_watch_until.is_some())
                {
                    tick(OVERLAY_SOUND_POLL)
                } else {
                    never()
                };

                select! {
                    recv(args.shutdown_rx) -> _ => {
                        break;
                    }
                    recv(overlay_poll) -> _ => {}
                    recv(mem_tick) -> _ => {
                        if trim_countdown > 0 {
                            trim_countdown -= 1;
                            if trim_countdown == 0 {
                                memory::trim_allocator();
                            }
                        }
                        args.telemetry.set_working_set_mb(memory::working_set_mb());
                        match main_window_visible() {
                            Some(actual) if actual != window_visible => visibility_mismatch += 1,
                            _ => visibility_mismatch = 0,
                        }
                        if visibility_mismatch >= 2 {
                            visibility_mismatch = 0;
                            let actual = !window_visible;
                            if actual {
                                send_audio(EngineCommand::RefreshDevices);
                            }
                            window_visible = actual;
                            ui_visible.store(actual, Ordering::Release);
                            egui_ctx.request_repaint();
                        }
                        if let Some(at) = quit_requested_at
                            && at.elapsed() >= QUIT_UI_GRACE
                        {
                            force_exit = true;
                            break;
                        }
                    }
                    recv(args.outbound_rx) -> msg => {
                        let Ok(action) = msg else {
                            break;
                        };
                        match action {
                            UiOutboundAction::Engine(cmd) => {
                                let cmd = guard_ptt_mode(cmd, args.hotkeys_available);
                                match &cmd {
                                    EngineCommand::SetEnginePower(p) => {
                                        config.engine_power = *p;
                                        sync_tray(&config, muted);
                                    }
                                    EngineCommand::SetMuted(m) => {
                                        muted = *m;
                                        sync_tray(&config, muted);
                                    }
                                    EngineCommand::SetHearMyself(h) => {
                                        hear_myself = *h;
                                    }
                                    EngineCommand::SetNoiseReductionEnabled(n) => {
                                        config.noise_reduction_enabled = *n;
                                        sync_tray(&config, muted);
                                    }
                                    EngineCommand::SetDenoiserEngine(e) => {
                                        config.denoiser_engine = *e;
                                        trim_countdown = 4;
                                        sync_tray(&config, muted);
                                    }
                                    EngineCommand::SetPreset(p) => {
                                        config.active_preset = *p;
                                    }
                                    EngineCommand::SetVoice(v) => {
                                        config.set_active_voice(*v);
                                    }
                                    EngineCommand::SetVoiceParams(p) => {
                                        config.voices = p.clamped();
                                    }
                                    EngineCommand::PlaySound(_) => {
                                        sound_watch_until =
                                            Some(Instant::now() + OVERLAY_SOUND_START_GRACE);
                                    }
                                    _ => {}
                                }
                                send_audio(cmd);
                            }
                            UiOutboundAction::SaveConfig(next_cfg) => {
                                let ptt_changed = config.shortcuts.ptt_combo()
                                    != next_cfg.shortcuts.ptt_combo()
                                    || config.shortcuts.ptt_release_delay_ms
                                        != next_cfg.shortcuts.ptt_release_delay_ms;
                                config = next_cfg;
                                if ptt_changed {
                                    send_audio(EngineCommand::SetPushToTalkMode {
                                        enabled: args.hotkeys_available
                                            && config.shortcuts.ptt_combo().is_some(),
                                        release_delay_ms: config.shortcuts.ptt_release_delay_ms,
                                    });
                                }
                                if let Ok(mut guard) = args.shared_shortcuts.write() {
                                    *guard = config.shortcuts.clone();
                                }
                                info!(
                                    "hotkey map updated: {} bindings",
                                    config.shortcuts.bindings.len()
                                );
                                sync_tray(&config, muted);
                                persist_config(&config);
                            }
                            UiOutboundAction::SetRecordingShortcut(rec) => {
                                args.recording_shortcut.store(rec, Ordering::Release);
                            }
                            UiOutboundAction::SetLaunchAtStartup(enabled) => {
                                config.launch_at_startup = enabled;
                                if let Err(err) = startup::set_launch_at_startup(enabled) {
                                    warn!("failed to update startup registry: {err}");
                                }
                                persist_config(&config);
                            }
                            UiOutboundAction::RequestHideToTray => {
                                hide_window(&mut window_visible);
                            }
                            UiOutboundAction::RequestQuit => {
                                request_quit(&args.host_sync_tx, &mut quit_requested_at);
                            }
                            UiOutboundAction::RefreshStats => {
                                memory::trim_allocator();
                                args.telemetry.set_working_set_mb(memory::working_set_mb());
                                egui_ctx.request_repaint();
                            }
                            UiOutboundAction::StartDiagnosticCapture => {
                                if let Some(dir) = logs_dir() {
                                    send_audio(EngineCommand::StartDiagnosticCapture {
                                        dir: dir.to_string_lossy().into_owned(),
                                    });
                                } else {
                                    warn!("diagnostic capture skipped: no logs folder");
                                }
                            }
                            UiOutboundAction::RenameVirtualMic { endpoint_id } => {
                                if rename_in_flight {
                                    continue;
                                }
                                rename_in_flight = true;
                                let done_tx = rename_done_tx.clone();
                                let spawned = thread::Builder::new()
                                    .name("voise-rename-mic".to_owned())
                                    .spawn(move || {
                                        match run_elevated_rename(
                                            &endpoint_id,
                                            VOISE_MICROPHONE_NAME,
                                        ) {
                                            Ok(0) => info!("virtual mic renamed"),
                                            Ok(code) => warn!(
                                                "virtual mic rename exited with code {code}"
                                            ),
                                            Err(err) => warn!("virtual mic rename failed: {err}"),
                                        }
                                        let _ = done_tx.send(());
                                    });
                                if let Err(err) = spawned {
                                    warn!("failed to spawn rename thread: {err}");
                                    rename_in_flight = false;
                                }
                            }
                        }
                    }
                    recv(rename_done_rx) -> _ => {
                        rename_in_flight = false;
                        send_audio(EngineCommand::RefreshDevices);
                        egui_ctx.request_repaint();
                    }
                    recv(args.hotkey_rx) -> msg => {
                        let Ok(ev) = msg else {
                            continue;
                        };
                        match ev {
                            HotkeyEvent::PttChanged(active) => {
                                ptt_held = active;
                                if muted && config.ptt_overrides_mute {
                                    sync_tray(&config, !active);
                                }
                                send_audio(EngineCommand::SetPushToTalkActive(active));
                                let _ = args.host_sync_tx.try_send(HostUiSync::SetPttActive(active));
                                if window_visible {
                                    egui_ctx.request_repaint();
                                }
                            }
                            HotkeyEvent::PlaySound(sound_id) => {
                                sound_watch_until =
                                    Some(Instant::now() + OVERLAY_SOUND_START_GRACE);
                                send_audio(EngineCommand::PlaySound(sound_id));
                                if window_visible {
                                    egui_ctx.request_repaint();
                                }
                            }
                            HotkeyEvent::SetVoice(voice) => {
                                config.set_active_voice(voice);
                                send_audio(EngineCommand::SetVoice(voice));
                                let _ = args.host_sync_tx.try_send(HostUiSync::SetVoice(voice));
                                persist_config(&config);
                                if window_visible {
                                    egui_ctx.request_repaint();
                                }
                            }
                            HotkeyEvent::Action(action) => {
                                match action {
                                    ShortcutAction::SwapVoice => {
                                        let target = config.swap_voice_target();
                                        config.set_active_voice(target);
                                        send_audio(EngineCommand::SetVoice(target));
                                        let _ =
                                            args.host_sync_tx.try_send(HostUiSync::SetVoice(target));
                                        persist_config(&config);
                                    }
                                    ShortcutAction::SwapPreset => {
                                        config.active_preset = config.active_preset.swapped();
                                        let eq = config.active_eq();
                                        send_audio(EngineCommand::SetPreset(config.active_preset));
                                        send_audio(EngineCommand::SetEq(eq));
                                        let _ = args
                                            .host_sync_tx
                                            .try_send(HostUiSync::SetPreset(config.active_preset));
                                        persist_config(&config);
                                    }
                                    ShortcutAction::ProcessingOn => {
                                        config.engine_power = true;
                                        send_audio(EngineCommand::SetEnginePower(true));
                                        let _ = args
                                            .host_sync_tx
                                            .try_send(HostUiSync::SetEnginePower(true));
                                        sync_tray(&config, muted);
                                        persist_config(&config);
                                    }
                                    ShortcutAction::ProcessingOff => {
                                        config.engine_power = false;
                                        send_audio(EngineCommand::SetEnginePower(false));
                                        let _ = args
                                            .host_sync_tx
                                            .try_send(HostUiSync::SetEnginePower(false));
                                        sync_tray(&config, muted);
                                        persist_config(&config);
                                    }
                                    ShortcutAction::ProcessingToggle => {
                                        config.engine_power = !config.engine_power;
                                        send_audio(EngineCommand::SetEnginePower(
                                            config.engine_power,
                                        ));
                                        let _ = args.host_sync_tx.try_send(
                                            HostUiSync::SetEnginePower(config.engine_power),
                                        );
                                        sync_tray(&config, muted);
                                        persist_config(&config);
                                    }
                                    ShortcutAction::HearMyselfOn => {
                                        hear_myself = true;
                                        send_audio(EngineCommand::SetHearMyself(true));
                                        let _ = args
                                            .host_sync_tx
                                            .try_send(HostUiSync::SetHearMyself(true));
                                    }
                                    ShortcutAction::HearMyselfOff => {
                                        hear_myself = false;
                                        send_audio(EngineCommand::SetHearMyself(false));
                                        let _ = args
                                            .host_sync_tx
                                            .try_send(HostUiSync::SetHearMyself(false));
                                    }
                                    ShortcutAction::HearMyselfToggle => {
                                        hear_myself = !hear_myself;
                                        send_audio(EngineCommand::SetHearMyself(hear_myself));
                                        let _ = args
                                            .host_sync_tx
                                            .try_send(HostUiSync::SetHearMyself(hear_myself));
                                    }
                                    ShortcutAction::NoiseReductionToggle => {
                                        config.noise_reduction_enabled =
                                            !config.noise_reduction_enabled;
                                        send_audio(EngineCommand::SetNoiseReductionEnabled(
                                            config.noise_reduction_enabled,
                                        ));
                                        let _ = args.host_sync_tx.try_send(
                                            HostUiSync::SetNoiseReductionEnabled(
                                                config.noise_reduction_enabled,
                                            ),
                                        );
                                        sync_tray(&config, muted);
                                        persist_config(&config);
                                    }
                                    ShortcutAction::SwitchDenoiser => {
                                        config.denoiser_engine = config.denoiser_engine.toggled();
                                        trim_countdown = 4;
                                        send_audio(EngineCommand::SetDenoiserEngine(
                                            config.denoiser_engine,
                                        ));
                                        let _ = args.host_sync_tx.try_send(
                                            HostUiSync::SetDenoiserEngine(config.denoiser_engine),
                                        );
                                        sync_tray(&config, muted);
                                        persist_config(&config);
                                    }
                                    ShortcutAction::MuteToggle => {
                                        muted = !muted;
                                        send_audio(EngineCommand::SetMuted(muted));
                                        let _ = args
                                            .host_sync_tx
                                            .try_send(HostUiSync::SetMuted(muted));
                                        sync_tray(&config, muted);
                                    }
                                    ShortcutAction::BringToFront => {
                                        show_window(&mut window_visible);
                                    }
                                    ShortcutAction::StopAllSounds => {
                                        send_audio(EngineCommand::StopAllSounds);
                                    }
                                    ShortcutAction::PushToTalk => {}
                                }
                                if window_visible {
                                    egui_ctx.request_repaint();
                                }
                            }
                        }
                    }
                    recv(tray_events) -> msg => {
                        if let Ok(TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }) = msg
                        {
                            if window_visible {
                                hide_window(&mut window_visible);
                            } else {
                                show_window(&mut window_visible);
                            }
                        }
                    }
                    recv(menu_events) -> msg => {
                        let Ok(ev) = msg else {
                            continue;
                        };
                        match ev.id.as_ref() {
                            MENU_ID_SHOW_HIDE => {
                                if window_visible {
                                    hide_window(&mut window_visible);
                                } else {
                                    show_window(&mut window_visible);
                                }
                            }
                            MENU_ID_MUTE => {
                                muted = !muted;
                                send_audio(EngineCommand::SetMuted(muted));
                                let _ = args.host_sync_tx.try_send(HostUiSync::SetMuted(muted));
                                sync_tray(&config, muted);
                                if window_visible {
                                    egui_ctx.request_repaint();
                                }
                            }
                            MENU_ID_NOISE_REDUCTION => {
                                config.noise_reduction_enabled = !config.noise_reduction_enabled;
                                send_audio(EngineCommand::SetNoiseReductionEnabled(
                                    config.noise_reduction_enabled,
                                ));
                                let _ = args.host_sync_tx.try_send(
                                    HostUiSync::SetNoiseReductionEnabled(
                                        config.noise_reduction_enabled,
                                    ),
                                );
                                sync_tray(&config, muted);
                                persist_config(&config);
                                if window_visible {
                                    egui_ctx.request_repaint();
                                }
                            }
                            MENU_ID_ENGINE_RNNOISE => {
                                config.denoiser_engine = DenoiserEngine::Rnnoise;
                                send_audio(EngineCommand::SetDenoiserEngine(
                                    DenoiserEngine::Rnnoise,
                                ));
                                let _ = args.host_sync_tx.try_send(HostUiSync::SetDenoiserEngine(
                                    DenoiserEngine::Rnnoise,
                                ));
                                sync_tray(&config, muted);
                                persist_config(&config);
                                if window_visible {
                                    egui_ctx.request_repaint();
                                }
                            }
                            MENU_ID_ENGINE_DF3 => {
                                config.denoiser_engine = DenoiserEngine::DeepFilterNet3;
                                trim_countdown = 4;
                                send_audio(EngineCommand::SetDenoiserEngine(
                                    DenoiserEngine::DeepFilterNet3,
                                ));
                                let _ = args.host_sync_tx.try_send(HostUiSync::SetDenoiserEngine(
                                    DenoiserEngine::DeepFilterNet3,
                                ));
                                sync_tray(&config, muted);
                                persist_config(&config);
                                if window_visible {
                                    egui_ctx.request_repaint();
                                }
                            }
                            MENU_ID_QUIT => {
                                request_quit(&args.host_sync_tx, &mut quit_requested_at);
                            }
                            _ => {}
                        }
                    }
                }
            }

            drop(tray);
            if let Some(engine) = audio {
                engine.shutdown();
            }
            if force_exit {
                std::process::exit(0);
            }
        })
        .expect("spawn coordinator thread")
}

fn pick_files_mode() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    let pos = args
        .iter()
        .position(|a| a == voise_ui::file_picker::PICK_FILES_FLAG)?;
    let kind = args.get(pos + 1).map_or("", String::as_str);
    Some(voise_ui::file_picker::run_picker_process(kind))
}

fn main() -> eframe::Result {
    if let Some(code) = pick_files_mode() {
        std::process::exit(code);
    }

    if let Some(code) = rename_endpoint_elevated_mode() {
        std::process::exit(code);
    }

    let Some(_instance_guard) = SingleInstanceGuard::acquire() else {
        return Ok(());
    };

    init_logging();
    install_panic_hook();
    info!("starting Voise");

    let config_path = VoiseConfig::default_config_path();
    let initial_config = match config_path.as_deref() {
        Some(path) => {
            let loaded = VoiseConfig::load_from_path(path);
            if let Some(backup) = loaded.recovered_from_corrupt {
                warn!("corrupt config backed up to {}", backup.display());
            }
            loaded.config
        }
        None => VoiseConfig::default(),
    };

    let start_hidden =
        std::env::args().any(|a| a == "--minimized") && initial_config.start_minimized;

    let telemetry = Arc::new(AtomicTelemetry::new());
    let shared_shortcuts = Arc::new(RwLock::new(initial_config.shortcuts.clone()));
    let recording_shortcut = Arc::new(AtomicBool::new(false));

    let (engine_event_tx, engine_event_rx) = crossbeam_channel::bounded::<EngineEvent>(64);
    let (outbound_tx, outbound_rx) = crossbeam_channel::bounded::<UiOutboundAction>(64);
    let (recorded_combo_tx, recorded_combo_rx) = crossbeam_channel::bounded::<KeyCombo>(16);
    let (hotkey_tx, hotkey_rx) = crossbeam_channel::bounded::<HotkeyEvent>(64);
    let (host_sync_tx, host_sync_rx) = crossbeam_channel::bounded::<HostUiSync>(64);
    let (shutdown_tx, shutdown_rx) = crossbeam_channel::bounded::<()>(1);

    voise_audio::set_trim_hook(memory::trim_allocator);

    let audio = match AudioEngineHandle::start(
        initial_config.clone(),
        Arc::clone(&telemetry),
        engine_event_tx,
    ) {
        Ok(handle) => Some(handle),
        Err(err) => {
            warn!("audio engine failed to start: {err}");
            None
        }
    };

    let ui_visible = Arc::new(AtomicBool::new(!start_hidden));

    let _hotkeys = match HotkeyListener::start(
        Arc::clone(&shared_shortcuts),
        Arc::clone(&recording_shortcut),
        hotkey_tx,
        recorded_combo_tx,
    ) {
        Ok(listener) => Some(listener),
        Err(err) => {
            warn!("global hotkey listener failed to start: {err}");
            None
        }
    };
    let hotkeys_available = _hotkeys.is_some();

    if let Some(handle) = audio.as_ref() {
        handle.send(guard_ptt_mode(
            EngineCommand::SetPushToTalkMode {
                enabled: initial_config.shortcuts.ptt_combo().is_some(),
                release_delay_ms: initial_config.shortcuts.ptt_release_delay_ms,
            },
            hotkeys_available,
        ));
    }

    let tray = match TrayHandle::start(TrayVisualState {
        engine_power: initial_config.engine_power,
        muted: false,
        noise_reduction_enabled: initial_config.noise_reduction_enabled,
        denoiser_engine: initial_config.denoiser_engine,
    }) {
        Ok(handle) => Some(handle),
        Err(err) => {
            warn!("system tray failed to start: {err}");
            None
        }
    };

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Voise")
            .with_app_id("voise")
            .with_inner_size([1060.0, 640.0])
            .with_min_inner_size([900.0, 600.0])
            .with_icon(icons::window_icon_data())
            .with_visible(!start_hidden),
        centered: true,
        persist_window: false,
        ..Default::default()
    };

    let coordinator_handle_slot: Arc<std::sync::Mutex<Option<thread::JoinHandle<()>>>> =
        Arc::new(std::sync::Mutex::new(None));
    let coord_slot_for_cb = Arc::clone(&coordinator_handle_slot);

    let run_result = eframe::run_native(
        "Voise",
        native_options,
        Box::new(move |cc| {
            let coord = spawn_coordinator(CoordinatorArgs {
                config: initial_config.clone(),
                config_path,
                window_visible: !start_hidden,
                ui_visible: Arc::clone(&ui_visible),
                telemetry: Arc::clone(&telemetry),
                shared_shortcuts: Arc::clone(&shared_shortcuts),
                recording_shortcut: Arc::clone(&recording_shortcut),
                hotkeys_available,
                audio,
                tray,
                egui_ctx: cc.egui_ctx.clone(),
                outbound_rx,
                hotkey_rx,
                host_sync_tx,
                shutdown_rx,
            });
            if let Ok(mut guard) = coord_slot_for_cb.lock() {
                *guard = Some(coord);
            }

            Ok(Box::new(
                VoiseUiApp::new(
                    cc,
                    initial_config,
                    telemetry,
                    outbound_tx,
                    engine_event_rx,
                    recorded_combo_rx,
                    Some(BUNDLED_FONTS),
                )
                .with_visibility_flag(ui_visible)
                .with_host_sync(host_sync_rx),
            ))
        }),
    );

    let _ = shutdown_tx.try_send(());
    if let Ok(mut guard) = coordinator_handle_slot.lock()
        && let Some(handle) = guard.take()
    {
        let _ = handle.join();
    }

    run_result
}
