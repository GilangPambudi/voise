use crossbeam_channel::Sender;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use voise_core::{KeyCode, KeyCombo, ModifierMask, PressedModifiers, ShortcutAction, ShortcutMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    Action(ShortcutAction),
    PttChanged(bool),
}

const RI_KEY_BREAK_FLAG: u16 = 0x0001;
const RI_KEY_E0_FLAG: u16 = 0x0002;
const RI_KEY_E1_FLAG: u16 = 0x0004;

struct KeyboardStateMachine {
    modifiers: PressedModifiers,
    pressed_keys: HashSet<KeyCode>,
    ptt_down: bool,
}

impl KeyboardStateMachine {
    fn new() -> Self {
        Self {
            modifiers: PressedModifiers::default(),
            pressed_keys: HashSet::new(),
            ptt_down: false,
        }
    }

    fn handle_raw_key(
        &mut self,
        vkey: u16,
        make_code: u16,
        flags: u16,
        recording: bool,
        shortcuts: &ShortcutMap,
    ) -> (Option<HotkeyEvent>, Option<KeyCombo>) {
        if vkey == 0xFF || (flags & RI_KEY_E1_FLAG) != 0 {
            return (None, None);
        }

        let is_break = (flags & RI_KEY_BREAK_FLAG) != 0;
        let is_e0 = (flags & RI_KEY_E0_FLAG) != 0;
        let is_down = !is_break;

        if self.update_modifier(vkey, make_code, is_e0, is_down) {
            return (None, None);
        }

        if vkey == 0x1B {
            return (None, None);
        }

        let Some(key) = map_vk_to_keycode(vkey, is_e0) else {
            return (None, None);
        };

        if recording {
            if is_down {
                let is_new_press = self.pressed_keys.insert(key);
                if is_new_press {
                    let combo = KeyCombo {
                        modifiers: ModifierMask::from_pressed(self.modifiers),
                        key,
                    };
                    return (None, Some(combo));
                }
            } else {
                self.pressed_keys.remove(&key);
            }
            return (None, None);
        }

        if is_down {
            let is_new_press = self.pressed_keys.insert(key);
            if !is_new_press {
                return (None, None);
            }

            if let Some(ptt) = shortcuts.ptt_combo()
                && ptt.key == key
                && ptt.modifiers.matches(self.modifiers)
            {
                if !self.ptt_down {
                    self.ptt_down = true;
                    return (Some(HotkeyEvent::PttChanged(true)), None);
                }
                return (None, None);
            }

            if let Some(action) = shortcuts.find_matching_action(self.modifiers, key)
                && action != ShortcutAction::PushToTalk
            {
                return (Some(HotkeyEvent::Action(action)), None);
            }

            (None, None)
        } else {
            self.pressed_keys.remove(&key);
            if self.ptt_down
                && let Some(ptt) = shortcuts.ptt_combo()
                && ptt.key == key
            {
                self.ptt_down = false;
                return (Some(HotkeyEvent::PttChanged(false)), None);
            }
            (None, None)
        }
    }

    fn reset(&mut self) -> Option<HotkeyEvent> {
        self.modifiers = PressedModifiers::default();
        self.pressed_keys.clear();
        if self.ptt_down {
            self.ptt_down = false;
            return Some(HotkeyEvent::PttChanged(false));
        }
        None
    }

    fn poll_ptt_release(
        &mut self,
        shortcuts: &ShortcutMap,
        key_down: impl Fn(u16) -> bool,
    ) -> Option<HotkeyEvent> {
        if !self.ptt_down {
            return None;
        }
        if let Some(ptt) = shortcuts.ptt_combo() {
            let vkey = vk_for_keycode(ptt.key)?;
            if key_down(vkey) {
                return None;
            }
            self.pressed_keys.remove(&ptt.key);
        }
        self.ptt_down = false;
        Some(HotkeyEvent::PttChanged(false))
    }

