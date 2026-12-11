use crate::state::UiState;
use crate::theme::{font_medium, font_regular, font_semibold};
use crate::views::device_pickers::{headphones_picker, input_meter, microphone_picker};
use crate::widgets::cards::{
    card_frame, dimmed_group, flex_control_row, segmented_control, two_column_row,
};
use crate::widgets::slider::styled_slider;
use crate::widgets::toggle::pill_switch;
use egui::{Align, CornerRadius, Frame, Layout, Margin, Stroke, Ui, vec2};
use voise_core::{DenoiserEngine, EngineCommand, ModelLoadState, RouteStatus};

fn warning_banner(ui: &mut Ui, state: &UiState) {
    let tokens = state.tokens;
    let banner: Option<(&str, String, bool)> = match &state.route_status {
        RouteStatus::VirtualCableMissing => Some((
            "Virtual cable missing",
            "VB-Audio Virtual Cable was not detected. Install VB-Cable or pick a virtual sink in Settings.".to_owned(),
            false,
        )),
        RouteStatus::LoopbackBlocked => Some((
            "Loopback blocked",
            if cfg!(target_os = "linux") {
                "Voise Microphone cannot be used as your microphone input because it would create a feedback loop.".to_owned()
            } else {
                "CABLE Output cannot be used as your microphone input because it would create a feedback loop.".to_owned()
            },
            true,
        )),
        RouteStatus::DeviceError(err) => Some(("Audio device error", err.clone(), true)),
        _ => state
            .raw_fallback_notice
            .as_ref()
            .map(|msg| ("Windows FX bypass fallback", msg.clone(), false)),
    };

    if let Some((title, body, is_error)) = banner {
        let (fill, stroke, title_color) = if is_error {
            (tokens.red_soft, tokens.red, tokens.red)
        } else {
            (tokens.amber_soft, tokens.amber, tokens.amber)
        };
        let full_w = ui.available_width();
        Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, stroke))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width((full_w - 30.0).max(200.0));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_semibold(12.5))
                            .color(title_color),
                    );
                    ui.label(
                        egui::RichText::new(body)
                            .font(font_regular(12.5))
                            .color(tokens.fg),
                    );
                });
            });
    }
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    warning_banner(ui, state);

    let tokens = state.tokens;

    two_column_row(
        ui,
        state,
        14.0,
        |ui, state, col_w| {
            card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 32.0).max(160.0);
                ui.set_width(inner_w);
                ui.set_min_height(138.0);
                ui.spacing_mut().item_spacing.y = 12.0;

                ui.label(
                    egui::RichText::new("Microphone")
                        .font(font_semibold(14.0))
                        .color(tokens.fg),
                );

                microphone_picker(ui, state, inner_w);
                input_meter(ui, state, inner_w);

                let gain_text = format!("{:.0}", state.config.mixer.mic_input);
                if styled_slider(
                    ui,
                    &tokens,
                    &mut state.config.mixer.mic_input,
                    0.0..=150.0,
                    &gain_text,
                    48.0,
                    28.0,
                )
                .changed()
                {
                    state.config.mixer.mic_input = state.config.mixer.mic_input.round();
                    state.send_engine(EngineCommand::SetMixerGains(state.config.mixer));
                    state.mark_config_dirty();
                }
            });
        },
        |ui, state, col_w| {
            card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 32.0).max(160.0);
                ui.set_width(inner_w);
                ui.set_min_height(138.0);
                ui.spacing_mut().item_spacing.y = 12.0;

                ui.label(
                    egui::RichText::new("Headphones")
                        .font(font_semibold(14.0))
                        .color(tokens.fg),
                );

                headphones_picker(ui, state, inner_w);

                let sink_name = state
                    .inventory
                    .resolve_virtual_sink(
                        state.config.virtual_device_id.as_deref(),
                        state.config.virtual_sink_explicit,
                    )
                    .map(|d| d.name.as_str())
                    .unwrap_or("CABLE Input");

                ui.allocate_ui_with_layout(
                    vec2(inner_w, 18.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "Your voice goes out through {sink_name}."
                                ))
                                .font(font_regular(12.5))
                                .color(tokens.muted),
                            )
                            .truncate(),
                        );
                    },
                );

                let mon_text = format!("{:.0}", state.config.mixer.master_monitor);
                if styled_slider(
                    ui,
                    &tokens,
                    &mut state.config.mixer.master_monitor,
                    0.0..=100.0,
                    &mon_text,
                    48.0,
                    28.0,
                )
                .changed()
                {
                    state.config.mixer.master_monitor = state.config.mixer.master_monitor.round();
                    state.send_engine(EngineCommand::SetMixerGains(state.config.mixer));
                    state.mark_config_dirty();
                }
            });
        },
    );

    two_column_row(
        ui,
        state,
        14.0,
        |ui, state, col_w| {
            card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 32.0).max(160.0);
                ui.set_width(inner_w);
                ui.set_min_height(152.0);
                ui.spacing_mut().item_spacing.y = 12.0;

                flex_control_row(
                    ui,
                    38.0,
                    22.0,
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new("Noise reduction")
                                    .font(font_semibold(14.0))
                                    .color(tokens.fg),
                            )
                            .truncate(),
                        );
                    },
                    |ui| {
                        if pill_switch(ui, &tokens, &mut state.config.noise_reduction_enabled)
                            .changed()
                        {
                            state.send_engine(EngineCommand::SetNoiseReductionEnabled(
                                state.config.noise_reduction_enabled,
                            ));
                            state.mark_config_dirty();
                        }
                    },
                );

                ui.label(
                    egui::RichText::new(
                        "Removes fan, keyboard and room noise while you talk.",
                    )
                    .font(font_regular(13.0))
                    .color(tokens.muted),
                );

                dimmed_group(ui, state.config.noise_reduction_enabled, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    if segmented_control(
                        ui,
                        &tokens,
                        &mut state.config.denoiser_engine,
                        &[
                            (DenoiserEngine::Rnnoise, "RNNoise"),
                            (DenoiserEngine::DeepFilterNet3, "DeepFilterNet3"),
                        ],
                        true,
                    ) {
                        state.send_engine(EngineCommand::SetDenoiserEngine(
                            state.config.denoiser_engine,
                        ));
                        state.mark_config_dirty();
                    }

                    let engine_desc = match state.config.denoiser_engine {
                        DenoiserEngine::Rnnoise => "Light on CPU, good for most rooms.",
                        DenoiserEngine::DeepFilterNet3 => "Cleaner voice, uses more CPU.",
                    };
                    ui.label(
                        egui::RichText::new(engine_desc)
                            .font(font_regular(12.5))
                            .color(tokens.muted),
                    );

                    if state.config.denoiser_engine == DenoiserEngine::DeepFilterNet3 {
                        match &state.df_load_state {
                            ModelLoadState::Loading => {
                                ui.label(
                                    egui::RichText::new("Loading DeepFilterNet3 model...")
                                        .font(font_medium(12.0))
                                        .color(tokens.accent),
                                );
                            }
                            ModelLoadState::Failed(err) => {
                                ui.label(
                                    egui::RichText::new(format!("Model load failed: {err}"))
                                        .font(font_medium(12.0))
                                        .color(tokens.red),
                                );
                            }
                            _ => {}
                        }
                    }
                });
            });
        },
        |ui, state, col_w| {
            card_frame(&tokens).show(ui, |ui| {
                let inner_w = (col_w - 32.0).max(160.0);
                ui.set_width(inner_w);
                ui.set_min_height(152.0);
                ui.spacing_mut().item_spacing.y = 12.0;

                flex_control_row(
                    ui,
                    38.0,
                    22.0,
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new("Noise gate")
                                    .font(font_semibold(14.0))
                                    .color(tokens.fg),
                            )
                            .truncate(),
                        );
                    },
                    |ui| {
                        if pill_switch(ui, &tokens, &mut state.config.noise_gate.enabled).changed()
                        {
                            state.send_engine(EngineCommand::SetNoiseGate {
                                enabled: state.config.noise_gate.enabled,
                                threshold_db: state.config.noise_gate.threshold_db,
                            });
                            state.mark_config_dirty();
                        }
                    },
                );

                ui.label(
                    egui::RichText::new(
                        "Silences your mic below this level when you stop talking.",
                    )
                    .font(font_regular(13.0))
                    .color(tokens.muted),
                );

                dimmed_group(ui, state.config.noise_gate.enabled, |ui| {
                    let gate_text = format!("{:.0} dB", state.config.noise_gate.threshold_db);
                    if styled_slider(
                        ui,
                        &tokens,
                        &mut state.config.noise_gate.threshold_db,
                        voise_core::NoiseGateParams::MIN_DB..=voise_core::NoiseGateParams::MAX_DB,
                        &gate_text,
                        58.0,
                        28.0,
                    )
                    .changed()
                    {
                        state.config.noise_gate.threshold_db =
                            state.config.noise_gate.threshold_db.round();
                        state.send_engine(EngineCommand::SetNoiseGate {
                            enabled: state.config.noise_gate.enabled,
                            threshold_db: state.config.noise_gate.threshold_db,
                        });
                        state.mark_config_dirty();
                    }
                });

                if cfg!(target_os = "windows") {
                    flex_control_row(
                        ui,
                        38.0,
                        22.0,
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new("Bypass Windows audio effects")
                                        .font(font_regular(13.0))
                                        .color(tokens.muted),
                                )
                                .truncate(),
                            );
                        },
                        |ui| {
                            if pill_switch(ui, &tokens, &mut state.config.bypass_windows_fx)
                                .changed()
                            {
                                state.send_engine(EngineCommand::SetBypassWindowsFx(
                                    state.config.bypass_windows_fx,
                                ));
                                state.mark_config_dirty();
                            }
                        },
                    );
                }
            });
        },
    );
}
