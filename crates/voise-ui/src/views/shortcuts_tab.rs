use crate::state::{ShortcutsSubTab, UiState};
use crate::theme::{ThemeTokens, font_medium, font_mono_medium, font_regular, font_semibold};
use crate::widgets::cards::{
    KeybindAction, card_frame, ghost_button_styled, keybind_chip,
    segmented_control_styled, shortcut_card_frame, two_column_row,
};
use egui::epaint::text::LayoutJob;
use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Galley, Key, Layout, Margin, Rect, Sense, Stroke,
    Ui, pos2, vec2,
};
use std::sync::Arc;
use voise_core::{EngineCommand, KeyCode, KeyCombo, ModifierMask, ShortcutAction, VoiceId};

const ROW_H: f32 = 52.0;
const CHIP_W: f32 = 132.0;
const CHIP_H: f32 = 32.0;

fn map_egui_key(key: Key) -> Option<KeyCode> {
    match key {
        Key::A => Some(KeyCode::A),
        Key::B => Some(KeyCode::B),
        Key::C => Some(KeyCode::C),
        Key::D => Some(KeyCode::D),
        Key::E => Some(KeyCode::E),
        Key::F => Some(KeyCode::F),
        Key::G => Some(KeyCode::G),
        Key::H => Some(KeyCode::H),
        Key::I => Some(KeyCode::I),
        Key::J => Some(KeyCode::J),
        Key::K => Some(KeyCode::K),
        Key::L => Some(KeyCode::L),
        Key::M => Some(KeyCode::M),
        Key::N => Some(KeyCode::N),
        Key::O => Some(KeyCode::O),
        Key::P => Some(KeyCode::P),
        Key::Q => Some(KeyCode::Q),
        Key::R => Some(KeyCode::R),
        Key::S => Some(KeyCode::S),
        Key::T => Some(KeyCode::T),
        Key::U => Some(KeyCode::U),
        Key::V => Some(KeyCode::V),
        Key::W => Some(KeyCode::W),
        Key::X => Some(KeyCode::X),
        Key::Y => Some(KeyCode::Y),
        Key::Z => Some(KeyCode::Z),
        Key::Num0 => Some(KeyCode::Digit0),
        Key::Num1 => Some(KeyCode::Digit1),
        Key::Num2 => Some(KeyCode::Digit2),
        Key::Num3 => Some(KeyCode::Digit3),
        Key::Num4 => Some(KeyCode::Digit4),
        Key::Num5 => Some(KeyCode::Digit5),
        Key::Num6 => Some(KeyCode::Digit6),
        Key::Num7 => Some(KeyCode::Digit7),
        Key::Num8 => Some(KeyCode::Digit8),
        Key::Num9 => Some(KeyCode::Digit9),
        Key::F1 => Some(KeyCode::F1),
        Key::F2 => Some(KeyCode::F2),
        Key::F3 => Some(KeyCode::F3),
        Key::F4 => Some(KeyCode::F4),
        Key::F5 => Some(KeyCode::F5),
        Key::F6 => Some(KeyCode::F6),
        Key::F7 => Some(KeyCode::F7),
        Key::F8 => Some(KeyCode::F8),
        Key::F9 => Some(KeyCode::F9),
        Key::F10 => Some(KeyCode::F10),
        Key::F11 => Some(KeyCode::F11),
        Key::F12 => Some(KeyCode::F12),
        Key::Space => Some(KeyCode::Space),
        Key::Enter => Some(KeyCode::Enter),
        Key::Tab => Some(KeyCode::Tab),
        Key::Backspace => Some(KeyCode::Backspace),
        Key::Insert => Some(KeyCode::Insert),
        Key::Delete => Some(KeyCode::Delete),
        Key::Home => Some(KeyCode::Home),
        Key::End => Some(KeyCode::End),
        Key::PageUp => Some(KeyCode::PageUp),
        Key::PageDown => Some(KeyCode::PageDown),
        Key::ArrowUp => Some(KeyCode::Up),
        Key::ArrowDown => Some(KeyCode::Down),
        Key::ArrowLeft => Some(KeyCode::Left),
        Key::ArrowRight => Some(KeyCode::Right),
        Key::Backtick => Some(KeyCode::Backquote),
        Key::Minus => Some(KeyCode::Minus),
        Key::Equals => Some(KeyCode::Equal),
        Key::OpenBracket => Some(KeyCode::BracketLeft),
        Key::CloseBracket => Some(KeyCode::BracketRight),
        Key::Backslash => Some(KeyCode::Backslash),
        Key::Semicolon => Some(KeyCode::Semicolon),
        Key::Quote => Some(KeyCode::Quote),
        Key::Comma => Some(KeyCode::Comma),
        Key::Period => Some(KeyCode::Period),
        Key::Slash => Some(KeyCode::Slash),
        _ => None,
    }
}

