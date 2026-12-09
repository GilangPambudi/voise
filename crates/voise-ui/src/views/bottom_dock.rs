use crate::icons::{draw_headphones, draw_mic, draw_mic_off, draw_power};
use crate::state::UiState;
use crate::theme::font_medium;
use egui::{
    Align, CornerRadius, CursorIcon, Frame, Layout, Margin, Panel, Rect, Sense, Stroke, StrokeKind,
    Ui, vec2,
};
use voise_core::EngineCommand;

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    Panel::bottom("voise_bottom_dock")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(88.0)
        .frame(
            Frame::new()
                .fill(tokens.bg)
                .inner_margin(Margin::symmetric(16, 8)),
        )
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;

                Frame::new()
                    .fill(tokens.surface)
                    .stroke(Stroke::new(1.0, tokens.border))
                    .corner_radius(CornerRadius::same(28))
                    .shadow(tokens.dock_shadow)
                    .inner_margin(Margin::symmetric(14, 6))
                    .show(ui, |ui| {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;

                            let (pwr_rect, pwr_resp) =
                                ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                            if pwr_resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if pwr_resp.clicked() {
                                state.config.engine_power = !state.config.engine_power;
                                state.send_engine(EngineCommand::SetEnginePower(
                                    state.config.engine_power,
                                ));
                                state.mark_config_dirty();
                            }
                            let (pwr_bg, pwr_fg) = if state.config.engine_power {
                                (tokens.fg, tokens.bg)
                            } else if pwr_resp.hovered() {
                                (tokens.surface_hover, tokens.fg)
                            } else {
                                (tokens.surface_2, tokens.muted)
                            };
                            ui.painter().circle_filled(pwr_rect.center(), 18.0, pwr_bg);
                            draw_power(
                                ui.painter(),
                                Rect::from_center_size(pwr_rect.center(), vec2(17.0, 17.0)),
                                pwr_fg,
                                1.9,
                            );
                            pwr_resp.on_hover_text("Toggle Voise processing");

                            let (mute_rect, mute_resp) =
                                ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
                            if mute_resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if mute_resp.clicked() {
                                state.muted = !state.muted;
                                state.send_engine(EngineCommand::SetMuted(state.muted));
                            }
                            if state.muted {
                                ui.painter().circle_filled(
                                    mute_rect.center(),
                                    22.0,
                                    tokens.red_soft,
                                );
                                ui.painter().circle_stroke(
                                    mute_rect.center(),
                                    22.0,
                                    Stroke::new(1.5, tokens.red),
                                );
                                draw_mic_off(
                                    ui.painter(),
                                    Rect::from_center_size(mute_rect.center(), vec2(20.0, 20.0)),
                                    tokens.red,
                                    1.9,
                                );
                            } else {
                                ui.painter().circle_filled(
                                    mute_rect.center(),
                                    22.0,
                                    tokens.accent,
                                );
                                draw_mic(
                                    ui.painter(),
                                    Rect::from_center_size(mute_rect.center(), vec2(20.0, 20.0)),
                                    tokens.accent_fg,
                                    1.9,
                                );
                            }
                            mute_resp.on_hover_text("Mute microphone");

                            let (hear_rect, hear_resp) =
                                ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                            if hear_resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if hear_resp.clicked() {
                                state.hear_myself = !state.hear_myself;
                                state.send_engine(EngineCommand::SetHearMyself(state.hear_myself));
                            }
                            let (hear_bg, hear_fg) = if state.hear_myself {
                                (tokens.accent, tokens.accent_fg)
                            } else if hear_resp.hovered() {
                                (tokens.surface_hover, tokens.fg)
                            } else {
                                (tokens.surface_2, tokens.muted)
                            };
                            ui.painter().circle_filled(hear_rect.center(), 18.0, hear_bg);
                            if !state.hear_myself {
                                ui.painter().rect_stroke(
                                    hear_rect,
                                    CornerRadius::same(18),
                                    Stroke::new(1.0, tokens.border),
                                    StrokeKind::Inside,
                                );
                            }
                            draw_headphones(
                                ui.painter(),
                                Rect::from_center_size(hear_rect.center(), vec2(17.0, 17.0)),
                                hear_fg,
                                1.8,
                            );
                            hear_resp.on_hover_text("Hear myself");
                        });
                    });

                let (status_text, status_color) = if state.muted {
                    ("Muted".to_owned(), tokens.red)
                } else if !state.config.engine_power {
                    (
                        "Off · Raw mic goes straight through".to_owned(),
                        tokens.muted,
                    )
                } else {
                    let denoiser = if state.config.noise_reduction_enabled {
                        state.config.denoiser_engine.display_name()
                    } else {
                        "Noise reduction off"
                    };
                    if state.connected_apps.is_empty() {
                        (format!("On · {denoiser}"), tokens.muted)
                    } else {
                        (
                            format!(
                                "On · {denoiser} · Connected to {}",
                                state.connected_apps.join(", ")
                            ),
                            tokens.muted,
                        )
                    }
                };

                ui.label(
                    egui::RichText::new(status_text)
                        .font(font_medium(12.0))
                        .color(status_color),
                );
            });
        });
}
