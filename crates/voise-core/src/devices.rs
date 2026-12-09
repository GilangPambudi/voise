use serde::{Deserialize, Serialize};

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

    fn is_multichannel_cable_name(name: &str) -> bool {
        name.to_ascii_lowercase().contains("16 ch")
    }

    pub fn is_virtual_cable_render_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("cable input") || lower.contains("vb-audio virtual cable")
    }

    pub fn is_virtual_loopback_capture_name(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.contains("cable output")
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

    pub fn default_monitor_render(&self) -> Option<&AudioDeviceInfo> {
        self.render
            .iter()
            .find(|d| d.is_default && !Self::is_virtual_cable_render_name(&d.name))
            .or_else(|| {
                self.render
                    .iter()
                    .find(|d| !Self::is_virtual_cable_render_name(&d.name))
            })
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
            is_default: false,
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
