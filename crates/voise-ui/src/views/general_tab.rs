use crate::state::{DIAG_SECS, UiOutboundAction, UiState};
use crate::theme::{ThemeTokens, font_medium, font_regular, font_semibold};
use crate::widgets::cards::{
    card_frame, dimmed_group, ghost_button, helper_text, subtle_divider, two_column_row,
};
use crate::widgets::slider::styled_slider;
use crate::widgets::toggle::pill_switch;
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Layout, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use std::time::Duration;
use voise_core::EngineCommand;
use voise_core::OverlayAnchor;
use voise_core::overlay::OVERLAY_OFFSET_LIMIT;

fn toggle_row(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    label: &str,
    sublabel: &str,
    checked: &mut bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let text_w = (ui.available_width() - 52.0).max(120.0);
        ui.allocate_ui_with_layout(
            egui::vec2(text_w, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(text_w);
                ui.label(
                    egui::RichText::new(label)
                        .font(font_semibold(13.5))
                        .color(tokens.fg),
                );
                ui.label(
                    egui::RichText::new(sublabel)
                        .font(font_regular(12.5))
                        .color(tokens.muted),
                );
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if pill_switch(ui, tokens, checked).changed() {
                changed = true;
            }
        });
    });
    changed
}

const PILL_H: f32 = 34.0;
const SAVED_VISIBLE: Duration = Duration::from_secs(4);

fn status_pill(
    ui: &mut Ui,
    text: &str,
    fill: Color32,
    color: Color32,
    icon: impl FnOnce(&egui::Painter, Pos2, Color32),
) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font_medium(13.0), color);
    let (rect, _) = ui.allocate_exact_size(
        vec2(galley.size().x + 28.0 + 16.0, PILL_H),
        egui::Sense::hover(),
    );
    let radius = CornerRadius::same((PILL_H / 2.0) as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, color),
        egui::StrokeKind::Inside,
    );
    icon(painter, pos2(rect.left() + 18.0, rect.center().y), color);
    painter.text(
        pos2(rect.left() + 30.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font_medium(13.0),
        color,
    );
}

fn diagnostic_section(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens, inner_w: f32) {
    state.expire_diagnostic();
    let ctx = ui.ctx().clone();

    if let Some(started) = state.diag_started {
        let elapsed = started.elapsed().as_secs_f32();
        let left = ((DIAG_SECS - elapsed).ceil() as i32).max(1);
        let pulse = 0.55 + 0.45 * (ui.input(|i| i.time) as f32 * 7.5).sin();
        status_pill(
            ui,
            &format!("Recording… {left} s left"),
            tokens.red_soft,
            tokens.red,
            |painter, center, color| {
                painter.circle_filled(center, 4.0, color.gamma_multiply(pulse));
            },
        );
        let (bar, _) = ui.allocate_exact_size(vec2(inner_w, 3.0), egui::Sense::hover());
        let progress = (elapsed / DIAG_SECS).clamp(0.0, 1.0);
        ui.painter().rect_filled(bar, CornerRadius::same(2), tokens.track);
        ui.painter().rect_filled(
            Rect::from_min_size(bar.min, vec2(bar.width() * progress, bar.height())),
            CornerRadius::same(2),
            tokens.red,
        );
        ctx.request_repaint_after(Duration::from_millis(100));
        helper_text(ui, tokens, "Speak normally, include a short pause. Keep quiet otherwise.");
        return;
    }

    let saved_recent = state
        .diag_last_result
        .as_ref()
        .is_some_and(|(_, at)| at.elapsed() < SAVED_VISIBLE);

    ui.horizontal(|ui| {
        if ghost_button(ui, tokens, "Record 10 s test") {
            state.start_diagnostic();
            ctx.request_repaint();
        }
        if saved_recent {
            status_pill(
                ui,
                "Saved",
                tokens.green.gamma_multiply(0.15),
                tokens.green,
                |painter, center, color| {
                    let stroke = Stroke::new(1.8, color);
                    let a = center + vec2(-4.0, 0.5);
                    let b = center + vec2(-1.5, 3.5);
                    let c = center + vec2(4.0, -3.5);
                    painter.line_segment([a, b], stroke);
                    painter.line_segment([b, c], stroke);
                },
            );
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    });

    let helper = if state.diag_failed {
        "Recording failed, try again."
    } else if state.diag_last_result.is_some() {
        "Saved to the logs folder. Recording again overwrites it."
    } else {
        "Saves raw mic, Voise output and Voicemod output (if running) to the logs folder."
    };
    helper_text(ui, tokens, helper);
}

fn anchor_picker(ui: &mut Ui, tokens: &ThemeTokens, anchor: &mut OverlayAnchor) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(132.0, 82.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(10), tokens.surface_2);
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, tokens.border),
        StrokeKind::Inside,
    );
    let inner = rect.shrink(9.0);
    let cell = vec2(26.0, 16.0);
    let mut changed = false;
    for row in 0..3 {
        for col in 0..3 {
            let Some(candidate) = OverlayAnchor::from_grid_cell(row, col) else {
                continue;
            };
            let center = pos2(
                inner.left() + cell.x * 0.5 + (inner.width() - cell.x) * col as f32 * 0.5,
                inner.top() + cell.y * 0.5 + (inner.height() - cell.y) * row as f32 * 0.5,
            );
            let spot = Rect::from_center_size(center, cell);
            let resp = ui
                .interact(spot, ui.scope_id().with(("overlay_anchor", row, col)), Sense::click())
                .on_hover_text(candidate.display_name());
            let selected = *anchor == candidate;
            let enabled = ui.is_enabled();
            if enabled && resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let (fill, border) = if selected {
                (tokens.accent, tokens.accent)
            } else if enabled && resp.hovered() {
                (tokens.surface_hover, tokens.border)
            } else {
                (tokens.surface, tokens.border)
            };
            painter.rect_filled(spot, CornerRadius::same(5), fill);
            painter.rect_stroke(
                spot,
                CornerRadius::same(5),
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
            if resp.clicked() && !selected {
                *anchor = candidate;
                changed = true;
            }
        }
    }
    changed
}

