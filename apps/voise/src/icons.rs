pub use crate::pixel_v::{TrayIconVisual, render_pixel_v_rgba};

pub fn window_icon_data() -> egui::IconData {
    egui::IconData {
        rgba: render_pixel_v_rgba(64, TrayIconVisual::Active),
        width: 64,
        height: 64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_v_rgba_has_expected_dimensions_and_colors() {
        let active = render_pixel_v_rgba(32, TrayIconVisual::Active);
        assert_eq!(active.len(), 32 * 32 * 4);
        assert_eq!(active[3], 0);
        let center_idx = (16 * 32 + 16) * 4;
        assert_eq!(active[center_idx + 3], 255);

        let muted = render_pixel_v_rgba(32, TrayIconVisual::Muted);
        let bypassed = render_pixel_v_rgba(32, TrayIconVisual::Bypassed);
        assert_ne!(active, muted);
        assert_ne!(muted, bypassed);
    }

    #[test]
    fn pixel_v_rgba_antialiases_rounded_corners() {
        let active = render_pixel_v_rgba(64, TrayIconVisual::Active);
        let has_partial_alpha = active
            .iter()
            .skip(3)
            .step_by(4)
            .any(|&alpha| alpha > 0 && alpha < 255);
        assert!(has_partial_alpha);
    }
}
