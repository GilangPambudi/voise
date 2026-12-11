use crate::state::{DIAG_SECS, UiOutboundAction, UiState};
use crate::theme::{ThemeTokens, font_medium, font_regular, font_semibold};
use crate::widgets::cards::{card_frame, ghost_button, two_column_row};
use crate::widgets::slider::styled_slider;
use crate::widgets::toggle::pill_switch;
use egui::{
    Align, Align2, Color32, ComboBox, CornerRadius, Layout, Pos2, Rect, Stroke, Ui, pos2, vec2,
};
use std::time::Duration;
use voise_core::{DeviceInventory, EngineCommand, VOISE_MICROPHONE_NAME};

fn subtle_divider(ui: &mut Ui, tokens: &ThemeTokens, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            pos2(rect.left(), rect.center().y),
            pos2(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0, tokens.border_subtle),
    );
}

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

fn helper_text(ui: &mut Ui, tokens: &ThemeTokens, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(font_regular(12.5))
            .color(tokens.muted),
    );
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
                ui.set_min_height(220.0);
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

                subtle_divider(ui, &tokens, inner_w);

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
        |ui, state, col_w| {
            card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 32.0).max(160.0);
                ui.set_width(inner_w);
                ui.set_min_height(220.0);
                ui.spacing_mut().item_spacing.y = 12.0;

                ui.label(
                    egui::RichText::new("Virtual mic")
                        .font(font_semibold(14.0))
                        .color(tokens.fg),
                );

                let selected_sink = state
                    .config
                    .virtual_device_id
                    .as_deref()
                    .and_then(|id| {
                        state
                            .inventory
                            .resolve_virtual_sink(Some(id), state.config.virtual_sink_explicit)
                            .filter(|_| state.inventory.find_render(id).is_some())
                    })
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| {
                        state
                            .inventory
                            .detect_virtual_sink()
                            .map(|d| format!("{} · auto", d.name))
                            .unwrap_or_else(|| "CABLE Input · auto".to_owned())
                    });

                let mut next_sink = state.config.virtual_device_id.clone();
                let mut sink_changed = false;

                ComboBox::from_id_salt("virtual_sink_combo")
                    .width(inner_w)
                    .selected_text(selected_sink)
                    .show_ui(ui, |ui| {
                        let auto_label = state
                            .inventory
                            .detect_virtual_sink()
                            .map(|d| format!("{} · auto", d.name))
                            .unwrap_or_else(|| "CABLE Input · auto".to_owned());
                        if ui
                            .selectable_value(&mut next_sink, None, auto_label)
                            .clicked()
                        {
                            sink_changed = true;
                        }
                        for dev in &state.inventory.render {
                            if ui
                                .selectable_value(
                                    &mut next_sink,
                                    Some(dev.id.clone()),
                                    dev.name.as_str(),
                                )
                                .clicked()
                            {
                                sink_changed = true;
                            }
                        }
                    });

                if sink_changed && next_sink != state.config.virtual_device_id {
                    state.config.virtual_sink_explicit = next_sink.is_some();
                    state.config.virtual_device_id = next_sink.clone();
                    state.send_engine(EngineCommand::SetVirtualOutputDevice(next_sink));
                    state.mark_config_dirty();
                }

                ui.label(
                    egui::RichText::new(if cfg!(target_os = "linux") {
                        "Voise creates its own PipeWire source called Voise Microphone. Pick it as the input device in Discord, OBS or your browser. It can't be used as Voise's own microphone, because that loops your voice back into itself."
                    } else {
                        "Voise picks CABLE Input automatically. Change it if you renamed VB-Cable or use another virtual cable. CABLE Output can't be used as your microphone, because that loops your voice back into itself."
                    })
                    .font(font_regular(13.0))
                    .color(tokens.muted),
                );

                let mic_endpoint = state
                    .inventory
                    .find_virtual_loopback_capture()
                    .map(|d| (d.id.clone(), DeviceInventory::is_voise_microphone_name(&d.name)));

                if let Some((endpoint_id, already_renamed)) = mic_endpoint {
                    subtle_divider(ui, &tokens, inner_w);
                    if already_renamed {
                        ui.label(
                            egui::RichText::new(format!("Mic name: {VOISE_MICROPHONE_NAME}"))
                                .font(font_regular(13.0))
                                .color(tokens.muted),
                        );
                    } else {
                        if ghost_button(ui, &tokens, "Rename to Voise Microphone") {
                            state.send_action(UiOutboundAction::RenameVirtualMic { endpoint_id });
                        }
                        ui.label(
                            egui::RichText::new(
                                "Makes CABLE Output appear as Voise Microphone in Discord and other apps. Needs admin once.",
                            )
                            .font(font_regular(12.5))
                            .color(tokens.muted),
                        );
                    }
                }

                subtle_divider(ui, &tokens, inner_w);
                diagnostic_section(ui, state, &tokens, inner_w);
            });
        },
    );

    ui.add_space(14.0);
    soundboard_volume_card(ui, state, &tokens);
}

fn volume_row(ui: &mut Ui, tokens: &ThemeTokens, label: &str, value: &mut f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.add_sized(
            vec2(48.0, 28.0),
            egui::Label::new(
                egui::RichText::new(label)
                    .font(font_medium(13.0))
                    .color(tokens.muted),
            ),
        );
        let text = format!("{:.0}%", *value);
        if styled_slider(ui, tokens, value, 0.0..=100.0, &text, 48.0, 28.0).changed() {
            *value = value.round();
            changed = true;
        }
    });
    changed
}

fn soundboard_volume_card(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens) {
    let inner_w = (ui.available_width() - 34.0).max(160.0);
    card_frame(tokens).show(ui, |ui| {
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing.y = 12.0;

        ui.label(
            egui::RichText::new("Soundboard volume")
                .font(font_semibold(14.0))
                .color(tokens.fg),
        );
        helper_text(
            ui,
            tokens,
            "How loud sounds play in your headphones and for the people you talk to.",
        );

        let mut changed = false;
        changed |= volume_row(ui, tokens, "Ears", &mut state.config.mixer.sfx_monitor);
        changed |= volume_row(ui, tokens, "Mic", &mut state.config.mixer.sfx_virtual);
        if changed {
            state.send_engine(EngineCommand::SetMixerGains(state.config.mixer));
            state.mark_config_dirty();
        }
    });
}
