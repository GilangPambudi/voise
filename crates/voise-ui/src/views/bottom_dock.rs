use crate::anim::eased_value;
use crate::icons::{
    draw_headphones, draw_mic_off, draw_plus, draw_power, draw_stop, draw_voice_icon,
};
use crate::state::{AppTab, UiState};
use crate::theme::font_medium;
use crate::views::soundboard::spawn_sound_picker;
use crate::views::voices::select_voice;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use voise_core::EngineCommand;

pub const DOCK_HEIGHT: f32 = 118.0;

const MAIN_PILL_W: f32 = 168.0;
const PILL_H: f32 = 58.0;
const PILL_GAP: f32 = 12.0;
const SB_PAD: f32 = 14.0;
const SB_BUTTON_GAP: f32 = 10.0;
const SB_ADD_SIZE: f32 = 36.0;
const SB_STOP_SIZE: f32 = 36.0;
const SB_PILL_W: f32 = SB_PAD * 2.0 + SB_ADD_SIZE + SB_BUTTON_GAP + SB_STOP_SIZE;
const SB_SLIDE_SECS: f32 = 0.4;
const SB_HIDDEN_SCALE: f32 = 0.92;
const SB_INTERACTIVE_FROM: f32 = 0.6;

pub fn show_inline(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    let full_w = ui.available_width();
    let (dock_rect, _) = ui.allocate_exact_size(vec2(full_w, DOCK_HEIGHT), Sense::hover());

    let on_soundboard = state.active_tab == AppTab::Soundboard;
    let slide = eased_value(
        ui.ctx(),
        ui.scope_id().with("dock_soundboard_slide"),
        if on_soundboard { 1.0 } else { 0.0 },
        SB_SLIDE_SECS,
    );

    let pill_w = MAIN_PILL_W;
    let pill_h = PILL_H;
    let dock_center_x = dock_rect.center().x;
    let pair_w = MAIN_PILL_W + PILL_GAP + SB_PILL_W;
    let pill_center_x = dock_center_x - (pair_w - MAIN_PILL_W) * 0.5 * slide;
    let pill_top = dock_rect.top() + 14.0;
    let pill_rect = Rect::from_min_size(
        pos2(pill_center_x - pill_w * 0.5, pill_top),
        vec2(pill_w, pill_h),
    );

    let sb_scale = SB_HIDDEN_SCALE + (1.0 - SB_HIDDEN_SCALE) * slide;
    let sb_center = pos2(
        dock_center_x + (pair_w - SB_PILL_W) * 0.5 * slide,
        pill_rect.center().y,
    );
    let sb_rect = Rect::from_center_size(sb_center, vec2(SB_PILL_W, pill_h) * sb_scale);
    let add_rect = Rect::from_center_size(
        pos2(
            sb_center.x + (SB_PAD - SB_PILL_W * 0.5 + SB_ADD_SIZE * 0.5) * sb_scale,
            sb_center.y,
        ),
        vec2(SB_ADD_SIZE, SB_ADD_SIZE) * sb_scale,
    );
    let stop_rect = Rect::from_center_size(
        pos2(
            sb_center.x + (SB_PILL_W * 0.5 - SB_PAD - SB_STOP_SIZE * 0.5) * sb_scale,
            sb_center.y,
        ),
        vec2(SB_STOP_SIZE, SB_STOP_SIZE) * sb_scale,
    );
    let sb_interactive = on_soundboard && slide >= SB_INTERACTIVE_FROM;
    let sb_visible = slide > 0.002;
    let picker_busy = state.soundboard.picker_busy;
    let mut add_hovered = false;
    let mut stop_hovered = false;
    if sb_interactive {
        let add_resp = ui.interact(add_rect, ui.scope_id().with("dock_add_sound"), Sense::click());
        if add_resp.hovered() && !picker_busy {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if add_resp.clicked() && !picker_busy {
            let ctx = ui.ctx().clone();
            spawn_sound_picker(state, &ctx);
        }
        add_hovered = add_resp.hovered() && !picker_busy;
        add_resp.on_hover_text("Add sound");

        let stop_resp = ui.interact(stop_rect, ui.scope_id().with("dock_stop_sounds"), Sense::click());
        if stop_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if stop_resp.clicked() {
            state.send_engine(EngineCommand::StopAllSounds);
        }
        stop_hovered = stop_resp.hovered();
        stop_resp.on_hover_text("Stop all sounds");
    }

    let pwr_rect = Rect::from_center_size(
        pos2(pill_rect.left() + 14.0 + 18.0, pill_rect.center().y),
        vec2(36.0, 36.0),
    );
    let mute_rect = Rect::from_center_size(
        pos2(pill_rect.center().x, pill_rect.center().y),
        vec2(44.0, 44.0),
    );
    let hear_rect = Rect::from_center_size(
        pos2(pill_rect.right() - 14.0 - 18.0, pill_rect.center().y),
        vec2(36.0, 36.0),
    );

    let pwr_resp = ui.interact(pwr_rect, ui.scope_id().with("dock_power"), Sense::click());
    if pwr_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if pwr_resp.clicked() {
        state.config.engine_power = !state.config.engine_power;
        state.send_engine(EngineCommand::SetEnginePower(state.config.engine_power));
        state.mark_config_dirty();
    }
    let pwr_hovered = pwr_resp.hovered();
    pwr_resp.on_hover_text("Turn processing on or off");

    let voice_resp = ui.interact(mute_rect, ui.scope_id().with("dock_voice"), Sense::click());
    if voice_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let swap_target = state.config.swap_voice_target();
    if voice_resp.clicked() {
        select_voice(state, swap_target);
    }
    let voice_hovered = voice_resp.hovered();
    let voice_alpha = ui.ctx().animate_bool_with_time(
        ui.scope_id().with("dock_voice_bubble"),
        voice_hovered,
        0.15,
    );

    let hear_resp = ui.interact(hear_rect, ui.scope_id().with("dock_hear"), Sense::click());
    if hear_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if hear_resp.clicked() {
        state.hear_myself = !state.hear_myself;
        state.send_engine(EngineCommand::SetHearMyself(state.hear_myself));
    }
    let hear_hovered = hear_resp.hovered();
    hear_resp.on_hover_text("Hear myself");

    if !ui.is_rect_visible(dock_rect) {
        return;
    }

    let painter = ui.painter();

    if sb_visible {
        let fade = slide.clamp(0.0, 1.0);
        let sb_radius = CornerRadius::same((29.0 * sb_scale).round() as u8);
        let mut sb_shadow = tokens.dock_shadow;
        sb_shadow.color = sb_shadow.color.gamma_multiply(fade);
        painter.add(sb_shadow.as_shape(sb_rect, sb_radius));
        painter.rect_filled(sb_rect, sb_radius, tokens.surface.gamma_multiply(fade));
        painter.rect_stroke(
            sb_rect,
            sb_radius,
            Stroke::new(1.0, tokens.border.gamma_multiply(fade)),
            StrokeKind::Inside,
        );

        let add_fill = if add_hovered {
            tokens.accent.gamma_multiply(0.88)
        } else if picker_busy {
            tokens.accent.gamma_multiply(0.45)
        } else {
            tokens.accent
        };
        painter.circle_filled(
            add_rect.center(),
            add_rect.width() * 0.5,
            add_fill.gamma_multiply(fade),
        );
        draw_plus(
            painter,
            Rect::from_center_size(add_rect.center(), vec2(20.0, 20.0) * sb_scale),
            tokens.accent_fg.gamma_multiply(fade),
            2.0,
        );

        let stop_fill = if stop_hovered {
            tokens.red.gamma_multiply(0.26)
        } else {
            tokens.red_soft
        };
        painter.circle_filled(
            stop_rect.center(),
            stop_rect.width() * 0.5,
            stop_fill.gamma_multiply(fade),
        );
        painter.circle_stroke(
            stop_rect.center(),
            stop_rect.width() * 0.5 - 0.5,
            Stroke::new(1.0, tokens.red.gamma_multiply(fade)),
        );
        draw_stop(
            painter,
            Rect::from_center_size(stop_rect.center(), vec2(20.0, 20.0) * sb_scale),
            tokens.red.gamma_multiply(fade),
            1.8,
        );
    }

    painter.add(
        tokens
            .dock_shadow
            .as_shape(pill_rect, CornerRadius::same(29)),
    );
    painter.rect_filled(pill_rect, CornerRadius::same(29), tokens.surface);
    painter.rect_stroke(
        pill_rect,
        CornerRadius::same(29),
        Stroke::new(1.0, tokens.border),
        StrokeKind::Inside,
    );

    let (pwr_bg, pwr_fg, pwr_border) = if state.config.engine_power {
        (tokens.fg, tokens.bg, tokens.fg)
    } else if pwr_hovered {
        (tokens.surface_hover, tokens.fg, tokens.border)
    } else {
        (tokens.surface_2, tokens.muted, tokens.border)
    };
    painter.circle_filled(pwr_rect.center(), 18.0, pwr_bg);
    painter.circle_stroke(pwr_rect.center(), 17.5, Stroke::new(1.0, pwr_border));
    draw_power(
        painter,
        Rect::from_center_size(pwr_rect.center(), vec2(16.0, 16.0)),
        pwr_fg,
        2.0,
    );

    let active_voice = state.config.active_voice;
    let (voice_bg, voice_fg) = if active_voice.is_clean() {
        (
            if voice_hovered {
                tokens.surface_hover
            } else {
                tokens.surface_2
            },
            tokens.fg,
        )
    } else {
        (
            if voice_hovered {
                tokens.accent.gamma_multiply(0.88)
            } else {
                tokens.accent
            },
            tokens.accent_fg,
        )
    };
    painter.circle_filled(mute_rect.center(), 22.0, voice_bg);
    draw_voice_icon(
        painter,
        active_voice,
        Rect::from_center_size(mute_rect.center(), vec2(20.0, 20.0)),
        voice_fg,
        2.0,
    );
    let talking_through_mute =
        state.muted && state.ptt_active && state.config.ptt_overrides_mute;
    let shown_muted = state.muted && !talking_through_mute;
    if shown_muted {
        let badge = pos2(mute_rect.right() - 6.0, mute_rect.top() + 6.0);
        painter.circle_filled(badge, 10.0, tokens.surface);
        painter.circle_filled(badge, 8.0, tokens.red);
        draw_mic_off(
            painter,
            Rect::from_center_size(badge, vec2(11.0, 11.0)),
            Color32::WHITE,
            1.6,
        );
    }

    let (hear_bg, hear_fg) = if state.hear_myself {
        (tokens.fg, tokens.bg)
    } else if hear_hovered {
        (tokens.surface_hover, tokens.fg)
    } else {
        (tokens.surface_2, tokens.muted)
    };
    painter.circle_filled(hear_rect.center(), 18.0, hear_bg);
    if !state.hear_myself {
        painter.circle_stroke(hear_rect.center(), 17.5, Stroke::new(1.0, tokens.border));
    }
    draw_headphones(
        painter,
        Rect::from_center_size(hear_rect.center(), vec2(16.0, 16.0)),
        hear_fg,
        1.9,
    );

    let is_active = state.config.engine_power && !shown_muted;
    let dot_color = if is_active {
        tokens.green
    } else {
        tokens.faint
    };
    let status_text = if !state.config.engine_power {
        "Off · Raw mic goes straight through".to_owned()
    } else if talking_through_mute {
        format!("Talking (push to talk) · {}", active_voice.display_name())
    } else if shown_muted {
        format!("Muted · {}", active_voice.display_name())
    } else {
        let denoiser = if state.config.noise_reduction_enabled {
            state.config.denoiser_engine.display_name()
        } else {
            "No noise reduction"
        };
        let mut text = format!("Live · {} · {denoiser}", active_voice.display_name());
        if state.hear_myself {
            text.push_str(" · Hearing myself");
        }
        if !state.connected_apps.is_empty() {
            text.push_str(" · Connected to ");
            text.push_str(&state.connected_apps.join(", "));
        }
        text
    };

    let galley = painter.layout_no_wrap(status_text.clone(), font_medium(13.0), tokens.muted);
    let total_status_w = 7.0 + 8.0 + galley.size().x;
    let status_y = pill_rect.bottom() + 20.0;
    let start_x = dock_center_x - total_status_w * 0.5;

    painter.circle_filled(pos2(start_x + 3.5, status_y), 3.5, dot_color);
    painter.text(
        pos2(start_x + 15.0, status_y),
        Align2::LEFT_CENTER,
        status_text,
        font_medium(13.0),
        tokens.muted,
    );

    if voice_alpha > 0.0 {
        let label = format!("Swap to {}", swap_target.display_name());
        let galley = painter.layout_no_wrap(label, font_medium(12.0), tokens.fg);
        let bubble_w = 4.0 + 24.0 + 8.0 + galley.size().x + 10.0;
        let bubble_h = 32.0;
        let lift = 4.0 * (1.0 - voice_alpha);
        let bubble = Rect::from_min_size(
            pos2(
                mute_rect.center().x - bubble_w * 0.5,
                mute_rect.top() - 14.0 - bubble_h + lift,
            ),
            vec2(bubble_w, bubble_h),
        );
        let radius = CornerRadius::same(16);
        let mut shadow = tokens.dock_shadow;
        shadow.color = shadow.color.gamma_multiply(voice_alpha);
        painter.add(shadow.as_shape(bubble, radius));
        painter.rect_filled(bubble, radius, tokens.surface.gamma_multiply(voice_alpha));
        painter.rect_stroke(
            bubble,
            radius,
            Stroke::new(1.0, tokens.border.gamma_multiply(voice_alpha)),
            StrokeKind::Inside,
        );
        let mini = pos2(bubble.left() + 4.0 + 12.0, bubble.center().y);
        painter.circle_filled(mini, 12.0, tokens.surface_2.gamma_multiply(voice_alpha));
        draw_voice_icon(
            painter,
            swap_target,
            Rect::from_center_size(mini, vec2(14.0, 14.0)),
            tokens.fg.gamma_multiply(voice_alpha),
            1.8,
        );
        painter.galley(
            pos2(
                bubble.left() + 4.0 + 24.0 + 8.0,
                bubble.center().y - galley.size().y * 0.5,
            ),
            galley,
            tokens.fg.gamma_multiply(voice_alpha),
        );
    }
}