    fn update_modifier(&mut self, vkey: u16, make_code: u16, is_e0: bool, is_down: bool) -> bool {
        match vkey {
            0x10 => {
                if make_code == 0x36 {
                    self.modifiers.r_shift = is_down;
                } else {
                    self.modifiers.l_shift = is_down;
                }
                true
            }
            0xA0 => {
                self.modifiers.l_shift = is_down;
                true
            }
            0xA1 => {
                self.modifiers.r_shift = is_down;
                true
            }
            0x11 => {
                if is_e0 {
                    self.modifiers.r_ctrl = is_down;
                } else {
                    self.modifiers.l_ctrl = is_down;
                }
                true
            }
            0xA2 => {
                self.modifiers.l_ctrl = is_down;
                true
            }
            0xA3 => {
                self.modifiers.r_ctrl = is_down;
                true
            }
            0x12 => {
                if is_e0 {
                    self.modifiers.r_alt = is_down;
                } else {
                    self.modifiers.l_alt = is_down;
                }
                true
            }
            0xA4 => {
                self.modifiers.l_alt = is_down;
                true
            }
            0xA5 => {
                self.modifiers.r_alt = is_down;
                true
            }
            _ => false,
        }
    }
}

fn vk_for_keycode(key: KeyCode) -> Option<u16> {
    (0x01u16..=0xFE).find(|&vkey| map_vk_to_keycode(vkey, false) == Some(key))
}

