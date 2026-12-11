use crate::anim::{SLIDE_SECS, eased_value};
use crate::icons::draw_keyboard;
use crate::theme::{ThemeTokens, font_medium, font_mono_medium, font_regular, font_semibold};
use egui::{
    Align, Align2, CornerRadius, CursorIcon, Frame, Layout, Margin, Rect, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

pub const MIN_COLUMN_W: f32 = 300.0;
const CARD_STROKE_W: f32 = 2.0;

pub fn card_frame(tokens: &ThemeTokens) -> Frame {
    Frame::new()
        .fill(tokens.surface)
        .stroke(Stroke::new(1.0, tokens.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
}

pub fn shortcut_card_frame(tokens: &ThemeTokens) -> Frame {
    Frame::new()
        .fill(tokens.surface)
        .stroke(Stroke::new(1.0, tokens.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(14, 6))
}

pub fn subtle_divider(ui: &mut Ui, tokens: &ThemeTokens, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().line_segment(
        [
            pos2(rect.left(), rect.center().y),
            pos2(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0, tokens.border_subtle),
    );
}

pub fn helper_text(ui: &mut Ui, tokens: &ThemeTokens, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(font_regular(12.5))
            .color(tokens.muted),
    );
}

pub fn dimmed_group(ui: &mut Ui, enabled: bool, add_contents: impl FnOnce(&mut Ui)) {
    ui.add_enabled_ui(enabled, add_contents);
}

pub fn flex_control_row(
    ui: &mut Ui,
    control_w: f32,
    row_h: f32,
    left: impl FnOnce(&mut Ui),
    right: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        let left_w = (ui.available_width() - control_w - spacing).max(40.0);
        ui.allocate_ui_with_layout(
            vec2(left_w, row_h),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_width(left_w);
                ui.set_min_height(row_h);
                left(ui);
            },
        );
        right(ui);
    });
}

pub fn two_column_row<S>(
    ui: &mut Ui,
    state: &mut S,
    gap: f32,
    left: impl FnOnce(&mut Ui, &mut S, f32),
    right: impl FnOnce(&mut Ui, &mut S, f32),
) {
    let total_w = ui.available_width();
    let col_w = ((total_w - gap) * 0.5).floor();
    if col_w < MIN_COLUMN_W {
        let full_w = total_w.floor();
        ui.allocate_ui_with_layout(vec2(full_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(full_w);
            left(ui, state, full_w - CARD_STROKE_W);
        });
        ui.allocate_ui_with_layout(vec2(full_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(full_w);
            right(ui, state, full_w - CARD_STROKE_W);
        });
        return;
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(vec2(col_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(col_w);
            left(ui, state, col_w - CARD_STROKE_W);
        });
        ui.allocate_ui_with_layout(vec2(col_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(col_w);
            right(ui, state, col_w - CARD_STROKE_W);
        });
    });
}

pub fn ghost_button(ui: &mut Ui, tokens: &ThemeTokens, label: &str) -> bool {
    ghost_button_styled(ui, tokens, label, false)
}

pub fn ghost_button_styled(ui: &mut Ui, tokens: &ThemeTokens, label: &str, pill: bool) -> bool {
    let radius = if pill {
        CornerRadius::same(17)
    } else {
        CornerRadius::same(9)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_medium(13.0), tokens.fg);
    let width = (galley.size().x + 24.0).max(76.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() {
            tokens.surface_hover
        } else {
            tokens.surface
        };
        let painter = ui.painter();
        painter.rect_filled(rect, radius, fill);
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, tokens.border),
            StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            font_medium(13.0),
            tokens.fg,
        );
    }
    resp.clicked()
}

pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    current: &mut T,
    options: &[(T, &str)],
    full_width: bool,
) -> bool {
    segmented_control_styled(ui, tokens, current, options, full_width, false)
}

