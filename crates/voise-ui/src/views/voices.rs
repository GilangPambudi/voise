use crate::icons::draw_voice_icon;
use crate::state::UiState;
use crate::theme::{font_medium, font_mono_medium};
use crate::views::shortcuts_tab::poll_in_window_key_fallback;
use egui::{
    Align2, CornerRadius, CursorIcon, Frame, Margin, Rect, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};
use voise_core::{EngineCommand, VoiceId};

const AVATAR: f32 = 76.0;
const MIN_COL_W: f32 = 112.0;
const COL_GAP: f32 = 12.0;
const ROW_GAP: f32 = 22.0;
const NAME_GAP: f32 = 10.0;
const NAME_H: f32 = 18.0;
const CELL_H: f32 = AVATAR + NAME_GAP + NAME_H;

pub fn select_voice(state: &mut UiState, voice: VoiceId) {
    state.send_engine(EngineCommand::SetVoice(voice));
    state.config.set_active_voice(voice);
    state.mark_config_dirty();
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    if state.recording_voice.is_some() {
        poll_in_window_key_fallback(ui, state);
    }
    let tokens = state.tokens;

    if let Some(notice) = state.shortcut_conflict_notice.clone() {
        let full_w = ui.available_width();
        Frame::new()
            .fill(tokens.amber_soft)
            .stroke(Stroke::new(1.0, tokens.amber))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width((full_w - 26.0).max(200.0));
                ui.label(
                    egui::RichText::new(notice)
                        .font(font_medium(12.5))
                        .color(tokens.fg),
                );
            });
    }

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(8.0);
            let avail_w = ui.available_width();
            let cols = (((avail_w + COL_GAP) / (MIN_COL_W + COL_GAP)).floor() as usize).max(1);
            let col_w = (avail_w - COL_GAP * (cols - 1) as f32) / cols as f32;
            let rows = VoiceId::ALL.len().div_ceil(cols);
            let total_h = rows as f32 * CELL_H + rows.saturating_sub(1) as f32 * ROW_GAP + 8.0;
            let (grid_rect, _) = ui.allocate_exact_size(vec2(avail_w, total_h), Sense::hover());

            for (index, &voice) in VoiceId::ALL.iter().enumerate() {
                let row = index / cols;
                let col = index % cols;
                let cell = Rect::from_min_size(
                    pos2(
                        grid_rect.left() + col as f32 * (col_w + COL_GAP),
                        grid_rect.top() + row as f32 * (CELL_H + ROW_GAP),
                    ),
                    vec2(col_w, CELL_H),
                );
                let resp = ui.interact(cell, ui.scope_id().with(("voice_cell", index)), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let active = state.config.active_voice == voice;
                if resp.clicked() && !active {
                    select_voice(state, voice);
                }
                let active = state.config.active_voice == voice;

                let center = pos2(cell.center().x, cell.top() + AVATAR * 0.5);
                let avatar = Rect::from_center_size(center, vec2(AVATAR, AVATAR));
                let painter = ui.painter();
                if active {
                    painter.circle_stroke(
                        center,
                        AVATAR * 0.5 + 2.0,
                        Stroke::new(4.0, tokens.accent_soft),
                    );
                }
                let (fill, border, icon_color) = if active {
                    (tokens.accent, tokens.accent, tokens.accent_fg)
                } else if resp.hovered() {
                    (tokens.surface_hover, tokens.border, tokens.fg)
                } else {
                    (tokens.surface, tokens.border, tokens.muted)
                };
                painter.circle_filled(center, AVATAR * 0.5, fill);
                painter.circle_stroke(center, AVATAR * 0.5 - 0.5, Stroke::new(1.0, border));
                draw_voice_icon(
                    painter,
                    voice,
                    Rect::from_center_size(center, vec2(30.0, 30.0)),
                    icon_color,
                    2.4,
                );

                if let Some(combo) = state.config.shortcuts.voice_bindings.get(&voice) {
                    let galley = painter.layout_no_wrap(
                        combo.display_string(),
                        font_mono_medium(10.0),
                        tokens.muted,
                    );
                    let size = galley.size() + vec2(10.0, 4.0);
                    let badge = Rect::from_min_size(
                        pos2(avatar.right() + 6.0 - size.x, avatar.bottom() + 4.0 - size.y),
                        size,
                    );
                    painter.rect_filled(badge, CornerRadius::same(6), tokens.surface);
                    painter.rect_stroke(
                        badge,
                        CornerRadius::same(6),
                        Stroke::new(1.0, tokens.border),
                        StrokeKind::Inside,
                    );
                    painter.galley(
                        pos2(badge.left() + 5.0, badge.top() + 2.0),
                        galley,
                        tokens.muted,
                    );
                }

                painter.text(
                    pos2(cell.center().x, avatar.bottom() + NAME_GAP + NAME_H * 0.5),
                    Align2::CENTER_CENTER,
                    voice.display_name(),
                    font_medium(13.0),
                    tokens.fg,
                );
            }
        });
}
