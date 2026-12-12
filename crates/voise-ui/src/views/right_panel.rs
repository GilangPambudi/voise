use crate::icons::{draw_keyboard, draw_reset};
use crate::state::UiState;
use crate::theme::{ThemeTokens, font_bold, font_medium, font_regular, font_semibold};
use crate::views::shortcuts_tab::poll_in_window_key_fallback;
use crate::widgets::cards::segmented_control;
use crate::widgets::slider::{slider_only, value_chip};
use crate::widgets::toggle::pill_switch;
use egui::{
    Align, CornerRadius, CursorIcon, Frame, Layout, Margin, Panel, Rect, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use voise_core::{EngineCommand, PresetId, VoiceId, VoiceParams};

fn eq_slider_row(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(font_semibold(13.0))
                .color(tokens.fg),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let text = format!("{:.0}", *value);
            value_chip(ui, tokens, &text, 44.0, 24.0);
        });
    });
    ui.add_space(6.0);
    if slider_only(ui, tokens, value, range).changed() {
        *value = value.round();
        changed = true;
    }
    changed
}

pub const PANEL_WIDTH: f32 = 276.0;
pub const PANEL_MARGIN_LEFT: i8 = 6;
pub const PANEL_MARGIN_RIGHT: i8 = 12;
pub const CARD_WIDTH: f32 = PANEL_WIDTH - PANEL_MARGIN_LEFT as f32 - PANEL_MARGIN_RIGHT as f32;

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    Panel::right("voise_right_panel")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(PANEL_WIDTH)
        .frame(
            Frame::new()
                .fill(tokens.sidebar)
                .inner_margin(Margin {
                    left: PANEL_MARGIN_LEFT,
                    right: PANEL_MARGIN_RIGHT,
                    top: 2,
                    bottom: 12,
                }),
        )
        .show(ui, |ui| {
            let avail_w = ui.available_width();
            let avail_h = ui.available_height();

            Frame::new()
                .fill(tokens.surface)
                .stroke(Stroke::new(1.0, tokens.border))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::symmetric(16, 20))
                .show(ui, |ui| {
                    ui.set_width((avail_w - 34.0).max(180.0));
                    ui.set_min_height((avail_h - 42.0).max(200.0));

                    if state.config.active_voice.is_clean() {
                        clean_inspector(ui, state);
                    } else {
                        voice_inspector(ui, state);
                    }
                });
        });
}

fn param_row(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(font_semibold(13.0))
                .color(tokens.fg),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let text = format!("{:.0}{suffix}", *value);
            value_chip(ui, tokens, &text, 60.0, 24.0);
        });
    });
    ui.add_space(6.0);
    if slider_only(ui, tokens, value, range).changed() {
        *value = value.round();
        changed = true;
    }
    ui.add_space(16.0);
    changed
}

fn toggle_row(ui: &mut Ui, tokens: &ThemeTokens, label: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(font_medium(13.0))
                .color(tokens.fg),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if pill_switch(ui, tokens, value).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(16.0);
    changed
}