pub fn segmented_control_styled<T: Copy + PartialEq>(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    current: &mut T,
    options: &[(T, &str)],
    full_width: bool,
    pill: bool,
) -> bool {
    let outer_radius = if pill {
        CornerRadius::same(17)
    } else {
        CornerRadius::same(9)
    };
    let inner_radius = if pill {
        CornerRadius::same(14)
    } else {
        CornerRadius::same(6)
    };
    let mut changed = false;
    let enabled = ui.is_enabled();
    let count = options.len().max(1);
    let pad = 3.0_f32;
    let gap = 3.0_f32;
    let outer_h = 34.0_f32;

    let mut seg_widths: Vec<f32> = Vec::with_capacity(count);
    let total_w = if full_width {
        let avail = ui.available_width().max(140.0);
        let item_w = ((avail - pad * 2.0 - gap * (count - 1) as f32) / count as f32).max(56.0);
        seg_widths.resize(count, item_w);
        avail
    } else {
        let mut sum = pad * 2.0 + gap * (count - 1) as f32;
        for &(_, label) in options {
            let g = ui
                .painter()
                .layout_no_wrap(label.to_owned(), font_semibold(13.0), tokens.fg);
            let w = (g.size().x + 26.0).max(88.0);
            seg_widths.push(w);
            sum += w;
        }
        sum
    };

    let (outer_rect, _) = ui.allocate_exact_size(vec2(total_w, outer_h), Sense::hover());

    let mut seg_rects: Vec<Rect> = Vec::with_capacity(count);
    let mut cursor_x = outer_rect.left() + pad;
    let inner_top = outer_rect.top() + pad;
    let inner_bottom = outer_rect.bottom() - pad;
    let mut selected_idx = 0usize;

    for (idx, (&(value, _), &w)) in options.iter().zip(seg_widths.iter()).enumerate() {
        let r = Rect::from_min_max(pos2(cursor_x, inner_top), pos2(cursor_x + w, inner_bottom));
        if *current == value {
            selected_idx = idx;
        }
        seg_rects.push(r);
        cursor_x += w + gap;
    }

    let base_id = ui
        .scope_id()
        .with("voise_seg")
        .with(options.first().map(|o| o.1).unwrap_or(""))
        .with(count);

    let mut hovered_idx: Option<usize> = None;
    for (idx, (&(value, _), &r)) in options.iter().zip(seg_rects.iter()).enumerate() {
        let resp = ui.interact(r, base_id.with(idx), Sense::click());
        if enabled && resp.hovered() {
            hovered_idx = Some(idx);
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if enabled && resp.clicked() && *current != value {
            *current = value;
            selected_idx = idx;
            changed = true;
        }
    }

    if ui.is_rect_visible(outer_rect) {
        let outer_fill = if full_width {
            tokens.surface_2
        } else {
            tokens.surface
        };
        let painter = ui.painter();
        painter.rect_filled(outer_rect, outer_radius, outer_fill);
        painter.rect_stroke(
            outer_rect,
            outer_radius,
            Stroke::new(1.0, tokens.border),
            StrokeKind::Inside,
        );

        let target_rect = seg_rects[selected_idx];
        let target_rel_x = target_rect.left() - outer_rect.left();
        let target_w = target_rect.width();
        let anim_rel_x = eased_value(ui.ctx(), base_id.with("slide_x"), target_rel_x, SLIDE_SECS);
        let anim_w = eased_value(ui.ctx(), base_id.with("slide_w"), target_w, SLIDE_SECS);

        if let Some(h_idx) = hovered_idx
            && h_idx != selected_idx
        {
            painter.rect_filled(
                seg_rects[h_idx],
                inner_radius,
                tokens.surface_hover.gamma_multiply(0.45),
            );
        }

        let pill_rect = Rect::from_min_max(
            pos2(outer_rect.left() + anim_rel_x, inner_top),
            pos2(outer_rect.left() + anim_rel_x + anim_w, inner_bottom),
        );
        let pill_fill = if full_width {
            tokens.surface
        } else {
            tokens.surface_hover
        };
        painter.rect_filled(pill_rect, inner_radius, pill_fill);
        if full_width {
            painter.rect_stroke(
                pill_rect,
                inner_radius,
                Stroke::new(1.0, tokens.border),
                StrokeKind::Inside,
            );
        }

        for (idx, (&(_, label), &r)) in options.iter().zip(seg_rects.iter()).enumerate() {
            let is_active = idx == selected_idx;
            let is_hovered = hovered_idx == Some(idx);
            let text_color = if is_active || is_hovered {
                tokens.fg
            } else {
                tokens.muted
            };
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                font_semibold(13.0),
                text_color,
            );
        }
    }

    changed
}

