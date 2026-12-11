use serde::{Deserialize, Serialize};

pub const VOISE_MICROPHONE_NAME: &str = "Voise Microphone";
const VOISE_MICROPHONE_NAME_LOWER: &str = "voise microphone";
pub const VOISE_VIRTUAL_OUTPUT_ID: &str = "voise.virtual-microphone";
pub const VOISE_VIRTUAL_OUTPUT_NAME: &str = VOISE_MICROPHONE_NAME;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    Capture,
    Render,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub sample_rate: u32,
    pub channels: u16,
    pub is_default: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInventory {
    pub capture: Vec<AudioDeviceInfo>,
    pub render: Vec<AudioDeviceInfo>,
}

impl DeviceInventory {
    pub fn detect_virtual_sink(&self) -> Option<&AudioDeviceInfo> {
        let mut candidates = self
            .render
            .iter()
            .filter(|dev| Self::is_virtual_cable_render_name(&dev.name));
        let first = candidates.next()?;
        if !Self::is_multichannel_cable_name(&first.name) {
            return Some(first);
        }
        candidates
            .find(|dev| !Self::is_multichannel_cable_name(&dev.name))
            .or(Some(first))
    }

    pub fn resolve_virtual_sink(
        &self,
        configured_id: Option<&str>,
        explicit: bool,
    ) -> Option<&AudioDeviceInfo> {
        let configured = configured_id.and_then(|id| self.find_render(id));
        match configured {
            Some(dev) if !explicit && Self::is_multichannel_cable_name(&dev.name) => {
                match self.detect_virtual_sink() {
                    Some(best) if !Self::is_multichannel_cable_name(&best.name) => Some(best),
                    _ => Some(dev),
                }
            }
            Some(dev) => Some(dev),
            None => self.detect_virtual_sink(),
        }
    }

    pub fn stale_virtual_sink_replacement(
        &self,
        configured_id: Option<&str>,
        explicit: bool,
    ) -> Option<&AudioDeviceInfo> {
        let id = configured_id?;
        self.find_render(id)?;
        let resolved = self.resolve_virtual_sink(Some(id), explicit)?;
        (resolved.id != id).then_some(resolved)
    }

