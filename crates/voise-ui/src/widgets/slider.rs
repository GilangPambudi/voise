use crate::theme::{ThemeTokens, font_mono_medium};
use egui::{
    Align2, CornerRadius, CursorIcon, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

pub fn value_chip(ui: &mut Ui, tokens: &ThemeTokens, text: &str, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }

    let alpha = if ui.is_enabled() { 1.0 } else { 0.40 };
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(6),
        tokens.surface_2.gamma_multiply(alpha),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, tokens.border.gamma_multiply(alpha)),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font_mono_medium(12.5),
        tokens.fg.gamma_multiply(alpha),
    );
}

fn draw_horizontal_slider_track(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    slider_w: f32,
    height: f32,
) -> Response {
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(slider_w, height), Sense::click_and_drag());

    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(f32::EPSILON);

    let track_pad = 9.0;
    let track_left = rect.left() + track_pad;
    let track_right = (rect.right() - track_pad).max(track_left + 1.0);
    let track_len = track_right - track_left;

    if ui.is_enabled()
        && (response.clicked() || response.dragged())
        && let Some(pointer_pos) = response.interact_pointer_pos()
    {
        let t = ((pointer_pos.x - track_left) / track_len).clamp(0.0, 1.0);
        let next = (min + t * span).clamp(min, max);
        if (*value - next).abs() > f32::EPSILON {
            *value = next;
            response.mark_changed();
        }
    }

    if response.hovered() && ui.is_enabled() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let alpha = if ui.is_enabled() { 1.0 } else { 0.40 };
        let norm = ((*value - min) / span).clamp(0.0, 1.0);
        let thumb_x = track_left + track_len * norm;
        let cy = rect.center().y;

        let painter = ui.painter();
        let full_track = Rect::from_min_max(pos2(track_left, cy - 3.0), pos2(track_right, cy + 3.0));
        painter.rect_filled(
            full_track,
            CornerRadius::same(3),
            tokens.track.gamma_multiply(alpha),
        );

        if thumb_x > track_left {
            let fill_track =
                Rect::from_min_max(pos2(track_left, cy - 3.0), pos2(thumb_x, cy + 3.0));
            painter.rect_filled(
                fill_track,
                CornerRadius::same(3),
                tokens.accent.gamma_multiply(alpha),
            );
        }

        let thumb_radius = if (response.hovered() || response.dragged()) && ui.is_enabled() {
            8.2
        } else {
            7.2
        };
        let thumb_center = pos2(thumb_x, cy);
        painter.circle_filled(
            thumb_center,
            thumb_radius,
            tokens.thumb.gamma_multiply(alpha),
        );
        painter.circle_stroke(
            thumb_center,
            thumb_radius,
            Stroke::new(3.0, tokens.accent.gamma_multiply(alpha)),
        );
    }

    response
}

pub fn slider_only(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> Response {
    let width = ui.available_width().max(80.0);
    draw_horizontal_slider_track(ui, tokens, value, range, width, 22.0)
}

pub fn styled_slider(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    value_text: &str,
    chip_width: f32,
    chip_height: f32,
) -> Response {
    let mut changed_resp = None;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let slider_w = (ui.available_width() - chip_width - 12.0).max(60.0);
        let resp =
            draw_horizontal_slider_track(ui, tokens, value, range, slider_w, chip_height.max(24.0));
        value_chip(ui, tokens, value_text, chip_width, chip_height);
        changed_resp = Some(resp);
    });

    changed_resp.unwrap_or_else(|| ui.allocate_exact_size(vec2(0.0, 0.0), Sense::hover()).1)
}

pub fn vertical_fader(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    track_height: f32,
) -> Response {
    let desired_size = vec2(32.0, track_height);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click_and_drag());

    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(f32::EPSILON);

    let pad_y = 7.0;
    let top_y = rect.top() + pad_y;
    let bottom_y = (rect.bottom() - pad_y).max(top_y + 1.0);
    let track_len = bottom_y - top_y;

    if ui.is_enabled()
        && (response.clicked() || response.dragged())
        && let Some(pointer_pos) = response.interact_pointer_pos()
    {
        let t = ((bottom_y - pointer_pos.y) / track_len).clamp(0.0, 1.0);
        let next = (min + t * span).clamp(min, max);
        if (*value - next).abs() > f32::EPSILON {
            *value = next;
            response.mark_changed();
        }
    }

    if response.hovered() && ui.is_enabled() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let alpha = if ui.is_enabled() { 1.0 } else { 0.40 };
        let norm = ((*value - min) / span).clamp(0.0, 1.0);
        let thumb_y = bottom_y - track_len * norm;
        let cx = rect.center().x;

        let painter = ui.painter();
        let full_track = Rect::from_min_max(pos2(cx - 3.0, top_y), pos2(cx + 3.0, bottom_y));
        painter.rect_filled(
            full_track,
            CornerRadius::same(3),
            tokens.track.gamma_multiply(alpha),
        );

        if bottom_y > thumb_y {
            let fill_track = Rect::from_min_max(pos2(cx - 3.0, thumb_y), pos2(cx + 3.0, bottom_y));
            painter.rect_filled(
                fill_track,
                CornerRadius::same(3),
                tokens.accent.gamma_multiply(alpha),
            );
        }

        let thumb_rect = Rect::from_center_size(pos2(cx, thumb_y), vec2(26.0, 14.0));
        painter.rect_filled(
            thumb_rect,
            CornerRadius::same(4),
            tokens.thumb.gamma_multiply(alpha),
        );
        painter.rect_stroke(
            thumb_rect,
            CornerRadius::same(4),
            Stroke::new(2.0, tokens.accent.gamma_multiply(alpha)),
            StrokeKind::Inside,
        );
    }

    response
}
