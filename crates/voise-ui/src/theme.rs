use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke,
    TextStyle, Theme, Visuals, vec2,
};
use std::sync::Arc;
use voise_core::ThemeMode;

pub const FONT_MEDIUM: &str = "voise_medium";
pub const FONT_SEMIBOLD: &str = "voise_semibold";
pub const FONT_BOLD: &str = "voise_bold";
pub const FONT_MONO_MEDIUM: &str = "voise_mono_medium";

#[derive(Debug, Clone, Copy)]
pub struct BundledFonts {
    pub figtree_regular: &'static [u8],
    pub figtree_medium: &'static [u8],
    pub figtree_semibold: &'static [u8],
    pub figtree_bold: &'static [u8],
    pub jetbrains_mono_regular: &'static [u8],
    pub jetbrains_mono_medium: &'static [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeTokens {
    pub bg: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub surface_2: Color32,
    pub surface_hover: Color32,
    pub border: Color32,
    pub border_subtle: Color32,
    pub fg: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_fg: Color32,
    pub accent_soft: Color32,
    pub track: Color32,
    pub thumb: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub amber_soft: Color32,
    pub red: Color32,
    pub red_soft: Color32,
    pub meter_off: Color32,
    pub dock_shadow: Shadow,
}

impl ThemeTokens {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    pub fn dark() -> Self {
        Self {
            bg: Color32::from_rgb(9, 9, 11),
            sidebar: Color32::from_rgb(15, 15, 18),
            surface: Color32::from_rgb(23, 23, 28),
            surface_2: Color32::from_rgb(34, 34, 42),
            surface_hover: Color32::from_rgb(45, 45, 55),
            border: Color32::from_rgb(52, 52, 63),
            border_subtle: Color32::from_rgb(37, 37, 47),
            fg: Color32::from_rgb(250, 250, 250),
            muted: Color32::from_rgb(182, 182, 194),
            faint: Color32::from_rgb(119, 119, 133),
            accent: Color32::from_rgb(91, 140, 255),
            accent_fg: Color32::from_rgb(255, 255, 255),
            accent_soft: Color32::from_rgba_unmultiplied(91, 140, 255, 41),
            track: Color32::from_rgb(58, 58, 70),
            thumb: Color32::from_rgb(255, 255, 255),
            green: Color32::from_rgb(34, 197, 94),
            amber: Color32::from_rgb(245, 158, 11),
            amber_soft: Color32::from_rgba_unmultiplied(245, 158, 11, 36),
            red: Color32::from_rgb(239, 68, 68),
            red_soft: Color32::from_rgba_unmultiplied(239, 68, 68, 46),
            meter_off: Color32::from_rgb(44, 44, 54),
            dock_shadow: Shadow {
                offset: [0, 10],
                blur: 28,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
            },
        }
    }

    pub fn light() -> Self {
        Self {
            bg: Color32::from_rgb(238, 240, 243),
            sidebar: Color32::from_rgb(255, 255, 255),
            surface: Color32::from_rgb(255, 255, 255),
            surface_2: Color32::from_rgb(233, 236, 241),
            surface_hover: Color32::from_rgb(221, 225, 232),
            border: Color32::from_rgb(207, 213, 222),
            border_subtle: Color32::from_rgb(227, 231, 238),
            fg: Color32::from_rgb(13, 15, 20),
            muted: Color32::from_rgb(71, 78, 92),
            faint: Color32::from_rgb(125, 132, 148),
            accent: Color32::from_rgb(47, 95, 224),
            accent_fg: Color32::from_rgb(255, 255, 255),
            accent_soft: Color32::from_rgba_unmultiplied(47, 95, 224, 31),
            track: Color32::from_rgb(205, 211, 220),
            thumb: Color32::from_rgb(255, 255, 255),
            green: Color32::from_rgb(21, 128, 61),
            amber: Color32::from_rgb(194, 65, 12),
            amber_soft: Color32::from_rgba_unmultiplied(194, 65, 12, 28),
            red: Color32::from_rgb(220, 38, 38),
            red_soft: Color32::from_rgba_unmultiplied(220, 38, 38, 31),
            meter_off: Color32::from_rgb(214, 219, 227),
            dock_shadow: Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: Color32::from_rgba_unmultiplied(15, 23, 42, 41),
            },
        }
    }
}

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FONT_MEDIUM)))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FONT_SEMIBOLD)))
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FONT_BOLD)))
}

pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn font_mono_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from(FONT_MONO_MEDIUM)))
}

