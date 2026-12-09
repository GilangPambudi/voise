use crate::state::UiState;
use crate::theme::{font_bold, font_medium, font_regular};
use crate::widgets::cards::segmented_control;
use crate::widgets::slider::styled_slider;
use egui::{Frame, Margin, Panel, Stroke, Ui, pos2};
use voise_core::{EngineCommand, PresetId};

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    Panel::right("voise_right_panel")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(260.0)
        .frame(
            Frame::new()
                .fill(tokens.sidebar)
                .inner_margin(Margin::symmetric(18, 20)),
        )
        .show(ui, |ui| {
            let panel_rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    pos2(panel_rect.left() - 18.0, panel_rect.top() - 20.0),
                    pos2(panel_rect.left() - 18.0, panel_rect.bottom() + 20.0),
                ],
                Stroke::new(1.0, tokens.border_subtle),
            );

            let preset_title = state.config.active_preset.display_name();
            let preset_desc = match state.config.active_preset {
                PresetId::CleanMic => "Voice-focused clarity with gentle presence.",
                PresetId::Flat => "Transparent pass-through without tonal shaping.",
            };

            ui.label(
                egui::RichText::new(preset_title)
                    .font(font_bold(16.0))
                    .color(tokens.fg),
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(preset_desc)
                    .font(font_regular(12.5))
                    .color(tokens.muted),
            );
            ui.add_space(14.0);

            if segmented_control(
                ui,
                &tokens,
                &mut state.config.active_preset,
                &[
                    (PresetId::CleanMic, "Clean mic"),
                    (PresetId::Flat, "Flat"),
                ],
                true,
            ) {
                let eq = state.config.active_eq();
                state.send_engine(EngineCommand::SetPreset(state.config.active_preset));
                state.send_engine(EngineCommand::SetEq(eq));
                state.mark_config_dirty();
            }

            ui.add_space(20.0);

            let mut eq = state.config.active_eq();
            let mut eq_changed = false;

            ui.label(
                egui::RichText::new("Volume")
                    .font(font_medium(13.0))
                    .color(tokens.fg),
            );
            ui.add_space(4.0);
            let vol_text = format!("{:.0}", eq.voice_volume);
            if styled_slider(
                ui,
                &tokens,
                &mut eq.voice_volume,
                0.0..=150.0,
                &vol_text,
                44.0,
                24.0,
            )
            .changed()
            {
                eq.voice_volume = eq.voice_volume.round();
                eq_changed = true;
            }

            ui.add_space(14.0);

            ui.label(
                egui::RichText::new("Bass")
                    .font(font_medium(13.0))
                    .color(tokens.fg),
            );
            ui.add_space(4.0);
            let bass_text = format!("{:.0}", eq.bass);
            if styled_slider(
                ui,
                &tokens,
                &mut eq.bass,
                0.0..=100.0,
                &bass_text,
                44.0,
                24.0,
            )
            .changed()
            {
                eq.bass = eq.bass.round();
                eq_changed = true;
            }

            ui.add_space(14.0);

            ui.label(
                egui::RichText::new("Mid")
                    .font(font_medium(13.0))
                    .color(tokens.fg),
            );
            ui.add_space(4.0);
            let mid_text = format!("{:.0}", eq.mid);
            if styled_slider(
                ui,
                &tokens,
                &mut eq.mid,
                0.0..=100.0,
                &mid_text,
                44.0,
                24.0,
            )
            .changed()
            {
                eq.mid = eq.mid.round();
                eq_changed = true;
            }

            ui.add_space(14.0);

            ui.label(
                egui::RichText::new("Treble")
                    .font(font_medium(13.0))
                    .color(tokens.fg),
            );
            ui.add_space(4.0);
            let treble_text = format!("{:.0}", eq.treble);
            if styled_slider(
                ui,
                &tokens,
                &mut eq.treble,
                0.0..=100.0,
                &treble_text,
                44.0,
                24.0,
            )
            .changed()
            {
                eq.treble = eq.treble.round();
                eq_changed = true;
            }

            if eq_changed {
                *state.config.active_eq_mut() = eq;
                state.send_engine(EngineCommand::SetEq(eq));
                state.mark_config_dirty();
            }
        });
}
