#![forbid(unsafe_code)]

pub mod anim;
pub mod file_picker;
pub mod icons;
pub mod overlay_art;
pub mod state;
pub mod theme;
pub mod views;
pub mod widgets;

pub use state::{HostUiSync, UiOutboundAction};
pub use theme::BundledFonts;

use crate::state::{AppTab, AudioMode, SettingsTab, UiState};
use crate::theme::{ThemeTokens, apply_theme, configure_fonts, font_semibold};
use crate::widgets::cards::{ghost_button, segmented_control};
use crossbeam_channel::{Receiver, Sender};
use egui::{
    Align, CentralPanel, CornerRadius, CursorIcon, Frame, Layout, Margin, Rect, ScrollArea, Sense,
    Stroke, Ui, pos2, vec2,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use voise_core::{AtomicTelemetry, EngineCommand, EngineEvent, KeyCombo, VoiseConfig};

fn draw_tab_strip<T: Copy + PartialEq>(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    bar_rect: Rect,
    tabs: &[(T, &str)],
    active_tab: T,
    salt: &'static str,
) -> Option<T> {
    let mut clicked = None;
    let mut cursor_x = bar_rect.left() + 20.0;
    let mut active_rel_x = 20.0_f32;
    let mut active_w = 60.0_f32;

    for &(tab, label) in tabs {
        let active = active_tab == tab;
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font_semibold(14.0), tokens.fg);
        let tab_w = galley.size().x + 24.0;
        let tab_rect = Rect::from_min_max(
            pos2(cursor_x, bar_rect.top() + 4.0),
            pos2(cursor_x + tab_w, bar_rect.bottom()),
        );
        let resp = ui.interact(
            tab_rect,
            ui.scope_id().with(salt).with(label),
            Sense::click(),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            clicked = Some(tab);
        }
        if active {
            active_rel_x = tab_rect.left() - bar_rect.left();
            active_w = tab_rect.width();
        }
        if ui.is_rect_visible(tab_rect) {
            let text_color = if active || resp.hovered() {
                tokens.fg
            } else {
                tokens.muted
            };
            ui.painter().text(
                tab_rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                font_semibold(14.0),
                text_color,
            );
        }
        cursor_x += tab_w + 4.0;
    }

    let anim_id = ui.scope_id().with(salt).with("underline");
    let anim_x = anim::eased_value(ui.ctx(), anim_id.with("x"), active_rel_x, anim::SLIDE_SECS);
    let anim_w = anim::eased_value(ui.ctx(), anim_id.with("w"), active_w, anim::SLIDE_SECS);
    let underline = Rect::from_min_max(
        pos2(bar_rect.left() + anim_x, bar_rect.bottom() - 2.5),
        pos2(bar_rect.left() + anim_x + anim_w, bar_rect.bottom()),
    );
    ui.painter()
        .rect_filled(underline, CornerRadius::same(2), tokens.accent);

    clicked
}

pub struct VoiseUiApp {
    state: UiState,
    host_sync_rx: Option<Receiver<HostUiSync>>,
    force_quit: bool,
    visibility: Option<Arc<AtomicBool>>,
}

