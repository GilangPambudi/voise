use crate::icons::{TrayIconVisual, render_pixel_v_rgba};
use crossbeam_channel::{Receiver, Sender};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::{self, JoinHandle};
use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use voise_core::DenoiserEngine;

pub const MENU_ID_SHOW_HIDE: &str = "voise_show_hide";
pub const MENU_ID_MUTE: &str = "voise_mute";
pub const MENU_ID_NOISE_REDUCTION: &str = "voise_noise_reduction";
pub const MENU_ID_ENGINE_RNNOISE: &str = "voise_engine_rnnoise";
pub const MENU_ID_ENGINE_DF3: &str = "voise_engine_df3";
pub const MENU_ID_QUIT: &str = "voise_quit";

#[derive(Debug, Clone, Copy)]
pub struct TrayVisualState {
    pub engine_power: bool,
    pub muted: bool,
    pub noise_reduction_enabled: bool,
    pub denoiser_engine: DenoiserEngine,
}

impl TrayVisualState {
    pub fn icon_visual(self) -> TrayIconVisual {
        if self.muted {
            TrayIconVisual::Muted
        } else if !self.engine_power {
            TrayIconVisual::Bypassed
        } else {
            TrayIconVisual::Active
        }
    }

    pub fn tooltip(self) -> String {
        if self.muted {
            "Voise - Muted".to_owned()
        } else if !self.engine_power {
            "Voise - Off (Bypassed)".to_owned()
        } else if self.noise_reduction_enabled {
            format!("Voise - {}", self.denoiser_engine.display_name())
        } else {
            "Voise - Noise Reduction Off".to_owned()
        }
    }
}

struct TrayController {
    tray: TrayIcon,
    mute_item: CheckMenuItem,
    nr_item: CheckMenuItem,
    rnnoise_item: CheckMenuItem,
    df3_item: CheckMenuItem,
    last_visual: TrayIconVisual,
    last_tooltip: String,
}

impl TrayController {
    fn create(initial: TrayVisualState) -> Result<Self, String> {
        let menu = Menu::new();
        let show_hide = MenuItem::with_id(MENU_ID_SHOW_HIDE, "Show / Hide Voise", true, None);
        let sep_1 = PredefinedMenuItem::separator();
        let mute_item =
            CheckMenuItem::with_id(MENU_ID_MUTE, "Mute Microphone", true, initial.muted, None);
        let nr_item = CheckMenuItem::with_id(
            MENU_ID_NOISE_REDUCTION,
            "Noise Reduction",
            true,
            initial.noise_reduction_enabled,
            None,
        );
        let sep_2 = PredefinedMenuItem::separator();
        let rnnoise_item = CheckMenuItem::with_id(
            MENU_ID_ENGINE_RNNOISE,
            "RNNoise (Lite)",
            true,
            initial.denoiser_engine == DenoiserEngine::Rnnoise,
            None,
        );
        let df3_item = CheckMenuItem::with_id(
            MENU_ID_ENGINE_DF3,
            "DeepFilterNet3 (Deep)",
            true,
            initial.denoiser_engine == DenoiserEngine::DeepFilterNet3,
            None,
        );
        let sep_3 = PredefinedMenuItem::separator();
        let quit_item = MenuItem::with_id(MENU_ID_QUIT, "Quit Voise", true, None);

        menu.append(&show_hide).map_err(|e| e.to_string())?;
        menu.append(&sep_1).map_err(|e| e.to_string())?;
        menu.append(&mute_item).map_err(|e| e.to_string())?;
        menu.append(&nr_item).map_err(|e| e.to_string())?;
        menu.append(&sep_2).map_err(|e| e.to_string())?;
        menu.append(&rnnoise_item).map_err(|e| e.to_string())?;
        menu.append(&df3_item).map_err(|e| e.to_string())?;
        menu.append(&sep_3).map_err(|e| e.to_string())?;
        menu.append(&quit_item).map_err(|e| e.to_string())?;

        let visual = initial.icon_visual();
        let tooltip = initial.tooltip();
        let icon = build_tray_icon(visual)?;

        let tray = TrayIconBuilder::new()
            .with_id("voise_tray")
            .with_menu(Box::new(menu))
            .with_icon(icon)
            .with_tooltip(&tooltip)
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| e.to_string())?;

        Ok(Self {
            tray,
            mute_item,
            nr_item,
            rnnoise_item,
            df3_item,
            last_visual: visual,
            last_tooltip: tooltip,
        })
    }

    fn sync(&mut self, next: TrayVisualState) {
        self.mute_item.set_checked(next.muted);
        self.nr_item.set_checked(next.noise_reduction_enabled);
        self.rnnoise_item
            .set_checked(next.denoiser_engine == DenoiserEngine::Rnnoise);
        self.df3_item
            .set_checked(next.denoiser_engine == DenoiserEngine::DeepFilterNet3);

        let visual = next.icon_visual();
        if visual != self.last_visual
            && let Ok(icon) = build_tray_icon(visual)
        {
            let _ = self.tray.set_icon(Some(icon));
            self.last_visual = visual;
        }

        let tooltip = next.tooltip();
        if tooltip != self.last_tooltip {
            let _ = self.tray.set_tooltip(Some(&tooltip));
            self.last_tooltip = tooltip;
        }
    }
}