fn voice_controls(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    voice: VoiceId,
    p: &mut VoiceParams,
) -> bool {
    let mut c = false;
    match voice {
        VoiceId::Clean => {}
        VoiceId::Deep => {
            c |= param_row(ui, tokens, "Voice volume", &mut p.deep.volume, 0.0..=150.0, "");
            c |= param_row(ui, tokens, "Pitch", &mut p.deep.pitch_st, -12.0..=0.0, " st");
            c |= param_row(ui, tokens, "Formant", &mut p.deep.formant, -50.0..=0.0, "");
        }
        VoiceId::Chipmunk => {
            c |= param_row(ui, tokens, "Voice volume", &mut p.chipmunk.volume, 0.0..=150.0, "");
            c |= param_row(ui, tokens, "Pitch", &mut p.chipmunk.pitch_st, 0.0..=12.0, " st");
            c |= param_row(ui, tokens, "Formant", &mut p.chipmunk.formant, 0.0..=50.0, "");
        }
        VoiceId::Robot => {
            c |= param_row(ui, tokens, "Voice volume", &mut p.robot.volume, 0.0..=150.0, "");
            c |= param_row(ui, tokens, "Pitch", &mut p.robot.pitch_st, -12.0..=12.0, " st");
            c |= param_row(ui, tokens, "Metal", &mut p.robot.metal, 0.0..=100.0, "");
        }
        VoiceId::Alien => {
            c |= param_row(ui, tokens, "Voice volume", &mut p.alien.volume, 0.0..=150.0, "");
            c |= param_row(ui, tokens, "Pitch", &mut p.alien.pitch_st, -12.0..=12.0, " st");
            c |= param_row(ui, tokens, "Wobble speed", &mut p.alien.wobble_hz, 1.0..=20.0, " Hz");
        }
        VoiceId::Radio => {
            c |= param_row(ui, tokens, "Voice volume", &mut p.radio.volume, 0.0..=150.0, "");
            c |= param_row(ui, tokens, "Pitch", &mut p.radio.pitch_st, -12.0..=12.0, " st");
            c |= toggle_row(ui, tokens, "Static noise", &mut p.radio.static_noise);
            c |= toggle_row(ui, tokens, "Beep when you stop talking", &mut p.radio.end_beep);
        }
        VoiceId::Telephone => {
            c |= param_row(ui, tokens, "Voice volume", &mut p.telephone.volume, 0.0..=150.0, "");
            c |= param_row(
                ui,
                tokens,
                "Line quality",
                &mut p.telephone.line_quality,
                0.0..=100.0,
                "",
            );
        }
        VoiceId::Cave => {
            c |= param_row(ui, tokens, "Voice volume", &mut p.cave.volume, 0.0..=150.0, "");
            c |= param_row(ui, tokens, "Room size", &mut p.cave.room_size, 0.0..=100.0, "");
            c |= param_row(ui, tokens, "Wet", &mut p.cave.wet, 0.0..=100.0, "");
        }
        VoiceId::Echo => {
            c |= param_row(ui, tokens, "Voice volume", &mut p.echo.volume, 0.0..=150.0, "");
            c |= param_row(ui, tokens, "Delay", &mut p.echo.delay_ms, 50.0..=800.0, " ms");
            c |= param_row(ui, tokens, "Repeats", &mut p.echo.repeats, 0.0..=90.0, "%");
        }
    }
    c
}

fn voice_action_row(ui: &mut Ui, state: &mut UiState, voice: VoiceId) {
    let tokens = state.tokens;
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let reset_rect = Rect::from_min_size(pos2(row.right() - 34.0, row.top()), vec2(34.0, 34.0));
    let chip_rect = Rect::from_min_max(row.min, pos2(reset_rect.left() - 8.0, row.bottom()));

    let bound = state
        .config
        .shortcuts
        .voice_bindings
        .get(&voice)
        .map(|c| c.display_string());
    let recording = state.recording_voice == Some(voice);

    let clear_rect = Rect::from_center_size(
        pos2(chip_rect.right() - 17.0, chip_rect.center().y),
        vec2(22.0, 22.0),
    );
    let has_clear = bound.is_some() && !recording;
    let clear_resp = has_clear.then(|| {
        ui.interact(
            clear_rect,
            ui.scope_id().with(("voice_shortcut_clear", voice)),
            Sense::click(),
        )
    });
    let chip_resp = ui.interact(
        chip_rect,
        ui.scope_id().with(("voice_shortcut_chip", voice)),
        Sense::click(),
    );
    let reset_resp = ui.interact(
        reset_rect,
        ui.scope_id().with(("voice_reset", voice)),
        Sense::click(),
    );

    let clear_hovered = clear_resp.as_ref().is_some_and(|r| r.hovered());
    let clear_clicked = clear_resp.as_ref().is_some_and(|r| r.clicked());

    if chip_resp.hovered() || reset_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    if clear_clicked {
        state.config.shortcuts.clear_voice_binding(voice);
        state.shortcut_conflict_notice = None;
        state.mark_config_dirty();
    } else if chip_resp.clicked() {
        if recording {
            state.set_recording_voice(None);
        } else {
            state.set_recording_voice(Some(voice));
        }
    }
    if reset_resp.clicked() {
        state.config.voices.reset(voice);
        state.send_engine(EngineCommand::SetVoiceParams(state.config.voices));
        state.mark_config_dirty();
    }

    let painter = ui.painter();
    let chip_fill = if recording {
        tokens.accent_soft
    } else if chip_resp.hovered() {
        tokens.surface_hover
    } else {
        tokens.surface_2
    };
    painter.rect_filled(chip_rect, CornerRadius::same(17), chip_fill);
    if recording {
        painter.rect_stroke(
            chip_rect,
            CornerRadius::same(17),
            Stroke::new(1.0, tokens.accent),
            StrokeKind::Inside,
        );
    }
    let text = if recording {
        "Press keys... (Esc)".to_owned()
    } else if let Some(key) = &bound {
        format!("Shortcut: {key}")
    } else {
        "Add shortcut".to_owned()
    };
    let galley = painter.layout_no_wrap(text, font_medium(13.0), tokens.fg);
    let icon_w = 14.0;
    let gap = 6.0;
    let content_w = icon_w + gap + galley.size().x;
    let avail_w = chip_rect.width() - if has_clear { 26.0 } else { 0.0 };
    let start_x = chip_rect.left() + ((avail_w - content_w) * 0.5).max(10.0);
    draw_keyboard(
        painter,
        Rect::from_center_size(pos2(start_x + icon_w * 0.5, chip_rect.center().y), vec2(icon_w, icon_w)),
        tokens.fg,
        1.8,
    );
    painter.galley(
        pos2(start_x + icon_w + gap, chip_rect.center().y - galley.size().y * 0.5),
        galley,
        tokens.fg,
    );
    if has_clear {
        let color = if clear_hovered { tokens.fg } else { tokens.muted };
        let c = clear_rect.center();
        let stroke = Stroke::new(1.5, color);
        painter.line_segment([c + vec2(-3.5, -3.5), c + vec2(3.5, 3.5)], stroke);
        painter.line_segment([c + vec2(-3.5, 3.5), c + vec2(3.5, -3.5)], stroke);
    }

    let reset_fill = if reset_resp.hovered() {
        tokens.surface_hover
    } else {
        tokens.surface_2
    };
    painter.circle_filled(reset_rect.center(), 17.0, reset_fill);
    draw_reset(
        painter,
        Rect::from_center_size(reset_rect.center(), vec2(15.0, 15.0)),
        tokens.fg,
        1.8,
    );
    reset_resp.on_hover_text("Reset to default");
}