impl VoiseUiApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_config: VoiseConfig,
        telemetry: Arc<AtomicTelemetry>,
        outbound_tx: Sender<UiOutboundAction>,
        event_rx: Receiver<EngineEvent>,
        recorded_combo_rx: Receiver<KeyCombo>,
        fonts: Option<BundledFonts>,
    ) -> Self {
        configure_fonts(&cc.egui_ctx, fonts);
        let tokens = apply_theme(&cc.egui_ctx, initial_config.theme);
        Self {
            state: UiState::new(
                initial_config,
                telemetry,
                outbound_tx,
                event_rx,
                recorded_combo_rx,
                tokens,
            ),
            host_sync_rx: None,
            force_quit: false,
            visibility: None,
        }
    }

    pub fn with_visibility_flag(mut self, visible: Arc<AtomicBool>) -> Self {
        self.visibility = Some(visible);
        self
    }

    pub fn with_host_sync(mut self, host_sync_rx: Receiver<HostUiSync>) -> Self {
        self.host_sync_rx = Some(host_sync_rx);
        self
    }

    fn draw_top_tabs(&mut self, ui: &mut Ui) {
        let tokens = self.state.tokens;
        let full_w = ui.available_width();
        let (bar_rect, _) = ui.allocate_exact_size(vec2(full_w, 46.0), Sense::hover());

        ui.painter().line_segment(
            [
                pos2(bar_rect.left() + 1.0, bar_rect.bottom()),
                pos2(bar_rect.right() - 1.0, bar_rect.bottom()),
            ],
            Stroke::new(1.0, tokens.border_subtle),
        );

        let static_title = match self.state.active_tab {
            AppTab::Soundboard => Some("Soundboard"),
            AppTab::Voices => Some("Voices"),
            AppTab::Audio | AppTab::General | AppTab::Shortcuts => None,
        };
        if let Some(title) = static_title {
            let galley = ui
                .painter()
                .layout_no_wrap(title.to_owned(), font_semibold(14.0), tokens.fg);
            let title_w = galley.size().x + 24.0;
            let title_rect = Rect::from_min_max(
                pos2(bar_rect.left() + 20.0, bar_rect.top() + 4.0),
                pos2(bar_rect.left() + 20.0 + title_w, bar_rect.bottom()),
            );
            ui.painter().text(
                title_rect.center(),
                egui::Align2::CENTER_CENTER,
                title,
                font_semibold(14.0),
                tokens.fg,
            );
            ui.painter().rect_filled(
                Rect::from_min_max(
                    pos2(title_rect.left(), bar_rect.bottom() - 2.5),
                    pos2(title_rect.right(), bar_rect.bottom()),
                ),
                CornerRadius::same(2),
                tokens.accent,
            );
            if self.state.active_tab == AppTab::Soundboard {
                let button_h = views::soundboard::HEADER_BUTTON_H;
                let center_y = bar_rect.center().y - 1.0;
                let stop_w = views::soundboard::stop_all_button_width(ui);
                let add_w = views::soundboard::add_sound_button_width(ui);
                let stop_rect = Rect::from_center_size(
                    pos2(bar_rect.right() - 20.0 - stop_w * 0.5, center_y),
                    vec2(stop_w, button_h),
                );
                let add_rect = Rect::from_center_size(
                    pos2(stop_rect.left() - 10.0 - add_w * 0.5, center_y),
                    vec2(add_w, button_h),
                );
                let can_add = !self.state.soundboard.picker_busy;
                if views::soundboard::add_sound_button(ui, &tokens, add_rect, can_add) {
                    let ctx = ui.ctx().clone();
                    views::soundboard::spawn_sound_picker(&mut self.state, &ctx);
                }
                if views::soundboard::stop_all_button(ui, &tokens, stop_rect) {
                    self.state.send_engine(EngineCommand::StopAllSounds);
                }
            }
            return;
        }

        if self.state.active_tab == AppTab::General {
            let tabs = [
                (SettingsTab::Audio, "Audio"),
                (SettingsTab::General, "General"),
            ];
            if let Some(tab) = draw_tab_strip(
                ui,
                &tokens,
                bar_rect,
                &tabs,
                self.state.settings_tab,
                "settings_tab",
            ) && tab != self.state.settings_tab
            {
                self.state.settings_tab = tab;
                self.state.trigger_content_anim();
            }
            return;
        }

        let tabs = [(AppTab::Audio, "Audio"), (AppTab::Shortcuts, "Shortcuts")];
        if let Some(tab) = draw_tab_strip(
            ui,
            &tokens,
            bar_rect,
            &tabs,
            self.state.active_tab,
            "top_tab",
        ) {
            self.state.switch_tab(tab);
        }
    }

    fn draw_audio_mode_bar(&mut self, ui: &mut Ui) {
        let tokens = self.state.tokens;
        let prev_mode = self.state.audio_mode;
        ui.horizontal(|ui| {
            if segmented_control(
                ui,
                &tokens,
                &mut self.state.audio_mode,
                &[
                    (AudioMode::Basic, "Basic Mode"),
                    (AudioMode::Mixer, "Mixer Mode"),
                ],
                false,
            ) && prev_mode != self.state.audio_mode
            {
                self.state.trigger_content_anim();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, &tokens, "Reset to default") {
                    self.state.config.reset_audio_defaults();
                    self.state.send_engine(EngineCommand::SetInputDevice(None));
                    self.state
                        .send_engine(EngineCommand::SetMonitorOutputDevice(None));
                    self.state.send_engine(EngineCommand::SetNoiseGate {
                        enabled: self.state.config.noise_gate.enabled,
                        threshold_db: self.state.config.noise_gate.threshold_db,
                    });
                    self.state
                        .send_engine(EngineCommand::SetPreset(self.state.config.active_preset));
                    self.state
                        .send_engine(EngineCommand::SetEq(self.state.config.active_eq()));
                    self.state
                        .send_engine(EngineCommand::SetMixerGains(self.state.config.mixer));
                    self.state.mark_config_dirty();
                }
            });
        });
    }
}