    fn is_multichannel_cable_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("16 ch") || lower.contains("16ch")
    }

    pub fn is_virtual_cable_render_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("cable input")
            || lower.contains("vb-audio virtual cable")
            || lower.contains(VOISE_MICROPHONE_NAME_LOWER)
    }

    pub fn is_virtual_loopback_capture_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("cable output")
            || lower.contains("vb-audio virtual cable")
            || lower.contains(VOISE_MICROPHONE_NAME_LOWER)
    }

    pub fn is_voise_microphone_name(name: &str) -> bool {
        name.to_ascii_lowercase()
            .starts_with(VOISE_MICROPHONE_NAME_LOWER)
    }

    pub fn find_virtual_loopback_capture(&self) -> Option<&AudioDeviceInfo> {
        self.capture
            .iter()
            .find(|d| Self::is_virtual_loopback_capture_name(&d.name))
    }

    pub fn is_third_party_virtual_capture_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("voicemod")
            || lower.contains("vb-audio")
            || lower.contains("virtual audio")
    }

    pub fn is_loopback_conflict(&self, capture_id: &str, virtual_render_id: &str) -> bool {
        let capture = self.capture.iter().find(|d| d.id == capture_id);
        let render = self.render.iter().find(|d| d.id == virtual_render_id);
        match (capture, render) {
            (Some(cap), Some(ren)) => {
                Self::is_virtual_loopback_capture_name(&cap.name)
                    && Self::is_virtual_cable_render_name(&ren.name)
            }
            _ => false,
        }
    }

    pub fn find_capture(&self, id: &str) -> Option<&AudioDeviceInfo> {
        self.capture.iter().find(|d| d.id == id)
    }

    pub fn find_render(&self, id: &str) -> Option<&AudioDeviceInfo> {
        self.render.iter().find(|d| d.id == id)
    }

    pub fn default_physical_capture(&self) -> Option<&AudioDeviceInfo> {
        let is_preferred_physical = |d: &&AudioDeviceInfo| {
            !Self::is_virtual_loopback_capture_name(&d.name)
                && !Self::is_third_party_virtual_capture_name(&d.name)
        };
        self.capture
            .iter()
            .find(|d| d.is_default && is_preferred_physical(d))
            .or_else(|| self.capture.iter().find(is_preferred_physical))
            .or_else(|| {
                self.capture
                    .iter()
                    .find(|d| !Self::is_virtual_loopback_capture_name(&d.name))
            })
    }

    pub fn is_builtin_speaker_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("speaker") && !lower.contains("headphone")
    }

    pub fn is_headphone_like_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("headphone") || lower.contains("headset")
    }

    pub fn voice_monitor_allowed(device_name: &str, explicitly_chosen: bool) -> bool {
        explicitly_chosen || !Self::is_builtin_speaker_name(device_name)
    }

    pub fn default_monitor_render(&self) -> Option<&AudioDeviceInfo> {
        let is_real = |d: &&AudioDeviceInfo| !Self::is_virtual_cable_render_name(&d.name);
        self.render
            .iter()
            .find(|d| d.is_default && is_real(d))
            .or_else(|| {
                self.render
                    .iter()
                    .filter(is_real)
                    .find(|d| Self::is_headphone_like_name(&d.name))
            })
            .or_else(|| self.render.iter().find(is_real))
    }

    pub fn resolve_monitor(&self, configured_id: Option<&str>) -> Option<&AudioDeviceInfo> {
        match configured_id {
            Some(id) => self.find_render(id),
            None => self.default_monitor_render(),
        }
    }

    pub fn resolve_capture(&self, configured_id: Option<&str>) -> Option<&AudioDeviceInfo> {
        match configured_id {
            Some(id) => self.find_capture(id),
            None => self.default_physical_capture(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RouteStatus {
    Active,
    #[default]
    Reconnecting,
    VirtualCableMissing,
    LoopbackBlocked,
    DeviceError(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelLoadState {
    #[default]
    Unloaded,
    Loading,
    Ready,
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_inventory() -> DeviceInventory {
        DeviceInventory {
            capture: vec![
                AudioDeviceInfo {
                    id: "cap-kiip".into(),
                    name: "Microphone (KiiP M9)".into(),
                    kind: DeviceKind::Capture,
                    sample_rate: 48_000,
                    channels: 2,
                    is_default: false,
                },
                AudioDeviceInfo {
                    id: "cap-vbc".into(),
                    name: "CABLE Output (VB-Audio Virtual Cable)".into(),
                    kind: DeviceKind::Capture,
                    sample_rate: 48_000,
                    channels: 2,
                    is_default: true,
                },
            ],
            render: vec![
                AudioDeviceInfo {
                    id: "ren-hp".into(),
                    name: "Headphones (Realtek(R) Audio)".into(),
                    kind: DeviceKind::Render,
                    sample_rate: 48_000,
                    channels: 2,
                    is_default: true,
                },
                AudioDeviceInfo {
                    id: "ren-vbc".into(),
                    name: "CABLE Input (VB-Audio Virtual Cable)".into(),
                    kind: DeviceKind::Render,
                    sample_rate: 48_000,
                    channels: 2,
                    is_default: false,
                },
            ],
        }
    }

    #[test]
    fn detects_virtual_cable_and_blocks_loopback() {
        let inv = sample_inventory();
        assert_eq!(
            inv.detect_virtual_sink().map(|d| d.id.as_str()),
            Some("ren-vbc")
        );
        assert!(inv.is_loopback_conflict("cap-vbc", "ren-vbc"));
        assert!(!inv.is_loopback_conflict("cap-kiip", "ren-vbc"));
        assert_eq!(
            inv.default_physical_capture().map(|d| d.id.as_str()),
            Some("cap-kiip")
        );
        assert_eq!(
            inv.default_monitor_render().map(|d| d.id.as_str()),
            Some("ren-hp")
        );
    }

    #[test]
    fn detects_driver_pack_cable_and_prefers_two_channel_endpoint() {
        let render = |id: &str, name: &str, channels: u16| AudioDeviceInfo {
            id: id.into(),
            name: name.into(),
            kind: DeviceKind::Render,
            sample_rate: 48_000,
            channels,
            is_default: id == "hp",
        };
        let inv = DeviceInventory {
            capture: vec![],
            render: vec![
                render("hp", "Headphones (Realtek(R) Audio)", 2),
                render("c16", "CABLE In 16 Ch (VB-Audio Virtual Cable)", 16),
                render("c2", "Speakers (VB-Audio Virtual Cable)", 2),
            ],
        };
        assert_eq!(inv.detect_virtual_sink().map(|d| d.id.as_str()), Some("c2"));
        assert_eq!(
            inv.default_monitor_render().map(|d| d.id.as_str()),
            Some("hp")
        );

        let only16 = DeviceInventory {
            capture: vec![],
            render: vec![render("c16", "CABLE In 16 Ch (VB-Audio Virtual Cable)", 16)],
        };
        assert_eq!(
            only16.detect_virtual_sink().map(|d| d.id.as_str()),
            Some("c16")
        );

        let legacy = DeviceInventory {
            capture: vec![],
            render: vec![render("old", "CABLE Input (VB-Audio Virtual Cable)", 2)],
        };
        assert_eq!(
            legacy.detect_virtual_sink().map(|d| d.id.as_str()),
            Some("old")
        );
    }

    fn cable_pair_inventory() -> DeviceInventory {
        DeviceInventory {
            capture: vec![],
            render: vec![
                render_dev("hp", "Headphones (Realtek(R) Audio)", true),
                render_dev("c16", "CABLE In 16ch (VB-Audio Virtual Cable)", false),
                render_dev("c2", "CABLE Input (VB-Audio Virtual Cable)", false),
            ],
        }
    }

    #[test]
    fn stale_multichannel_sink_is_replaced_by_two_channel_cable() {
        let inv = cable_pair_inventory();
        assert_eq!(
            inv.resolve_virtual_sink(Some("c16"), false)
                .map(|d| d.id.as_str()),
            Some("c2")
        );
        assert_eq!(
            inv.stale_virtual_sink_replacement(Some("c16"), false)
                .map(|d| d.id.as_str()),
            Some("c2")
        );
    }

    #[test]
    fn explicit_multichannel_sink_is_kept() {
        let inv = cable_pair_inventory();
        assert_eq!(
            inv.resolve_virtual_sink(Some("c16"), true)
                .map(|d| d.id.as_str()),
            Some("c16")
        );
        assert!(inv.stale_virtual_sink_replacement(Some("c16"), true).is_none());
    }

    #[test]
    fn multichannel_sink_stays_when_no_two_channel_cable_exists() {
        let inv = DeviceInventory {
            capture: vec![],
            render: vec![render_dev("c16", "CABLE In 16 Ch (VB-Audio Virtual Cable)", false)],
        };
        assert_eq!(
            inv.resolve_virtual_sink(Some("c16"), false)
                .map(|d| d.id.as_str()),
            Some("c16")
        );
        assert!(inv.stale_virtual_sink_replacement(Some("c16"), false).is_none());
    }

    #[test]
    fn virtual_sink_resolution_handles_two_channel_missing_and_auto() {
        let inv = cable_pair_inventory();
        assert_eq!(
            inv.resolve_virtual_sink(Some("c2"), false)
                .map(|d| d.id.as_str()),
            Some("c2")
        );
        assert!(inv.stale_virtual_sink_replacement(Some("c2"), false).is_none());
        assert_eq!(
            inv.resolve_virtual_sink(None, false).map(|d| d.id.as_str()),
            Some("c2")
        );
        assert_eq!(
            inv.resolve_virtual_sink(Some("gone"), false)
                .map(|d| d.id.as_str()),
            Some("c2")
        );
        assert!(inv.stale_virtual_sink_replacement(Some("gone"), false).is_none());
        assert!(inv.stale_virtual_sink_replacement(None, false).is_none());
    }

    #[test]
    fn renamed_cable_capture_is_still_loopback_and_never_physical() {
        let mut inv = sample_inventory();
        inv.capture[1].name = "Voise Microphone (VB-Audio Virtual Cable)".into();
        assert!(DeviceInventory::is_virtual_loopback_capture_name(
            &inv.capture[1].name
        ));
        assert!(DeviceInventory::is_voise_microphone_name(
            &inv.capture[1].name
        ));
        assert!(!DeviceInventory::is_voise_microphone_name(
            "CABLE Output (VB-Audio Virtual Cable)"
        ));
        assert_eq!(
            inv.find_virtual_loopback_capture().map(|d| d.id.as_str()),
            Some("cap-vbc")
        );
        assert!(inv.is_loopback_conflict("cap-vbc", "ren-vbc"));
        assert!(!inv.is_loopback_conflict("cap-kiip", "ren-vbc"));
        assert_eq!(
            inv.default_physical_capture().map(|d| d.id.as_str()),
            Some("cap-kiip")
        );
    }

    #[test]
    fn renamed_cable_capture_does_not_disturb_render_detection() {
        let mut inv = sample_inventory();
        inv.capture[1].name = "Voise Microphone (VB-Audio Virtual Cable)".into();
        assert_eq!(
            inv.detect_virtual_sink().map(|d| d.id.as_str()),
            Some("ren-vbc")
        );
        assert_eq!(
            inv.default_monitor_render().map(|d| d.id.as_str()),
            Some("ren-hp")
        );
    }

    fn render_dev(id: &str, name: &str, is_default: bool) -> AudioDeviceInfo {
        AudioDeviceInfo {
            id: id.into(),
            name: name.into(),
            kind: DeviceKind::Render,
            sample_rate: 48_000,
            channels: 2,
            is_default,
        }
    }

    #[test]
    fn builtin_speaker_name_detection() {
        assert!(DeviceInventory::is_builtin_speaker_name("Speakers (Realtek(R) Audio)"));
        assert!(DeviceInventory::is_builtin_speaker_name("Speaker (Realtek High Definition Audio)"));
        assert!(!DeviceInventory::is_builtin_speaker_name("Headphones (Realtek(R) Audio)"));
        assert!(!DeviceInventory::is_builtin_speaker_name("Speaker Headphone (Realtek)"));
        assert!(!DeviceInventory::is_builtin_speaker_name("Headset (WH-1000XM4)"));
    }

    #[test]
    fn monitor_default_follows_default_device_including_speakers() {
        let inv = DeviceInventory {
            capture: vec![],
            render: vec![
                render_dev("spk", "Speakers (Realtek(R) Audio)", true),
                render_dev("hp", "Headphones (USB)", false),
            ],
        };
        assert_eq!(
            inv.default_monitor_render().map(|d| d.id.as_str()),
            Some("spk")
        );
        assert_eq!(inv.resolve_monitor(None).map(|d| d.id.as_str()), Some("spk"));

        let speakers_only = DeviceInventory {
            capture: vec![],
            render: vec![render_dev("spk", "Speakers (Realtek(R) Audio)", true)],
        };
        assert_eq!(
            speakers_only.default_monitor_render().map(|d| d.id.as_str()),
            Some("spk")
        );
    }

    #[test]
    fn monitor_default_on_cable_picks_real_device_preferring_headphones() {
        let inv = DeviceInventory {
            capture: vec![],
            render: vec![
                render_dev("cable", "CABLE Input (VB-Audio Virtual Cable)", true),
                render_dev("spk", "Speakers (Realtek(R) Audio)", false),
                render_dev("hp", "Headset (WH-1000XM4)", false),
            ],
        };
        assert_eq!(
            inv.default_monitor_render().map(|d| d.id.as_str()),
            Some("hp")
        );

        let no_headphones = DeviceInventory {
            capture: vec![],
            render: vec![
                render_dev("cable", "CABLE Input (VB-Audio Virtual Cable)", true),
                render_dev("spk", "Speakers (Realtek(R) Audio)", false),
                render_dev("hdmi", "LG HDR (NVIDIA High Definition Audio)", false),
            ],
        };
        assert_eq!(
            no_headphones.default_monitor_render().map(|d| d.id.as_str()),
            Some("spk")
        );

        let no_default = DeviceInventory {
            capture: vec![],
            render: vec![render_dev("hp", "Headphones (USB)", false)],
        };
        assert_eq!(
            no_default.default_monitor_render().map(|d| d.id.as_str()),
            Some("hp")
        );
    }

    #[test]
    fn monitor_default_is_none_when_only_cables_exist() {
        let inv = DeviceInventory {
            capture: vec![],
            render: vec![
                render_dev("c2", "CABLE Input (VB-Audio Virtual Cable)", true),
                render_dev("c16", "CABLE In 16 Ch (VB-Audio Virtual Cable)", false),
            ],
        };
        assert!(inv.default_monitor_render().is_none());
        assert!(inv.resolve_monitor(None).is_none());
        assert!(DeviceInventory::default().default_monitor_render().is_none());
    }

    #[test]
    fn voice_monitor_decision_blocks_only_auto_speakers() {
        assert!(!DeviceInventory::voice_monitor_allowed(
            "Speakers (Realtek(R) Audio)",
            false
        ));
        assert!(DeviceInventory::voice_monitor_allowed(
            "Speakers (Realtek(R) Audio)",
            true
        ));
        assert!(DeviceInventory::voice_monitor_allowed(
            "Headphones (Realtek(R) Audio)",
            false
        ));
        assert!(DeviceInventory::voice_monitor_allowed("Headset (WH-1000XM4)", false));
    }

    #[test]
    fn monitor_configured_missing_device_stays_off() {
        let inv = DeviceInventory {
            capture: vec![],
            render: vec![render_dev("hp-default", "Headphones (Realtek(R) Audio)", true)],
        };
        assert!(inv.resolve_monitor(Some("gone-usb")).is_none());
        assert_eq!(
            inv.resolve_monitor(Some("hp-default")).map(|d| d.id.as_str()),
            Some("hp-default")
        );
        assert_eq!(
            inv.resolve_monitor(None).map(|d| d.id.as_str()),
            Some("hp-default")
        );
    }

    #[test]
    fn capture_configured_missing_device_does_not_fall_back() {
        let inv = sample_inventory();
        assert!(inv.resolve_capture(Some("gone-mic")).is_none());
        assert_eq!(
            inv.resolve_capture(Some("cap-kiip")).map(|d| d.id.as_str()),
            Some("cap-kiip")
        );
        assert_eq!(
            inv.resolve_capture(None).map(|d| d.id.as_str()),
            Some("cap-kiip")
        );
    }

    #[test]
    fn prefers_real_mic_over_voicemod_virtual_mic() {
        let inv = DeviceInventory {
            capture: vec![
                AudioDeviceInfo {
                    id: "cap-vm".into(),
                    name: "Microphone (Voicemod Virtual Audio Device)".into(),
                    kind: DeviceKind::Capture,
                    sample_rate: 48_000,
                    channels: 2,
                    is_default: true,
                },
                AudioDeviceInfo {
                    id: "cap-kiip".into(),
                    name: "Microphone (KiiP M9)".into(),
                    kind: DeviceKind::Capture,
                    sample_rate: 48_000,
                    channels: 2,
                    is_default: false,
                },
            ],
            render: vec![],
        };
        assert_eq!(
            inv.default_physical_capture().map(|d| d.id.as_str()),
            Some("cap-kiip")
        );
    }
}
