use crate::state::UiState;
use crate::theme::{ThemeTokens, font_bold, font_regular, font_semibold};
use crate::widgets::cards::segmented_control;
use crate::widgets::slider::{slider_only, value_chip};
use egui::{Align, Frame, Layout, Margin, Panel, Stroke, Ui, pos2};
use voise_core::{EngineCommand, PresetId};

fn eq_slider_row(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(font_semibold(13.0))
                .color(tokens.fg),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let text = format!("{:.0}", *value);
            value_chip(ui, tokens, &text, 44.0, 24.0);
        });
    });
    ui.add_space(6.0);
    if slider_only(ui, tokens, value, range).changed() {
        *value = value.round();
        changed = true;
    }
    changed
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    Panel::right("voise_right_panel")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(260.0)
        .frame(
            Frame::new()
                .fill(tokens.sidebar)
                .inner_margin(Margin::symmetric(16, 20)),
        )
        .show(ui, |ui| {
            let panel_rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    pos2(panel_rect.left() - 16.0, panel_rect.top() - 20.0),
                    pos2(panel_rect.left() - 16.0, panel_rect.bottom() + 20.0),
                ],
                Stroke::new(1.0, tokens.border),
            );

            let preset_title = state.config.active_preset.display_name();
            let preset_desc = match state.config.active_preset {
                PresetId::CleanMic => "Vocal EQ with a soft limiter.",
                PresetId::Flat => "No EQ. Only noise removal runs.",
            };

            ui.label(
                egui::RichText::new(preset_title)
                    .font(font_bold(16.0))
                    .color(tokens.fg),
            );
            ui.add_space(3.0);
            ui.label(
                egui::RichText::new(preset_desc)
                    .font(font_regular(13.0))
                    .color(tokens.muted),
            );
            ui.add_space(16.0);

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

            if eq_slider_row(ui, &tokens, "Volume", &mut eq.voice_volume, 0.0..=150.0) {
                eq_changed = true;
            }
            ui.add_space(16.0);

            if eq_slider_row(ui, &tokens, "Bass", &mut eq.bass, 0.0..=100.0) {
                eq_changed = true;
            }
            ui.add_space(16.0);

            if eq_slider_row(ui, &tokens, "Mid", &mut eq.mid, 0.0..=100.0) {
                eq_changed = true;
            }
            ui.add_space(16.0);

            if eq_slider_row(ui, &tokens, "Treble", &mut eq.treble, 0.0..=100.0) {
                eq_changed = true;
            }

            if eq_changed {
                *state.config.active_eq_mut() = eq;
                state.send_engine(EngineCommand::SetEq(eq));
                state.mark_config_dirty();
            }
        });
}
