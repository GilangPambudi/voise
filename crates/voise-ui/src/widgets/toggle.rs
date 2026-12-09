use crate::theme::ThemeTokens;
use egui::{CornerRadius, CursorIcon, Response, Sense, Ui, pos2, vec2};

pub fn pill_switch(ui: &mut Ui, tokens: &ThemeTokens, checked: &mut bool) -> Response {
    let desired_size = vec2(38.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());

    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let anim = ui.ctx().animate_bool_responsive(response.id, *checked);
        let alpha = if ui.is_enabled() { 1.0 } else { 0.40 };
        let track_color = if *checked {
            tokens.accent.gamma_multiply(alpha)
        } else if response.hovered() && ui.is_enabled() {
            tokens.surface_hover
        } else {
            tokens.track.gamma_multiply(alpha)
        };

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(11), track_color);

        let knob_radius = 8.0;
        let min_x = rect.left() + 3.0 + knob_radius;
        let max_x = rect.right() - 3.0 - knob_radius;
        let knob_x = min_x + (max_x - min_x) * anim;
        let knob_center = pos2(knob_x, rect.center().y);
        painter.circle_filled(knob_center, knob_radius, tokens.thumb.gamma_multiply(alpha));
    }

    response
}
