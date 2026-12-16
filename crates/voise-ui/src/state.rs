use crate::anim::{ThemeReveal, ease_out_cubic};
use crate::theme::{ThemeTokens, apply_theme};
use crate::views::soundboard::SoundboardState;
use crossbeam_channel::{Receiver, Sender};
use egui::{Context, Pos2};
use std::sync::Arc;
use std::time::{Duration, Instant};
use voise_core::{
    AtomicTelemetry, DenoiserEngine, DeviceInventory, EngineCommand, EngineEvent, KeyCombo,
    ModelLoadState, PresetId, RouteStatus, ShortcutAction, ThemeMode, VoiceId, VoiseConfig,
};

pub const DIAG_SECS: f32 = 10.0;
const DIAG_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Debug, Clone)]
pub enum HostUiSync {
    SetEnginePower(bool),
    SetMuted(bool),
    SetPttActive(bool),
    SetHearMyself(bool),
    SetNoiseReductionEnabled(bool),
    SetDenoiserEngine(DenoiserEngine),
    SetPreset(PresetId),
    SetVoice(VoiceId),
    ForceQuit,
}

#[allow(clippy::large_enum_variant)]
pub enum UiOutboundAction {
    Engine(EngineCommand),
    SaveConfig(VoiseConfig),
    SetRecordingShortcut(bool),
    SetLaunchAtStartup(bool),
    RequestHideToTray,
    RequestQuit,
    RefreshStats,
    RenameVirtualMic { endpoint_id: String },
    StartDiagnosticCapture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Audio,
    General,
    Shortcuts,
    Soundboard,
    Voices,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioMode {
    Basic,
    Mixer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Audio,
    General,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutsSubTab {
    System,
    MyShortcuts,
}

pub struct UiState {
    pub config: VoiseConfig,
    pub last_saved_config: VoiseConfig,
    pub pending_save_since: Option<Instant>,
    pub telemetry: Arc<AtomicTelemetry>,
    pub outbound_tx: Sender<UiOutboundAction>,
    pub event_rx: Receiver<EngineEvent>,
    pub recorded_combo_rx: Receiver<KeyCombo>,
    pub active_tab: AppTab,
    pub audio_mode: AudioMode,
    pub settings_tab: SettingsTab,
    pub shortcuts_sub_tab: ShortcutsSubTab,
    pub inventory: DeviceInventory,
    pub route_status: RouteStatus,
    pub df_load_state: ModelLoadState,
    pub connected_apps: Vec<String>,
    pub raw_fallback_notice: Option<String>,
    pub diag_started: Option<Instant>,
    pub diag_last_result: Option<(String, Instant)>,
    pub diag_failed: bool,
    pub muted: bool,
    pub ptt_active: bool,
    pub hear_myself: bool,
    pub recording_action: Option<ShortcutAction>,
    pub recording_sound: Option<String>,
    pub recording_voice: Option<VoiceId>,
    pub soundboard: SoundboardState,
    pub shortcut_conflict_notice: Option<String>,
    pub meter_peak_hold: f32,
    pub meter_last_frame: Instant,
    pub content_anim_start: Instant,
    pub tokens: ThemeTokens,
    pub theme_reveal: ThemeReveal,
}

impl UiState {
    pub fn new(
        initial_config: VoiseConfig,
        telemetry: Arc<AtomicTelemetry>,
        outbound_tx: Sender<UiOutboundAction>,
        event_rx: Receiver<EngineEvent>,
        recorded_combo_rx: Receiver<KeyCombo>,
        tokens: ThemeTokens,
    ) -> Self {
        Self {
            last_saved_config: initial_config.clone(),
            config: initial_config,
            pending_save_since: None,
            telemetry,
            outbound_tx,
            event_rx,
            recorded_combo_rx,
            active_tab: AppTab::Audio,
            audio_mode: AudioMode::Basic,
            settings_tab: SettingsTab::Audio,
            shortcuts_sub_tab: ShortcutsSubTab::System,
            inventory: DeviceInventory::default(),
            route_status: RouteStatus::Reconnecting,
            df_load_state: ModelLoadState::Unloaded,
            connected_apps: Vec::new(),
            raw_fallback_notice: None,
            diag_started: None,
            diag_last_result: None,
            diag_failed: false,
            muted: false,
            ptt_active: false,
            hear_myself: false,
            recording_action: None,
            recording_sound: None,
            recording_voice: None,
            soundboard: SoundboardState::default(),
            shortcut_conflict_notice: None,
            meter_peak_hold: 0.0,
            meter_last_frame: Instant::now(),
            content_anim_start: Instant::now() - Duration::from_secs(1),
            tokens,
            theme_reveal: ThemeReveal::default(),
        }
    }

    pub fn switch_tab(&mut self, tab: AppTab) {
        if self.active_tab != tab {
            self.set_recording_action(None);
            self.set_recording_sound(None);
            self.set_recording_voice(None);
            self.active_tab = tab;
            self.content_anim_start = Instant::now();
        }
    }

    pub fn trigger_content_anim(&mut self) {
        self.content_anim_start = Instant::now();
    }

    pub fn content_fade_opacity(&self) -> f32 {
        let elapsed = self.content_anim_start.elapsed().as_secs_f32();
        ease_out_cubic(elapsed / 0.22)
    }

    pub fn start_diagnostic(&mut self) {
        self.diag_started = Some(Instant::now());
        self.diag_last_result = None;
        self.diag_failed = false;
        self.send_action(UiOutboundAction::StartDiagnosticCapture);
    }

    pub fn expire_diagnostic(&mut self) {
        if let Some(started) = self.diag_started
            && started.elapsed() >= DIAG_TIMEOUT
        {
            self.diag_started = None;
            self.diag_failed = true;
        }
    }

    pub fn send_action(&self, action: UiOutboundAction) {
        let _ = self.outbound_tx.try_send(action);
    }

    pub fn send_engine(&self, cmd: EngineCommand) {
        self.send_action(UiOutboundAction::Engine(cmd));
    }

    pub fn mark_config_dirty(&mut self) {
        self.pending_save_since = Some(Instant::now());
    }

    pub fn flush_debounced_save(&mut self) {
        if let Some(since) = self.pending_save_since
            && since.elapsed() >= Duration::from_millis(300)
        {
            self.pending_save_since = None;
            if self.config != self.last_saved_config {
                self.last_saved_config = self.config.clone();
                self.send_action(UiOutboundAction::SaveConfig(self.config.clone()));
            }
        }
    }

    pub fn request_theme_toggle(&mut self, ctx: &Context, origin: Pos2) {
        self.theme_reveal.request(ctx, origin);
    }

    pub fn apply_pending_theme_toggle(&mut self, ctx: &Context) {
        if self.theme_reveal.take_snapshot(ctx) {
            self.toggle_theme(ctx);
        }
    }

    pub fn toggle_theme(&mut self, ctx: &Context) {
        self.config.theme = match self.config.theme {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        };
        self.tokens = apply_theme(ctx, self.config.theme);
        self.mark_config_dirty();
    }

    pub fn is_recording_shortcut(&self) -> bool {
        self.recording_action.is_some()
            || self.recording_sound.is_some()
            || self.recording_voice.is_some()
    }

    pub fn set_recording_voice(&mut self, voice: Option<VoiceId>) {
        let was_recording = self.is_recording_shortcut();
        if voice.is_some() {
            self.recording_action = None;
            self.recording_sound = None;
        }
        self.recording_voice = voice;
        let now_recording = self.is_recording_shortcut();
        if was_recording != now_recording {
            self.send_action(UiOutboundAction::SetRecordingShortcut(now_recording));
        }
    }

    pub fn set_recording_action(&mut self, action: Option<ShortcutAction>) {
        let was_recording = self.is_recording_shortcut();
        if action.is_some() {
            self.recording_sound = None;
            self.recording_voice = None;
        }
        self.recording_action = action;
        let now_recording = self.is_recording_shortcut();
        if was_recording != now_recording {
            self.send_action(UiOutboundAction::SetRecordingShortcut(now_recording));
        }
    }

    pub fn set_recording_sound(&mut self, sound_id: Option<String>) {
        let was_recording = self.is_recording_shortcut();
        if sound_id.is_some() {
            self.recording_action = None;
            self.recording_voice = None;
        }
        self.recording_sound = sound_id;
        let now_recording = self.is_recording_shortcut();
        if was_recording != now_recording {
            self.send_action(UiOutboundAction::SetRecordingShortcut(now_recording));
        }
    }

    pub fn send_sound_defs(&self) {
        let defs = match VoiseConfig::sounds_dir() {
            Some(dir) => self
                .config
                .soundboard
                .iter()
                .map(|entry| entry.to_def(&dir))
                .collect(),
            None => Vec::new(),
        };
        self.send_engine(EngineCommand::SetSounds(defs));
    }

    pub fn apply_recorded_combo(&mut self, combo: KeyCombo) {
        if let Some(voice) = self.recording_voice {
            let displaced_action = self.config.shortcuts.action_with_combo(combo);
            let displaced_sound = self
                .config
                .shortcuts
                .sound_with_combo(combo)
                .map(str::to_owned);
            let displaced_voice = self
                .config
                .shortcuts
                .voice_with_combo(combo)
                .filter(|other| *other != voice);
            self.config.shortcuts.set_voice_binding(voice, combo);
            self.shortcut_conflict_notice = if let Some(action) = displaced_action {
                Some(format!(
                    "{} was reassigned from {} to {}.",
                    combo.display_string(),
                    action.display_label(),
                    voice.display_name()
                ))
            } else if let Some(other) = displaced_voice {
                Some(format!(
                    "{} was reassigned from {} to {}.",
                    combo.display_string(),
                    other.display_name(),
                    voice.display_name()
                ))
            } else {
                displaced_sound.map(|other| {
                    let name = self
                        .config
                        .soundboard
                        .iter()
                        .find(|entry| entry.id == other)
                        .map_or("a sound", |entry| entry.name.as_str());
                    format!(
                        "{} was reassigned from {} to {}.",
                        combo.display_string(),
                        name,
                        voice.display_name()
                    )
                })
            };
            if displaced_action == Some(ShortcutAction::PushToTalk) {
                self.send_engine(EngineCommand::SetPushToTalkMode {
                    enabled: self.config.shortcuts.ptt_combo().is_some(),
                    release_delay_ms: self.config.shortcuts.ptt_release_delay_ms,
                });
            }
            self.set_recording_voice(None);
            self.mark_config_dirty();
            return;
        }
        if let Some(sound_id) = self.recording_sound.clone() {
            let displaced_action = self.config.shortcuts.action_with_combo(combo);
            let displaced_sound = self
                .config
                .shortcuts
                .sound_with_combo(combo)
                .filter(|id| *id != sound_id)
                .map(str::to_owned);
            self.config.shortcuts.set_sound_binding(&sound_id, combo);
            self.shortcut_conflict_notice = if let Some(action) = displaced_action {
                Some(format!(
                    "{} was reassigned from {} to a sound.",
                    combo.display_string(),
                    action.display_label()
                ))
            } else {
                displaced_sound.map(|other| {
                    let name = self
                        .config
                        .soundboard
                        .iter()
                        .find(|entry| entry.id == other)
                        .map_or("another sound", |entry| entry.name.as_str());
                    format!(
                        "{} was reassigned from {} to this sound.",
                        combo.display_string(),
                        name
                    )
                })
            };
            if displaced_action == Some(ShortcutAction::PushToTalk) {
                self.send_engine(EngineCommand::SetPushToTalkMode {
                    enabled: self.config.shortcuts.ptt_combo().is_some(),
                    release_delay_ms: self.config.shortcuts.ptt_release_delay_ms,
                });
            }
            self.set_recording_sound(None);
            self.mark_config_dirty();
            return;
        }
        let Some(target) = self.recording_action else {
            return;
        };
        let displaced = self.config.shortcuts.set_binding(target, combo);
        if let Some(prev_action) = displaced {
            self.shortcut_conflict_notice = Some(format!(
                "{} was reassigned from {} to {}.",
                combo.display_string(),
                prev_action.display_label(),
                target.display_label()
            ));
        } else {
            self.shortcut_conflict_notice = None;
        }
        self.set_recording_action(None);
        if target == ShortcutAction::PushToTalk {
            self.send_engine(EngineCommand::SetPushToTalkMode {
                enabled: self.config.shortcuts.ptt_combo().is_some(),
                release_delay_ms: self.config.shortcuts.ptt_release_delay_ms,
            });
        }
        self.mark_config_dirty();
    }

    pub fn poll_channels(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                EngineEvent::DevicesUpdated(inv) => {
                    self.inventory = inv;
                    let replacement = self
                        .inventory
                        .stale_virtual_sink_replacement(
                            self.config.virtual_device_id.as_deref(),
                            self.config.virtual_sink_explicit,
                        )
                        .map(|d| d.id.clone());
                    if let Some(id) = replacement {
                        self.config.virtual_device_id = Some(id);
                        self.mark_config_dirty();
                    }
                }
                EngineEvent::RouteStatusChanged(status) => {
                    self.route_status = status;
                }
                EngineEvent::DeepFilterLoadState(load_state) => {
                    self.df_load_state = load_state;
                }
                EngineEvent::ConnectedAppsChanged(apps) => {
                    self.connected_apps = apps;
                }
                EngineEvent::RawModeFallbackNotice(msg) => {
                    self.raw_fallback_notice = Some(msg);
                }
                EngineEvent::DiagnosticFinished(msg) => {
                    self.diag_started = None;
                    self.diag_failed = false;
                    self.diag_last_result = Some((msg, Instant::now()));
                }
                EngineEvent::SoundError { id, message } => {
                    self.soundboard.errors.insert(id, message);
                }
                EngineEvent::DenoiserFallback { from, to, .. } => {
                    self.config.denoiser_engine = to;
                    self.mark_config_dirty();
                    self.raw_fallback_notice = Some(format!(
                        "{} was too heavy for this CPU, switched to {}.",
                        from.display_name(),
                        to.display_name()
                    ));
                }
            }
        }

        while let Ok(combo) = self.recorded_combo_rx.try_recv() {
            if self.is_recording_shortcut() {
                self.apply_recorded_combo(combo);
            }
        }
    }

