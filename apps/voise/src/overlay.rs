use log::warn;
use voise_core::{OverlayConfig, OverlayView, ThemeMode, VoiseConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayRequest {
    pub config: OverlayConfig,
    pub view: OverlayView,
    pub theme: ThemeMode,
}

#[derive(Default)]
pub struct OverlayHost {
    window: Option<imp::OverlayWindow>,
    last: Option<OverlayRequest>,
    failed: bool,
}

impl OverlayHost {
    pub fn is_enabled(&self) -> bool {
        self.last.is_some_and(|req| req.config.enabled)
    }

    pub fn sync(&mut self, config: &VoiseConfig, muted: bool, sound_playing: bool) {
        let request = OverlayRequest {
            config: config.overlay.clamped(),
            view: OverlayView::new(muted, config.active_voice, sound_playing),
            theme: config.theme,
        };
        if self.last == Some(request) {
            return;
        }
        let was_enabled = self.is_enabled();
        self.last = Some(request);
        if !request.config.enabled {
            self.window = None;
            return;
        }
        if !was_enabled {
            self.failed = false;
        }
        if self.window.is_none() && !self.failed {
            match imp::OverlayWindow::start() {
                Ok(window) => self.window = Some(window),
                Err(err) => {
                    warn!("status overlay unavailable: {err}");
                    self.failed = true;
                }
            }
        }
        if let Some(window) = self.window.as_ref() {
            window.update(request);
        }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::OverlayRequest;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use voise_core::{ScreenRect, overlay_position};
    use voise_ui::overlay_art::{OverlayArt, OverlayImage};
    use windows::Win32::Foundation::{
        COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
        GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, ReleaseDC,
        SelectObject,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
        SetThreadDpiAwarenessContext,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        HWND_TOPMOST, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindow, TranslateMessage,
        ULW_ALPHA, UpdateLayeredWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE,
        WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_SETTINGCHANGE, WNDCLASSW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows_core::PCWSTR;

    const WM_OVERLAY_UPDATE: u32 = WM_APP + 1;

    type Pending = Arc<Mutex<Option<OverlayRequest>>>;

    struct ThreadState {
        pending: Pending,
        current: Option<OverlayRequest>,
        art: Option<OverlayArt>,
        shown: bool,
    }

    thread_local! {
        static STATE: RefCell<Option<ThreadState>> = const { RefCell::new(None) };
    }

    fn primary_monitor() -> Option<(ScreenRect, f32)> {
        let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        if monitor.is_invalid() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            return None;
        }
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let scale = match unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) } {
            Ok(()) if dpi_x > 0 => dpi_x as f32 / 96.0,
            _ => 1.0,
        };
        let rect = ScreenRect {
            left: info.rcMonitor.left,
            top: info.rcMonitor.top,
            right: info.rcMonitor.right,
            bottom: info.rcMonitor.bottom,
        };
        Some((rect, scale))
    }

    fn present(hwnd: HWND, image: &OverlayImage, x: i32, y: i32) -> Result<(), String> {
        let width = image.width as i32;
        let height = image.height as i32;
        if width <= 0 || height <= 0 || image.bgra.len() != (width * height * 4) as usize {
            return Err("overlay image has no pixels".to_owned());
        }
        let screen = unsafe { GetDC(None) };
        if screen.is_invalid() {
            return Err("GetDC failed".to_owned());
        }
        let memory_dc = unsafe { CreateCompatibleDC(Some(screen)) };
        if memory_dc.is_invalid() {
            unsafe { ReleaseDC(None, screen) };
            return Err("CreateCompatibleDC failed".to_owned());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let result = match unsafe {
            CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        } {
            Ok(bitmap) if !bits.is_null() => {
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        image.bgra.as_ptr(),
                        bits.cast::<u8>(),
                        image.bgra.len(),
                    );
                }
                let previous = unsafe { SelectObject(memory_dc, bitmap.into()) };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let destination = POINT { x, y };
                let size = SIZE {
                    cx: width,
                    cy: height,
                };
                let source = POINT { x: 0, y: 0 };
                let updated = unsafe {
                    UpdateLayeredWindow(
                        hwnd,
                        Some(screen),
                        Some(&destination as *const POINT),
                        Some(&size as *const SIZE),
                        Some(memory_dc),
                        Some(&source as *const POINT),
                        COLORREF(0),
                        Some(&blend as *const BLENDFUNCTION),
                        ULW_ALPHA,
                    )
                };
                unsafe { SelectObject(memory_dc, previous) };
                let _ = unsafe { DeleteObject(bitmap.into()) };
                updated.map_err(|err| err.to_string())
            }
            Ok(bitmap) => {
                let _ = unsafe { DeleteObject(bitmap.into()) };
                Err("CreateDIBSection returned no pixels".to_owned())
            }
            Err(err) => Err(err.to_string()),
        };
        let _ = unsafe { DeleteDC(memory_dc) };
        unsafe { ReleaseDC(None, screen) };
        result
    }

    fn render(hwnd: HWND, state: &mut ThreadState) {
        let Some(request) = state.current else {
            return;
        };
        let Some((monitor, scale)) = primary_monitor() else {
            return;
        };
        let stale = state
            .art
            .as_ref()
            .is_none_or(|art| !art.matches(request.theme, scale));
        if stale {
            state.art = Some(OverlayArt::new(request.theme, scale));
        }
        let Some(art) = state.art.as_ref() else {
            return;
        };
        let image = art.compose(request.view);
        let (x, y) = overlay_position(
            request.config,
            monitor,
            (image.width as i32, image.height as i32),
            scale,
        );
        if let Err(err) = present(hwnd, &image, x, y) {
            log::warn!("status overlay draw failed: {err}");
            return;
        }
        if !state.shown {
            let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
            state.shown = true;
        }
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
            wnd_proc_inner(hwnd, msg, wparam, lparam)
        }))
        .unwrap_or_else(|_| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
    }

    unsafe fn wnd_proc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_OVERLAY_UPDATE => {
                STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(state) = guard.as_mut()
                    {
                        let next = state.pending.lock().ok().and_then(|mut slot| slot.take());
                        if let Some(request) = next {
                            state.current = Some(request);
                            render(hwnd, state);
                        }
                    }
                });
                LRESULT(0)
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
                STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(state) = guard.as_mut()
                    {
                        render(hwnd, state);
                    }
                });
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_CLOSE => {
                let _ = unsafe { DestroyWindow(hwnd) };
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub struct OverlayWindow {
        hwnd: Arc<AtomicIsize>,
        pending: Pending,
        handle: Option<JoinHandle<()>>,
    }

    impl OverlayWindow {
        pub fn start() -> Result<Self, String> {
            let hwnd_cell = Arc::new(AtomicIsize::new(0));
            let hwnd_ref = Arc::clone(&hwnd_cell);
            let pending: Pending = Arc::new(Mutex::new(None));
            let thread_pending = Arc::clone(&pending);
            let (init_tx, init_rx) = crossbeam_channel::bounded::<Result<(), String>>(1);

            let handle = thread::Builder::new()
                .name("voise-overlay".to_owned())
                .spawn(move || {
                    unsafe {
                        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
                    };
                    STATE.with(|cell| {
                        *cell.borrow_mut() = Some(ThreadState {
                            pending: thread_pending,
                            current: None,
                            art: None,
                            shown: false,
                        });
                    });

                    let module = match unsafe { GetModuleHandleW(None) } {
                        Ok(m) => m,
                        Err(e) => {
                            let _ = init_tx.send(Err(e.to_string()));
                            return;
                        }
                    };
                    let instance = HINSTANCE(module.0);
                    let class_name: Vec<u16> =
                        "VoiseStatusOverlayClass\0".encode_utf16().collect();
                    let class = WNDCLASSW {
                        lpfnWndProc: Some(wnd_proc),
                        hInstance: instance,
                        lpszClassName: PCWSTR(class_name.as_ptr()),
                        ..Default::default()
                    };
                    unsafe { RegisterClassW(&class) };

                    let ex_style = WINDOW_EX_STYLE(
                        WS_EX_LAYERED.0
                            | WS_EX_TRANSPARENT.0
                            | WS_EX_TOPMOST.0
                            | WS_EX_TOOLWINDOW.0
                            | WS_EX_NOACTIVATE.0,
                    );
                    let hwnd = match unsafe {
                        CreateWindowExW(
                            ex_style,
                            PCWSTR(class_name.as_ptr()),
                            PCWSTR::null(),
                            WINDOW_STYLE(WS_POPUP.0),
                            0,
                            0,
                            1,
                            1,
                            None,
                            None,
                            Some(instance),
                            None,
                        )
                    } {
                        Ok(h) => h,
                        Err(e) => {
                            let _ = init_tx.send(Err(e.to_string()));
                            return;
                        }
                    };

                    hwnd_ref.store(hwnd.0 as isize, Ordering::Release);
                    let _ = init_tx.send(Ok(()));

                    let mut msg = MSG::default();
                    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                        let _ = unsafe { TranslateMessage(&msg) };
                        unsafe { DispatchMessageW(&msg) };
                    }

                    STATE.with(|cell| {
                        *cell.borrow_mut() = None;
                    });
                })
                .map_err(|e| e.to_string())?;

            match init_rx.recv() {
                Ok(Ok(())) => Ok(Self {
                    hwnd: hwnd_cell,
                    pending,
                    handle: Some(handle),
                }),
                Ok(Err(err)) => {
                    let _ = handle.join();
                    Err(err)
                }
                Err(_) => {
                    let _ = handle.join();
                    Err("overlay thread exited unexpectedly".to_owned())
                }
            }
        }

        pub fn update(&self, request: OverlayRequest) {
            if let Ok(mut slot) = self.pending.lock() {
                *slot = Some(request);
            }
            let raw = self.hwnd.load(Ordering::Acquire);
            if raw != 0 {
                let hwnd = HWND(raw as *mut c_void);
                let _ = unsafe { PostMessageW(Some(hwnd), WM_OVERLAY_UPDATE, WPARAM(0), LPARAM(0)) };
            }
        }
    }

    impl Drop for OverlayWindow {
        fn drop(&mut self) {
            let raw = self.hwnd.swap(0, Ordering::AcqRel);
            if raw != 0 {
                let hwnd = HWND(raw as *mut c_void);
                let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::OverlayRequest;

    pub struct OverlayWindow;

    impl OverlayWindow {
        pub fn start() -> Result<Self, String> {
            Ok(Self)
        }

        pub fn update(&self, _request: OverlayRequest) {}
    }
}
