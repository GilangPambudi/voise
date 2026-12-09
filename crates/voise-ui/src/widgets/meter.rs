use crate::theme::ThemeTokens;
use egui::{CornerRadius, Rect, Sense, Ui, pos2, vec2};

pub const METER_SEGMENTS: usize = 28;
const AMBER_START_INDEX: usize = 22;

pub fn segmented_meter(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    level: f32,
    peak_hold: &mut f32,
    dt_secs: f32,
    muted: bool,
) {
    let clamped = if muted { 0.0 } else { level.clamp(0.0, 1.0) };
    if muted {
        *peak_hold = 0.0;
    } else if clamped >= *peak_hold {
        *peak_hold = clamped;
    } else {
        *peak_hold = (*peak_hold - dt_secs * 0.85).max(clamped).max(0.0);
    }

    let desired_width = ui.available_width().max(120.0);
    let desired_size = vec2(desired_width, 10.0);
    let (rect, _response) = ui.allocate_exact_size(desired_size, Sense::hover());

    if !ui.is_rect_visible(rect) {
        return;
    }

    let gap = 3.0;
    let seg_count = METER_SEGMENTS;
    let total_gap = gap * (seg_count.saturating_sub(1)) as f32;
    let seg_w = ((rect.width() - total_gap) / seg_count as f32).max(2.0);
    let seg_h = 6.0;
    let top_y = rect.center().y - seg_h * 0.5;

    let lit_count = ((clamped * seg_count as f32).round() as usize).min(seg_count);
    let peak_idx = if *peak_hold > 0.02 {
        Some(((*peak_hold * (seg_count - 1) as f32).round() as usize).min(seg_count - 1))
    } else {
        None
    };

    let painter = ui.painter();
    for idx in 0..seg_count {
        let x = rect.left() + idx as f32 * (seg_w + gap);
        let seg_rect = Rect::from_min_size(pos2(x, top_y), vec2(seg_w, seg_h));
        let is_lit = idx < lit_count || peak_idx == Some(idx);

        let color = if is_lit {
            if idx >= AMBER_START_INDEX {
                tokens.amber
            } else {
                tokens.accent
            }
        } else {
            tokens.meter_off
        };

        painter.rect_filled(seg_rect, CornerRadius::same(3), color);
    }
}
