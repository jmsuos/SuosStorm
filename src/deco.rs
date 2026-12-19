//! Decoratie voor de neonthema's: kleurverlopen, de synthwave-zonsondergang met
//! palmbomen (welkomstscherm) en neonlijnen. Alles wordt met egui-vormen getekend,
//! zonder afbeeldingen.

use eframe::egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke};

use crate::theme::{alpha, mix, Theme};

/// Horizontaal verloop over `r` met gelijk verdeelde kleurstops.
pub fn hgradient(p: &Painter, r: Rect, stops: &[Color32]) {
    if stops.len() < 2 || r.width() <= 0.0 {
        return;
    }
    let mut m = Mesh::default();
    let n = stops.len();
    for (i, c) in stops.iter().enumerate() {
        let x = r.left() + r.width() * i as f32 / (n - 1) as f32;
        m.colored_vertex(pos2(x, r.top()), *c);
        m.colored_vertex(pos2(x, r.bottom()), *c);
    }
    for i in 0..n - 1 {
        let b = (i * 2) as u32;
        m.add_triangle(b, b + 1, b + 2);
        m.add_triangle(b + 1, b + 3, b + 2);
    }
    p.add(Shape::mesh(m));
}

/// Verticaal verloop met stops op posities 0.0–1.0.
pub fn vgradient(p: &Painter, r: Rect, stops: &[(f32, Color32)]) {
    if stops.len() < 2 || r.height() <= 0.0 {
        return;
    }
    let mut m = Mesh::default();
    for (t, c) in stops {
        let y = r.top() + r.height() * t;
        m.colored_vertex(pos2(r.left(), y), *c);
        m.colored_vertex(pos2(r.right(), y), *c);
    }
    for i in 0..stops.len() - 1 {
        let b = (i * 2) as u32;
        m.add_triangle(b, b + 1, b + 2);
        m.add_triangle(b + 1, b + 3, b + 2);
    }
    p.add(Shape::mesh(m));
}

/// Dunne neonlijn met zachte gloed (verloop over de themakleuren).
pub fn neon_line(p: &Painter, r: Rect, th: &Theme) {
    let glow = Rect::from_min_max(pos2(r.left(), r.top() - 3.0), pos2(r.right(), r.bottom() + 3.0));
    let soft: Vec<Color32> = th.grad.iter().map(|c| alpha(*c, 40)).collect();
    hgradient(p, glow, &soft);
    hgradient(p, r, &th.grad);
}

/// Eenvoudige deterministische pseudo-random (voor sterren).
fn rnd(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x % 10_000) as f32 / 10_000.0
}

struct Palette {
    sky: [Color32; 4],
    sun_top: Color32,
    sun_bottom: Color32,
    ground: Color32,
    grid: Color32,
    horizon: Color32,
    palm: Color32,
}

fn palette(th: &Theme) -> Palette {
    if th.id == "neon" {
        Palette {
            sky: [
                Color32::from_rgb(0x03, 0x05, 0x10),
                Color32::from_rgb(0x08, 0x10, 0x2C),
                Color32::from_rgb(0x2A, 0x14, 0x5C),
                Color32::from_rgb(0x8A, 0x1E, 0x8C),
            ],
            sun_top: Color32::from_rgb(0x00, 0xF0, 0xFF),
            sun_bottom: Color32::from_rgb(0xFF, 0x2B, 0xD6),
            ground: Color32::from_rgb(0x04, 0x06, 0x12),
            grid: Color32::from_rgb(0x00, 0xF0, 0xFF),
            horizon: Color32::from_rgb(0xFF, 0x2B, 0xD6),
            palm: Color32::from_rgb(0x02, 0x03, 0x0A),
        }
    } else {
        Palette {
            sky: [
                Color32::from_rgb(0x07, 0x08, 0x1E),
                Color32::from_rgb(0x1E, 0x1A, 0x55),
                Color32::from_rgb(0x7A, 0x22, 0x78),
                Color32::from_rgb(0xFF, 0x6A, 0x5C),
            ],
            sun_top: Color32::from_rgb(0xFF, 0xE0, 0x66),
            sun_bottom: Color32::from_rgb(0xFF, 0x2E, 0x97),
            ground: Color32::from_rgb(0x0C, 0x0A, 0x26),
            grid: Color32::from_rgb(0xFF, 0x3D, 0x7F),
            horizon: Color32::from_rgb(0xFF, 0xB0, 0x5C),
            palm: Color32::from_rgb(0x08, 0x03, 0x12),
        }
    }
}

