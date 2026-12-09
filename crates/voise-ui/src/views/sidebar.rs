use crate::icons::{draw_gear, draw_keyboard, draw_lightning, draw_mic, draw_sliders};
use crate::state::{AppTab, UiState};
use egui::{Color32, CornerRadius, CursorIcon, Frame, Margin, Panel, Rect, Sense, Ui, pos2, vec2};

type DrawIconFn = fn(&egui::Painter, Rect, Color32, f32);

struct NavItem {
    id: &'static str,
    tab: Option<AppTab>,
    tooltip: &'static str,
    draw_icon: DrawIconFn,
    rect: Rect,
}

pub fn show(ui: &mut Ui, state: &mut UiState) {
    let tokens = state.tokens;
    Panel::left("voise_sidebar")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(60.0)
        .frame(
            Frame::new()
                .fill(tokens.sidebar)
                .inner_margin(Margin::ZERO),
        )
        .show(ui, |ui| {
            let panel_rect = ui.max_rect();
            let btn_size = 40.0_f32;
            let left_x = panel_rect.center().x - btn_size * 0.5;
            let top_y = panel_rect.top() + 8.0;
            let step = 48.0_f32;
            let bottom_y = (panel_rect.bottom() - 16.0 - btn_size).max(top_y + step * 4.0);

            let items = [
                NavItem {
                    id: "nav_audio",
                    tab: Some(AppTab::Audio),
                    tooltip: "Audio",
                    draw_icon: draw_mic,
                    rect: Rect::from_min_size(pos2(left_x, top_y), vec2(btn_size, btn_size)),
                },
                NavItem {
                    id: "nav_soundboard",
                    tab: None,
                    tooltip: "Soundboard, coming later",
                    draw_icon: draw_lightning,
                    rect: Rect::from_min_size(pos2(left_x, top_y + step), vec2(btn_size, btn_size)),
                },
                NavItem {
                    id: "nav_voicelab",
                    tab: None,
                    tooltip: "Voice lab, coming later",
                    draw_icon: draw_sliders,
                    rect: Rect::from_min_size(
                        pos2(left_x, top_y + step * 2.0),
                        vec2(btn_size, btn_size),
                    ),
                },
                NavItem {
                    id: "nav_shortcuts",
                    tab: Some(AppTab::Shortcuts),
                    tooltip: "Shortcuts",
                    draw_icon: draw_keyboard,
                    rect: Rect::from_min_size(
                        pos2(left_x, top_y + step * 3.0),
                        vec2(btn_size, btn_size),
                    ),
                },
                NavItem {
                    id: "nav_general",
                    tab: Some(AppTab::General),
                    tooltip: "General settings",
                    draw_icon: draw_gear,
                    rect: Rect::from_min_size(pos2(left_x, bottom_y), vec2(btn_size, btn_size)),
                },
            ];

            let mut hovered_idx: Option<usize> = None;
            let mut active_y = top_y;

            for (idx, item) in items.iter().enumerate() {
                let resp = ui.interact(item.rect, ui.scope_id().with(item.id), Sense::click());
                if item.tab.is_some() && resp.hovered() {
                    hovered_idx = Some(idx);
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if let Some(tab) = item.tab {
                    if resp.clicked() {
                        state.switch_tab(tab);
                    }
                    if state.active_tab == tab {
                        active_y = item.rect.top();
                    }
                }
                resp.on_hover_text(item.tooltip);
            }

            let anim_y = ui.ctx().animate_value_with_time(
                ui.scope_id().with("sidebar_active_y"),
                active_y - panel_rect.top(),
                0.16,
            );

            let painter = ui.painter();

            if let Some(h_idx) = hovered_idx {
                let is_active = items[h_idx].tab == Some(state.active_tab);
                if !is_active {
                    painter.rect_filled(items[h_idx].rect, CornerRadius::same(10), tokens.surface_2);
                }
            }

            let pill_rect = Rect::from_min_size(
                pos2(left_x, panel_rect.top() + anim_y),
                vec2(btn_size, btn_size),
            );
            painter.rect_filled(pill_rect, CornerRadius::same(10), tokens.accent);

            for (idx, item) in items.iter().enumerate() {
                let is_active = item.tab == Some(state.active_tab);
                let is_hovered = hovered_idx == Some(idx);
                let icon_color = if item.tab.is_none() {
                    tokens.muted.gamma_multiply(0.42)
                } else if is_active {
                    tokens.accent_fg
                } else if is_hovered {
                    tokens.fg
                } else {
                    tokens.muted
                };
                let icon_rect = Rect::from_center_size(item.rect.center(), vec2(18.0, 18.0));
                (item.draw_icon)(painter, icon_rect, icon_color, 1.8);
            }
        });
}