    pub fn talking_through_mute(&self) -> bool {
        self.muted && self.ptt_active && self.config.ptt_overrides_mute
    }

    pub fn shown_muted(&self) -> bool {
        self.muted && !self.talking_through_mute()
    }

    pub fn apply_host_sync(&mut self, msg: HostUiSync) -> bool {
        match msg {
            HostUiSync::SetEnginePower(power) => {
                self.config.engine_power = power;
                self.last_saved_config.engine_power = power;
            }
            HostUiSync::SetMuted(muted) => {
                self.muted = muted;
            }
            HostUiSync::SetPttActive(active) => {
                self.ptt_active = active;
            }
            HostUiSync::SetHearMyself(enabled) => {
                self.hear_myself = enabled;
            }
            HostUiSync::SetNoiseReductionEnabled(enabled) => {
                self.config.noise_reduction_enabled = enabled;
                self.last_saved_config.noise_reduction_enabled = enabled;
            }
            HostUiSync::SetDenoiserEngine(engine) => {
                self.config.denoiser_engine = engine;
                self.last_saved_config.denoiser_engine = engine;
            }
            HostUiSync::SetPreset(preset) => {
                self.config.active_preset = preset;
                self.last_saved_config.active_preset = preset;
            }
            HostUiSync::SetVoice(voice) => {
                self.config.set_active_voice(voice);
                self.last_saved_config.set_active_voice(voice);
            }
            HostUiSync::ForceQuit => {
                return true;
            }
        }
        false
    }
}
