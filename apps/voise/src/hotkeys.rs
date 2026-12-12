use crossbeam_channel::Sender;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use voise_core::{
    KeyCode, KeyCombo, ModifierMask, PressedModifiers, ShortcutAction, ShortcutMap, VoiceId,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyEvent {
    Action(ShortcutAction),
    PttChanged(bool),
    PlaySound(String),
    SetVoice(VoiceId),
}

#[cfg(any(target_os = "windows", test))]
const RI_KEY_BREAK_FLAG: u16 = 0x0001;
#[cfg(any(target_os = "windows", test))]
const RI_KEY_E0_FLAG: u16 = 0x0002;
#[cfg(any(target_os = "windows", test))]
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

    #[cfg(any(target_os = "windows", test))]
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

        self.handle_key(key, is_down, recording, shortcuts)
    }

    fn handle_key(
        &mut self,
        key: KeyCode,
        is_down: bool,
        recording: bool,
        shortcuts: &ShortcutMap,
    ) -> (Option<HotkeyEvent>, Option<KeyCombo>) {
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

            if let Some(voice) = shortcuts.find_matching_voice(self.modifiers, key) {
                return (Some(HotkeyEvent::SetVoice(voice)), None);
            }

            if let Some(sound_id) = shortcuts.find_matching_sound(self.modifiers, key) {
                return (Some(HotkeyEvent::PlaySound(sound_id.to_owned())), None);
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

    #[cfg(any(target_os = "windows", test))]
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

    #[cfg(any(target_os = "windows", test))]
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

#[cfg(any(target_os = "windows", test))]
fn vk_for_keycode(key: KeyCode) -> Option<u16> {
    (0x01u16..=0xFE).find(|&vkey| map_vk_to_keycode(vkey, false) == Some(key))
}

#[cfg(any(target_os = "windows", test))]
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
            HotkeyEvent::Action(_) | HotkeyEvent::PlaySound(_) | HotkeyEvent::SetVoice(_) => {}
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

#[cfg(target_os = "linux")]
impl KeyboardStateMachine {
    fn handle_evdev_key(
        &mut self,
        code: u16,
        value: i32,
        recording: bool,
        shortcuts: &ShortcutMap,
    ) -> (Option<HotkeyEvent>, Option<KeyCombo>) {
        use evdev::KeyCode as Ev;

        let is_down = value != 0;
        let key = Ev(code);
        let modifier = match key {
            Ev::KEY_LEFTCTRL => Some(&mut self.modifiers.l_ctrl),
            Ev::KEY_RIGHTCTRL => Some(&mut self.modifiers.r_ctrl),
            Ev::KEY_LEFTALT => Some(&mut self.modifiers.l_alt),
            Ev::KEY_RIGHTALT => Some(&mut self.modifiers.r_alt),
            Ev::KEY_LEFTSHIFT => Some(&mut self.modifiers.l_shift),
            Ev::KEY_RIGHTSHIFT => Some(&mut self.modifiers.r_shift),
            _ => None,
        };
        if let Some(slot) = modifier {
            *slot = is_down;
            return (None, None);
        }
        if key == Ev::KEY_ESC {
            return (None, None);
        }
        let Some(mapped) = map_evdev_to_keycode(code) else {
            return (None, None);
        };
        self.handle_key(mapped, is_down, recording, shortcuts)
    }
}

#[cfg(target_os = "linux")]
fn map_evdev_to_keycode(code: u16) -> Option<KeyCode> {
    use evdev::KeyCode as Ev;

    let table: &[(Ev, KeyCode)] = &[
        (Ev::KEY_A, KeyCode::A),
        (Ev::KEY_B, KeyCode::B),
        (Ev::KEY_C, KeyCode::C),
        (Ev::KEY_D, KeyCode::D),
        (Ev::KEY_E, KeyCode::E),
        (Ev::KEY_F, KeyCode::F),
        (Ev::KEY_G, KeyCode::G),
        (Ev::KEY_H, KeyCode::H),
        (Ev::KEY_I, KeyCode::I),
        (Ev::KEY_J, KeyCode::J),
        (Ev::KEY_K, KeyCode::K),
        (Ev::KEY_L, KeyCode::L),
        (Ev::KEY_M, KeyCode::M),
        (Ev::KEY_N, KeyCode::N),
        (Ev::KEY_O, KeyCode::O),
        (Ev::KEY_P, KeyCode::P),
        (Ev::KEY_Q, KeyCode::Q),
        (Ev::KEY_R, KeyCode::R),
        (Ev::KEY_S, KeyCode::S),
        (Ev::KEY_T, KeyCode::T),
        (Ev::KEY_U, KeyCode::U),
        (Ev::KEY_V, KeyCode::V),
        (Ev::KEY_W, KeyCode::W),
        (Ev::KEY_X, KeyCode::X),
        (Ev::KEY_Y, KeyCode::Y),
        (Ev::KEY_Z, KeyCode::Z),
        (Ev::KEY_0, KeyCode::Digit0),
        (Ev::KEY_1, KeyCode::Digit1),
        (Ev::KEY_2, KeyCode::Digit2),
        (Ev::KEY_3, KeyCode::Digit3),
        (Ev::KEY_4, KeyCode::Digit4),
        (Ev::KEY_5, KeyCode::Digit5),
        (Ev::KEY_6, KeyCode::Digit6),
        (Ev::KEY_7, KeyCode::Digit7),
        (Ev::KEY_8, KeyCode::Digit8),
        (Ev::KEY_9, KeyCode::Digit9),
        (Ev::KEY_F1, KeyCode::F1),
        (Ev::KEY_F2, KeyCode::F2),
        (Ev::KEY_F3, KeyCode::F3),
        (Ev::KEY_F4, KeyCode::F4),
        (Ev::KEY_F5, KeyCode::F5),
        (Ev::KEY_F6, KeyCode::F6),
        (Ev::KEY_F7, KeyCode::F7),
        (Ev::KEY_F8, KeyCode::F8),
        (Ev::KEY_F9, KeyCode::F9),
        (Ev::KEY_F10, KeyCode::F10),
        (Ev::KEY_F11, KeyCode::F11),
        (Ev::KEY_F12, KeyCode::F12),
        (Ev::KEY_SPACE, KeyCode::Space),
        (Ev::KEY_ENTER, KeyCode::Enter),
        (Ev::KEY_KPENTER, KeyCode::Enter),
        (Ev::KEY_TAB, KeyCode::Tab),
        (Ev::KEY_BACKSPACE, KeyCode::Backspace),
        (Ev::KEY_INSERT, KeyCode::Insert),
        (Ev::KEY_DELETE, KeyCode::Delete),
        (Ev::KEY_HOME, KeyCode::Home),
        (Ev::KEY_END, KeyCode::End),
        (Ev::KEY_PAGEUP, KeyCode::PageUp),
        (Ev::KEY_PAGEDOWN, KeyCode::PageDown),
        (Ev::KEY_UP, KeyCode::Up),
        (Ev::KEY_DOWN, KeyCode::Down),
        (Ev::KEY_LEFT, KeyCode::Left),
        (Ev::KEY_RIGHT, KeyCode::Right),
        (Ev::KEY_GRAVE, KeyCode::Backquote),
        (Ev::KEY_MINUS, KeyCode::Minus),
        (Ev::KEY_EQUAL, KeyCode::Equal),
        (Ev::KEY_LEFTBRACE, KeyCode::BracketLeft),
        (Ev::KEY_RIGHTBRACE, KeyCode::BracketRight),
        (Ev::KEY_BACKSLASH, KeyCode::Backslash),
        (Ev::KEY_SEMICOLON, KeyCode::Semicolon),
        (Ev::KEY_APOSTROPHE, KeyCode::Quote),
        (Ev::KEY_COMMA, KeyCode::Comma),
        (Ev::KEY_DOT, KeyCode::Period),
        (Ev::KEY_SLASH, KeyCode::Slash),
        (Ev::KEY_KP0, KeyCode::Numpad0),
        (Ev::KEY_KP1, KeyCode::Numpad1),
        (Ev::KEY_KP2, KeyCode::Numpad2),
        (Ev::KEY_KP3, KeyCode::Numpad3),
        (Ev::KEY_KP4, KeyCode::Numpad4),
        (Ev::KEY_KP5, KeyCode::Numpad5),
        (Ev::KEY_KP6, KeyCode::Numpad6),
        (Ev::KEY_KP7, KeyCode::Numpad7),
        (Ev::KEY_KP8, KeyCode::Numpad8),
        (Ev::KEY_KP9, KeyCode::Numpad9),
        (Ev::KEY_CAPSLOCK, KeyCode::CapsLock),
        (Ev::KEY_PAUSE, KeyCode::Pause),
        (Ev::KEY_SCROLLLOCK, KeyCode::ScrollLock),
    ];
    table
        .iter()
        .find(|(ev, _)| ev.code() == code)
        .map(|(_, key)| *key)
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::path::PathBuf;
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    const POLL_INTERVAL: Duration = Duration::from_millis(8);
    const RESCAN_INTERVAL: Duration = Duration::from_secs(2);

    pub struct HotkeyListener {
        stop: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    fn is_keyboard(device: &evdev::Device) -> bool {
        device.supported_keys().is_some_and(|keys| {
            keys.contains(evdev::KeyCode::KEY_A)
                && keys.contains(evdev::KeyCode::KEY_Q)
                && keys.contains(evdev::KeyCode::KEY_SPACE)
        })
    }

    fn scan(known: &mut Vec<(PathBuf, evdev::Device)>) {
        for (path, device) in evdev::enumerate() {
            if known.iter().any(|(p, _)| *p == path) || !is_keyboard(&device) {
                continue;
            }
            if device.set_nonblocking(true).is_ok() {
                log::info!(
                    "hotkeys: listening on {} ({})",
                    path.display(),
                    device.name().unwrap_or("keyboard")
                );
                known.push((path, device));
            }
        }
    }

    fn input_access_error() -> String {
        let has_event_nodes = std::fs::read_dir("/dev/input").is_ok_and(|entries| {
            entries
                .flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("event"))
        });
        if has_event_nodes {
            "no readable keyboard in /dev/input: add your user to the 'input' group (sudo usermod -aG input $USER) and log in again".to_owned()
        } else {
            "no keyboard devices found in /dev/input".to_owned()
        }
    }

    impl HotkeyListener {
        pub fn start(
            shortcuts: Arc<RwLock<ShortcutMap>>,
            recording: Arc<AtomicBool>,
            event_tx: Sender<HotkeyEvent>,
            recorded_tx: Sender<KeyCombo>,
        ) -> Result<Self, String> {
            let mut devices: Vec<(PathBuf, evdev::Device)> = Vec::new();
            scan(&mut devices);
            if devices.is_empty() {
                return Err(input_access_error());
            }

            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = Arc::clone(&stop);
            let handle = thread::Builder::new()
                .name("voise-hotkeys".to_owned())
                .spawn(move || {
                    let mut machine = KeyboardStateMachine::new();
                    let mut last_scan = Instant::now();
                    while !stop_flag.load(Ordering::Acquire) {
                        if last_scan.elapsed() >= RESCAN_INTERVAL {
                            scan(&mut devices);
                            last_scan = Instant::now();
                        }
                        let map = shortcuts.read().map(|g| g.clone()).unwrap_or_default();
                        let rec = recording.load(Ordering::Acquire);
                        let mut lost = Vec::new();
                        for (idx, (_, device)) in devices.iter_mut().enumerate() {
                            match device.fetch_events() {
                                Ok(events) => {
                                    for ev in events {
                                        if ev.event_type() != evdev::EventType::KEY {
                                            continue;
                                        }
                                        let (event, combo) =
                                            machine.handle_evdev_key(ev.code(), ev.value(), rec, &map);
                                        if let Some(event) = event {
                                            let _ = event_tx.try_send(event);
                                        }
                                        if let Some(combo) = combo {
                                            let _ = recorded_tx.try_send(combo);
                                        }
                                    }
                                }
                                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                                Err(_) => lost.push(idx),
                            }
                        }
                        if !lost.is_empty() {
                            for idx in lost.into_iter().rev() {
                                let (path, _) = devices.remove(idx);
                                log::info!("hotkeys: keyboard {} removed", path.display());
                            }
                            if let Some(event) = machine.reset() {
                                let _ = event_tx.try_send(event);
                            }
                        }
                        thread::sleep(POLL_INTERVAL);
                    }
                })
                .map_err(|e| e.to_string())?;

            Ok(Self {
                stop,
                handle: Some(handle),
            })
        }
    }

    impl Drop for HotkeyListener {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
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
            Err("global shortcuts are not available on this platform yet".to_owned())
        }
    }
}

pub use imp::HotkeyListener;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_shortcut_fires_play_event_once_per_press() {
        let mut map = ShortcutMap::default();
        map.set_sound_binding("snd-3", KeyCombo::single(KeyCode::F7));

        let mut sm = KeyboardStateMachine::new();
        assert_eq!(
            sm.handle_key(KeyCode::F7, true, false, &map),
            (Some(HotkeyEvent::PlaySound("snd-3".to_owned())), None)
        );
        assert_eq!(sm.handle_key(KeyCode::F7, true, false, &map), (None, None));
        assert_eq!(sm.handle_key(KeyCode::F7, false, false, &map), (None, None));
        assert_eq!(
            sm.handle_key(KeyCode::F7, true, false, &map),
            (Some(HotkeyEvent::PlaySound("snd-3".to_owned())), None)
        );
        assert_eq!(sm.handle_key(KeyCode::F8, true, false, &map), (None, None));
    }

    #[test]
    fn voice_shortcuts_fire_set_voice_and_swap_action() {
        let mut map = ShortcutMap::default();
        map.set_voice_binding(VoiceId::Robot, KeyCombo::single(KeyCode::F3));
        map.set_binding(ShortcutAction::SwapVoice, KeyCombo::single(KeyCode::F4));

        let mut sm = KeyboardStateMachine::new();
        assert_eq!(
            sm.handle_key(KeyCode::F3, true, false, &map),
            (Some(HotkeyEvent::SetVoice(VoiceId::Robot)), None)
        );
        assert_eq!(sm.handle_key(KeyCode::F3, false, false, &map), (None, None));
        assert_eq!(
            sm.handle_key(KeyCode::F4, true, false, &map),
            (Some(HotkeyEvent::Action(ShortcutAction::SwapVoice)), None)
        );
    }

    #[test]
    fn sound_shortcut_is_not_fired_while_recording() {
        let mut map = ShortcutMap::default();
        map.set_sound_binding("snd-3", KeyCombo::single(KeyCode::F7));

        let mut sm = KeyboardStateMachine::new();
        let (event, combo) = sm.handle_key(KeyCode::F7, true, true, &map);
        assert_eq!(event, None);
        assert_eq!(combo, Some(KeyCombo::single(KeyCode::F7)));
    }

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

    #[cfg(target_os = "linux")]
    mod evdev_keys {
        use super::*;
        use evdev::KeyCode as Ev;

        fn key(sm: &mut KeyboardStateMachine, code: Ev, value: i32, map: &ShortcutMap) -> Option<HotkeyEvent> {
            sm.handle_evdev_key(code.code(), value, false, map).0
        }

        #[test]
        fn ptt_q_press_repeat_and_release() {
            let map = mute_and_ptt_map();
            let mut sm = KeyboardStateMachine::new();
            assert_eq!(key(&mut sm, Ev::KEY_Q, 1, &map), Some(HotkeyEvent::PttChanged(true)));
            assert_eq!(key(&mut sm, Ev::KEY_Q, 2, &map), None);
            assert_eq!(key(&mut sm, Ev::KEY_Q, 2, &map), None);
            assert_eq!(key(&mut sm, Ev::KEY_Q, 0, &map), Some(HotkeyEvent::PttChanged(false)));
        }

        #[test]
        fn alt_q_mutes_instead_of_ptt() {
            let map = mute_and_ptt_map();
            let mut sm = KeyboardStateMachine::new();
            assert_eq!(key(&mut sm, Ev::KEY_RIGHTALT, 1, &map), None);
            assert_eq!(
                key(&mut sm, Ev::KEY_Q, 1, &map),
                Some(HotkeyEvent::Action(ShortcutAction::MuteToggle))
            );
            assert_eq!(key(&mut sm, Ev::KEY_Q, 0, &map), None);
        }

        #[test]
        fn left_alt_f_does_not_fire_on_right_alt() {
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
            let mut sm = KeyboardStateMachine::new();
            assert_eq!(key(&mut sm, Ev::KEY_RIGHTALT, 1, &map), None);
            assert_eq!(key(&mut sm, Ev::KEY_F, 1, &map), None);
            assert_eq!(key(&mut sm, Ev::KEY_F, 0, &map), None);
            assert_eq!(key(&mut sm, Ev::KEY_RIGHTALT, 0, &map), None);
            assert_eq!(key(&mut sm, Ev::KEY_LEFTALT, 1, &map), None);
            assert_eq!(
                key(&mut sm, Ev::KEY_F, 1, &map),
                Some(HotkeyEvent::Action(ShortcutAction::SwapPreset))
            );
        }

        #[test]
        fn recording_captures_left_ctrl_combo_and_ignores_escape() {
            let map = ShortcutMap::default();
            let mut sm = KeyboardStateMachine::new();
            assert_eq!(sm.handle_evdev_key(Ev::KEY_ESC.code(), 1, true, &map), (None, None));
            let _ = sm.handle_evdev_key(Ev::KEY_LEFTCTRL.code(), 1, true, &map);
            let (_, combo) = sm.handle_evdev_key(Ev::KEY_F9.code(), 1, true, &map);
            let combo = combo.expect("captured combo");
            assert_eq!(combo.key, KeyCode::F9);
            assert!(combo.modifiers.l_ctrl);
        }

        #[test]
        fn every_voise_key_has_an_evdev_code() {
            let mapped: std::collections::HashSet<KeyCode> =
                (0u16..256).filter_map(map_evdev_to_keycode).collect();
            assert_eq!(mapped.len(), 86);
        }
    }
}