fn voice_inspector(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    let voice = state.config.active_voice;
    if state.recording_voice.is_some() {
        poll_in_window_key_fallback(ui, state);
    }

    ui.label(
        egui::RichText::new(voice.display_name())
            .font(font_bold(16.0))
            .color(tokens.fg),
    );
    ui.add_space(3.0);
    ui.label(
        egui::RichText::new(voice.description())
            .font(font_regular(13.0))
            .color(tokens.muted),
    );
    ui.add_space(16.0);

    voice_action_row(ui, state, voice);
    ui.add_space(20.0);

    let mut params = state.config.voices;
    if voice_controls(ui, &tokens, voice, &mut params) {
        state.config.voices = params;
        state.send_engine(EngineCommand::SetVoiceParams(params));
        state.mark_config_dirty();
    }
}

fn clean_inspector(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    {
        {
                    let preset_title = state.config.active_preset.display_name();
                    let preset_desc = match state.config.active_preset {
                        PresetId::CleanMic => "Vocal EQ with a soft limiter.",
                        PresetId::Flat => "No EQ. Only noise removal runs.",
                    };

                    ui.label(
                        egui::RichText::new(preset_title)
                            .font(font_bold(16.0))
                            .color(tokens.fg),
                    );
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(preset_desc)
                            .font(font_regular(13.0))
                            .color(tokens.muted),
                    );
                    ui.add_space(16.0);

                    if segmented_control(
                        ui,
                        &tokens,
                        &mut state.config.active_preset,
                        &[
                            (PresetId::CleanMic, "Clean mic"),
                            (PresetId::Flat, "Flat"),
                        ],
                        true,
                    ) {
                        let eq = state.config.active_eq();
                        state.send_engine(EngineCommand::SetPreset(state.config.active_preset));
                        state.send_engine(EngineCommand::SetEq(eq));
                        state.mark_config_dirty();
                    }

                    ui.add_space(20.0);

                    let mut eq = state.config.active_eq();
                    let mut eq_changed = false;

                    if eq_slider_row(ui, &tokens, "Volume", &mut eq.voice_volume, 0.0..=150.0) {
                        eq_changed = true;
                    }
                    ui.add_space(16.0);

                    if eq_slider_row(ui, &tokens, "Bass", &mut eq.bass, 0.0..=100.0) {
                        eq_changed = true;
                    }
                    ui.add_space(16.0);

                    if eq_slider_row(ui, &tokens, "Mid", &mut eq.mid, 0.0..=100.0) {
                        eq_changed = true;
                    }
                    ui.add_space(16.0);

                    if eq_slider_row(ui, &tokens, "Treble", &mut eq.treble, 0.0..=100.0) {
                        eq_changed = true;
                    }

                    if eq_changed {
                        *state.config.active_eq_mut() = eq;
                        state.send_engine(EngineCommand::SetEq(eq));
                        state.mark_config_dirty();
                    }
        }
    }
}