pub enum KeybindAction {
    None,
    StartRecording,
    CancelRecording,
    Clear,
}

pub fn keybind_chip(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    rect: Rect,
    id: egui::Id,
    bound_label: Option<&str>,
    recording: bool,
    disabled: bool,
) -> KeybindAction {
    let mut action = KeybindAction::None;
    let enabled = ui.is_enabled() && !disabled;
    let alpha = if enabled { 1.0 } else { 0.40 };

    let display_text = if recording {
        "Press keys... (Esc)"
    } else if disabled {
        "Soon"
    } else {
        bound_label.unwrap_or("Add shortcut")
    };

    let has_clear = !recording && !disabled && bound_label.is_some() && enabled;
    let radius = CornerRadius::same((rect.height() * 0.5).round() as u8);
    let resp = ui.interact(rect, id, Sense::click());
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let clear_rect = if has_clear {
        Some(Rect::from_min_max(
            pos2(rect.right() - 30.0, rect.top()),
            rect.max,
        ))
    } else {
        None
    };

    if enabled && resp.clicked() {
        let clicked_clear = clear_rect
            .and_then(|cr| resp.interact_pointer_pos().map(|p| cr.contains(p)))
            .unwrap_or(false);
        if clicked_clear {
            action = KeybindAction::Clear;
        } else if recording {
            action = KeybindAction::CancelRecording;
        } else {
            action = KeybindAction::StartRecording;
        }
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let (fill, stroke_color, text_color) = if recording {
            (tokens.accent_soft, tokens.accent, tokens.accent)
        } else if resp.hovered() && enabled {
            (tokens.surface_hover, tokens.faint, tokens.fg)
        } else if bound_label.is_some() && !disabled {
            (
                tokens.surface_2.gamma_multiply(alpha),
                tokens.border.gamma_multiply(alpha),
                tokens.fg.gamma_multiply(alpha),
            )
        } else {
            (
                tokens.surface_2.gamma_multiply(alpha),
                tokens.border.gamma_multiply(alpha),
                tokens.muted.gamma_multiply(alpha),
            )
        };

        painter.rect_filled(rect, radius, fill);
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, stroke_color),
            StrokeKind::Inside,
        );

        if !recording && !disabled && bound_label.is_none() {
            let text_w = painter
                .layout_no_wrap(display_text.to_owned(), font_medium(12.0), text_color)
                .size()
                .x;
            let total_w = 13.0 + 6.0 + text_w;
            let start_x = rect.center().x - total_w * 0.5;
            let icon_rect = Rect::from_center_size(
                pos2(start_x + 6.5, rect.center().y),
                vec2(13.0, 13.0),
            );
            draw_keyboard(painter, icon_rect, text_color, 1.4);
            painter.text(
                pos2(start_x + 19.0, rect.center().y),
                Align2::LEFT_CENTER,
                display_text,
                font_medium(12.0),
                text_color,
            );
        } else if let Some(cr) = clear_rect {
            let text_center = pos2((rect.left() + cr.left()) * 0.5, rect.center().y);
            painter.text(
                text_center,
                Align2::CENTER_CENTER,
                display_text,
                font_mono_medium(12.0),
                text_color,
            );
            let x_color = if resp.hovered() {
                tokens.fg
            } else {
                tokens.faint
            };
            painter.text(
                cr.center(),
                Align2::CENTER_CENTER,
                "×",
                font_medium(14.0),
                x_color,
            );
        } else {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                display_text,
                if recording || disabled {
                    font_medium(12.0)
                } else {
                    font_mono_medium(12.0)
                },
                text_color,
            );
        }
    }

    action
}
