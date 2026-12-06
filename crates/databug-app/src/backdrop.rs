//! Moving backgrounds for the animated themes (Night sky, Hacker,
//! Synthwave). They are painted first, under the panels, which those themes
//! make see-through. Nothing is stored between frames: every star, raindrop
//! and grid line is worked out from the time and a hash, so the scenes cost
//! no memory and look the same after a resize.

use crate::theme::ThemeKind;
use eframe::egui::{self, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::time::Duration;

/// About 30 frames a second: smooth enough, and light on the CPU.
const FRAME: Duration = Duration::from_millis(33);

/// Paint `kind`'s scene behind everything, if it has one. `radius` is the
/// window's painted corner radius (0 when the system draws the corners).
pub fn paint(ctx: &egui::Context, kind: ThemeKind, radius: u8) {
    if !kind.animated() {
        return;
    }
    let screen = ctx.screen_rect();
    let painter = ctx.layer_painter(egui::LayerId::background());
    let t = ctx.input(|i| i.time);
    let scene = Scene { rect: screen, radius: radius as f32 };
    let mut shapes = Vec::new();
    match kind {
        ThemeKind::NightSky => scene.night_sky(t, &mut shapes),
        ThemeKind::Hacker => scene.hacker(ctx, t, &mut shapes),
        ThemeKind::Synthwave => scene.synthwave(t, &mut shapes),
        _ => {}
    }
    painter.extend(shapes);
    // slower while another app is in front
    let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
    ctx.request_repaint_after(if focused { FRAME } else { FRAME * 3 });
}

struct Scene {
    rect: Rect,
    radius: f32,
}

impl Scene {
    /// The window less its painted corners' top and bottom strips, where a
    /// square gradient would show past the rounded corners.
    fn inner(&self) -> Rect {
        self.rect.shrink2(vec2(0.0, self.radius))
    }

    /// Whether `p` falls in one of the window's rounded-off corners.
    fn in_corner(&self, p: Pos2) -> bool {
        let r = self.radius + 2.0;
        if r <= 2.0 {
            return false;
        }
        let (x, y) = (p.x - self.rect.left(), p.y - self.rect.top());
        let (w, h) = (self.rect.width(), self.rect.height());
        (x < r || x > w - r) && (y < r || y > h - r)
    }

    fn base(&self, color: Color32, out: &mut Vec<Shape>) {
        out.push(Shape::rect_filled(self.rect, CornerRadius::same(self.radius as u8), color));
    }

    // ---------- Night sky ----------

    fn night_sky(&self, t: f64, out: &mut Vec<Shape>) {
        let r = self.rect;
        self.base(rgb(0x03050F), out);
        let mut mesh = Mesh::default();
        let sky = self.inner();
        let mid = pos2(sky.right(), sky.top() + sky.height() * 0.55);
        gradient(&mut mesh, Rect::from_min_max(sky.min, mid), rgb(0x02040D), rgb(0x0B1433));
        gradient(&mut mesh, Rect::from_min_max(pos2(sky.left(), mid.y), sky.max), rgb(0x0B1433), rgb(0x1A1A40));
        // nebulae: big soft clouds of color drifting slowly sideways
        for i in 0..5u32 {
            let speed = 3.0 + hash01(i, 1) as f64 * 5.0;
            let span = r.width() as f64 + 900.0;
            let x = r.left() as f64 - 450.0 + (hash01(i, 2) as f64 * span + t * speed).rem_euclid(span);
            let y = r.top() + r.height() * (0.15 + 0.7 * hash01(i, 3));
            let size = 260.0 + 260.0 * hash01(i, 4);
            let color = [rgb(0x3A2A7A), rgb(0x1E4C8C), rgb(0x6A2A6E), rgb(0x24306E), rgb(0x2F5A7A)][i as usize];
            let pulse = 0.75 + 0.25 * ((t * 0.2 + i as f64).sin() as f32);
            glow(&mut mesh, pos2(x as f32, y), size, color.gamma_multiply(0.6 * pulse));
        }
        out.push(Shape::mesh(mesh));

        // stars: drift left slowly and twinkle
        let count = ((r.width() * r.height()) / 1800.0) as u32;
        let drift = (t * 4.0) as f32;
        let mut dots = Mesh::default();
        for i in 0..count {
            let size = 0.8 + 1.8 * hash01(i, 11).powi(3);
            let speed = 0.4 + size; // nearer (bigger) stars move faster
            let x = r.left() + (hash01(i, 12) * r.width() - drift * speed).rem_euclid(r.width());
            let y = r.top() + hash01(i, 13) * r.height();
            let p = pos2(x, y);
            if self.in_corner(p) {
                continue;
            }
            let twinkle = 0.55 + 0.45 * ((t * (0.8 + 2.5 * hash01(i, 14) as f64) + 10.0 * hash01(i, 15) as f64).sin() as f32);
            let tint = match i % 9 {
                0 => rgb(0xFFE7B0),
                1 => rgb(0xB8D0FF),
                _ => rgb(0xF4F6FF),
            };
            let c = tint.gamma_multiply(twinkle * (0.6 + 0.4 * hash01(i, 16)));
            if size > 1.5 {
                glow(&mut dots, p, size * 5.0, c.gamma_multiply(0.35));
            }
            disc(&mut dots, p, size, c);
        }
        out.push(Shape::mesh(dots));

        // a shooting star every few seconds, somewhere new each time
        let period = 5.0;
        let n = (t / period).floor() as u32;
        let age = (t % period) as f32;
        if age < 1.1 {
            let start = pos2(r.left() + r.width() * (0.15 + 0.7 * hash01(n, 21)), r.top() + r.height() * (0.05 + 0.35 * hash01(n, 22)));
            let dir = vec2(-0.85 - 0.3 * hash01(n, 23), 0.45).normalized();
            let travel = 260.0 + 220.0 * hash01(n, 24);
            let k = age / 1.1;
            let head = start + dir * travel * k;
            let fade = (1.0 - k).min(k * 6.0).clamp(0.0, 1.0);
            let segments = 14;
            for s in 0..segments {
                let a = s as f32 / segments as f32;
                let b = (s + 1) as f32 / segments as f32;
                let p0 = head - dir * 120.0 * a;
                let p1 = head - dir * 120.0 * b;
                let c = Color32::from_rgb(0xF4, 0xF6, 0xFF).gamma_multiply(fade * (1.0 - a));
                out.push(Shape::line_segment([p0, p1], Stroke::new(2.0_f32 * (1.0 - a) + 0.4, c)));
            }
        }
    }

    // ---------- Hacker ----------

    fn hacker(&self, ctx: &egui::Context, t: f64, out: &mut Vec<Shape>) {
        let r = self.rect;
        self.base(rgb(0x000000), out);
        // the bundled fonts have no katakana, so the rain is letters, digits and symbols
        const GLYPHS: &[char] = &[
            '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'A', 'B', 'C', 'D', 'E', 'F', 'H', 'K', 'L', 'M', 'N', 'R', 'T', 'V', 'X', 'Z', 'q', 'w', 'z', ':', '=', '+', '<', '>', '*', '|', '$', '#', '%', '&', '?', '{', '}', '[', ']', '/', '\\', '~',
        ];
        let font = FontId::monospace(15.0);
        // lay each glyph out once in the placeholder color, so one cached
        // galley can be painted in any shade
        let galleys: Vec<_> = ctx.fonts(|f| GLYPHS.iter().map(|c| f.layout_no_wrap(c.to_string(), font.clone(), Color32::PLACEHOLDER)).collect());
        let (cw, rh) = (17.0_f32, 19.0_f32);
        let cols = (r.width() / cw).ceil() as u32 + 1;
        let rows = (r.height() / rh).ceil() as i64 + 1;
        for col in 0..cols {
            // two drops per column, at their own speeds
            for drop in 0..2u32 {
                let seed = col * 7 + drop * 131;
                let speed = 5.0 + 13.0 * hash01(seed, 1) as f64; // rows per second
                let trail = 8 + (hash01(seed, 2) * 22.0) as i64;
                let cycle = rows + trail + (hash01(seed, 3) * 30.0) as i64;
                let head = ((t * speed + hash01(seed, 4) as f64 * cycle as f64) % cycle as f64) as i64 - trail / 2;
                let x = r.left() + col as f32 * cw;
                for k in 0..trail {
                    let row = head - k;
                    if row < 0 || row >= rows {
                        continue;
                    }
                    let pos = pos2(x, r.top() + row as f32 * rh);
                    if self.in_corner(pos) || self.in_corner(pos + vec2(cw, rh)) {
                        continue;
                    }
                    // glyphs change now and then while they fall
                    let flicker = (t * (2.0 + 6.0 * hash01(seed + row as u32, 5) as f64)) as u32;
                    let g = &galleys[(hash(col, row as u32 ^ flicker.wrapping_mul(2654435761)) as usize) % galleys.len()];
                    let fade = 1.0 - k as f32 / trail as f32;
                    let color = if k == 0 { Color32::from_rgb(0xD8, 0xFF, 0xE0) } else { Color32::from_rgb(0x22, 0xFF, 0x55).gamma_multiply(0.85 * fade.powf(1.6)) };
                    out.push(Shape::galley(pos, g.clone(), color));
                }
            }
        }
    }

    // ---------- Synthwave ----------

    fn synthwave(&self, t: f64, out: &mut Vec<Shape>) {
        let r = self.rect;
        self.base(rgb(0x0B0217), out);
        let inner = self.inner();
        let horizon = r.top() + r.height() * 0.62;
        let mut mesh = Mesh::default();
        let mid = r.top() + r.height() * 0.35;
        gradient(&mut mesh, Rect::from_x_y_ranges(inner.x_range(), inner.top()..=mid), rgb(0x0B0217), rgb(0x2A0845));
        gradient(&mut mesh, Rect::from_x_y_ranges(inner.x_range(), mid..=horizon), rgb(0x2A0845), rgb(0x8A1F6E));
        gradient(&mut mesh, Rect::from_x_y_ranges(inner.x_range(), horizon..=inner.bottom()), rgb(0x1A0530), rgb(0x0B0217));
        out.push(Shape::mesh(mesh));

        // a few stars in the upper sky
        let mut stars = Mesh::default();
        for i in 0..90u32 {
            let p = pos2(r.left() + hash01(i, 31) * r.width(), r.top() + hash01(i, 32) * (horizon - r.top()) * 0.75);
            if self.in_corner(p) {
                continue;
            }
            let tw = 0.5 + 0.5 * ((t * (1.0 + hash01(i, 33) as f64 * 2.0) + i as f64).sin() as f32);
            disc(&mut stars, p, 0.6 + hash01(i, 34) * 0.9, Color32::from_rgb(0xFF, 0xE6, 0xFA).gamma_multiply(0.3 + 0.6 * tw));
        }
        out.push(Shape::mesh(stars));

        // the sun: a yellow-to-pink disc cut by stripes that drift down
        let sr = (r.width().min(r.height()) * 0.24).max(80.0);
        let center = pos2(r.center().x, horizon - sr * 0.42);
        let mut sun = Mesh::default();
        glow(&mut sun, center, sr * 2.0, rgb(0xFF2E88).gamma_multiply(0.45));
        let step = 2.0;
        let mut y = center.y - sr;
        let shift = (t * 6.0) as f32;
        while y < horizon.min(center.y + sr) {
            let dy = (y + step / 2.0) - center.y;
            let half = (sr * sr - dy * dy).max(0.0).sqrt();
            let k = (y - (center.y - sr)) / (2.0 * sr);
            // stripes only in the lower part, thicker toward the bottom
            let below = dy / sr;
            let band = 16.0;
            let gap = if below > -0.05 { (below + 0.05) * 9.0 } else { 0.0 };
            let phase = (y - center.y + shift).rem_euclid(band);
            if phase >= gap {
                let c = lerp(rgb(0xFFE45C), rgb(0xFF2975), k.clamp(0.0, 1.0));
                let row = Rect::from_min_max(pos2(center.x - half, y), pos2(center.x + half, (y + step).min(horizon)));
                gradient(&mut sun, row, c, c);
            }
            y += step;
        }
        out.push(Shape::mesh(sun));

        // the floor: a neon grid racing toward the viewer
        let bottom = inner.bottom();
        let depth = bottom - horizon;
        let line = rgb(0xFF3FD0);
        let phase = (t * 0.9).fract() as f32;
        for i in 0..24 {
            let z = i as f32 + 1.0 - phase;
            let y = horizon + depth * (1.2 / z).min(1.0);
            if y > bottom || y <= horizon + 0.5 {
                continue;
            }
            let a = ((y - horizon) / depth).powf(0.6);
            out.push(Shape::line_segment([pos2(inner.left(), y), pos2(inner.right(), y)], Stroke::new(1.0_f32 + a * 1.4, line.gamma_multiply(0.25 + 0.65 * a))));
        }
        let vx = r.center().x;
        let spread = r.width() * 0.11;
        for j in -16..=16 {
            let xb = vx + j as f32 * spread * 1.6;
            out.push(Shape::line_segment([pos2(vx + j as f32 * spread * 0.08, horizon), pos2(xb, bottom)], Stroke::new(1.5_f32, line.gamma_multiply(0.75))));
        }
        // the horizon's glow line
        out.push(Shape::line_segment([pos2(inner.left(), horizon), pos2(inner.right(), horizon)], Stroke::new(2.0_f32, rgb(0xFF7AE0))));
    }
}

/// A vertical gradient filling `rect`.
fn gradient(mesh: &mut Mesh, rect: Rect, top: Color32, bottom: Color32) {
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i + 1, i + 2, i + 3);
}

