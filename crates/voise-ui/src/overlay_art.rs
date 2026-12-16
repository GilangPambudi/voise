use crate::icons::{draw_mic, draw_mic_off, draw_voice_icon, draw_waveform};
use crate::theme::ThemeTokens;
use egui::epaint::{ClippedPrimitive, Primitive, TessellationOptions, Tessellator, Vertex};
use egui::{Color32, Context, LayerId, Pos2, RawInput, Rect, pos2, vec2};
use voise_core::{OverlayView, ThemeMode, VoiceId};

const BASE_SLOT: f32 = 30.0;
const BASE_ICON: f32 = 18.0;
const BASE_PAD: f32 = 6.0;
const BASE_GAP: f32 = 6.0;
const BASE_STROKE: f32 = 1.8;
const BASE_BORDER: f32 = 1.0;
const TILE_SPACING: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Mic,
    MicOff,
    Voice(VoiceId),
    Sound,
}

fn all_slots() -> Vec<Slot> {
    let mut slots = vec![Slot::Mic, Slot::MicOff, Slot::Sound];
    slots.extend(
        VoiceId::ALL
            .iter()
            .filter(|voice| !voice.is_clean())
            .map(|&voice| Slot::Voice(voice)),
    );
    slots
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayImage {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub struct OverlayArt {
    mode: ThemeMode,
    scale: f32,
    slot_px: u32,
    pad_px: u32,
    gap_px: u32,
    border_px: f32,
    fill: [f32; 4],
    border: [f32; 4],
    tiles: Vec<(Slot, Vec<[f32; 4]>)>,
}

fn premul(color: Color32) -> [f32; 4] {
    [
        f32::from(color.r()) / 255.0,
        f32::from(color.g()) / 255.0,
        f32::from(color.b()) / 255.0,
        f32::from(color.a()) / 255.0,
    ]
}

fn blend_over(dst: &mut [f32; 4], src: [f32; 4]) {
    let keep = 1.0 - src[3];
    for (d, s) in dst.iter_mut().zip(src) {
        *d = s + *d * keep;
    }
}

fn edge(a: Pos2, b: Pos2, p: Pos2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

fn raster_triangle(buf: &mut [[f32; 4]], width: u32, height: u32, tri: [&Vertex; 3]) {
    let [v0, v1, v2] = tri;
    let area = edge(v0.pos, v1.pos, v2.pos);
    if area.abs() < 1e-6 {
        return;
    }
    let min_x = v0.pos.x.min(v1.pos.x).min(v2.pos.x).floor().max(0.0) as u32;
    let min_y = v0.pos.y.min(v1.pos.y).min(v2.pos.y).floor().max(0.0) as u32;
    let max_x = (v0.pos.x.max(v1.pos.x).max(v2.pos.x).ceil() as u32).min(width);
    let max_y = (v0.pos.y.max(v1.pos.y).max(v2.pos.y).ceil() as u32).min(height);
    let colors = [premul(v0.color), premul(v1.color), premul(v2.color)];
    for y in min_y..max_y {
        for x in min_x..max_x {
            let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
            let w0 = edge(v1.pos, v2.pos, p) / area;
            let w1 = edge(v2.pos, v0.pos, p) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let mut src = [0.0; 4];
            for (channel, value) in src.iter_mut().enumerate() {
                *value = colors[0][channel] * w0 + colors[1][channel] * w1 + colors[2][channel] * w2;
            }
            let index = (y * width + x) as usize;
            blend_over(&mut buf[index], src);
        }
    }
}

fn rasterize(primitives: &[ClippedPrimitive], width: u32, height: u32) -> Vec<[f32; 4]> {
    let mut buf = vec![[0.0; 4]; (width * height) as usize];
    for primitive in primitives {
        if let Primitive::Mesh(mesh) = &primitive.primitive {
            let (triangles, _) = mesh.indices.as_chunks::<3>();
            for [a, b, c] in triangles {
                let (Some(va), Some(vb), Some(vc)) = (
                    mesh.vertices.get(*a as usize),
                    mesh.vertices.get(*b as usize),
                    mesh.vertices.get(*c as usize),
                ) else {
                    continue;
                };
                raster_triangle(&mut buf, width, height, [va, vb, vc]);
            }
        }
    }
    buf
}

fn draw_slot(painter: &egui::Painter, tokens: &ThemeTokens, slot: Slot, rect: Rect, scale: f32) {
    let center = rect.center();
    let radius = rect.width() * 0.5;
    let icon = Rect::from_center_size(center, vec2(BASE_ICON * scale, BASE_ICON * scale));
    let stroke = BASE_STROKE * scale;
    match slot {
        Slot::Mic => {
            painter.circle_filled(center, radius, tokens.surface_2);
            draw_mic(painter, icon, tokens.fg, stroke);
        }
        Slot::MicOff => {
            painter.circle_filled(center, radius, tokens.red_soft);
            draw_mic_off(painter, icon, tokens.red, stroke);
        }
        Slot::Voice(voice) => {
            painter.circle_filled(center, radius, tokens.accent);
            draw_voice_icon(painter, voice, icon, tokens.accent_fg, stroke);
        }
        Slot::Sound => {
            painter.circle_filled(center, radius, tokens.accent_soft);
            draw_waveform(painter, icon, tokens.accent, stroke);
        }
    }
}

fn rounded_box_distance(p: Pos2, center: Pos2, half: egui::Vec2, radius: f32) -> f32 {
    let qx = (p.x - center.x).abs() - (half.x - radius);
    let qy = (p.y - center.y).abs() - (half.y - radius);
    let outside = vec2(qx.max(0.0), qy.max(0.0)).length();
    outside + qx.max(qy).min(0.0) - radius
}

impl OverlayArt {
    pub fn new(mode: ThemeMode, scale: f32) -> Self {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale.clamp(0.5, 4.0)
        } else {
            1.0
        };
        let tokens = ThemeTokens::for_mode(mode);
        let slot_px = (BASE_SLOT * scale).round().max(8.0) as u32;
        let slots = all_slots();
        let stride = slot_px + TILE_SPACING;
        let canvas_w = stride * slots.len() as u32;
        let canvas_h = slot_px;

        let ctx = Context::default();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(canvas_w as f32, canvas_h as f32),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_pass(input, |ctx| {
            let painter = ctx.layer_painter(LayerId::background());
            for (index, &slot) in slots.iter().enumerate() {
                let rect = Rect::from_min_size(
                    pos2((index as u32 * stride) as f32, 0.0),
                    vec2(slot_px as f32, slot_px as f32),
                );
                draw_slot(&painter, &tokens, slot, rect, scale);
            }
        });
        output.textures_delta.clear();
        let primitives = Tessellator::new(1.0, TessellationOptions::default(), [1, 1], Vec::new())
            .tessellate_shapes(output.shapes);
        let canvas = rasterize(&primitives, canvas_w, canvas_h);

        let tiles = slots
            .iter()
            .enumerate()
            .map(|(index, &slot)| {
                let x0 = index as u32 * stride;
                let mut tile = Vec::with_capacity((slot_px * slot_px) as usize);
                for y in 0..slot_px {
                    let row = (y * canvas_w + x0) as usize;
                    tile.extend_from_slice(&canvas[row..row + slot_px as usize]);
                }
                (slot, tile)
            })
            .collect();

        Self {
            mode,
            scale,
            slot_px,
            pad_px: (BASE_PAD * scale).round() as u32,
            gap_px: (BASE_GAP * scale).round() as u32,
            border_px: (BASE_BORDER * scale).max(1.0),
            fill: premul(tokens.surface),
            border: premul(tokens.border),
            tiles,
        }
    }

    pub fn matches(&self, mode: ThemeMode, scale: f32) -> bool {
        self.mode == mode && (self.scale - scale).abs() < 0.01
    }

    fn tile(&self, slot: Slot) -> Option<&[[f32; 4]]> {
        self.tiles
            .iter()
            .find(|(candidate, _)| *candidate == slot)
            .map(|(_, tile)| tile.as_slice())
    }

    pub fn compose(&self, view: OverlayView) -> OverlayImage {
        let mut slots = vec![if view.muted { Slot::MicOff } else { Slot::Mic }];
        if let Some(voice) = view.voice {
            slots.push(Slot::Voice(voice));
        }
        if view.sound_playing {
            slots.push(Slot::Sound);
        }
        let count = slots.len() as u32;
        let width = self.pad_px * 2 + self.slot_px * count + self.gap_px * (count - 1);
        let height = self.pad_px * 2 + self.slot_px;

        let w = width as f32;
        let h = height as f32;
        let center = pos2(w * 0.5, h * 0.5);
        let radius = h * 0.5;
        let half = vec2(w * 0.5, h * 0.5);
        let inner_half = vec2(half.x - self.border_px, half.y - self.border_px);
        let inner_radius = (radius - self.border_px).max(0.0);

        let mut buf = vec![[0.0f32; 4]; (width * height) as usize];
        for y in 0..height {
            for x in 0..width {
                let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                let outer = (0.5 - rounded_box_distance(p, center, half, radius)).clamp(0.0, 1.0);
                if outer <= 0.0 {
                    continue;
                }
                let inner = (0.5 - rounded_box_distance(p, center, inner_half, inner_radius))
                    .clamp(0.0, 1.0);
                let ring = (outer - inner).max(0.0);
                let pixel = &mut buf[(y * width + x) as usize];
                for ((value, fill), border) in pixel.iter_mut().zip(self.fill).zip(self.border) {
                    *value = fill * inner + border * ring;
                }
            }
        }

        for (index, slot) in slots.into_iter().enumerate() {
            let Some(tile) = self.tile(slot) else {
                continue;
            };
            let x0 = self.pad_px + index as u32 * (self.slot_px + self.gap_px);
            let y0 = self.pad_px;
            for ty in 0..self.slot_px {
                for tx in 0..self.slot_px {
                    let src = tile[(ty * self.slot_px + tx) as usize];
                    if src[3] <= 0.0 {
                        continue;
                    }
                    let index = ((y0 + ty) * width + x0 + tx) as usize;
                    blend_over(&mut buf[index], src);
                }
            }
        }

        let to_byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        let mut bgra = Vec::with_capacity(buf.len() * 4);
        for [r, g, b, a] in buf {
            let alpha = to_byte(a);
            let cap = |value: f32| to_byte(value).min(alpha);
            bgra.extend_from_slice(&[cap(b), cap(g), cap(r), alpha]);
        }

        OverlayImage {
            width,
            height,
            bgra,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(image: &OverlayImage, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * image.width + x) * 4) as usize;
        [
            image.bgra[i],
            image.bgra[i + 1],
            image.bgra[i + 2],
            image.bgra[i + 3],
        ]
    }

    #[test]
    fn pill_grows_with_each_slot() {
        let art = OverlayArt::new(ThemeMode::Dark, 1.0);
        let one = art.compose(OverlayView::new(false, VoiceId::Clean, false));
        let two = art.compose(OverlayView::new(false, VoiceId::Robot, false));
        let three = art.compose(OverlayView::new(true, VoiceId::Robot, true));
        assert_eq!((one.width, one.height), (42, 42));
        assert_eq!(two.width, 78);
        assert_eq!(three.width, 114);
        assert_eq!(three.height, 42);
        assert_eq!(three.bgra.len(), (114 * 42 * 4) as usize);
    }

    #[test]
    fn corners_are_transparent_and_centre_is_opaque() {
        let art = OverlayArt::new(ThemeMode::Dark, 1.0);
        let image = art.compose(OverlayView::new(false, VoiceId::Clean, false));
        assert_eq!(pixel(&image, 0, 0)[3], 0);
        assert_eq!(pixel(&image, image.width - 1, image.height - 1)[3], 0);
        assert_eq!(pixel(&image, image.width / 2, image.height / 2)[3], 255);
    }

    #[test]
    fn muted_slot_draws_red_strokes() {
        let art = OverlayArt::new(ThemeMode::Dark, 2.0);
        let muted = art.compose(OverlayView::new(true, VoiceId::Clean, false));
        let has_red = muted
            .bgra
            .as_chunks::<4>()
            .0
            .iter()
            .any(|[b, g, r, a]| *a == 255 && *r > 200 && *g < 120 && *b < 120);
        assert!(has_red);
        let live = art.compose(OverlayView::new(false, VoiceId::Clean, false));
        let live_red = live
            .bgra
            .as_chunks::<4>()
            .0
            .iter()
            .any(|[b, g, r, a]| *a == 255 && *r > 200 && *g < 120 && *b < 120);
        assert!(!live_red);
    }

    #[test]
    fn premultiplied_channels_never_exceed_alpha() {
        let art = OverlayArt::new(ThemeMode::Light, 1.25);
        let image = art.compose(OverlayView::new(true, VoiceId::Echo, true));
        for [b, g, r, a] in image.bgra.as_chunks::<4>().0 {
            assert!(b <= a && g <= a && r <= a);
        }
    }

    #[test]
    fn art_matches_its_own_mode_and_scale_only() {
        let art = OverlayArt::new(ThemeMode::Dark, 1.5);
        assert!(art.matches(ThemeMode::Dark, 1.5));
        assert!(!art.matches(ThemeMode::Light, 1.5));
        assert!(!art.matches(ThemeMode::Dark, 1.25));
    }
}