/// Synthwave-zonsondergang: lucht, sterren, (storm,) gestreepte zon, neonraster en palmbomen.
pub fn synthwave(p: &Painter, r: Rect, th: &Theme) {
    let pal = palette(th);
    let horizon = r.top() + r.height() * 0.60;
    let cx = r.center().x;

    // lucht
    let sky = Rect::from_min_max(r.min, pos2(r.right(), horizon));
    vgradient(p, sky, &[(0.0, pal.sky[0]), (0.45, pal.sky[1]), (0.8, pal.sky[2]), (1.0, pal.sky[3])]);

    // sterren
    for i in 0..90u32 {
        let x = r.left() + rnd(i * 3 + 1) * r.width();
        let y = r.top() + rnd(i * 3 + 2) * (horizon - r.top()) * 0.7;
        let s = 0.6 + rnd(i * 3 + 3) * 1.2;
        let a = (60.0 + rnd(i * 7) * 150.0) as u8;
        p.circle_filled(pos2(x, y), s, Color32::from_white_alpha(a));
    }

    // storm (Vice City, zoals in het logo): wolken met bliksem achter de zon
    if th.id == "vice" {
        storm(p, r, horizon, th);
    }

    // zon met gloed
    let rad = (r.width() * 0.17).min(r.height() * 0.30).max(40.0);
    let sc = pos2(cx, horizon - rad * 0.42);
    // zachte gloed: veel dunne lagen met weinig dekking (geen zichtbare ringen)
    let layers = 28;
    for k in (1..=layers).rev() {
        let f = k as f32 / layers as f32;
        let gr = rad * (1.0 + f * 1.1);
        p.circle_filled(sc, gr, alpha(mix(pal.sun_bottom, pal.sky[2], f * 0.5), 5));
    }
    let top = sc.y - rad;
    let bottom = horizon;
    let steps = ((bottom - top) / 1.5).ceil().max(1.0) as usize;
    let mut m = Mesh::default();
    for s in 0..steps {
        let y0 = top + (bottom - top) * s as f32 / steps as f32;
        let y1 = top + (bottom - top) * (s + 1) as f32 / steps as f32;
        let ym = (y0 + y1) / 2.0;
        // strepen in de onderste helft (steeds dikker naar beneden)
        let below = (ym - sc.y) / rad;
        if below > 0.05 {
            let period = 9.0;
            let gap = (below * 6.0).min(5.5);
            let phase = (ym - sc.y).rem_euclid(period);
            if phase < gap {
                continue;
            }
        }
        let dy = ym - sc.y;
        if dy.abs() >= rad {
            continue;
        }
        let half = (rad * rad - dy * dy).sqrt();
        let t = ((ym - top) / (bottom - top)).clamp(0.0, 1.0);
        let col = mix(pal.sun_top, pal.sun_bottom, t);
        let b = m.vertices.len() as u32;
        m.colored_vertex(pos2(sc.x - half, y0), col);
        m.colored_vertex(pos2(sc.x + half, y0), col);
        m.colored_vertex(pos2(sc.x - half, y1), col);
        m.colored_vertex(pos2(sc.x + half, y1), col);
        m.add_triangle(b, b + 1, b + 2);
        m.add_triangle(b + 1, b + 3, b + 2);
    }
    p.add(Shape::mesh(m));

    // grond met perspectiefraster
    let ground = Rect::from_min_max(pos2(r.left(), horizon), r.max);
    vgradient(p, ground, &[(0.0, mix(pal.ground, pal.sky[2], 0.35)), (0.25, pal.ground), (1.0, pal.ground)]);
    let rows = 14;
    for i in 1..=rows {
        let f = (i as f32 / rows as f32).powf(2.2);
        let y = horizon + f * (r.bottom() - horizon);
        let a = (40.0 + f * 160.0) as u8;
        p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0 + f, alpha(pal.grid, a)));
    }
    let cols = 16;
    let spread = r.width() * 2.2;
    for j in -cols..=cols {
        let fx = j as f32 / cols as f32;
        let x_bottom = cx + fx * spread / 2.0;
        let x_top = cx + fx * r.width() * 0.06;
        let a = (150.0 - fx.abs() * 90.0).max(30.0) as u8;
        p.line_segment([pos2(x_top, horizon), pos2(x_bottom, r.bottom())], Stroke::new(1.0_f32, alpha(pal.grid, a)));
    }
    // horizonlijn met gloed
    p.line_segment([pos2(r.left(), horizon), pos2(r.right(), horizon)], Stroke::new(6.0_f32, alpha(pal.horizon, 50)));
    p.line_segment([pos2(r.left(), horizon), pos2(r.right(), horizon)], Stroke::new(1.5_f32, pal.horizon));

    // palmbomen (silhouet)
    let h = r.height();
    palm(p, pos2(r.left() + r.width() * 0.07, r.bottom() + 8.0), h * 0.78, 0.22, pal.palm);
    palm(p, pos2(r.left() + r.width() * 0.17, r.bottom() + 8.0), h * 0.52, -0.10, pal.palm);
    palm(p, pos2(r.right() - r.width() * 0.08, r.bottom() + 8.0), h * 0.70, -0.24, pal.palm);
}