/// A soft round glow: `color` at the center fading to nothing at `radius`.
fn glow(mesh: &mut Mesh, center: Pos2, radius: f32, color: Color32) {
    fan(mesh, center, radius, color, Color32::TRANSPARENT, 28);
}

/// A small filled circle.
fn disc(mesh: &mut Mesh, center: Pos2, radius: f32, color: Color32) {
    fan(mesh, center, radius, color, color, 8);
}

fn fan(mesh: &mut Mesh, center: Pos2, radius: f32, inner: Color32, outer: Color32, n: u32) {
    let c = mesh.vertices.len() as u32;
    mesh.colored_vertex(center, inner);
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + vec2(a.cos(), a.sin()) * radius, outer);
    }
    for k in 0..n {
        mesh.add_triangle(c, c + 1 + k, c + 1 + (k + 1) % n);
    }
}

fn lerp(a: Color32, b: Color32, k: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// A well-mixed 32-bit hash of two numbers.
fn hash(a: u32, b: u32) -> u32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B).rotate_left(13);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

/// A repeatable number in 0..1 for item `i` and purpose `salt`.
fn hash01(i: u32, salt: u32) -> f32 {
    (hash(i, salt) >> 8) as f32 / (1u32 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_spread_over_the_unit_range() {
        let v: Vec<f32> = (0..2000).map(|i| hash01(i, 7)).collect();
        assert!(v.iter().all(|x| (0.0..1.0).contains(x)));
        let low = v.iter().filter(|x| **x < 0.5).count();
        assert!((800..1200).contains(&low), "{low}");
    }

    #[test]
    fn only_the_moving_themes_are_animated() {
        let moving: Vec<_> = ThemeKind::ALL.into_iter().filter(|k| k.animated()).collect();
        assert_eq!(moving, [ThemeKind::NightSky, ThemeKind::Hacker, ThemeKind::Synthwave]);
    }
}
