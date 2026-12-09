use crate::icons::{draw_gear, draw_keyboard, draw_lightning, draw_mic, draw_sliders};
use crate::state::{AppTab, UiState};
use crate::theme::{ThemeTokens, font_semibold};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, Panel, Rect, Sense,
    Stroke, Ui, pos2, vec2,
};

fn nav_button(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    active: bool,
    disabled: bool,
    soon_badge: bool,
    tooltip: &str,
    draw_icon: impl FnOnce(&egui::Painter, Rect, Color32, f32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
    if !disabled && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let bg = if active {
            tokens.surface_hover
        } else if !disabled && resp.hovered() {
            tokens.surface_2
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
        }

        if active {
            let bar = Rect::from_min_size(
                pos2(rect.left() - 6.0, rect.center().y - 9.0),
                vec2(3.0, 18.0),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::same(2), tokens.accent);
        }

        let icon_color = if disabled {
            tokens.faint
        } else if active {
            tokens.accent
        } else if resp.hovered() {
            tokens.fg
        } else {
            tokens.muted
        };
        let icon_rect = Rect::from_center_size(rect.center(), vec2(18.0, 18.0));
        draw_icon(ui.painter(), icon_rect, icon_color, 1.7);

        if soon_badge {
            let badge_rect = Rect::from_min_size(
                pos2(rect.right() - 28.0, rect.top() + 1.0),
                vec2(28.0, 12.0),
            );
            ui.painter()
                .rect_filled(badge_rect, CornerRadius::same(4), tokens.surface_2);
            ui.painter().text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                "Soon",
                font_semibold(8.5),
                tokens.faint,
            );
        }
    }

    resp.on_hover_text(tooltip).clicked() && !disabled
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    Panel::left("voise_sidebar")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(56.0)
        .frame(
            Frame::new()
                .fill(tokens.sidebar)
                .inner_margin(Margin::symmetric(8, 12)),
        )
        .show(ui, |ui| {
            let panel_rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    pos2(panel_rect.right() + 8.0, panel_rect.top() - 12.0),
                    pos2(panel_rect.right() + 8.0, panel_rect.bottom() + 12.0),
                ],
                Stroke::new(1.0, tokens.border_subtle),
            );

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;

                if nav_button(
                    ui,
                    &tokens,
                    state.active_tab == AppTab::Audio,
                    false,
                    false,
                    "Audio",
                    draw_mic,
                ) {
                    state.active_tab = AppTab::Audio;
                }

                nav_button(
                    ui,
                    &tokens,
                    false,
                    true,
                    true,
                    "Soundboard (Phase 5)",
                    draw_lightning,
                );

                nav_button(
                    ui,
                    &tokens,
                    false,
                    true,
                    true,
                    "Voice lab (Phase 5)",
                    draw_sliders,
                );

                if nav_button(
                    ui,
                    &tokens,
                    state.active_tab == AppTab::Shortcuts,
                    false,
                    false,
                    "Shortcuts",
                    draw_keyboard,
                ) {
                    state.active_tab = AppTab::Shortcuts;
                }

                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    if nav_button(
                        ui,
                        &tokens,
                        state.active_tab == AppTab::General,
                        false,
                        false,
                        "General settings",
                        draw_gear,
                    ) {
                        state.active_tab = AppTab::General;
                    }
                });
            });
        });
}
