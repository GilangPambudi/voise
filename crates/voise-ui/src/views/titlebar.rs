use crate::icons::{draw_moon, draw_pixel_v_logo, draw_sun};
use crate::state::UiState;
use crate::theme::{font_bold, font_medium, font_mono_medium};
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
        .exact_size(52.0)
        .frame(
            Frame::new()
                .fill(tokens.sidebar)
                .inner_margin(Margin::symmetric(16, 0)),
        )
        .show(ui, |ui| {
            let panel_rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    pos2(panel_rect.left() - 16.0, panel_rect.bottom()),
                    pos2(panel_rect.right() + 16.0, panel_rect.bottom()),
                ],
                Stroke::new(1.0, tokens.border),
            );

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
                    ui.spacing_mut().item_spacing.x = 8.0;

                    let theme_label = match state.config.theme {
                        ThemeMode::Dark => "Light",
                        ThemeMode::Light => "Dark",
                    };
                    let label_galley = ui.painter().layout_no_wrap(
                        theme_label.to_owned(),
                        font_medium(13.0),
                        tokens.fg,
                    );
                    let theme_w = 12.0 + 15.0 + 6.0 + label_galley.size().x + 12.0;
                    let (theme_rect, theme_resp) =
                        ui.allocate_exact_size(vec2(theme_w, 32.0), Sense::click());
                    if theme_resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if theme_resp.clicked() {
                        state.toggle_theme(ui.ctx());
                    }
                    let btn_bg = if theme_resp.hovered() {
                        tokens.surface_hover
                    } else {
                        tokens.surface_2
                    };
                    ui.painter()
                        .rect_filled(theme_rect, CornerRadius::same(8), btn_bg);
                    ui.painter().rect_stroke(
                        theme_rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0, tokens.border),
                        StrokeKind::Inside,
                    );
                    let icon_rect = Rect::from_center_size(
                        pos2(theme_rect.left() + 19.5, theme_rect.center().y),
                        vec2(15.0, 15.0),
                    );
                    match state.config.theme {
                        ThemeMode::Dark => draw_sun(ui.painter(), icon_rect, tokens.fg, 1.7),
                        ThemeMode::Light => draw_moon(ui.painter(), icon_rect, tokens.fg, 1.7),
                    }
                    ui.painter().text(
                        pos2(theme_rect.left() + 33.0, theme_rect.center().y),
                        Align2::LEFT_CENTER,
                        theme_label,
                        font_medium(13.0),
                        tokens.fg,
                    );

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
                        && !state.muted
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
                    let pill_w = 12.0 + 7.0 + 8.0 + text_galley.size().x + 12.0;
                    let (pill_rect, _) =
                        ui.allocate_exact_size(vec2(pill_w, 32.0), Sense::hover());
                    ui.painter()
                        .rect_filled(pill_rect, CornerRadius::same(8), tokens.surface_2);
                    ui.painter().rect_stroke(
                        pill_rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0, tokens.border),
                        StrokeKind::Inside,
                    );
                    ui.painter().circle_filled(
                        pos2(pill_rect.left() + 15.5, pill_rect.center().y),
                        3.5,
                        dot_color,
                    );
                    ui.painter().text(
                        pos2(pill_rect.left() + 27.0, pill_rect.center().y),
                        Align2::LEFT_CENTER,
                        pill_text,
                        font_mono_medium(12.0),
                        tokens.fg,
                    );
                });
            });
        });
}
