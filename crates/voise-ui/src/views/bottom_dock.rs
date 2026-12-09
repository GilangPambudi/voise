use crate::icons::{draw_headphones, draw_mic, draw_mic_off, draw_power};
use crate::state::UiState;
use crate::theme::font_medium;
use egui::{
    CornerRadius, CursorIcon, Frame, Margin, Panel, Rect, Sense, Stroke, StrokeKind, Ui, vec2,
};
use voise_core::EngineCommand;

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    Panel::bottom("voise_bottom_dock")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(110.0)
        .frame(
            Frame::new()
                .fill(tokens.bg)
                .inner_margin(Margin {
                    left: 20,
                    right: 20,
                    top: 10,
                    bottom: 14,
                }),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;

            let pill_inner_w = 36.0 + 12.0 + 44.0 + 12.0 + 36.0;
            let pill_total_w = pill_inner_w + 28.0;
            let side_pad = ((ui.available_width() - pill_total_w) * 0.5).max(0.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(side_pad);

                Frame::new()
                    .fill(tokens.surface)
                    .stroke(Stroke::new(1.0, tokens.border))
                    .corner_radius(CornerRadius::same(30))
                    .shadow(tokens.dock_shadow)
                    .inner_margin(Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.set_width(pill_inner_w);
                        ui.set_height(44.0);
                        ui.horizontal_centered(|ui| {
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
                            let (pwr_bg, pwr_fg, pwr_border) = if state.config.engine_power {
                                (tokens.fg, tokens.bg, tokens.fg)
                            } else if pwr_resp.hovered() {
                                (tokens.surface_hover, tokens.fg, tokens.border)
                            } else {
                                (tokens.surface_2, tokens.muted, tokens.border)
                            };
                            ui.painter().circle_filled(pwr_rect.center(), 18.0, pwr_bg);
                            ui.painter().circle_stroke(
                                pwr_rect.center(),
                                17.5,
                                Stroke::new(1.0, pwr_border),
                            );
                            draw_power(
                                ui.painter(),
                                Rect::from_center_size(pwr_rect.center(), vec2(16.0, 16.0)),
                                pwr_fg,
                                2.0,
                            );
                            pwr_resp.on_hover_text("Turn processing on or off");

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
                                    21.5,
                                    Stroke::new(1.5, tokens.red),
                                );
                                draw_mic_off(
                                    ui.painter(),
                                    Rect::from_center_size(mute_rect.center(), vec2(19.0, 19.0)),
                                    tokens.red,
                                    2.0,
                                );
                            } else {
                                ui.painter().circle_filled(
                                    mute_rect.center(),
                                    22.0,
                                    tokens.accent,
                                );
                                draw_mic(
                                    ui.painter(),
                                    Rect::from_center_size(mute_rect.center(), vec2(19.0, 19.0)),
                                    tokens.accent_fg,
                                    2.0,
                                );
                            }
                            mute_resp.on_hover_text("Mute or unmute mic");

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
                                (tokens.fg, tokens.bg)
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
                                Rect::from_center_size(hear_rect.center(), vec2(16.0, 16.0)),
                                hear_fg,
                                1.9,
                            );
                            hear_resp.on_hover_text("Hear myself");
                        });
                    });
            });

            let is_active = state.config.engine_power && !state.muted;
            let dot_color = if is_active {
                tokens.green
            } else {
                tokens.faint
            };
            let (status_text, status_color) = if !state.config.engine_power {
                (
                    "Off · Raw mic goes straight through".to_owned(),
                    tokens.muted,
                )
            } else if state.muted {
                ("Muted".to_owned(), tokens.muted)
            } else {
                let denoiser = if state.config.noise_reduction_enabled {
                    state.config.denoiser_engine.display_name()
                } else {
                    "No noise reduction"
                };
                let mut text = format!("On · {denoiser}");
                if state.hear_myself {
                    text.push_str(" · Hearing myself");
                }
                if !state.connected_apps.is_empty() {
                    text.push_str(" · Connected to ");
                    text.push_str(&state.connected_apps.join(", "));
                }
                (text, tokens.muted)
            };

            let galley = ui
                .painter()
                .layout_no_wrap(status_text.clone(), font_medium(13.0), status_color);
            let row_w = 7.0 + 8.0 + galley.size().x;
            let row_pad = ((ui.available_width() - row_w) * 0.5).max(0.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(row_pad);
                let (dot_rect, _) = ui.allocate_exact_size(vec2(7.0, 18.0), Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.5, dot_color);
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(status_text)
                        .font(font_medium(13.0))
                        .color(status_color),
                );
            });
        });
}
