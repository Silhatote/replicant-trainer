//! The scenery behind the interface (Nier and Yonah in the lily field, see `lilies.rs`) and
//! the small painting helpers the interface shares with it.

use eframe::egui::{self, Color32, Mesh, Painter, Pos2, Rect};

use crate::lilies::LilyField;

/// Stable pseudorandom number in 0..1 for an index (same value every frame).
pub fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Additive light (premultiplied color with zero alpha adds to what is below).
pub fn light(c: Color32, k: f32) -> Color32 {
    let k = k.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied(
        (c.r() as f32 * k) as u8,
        (c.g() as f32 * k) as u8,
        (c.b() as f32 * k) as u8,
        0,
    )
}

/// A vertical gradient over `r`.
pub fn gradient(painter: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.left_bottom(), bottom);
    m.colored_vertex(r.right_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    painter.add(m);
}

/// A soft round glow made of a few additive rings.
pub fn glow(painter: &Painter, c: Pos2, radius: f32, color: Color32, k: f32) {
    const RINGS: usize = 7;
    for i in 0..RINGS {
        let f = 1.0 - i as f32 / RINGS as f32;
        painter.circle_filled(c, radius * f, light(color, k * 0.22 * (1.0 - f * 0.6)));
    }
}

#[derive(Default)]
pub struct Scene {
    lilies: LilyField,
}

impl Scene {
    /// Paints the scenery into `rect` at time `t` (seconds).
    pub fn paint(&mut self, ctx: &egui::Context, painter: &Painter, rect: Rect, t: f32) {
        if !self.lilies.paint(ctx, painter, rect, t) {
            // Only if the picture couldn't be decoded: its fog, without it.
            gradient(
                painter,
                rect,
                Color32::from_rgb(226, 226, 228),
                Color32::from_rgb(196, 198, 194),
            );
        }
    }
}