fn build_tray_icon(visual: TrayIconVisual) -> Result<Icon, String> {
    let rgba = render_pixel_v_rgba(32, visual);
    Icon::from_rgba(rgba, 32, 32).map_err(|e| e.to_string())
}

pub struct TrayHandle {
    sync_tx: Sender<TrayVisualState>,
    thread_id: Arc<AtomicU32>,
    handle: Option<JoinHandle<()>>,
}

#[cfg(target_os = "windows")]
const WM_TRAY_SYNC: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;

impl TrayHandle {
    #[cfg(target_os = "windows")]
    pub fn start(initial: TrayVisualState) -> Result<Self, String> {
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, MSG, PeekMessageW, PM_NOREMOVE, TranslateMessage,
        };

        let (sync_tx, sync_rx): (Sender<TrayVisualState>, Receiver<TrayVisualState>) =
            crossbeam_channel::bounded(16);
        let (init_tx, init_rx) = crossbeam_channel::bounded::<Result<(), String>>(1);
        let thread_id = Arc::new(AtomicU32::new(0));
        let tid_ref = Arc::clone(&thread_id);

        let handle = thread::Builder::new()
            .name("voise-tray".to_owned())
            .spawn(move || {
                let mut msg = MSG::default();
                let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE) };
                let tid = unsafe { GetCurrentThreadId() };
                tid_ref.store(tid, Ordering::Release);

                let mut controller = match TrayController::create(initial) {
                    Ok(c) => {
                        let _ = init_tx.send(Ok(()));
                        c
                    }
                    Err(err) => {
                        let _ = init_tx.send(Err(err));
                        return;
                    }
                };

                while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                    if msg.message == WM_TRAY_SYNC {
                        let mut latest = None;
                        while let Ok(next) = sync_rx.try_recv() {
                            latest = Some(next);
                        }
                        if let Some(state) = latest {
                            controller.sync(state);
                        }
                    } else {
                        let _ = unsafe { TranslateMessage(&msg) };
                        unsafe { DispatchMessageW(&msg) };
                    }
                }
            })
            .map_err(|e| e.to_string())?;

        match init_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                sync_tx,
                thread_id,
                handle: Some(handle),
            }),
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = handle.join();
                Err("tray thread exited unexpectedly".to_owned())
            }
        }
    }

    #[cfg(target_os = "linux")]
    pub fn start(initial: TrayVisualState) -> Result<Self, String> {
        let (sync_tx, sync_rx): (Sender<TrayVisualState>, Receiver<TrayVisualState>) =
            crossbeam_channel::bounded(16);
        let (init_tx, init_rx) = crossbeam_channel::bounded::<Result<(), String>>(1);
        let running = Arc::new(AtomicU32::new(1));
        let running_ref = Arc::clone(&running);

        let handle = thread::Builder::new()
            .name("voise-tray".to_owned())
            .spawn(move || {
                let mut controller = match TrayController::create(initial) {
                    Ok(c) => {
                        let _ = init_tx.send(Ok(()));
                        c
                    }
                    Err(err) => {
                        let _ = init_tx.send(Err(err));
                        return;
                    }
                };
                while running_ref.load(Ordering::Acquire) != 0 {
                    match sync_rx.recv_timeout(std::time::Duration::from_millis(250)) {
                        Ok(state) => {
                            let mut latest = state;
                            while let Ok(next) = sync_rx.try_recv() {
                                latest = next;
                            }
                            controller.sync(latest);
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .map_err(|e| e.to_string())?;

        match init_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                sync_tx,
                thread_id: running,
                handle: Some(handle),
            }),
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = handle.join();
                Err("tray thread exited unexpectedly".to_owned())
            }
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    pub fn start(_initial: TrayVisualState) -> Result<Self, String> {
        let (sync_tx, _sync_rx) = crossbeam_channel::bounded(16);
        Ok(Self {
            sync_tx,
            thread_id: Arc::new(AtomicU32::new(0)),
            handle: None,
        })
    }

    pub fn sync(&self, next: TrayVisualState) {
        let _ = self.sync_tx.try_send(next);
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

            let tid = self.thread_id.load(Ordering::Acquire);
            if tid != 0 {
                let _ = unsafe { PostThreadMessageW(tid, WM_TRAY_SYNC, WPARAM(0), LPARAM(0)) };
            }
        }
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};

            let tid = self.thread_id.swap(0, Ordering::AcqRel);
            if tid != 0 {
                let _ = unsafe { PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0)) };
            }
        }
        #[cfg(target_os = "linux")]
        self.thread_id.store(0, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
