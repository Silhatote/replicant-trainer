//! The scenery: Nier and Yonah in the lily field (`assets/lilies.jpg`, a portrait picture
//! embedded in the executable).
//!
//! The picture stands on the right of the window, below the title bar, and the rest of the
//! window is filled with the colors of its own left and right edges, row by row, so the fog
//! goes on seamlessly. On top: the picture breathes slowly, white petals fall in the wind, fog
//! drifts low over the field and across the ruins, light comes through the haze, the lilies
//! glow in turn, the Grimoire's cover glints and Nier's eyes shine.

use std::f32::consts::TAU;

use eframe::egui::{self, epaint::Vertex, pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke};

use crate::scene::{glow, hash};

const PICTURE: &[u8] = include_bytes!("../assets/lilies.jpg");

/// Rows of edge colors sampled from the picture.
const BANDS: usize = 48;
/// The picture keeps this far from the window's right edge.
const RIGHT_MARGIN: f32 = 40.0;
/// Below the title bar.
const TOP: f32 = 44.0;

// Places in the picture (its pixels, for the 1000 x 2000 original): the glowing lilies, the
// Grimoire's cover and Nier's eyes.
const FLOWERS: [[f32; 2]; 12] = [
    [114.0, 1028.0],
    [221.0, 1000.0],
    [114.0, 1214.0],
    [457.0, 1236.0],
    [186.0, 1357.0],
    [471.0, 1343.0],
    [800.0, 1186.0],
    [971.0, 1286.0],
    [914.0, 1028.0],
    [743.0, 1429.0],
    [157.0, 1529.0],
    [743.0, 1543.0],
];
const BOOK: [f32; 2] = [112.0, 1160.0];
const EYES: [[f32; 2]; 2] = [[493.0, 584.0], [542.0, 583.0]];
const ORIGINAL: [f32; 2] = [1000.0, 2000.0];

#[derive(Default)]
pub struct LilyField {
    tex: Option<egui::TextureHandle>,
    left: Vec<Color32>,
    right: Vec<Color32>,
    failed: bool,
}