pub fn map_vk_to_keycode(vkey: u16, is_e0: bool) -> Option<KeyCode> {
    let _ = is_e0;
    match vkey {
        0x41 => Some(KeyCode::A),
        0x42 => Some(KeyCode::B),
        0x43 => Some(KeyCode::C),
        0x44 => Some(KeyCode::D),
        0x45 => Some(KeyCode::E),
        0x46 => Some(KeyCode::F),
        0x47 => Some(KeyCode::G),
        0x48 => Some(KeyCode::H),
        0x49 => Some(KeyCode::I),
        0x4A => Some(KeyCode::J),
        0x4B => Some(KeyCode::K),
        0x4C => Some(KeyCode::L),
        0x4D => Some(KeyCode::M),
        0x4E => Some(KeyCode::N),
        0x4F => Some(KeyCode::O),
        0x50 => Some(KeyCode::P),
        0x51 => Some(KeyCode::Q),
        0x52 => Some(KeyCode::R),
        0x53 => Some(KeyCode::S),
        0x54 => Some(KeyCode::T),
        0x55 => Some(KeyCode::U),
        0x56 => Some(KeyCode::V),
        0x57 => Some(KeyCode::W),
        0x58 => Some(KeyCode::X),
        0x59 => Some(KeyCode::Y),
        0x5A => Some(KeyCode::Z),
        0x30 => Some(KeyCode::Digit0),
        0x31 => Some(KeyCode::Digit1),
        0x32 => Some(KeyCode::Digit2),
        0x33 => Some(KeyCode::Digit3),
        0x34 => Some(KeyCode::Digit4),
        0x35 => Some(KeyCode::Digit5),
        0x36 => Some(KeyCode::Digit6),
        0x37 => Some(KeyCode::Digit7),
        0x38 => Some(KeyCode::Digit8),
        0x39 => Some(KeyCode::Digit9),
        0x70 => Some(KeyCode::F1),
        0x71 => Some(KeyCode::F2),
        0x72 => Some(KeyCode::F3),
        0x73 => Some(KeyCode::F4),
        0x74 => Some(KeyCode::F5),
        0x75 => Some(KeyCode::F6),
        0x76 => Some(KeyCode::F7),
        0x77 => Some(KeyCode::F8),
        0x78 => Some(KeyCode::F9),
        0x79 => Some(KeyCode::F10),
        0x7A => Some(KeyCode::F11),
        0x7B => Some(KeyCode::F12),
        0x20 => Some(KeyCode::Space),
        0x0D => Some(KeyCode::Enter),
        0x09 => Some(KeyCode::Tab),
        0x08 => Some(KeyCode::Backspace),
        0x2D => Some(KeyCode::Insert),
        0x2E => Some(KeyCode::Delete),
        0x24 => Some(KeyCode::Home),
        0x23 => Some(KeyCode::End),
        0x21 => Some(KeyCode::PageUp),
        0x22 => Some(KeyCode::PageDown),
        0x26 => Some(KeyCode::Up),
        0x28 => Some(KeyCode::Down),
        0x25 => Some(KeyCode::Left),
        0x27 => Some(KeyCode::Right),
        0xC0 => Some(KeyCode::Backquote),
        0xBD => Some(KeyCode::Minus),
        0xBB => Some(KeyCode::Equal),
        0xDB => Some(KeyCode::BracketLeft),
        0xDD => Some(KeyCode::BracketRight),
        0xDC => Some(KeyCode::Backslash),
        0xBA => Some(KeyCode::Semicolon),
        0xDE => Some(KeyCode::Quote),
        0xBC => Some(KeyCode::Comma),
        0xBE => Some(KeyCode::Period),
        0xBF => Some(KeyCode::Slash),
        0x60 => Some(KeyCode::Numpad0),
        0x61 => Some(KeyCode::Numpad1),
        0x62 => Some(KeyCode::Numpad2),
        0x63 => Some(KeyCode::Numpad3),
        0x64 => Some(KeyCode::Numpad4),
        0x65 => Some(KeyCode::Numpad5),
        0x66 => Some(KeyCode::Numpad6),
        0x67 => Some(KeyCode::Numpad7),
        0x68 => Some(KeyCode::Numpad8),
        0x69 => Some(KeyCode::Numpad9),
        0x14 => Some(KeyCode::CapsLock),
        0x13 => Some(KeyCode::Pause),
        0x91 => Some(KeyCode::ScrollLock),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::AtomicIsize;
    use std::thread::{self, JoinHandle};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
        RIDEV_INPUTSINK, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        KillTimer, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SetTimer,
        TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_DESTROY, WM_INPUT,
        WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
        WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
    };
    use windows_core::PCWSTR;

    struct ThreadContext {
        machine: KeyboardStateMachine,
        shortcuts: Arc<RwLock<ShortcutMap>>,
        recording: Arc<AtomicBool>,
        event_tx: Sender<HotkeyEvent>,
        recorded_tx: Sender<KeyCombo>,
    }

    thread_local! {
        static THREAD_CTX: RefCell<Option<ThreadContext>> = const { RefCell::new(None) };
    }

    const PTT_POLL_TIMER_ID: usize = 1;
    const PTT_POLL_INTERVAL_MS: u32 = 100;
    const REASSERT_TIMER_ID: usize = 2;
    const REASSERT_INTERVAL_MS: u32 = 1000;

    static REASSERT_LOGGED: AtomicBool = AtomicBool::new(false);

    fn register_raw_input(hwnd: HWND) -> windows_core::Result<()> {
        let rid = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        unsafe { RegisterRawInputDevices(&[rid], size_of::<RAWINPUTDEVICE>() as u32) }
    }

    #[link(name = "wtsapi32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn WTSRegisterSessionNotification(hwnd: *mut c_void, flags: u32) -> i32;
        fn WTSUnRegisterSessionNotification(hwnd: *mut c_void) -> i32;
    }

    fn apply_event(hwnd: HWND, ctx: &ThreadContext, ev: HotkeyEvent) {
        match ev {
            HotkeyEvent::PttChanged(true) => {
                unsafe { SetTimer(Some(hwnd), PTT_POLL_TIMER_ID, PTT_POLL_INTERVAL_MS, None) };
            }
            HotkeyEvent::PttChanged(false) => {
                let _ = unsafe { KillTimer(Some(hwnd), PTT_POLL_TIMER_ID) };
            }
            HotkeyEvent::Action(_) => {}
        }
        let _ = ctx.event_tx.try_send(ev);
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
            WM_TIMER if wparam.0 == REASSERT_TIMER_ID => {
                match register_raw_input(hwnd) {
                    Ok(()) => {
                        if !REASSERT_LOGGED.swap(true, Ordering::Relaxed) {
                            log::info!("hotkey raw input registration re-asserted");
                        }
                    }
                    Err(e) => {
                        if !REASSERT_LOGGED.swap(true, Ordering::Relaxed) {
                            log::warn!("hotkey raw input re-registration failed: {e}");
                        }
                    }
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == PTT_POLL_TIMER_ID => {
                THREAD_CTX.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(ctx) = guard.as_mut()
                    {
                        let map = ctx
                            .shortcuts
                            .read()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        let ev = ctx.machine.poll_ptt_release(&map, |vkey| {
                            (unsafe { GetAsyncKeyState(i32::from(vkey)) } as u16 & 0x8000) != 0
                        });
                        if let Some(e) = ev {
                            apply_event(hwnd, ctx, e);
                        }
                    }
                });
                LRESULT(0)
            }
            WM_WTSSESSION_CHANGE => {
                if matches!(wparam.0 as u32, WTS_SESSION_LOCK | WTS_SESSION_UNLOCK) {
                    THREAD_CTX.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut()
                            && let Some(ctx) = guard.as_mut()
                            && let Some(e) = ctx.machine.reset()
                        {
                            apply_event(hwnd, ctx, e);
                        }
                    });
                }
                LRESULT(0)
            }
            WM_INPUT => {
                let hraw = HRAWINPUT(lparam.0 as *mut c_void);
                let mut buf = [0u64; 12];
                let mut size = size_of::<[u64; 12]>() as u32;
                let res = unsafe {
                    GetRawInputData(
                        hraw,
                        RID_INPUT,
                        Some(buf.as_mut_ptr() as *mut c_void),
                        &mut size,
                        size_of::<RAWINPUTHEADER>() as u32,
                    )
                };
                if res != u32::MAX && (res as usize) >= size_of::<RAWINPUTHEADER>() {
                    let raw = unsafe { &*(buf.as_ptr() as *const RAWINPUT) };
                    if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                        let kb = unsafe { raw.data.keyboard };
                        THREAD_CTX.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(ctx) = guard.as_mut()
                            {
                                let recording = ctx.recording.load(Ordering::Acquire);
                                let map = ctx
                                    .shortcuts
                                    .read()
                                    .map(|g| g.clone())
                                    .unwrap_or_default();
                                let (ev, combo) = ctx.machine.handle_raw_key(
                                    kb.VKey,
                                    kb.MakeCode,
                                    kb.Flags,
                                    recording,
                                    &map,
                                );
                                if let Some(e) = ev {
                                    apply_event(hwnd, ctx, e);
                                }
                                if let Some(c) = combo {
                                    let _ = ctx.recorded_tx.try_send(c);
                                }
                            }
                        });
                    }
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_CLOSE => {
                let _ = unsafe { DestroyWindow(hwnd) };
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = unsafe { KillTimer(Some(hwnd), PTT_POLL_TIMER_ID) };
                let _ = unsafe { KillTimer(Some(hwnd), REASSERT_TIMER_ID) };
                unsafe { WTSUnRegisterSessionNotification(hwnd.0) };
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub struct HotkeyListener {
        hwnd: Arc<AtomicIsize>,
        handle: Option<JoinHandle<()>>,
    }

    impl HotkeyListener {
        pub fn start(
            shortcuts: Arc<RwLock<ShortcutMap>>,
            recording: Arc<AtomicBool>,
            event_tx: Sender<HotkeyEvent>,
            recorded_tx: Sender<KeyCombo>,
        ) -> Result<Self, String> {
            let hwnd_cell = Arc::new(AtomicIsize::new(0));
            let hwnd_ref = Arc::clone(&hwnd_cell);
            let (init_tx, init_rx) = crossbeam_channel::bounded::<Result<(), String>>(1);

            let handle = thread::Builder::new()
                .name("voise-hotkeys".to_owned())
                .spawn(move || {
                    THREAD_CTX.with(|cell| {
                        *cell.borrow_mut() = Some(ThreadContext {
                            machine: KeyboardStateMachine::new(),
                            shortcuts,
                            recording,
                            event_tx,
                            recorded_tx,
                        });
                    });

                    let hmod = match unsafe { GetModuleHandleW(None) } {
                        Ok(m) => m,
                        Err(e) => {
                            let _ = init_tx.send(Err(e.to_string()));
                            return;
                        }
                    };
                    let hinstance = HINSTANCE(hmod.0);
                    let class_name: Vec<u16> =
                        "VoiseRawInputWindowClass\0".encode_utf16().collect();

                    let wc = WNDCLASSW {
                        lpfnWndProc: Some(wnd_proc),
                        hInstance: hinstance,
                        lpszClassName: PCWSTR(class_name.as_ptr()),
                        ..Default::default()
                    };
                    unsafe { RegisterClassW(&wc) };

                    let hwnd = match unsafe {
                        CreateWindowExW(
                            WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
                            PCWSTR(class_name.as_ptr()),
                            PCWSTR::null(),
                            WINDOW_STYLE(WS_POPUP.0),
                            0,
                            0,
                            0,
                            0,
                            None,
                            None,
                            Some(hinstance),
                            None,
                        )
                    } {
                        Ok(h) => h,
                        Err(e) => {
                            let _ = init_tx.send(Err(e.to_string()));
                            return;
                        }
                    };

                    if let Err(e) = register_raw_input(hwnd) {
                        let _ = unsafe { DestroyWindow(hwnd) };
                        let _ = init_tx.send(Err(e.to_string()));
                        return;
                    }
                    unsafe { SetTimer(Some(hwnd), REASSERT_TIMER_ID, REASSERT_INTERVAL_MS, None) };

                    let loaded = THREAD_CTX.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| {
                            g.as_ref()
                                .and_then(|c| c.shortcuts.read().ok().map(|m| m.bindings.len()))
                        })
                    });
                    log::info!(
                        "hotkey thread started with {} bindings",
                        loaded.unwrap_or(0)
                    );

                    if unsafe { WTSRegisterSessionNotification(hwnd.0, 0) } == 0 {
                        log::warn!("WTSRegisterSessionNotification failed");
                    }

                    hwnd_ref.store(hwnd.0 as isize, Ordering::Release);
                    let _ = init_tx.send(Ok(()));

                    let mut msg = MSG::default();
                    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                        let _ = unsafe { TranslateMessage(&msg) };
                        unsafe { DispatchMessageW(&msg) };
                    }

                    THREAD_CTX.with(|cell| {
                        *cell.borrow_mut() = None;
                    });
                })
                .map_err(|e| e.to_string())?;

            match init_rx.recv() {
                Ok(Ok(())) => Ok(Self {
                    hwnd: hwnd_cell,
                    handle: Some(handle),
                }),
                Ok(Err(err)) => {
                    let _ = handle.join();
                    Err(err)
                }
                Err(_) => {
                    let _ = handle.join();
                    Err("hotkey thread exited unexpectedly".to_owned())
                }
            }
        }
    }

    impl Drop for HotkeyListener {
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
    use super::*;

    pub struct HotkeyListener;

    impl HotkeyListener {
        pub fn start(
            _shortcuts: Arc<RwLock<ShortcutMap>>,
            _recording: Arc<AtomicBool>,
            _event_tx: Sender<HotkeyEvent>,
            _recorded_tx: Sender<KeyCombo>,
        ) -> Result<Self, String> {
            Ok(Self)
        }
    }
}