fn offset_row(ui: &mut Ui, tokens: &ThemeTokens, label: &str, value: &mut i32) -> bool {
    let mut changed = false;
    let limit = OVERLAY_OFFSET_LIMIT as f32;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.allocate_ui_with_layout(vec2(112.0, 28.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_width(112.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(label)
                        .font(font_medium(13.0))
                        .color(tokens.muted),
                )
                .truncate(),
            );
        });
        let mut current = *value as f32;
        let text = format!("{} px", *value);
        if styled_slider(ui, tokens, &mut current, -limit..=limit, &text, 64.0, 28.0).changed() {
            let next = current.round() as i32;
            if next != *value {
                *value = next;
                changed = true;
            }
        }
    });
    changed
}

fn overlay_card(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens, inner_w: f32) {
    ui.label(
        egui::RichText::new("Overlay")
            .font(font_semibold(14.0))
            .color(tokens.fg),
    );

    if toggle_row(
        ui,
        tokens,
        "Status overlay",
        "Shows mute, the active voice and playing sounds on top of your games. Not in Alt+Tab, clicks pass through.",
        &mut state.config.overlay.enabled,
    ) {
        state.mark_config_dirty();
    }

    subtle_divider(ui, tokens, inner_w);

    let enabled = state.config.overlay.enabled;
    dimmed_group(ui, enabled, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            if anchor_picker(ui, tokens, &mut state.config.overlay.anchor) {
                state.mark_config_dirty();
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(
                    egui::RichText::new("Position")
                        .font(font_semibold(13.5))
                        .color(tokens.fg),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "{} of the main screen",
                        state.config.overlay.anchor.display_name()
                    ))
                    .font(font_regular(12.5))
                    .color(tokens.muted),
                );
                ui.add_space(4.0);
                let moved =
                    state.config.overlay.offset_x != 0 || state.config.overlay.offset_y != 0;
                ui.add_enabled_ui(moved, |ui| {
                    if ghost_button(ui, tokens, "Reset offset") {
                        state.config.overlay.offset_x = 0;
                        state.config.overlay.offset_y = 0;
                        state.mark_config_dirty();
                    }
                });
            });
        });

        if offset_row(ui, tokens, "Move left / right", &mut state.config.overlay.offset_x) {
            state.mark_config_dirty();
        }
        if offset_row(ui, tokens, "Move up / down", &mut state.config.overlay.offset_y) {
            state.mark_config_dirty();
        }
    });
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;

    two_column_row(
        ui,
        state,
        14.0,
        |ui, state, col_w| {
            card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 32.0).max(160.0);
                ui.set_width(inner_w);
                ui.set_min_height(190.0);
                ui.spacing_mut().item_spacing.y = 12.0;

                ui.label(
                    egui::RichText::new("App")
                        .font(font_semibold(14.0))
                        .color(tokens.fg),
                );

                if toggle_row(
                    ui,
                    &tokens,
                    if cfg!(target_os = "windows") {
                        "Launch at Windows startup"
                    } else {
                        "Launch at login"
                    },
                    if cfg!(target_os = "windows") {
                        "Voise starts when you sign in to Windows."
                    } else {
                        "Voise starts when you log in to your desktop."
                    },
                    &mut state.config.launch_at_startup,
                ) {
                    state.send_action(UiOutboundAction::SetLaunchAtStartup(
                        state.config.launch_at_startup,
                    ));
                    state.mark_config_dirty();
                }

                subtle_divider(ui, &tokens, inner_w);

                if toggle_row(
                    ui,
                    &tokens,
                    "Start minimized to tray",
                    "Opens straight to the tray, with audio already running.",
                    &mut state.config.start_minimized,
                ) {
                    state.mark_config_dirty();
                }

                subtle_divider(ui, &tokens, inner_w);

                if toggle_row(
                    ui,
                    &tokens,
                    "Close to tray",
                    "The close button hides the window. Quit from the tray icon.",
                    &mut state.config.close_to_tray,
                ) {
                    state.mark_config_dirty();
                }
            });
        },
        |ui, state, col_w| {
            card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 32.0).max(160.0);
                ui.set_width(inner_w);
                ui.set_min_height(190.0);
                ui.spacing_mut().item_spacing.y = 12.0;

                ui.label(
                    egui::RichText::new("Devices & cues")
                        .font(font_semibold(14.0))
                        .color(tokens.fg),
                );

                if toggle_row(
                    ui,
                    &tokens,
                    "Mute sound cues",
                    "Speaks 'microphone muted' / 'microphone activated' in your headphones. Uses TeamSpeak 3's voice if installed, otherwise short tones.",
                    &mut state.config.mute_sound_cues,
                ) {
                    state.send_engine(EngineCommand::SetMuteSoundCues(
                        state.config.mute_sound_cues,
                    ));
                    state.mark_config_dirty();
                }

                subtle_divider(ui, &tokens, inner_w);

                if toggle_row(
                    ui,
                    &tokens,
                    "Push to talk works while muted",
                    "Holding the push-to-talk key lets your voice through even when muted. Let go and you are muted again, with no mute cue.",
                    &mut state.config.ptt_overrides_mute,
                ) {
                    state.send_engine(EngineCommand::SetPttOverridesMute(
                        state.config.ptt_overrides_mute,
                    ));
                    state.mark_config_dirty();
                }

                if cfg!(target_os = "windows") {
                    subtle_divider(ui, &tokens, inner_w);

                    if toggle_row(
                        ui,
                        &tokens,
                        "Keep real speakers as default output",
                        "Stops Windows from switching your sound to VB-Cable when a device is unplugged.",
                        &mut state.config.guard_default_output,
                    ) {
                        state.send_engine(EngineCommand::SetGuardDefaultOutput(
                            state.config.guard_default_output,
                        ));
                        state.mark_config_dirty();
                    }
                }
            });
        },
    );

    let inner_w = (ui.available_width() - 34.0).max(160.0);
    if cfg!(target_os = "windows") {
        card_frame(&tokens).show(ui, |ui| {
            ui.set_width(inner_w);
            ui.spacing_mut().item_spacing.y = 12.0;
            overlay_card(ui, state, &tokens, inner_w);
        });
    }

    card_frame(&tokens).show(ui, |ui| {
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing.y = 12.0;

        ui.label(
            egui::RichText::new("Diagnostics")
                .font(font_semibold(14.0))
                .color(tokens.fg),
        );
        diagnostic_section(ui, state, &tokens, inner_w);
    });
}
