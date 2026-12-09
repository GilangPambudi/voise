#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayIconVisual {
    Active,
    Muted,
    Bypassed,
}

const PIXEL_V_GRID: [[u8; 5]; 6] = [
    [1, 0, 0, 0, 1],
    [1, 0, 0, 0, 1],
    [0, 1, 0, 1, 0],
    [0, 1, 0, 1, 0],
    [0, 0, 1, 0, 0],
    [0, 0, 1, 0, 0],
];

pub fn render_pixel_v_rgba(size: u32, visual: TrayIconVisual) -> Vec<u8> {
    let bg = match visual {
        TrayIconVisual::Active => [91u8, 140, 255],
        TrayIconVisual::Muted => [239u8, 68, 68],
        TrayIconVisual::Bypassed => [82u8, 82, 91],
    };
    let lit = [255u8, 255, 255];
    let dim_alpha: f32 = 0.22;

    let s = size as usize;
    let mut buf = vec![0u8; s * s * 4];
    let radius = size as f32 * 0.22;
    let pad = size as f32 * 0.19;
    let inner_w = size as f32 - pad * 2.0;
    let inner_h = size as f32 - pad * 2.0;
    let cell_w = inner_w / 5.0;
    let cell_h = inner_h / 6.0;
    let cell_gap = (cell_w * 0.16).max(0.6);

    for y in 0..s {
        for x in 0..s {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let inside_tile = is_inside_rounded_rect(fx, fy, size as f32, size as f32, radius);
            if !inside_tile {
                continue;
            }

            let mut pixel = [bg[0], bg[1], bg[2], 255];

            let gx = fx - pad;
            let gy = fy - pad;
            if gx >= 0.0 && gx < inner_w && gy >= 0.0 && gy < inner_h {
                let col = ((gx / cell_w) as usize).min(4);
                let row = ((gy / cell_h) as usize).min(5);
                let local_x = gx - col as f32 * cell_w;
                let local_y = gy - row as f32 * cell_h;
                let inset = cell_gap * 0.5;
                if local_x >= inset
                    && local_x <= cell_w - inset
                    && local_y >= inset
                    && local_y <= cell_h - inset
                {
                    if PIXEL_V_GRID[row][col] == 1 {
                        pixel = [lit[0], lit[1], lit[2], 255];
                    } else {
                        pixel = [
                            blend_channel(bg[0], lit[0], dim_alpha),
                            blend_channel(bg[1], lit[1], dim_alpha),
                            blend_channel(bg[2], lit[2], dim_alpha),
                            255,
                        ];
                    }
                }
            }

            let idx = (y * s + x) * 4;
            buf[idx..idx + 4].copy_from_slice(&pixel);
        }
    }

    buf
}

fn is_inside_rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    let cx = if x < r {
        r
    } else if x > w - r {
        w - r
    } else {
        x
    };
    let cy = if y < r {
        r
    } else if y > h - r {
        h - r
    } else {
        y
    };
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= r * r
}

fn blend_channel(bg: u8, fg: u8, alpha: f32) -> u8 {
    let out = bg as f32 * (1.0 - alpha) + fg as f32 * alpha;
    out.round().clamp(0.0, 255.0) as u8
}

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
}
