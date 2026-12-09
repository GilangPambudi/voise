use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PressedModifiers {
    pub l_ctrl: bool,
    pub r_ctrl: bool,
    pub l_alt: bool,
    pub r_alt: bool,
    pub l_shift: bool,
    pub r_shift: bool,
}

impl PressedModifiers {
    pub fn any_ctrl(self) -> bool {
        self.l_ctrl || self.r_ctrl
    }

    pub fn any_alt(self) -> bool {
        self.l_alt || self.r_alt
    }

    pub fn any_shift(self) -> bool {
        self.l_shift || self.r_shift
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct ModifierMask {
    pub l_ctrl: bool,
    pub r_ctrl: bool,
    pub l_alt: bool,
    pub r_alt: bool,
    pub l_shift: bool,
    pub r_shift: bool,
    pub any_ctrl: bool,
    pub any_alt: bool,
    pub any_shift: bool,
}

impl ModifierMask {
    pub const NONE: Self = Self {
        l_ctrl: false,
        r_ctrl: false,
        l_alt: false,
        r_alt: false,
        l_shift: false,
        r_shift: false,
        any_ctrl: false,
        any_alt: false,
        any_shift: false,
    };

    pub fn from_pressed(pressed: PressedModifiers) -> Self {
        Self {
            l_ctrl: pressed.l_ctrl,
            r_ctrl: pressed.r_ctrl,
            l_alt: pressed.l_alt,
            r_alt: pressed.r_alt,
            l_shift: pressed.l_shift,
            r_shift: pressed.r_shift,
            any_ctrl: false,
            any_alt: false,
            any_shift: false,
        }
    }

    pub fn matches(self, pressed: PressedModifiers) -> bool {
        let ctrl_ok = if self.any_ctrl {
            pressed.any_ctrl()
        } else {
            pressed.l_ctrl == self.l_ctrl && pressed.r_ctrl == self.r_ctrl
        };
        let alt_ok = if self.any_alt {
            pressed.any_alt()
        } else {
            pressed.l_alt == self.l_alt && pressed.r_alt == self.r_alt
        };
        let shift_ok = if self.any_shift {
            pressed.any_shift()
        } else {
            pressed.l_shift == self.l_shift && pressed.r_shift == self.r_shift
        };
        ctrl_ok && alt_ok && shift_ok
    }

    pub fn is_empty(self) -> bool {
        !(self.l_ctrl
            || self.r_ctrl
            || self.l_alt
            || self.r_alt
            || self.l_shift
            || self.r_shift
            || self.any_ctrl
            || self.any_alt
            || self.any_shift)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyCode {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Space,
    Enter,
    Tab,
    Backspace,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    Backquote,
    Minus,
    Equal,
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Comma,
    Period,
    Slash,
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    CapsLock,
    Pause,
    ScrollLock,
}

impl KeyCode {
    pub fn display_label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
            Self::F => "F",
            Self::G => "G",
            Self::H => "H",
            Self::I => "I",
            Self::J => "J",
            Self::K => "K",
            Self::L => "L",
            Self::M => "M",
            Self::N => "N",
            Self::O => "O",
            Self::P => "P",
            Self::Q => "Q",
            Self::R => "R",
            Self::S => "S",
            Self::T => "T",
            Self::U => "U",
            Self::V => "V",
            Self::W => "W",
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::Digit0 => "0",
            Self::Digit1 => "1",
            Self::Digit2 => "2",
            Self::Digit3 => "3",
            Self::Digit4 => "4",
            Self::Digit5 => "5",
            Self::Digit6 => "6",
            Self::Digit7 => "7",
            Self::Digit8 => "8",
            Self::Digit9 => "9",
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F8 => "F8",
            Self::F9 => "F9",
            Self::F10 => "F10",
            Self::F11 => "F11",
            Self::F12 => "F12",
            Self::Space => "Space",
            Self::Enter => "Enter",
            Self::Tab => "Tab",
            Self::Backspace => "Backspace",
            Self::Insert => "Insert",
            Self::Delete => "Delete",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "PageUp",
            Self::PageDown => "PageDown",
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Backquote => "`",
            Self::Minus => "-",
            Self::Equal => "=",
            Self::BracketLeft => "[",
            Self::BracketRight => "]",
            Self::Backslash => "\\",
            Self::Semicolon => ";",
            Self::Quote => "'",
            Self::Comma => ",",
            Self::Period => ".",
            Self::Slash => "/",
            Self::Numpad0 => "Num0",
            Self::Numpad1 => "Num1",
            Self::Numpad2 => "Num2",
            Self::Numpad3 => "Num3",
            Self::Numpad4 => "Num4",
            Self::Numpad5 => "Num5",
            Self::Numpad6 => "Num6",
            Self::Numpad7 => "Num7",
            Self::Numpad8 => "Num8",
            Self::Numpad9 => "Num9",
            Self::CapsLock => "CapsLock",
            Self::Pause => "Pause",
            Self::ScrollLock => "ScrollLock",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyCombo {
    #[serde(default)]
    pub modifiers: ModifierMask,
    pub key: KeyCode,
}

impl KeyCombo {
    pub fn single(key: KeyCode) -> Self {
        Self {
            modifiers: ModifierMask::NONE,
            key,
        }
    }

    pub fn display_string(self) -> String {
        let mut parts: Vec<&'static str> = Vec::with_capacity(4);
        if self.modifiers.any_ctrl {
            parts.push("Ctrl");
        } else {
            if self.modifiers.l_ctrl {
                parts.push("LCtrl");
            }
            if self.modifiers.r_ctrl {
                parts.push("RCtrl");
            }
        }
        if self.modifiers.any_alt {
            parts.push("Alt");
        } else {
            if self.modifiers.l_alt {
                parts.push("LAlt");
            }
            if self.modifiers.r_alt {
                parts.push("RAlt");
            }
        }
        if self.modifiers.any_shift {
            parts.push("Shift");
        } else {
            if self.modifiers.l_shift {
                parts.push("LShift");
            }
            if self.modifiers.r_shift {
                parts.push("RShift");
            }
        }
        parts.push(self.key.display_label());
        parts.join(" + ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutAction {
    SwapPreset,
    ProcessingOn,
    ProcessingOff,
    ProcessingToggle,
    HearMyselfOn,
    HearMyselfOff,
    HearMyselfToggle,
    NoiseReductionToggle,
    SwitchDenoiser,
    MuteToggle,
    PushToTalk,
    BringToFront,
    StopAllSounds,
}

impl ShortcutAction {
    pub const MVP_SYSTEM_ACTIONS: [ShortcutAction; 12] = [
        Self::SwapPreset,
        Self::ProcessingOn,
        Self::ProcessingOff,
        Self::ProcessingToggle,
        Self::HearMyselfOn,
        Self::HearMyselfOff,
        Self::HearMyselfToggle,
        Self::NoiseReductionToggle,
        Self::SwitchDenoiser,
        Self::MuteToggle,
        Self::PushToTalk,
        Self::BringToFront,
    ];

    pub fn display_label(self) -> &'static str {
        match self {
            Self::SwapPreset => "Swap preset",
            Self::ProcessingOn => "Processing on",
            Self::ProcessingOff => "Processing off",
            Self::ProcessingToggle => "Processing on/off",
            Self::HearMyselfOn => "Hear myself on",
            Self::HearMyselfOff => "Hear myself off",
            Self::HearMyselfToggle => "Hear myself on/off",
            Self::NoiseReductionToggle => "Noise reduction on/off",
            Self::SwitchDenoiser => "Switch denoiser",
            Self::MuteToggle => "Mute mic on/off",
            Self::PushToTalk => "Push to talk",
            Self::BringToFront => "Bring to front",
            Self::StopAllSounds => "Stop all sounds",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutMap {
    pub bindings: BTreeMap<ShortcutAction, KeyCombo>,
    pub sound_bindings: BTreeMap<String, KeyCombo>,
    pub ptt_release_delay_ms: u32,
}

impl Default for ShortcutMap {
    fn default() -> Self {
        Self {
            bindings: BTreeMap::new(),
            sound_bindings: BTreeMap::new(),
            ptt_release_delay_ms: 150,
        }
    }
}

impl ShortcutMap {
    pub fn set_binding(
        &mut self,
        action: ShortcutAction,
        combo: KeyCombo,
    ) -> Option<ShortcutAction> {
        let displaced = self
            .bindings
            .iter()
            .find(|&(&existing_action, &existing_combo)| {
                existing_action != action && existing_combo == combo
            })
            .map(|(&existing_action, _)| existing_action);
        if let Some(prev) = displaced {
            self.bindings.remove(&prev);
        }
        self.bindings.insert(action, combo);
        displaced
    }

    pub fn clear_binding(&mut self, action: ShortcutAction) {
        self.bindings.remove(&action);
    }

    pub fn clear_all(&mut self) {
        self.bindings.clear();
    }

    pub fn get(&self, action: ShortcutAction) -> Option<KeyCombo> {
        self.bindings.get(&action).copied()
    }

    pub fn find_matching_action(
        &self,
        pressed: PressedModifiers,
        key: KeyCode,
    ) -> Option<ShortcutAction> {
        self.bindings
            .iter()
            .find(|(_, combo)| combo.key == key && combo.modifiers.matches(pressed))
            .map(|(&action, _)| action)
    }

    pub fn ptt_combo(&self) -> Option<KeyCombo> {
        self.get(ShortcutAction::PushToTalk)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_right_modifier_distinction_and_formatting() {
        let lalt_f = KeyCombo {
            modifiers: ModifierMask {
                l_alt: true,
                ..ModifierMask::NONE
            },
            key: KeyCode::F,
        };
        assert_eq!(lalt_f.display_string(), "LAlt + F");

        let left_pressed = PressedModifiers {
            l_alt: true,
            ..PressedModifiers::default()
        };
        let right_pressed = PressedModifiers {
            r_alt: true,
            ..PressedModifiers::default()
        };
        assert!(lalt_f.modifiers.matches(left_pressed));
        assert!(!lalt_f.modifiers.matches(right_pressed));

        let any_alt_q = KeyCombo {
            modifiers: ModifierMask {
                any_alt: true,
                ..ModifierMask::NONE
            },
            key: KeyCode::Q,
        };
        assert_eq!(any_alt_q.display_string(), "Alt + Q");
        assert!(any_alt_q.modifiers.matches(left_pressed));
        assert!(any_alt_q.modifiers.matches(right_pressed));
    }

    #[test]
    fn conflict_detection_reassigns_cleanly() {
        let mut map = ShortcutMap::default();
        let combo_q = KeyCombo::single(KeyCode::Q);
        assert_eq!(map.set_binding(ShortcutAction::PushToTalk, combo_q), None);
        assert_eq!(
            map.set_binding(ShortcutAction::MuteToggle, combo_q),
            Some(ShortcutAction::PushToTalk)
        );
        assert_eq!(map.get(ShortcutAction::PushToTalk), None);
        assert_eq!(map.get(ShortcutAction::MuteToggle), Some(combo_q));
    }
}
