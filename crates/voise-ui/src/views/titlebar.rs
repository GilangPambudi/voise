use crate::icons::{draw_moon, draw_pixel_v_logo, draw_sun};
use crate::state::{UiOutboundAction, UiState};
use crate::theme::{font_bold, font_mono_medium};
use crate::views::right_panel;
use egui::{
    Align, Align2, CornerRadius, CursorIcon, Frame, Layout, Margin, Panel, Rect, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use voise_core::{RouteStatus, ThemeMode};

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    Panel::top("voise_titlebar")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(54.0)
        .frame(
            Frame::new()
                .fill(tokens.sidebar)
                .inner_margin(Margin {
                    left: 16,
                    right: right_panel::PANEL_MARGIN_RIGHT,
                    top: 0,
                    bottom: 0,
                }),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (logo_rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                draw_pixel_v_logo(ui.painter(), logo_rect, tokens.accent, tokens.accent_fg);

                ui.label(
                    egui::RichText::new("Voise")
                        .font(font_bold(15.0))
                        .color(tokens.fg),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let button_size = 32.0_f32;
                    let gap = 8.0_f32;
                    ui.spacing_mut().item_spacing.x = gap;
                    let (theme_rect, theme_resp) =
                        ui.allocate_exact_size(vec2(button_size, button_size), Sense::click());
                    if theme_resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let theme_resp = theme_resp.on_hover_text(match state.config.theme {
                        ThemeMode::Dark => "Switch to light mode",
                        ThemeMode::Light => "Switch to dark mode",
                    });
                    if theme_resp.clicked() {
                        state.request_theme_toggle(ui.ctx(), theme_rect.center());
                    }
                    let btn_bg = if theme_resp.hovered() {
                        tokens.surface_hover
                    } else {
                        tokens.surface_2
                    };
                    ui.painter()
                        .rect_filled(theme_rect, CornerRadius::same(9), btn_bg);
                    ui.painter().rect_stroke(
                        theme_rect,
                        CornerRadius::same(9),
                        Stroke::new(1.0, tokens.border),
                        StrokeKind::Inside,
                    );
                    let icon_rect = Rect::from_center_size(theme_rect.center(), vec2(15.0, 15.0));
                    match state.config.theme {
                        ThemeMode::Dark => draw_sun(ui.painter(), icon_rect, tokens.fg, 1.7),
                        ThemeMode::Light => draw_moon(ui.painter(), icon_rect, tokens.fg, 1.7),
                    }

                    let snap = state.telemetry.snapshot();
                    let mb_text = if snap.working_set_mb > 0.5 {
                        format!("~{:.0} MB", snap.working_set_mb)
                    } else {
                        "~32 MB".to_owned()
                    };
                    let khz = snap.active_sample_rate / 1000;
                    let pill_text = format!(
                        "{mb_text} · {khz} kHz · {} ms",
                        snap.active_latency_ms
                    );
                    let dot_active = state.config.engine_power
                        && !state.shown_muted()
                        && matches!(state.route_status, RouteStatus::Active);
                    let dot_color = if dot_active {
                        tokens.green
                    } else {
                        tokens.faint
                    };

                    let text_galley = ui.painter().layout_no_wrap(
                        pill_text.clone(),
                        font_mono_medium(12.0),
                        tokens.fg,
                    );
                    let content_w = 7.0 + 8.0 + text_galley.size().x;
                    let pill_w = (right_panel::CARD_WIDTH - gap - button_size).max(content_w + 24.0);
                    let (pill_rect, pill_resp) =
                        ui.allocate_exact_size(vec2(pill_w, button_size), Sense::click());
                    if pill_resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let pill_resp = pill_resp.on_hover_text("Refresh stats and free unused memory");
                    if pill_resp.clicked() {
                        state.send_action(UiOutboundAction::RefreshStats);
                    }
                    let pill_bg = if pill_resp.hovered() {
                        tokens.surface_hover
                    } else {
                        tokens.surface_2
                    };
                    let content_left = pill_rect.center().x - content_w * 0.5;
                    ui.painter()
                        .rect_filled(pill_rect, CornerRadius::same(9), pill_bg);
                    ui.painter().rect_stroke(
                        pill_rect,
                        CornerRadius::same(9),
                        Stroke::new(1.0, tokens.border),
                        StrokeKind::Inside,
                    );
                    ui.painter().circle_filled(
                        pos2(content_left + 3.5, pill_rect.center().y),
                        3.5,
                        dot_color,
                    );
                    ui.painter().text(
                        pos2(content_left + 15.0, pill_rect.center().y),
                        Align2::LEFT_CENTER,
                        pill_text,
                        font_mono_medium(12.0),
                        tokens.fg,
                    );
                });
            });
        });
}
