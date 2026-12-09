use crate::state::{UiOutboundAction, UiState};
use crate::theme::{ThemeTokens, font_regular, font_semibold};
use crate::widgets::cards::{card_frame, ghost_button, two_column_row};
use crate::widgets::toggle::pill_switch;
use egui::{Align, ComboBox, Layout, Stroke, Ui, pos2};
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
                    "Launch at Windows startup",
                    "Voise starts when you sign in to Windows.",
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
                    .and_then(|id| state.inventory.find_render(id))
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
                    state.config.virtual_device_id = next_sink.clone();
                    state.send_engine(EngineCommand::SetVirtualOutputDevice(next_sink));
                    state.mark_config_dirty();
                }

                ui.label(
                    egui::RichText::new(
                        "Voise picks CABLE Input automatically. Change it if you renamed VB-Cable or use another virtual cable. CABLE Output can't be used as your microphone, because that loops your voice back into itself.",
                    )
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
                if ghost_button(ui, &tokens, "Record 10 s test") {
                    state.send_action(UiOutboundAction::StartDiagnosticCapture);
                }
                ui.label(
                    egui::RichText::new(
                        "Saves raw mic, Voise output and Voicemod output (if running) to the logs folder.",
                    )
                    .font(font_regular(12.5))
                    .color(tokens.muted),
                );
            });
        },
    );
}
