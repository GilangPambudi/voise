use crate::voices::VoiceId;
use serde::{Deserialize, Serialize};

pub const OVERLAY_OFFSET_LIMIT: i32 = 300;
pub const OVERLAY_EDGE_MARGIN: i32 = 16;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayAnchor {
    TopLeft,
    TopCenter,
    #[default]
    TopRight,
    MiddleLeft,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Start,
    Center,
    End,
}

impl OverlayAnchor {
    pub const ALL: [OverlayAnchor; 8] = [
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::MiddleLeft,
        Self::MiddleRight,
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::TopLeft => "Top left",
            Self::TopCenter => "Top center",
            Self::TopRight => "Top right",
            Self::MiddleLeft => "Middle left",
            Self::MiddleRight => "Middle right",
            Self::BottomLeft => "Bottom left",
            Self::BottomCenter => "Bottom center",
            Self::BottomRight => "Bottom right",
        }
    }

    pub fn grid_cell(self) -> (usize, usize) {
        match self {
            Self::TopLeft => (0, 0),
            Self::TopCenter => (0, 1),
            Self::TopRight => (0, 2),
            Self::MiddleLeft => (1, 0),
            Self::MiddleRight => (1, 2),
            Self::BottomLeft => (2, 0),
            Self::BottomCenter => (2, 1),
            Self::BottomRight => (2, 2),
        }
    }

    pub fn from_grid_cell(row: usize, col: usize) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|anchor| anchor.grid_cell() == (row, col))
    }

    fn axes(self) -> (Axis, Axis) {
        let (row, col) = self.grid_cell();
        let pick = |index: usize| match index {
            0 => Axis::Start,
            1 => Axis::Center,
            _ => Axis::End,
        };
        (pick(col), pick(row))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    pub enabled: bool,
    pub anchor: OverlayAnchor,
    pub offset_x: i32,
    pub offset_y: i32,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            anchor: OverlayAnchor::TopRight,
            offset_x: 0,
            offset_y: 0,
        }
    }
}

impl OverlayConfig {
    pub fn clamped(self) -> Self {
        Self {
            offset_x: self
                .offset_x
                .clamp(-OVERLAY_OFFSET_LIMIT, OVERLAY_OFFSET_LIMIT),
            offset_y: self
                .offset_y
                .clamp(-OVERLAY_OFFSET_LIMIT, OVERLAY_OFFSET_LIMIT),
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayView {
    pub muted: bool,
    pub voice: Option<VoiceId>,
    pub sound_playing: bool,
}

impl OverlayView {
    pub fn new(muted: bool, active_voice: VoiceId, sound_playing: bool) -> Self {
        Self {
            muted,
            voice: (!active_voice.is_clean()).then_some(active_voice),
            sound_playing,
        }
    }

    pub fn slot_count(self) -> usize {
        1 + usize::from(self.voice.is_some()) + usize::from(self.sound_playing)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub fn overlay_position(
    config: OverlayConfig,
    monitor: ScreenRect,
    size: (i32, i32),
    scale: f32,
) -> (i32, i32) {
    let config = config.clamped();
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let px = |value: i32| (value as f32 * scale).round() as i32;
    let margin = px(OVERLAY_EDGE_MARGIN);
    let (w, h) = (size.0.max(1), size.1.max(1));
    let (x_axis, y_axis) = config.anchor.axes();
    let place = |axis: Axis, start: i32, end: i32, len: i32| match axis {
        Axis::Start => start + margin,
        Axis::Center => start + (end - start - len) / 2,
        Axis::End => end - margin - len,
    };
    let x = place(x_axis, monitor.left, monitor.right, w) + px(config.offset_x);
    let y = place(y_axis, monitor.top, monitor.bottom, h) + px(config.offset_y);
    let max_x = (monitor.right - w).max(monitor.left);
    let max_y = (monitor.bottom - h).max(monitor.top);
    (x.clamp(monitor.left, max_x), y.clamp(monitor.top, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: ScreenRect = ScreenRect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    fn config(anchor: OverlayAnchor, offset_x: i32, offset_y: i32) -> OverlayConfig {
        OverlayConfig {
            enabled: true,
            anchor,
            offset_x,
            offset_y,
        }
    }

    #[test]
    fn eight_anchors_have_unique_cells_and_skip_the_centre() {
        let mut cells: Vec<_> = OverlayAnchor::ALL.iter().map(|a| a.grid_cell()).collect();
        cells.sort_unstable();
        cells.dedup();
        assert_eq!(cells.len(), 8);
        assert!(!cells.contains(&(1, 1)));
        assert_eq!(OverlayAnchor::from_grid_cell(1, 1), None);
        for anchor in OverlayAnchor::ALL {
            let (row, col) = anchor.grid_cell();
            assert_eq!(OverlayAnchor::from_grid_cell(row, col), Some(anchor));
        }
    }

    #[test]
    fn anchors_place_the_overlay_with_the_edge_margin() {
        let size = (100, 40);
        assert_eq!(
            overlay_position(config(OverlayAnchor::TopLeft, 0, 0), SCREEN, size, 1.0),
            (16, 16)
        );
        assert_eq!(
            overlay_position(config(OverlayAnchor::TopRight, 0, 0), SCREEN, size, 1.0),
            (1804, 16)
        );
        assert_eq!(
            overlay_position(config(OverlayAnchor::BottomCenter, 0, 0), SCREEN, size, 1.0),
            (910, 1024)
        );
        assert_eq!(
            overlay_position(config(OverlayAnchor::MiddleRight, 0, 0), SCREEN, size, 1.0),
            (1804, 520)
        );
    }

    #[test]
    fn offsets_scale_with_dpi_and_never_leave_the_screen() {
        let size = (100, 40);
        assert_eq!(
            overlay_position(config(OverlayAnchor::TopLeft, 20, 10), SCREEN, size, 1.5),
            (54, 39)
        );
        assert_eq!(
            overlay_position(config(OverlayAnchor::TopRight, 300, -300), SCREEN, size, 1.0),
            (1820, 0)
        );
    }

    #[test]
    fn positions_respect_a_monitor_that_is_not_at_the_origin() {
        let monitor = ScreenRect {
            left: -1280,
            top: 200,
            right: 0,
            bottom: 920,
        };
        assert_eq!(
            overlay_position(config(OverlayAnchor::BottomLeft, 0, 0), monitor, (60, 30), 1.0),
            (-1264, 874)
        );
    }

    #[test]
    fn view_hides_the_voice_slot_for_clean_mic() {
        let clean = OverlayView::new(false, VoiceId::Clean, false);
        assert_eq!(clean.voice, None);
        assert_eq!(clean.slot_count(), 1);
        let busy = OverlayView::new(true, VoiceId::Robot, true);
        assert_eq!(busy.voice, Some(VoiceId::Robot));
        assert_eq!(busy.slot_count(), 3);
    }

    #[test]
    fn offsets_are_clamped() {
        let cfg = config(OverlayAnchor::TopLeft, 5000, -5000).clamped();
        assert_eq!((cfg.offset_x, cfg.offset_y), (300, -300));
    }
}