impl eframe::App for VoiseUiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.state.poll_channels();
        if let Some(rx) = &self.host_sync_rx {
            while let Ok(sync_msg) = rx.try_recv() {
                if self.state.apply_host_sync(sync_msg) {
                    self.force_quit = true;
                    ui.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        self.state.flush_debounced_save();
        self.state.apply_pending_theme_toggle(ui.ctx());

        if ui.input(|i| i.viewport().close_requested()) && !self.force_quit {
            if self.state.config.close_to_tray {
                ui.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.state.send_action(UiOutboundAction::RequestHideToTray);
            } else {
                self.state.send_action(UiOutboundAction::RequestQuit);
            }
        }

        let minimized = ui.input(|i| i.viewport().minimized).unwrap_or(false);
        let hidden = self
            .visibility
            .as_ref()
            .is_some_and(|flag| !flag.load(Ordering::Acquire));
        if !minimized && !hidden {
            ui.request_repaint_after(Duration::from_millis(33));
        }

        views::titlebar::show(ui, &mut self.state);
        views::sidebar::show(ui, &mut self.state);
        views::right_panel::show(ui, &mut self.state);

        let tokens = self.state.tokens;
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(tokens.sidebar)
                    .inner_margin(Margin {
                        left: 4,
                        right: 6,
                        top: 2,
                        bottom: 12,
                    }),
            )
            .show(ui, |ui| {
                let shell_w = ui.available_width();
                let shell_h = ui.available_height();

                Frame::new()
                    .fill(tokens.bg)
                    .stroke(Stroke::new(1.0, tokens.border))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::ZERO)
                    .show(ui, |ui| {
                        ui.set_width((shell_w - 2.0).max(280.0));
                        ui.set_min_height((shell_h - 2.0).max(240.0));
                        ui.spacing_mut().item_spacing.y = 0.0;

                        self.draw_top_tabs(ui);

                        let dock_h = views::bottom_dock::DOCK_HEIGHT;
                        let body_h = (shell_h - 2.0 - 46.0 - dock_h).max(120.0);

                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), body_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                Frame::new()
                                    .fill(egui::Color32::TRANSPARENT)
                                    .inner_margin(Margin {
                                        left: 20,
                                        right: 20,
                                        top: 16,
                                        bottom: 8,
                                    })
                                    .show(ui, |ui| {
                                        let fade = self.state.content_fade_opacity();
                                        if fade < 1.0 {
                                            ui.multiply_opacity(fade);
                                            ui.ctx().request_repaint();
                                        }
                                        ui.spacing_mut().item_spacing.y = 14.0;
                                        match self.state.active_tab {
                                            AppTab::Audio => {
                                                self.draw_audio_mode_bar(ui);
                                                ScrollArea::vertical()
                                                    .auto_shrink([false, false])
                                                    .show(ui, |ui| match self.state.audio_mode {
                                                        AudioMode::Basic => {
                                                            views::basic_mode::show(
                                                                ui,
                                                                &mut self.state,
                                                            );
                                                        }
                                                        AudioMode::Mixer => {
                                                            views::mixer_mode::show(
                                                                ui,
                                                                &mut self.state,
                                                            );
                                                        }
                                                    });
                                            }
                                            AppTab::General => {
                                                ScrollArea::vertical()
                                                    .id_salt(match self.state.settings_tab {
                                                        SettingsTab::Audio => "settings_audio",
                                                        SettingsTab::General => "settings_general",
                                                    })
                                                    .auto_shrink([false, false])
                                                    .show(ui, |ui| match self.state.settings_tab {
                                                        SettingsTab::Audio => {
                                                            views::settings_audio::show(
                                                                ui,
                                                                &mut self.state,
                                                            );
                                                        }
                                                        SettingsTab::General => {
                                                            views::general_tab::show(
                                                                ui,
                                                                &mut self.state,
                                                            );
                                                        }
                                                    });
                                            }
                                            AppTab::Shortcuts => {
                                                ScrollArea::vertical()
                                                    .auto_shrink([false, false])
                                                    .show(ui, |ui| {
                                                        views::shortcuts_tab::show(
                                                            ui,
                                                            &mut self.state,
                                                        );
                                                    });
                                            }
                                            AppTab::Soundboard => {
                                                views::soundboard::show(ui, &mut self.state);
                                            }
                                            AppTab::Voices => {
                                                views::voices::show(ui, &mut self.state);
                                            }
                                        }
                                    });
                            },
                        );

                        views::bottom_dock::show_inline(ui, &mut self.state);
                    });
            });

        self.state.theme_reveal.paint(ui.ctx());
    }
}
