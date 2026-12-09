use crossbeam_channel::{Receiver, Sender, bounded};
use egui::epaint::Vertex;
use egui::{
    Color32, ColorImage, Context, Id, LayerId, Mesh, Order, Pos2, TextureHandle, TextureOptions,
    pos2,
};
use std::sync::Arc;

pub const SLIDE_SECS: f32 = 0.24;
pub const THEME_REVEAL_SECS: f64 = 1.0;

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_standard(t: f32) -> f32 {
    cubic_bezier(0.4, 0.0, 0.2, 1.0, t)
}

fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let bez = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let bez_dt = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * a + 6.0 * u * t * (b - a) + 3.0 * t * t * (1.0 - b)
    };
    let mut t = x;
    for _ in 0..8 {
        let err = bez(x1, x2, t) - x;
        if err.abs() < 1e-4 {
            break;
        }
        let d = bez_dt(x1, x2, t);
        if d.abs() < 1e-6 {
            break;
        }
        t = (t - err / d).clamp(0.0, 1.0);
    }
    bez(y1, y2, t)
}

#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    start: f64,
}

pub fn eased_value(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    let now = ctx.input(|i| i.time);
    let tween = ctx.data_mut(|d| {
        let entry = d.get_temp_mut_or_insert_with(id, || Tween {
            from: target,
            to: target,
            start: now - f64::from(secs),
        });
        if (entry.to - target).abs() > f32::EPSILON {
            let t = ((now - entry.start) as f32 / secs).clamp(0.0, 1.0);
            let current = entry.from + (entry.to - entry.from) * ease_out_cubic(t);
            *entry = Tween {
                from: current,
                to: target,
                start: now,
            };
        }
        *entry
    });
    let t = ((now - tween.start) as f32 / secs).clamp(0.0, 1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    tween.from + (tween.to - tween.from) * ease_out_cubic(t)
}

struct Reveal {
    texture: TextureHandle,
    origin: Pos2,
    start: f64,
}

pub struct ThemeReveal {
    tx: Sender<Arc<ColorImage>>,
    rx: Receiver<Arc<ColorImage>>,
    pending_origin: Option<Pos2>,
    active: Option<Reveal>,
}

impl Default for ThemeReveal {
    fn default() -> Self {
        let (tx, rx) = bounded(1);
        Self {
            tx,
            rx,
            pending_origin: None,
            active: None,
        }
    }
}

impl ThemeReveal {
    pub fn request(&mut self, ctx: &Context, origin: Pos2) {
        if self.pending_origin.is_some() {
            return;
        }
        while self.rx.try_recv().is_ok() {}
        self.pending_origin = Some(origin);
        let tx = self.tx.clone();
        let repaint_ctx = ctx.clone();
        ctx.request_screenshot(move |image| {
            let _ = tx.try_send(image);
            repaint_ctx.request_repaint();
        });
    }

    pub fn take_snapshot(&mut self, ctx: &Context) -> bool {
        let Some(origin) = self.pending_origin else {
            return false;
        };
        let Ok(image) = self.rx.try_recv() else {
            ctx.request_repaint();
            return false;
        };
        self.pending_origin = None;
        let texture = ctx.load_texture(
            "voise_theme_snapshot",
            (*image).clone(),
            TextureOptions::LINEAR,
        );
        self.active = Some(Reveal {
            texture,
            origin,
            start: ctx.input(|i| i.time),
        });
        true
    }

    pub fn paint(&mut self, ctx: &Context) {
        let Some(reveal) = &self.active else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let t = ((now - reveal.start) / THEME_REVEAL_SECS) as f32;
        if t >= 1.0 {
            self.active = None;
            return;
        }
        ctx.request_repaint();

        let screen = ctx.content_rect();
        let origin = reveal.origin;
        let far = [
            screen.left_top(),
            screen.right_top(),
            screen.left_bottom(),
            screen.right_bottom(),
        ]
        .iter()
        .map(|c| c.distance(origin))
        .fold(0.0_f32, f32::max)
            + 2.0;
        let inner = far * ease_standard(t);

        let size = screen.size();
        let uv_of = |p: Pos2| {
            pos2(
                (p.x - screen.left()) / size.x.max(1.0),
                (p.y - screen.top()) / size.y.max(1.0),
            )
        };

        let segments = 128_u32;
        let mut mesh = Mesh::with_texture(reveal.texture.id());
        for i in 0..segments {
            let angle = i as f32 / segments as f32 * std::f32::consts::TAU;
            let dir = egui::vec2(angle.cos(), angle.sin());
            for radius in [inner, far] {
                let p = origin + dir * radius;
                mesh.vertices.push(Vertex {
                    pos: p,
                    uv: uv_of(p),
                    color: Color32::WHITE,
                });
            }
        }
        for i in 0..segments {
            let a = i * 2;
            let b = ((i + 1) % segments) * 2;
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(b, a + 1, b + 1);
        }

        ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("voise_theme_reveal")))
            .add(mesh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_curves_hit_endpoints_and_stay_monotonic() {
        let curves: [fn(f32) -> f32; 2] = [ease_out_cubic, ease_standard];
        for ease in curves {
            assert!(ease(0.0).abs() < 1e-3);
            assert!((ease(1.0) - 1.0).abs() < 1e-3);
            let mut prev = ease(0.0);
            for step in 1..=100 {
                let next = ease(step as f32 / 100.0);
                assert!(next + 1e-4 >= prev);
                prev = next;
            }
        }
        assert!(ease_standard(0.5) > 0.7 && ease_standard(0.5) < 0.85);
    }
}