pub fn poll_in_window_key_fallback(ui: &Ui, state: &mut UiState) {
    if !state.is_recording_shortcut() {
        return;
    }

    let mut cancel = false;
    let mut captured: Option<KeyCombo> = None;

    ui.input(|i| {
        for ev in &i.events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = ev
            {
                if *key == Key::Escape {
                    cancel = true;
                    break;
                }
                if let Some(code) = map_egui_key(*key) {
                    let mask = ModifierMask {
                        any_ctrl: modifiers.ctrl || modifiers.command,
                        any_alt: modifiers.alt,
                        any_shift: modifiers.shift,
                        ..ModifierMask::NONE
                    };
                    captured = Some(KeyCombo {
                        modifiers: mask,
                        key: code,
                    });
                    break;
                }
            }
        }
    });

    if cancel {
        state.set_recording_action(None);
        state.set_recording_sound(None);
        state.set_recording_voice(None);
    } else if let Some(combo) = captured {
        state.apply_recorded_combo(combo);
    }
}

fn action_subtitle(action: ShortcutAction, ptt_delay_ms: u32) -> Option<String> {
    match action {
        ShortcutAction::SwapPreset => Some("Clean mic <-> Flat".to_owned()),
        ShortcutAction::SwitchDenoiser => Some("RNNoise <-> DeepFilterNet3".to_owned()),
        ShortcutAction::PushToTalk => Some(format!("Hold to talk · {ptt_delay_ms} ms release")),
        ShortcutAction::StopAllSounds => Some("Stops every sound that is playing".to_owned()),
        ShortcutAction::SwapVoice => Some("Clean mic <-> last voice".to_owned()),
        _ => None,
    }
}

fn row_divider(ui: &mut Ui, tokens: &ThemeTokens, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            pos2(rect.left(), rect.center().y),
            pos2(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0, tokens.border_subtle),
    );
}

