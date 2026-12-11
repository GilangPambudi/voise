use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};

fn pt(rect: Rect, x: f32, y: f32) -> Pos2 {
    pos2(
        rect.left() + rect.width() * (x / 24.0),
        rect.top() + rect.height() * (y / 24.0),
    )
}

fn arc_points(
    rect: Rect,
    cx: f32,
    cy: f32,
    r: f32,
    start_deg: f32,
    end_deg: f32,
    steps: usize,
) -> Vec<Pos2> {
    let n = steps.max(2);
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let angle = (start_deg + (end_deg - start_deg) * t).to_radians();
        pts.push(pt(rect, cx + r * angle.cos(), cy + r * angle.sin()));
    }
    pts
}

pub fn draw_pixel_v_logo(painter: &Painter, tile_rect: Rect, bg: Color32, fg: Color32) {
    let scale = tile_rect.width() / 64.0;
    let tile_r = (15.0 * scale).round().clamp(4.0, 255.0) as u8;
    painter.rect_filled(tile_rect, CornerRadius::same(tile_r), bg);

    const COLS: [f32; 5] = [5.8, 13.4, 21.0, 28.6, 36.2];
    const ROWS: [f32; 6] = [2.0, 9.6, 17.2, 24.8, 32.4, 40.0];
    const LIT: [[bool; 5]; 6] = [
        [true, false, false, false, true],
        [true, false, false, false, true],
        [false, true, false, true, false],
        [false, true, false, true, false],
        [false, false, true, false, false],
        [false, false, true, false, false],
    ];

    let cell_size = 6.0 * scale;
    let cell_r = (1.5 * scale).round().clamp(1.0, 255.0) as u8;
    let dim_fg = fg.gamma_multiply(0.22);

    for (row_idx, &ry) in ROWS.iter().enumerate() {
        for (col_idx, &cx) in COLS.iter().enumerate() {
            let min = pos2(
                tile_rect.left() + (cx + 8.0) * scale,
                tile_rect.top() + (ry + 8.0) * scale,
            );
            let cell_rect = Rect::from_min_size(min, vec2(cell_size, cell_size));
            let color = if LIT[row_idx][col_idx] { fg } else { dim_fg };
            painter.rect_filled(cell_rect, CornerRadius::same(cell_r), color);
        }
    }
}

pub fn draw_mic(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    let capsule = Rect::from_min_max(pt(rect, 9.0, 2.0), pt(rect, 15.0, 15.0));
    let capsule_r = (rect.width() * 3.0 / 24.0).round().clamp(1.0, 255.0) as u8;
    painter.rect_stroke(capsule, CornerRadius::same(capsule_r), stroke, StrokeKind::Middle);

    let mut cradle = Vec::with_capacity(19);
    cradle.push(pt(rect, 19.0, 10.0));
    cradle.extend(arc_points(rect, 12.0, 12.0, 7.0, 0.0, 180.0, 14));
    cradle.push(pt(rect, 5.0, 10.0));
    painter.line(cradle, stroke);

    painter.line_segment([pt(rect, 12.0, 19.0), pt(rect, 12.0, 22.0)], stroke);
}

pub fn draw_mic_off(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    draw_mic(painter, rect, color, stroke_width);
    let stroke = Stroke::new(stroke_width, color);
    painter.line_segment([pt(rect, 3.0, 3.0), pt(rect, 21.0, 21.0)], stroke);
}

pub fn draw_headphones(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    let mut band = Vec::with_capacity(20);
    band.push(pt(rect, 3.0, 16.0));
    band.extend(arc_points(rect, 12.0, 12.0, 9.0, 180.0, 360.0, 16));
    band.push(pt(rect, 21.0, 16.0));
    painter.line(band, stroke);

    let cup_r = (rect.width() * 2.0 / 24.0).round().clamp(1.0, 255.0) as u8;
    let left_cup = Rect::from_min_max(pt(rect, 3.0, 14.0), pt(rect, 8.0, 21.0));
    let right_cup = Rect::from_min_max(pt(rect, 16.0, 14.0), pt(rect, 21.0, 21.0));
    painter.rect_stroke(left_cup, CornerRadius::same(cup_r), stroke, StrokeKind::Middle);
    painter.rect_stroke(right_cup, CornerRadius::same(cup_r), stroke, StrokeKind::Middle);
}

pub fn draw_power(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    painter.line_segment([pt(rect, 12.0, 2.0), pt(rect, 12.0, 12.0)], stroke);
    let ring = arc_points(rect, 12.0, 13.0, 8.5, -45.0, 225.0, 20);
    painter.line(ring, stroke);
}

pub fn draw_sun(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    let scale = rect.width() / 24.0;
    painter.circle_stroke(pt(rect, 12.0, 12.0), 4.0 * scale, stroke);

    for i in 0..8 {
        let angle = (i as f32 * 45.0).to_radians();
        let p1 = pt(rect, 12.0 + 7.2 * angle.cos(), 12.0 + 7.2 * angle.sin());
        let p2 = pt(rect, 12.0 + 10.0 * angle.cos(), 12.0 + 10.0 * angle.sin());
        painter.line_segment([p1, p2], stroke);
    }
}

