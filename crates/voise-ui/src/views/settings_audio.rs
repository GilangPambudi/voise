use crate::state::{UiOutboundAction, UiState};
use crate::theme::{ThemeTokens, font_medium, font_regular, font_semibold};
use crate::views::device_pickers::{headphones_picker, input_meter, microphone_picker};
use crate::widgets::cards::{card_frame, ghost_button, helper_text, two_column_row};
use crate::widgets::slider::styled_slider;
use egui::{Align, ComboBox, Layout, Ui, vec2};
use voise_core::{DeviceInventory, EngineCommand, VOISE_MICROPHONE_NAME};

const LABEL_W: f32 = 124.0;
const ROW_H: f32 = 28.0;
const CHIP_W: f32 = 48.0;

fn card_title(ui: &mut Ui, tokens: &ThemeTokens, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(font_semibold(14.0))
            .color(tokens.fg),
    );
}

fn slider_row(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.allocate_ui_with_layout(
            vec2(LABEL_W, ROW_H),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_width(LABEL_W);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(label)
                            .font(font_medium(13.0))
                            .color(tokens.muted),
                    )
                    .truncate(),
                );
            },
        );
        let text = format!("{:.0}{suffix}", *value);
        if styled_slider(ui, tokens, value, range, &text, CHIP_W, ROW_H).changed() {
            *value = value.round();
            changed = true;
        }
    });
    changed
}

fn commit_mixer(state: &mut UiState) {
    state.send_engine(EngineCommand::SetMixerGains(state.config.mixer));
    state.mark_config_dirty();
}

fn input_card(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens, col_w: f32) {
    card_frame(tokens).show(ui, |ui| {
        let inner_w = (col_w - 32.0).max(160.0);
        ui.set_width(inner_w);
        ui.set_min_height(138.0);
        ui.spacing_mut().item_spacing.y = 12.0;

        card_title(ui, tokens, "Input");
        microphone_picker(ui, state, inner_w);
        input_meter(ui, state, inner_w);
        if slider_row(
            ui,
            tokens,
            "Mic input",
            &mut state.config.mixer.mic_input,
            0.0..=150.0,
            "",
        ) {
            commit_mixer(state);
        }
    });
}

fn output_card(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens, col_w: f32) {
    card_frame(tokens).show(ui, |ui| {
        let inner_w = (col_w - 32.0).max(160.0);
        ui.set_width(inner_w);
        ui.set_min_height(138.0);
        ui.spacing_mut().item_spacing.y = 12.0;

        card_title(ui, tokens, "Output");
        headphones_picker(ui, state, inner_w);
        if slider_row(
            ui,
            tokens,
            "Headphones volume",
            &mut state.config.mixer.master_monitor,
            0.0..=100.0,
            "",
        ) {
            commit_mixer(state);
        }
    });
}

fn virtual_mic_card(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens, col_w: f32) {
    card_frame(tokens).show(ui, |ui| {
        let inner_w = (col_w - 32.0).max(160.0);
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing.y = 12.0;

        card_title(ui, tokens, "Virtual mic");

        ui.label(
            egui::RichText::new(if cfg!(target_os = "linux") {
                "Voise creates its own PipeWire source called Voise Microphone. Pick it as the input device in Discord, OBS or your browser. It can't be used as Voise's own microphone, because that loops your voice back into itself."
            } else {
                "Voise picks CABLE Input automatically. Change it if you renamed VB-Cable or use another virtual cable. CABLE Output can't be used as your microphone, because that loops your voice back into itself."
            })
            .font(font_regular(13.0))
            .color(tokens.muted),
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
                        .selectable_value(&mut next_sink, Some(dev.id.clone()), dev.name.as_str())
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

        if slider_row(
            ui,
            tokens,
            "Virtual mic volume",
            &mut state.config.mixer.master_virtual,
            0.0..=100.0,
            "",
        ) {
            commit_mixer(state);
        }

        let mic_endpoint = state.inventory.find_virtual_loopback_capture().map(|d| {
            (
                d.id.clone(),
                DeviceInventory::is_voise_microphone_name(&d.name),
            )
        });

        if let Some((endpoint_id, already_renamed)) = mic_endpoint {
            if already_renamed {
                helper_text(ui, tokens, &format!("Mic name: {VOISE_MICROPHONE_NAME}"));
            } else {
                if ghost_button(ui, tokens, "Rename to Voise Microphone") {
                    state.send_action(UiOutboundAction::RenameVirtualMic { endpoint_id });
                }
                helper_text(
                    ui,
                    tokens,
                    "Makes CABLE Output appear as Voise Microphone in Discord and other apps. Needs admin once.",
                );
            }
        }
    });
}

fn soundboard_volume_card(ui: &mut Ui, state: &mut UiState, tokens: &ThemeTokens, col_w: f32) {
    card_frame(tokens).show(ui, |ui| {
        let inner_w = (col_w - 32.0).max(160.0);
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing.y = 12.0;

        card_title(ui, tokens, "Soundboard volume");
        helper_text(
            ui,
            tokens,
            "How loud sounds play in your headphones and for the people you talk to.",
        );

        let mut changed = false;
        changed |= slider_row(
            ui,
            tokens,
            "Ears",
            &mut state.config.mixer.sfx_monitor,
            0.0..=100.0,
            "%",
        );
        changed |= slider_row(
            ui,
            tokens,
            "Mic",
            &mut state.config.mixer.sfx_virtual,
            0.0..=100.0,
            "%",
        );
        if changed {
            commit_mixer(state);
        }
    });
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;

    two_column_row(
        ui,
        state,
        14.0,
        |ui, state, col_w| input_card(ui, state, &tokens, col_w),
        |ui, state, col_w| output_card(ui, state, &tokens, col_w),
    );

    two_column_row(
        ui,
        state,
        14.0,
        |ui, state, col_w| virtual_mic_card(ui, state, &tokens, col_w),
        |ui, state, col_w| soundboard_volume_card(ui, state, &tokens, col_w),
    );
}