/// Donkere stormwolken bovenin met twee bliksemschichten (vast patroon, geen animatie).
fn storm(p: &Painter, r: Rect, horizon: f32, th: &Theme) {
    let sky_h = horizon - r.top();
    let cloud = Color32::from_rgb(0x2A, 0x2C, 0x6A);
    let rim = th.brand_purple;
    // wolkenbanken: overlappende cirkels in drie dekkende lagen (paarse rand eronder,
    // lichtere bovenkant, donkere kern), zodat er geen naden zichtbaar zijn
    let banks = [(0.12_f32, 0.16_f32, 0.30_f32), (0.86, 0.12, 0.34), (0.62, 0.05, 0.22)];
    let puffs: Vec<(Pos2, f32)> = banks
        .iter()
        .enumerate()
        .flat_map(|(k, &(fx, fy, w))| {
            let c0 = pos2(r.left() + fx * r.width(), r.top() + fy * sky_h);
            let width = w * r.width();
            (0..9u32).map(move |i| {
                let t = i as f32 / 8.0 - 0.5;
                let rad = width * (0.14 + 0.08 * rnd(k as u32 * 31 + i)) * (1.0 - t.abs() * 0.8);
                (pos2(c0.x + t * width, c0.y - (1.0 - (t * 2.0).abs()) * rad * 0.5), rad)
            })
        })
        .collect();
    for &(c, rad) in &puffs {
        p.circle_filled(c + vec2(0.0, rad * 0.16), rad, mix(cloud, rim, 0.55));
    }
    for &(c, rad) in &puffs {
        p.circle_filled(c - vec2(0.0, rad * 0.06), rad, mix(cloud, Color32::from_rgb(0x8A, 0x90, 0xD8), 0.35));
    }
    for &(c, rad) in &puffs {
        p.circle_filled(c + vec2(0.0, rad * 0.04), rad * 0.97, cloud);
    }
    // bliksem: zigzag met gloed, vanaf de wolken omlaag
    for (k, (fx, len, lean)) in [(0.16_f32, 0.55_f32, 0.10_f32), (0.82, 0.62, -0.12)].iter().enumerate() {
        let mut pts = vec![pos2(r.left() + fx * r.width(), r.top() + 0.18 * sky_h)];
        let steps = 7;
        for i in 1..=steps {
            let f = i as f32 / steps as f32;
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let jitter = (0.4 + rnd(k as u32 * 17 + i as u32)) * 0.025 * r.width() * side;
            let prev = pts[pts.len() - 1];
            let y = r.top() + (0.18 + len * f) * sky_h;
            pts.push(pos2(prev.x + jitter + lean * r.width() * 0.05, y));
        }
        for (w, a) in [(14.0_f32, 18u8), (7.0, 45), (3.0, 140)] {
            p.add(Shape::line(pts.clone(), Stroke::new(w, alpha(th.accent2, a))));
        }
        p.add(Shape::line(pts, Stroke::new(1.4_f32, Color32::from_rgb(0xE6, 0xF8, 0xFF))));
    }
}