pub fn draw_moon(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    let mut pts = arc_points(rect, 12.0, 12.0, 8.5, 0.0, 270.0, 18);
    pts.extend(arc_points(rect, 16.5, 7.5, 6.02, 221.6, 48.4, 12));
    if let Some(&first) = pts.first() {
        pts.push(first);
    }
    painter.line(pts, stroke);
}

pub fn draw_lightning(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    let pts = vec![
        pt(rect, 13.0, 2.0),
        pt(rect, 3.0, 14.0),
        pt(rect, 12.0, 14.0),
        pt(rect, 11.0, 22.0),
        pt(rect, 21.0, 10.0),
        pt(rect, 12.0, 10.0),
        pt(rect, 13.0, 2.0),
    ];
    painter.line(pts, stroke);
}

pub fn draw_waveform(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    let bars: [(f32, f32, f32); 6] = [
        (3.0, 10.0, 14.0),
        (7.0, 6.0, 18.0),
        (11.0, 3.0, 21.0),
        (15.0, 7.0, 17.0),
        (19.0, 9.0, 15.0),
        (22.0, 11.0, 13.0),
    ];
    for &(x, top, bottom) in &bars {
        painter.line_segment([pt(rect, x, top), pt(rect, x, bottom)], stroke);
    }
}

pub fn draw_plus(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    painter.line_segment([pt(rect, 12.0, 5.0), pt(rect, 12.0, 19.0)], stroke);
    painter.line_segment([pt(rect, 5.0, 12.0), pt(rect, 19.0, 12.0)], stroke);
}

pub fn draw_stop(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    let square = Rect::from_min_max(pt(rect, 6.0, 6.0), pt(rect, 18.0, 18.0));
    let r = (rect.width() * 2.0 / 24.0).round().clamp(1.0, 255.0) as u8;
    painter.rect_stroke(square, CornerRadius::same(r), stroke, StrokeKind::Middle);
}

pub fn draw_dots(painter: &Painter, rect: Rect, color: Color32, _stroke_width: f32) {
    let radius = (rect.width() * 1.6 / 24.0).max(1.0);
    for &x in &[5.0_f32, 12.0, 19.0] {
        painter.circle_filled(pt(rect, x, 12.0), radius, color);
    }
}

pub fn draw_sliders(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    painter.line_segment([pt(rect, 4.0, 21.0), pt(rect, 4.0, 14.0)], stroke);
    painter.line_segment([pt(rect, 4.0, 10.0), pt(rect, 4.0, 3.0)], stroke);
    painter.line_segment([pt(rect, 2.0, 14.0), pt(rect, 6.0, 14.0)], stroke);

    painter.line_segment([pt(rect, 12.0, 21.0), pt(rect, 12.0, 12.0)], stroke);
    painter.line_segment([pt(rect, 12.0, 8.0), pt(rect, 12.0, 3.0)], stroke);
    painter.line_segment([pt(rect, 10.0, 8.0), pt(rect, 14.0, 8.0)], stroke);

    painter.line_segment([pt(rect, 20.0, 21.0), pt(rect, 20.0, 16.0)], stroke);
    painter.line_segment([pt(rect, 20.0, 12.0), pt(rect, 20.0, 3.0)], stroke);
    painter.line_segment([pt(rect, 18.0, 16.0), pt(rect, 22.0, 16.0)], stroke);
}

pub fn draw_keyboard(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    let outer = Rect::from_min_max(pt(rect, 2.0, 4.0), pt(rect, 22.0, 20.0));
    let r = (rect.width() * 2.0 / 24.0).round().clamp(1.0, 255.0) as u8;
    painter.rect_stroke(outer, CornerRadius::same(r), stroke, StrokeKind::Middle);

    let dot_r = (rect.width() * 0.85 / 24.0).max(0.8);
    for &x in &[6.0_f32, 10.0, 14.0, 18.0] {
        painter.circle_filled(pt(rect, x, 8.5), dot_r, color);
    }
    for &x in &[8.0_f32, 12.0, 16.0] {
        painter.circle_filled(pt(rect, x, 12.2), dot_r, color);
    }
    painter.line_segment([pt(rect, 7.0, 16.2), pt(rect, 17.0, 16.2)], stroke);
}

pub fn draw_gear(painter: &Painter, rect: Rect, color: Color32, stroke_width: f32) {
    let stroke = Stroke::new(stroke_width, color);
    let scale = rect.width() / 24.0;
    let center = pt(rect, 12.0, 12.0);
    painter.circle_stroke(center, 6.2 * scale, stroke);
    painter.circle_stroke(center, 2.8 * scale, stroke);

    for i in 0..8 {
        let angle = (i as f32 * 45.0).to_radians();
        let p1 = pt(rect, 12.0 + 6.4 * angle.cos(), 12.0 + 6.4 * angle.sin());
        let p2 = pt(rect, 12.0 + 9.4 * angle.cos(), 12.0 + 9.4 * angle.sin());
        painter.line_segment([p1, p2], stroke);
    }
}
