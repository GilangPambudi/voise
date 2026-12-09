#![forbid(unsafe_code)]

pub mod icons;
pub mod state;
pub mod theme;
pub mod views;
pub mod widgets;

pub use state::{HostUiSync, UiOutboundAction};
pub use theme::BundledFonts;

use crate::state::{AppTab, AudioMode, UiState};
use crate::theme::{apply_theme, configure_fonts, font_medium, font_semibold};
use crate::widgets::cards::segmented_control;
use crossbeam_channel::{Receiver, Sender};
use egui::{
    Align, CentralPanel, CornerRadius, CursorIcon, Frame, Layout, Margin, Rect, ScrollArea, Sense,
    Stroke, Ui, pos2, vec2,
};
use std::sync::Arc;
use std::time::Duration;
use voise_core::{
    AtomicTelemetry, EngineCommand, EngineEvent, KeyCombo, VoiseConfig,
};

pub struct VoiseUiApp {
    state: UiState,
    host_sync_rx: Option<Receiver<HostUiSync>>,
    force_quit: bool,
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
        }
    }

    pub fn with_host_sync(mut self, host_sync_rx: Receiver<HostUiSync>) -> Self {
        self.host_sync_rx = Some(host_sync_rx);
        self
    }

    fn draw_top_tabs(&mut self, ui: &mut Ui) {
        let tokens = self.state.tokens;
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 40.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                let tabs = [
                    (AppTab::Audio, "Audio"),
                    (AppTab::General, "General"),
                    (AppTab::Shortcuts, "Shortcuts"),
                ];

                for (tab, label) in tabs {
                    let active = self.state.active_tab == tab;
                    let (rect, resp) = ui.allocate_exact_size(
                        vec2(label.len() as f32 * 8.2 + 8.0, 36.0),
                        Sense::click(),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        self.state.active_tab = tab;
                    }
                    if ui.is_rect_visible(rect) {
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            label,
                            font_semibold(14.0),
                            if active || resp.hovered() {
                                tokens.fg
                            } else {
                                tokens.muted
                            },
                        );
                        if active {
                            let underline = Rect::from_min_max(
                                pos2(rect.left(), rect.bottom() - 2.0),
                                pos2(rect.right(), rect.bottom()),
                            );
                            ui.painter().rect_filled(
                                underline,
                                CornerRadius::same(1),
                                tokens.accent,
                            );
                        }
                    }
                }
            },
        );
        ui.separator();
    }

    fn draw_audio_mode_bar(&mut self, ui: &mut Ui) {
        let tokens = self.state.tokens;
        ui.horizontal(|ui| {
            segmented_control(
                ui,
                &tokens,
                &mut self.state.audio_mode,
                &[
                    (AudioMode::Basic, "Basic Mode"),
                    (AudioMode::Mixer, "Mixer Mode"),
                ],
                false,
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let reset_btn = egui::Button::new(
                    egui::RichText::new("Reset to default")
                        .font(font_medium(12.5))
                        .color(tokens.muted),
                )
                .fill(tokens.surface_2)
                .stroke(Stroke::new(1.0, tokens.border))
                .corner_radius(CornerRadius::same(8));
                let resp = ui.add(reset_btn);
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    self.state.config.reset_audio_defaults();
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

        if ui.input(|i| i.viewport().close_requested()) && !self.force_quit {
            if self.state.config.close_to_tray {
                ui.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.state.send_action(UiOutboundAction::RequestHideToTray);
            } else {
                self.state.send_action(UiOutboundAction::RequestQuit);
            }
        }

        let minimized = ui.input(|i| i.viewport().minimized).unwrap_or(false);
        if !minimized {
            ui.request_repaint_after(Duration::from_millis(33));
        }

        views::titlebar::show(ui, &mut self.state);
        views::sidebar::show(ui, &mut self.state);
        views::right_panel::show(ui, &mut self.state);
        views::bottom_dock::show(ui, &mut self.state);

        let tokens = self.state.tokens;
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(tokens.bg)
                    .inner_margin(Margin::symmetric(20, 14)),
            )
            .show(ui, |ui| {
                self.draw_top_tabs(ui);
                ui.add_space(12.0);

                match self.state.active_tab {
                    AppTab::Audio => {
                        self.draw_audio_mode_bar(ui);
                        ui.add_space(14.0);
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| match self.state.audio_mode {
                                AudioMode::Basic => views::basic_mode::show(ui, &mut self.state),
                                AudioMode::Mixer => views::mixer_mode::show(ui, &mut self.state),
                            });
                    }
                    AppTab::General => {
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                views::general_tab::show(ui, &mut self.state);
                            });
                    }
                    AppTab::Shortcuts => {
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                views::shortcuts_tab::show(ui, &mut self.state);
                            });
                    }
                }
            });
    }
}