pub use imp::HotkeyListener;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_left_alt_and_suppresses_repeat() {
        let mut map = ShortcutMap::default();
        map.set_binding(
            ShortcutAction::SwapPreset,
            KeyCombo {
                modifiers: ModifierMask {
                    l_alt: true,
                    ..ModifierMask::NONE
                },
                key: KeyCode::F,
            },
        );
        map.set_binding(ShortcutAction::PushToTalk, KeyCombo::single(KeyCode::Q));

        let mut sm = KeyboardStateMachine::new();
        assert_eq!(sm.handle_raw_key(0x12, 0x38, 0, false, &map), (None, None));
        assert_eq!(
            sm.handle_raw_key(0x46, 0x21, 0, false, &map),
            (Some(HotkeyEvent::Action(ShortcutAction::SwapPreset)), None)
        );
        assert_eq!(sm.handle_raw_key(0x46, 0x21, 0, false, &map), (None, None));
        assert_eq!(
            sm.handle_raw_key(0x46, 0x21, RI_KEY_BREAK_FLAG, false, &map),
            (None, None)
        );
        assert_eq!(
            sm.handle_raw_key(0x12, 0x38, RI_KEY_BREAK_FLAG, false, &map),
            (None, None)
        );

        assert_eq!(
            sm.handle_raw_key(0x12, 0x38, RI_KEY_E0_FLAG, false, &map),
            (None, None)
        );
        assert_eq!(sm.handle_raw_key(0x46, 0x21, 0, false, &map), (None, None));
        assert_eq!(
            sm.handle_raw_key(0x46, 0x21, RI_KEY_BREAK_FLAG, false, &map),
            (None, None)
        );
        assert_eq!(
            sm.handle_raw_key(
                0x12,
                0x38,
                RI_KEY_E0_FLAG | RI_KEY_BREAK_FLAG,
                false,
                &map
            ),
            (None, None)
        );

        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, 0, false, &map),
            (Some(HotkeyEvent::PttChanged(true)), None)
        );
        assert_eq!(sm.handle_raw_key(0x51, 0x10, 0, false, &map), (None, None));
        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, RI_KEY_BREAK_FLAG, false, &map),
            (Some(HotkeyEvent::PttChanged(false)), None)
        );
    }

    #[test]
    fn reset_releases_held_ptt_and_clears_modifiers() {
        let mut map = ShortcutMap::default();
        map.set_binding(ShortcutAction::PushToTalk, KeyCombo::single(KeyCode::Q));
        let mut sm = KeyboardStateMachine::new();
        let _ = sm.handle_raw_key(0x51, 0x10, 0, false, &map);
        let _ = sm.handle_raw_key(0x12, 0x38, 0, false, &map);
        assert!(sm.modifiers.l_alt);
        assert_eq!(sm.reset(), Some(HotkeyEvent::PttChanged(false)));
        assert_eq!(sm.reset(), None);
        assert!(!sm.modifiers.l_alt);
    }

    #[test]
    fn poll_releases_ptt_when_key_is_up() {
        let mut map = ShortcutMap::default();
        map.set_binding(ShortcutAction::PushToTalk, KeyCombo::single(KeyCode::Q));
        let mut sm = KeyboardStateMachine::new();
        let _ = sm.handle_raw_key(0x51, 0x10, 0, false, &map);
        assert_eq!(sm.poll_ptt_release(&map, |_| true), None);
        assert_eq!(
            sm.poll_ptt_release(&map, |_| false),
            Some(HotkeyEvent::PttChanged(false))
        );
        assert_eq!(sm.poll_ptt_release(&map, |_| false), None);
    }

    fn any_alt_q() -> KeyCombo {
        KeyCombo {
            modifiers: ModifierMask {
                any_alt: true,
                ..ModifierMask::NONE
            },
            key: KeyCode::Q,
        }
    }

    fn mute_and_ptt_map() -> ShortcutMap {
        let mut map = ShortcutMap::default();
        map.set_binding(ShortcutAction::MuteToggle, any_alt_q());
        map.set_binding(ShortcutAction::PushToTalk, KeyCombo::single(KeyCode::Q));
        map
    }

    #[test]
    fn plain_q_as_ptt_fires_press_and_release_without_modifiers() {
        let mut map = ShortcutMap::default();
        map.set_binding(ShortcutAction::PushToTalk, KeyCombo::single(KeyCode::Q));
        let mut sm = KeyboardStateMachine::new();
        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, 0, false, &map),
            (Some(HotkeyEvent::PttChanged(true)), None)
        );
        assert_eq!(sm.handle_raw_key(0x51, 0x10, 0, false, &map), (None, None));
        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, RI_KEY_BREAK_FLAG, false, &map),
            (Some(HotkeyEvent::PttChanged(false)), None)
        );
    }

    #[test]
    fn alt_q_mute_does_not_trigger_ptt_but_plain_q_still_does() {
        let map = mute_and_ptt_map();
        let mut sm = KeyboardStateMachine::new();
        assert_eq!(sm.handle_raw_key(0x12, 0x38, 0, false, &map), (None, None));
        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, 0, false, &map),
            (Some(HotkeyEvent::Action(ShortcutAction::MuteToggle)), None)
        );
        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, RI_KEY_BREAK_FLAG, false, &map),
            (None, None)
        );
        assert_eq!(
            sm.handle_raw_key(0x12, 0x38, RI_KEY_BREAK_FLAG, false, &map),
            (None, None)
        );
        assert!(!sm.ptt_down);

        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, 0, false, &map),
            (Some(HotkeyEvent::PttChanged(true)), None)
        );
        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, RI_KEY_BREAK_FLAG, false, &map),
            (Some(HotkeyEvent::PttChanged(false)), None)
        );
    }

    #[test]
    fn any_alt_matches_left_and_right_alt() {
        let map = mute_and_ptt_map();
        let mut sm = KeyboardStateMachine::new();
        let _ = sm.handle_raw_key(0x12, 0x38, RI_KEY_E0_FLAG, false, &map);
        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, 0, false, &map),
            (Some(HotkeyEvent::Action(ShortcutAction::MuteToggle)), None)
        );
        let _ = sm.handle_raw_key(0x51, 0x10, RI_KEY_BREAK_FLAG, false, &map);
        let _ = sm.handle_raw_key(0x12, 0x38, RI_KEY_E0_FLAG | RI_KEY_BREAK_FLAG, false, &map);

        let _ = sm.handle_raw_key(0xA4, 0x38, 0, false, &map);
        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, 0, false, &map),
            (Some(HotkeyEvent::Action(ShortcutAction::MuteToggle)), None)
        );
    }

    #[test]
    fn machine_leaves_recording_mode_after_binding_is_captured() {
        let mut map = ShortcutMap::default();
        let mut sm = KeyboardStateMachine::new();
        let _ = sm.handle_raw_key(0x12, 0x38, 0, true, &map);
        let (ev, combo) = sm.handle_raw_key(0x51, 0x10, 0, true, &map);
        assert_eq!(ev, None);
        let combo = combo.expect("captured combo");
        map.set_binding(ShortcutAction::MuteToggle, combo);

        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, RI_KEY_BREAK_FLAG, false, &map),
            (None, None)
        );
        assert_eq!(
            sm.handle_raw_key(0x51, 0x10, 0, false, &map),
            (Some(HotkeyEvent::Action(ShortcutAction::MuteToggle)), None)
        );
    }

    #[test]
    fn recording_mode_captures_combo_with_left_right_modifier() {
        let map = ShortcutMap::default();
        let mut sm = KeyboardStateMachine::new();
        let _ = sm.handle_raw_key(0x12, 0x38, 0, true, &map);
        let (ev, combo) = sm.handle_raw_key(0x51, 0x10, 0, true, &map);
        assert_eq!(ev, None);
        let combo = combo.expect("captured combo");
        assert_eq!(combo.key, KeyCode::Q);
        assert!(combo.modifiers.l_alt);
        assert!(!combo.modifiers.r_alt);
    }
}