fn shortcut_row(ui: &mut Ui, state: &mut UiState, action: ShortcutAction, disabled: bool) {
    let tokens = state.tokens;
    let bound = state
        .config
        .shortcuts
        .get(action)
        .map(|c| c.display_string());
    let is_recording = state.recording_action == Some(action);
    let subtitle = action_subtitle(action, state.config.shortcuts.ptt_release_delay_ms);

    let (row_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let chip_rect = Rect::from_min_size(
        pos2(
            row_rect.right() - CHIP_W,
            row_rect.center().y - CHIP_H * 0.5,
        ),
        vec2(CHIP_W, CHIP_H),
    );
    let text_w = (row_rect.width() - CHIP_W - 12.0).max(40.0);

    let title = truncated_galley(
        ui,
        action.display_label().to_owned(),
        font_medium(13.0),
        if disabled { tokens.faint } else { tokens.fg },
        text_w,
    );
    let sub = subtitle
        .map(|s| truncated_galley(ui, s, font_mono_medium(11.0), tokens.faint, text_w));
    let block_h = title.size().y + sub.as_ref().map_or(0.0, |g| g.size().y + 2.0);
    let top = row_rect.center().y - block_h * 0.5;
    let title_h = title.size().y;
    ui.painter()
        .galley(pos2(row_rect.left(), top), title, tokens.fg);
    if let Some(g) = sub {
        ui.painter()
            .galley(pos2(row_rect.left(), top + title_h + 2.0), g, tokens.faint);
    }

    let chip_id = ui.scope_id().with(action.display_label());
    match keybind_chip(
        ui,
        &tokens,
        chip_rect,
        chip_id,
        bound.as_deref(),
        is_recording,
        disabled,
    ) {
        KeybindAction::None => {}
        KeybindAction::StartRecording => {
            state.set_recording_action(Some(action));
        }
        KeybindAction::CancelRecording => {
            state.set_recording_action(None);
        }
        KeybindAction::Clear => {
            state.config.shortcuts.clear_binding(action);
            if action == ShortcutAction::PushToTalk {
                state.send_engine(EngineCommand::SetPushToTalkMode {
                    enabled: false,
                    release_delay_ms: state.config.shortcuts.ptt_release_delay_ms,
                });
            }
            state.shortcut_conflict_notice = None;
            state.mark_config_dirty();
        }
    }
}

fn sound_shortcut_row(ui: &mut Ui, state: &mut UiState, index: usize) {
    let tokens = state.tokens;
    let Some(entry) = state.config.soundboard.get(index) else {
        return;
    };
    let sound_id = entry.id.clone();
    let name = entry.name.clone();
    let subtitle = format!("Plays: {}", entry.play_mode.display_label());
    let bound = state
        .config
        .shortcuts
        .sound_bindings
        .get(&sound_id)
        .map(|c| c.display_string());
    let is_recording = state.recording_sound.as_deref() == Some(sound_id.as_str());

    let (row_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let chip_rect = Rect::from_min_size(
        pos2(row_rect.right() - CHIP_W, row_rect.center().y - CHIP_H * 0.5),
        vec2(CHIP_W, CHIP_H),
    );
    let text_w = (row_rect.width() - CHIP_W - 12.0).max(40.0);

    let title = truncated_galley(ui, name, font_medium(13.0), tokens.fg, text_w);
    let sub = truncated_galley(ui, subtitle, font_mono_medium(11.0), tokens.faint, text_w);
    let title_h = title.size().y;
    let top = row_rect.center().y - (title_h + 2.0 + sub.size().y) * 0.5;
    ui.painter()
        .galley(pos2(row_rect.left(), top), title, tokens.fg);
    ui.painter()
        .galley(pos2(row_rect.left(), top + title_h + 2.0), sub, tokens.faint);

    let chip_id = ui.scope_id().with("sound_chip").with(&sound_id);
    match keybind_chip(
        ui,
        &tokens,
        chip_rect,
        chip_id,
        bound.as_deref(),
        is_recording,
        false,
    ) {
        KeybindAction::None => {}
        KeybindAction::StartRecording => state.set_recording_sound(Some(sound_id)),
        KeybindAction::CancelRecording => state.set_recording_sound(None),
        KeybindAction::Clear => {
            state.config.shortcuts.clear_sound_binding(&sound_id);
            state.shortcut_conflict_notice = None;
            state.mark_config_dirty();
        }
    }
}

fn voice_shortcut_row(ui: &mut Ui, state: &mut UiState, voice: VoiceId) {
    let tokens = state.tokens;
    let bound = state
        .config
        .shortcuts
        .voice_bindings
        .get(&voice)
        .map(|c| c.display_string());
    let is_recording = state.recording_voice == Some(voice);

    let (row_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let chip_rect = Rect::from_min_size(
        pos2(row_rect.right() - CHIP_W, row_rect.center().y - CHIP_H * 0.5),
        vec2(CHIP_W, CHIP_H),
    );
    let text_w = (row_rect.width() - CHIP_W - 12.0).max(40.0);

    let title = truncated_galley(
        ui,
        voice.shortcut_label().to_owned(),
        font_medium(13.0),
        tokens.fg,
        text_w,
    );
    let title_h = title.size().y;
    ui.painter().galley(
        pos2(row_rect.left(), row_rect.center().y - title_h * 0.5),
        title,
        tokens.fg,
    );

    let chip_id = ui.scope_id().with("voice_chip").with(voice);
    match keybind_chip(
        ui,
        &tokens,
        chip_rect,
        chip_id,
        bound.as_deref(),
        is_recording,
        false,
    ) {
        KeybindAction::None => {}
        KeybindAction::StartRecording => state.set_recording_voice(Some(voice)),
        KeybindAction::CancelRecording => state.set_recording_voice(None),
        KeybindAction::Clear => {
            state.config.shortcuts.clear_voice_binding(voice);
            state.shortcut_conflict_notice = None;
            state.mark_config_dirty();
        }
    }
}

fn truncated_galley(
    ui: &Ui,
    text: String,
    font: FontId,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text, font, color, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    poll_in_window_key_fallback(ui, state);

    let tokens = state.tokens;

    ui.horizontal(|ui| {
        segmented_control_styled(
            ui,
            &tokens,
            &mut state.shortcuts_sub_tab,
            &[
                (ShortcutsSubTab::System, "System shortcuts"),
                (ShortcutsSubTab::MyShortcuts, "My shortcuts"),
            ],
            false,
            true,
        );

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ghost_button_styled(ui, &tokens, "Clear all", true) {
                state.set_recording_action(None);
                state.set_recording_sound(None);
                state.set_recording_voice(None);
                state.shortcut_conflict_notice = None;
                if state.shortcuts_sub_tab == ShortcutsSubTab::MyShortcuts {
                    state.config.shortcuts.clear_all_sounds();
                } else {
                    state.config.shortcuts.clear_all();
                    state.config.shortcuts.voice_bindings.clear();
                    state.send_engine(EngineCommand::SetPushToTalkMode {
                        enabled: false,
                        release_delay_ms: state.config.shortcuts.ptt_release_delay_ms,
                    });
                }
                state.mark_config_dirty();
            }
        });
    });

    ui.add_space(12.0);
    ui.label(
        egui::RichText::new(
            "Global shortcuts work in the background and in games without blocking your keys. Click any button to record.",
        )
        .font(font_regular(13.0))
        .color(tokens.muted),
    );
    ui.add_space(12.0);

    if let Some(notice) = state.shortcut_conflict_notice.clone() {
        let full_w = ui.available_width();
        Frame::new()
            .fill(tokens.amber_soft)
            .stroke(Stroke::new(1.0, tokens.amber))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width((full_w - 26.0).max(200.0));
                ui.label(
                    egui::RichText::new(notice)
                        .font(font_medium(12.5))
                        .color(tokens.fg),
                );
            });
        ui.add_space(12.0);
    }

    if state.shortcuts_sub_tab == ShortcutsSubTab::MyShortcuts {
        let full_w = ui.available_width();
        if state.config.soundboard.is_empty() {
            card_frame(&tokens).show(ui, |ui| {
                ui.set_width((full_w - 34.0).max(200.0));
                ui.label(
                    egui::RichText::new("My shortcuts")
                        .font(font_semibold(14.0))
                        .color(tokens.fg),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "Sounds you add in the Soundboard show up here so you can give each one a global shortcut.",
                    )
                    .font(font_regular(13.0))
                    .color(tokens.muted),
                );
            });
            return;
        }
        shortcut_card_frame(&tokens).show(ui, |ui| {
            let inner_w = (full_w - 30.0).max(160.0);
            ui.set_width(inner_w);
            ui.spacing_mut().item_spacing.y = 0.0;
            for index in 0..state.config.soundboard.len() {
                if index > 0 {
                    row_divider(ui, &tokens, inner_w);
                }
                sound_shortcut_row(ui, state, index);
            }
        });
        return;
    }

    two_column_row(
        ui,
        state,
        14.0,
        |ui, state, col_w| {
            shortcut_card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 28.0).max(160.0);
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (idx, &action) in ShortcutAction::MVP_SYSTEM_ACTIONS[..7].iter().enumerate() {
                    if idx > 0 {
                        row_divider(ui, &tokens, inner_w);
                    }
                    shortcut_row(ui, state, action, false);
                }
            });
        },
        |ui, state, col_w| {
            shortcut_card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 28.0).max(160.0);
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (idx, &action) in ShortcutAction::MVP_SYSTEM_ACTIONS[7..].iter().enumerate() {
                    if idx > 0 {
                        row_divider(ui, &tokens, inner_w);
                    }
                    shortcut_row(ui, state, action, false);
                }

                row_divider(ui, &tokens, inner_w);
                shortcut_row(ui, state, ShortcutAction::StopAllSounds, false);

                row_divider(ui, &tokens, inner_w);
                shortcut_row(ui, state, ShortcutAction::SwapVoice, false);
            });
        },
    );

    ui.add_space(14.0);
    two_column_row(
        ui,
        state,
        14.0,
        |ui, state, col_w| {
            shortcut_card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 28.0).max(160.0);
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (idx, &voice) in VoiceId::ALL[..5].iter().enumerate() {
                    if idx > 0 {
                        row_divider(ui, &tokens, inner_w);
                    }
                    voice_shortcut_row(ui, state, voice);
                }
            });
        },
        |ui, state, col_w| {
            shortcut_card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 28.0).max(160.0);
                ui.set_width(inner_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (idx, &voice) in VoiceId::ALL[5..].iter().enumerate() {
                    if idx > 0 {
                        row_divider(ui, &tokens, inner_w);
                    }
                    voice_shortcut_row(ui, state, voice);
                }
            });
        },
    );
}
