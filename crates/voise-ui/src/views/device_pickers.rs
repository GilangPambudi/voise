use crate::state::UiState;
use crate::widgets::meter::segmented_meter;
use egui::{Align, ComboBox, Layout, Ui, vec2};
use voise_core::{DeviceInventory, EngineCommand};

pub fn microphone_picker(ui: &mut Ui, state: &mut UiState, width: f32) {
    let selected_label = state
        .config
        .input_device_id
        .as_deref()
        .and_then(|id| state.inventory.find_capture(id))
        .map(|d| d.name.clone())
        .unwrap_or_else(|| {
            state
                .inventory
                .default_physical_capture()
                .map(|d| format!("Auto ({})", d.name))
                .unwrap_or_else(|| "Auto (Default mic)".to_owned())
        });

    let mut next_input = state.config.input_device_id.clone();
    let mut input_changed = false;

    ComboBox::from_id_salt("mic_device_combo")
        .width(width)
        .selected_text(selected_label)
        .show_ui(ui, |ui| {
            let auto_label = state
                .inventory
                .default_physical_capture()
                .map(|d| format!("Auto ({})", d.name))
                .unwrap_or_else(|| "Auto (Default mic)".to_owned());
            if ui
                .selectable_value(&mut next_input, None, auto_label)
                .clicked()
            {
                input_changed = true;
            }
            for dev in state
                .inventory
                .capture
                .iter()
                .filter(|d| !DeviceInventory::is_virtual_loopback_capture_name(&d.name))
            {
                if ui
                    .selectable_value(&mut next_input, Some(dev.id.clone()), dev.name.as_str())
                    .clicked()
                {
                    input_changed = true;
                }
            }
        });

    if input_changed && next_input != state.config.input_device_id {
        state.config.input_device_id = next_input.clone();
        state.send_engine(EngineCommand::SetInputDevice(next_input));
        state.mark_config_dirty();
    }
}

pub fn headphones_picker(ui: &mut Ui, state: &mut UiState, width: f32) {
    let selected_label = state
        .config
        .monitor_device_id
        .as_deref()
        .and_then(|id| state.inventory.find_render(id))
        .map(|d| d.name.clone())
        .unwrap_or_else(|| {
            state
                .inventory
                .default_monitor_render()
                .map(|d| format!("Auto ({})", d.name))
                .unwrap_or_else(|| "Auto (No output device)".to_owned())
        });

    let mut next_monitor = state.config.monitor_device_id.clone();
    let mut monitor_changed = false;

    ComboBox::from_id_salt("monitor_device_combo")
        .width(width)
        .selected_text(selected_label)
        .show_ui(ui, |ui| {
            let auto_label = state
                .inventory
                .default_monitor_render()
                .map(|d| format!("Auto ({})", d.name))
                .unwrap_or_else(|| "Auto (No output device)".to_owned());
            if ui
                .selectable_value(&mut next_monitor, None, auto_label)
                .clicked()
            {
                monitor_changed = true;
            }
            for dev in state
                .inventory
                .render
                .iter()
                .filter(|d| !DeviceInventory::is_virtual_cable_render_name(&d.name))
            {
                if ui
                    .selectable_value(&mut next_monitor, Some(dev.id.clone()), dev.name.as_str())
                    .clicked()
                {
                    monitor_changed = true;
                }
            }
        });

    if monitor_changed && next_monitor != state.config.monitor_device_id {
        state.config.monitor_device_id = next_monitor.clone();
        state.send_engine(EngineCommand::SetMonitorOutputDevice(next_monitor));
        state.mark_config_dirty();
    }
}

pub fn input_meter(ui: &mut Ui, state: &mut UiState, width: f32) {
    let tokens = state.tokens;
    let now = std::time::Instant::now();
    let dt_secs = (now - state.meter_last_frame).as_secs_f32().clamp(0.0, 0.25);
    state.meter_last_frame = now;

    let snap = state.telemetry.snapshot();
    let level = snap.input_peak.max(snap.input_rms);
    let shown_muted = state.shown_muted();

    ui.allocate_ui_with_layout(
        vec2(width, 18.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            segmented_meter(
                ui,
                &tokens,
                level,
                &mut state.meter_peak_hold,
                dt_secs,
                shown_muted,
            );
        },
    );
}