pub fn configure_fonts(ctx: &Context, fonts: Option<BundledFonts>) {
    let mut defs = FontDefinitions::default();
    let prop_fallback = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mono_fallback = defs
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    if let Some(bundled) = fonts {
        defs.font_data.insert(
            "figtree_regular".to_owned(),
            Arc::new(FontData::from_static(bundled.figtree_regular)),
        );
        defs.font_data.insert(
            "figtree_medium".to_owned(),
            Arc::new(FontData::from_static(bundled.figtree_medium)),
        );
        defs.font_data.insert(
            "figtree_semibold".to_owned(),
            Arc::new(FontData::from_static(bundled.figtree_semibold)),
        );
        defs.font_data.insert(
            "figtree_bold".to_owned(),
            Arc::new(FontData::from_static(bundled.figtree_bold)),
        );
        defs.font_data.insert(
            "jetbrains_mono_regular".to_owned(),
            Arc::new(FontData::from_static(bundled.jetbrains_mono_regular)),
        );
        defs.font_data.insert(
            "jetbrains_mono_medium".to_owned(),
            Arc::new(FontData::from_static(bundled.jetbrains_mono_medium)),
        );

        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "figtree_regular".to_owned());
        defs.families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "jetbrains_mono_regular".to_owned());

        let with_prop = |primary: &str| {
            let mut list = Vec::with_capacity(prop_fallback.len() + 1);
            list.push(primary.to_owned());
            list.extend(prop_fallback.iter().cloned());
            list
        };
        let with_mono = |primary: &str| {
            let mut list = Vec::with_capacity(mono_fallback.len() + 1);
            list.push(primary.to_owned());
            list.extend(mono_fallback.iter().cloned());
            list
        };

        defs.families.insert(
            FontFamily::Name(Arc::from(FONT_MEDIUM)),
            with_prop("figtree_medium"),
        );
        defs.families.insert(
            FontFamily::Name(Arc::from(FONT_SEMIBOLD)),
            with_prop("figtree_semibold"),
        );
        defs.families.insert(
            FontFamily::Name(Arc::from(FONT_BOLD)),
            with_prop("figtree_bold"),
        );
        defs.families.insert(
            FontFamily::Name(Arc::from(FONT_MONO_MEDIUM)),
            with_mono("jetbrains_mono_medium"),
        );
    } else {
        defs.families.insert(
            FontFamily::Name(Arc::from(FONT_MEDIUM)),
            prop_fallback.clone(),
        );
        defs.families.insert(
            FontFamily::Name(Arc::from(FONT_SEMIBOLD)),
            prop_fallback.clone(),
        );
        defs.families
            .insert(FontFamily::Name(Arc::from(FONT_BOLD)), prop_fallback);
        defs.families.insert(
            FontFamily::Name(Arc::from(FONT_MONO_MEDIUM)),
            mono_fallback,
        );
    }

    ctx.set_fonts(defs);
}

pub fn apply_theme(ctx: &Context, mode: ThemeMode) -> ThemeTokens {
    let tokens = ThemeTokens::for_mode(mode);
    let egui_theme = match mode {
        ThemeMode::Dark => Theme::Dark,
        ThemeMode::Light => Theme::Light,
    };

    let mut style = (*ctx.style_of(egui_theme)).clone();
    let mut visuals = match mode {
        ThemeMode::Dark => Visuals::dark(),
        ThemeMode::Light => Visuals::light(),
    };

    visuals.panel_fill = tokens.bg;
    visuals.window_fill = tokens.surface;
    visuals.window_stroke = Stroke::new(1.0, tokens.border);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = tokens.dock_shadow;
    visuals.faint_bg_color = tokens.surface_2;
    visuals.extreme_bg_color = tokens.surface_2;
    visuals.override_text_color = Some(tokens.fg);
    visuals.disabled_alpha = 0.40;
    visuals.selection.bg_fill = tokens.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, tokens.accent);

    visuals.widgets.noninteractive.bg_fill = tokens.surface;
    visuals.widgets.noninteractive.weak_bg_fill = tokens.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, tokens.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, tokens.fg);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = tokens.surface_2;
    visuals.widgets.inactive.weak_bg_fill = tokens.surface_2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, tokens.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, tokens.fg);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = tokens.surface_hover;
    visuals.widgets.hovered.weak_bg_fill = tokens.surface_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, tokens.faint);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, tokens.fg);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = tokens.surface_hover;
    visuals.widgets.active.weak_bg_fill = tokens.surface_hover;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, tokens.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, tokens.fg);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = tokens.surface_2;
    visuals.widgets.open.weak_bg_fill = tokens.surface_2;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, tokens.accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, tokens.fg);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);
    visuals.widgets.open.expansion = 0.0;

    style.visuals = visuals;
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(12.0, 8.0);
    style.spacing.interact_size = vec2(40.0, 36.0);
    style.spacing.combo_height = 240.0;

    style.text_styles.insert(TextStyle::Body, font_regular(13.0));
    style
        .text_styles
        .insert(TextStyle::Button, font_medium(13.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, font_mono(12.0));
    style
        .text_styles
        .insert(TextStyle::Small, font_regular(11.0));
    style
        .text_styles
        .insert(TextStyle::Heading, font_bold(16.0));

    ctx.set_style_of(egui_theme, style);
    ctx.set_theme(egui_theme);
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_tokens_match_v2_palette() {
        let dark = ThemeTokens::dark();
        assert_eq!(dark.bg, Color32::from_rgb(9, 9, 11));
        assert_eq!(dark.sidebar, Color32::from_rgb(15, 15, 18));
        assert_eq!(dark.surface, Color32::from_rgb(23, 23, 28));
        assert_eq!(dark.accent, Color32::from_rgb(91, 140, 255));
        assert_ne!(dark.accent, Color32::from_rgb(20, 216, 232));

        let light = ThemeTokens::light();
        assert_eq!(light.bg, Color32::from_rgb(238, 240, 243));
        assert_eq!(light.surface, Color32::from_rgb(255, 255, 255));
        assert_eq!(light.accent, Color32::from_rgb(47, 95, 224));
        assert_ne!(light.accent, Color32::from_rgb(8, 145, 178));
    }
}