/// Punt op een kwadratische Bézier-curve.
fn bez(a: Pos2, c: Pos2, b: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    pos2(u * u * a.x + 2.0 * u * t * c.x + t * t * b.x, u * u * a.y + 2.0 * u * t * c.y + t * t * b.y)
}

/// Strook langs een pad met afnemende breedte, als losse convexe vierhoeken.
fn ribbon(p: &Painter, pts: &[Pos2], width: impl Fn(f32) -> f32, col: Color32) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let normal = |i: usize| {
        let a = pts[i.saturating_sub(1)];
        let b = pts[(i + 1).min(n - 1)];
        let d = (b - a).normalized();
        vec2(-d.y, d.x)
    };
    for i in 0..n - 1 {
        let (t0, t1) = (i as f32 / (n - 1) as f32, (i + 1) as f32 / (n - 1) as f32);
        let (n0, n1) = (normal(i), normal(i + 1));
        let (w0, w1) = (width(t0), width(t1));
        let quad = vec![pts[i] + n0 * w0, pts[i + 1] + n1 * w1, pts[i + 1] - n1 * w1, pts[i] - n0 * w0];
        p.add(Shape::convex_polygon(quad, col, Stroke::NONE));
    }
}

fn palm(p: &Painter, base: Pos2, height: f32, lean: f32, col: Color32) {
    let top = pos2(base.x + lean * height, base.y - height);
    let ctrl = pos2(base.x + lean * height * 0.15, base.y - height * 0.55);
    let trunk: Vec<Pos2> = (0..=24).map(|i| bez(base, ctrl, top, i as f32 / 24.0)).collect();
    let tw = (height * 0.025).max(3.0);
    ribbon(p, &trunk, |t| tw * (1.0 - 0.45 * t), col);
    // bladeren: gebogen, hangend
    let leaf_len = height * 0.36;
    let angles: [f32; 9] = [-170.0, -145.0, -120.0, -95.0, -70.0, -45.0, -20.0, 5.0, 25.0];
    for (k, a) in angles.iter().enumerate() {
        let ang = a.to_radians() + lean * 0.6;
        let dir = vec2(ang.cos(), ang.sin());
        let len = leaf_len * (0.8 + 0.25 * ((k as f32 * 1.7).sin().abs()));
        let droop = len * 0.55;
        let pts: Vec<Pos2> = (0..=16)
            .map(|i| {
                let t = i as f32 / 16.0;
                top + dir * len * t + vec2(0.0, droop * t * t)
            })
            .collect();
        let w = len * 0.075;
        ribbon(p, &pts, |t| w * (std::f32::consts::PI * t.max(0.08)).sin().max(0.15) * (1.0 - 0.3 * t), col);
    }
    // kokosnoten
    for (dx, dy) in [(-0.012, 0.010), (0.010, 0.014), (0.0, 0.022)] {
        p.circle_filled(pos2(top.x + dx * height, top.y + dy * height), (height * 0.012).max(2.0), col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    /// De scène moet zonder paniek tekenen, ook bij kleine of lege rechthoeken.
    #[test]
    fn draws_without_panic() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for t in crate::theme::THEMES {
                    for r in [Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0)), Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0))] {
                        synthwave(ui.painter(), r, t);
                        neon_line(ui.painter(), Rect::from_min_size(r.min, vec2(r.width(), 2.0)), t);
                    }
                }
            });
        });
    }
}