impl LilyField {
    fn load(&mut self, ctx: &egui::Context) -> bool {
        if self.tex.is_some() {
            return true;
        }
        if self.failed {
            return false;
        }
        let Ok(img) = image::load_from_memory(PICTURE) else {
            self.failed = true;
            return false;
        };
        let img = img.to_rgba8();
        let (w, h) = (img.width(), img.height());
        // The average color of the outer 4% on each side, band by band, then smoothed.
        let edge = |x0: u32, x1: u32| -> Vec<[f32; 3]> {
            (0..BANDS)
                .map(|b| {
                    let (y0, y1) = (b as u32 * h / BANDS as u32, (b as u32 + 1) * h / BANDS as u32);
                    let mut sum = [0f32; 3];
                    let mut n = 0f32;
                    for y in (y0..y1).step_by(2) {
                        for x in (x0..x1).step_by(2) {
                            let p = img.get_pixel(x, y);
                            for c in 0..3 {
                                sum[c] += p[c] as f32;
                            }
                            n += 1.0;
                        }
                    }
                    sum.map(|s| s / n.max(1.0))
                })
                .collect()
        };
        let smooth = |v: Vec<[f32; 3]>| -> Vec<Color32> {
            (0..v.len())
                .map(|i| {
                    let lo = i.saturating_sub(2);
                    let hi = (i + 2).min(v.len() - 1);
                    let mut s = [0f32; 3];
                    for row in &v[lo..=hi] {
                        for c in 0..3 {
                            s[c] += row[c];
                        }
                    }
                    let n = (hi - lo + 1) as f32;
                    Color32::from_rgb((s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8)
                })
                .collect()
        };
        let band = (w / 25).max(1);
        self.left = smooth(edge(0, band));
        self.right = smooth(edge(w - band, w));
        let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
        self.tex = Some(ctx.load_texture("lilies", color, egui::TextureOptions::LINEAR));
        true
    }

    /// Paints the scene; `false` if the picture couldn't be decoded.
    pub fn paint(&mut self, ctx: &egui::Context, painter: &Painter, screen: Rect, t: f32) -> bool {
        if !self.load(ctx) {
            return false;
        }
        let Some(tex) = self.tex.clone() else {
            return false;
        };
        let size = tex.size_vec2();
        let h = screen.height() - TOP;
        let w = h * size.x / size.y;
        let base = Rect::from_min_size(pos2(screen.right() - RIGHT_MARGIN - w, screen.top() + TOP), vec2(w, h));
        // It breathes: a slow zoom and a slight rise and fall.
        let k = 1.0 + 0.012 * (t * TAU / 26.0).sin();
        let art = Rect::from_center_size(base.center() + vec2(0.0, 2.5 * (t * TAU / 33.0).sin()), base.size() * k);
        let at = |p: [f32; 2]| art.min + vec2(p[0] / ORIGINAL[0] * art.width(), p[1] / ORIGINAL[1] * art.height());
        let s = art.width() / ORIGINAL[0];

        self.backdrop(painter, screen, art);
        rays(painter, screen, t);
        fog(painter, screen, screen.top() + screen.height() * 0.46, screen.height() * 0.22, t, 7.0, 10, 0.045);
        feathered(painter, &tex, art);

        // The lilies glow in turn, the Grimoire glints, Nier's eyes shine.
        for (i, f) in FLOWERS.iter().enumerate() {
            let pulse = 0.5 + 0.5 * (t * 0.55 + hash(i as u32 + 40) * TAU).sin();
            halo(painter, at(*f), 34.0 * s, Color32::from_rgb(196, 222, 255), 0.55 * pulse * pulse);
        }
        let glint = (t * 0.8).sin().max(0.0).powi(6);
        glow(painter, at(BOOK), 30.0 * s, Color32::from_rgb(255, 214, 150), 0.25 + 0.5 * glint);
        let eyes = 0.45 + 0.2 * (t * 1.3).sin();
        for e in EYES {
            glow(painter, at(e), 9.0 * s, Color32::from_rgb(90, 205, 255), eyes);
        }

        fog(painter, screen, screen.bottom() - screen.height() * 0.12, screen.height() * 0.24, t, 11.0, 30, 0.08);
        petals(painter, screen, t);
        true
    }

    /// The edge colors, stretched to the window's sides.
    fn backdrop(&self, painter: &Painter, screen: Rect, art: Rect) {
        let n = self.left.len();
        if n == 0 {
            return;
        }
        let mut m = Mesh::default();
        let mut rows: Vec<(f32, Color32, Color32)> = vec![(screen.top(), self.left[0], self.right[0])];
        for i in 0..n {
            let y = art.top() + (i as f32 + 0.5) / n as f32 * art.height();
            rows.push((y, self.left[i], self.right[i]));
        }
        rows.push((screen.bottom(), self.left[n - 1], self.right[n - 1]));
        let xs = [screen.left(), art.left() + 30.0, art.right() - 20.0, screen.right()];
        for (y, l, r) in &rows {
            for (k, x) in xs.iter().enumerate() {
                m.colored_vertex(pos2(*x, *y), if k < 2 { *l } else { *r });
            }
        }
        for row in 0..rows.len() as u32 - 1 {
            for col in 0..3u32 {
                let a = row * 4 + col;
                m.add_triangle(a, a + 1, a + 4);
                m.add_triangle(a + 1, a + 4, a + 5);
            }
        }
        painter.add(m);
    }
}

fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The picture as a grid whose borders fade out, so it melts into the backdrop.
fn feathered(painter: &Painter, tex: &egui::TextureHandle, art: Rect) {
    const COLS: u32 = 20;
    const ROWS: u32 = 30;
    let (left, right, top, bottom) = (70.0, 26.0, 24.0, 40.0);
    let mut m = Mesh::with_texture(tex.id());
    for r in 0..=ROWS {
        let v = r as f32 / ROWS as f32;
        for c in 0..=COLS {
            let u = c as f32 / COLS as f32;
            let (x, y) = (u * art.width(), v * art.height());
            let a = smoothstep(x / left)
                .min(smoothstep((art.width() - x) / right))
                .min(smoothstep(y / top))
                .min(smoothstep((art.height() - y) / bottom));
            m.vertices.push(Vertex {
                pos: art.min + vec2(x, y),
                uv: pos2(u, v),
                color: Color32::WHITE.gamma_multiply(a),
            });
        }
    }
    for r in 0..ROWS {
        for c in 0..COLS {
            let a = r * (COLS + 1) + c;
            let b = a + COLS + 1;
            m.add_triangle(a, a + 1, b);
            m.add_triangle(a + 1, b, b + 1);
        }
    }
    painter.add(m);
}

/// A soft colored halo: a radial gradient from `k` opacity at the center to nothing at the
/// edge (normal blending: it shows on a pale picture, where added light wouldn't).
fn halo(painter: &Painter, c: Pos2, radius: f32, color: Color32, k: f32) {
    const SEGMENTS: u32 = 28;
    // Center, a ring at 45% (a smooth falloff instead of a cone), the edge.
    let k = (k * 0.5).clamp(0.0, 1.0);
    let mut m = Mesh::default();
    m.colored_vertex(c, color.gamma_multiply(k));
    for s in 0..SEGMENTS {
        let a = s as f32 / SEGMENTS as f32 * TAU;
        let d = vec2(a.cos(), a.sin());
        m.colored_vertex(c + d * radius * 0.45, color.gamma_multiply(k * 0.55));
        m.colored_vertex(c + d * radius, Color32::TRANSPARENT);
    }
    for s in 0..SEGMENTS {
        let (i, j) = (1 + 2 * s, 1 + 2 * ((s + 1) % SEGMENTS));
        m.add_triangle(0, i, j);
        m.add_triangle(i, j, i + 1);
        m.add_triangle(j, i + 1, j + 1);
    }
    painter.add(m);
}

/// Light coming through the haze from the top right, slowly turning and pulsing.
fn rays(painter: &Painter, screen: Rect, t: f32) {
    let origin = pos2(screen.right() + 60.0, screen.top() - 80.0);
    let len = screen.width() * 1.3;
    for i in 0..6u32 {
        let a = 2.25 + 0.13 * i as f32 + 0.03 * (t * 0.07 + i as f32 * 1.3).sin();
        let half = 0.025 + 0.03 * hash(i + 70);
        let k = (0.05 + 0.05 * hash(i + 80)) * (0.6 + 0.4 * (t * 0.25 + i as f32 * 2.1).sin());
        let dir = |a: f32| vec2(a.cos(), a.sin());
        let mut m = Mesh::default();
        m.colored_vertex(origin, Color32::TRANSPARENT);
        m.colored_vertex(origin + dir(a - half) * len, Color32::TRANSPARENT);
        m.colored_vertex(origin + dir(a + half) * len, Color32::TRANSPARENT);
        m.colored_vertex(origin + dir(a) * len * 0.45, Color32::from_rgb(255, 252, 240).gamma_multiply(k));
        m.add_triangle(0, 1, 3);
        m.add_triangle(0, 3, 2);
        m.add_triangle(1, 3, 2);
        painter.add(m);
    }
}

/// A band of fog drifting to the right: soft white clouds that wrap around.
#[allow(clippy::too_many_arguments)]
fn fog(painter: &Painter, screen: Rect, y: f32, height: f32, t: f32, speed: f32, seed: u32, k: f32) {
    let span = screen.width() + 600.0;
    for i in 0..12u32 {
        let id = seed * 100 + i;
        let x = screen.left() - 300.0 + (hash(id) * span + t * speed * (0.6 + 0.8 * hash(id + 1))) % span;
        let cy = y + (hash(id + 2) - 0.5) * height * 0.5 + (t * 0.2 + i as f32).sin() * 6.0;
        let r = height * (0.45 + 0.5 * hash(id + 3));
        halo(painter, pos2(x, cy), r, Color32::from_rgb(250, 250, 248), k * 9.0 * (0.6 + 0.4 * hash(id + 4)));
    }
}

/// White petals falling in the wind, fluttering as they turn.
fn petals(painter: &Painter, screen: Rect, t: f32) {
    let (w, h) = (screen.width(), screen.height());
    for i in 0..70u32 {
        let depth = hash(i + 900);
        let size = 3.0 + 8.0 * depth * depth;
        let fall = 12.0 + 30.0 * depth;
        let wind = 10.0 + 20.0 * depth;
        let span_y = h + 60.0;
        let y = screen.top() - 30.0 + (hash(i + 910) * span_y + t * fall) % span_y;
        let span_x = w + 80.0;
        let x0 = hash(i + 920) * span_x + t * wind + (t * (0.6 + hash(i + 930)) + i as f32).sin() * 18.0;
        let x = screen.left() - 40.0 + x0.rem_euclid(span_x);
        let spin = t * (0.4 + 1.2 * hash(i + 940)) + hash(i + 950) * TAU;
        let flip = (t * (0.8 + 1.8 * hash(i + 960)) + i as f32).cos();
        let d = vec2(spin.cos(), spin.sin());
        let side = vec2(-d.y, d.x) * (0.25 + 0.75 * flip.abs());
        let c = pos2(x, y);
        let pts = vec![
            c + d * size,
            c + side * size * 0.42,
            c - d * size * 0.55,
            c - side * size * 0.42,
        ];
        let a = 0.55 + 0.4 * depth;
        painter.add(Shape::convex_polygon(
            pts,
            Color32::from_rgb(252, 252, 250).gamma_multiply(a),
            Stroke::new(0.7, Color32::from_rgb(150, 156, 160).gamma_multiply(a * 0.7)),
        ));
    }
}
