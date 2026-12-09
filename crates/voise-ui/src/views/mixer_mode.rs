use crate::icons::{draw_headphones, draw_mic};
use crate::state::UiState;
use crate::theme::{ThemeTokens, font_medium, font_semibold};
use crate::widgets::cards::{card_frame, dimmed_group};
use crate::widgets::slider::{value_chip, vertical_fader};
use egui::{Align, Color32, Layout, Sense, Ui, vec2};
use voise_core::EngineCommand;

const CARD_H: f32 = 260.0;
const WIDE_MIN_W: f32 = 640.0;

enum FaderIcon {
    Mic,
    Headphones,
}

fn fader_column(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    label: &str,
    icon: FaderIcon,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    soon: bool,
) -> bool {
    let mut changed = false;
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;

        let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
        let icon_color = if ui.is_enabled() {
            tokens.muted
        } else {
            tokens.faint
        };
        match icon {
            FaderIcon::Mic => draw_mic(ui.painter(), icon_rect, icon_color, 1.6),
            FaderIcon::Headphones => draw_headphones(ui.painter(), icon_rect, icon_color, 1.6),
        }

        if vertical_fader(ui, tokens, value, range, 150.0).changed() {
            *value = value.round();
            changed = true;
        }

        let val_text = format!("{:.0}%", *value);
        value_chip(ui, tokens, &val_text, 48.0, 24.0);

        ui.label(
            egui::RichText::new(label)
                .font(font_medium(12.0))
                .color(if ui.is_enabled() {
                    tokens.fg
                } else {
                    tokens.faint
                }),
        );

        if soon {
            let (badge_rect, _) = ui.allocate_exact_size(vec2(38.0, 14.0), Sense::hover());
            ui.painter()
                .rect_filled(badge_rect, egui::CornerRadius::same(4), Color32::TRANSPARENT);
            ui.label(
                egui::RichText::new("Soon")
                    .font(font_semibold(10.5))
                    .color(tokens.faint),
            );
        }
    });
    changed
}

fn input_card(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens, width: f32) -> bool {
    let mut changed = false;
    ui.allocate_ui_with_layout(vec2(width, CARD_H), Layout::top_down(Align::Min), |ui| {
        card_frame(tokens).show(ui, |ui| {
            ui.label(
                egui::RichText::new("Input")
                    .font(font_semibold(14.0))
                    .color(tokens.fg),
            );
            ui.add_space(12.0);
            if fader_column(
                ui,
                tokens,
                "Mic gain",
                FaderIcon::Mic,
                &mut state.config.mixer.mic_input,
                0.0..=150.0,
                false,
            ) {
                changed = true;
            }
        });
    });
    changed
}

fn channels_card(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens, width: f32) -> bool {
    let mut changed = false;
    ui.allocate_ui_with_layout(vec2(width, CARD_H), Layout::top_down(Align::Min), |ui| {
        card_frame(tokens).show(ui, |ui| {
            ui.label(
                egui::RichText::new("Channels")
                    .font(font_semibold(14.0))
                    .color(tokens.fg),
            );
            ui.add_space(12.0);
            ui.columns(4, |cols| {
                if fader_column(
                    &mut cols[0],
                    tokens,
                    "Voice · Ears",
                    FaderIcon::Headphones,
                    &mut state.config.mixer.voice_monitor,
                    0.0..=100.0,
                    false,
                ) {
                    changed = true;
                }
                if fader_column(
                    &mut cols[1],
                    tokens,
                    "Voice · Mic",
                    FaderIcon::Mic,
                    &mut state.config.mixer.voice_virtual,
                    0.0..=100.0,
                    false,
                ) {
                    changed = true;
                }
                dimmed_group(&mut cols[2], false, |ui| {
                    fader_column(
                        ui,
                        tokens,
                        "SFX · Ears",
                        FaderIcon::Headphones,
                        &mut state.config.mixer.sfx_monitor,
                        0.0..=100.0,
                        true,
                    );
                });
                dimmed_group(&mut cols[3], false, |ui| {
                    fader_column(
                        ui,
                        tokens,
                        "SFX · Mic",
                        FaderIcon::Mic,
                        &mut state.config.mixer.sfx_virtual,
                        0.0..=100.0,
                        true,
                    );
                });
            });
        });
    });
    changed
}

fn output_card(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens, width: f32) -> bool {
    let mut changed = false;
    ui.allocate_ui_with_layout(vec2(width, CARD_H), Layout::top_down(Align::Min), |ui| {
        card_frame(tokens).show(ui, |ui| {
            ui.label(
                egui::RichText::new("Output")
                    .font(font_semibold(14.0))
                    .color(tokens.fg),
            );
            ui.add_space(12.0);
            ui.columns(2, |cols| {
                if fader_column(
                    &mut cols[0],
                    tokens,
                    "Headphones",
                    FaderIcon::Headphones,
                    &mut state.config.mixer.master_monitor,
                    0.0..=100.0,
                    false,
                ) {
                    changed = true;
                }
                if fader_column(
                    &mut cols[1],
                    tokens,
                    "Virtual mic",
                    FaderIcon::Mic,
                    &mut state.config.mixer.master_virtual,
                    0.0..=100.0,
                    false,
                ) {
                    changed = true;
                }
            });
        });
    });
    changed
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    let total_w = ui.available_width();
    let gap = 12.0;
    let mut mixer_changed = false;

    if total_w >= WIDE_MIN_W {
        let unit = ((total_w - gap * 2.0) / 4.4).max(110.0);
        let col1_w = unit;
        let col2_w = unit * 2.0;
        let col3_w = (total_w - gap * 2.0 - col1_w - col2_w).max(140.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            mixer_changed |= input_card(ui, state, &tokens, col1_w);
            mixer_changed |= channels_card(ui, state, &tokens, col2_w);
            mixer_changed |= output_card(ui, state, &tokens, col3_w);
        });
    } else {
        let input_w = ((total_w - gap) * 0.4).floor();
        let output_w = total_w - gap - input_w;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            mixer_changed |= input_card(ui, state, &tokens, input_w);
            mixer_changed |= output_card(ui, state, &tokens, output_w);
        });
        mixer_changed |= channels_card(ui, state, &tokens, total_w);
    }

    if mixer_changed {
        state.send_engine(EngineCommand::SetMixerGains(state.config.mixer));
        state.mark_config_dirty();
    }
}
