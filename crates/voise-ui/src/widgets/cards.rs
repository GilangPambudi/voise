use crate::icons::draw_keyboard;
use crate::theme::{ThemeTokens, font_medium, font_mono_medium};
use egui::{
    Align2, CornerRadius, CursorIcon, Frame, Margin, Rect, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};

pub fn card_frame(tokens: &ThemeTokens) -> Frame {
    Frame::new()
        .fill(tokens.surface)
        .stroke(Stroke::new(1.0, tokens.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
}

pub fn dimmed_group(ui: &mut Ui, enabled: bool, add_contents: impl FnOnce(&mut Ui)) {
    ui.add_enabled_ui(enabled, add_contents);
}

pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    current: &mut T,
    options: &[(T, &str)],
    full_width: bool,
) -> bool {
    let mut changed = false;
    let enabled = ui.is_enabled();
    let alpha = if enabled { 1.0 } else { 0.40 };

    let outer = Frame::new()
        .fill(tokens.surface_2.gamma_multiply(alpha))
        .stroke(Stroke::new(1.0, tokens.border_subtle.gamma_multiply(alpha)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(3));

    outer.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let count = options.len().max(1) as f32;
            let item_w = if full_width {
                ((ui.available_width() - 3.0 * (count - 1.0)) / count).max(60.0)
            } else {
                0.0
            };

            for &(value, label) in options {
                let selected = *current == value;
                let text_w = if full_width {
                    item_w
                } else {
                    (label.len() as f32 * 7.4 + 22.0).max(84.0)
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(text_w, 26.0), Sense::click());

                if enabled && resp.clicked() && !selected {
                    *current = value;
                    changed = true;
                }
                if enabled && resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }

                if ui.is_rect_visible(rect) {
                    let bg = if selected {
                        tokens.surface_hover.gamma_multiply(alpha)
                    } else if enabled && resp.hovered() {
                        tokens.surface.gamma_multiply(0.55)
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    if bg != egui::Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
                    }
                    let text_color = if selected {
                        tokens.fg.gamma_multiply(alpha)
                    } else {
                        tokens.muted.gamma_multiply(alpha)
                    };
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        label,
                        font_medium(12.5),
                        text_color,
                    );
                }
            }
        });
    });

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
    bound_label: Option<&str>,
    recording: bool,
    disabled: bool,
) -> KeybindAction {
    let mut action = KeybindAction::None;
    let enabled = ui.is_enabled() && !disabled;
    let alpha = if enabled { 1.0 } else { 0.40 };

    let display_text = if recording {
        "Press keys... (Esc)"
    } else if let Some(combo) = bound_label {
        combo
    } else {
        "Add shortcut"
    };

    let has_clear = !recording && bound_label.is_some() && enabled;
    let min_w = if recording {
        152.0
    } else if bound_label.is_some() {
        (display_text.len() as f32 * 7.6 + if has_clear { 36.0 } else { 20.0 }).max(72.0)
    } else {
        122.0
    };

    let (rect, resp) = ui.allocate_exact_size(vec2(min_w, 28.0), Sense::click());
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let clear_rect = if has_clear {
        Some(Rect::from_min_max(
            pos2(rect.right() - 22.0, rect.top()),
            rect.max,
        ))
    } else {
        None
    };

    if enabled && resp.clicked() {
        let clicked_clear = clear_rect
            .and_then(|cr| {
                resp.interact_pointer_pos()
                    .map(|p| cr.contains(p))
            })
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
        } else if bound_label.is_some() {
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

        painter.rect_filled(rect, CornerRadius::same(7), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0, stroke_color),
            StrokeKind::Inside,
        );

        if !recording && bound_label.is_none() {
            let icon_rect = Rect::from_center_size(
                pos2(rect.left() + 14.0, rect.center().y),
                vec2(13.0, 13.0),
            );
            draw_keyboard(painter, icon_rect, text_color, 1.3);
            painter.text(
                pos2(rect.left() + 26.0, rect.center().y),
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
                tokens.muted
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
                if recording {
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
