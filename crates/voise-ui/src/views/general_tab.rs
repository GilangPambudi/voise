use crate::state::{UiOutboundAction, UiState};
use crate::theme::{font_medium, font_regular, font_semibold};
use crate::widgets::cards::card_frame;
use crate::widgets::toggle::pill_switch;
use egui::{Align, ComboBox, Layout, Ui};
use voise_core::EngineCommand;

fn toggle_row(
    ui: &mut Ui,
    state_tokens: &crate::theme::ThemeTokens,
    label: &str,
    sublabel: &str,
    checked: &mut bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(label)
                    .font(font_medium(13.0))
                    .color(state_tokens.fg),
            );
            ui.label(
                egui::RichText::new(sublabel)
                    .font(font_regular(12.0))
                    .color(state_tokens.muted),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if pill_switch(ui, state_tokens, checked).changed() {
                changed = true;
            }
        });
    });
    changed
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;

    ui.columns(2, |cols| {
        cols[0].set_min_width(240.0);
        card_frame(&tokens).show(&mut cols[0], |ui| {
            ui.label(
                egui::RichText::new("App")
                    .font(font_semibold(14.0))
                    .color(tokens.fg),
            );
            ui.add_space(12.0);

            if toggle_row(
                ui,
                &tokens,
                "Launch at Windows startup",
                "Start Voise automatically when you sign in.",
                &mut state.config.launch_at_startup,
            ) {
                state.send_action(UiOutboundAction::SetLaunchAtStartup(
                    state.config.launch_at_startup,
                ));
                state.mark_config_dirty();
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(10.0);

            if toggle_row(
                ui,
                &tokens,
                "Start minimized to tray",
                "Keep the window hidden in the system tray at launch.",
                &mut state.config.start_minimized,
            ) {
                state.mark_config_dirty();
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(10.0);

            if toggle_row(
                ui,
                &tokens,
                "Close to tray",
                "Minimize to the system tray instead of quitting when closing.",
                &mut state.config.close_to_tray,
            ) {
                state.mark_config_dirty();
            }
        });

        cols[1].set_min_width(240.0);
        card_frame(&tokens).show(&mut cols[1], |ui| {
            ui.label(
                egui::RichText::new("Virtual mic")
                    .font(font_semibold(14.0))
                    .color(tokens.fg),
            );
            ui.add_space(10.0);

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
                        .map(|d| format!("Auto ({})", d.name))
                        .unwrap_or_else(|| "CABLE Input · auto".to_owned())
                });

            let mut next_sink = state.config.virtual_device_id.clone();
            let mut sink_changed = false;

            ComboBox::from_id_salt("virtual_sink_combo")
                .width(ui.available_width())
                .selected_text(selected_sink)
                .show_ui(ui, |ui| {
                    let auto_label = state
                        .inventory
                        .detect_virtual_sink()
                        .map(|d| format!("Auto ({})", d.name))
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

            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(
                    "Voise sends your processed microphone signal to the virtual cable input. CABLE Output is blocked as a microphone input to prevent feedback loops.",
                )
                .font(font_regular(12.5))
                .color(tokens.muted),
            );
        });
    });
}
