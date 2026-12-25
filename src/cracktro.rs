//! Cracktro « ABOUT » — MEGA DÉMO SUR UN SEUL ÉCRAN.
//! Tous les effets sont visibles simultanément : le fond et les panneaux
//! (tunnel, rotozoomer + eau, Star Wars, BOBs, vector balls, shading,
//! morphing) sont dessinés par `shaders/cracktro.frag` ; l'overlay 2D ajoute
//! le logo ondulant, les scrollers sinusoïdal et rebondissant/swing, les
//! vecteurs Glenz, le crawl Star Wars et les quatre boîtes ASCII / ANSI.

use crate::ui::{UiBuilder, UiAction, F_BOLD, F_DISPLAY, F_MONO, F_SEMI};
use bytemuck::{Pod, Zeroable};

// Rectangles normalisés (x0, y0, x1, y1) — miroir exact de cracktro.frag.
const R_TUNNEL: [f32; 4] = [0.00833, 0.13519, 0.18333, 0.39444];
const R_ROTO: [f32; 4] = [0.18750, 0.13519, 0.36250, 0.39444];
const R_STAR: [f32; 4] = [0.36667, 0.13519, 0.72083, 0.39444];
const R_BOBS: [f32; 4] = [0.72500, 0.13519, 0.99167, 0.39444];
const R_VBALL: [f32; 4] = [0.00833, 0.40185, 0.18333, 0.66111];
const R_GLENZ: [f32; 4] = [0.18750, 0.40185, 0.36250, 0.66111];
const R_SHADE: [f32; 4] = [0.36667, 0.40185, 0.57500, 0.66111];
const R_MORPH: [f32; 4] = [0.57917, 0.40185, 0.72083, 0.66111];
const R_BANNER: [f32; 4] = [0.00833, 0.04815, 0.99167, 0.12778];
const R_STRIP: [f32; 4] = [0.00833, 0.66852, 0.99167, 0.79444];

/// Période du fondu global (fades) et de la boucle du crawl Star Wars.
const FADE_PERIOD: f32 = 24.0;
const FADE_TIME: f32 = 1.1;
const STAR_PERIOD: f32 = 15.5;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct CracktroParams {
    pub time: f32,
    pub fade: f32,
    pub aspect: f32,
    pub width: f32,
    pub height: f32,
    pub p0: f32,
    pub p1: f32,
    pub p2: f32,
}

pub struct Cracktro {
    pub time: f32,
}

impl Cracktro {
    pub fn new(start_time: f32) -> Self {
        Self { time: start_time.max(0.0) }
    }

    pub fn update(&mut self, dt: f32) {
        self.time += dt;
    }

    /// Fondu périodique : apparition / disparition tramée toutes les 24 s.
    pub fn fade(&self) -> f32 {
        let ft = self.time.rem_euclid(FADE_PERIOD);
        smoothstep(0.0, FADE_TIME, ft) * smoothstep(0.0, FADE_TIME, FADE_PERIOD - ft)
    }

    pub fn params(&self, width: f32, height: f32) -> CracktroParams {
        CracktroParams {
            time: self.time,
            fade: self.fade(),
            aspect: width / height.max(1.0),
            width,
            height,
            p0: 0.0,
            p1: 0.0,
            p2: 0.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Palette & utilitaires
// ---------------------------------------------------------------------------
const C_WHITE: [f32; 4] = [0.95, 0.97, 1.0, 1.0];
const C_YELLOW: [f32; 4] = [1.0, 0.82, 0.22, 1.0];
const C_CYAN: [f32; 4] = [0.28, 0.86, 1.0, 1.0];
const C_MAGENTA: [f32; 4] = [1.0, 0.30, 0.72, 1.0];
const C_GREEN: [f32; 4] = [0.45, 1.0, 0.64, 1.0];
const C_DIM: [f32; 4] = [0.72, 0.78, 0.92, 1.0];
const C_GOLD_GLOW: [f32; 4] = [1.0, 0.72, 0.25, 1.0];

fn a(c: [f32; 4], alpha: f32) -> [f32; 4] {
    [c[0], c[1], c[2], c[3] * alpha]
}
fn mixc(x: [f32; 4], y: [f32; 4], t: f32) -> [f32; 4] {
    [
        x[0] + (y[0] - x[0]) * t,
        x[1] + (y[1] - x[1]) * t,
        x[2] + (y[2] - x[2]) * t,
        x[3] + (y[3] - x[3]) * t,
    ]
}
fn pal(t: f32, alpha: f32) -> [f32; 4] {
    let f = |o: f32| 0.5 + 0.5 * (std::f32::consts::TAU * (t + o)).cos();
    [f(0.0), f(0.33), f(0.67), alpha]
}
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn rpx(ui: &UiBuilder, px: f32) -> u32 {
    (px * ui.scale).round().max(1.0) as u32
}
fn line_box(ui: &mut UiBuilder, font: usize, px: f32) -> (f32, f32) {
    let r = rpx(ui, px);
    let (asc, desc, _) = ui.atlas.line_metrics(font, r);
    (asc / ui.scale, (asc - desc) / ui.scale)
}
fn measure(ui: &mut UiBuilder, font: usize, r: u32, text: &str) -> f32 {
    let mut w = 0.0f32;
    for ch in text.chars() {
        w += ui.atlas.glyph(font, r, ch).advance;
    }
    w / ui.scale
}
fn rect_px(wl: f32, hl: f32, r: [f32; 4]) -> (f32, f32, f32, f32) {
    (r[0] * wl, r[1] * hl, r[2] * wl, r[3] * hl)
}
fn expand_quad(q: [[f32; 2]; 4], extra: f32) -> [[f32; 2]; 4] {
    let cx = (q[0][0] + q[1][0] + q[2][0] + q[3][0]) * 0.25;
    let cy = (q[0][1] + q[1][1] + q[2][1] + q[3][1]) * 0.25;
    let w = ((q[1][0] - q[0][0]).powi(2) + (q[1][1] - q[0][1]).powi(2)).sqrt().max(1.0);
    let h = ((q[3][0] - q[0][0]).powi(2) + (q[3][1] - q[0][1]).powi(2)).sqrt().max(1.0);
    let fx = 1.0 + 2.0 * extra / w;
    let fy = 1.0 + 2.0 * extra / h;
    [
        [cx + (q[0][0] - cx) * fx, cy + (q[0][1] - cy) * fy],
        [cx + (q[1][0] - cx) * fx, cy + (q[1][1] - cy) * fy],
        [cx + (q[2][0] - cx) * fx, cy + (q[2][1] - cy) * fy],
        [cx + (q[3][0] - cx) * fx, cy + (q[3][1] - cy) * fy],
    ]
}
fn offset_quad(q: [[f32; 2]; 4], dx: f32, dy: f32) -> [[f32; 2]; 4] {
    [[q[0][0] + dx, q[0][1] + dy], [q[1][0] + dx, q[1][1] + dy], [q[2][0] + dx, q[2][1] + dy], [q[3][0] + dx, q[3][1] + dy]]
}
fn rotate_point(p: [f32; 2], c: [f32; 2], ang: f32) -> [f32; 2] {
    let (s, co) = ang.sin_cos();
    let dx = p[0] - c[0];
    let dy = p[1] - c[1];
    [c[0] + dx * co - dy * s, c[1] + dx * s + dy * co]
}
fn glyph_corners(x0: f32, y0: f32, x1: f32, y1: f32) -> [[f32; 2]; 4] {
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

fn glyph_with_fx(ui: &mut UiBuilder, corners: [[f32; 2]; 4], uv: [f32; 4], color: [f32; 4], glow: [f32; 4], alpha: f32) {
    let col = a(color, alpha);
    if col[3] <= 0.003 {
        return;
    }
    let sh = offset_quad(expand_quad(corners, 1.5), 2.5, 3.5);
    ui.push_textured_quad(sh, uv, [0.0, 0.0, 0.02, 0.62 * alpha]);
    ui.push_textured_quad(expand_quad(corners, 6.5), uv, a(glow, 0.10 * alpha));
    ui.push_textured_quad(expand_quad(corners, 2.8), uv, a(glow, 0.16 * alpha));
    ui.push_textured_quad(corners, uv, col);
}

fn text_with_shadow(ui: &mut UiBuilder, x: f32, top: f32, text: &str, font: usize, px: f32, color: [f32; 4], alpha: f32) {
    ui.text(x + 1.5, top + 2.0, text, font, px, [0.0, 0.0, 0.02, 0.72 * alpha]);
    ui.text(x, top, text, font, px, a(color, alpha));
}

// ---------------------------------------------------------------------------
// Chrome : barre supérieure, bouton RETOUR, aide en bas (pas de scènes)
// ---------------------------------------------------------------------------
fn draw_chrome(ui: &mut UiBuilder, wl: f32, hl: f32, time: f32, alpha: f32) {
    let bx = 14.0;
    let by = 6.0;
    let bw = wl - 28.0;
    let bh = 42.0;
    ui.glow(bx, by, bw, bh, 15.0, 9.0, a(C_CYAN, 0.05 * alpha));
    ui.round_rect(bx, by, bw, bh, 15.0, [0.015, 0.022, 0.065, 0.78 * alpha]);
    ui.round_stroke(bx, by, bw, bh, 15.0, 1.2, a(C_CYAN, 0.32 * alpha));
    let title = "NEON CHOMP RT  ·  CRACKTRO MEGA DEMO  ·  TOUS LES EFFETS SUR UN SEUL ÉCRAN";
    ui.text_left_cy(bx + 18.0, by + bh * 0.5, title, F_SEMI, 14.0, a(C_CYAN, 0.95 * alpha));
    ui.pac_icon(bx + bw - 206.0, by + bh * 0.5, 8.0, 0.25 + 0.30 * (time * 7.0).sin().abs(), a(C_YELLOW, 0.95 * alpha));

    // Bouton RETOUR
    let rw = 170.0;
    let rh = 30.0;
    let rx = bx + bw - rw - 7.0;
    let ry = by + 6.0;
    let hov = ui
        .mouse_logical()
        .map(|(mx, my)| mx >= rx && mx <= rx + rw && my >= ry && my <= ry + rh)
        .unwrap_or(false);
    if hov {
        ui.glow(rx, ry, rw, rh, 15.0, 8.0, a(C_MAGENTA, 0.24));
    }
    ui.round_rect(rx, ry, rw, rh, 15.0, if hov { [0.24, 0.06, 0.16, 0.95] } else { [0.06, 0.08, 0.18, 0.92] });
    ui.round_stroke(rx, ry, rw, rh, 15.0, 1.3, a(if hov { C_MAGENTA } else { C_CYAN }, 0.8 * alpha));
    ui.text_center_cy(rx + rw * 0.5, ry + rh * 0.5, "RETOUR  ·  ÉCHAP", F_BOLD, 13.0, a(C_WHITE, 0.95 * alpha), 0.8);
    ui.add_hit_region(rx, ry, rw, rh, UiAction::CloseAbout);

    // Aide en bas
    let hint = "ÉCHAP / ENTRÉE / F1 : RETOUR   ·   F8 : TRICHE   ·   M : SON   ·   F11 : PLEIN ÉCRAN";
    let hw = ui.text_width_tracked(hint, F_SEMI, 13.0, 0.8);
    ui.round_rect(wl * 0.5 - hw * 0.5 - 18.0, hl - 39.0, hw + 36.0, 26.0, 13.0, [0.010, 0.014, 0.045, 0.76 * alpha]);
    ui.round_stroke(wl * 0.5 - hw * 0.5 - 18.0, hl - 39.0, hw + 36.0, 26.0, 13.0, 1.0, a(C_CYAN, 0.25 * alpha));
    ui.text_centered_tracked(wl * 0.5, hl - 34.5, hint, F_SEMI, 13.0, a(C_DIM, 0.92 * alpha), 0.8);
}

// ---------------------------------------------------------------------------
// Étiquette de panneau (petite pastille en haut à gauche)
// ---------------------------------------------------------------------------
fn panel_label(ui: &mut UiBuilder, x: f32, y: f32, text: &str, accent: [f32; 4], fade: f32) {
    let w = ui.text_width_tracked(text, F_BOLD, 13.5, 1.2);
    ui.round_rect(x + 7.0, y + 6.0, w + 22.0, 25.0, 12.5, [0.010, 0.014, 0.045, 0.82 * fade]);
    ui.round_stroke(x + 7.0, y + 6.0, w + 22.0, 25.0, 12.5, 1.1, a(accent, 0.65 * fade));
    ui.text_centered_tracked(x + 7.0 + (w + 22.0) * 0.5, y + 18.5 - 8.0, text, F_BOLD, 13.5, a(C_WHITE, 0.96 * fade), 1.2);
}

// ---------------------------------------------------------------------------
// Logo ondulant / distordu
// ---------------------------------------------------------------------------
fn draw_wave_logo(ui: &mut UiBuilder, cx: f32, top: f32, text: &str, font: usize, px: f32, t: f32, amp: f32, freq: f32, alpha: f32) {
    let r = rpx(ui, px);
    let (ascent, _lh) = line_box(ui, font, px);
    let total_w = measure(ui, font, r, text);
    let mut pen = cx - total_w * 0.5;
    let base_y = top + ascent;
    for (i, ch) in text.chars().enumerate() {
        let g = ui.atlas.glyph(font, r, ch);
        let adv = g.advance / ui.scale;
        if g.w > 0 && g.h > 0 {
            let x0 = pen + g.xmin as f32 / ui.scale;
            let x1 = x0 + g.w as f32 / ui.scale;
            let y0 = base_y - (g.ymin as f32 + g.h as f32) / ui.scale;
            let y1 = base_y - g.ymin as f32 / ui.scale;
            let base = glyph_corners(x0, y0, x1, y1);
            let mut q = [[0.0f32; 2]; 4];
            for k in 0..4 {
                let bx = base[k][0];
                let by = base[k][1];
                let wav_x = (t * 1.9 + by * 0.05 + i as f32 * 0.25).sin() * amp * 0.32;
                let wav_y = (t * 2.6 + bx * freq + i as f32 * 0.55).sin() * amp
                    + (t * 1.3 + bx * freq * 1.7).sin() * amp * 0.30;
                q[k] = [bx + wav_x, by + wav_y];
            }
            let f = ((x0 + x1) * 0.5 - (cx - total_w * 0.5)) / total_w.max(1.0);
            let col = if f < 0.42 {
                mixc(C_YELLOW, C_CYAN, smoothstep(0.0, 0.42, f))
            } else {
                mixc(C_CYAN, C_MAGENTA, smoothstep(0.42, 1.0, f))
            };
            let glow = if f < 0.42 { C_YELLOW } else if f < 0.72 { C_CYAN } else { C_MAGENTA };
            glyph_with_fx(ui, q, g.uv, col, glow, alpha);
        }
        pen += adv;
    }
}

// ---------------------------------------------------------------------------
// Scrollers
// ---------------------------------------------------------------------------
fn draw_sine_scroller(
    ui: &mut UiBuilder,
    text: &str,
    y_base: f32,
    font: usize,
    px: f32,
    amp: f32,
    freq: f32,
    wave_speed: f32,
    scroll_speed: f32,
    t: f32,
    ca: [f32; 4],
    cb: [f32; 4],
    glow: [f32; 4],
    alpha: f32,
) {
    let wl = ui.logical_size().0;
    let r = rpx(ui, px);
    let (ascent, _lh) = line_box(ui, font, px);
    let unit_w = measure(ui, font, r, text);
    if unit_w < 10.0 {
        return;
    }
    let repeats = ((wl + 300.0) / unit_w).ceil().max(2.0) as usize;
    let repeated: String = text.repeat(repeats);
    let total_w = unit_w * repeats as f32;
    let start = wl + 20.0 - (t * scroll_speed).rem_euclid(total_w);
    let mut pen = start;
    for (i, ch) in repeated.chars().enumerate() {
        let g = ui.atlas.glyph(font, r, ch);
        let adv = g.advance / ui.scale;
        if pen > -px * 1.5 && pen < wl + px * 1.5 && g.w > 0 && g.h > 0 {
            let x_center = pen + adv * 0.5;
            let phase = x_center * freq + t * wave_speed;
            let y_off = phase.sin() * amp;
            let slope = phase.cos() * amp * freq;
            let ang = slope.atan();
            let x0 = pen + g.xmin as f32 / ui.scale;
            let x1 = x0 + g.w as f32 / ui.scale;
            let y0 = y_off + ascent - (g.ymin as f32 + g.h as f32) / ui.scale;
            let y1 = y_off + ascent - g.ymin as f32 / ui.scale;
            let raw = glyph_corners(x0, y_base + y0, x1, y_base + y1);
            let center = [x_center, (raw[0][1] + raw[2][1]) * 0.5];
            let mut q = [[0.0f32; 2]; 4];
            for k in 0..4 {
                q[k] = rotate_point(raw[k], center, ang);
            }
            let col = mixc(ca, cb, (x_center / wl).clamp(0.0, 1.0));
            let col = if i % 2 == 0 { col } else { mixc(col, C_WHITE, 0.25) };
            glyph_with_fx(ui, q, g.uv, col, glow, alpha);
        }
        pen += adv;
    }
}

fn draw_bounce_scroller(
    ui: &mut UiBuilder,
    text: &str,
    y_base: f32,
    font: usize,
    px: f32,
    amp: f32,
    swing: f32,
    bounce_speed: f32,
    scroll_speed: f32,
    t: f32,
    alpha: f32,
) {
    let wl = ui.logical_size().0;
    let r = rpx(ui, px);
    let (ascent, _lh) = line_box(ui, font, px);
    let unit_w = measure(ui, font, r, text);
    if unit_w < 10.0 {
        return;
    }
    let repeats = ((wl + 300.0) / unit_w).ceil().max(2.0) as usize;
    let repeated: String = text.repeat(repeats);
    let total_w = unit_w * repeats as f32;
    let start = wl + 20.0 - (t * scroll_speed).rem_euclid(total_w);
    let mut pen = start;
    for (i, ch) in repeated.chars().enumerate() {
        let g = ui.atlas.glyph(font, r, ch);
        let adv = g.advance / ui.scale;
        if pen > -px * 1.5 && pen < wl + px * 1.5 && g.w > 0 && g.h > 0 {
            let x_center = pen + adv * 0.5;
            let fi = i as f32;
            let y_off = -((t * bounce_speed + fi * 0.34).sin().abs()) * amp;
            let ang = (t * 2.5 + fi * 0.27).sin() * swing;
            let x0 = pen + g.xmin as f32 / ui.scale;
            let x1 = x0 + g.w as f32 / ui.scale;
            let y0 = y_off + ascent - (g.ymin as f32 + g.h as f32) / ui.scale;
            let y1 = y_off + ascent - g.ymin as f32 / ui.scale;
            let raw = glyph_corners(x0, y_base + y0, x1, y_base + y1);
            let center = [x_center, (raw[0][1] + raw[2][1]) * 0.5];
            let mut q = [[0.0f32; 2]; 4];
            for k in 0..4 {
                q[k] = rotate_point(raw[k], center, ang);
            }
            let col = pal(fi * 0.045 + t * 0.08, 1.0);
            let glow = mixc(col, C_WHITE, 0.35);
            glyph_with_fx(ui, q, g.uv, col, glow, alpha);
        }
        pen += adv;
    }
}

// ---------------------------------------------------------------------------
// Star Wars scroller dans son panneau
// ---------------------------------------------------------------------------
fn draw_star_wars_crawl(ui: &mut UiBuilder, wl: f32, hl: f32, t: f32, fade: f32) {
    let lines: [(&str, [f32; 4]); 12] = [
        ("NEON CHOMP RT", C_YELLOW),
        ("Pac-Man 3D en Rust.", C_WHITE),
        ("Ray tracing matériel Vulkan.", C_WHITE),
        ("Labyrinthe 28 x 31,", C_CYAN),
        ("4 fantômes à IA classique,", C_CYAN),
        ("fruits bonus, combos, niveaux.", C_CYAN),
        ("Moteur : ash, winit, glam,", C_WHITE),
        ("fontdue, rodio, GLSL.", C_WHITE),
        ("Assets : Blender 5.2 (bpy),", C_WHITE),
        ("audio NumPy, polices OFL.", C_WHITE),
        ("F8 : mode triche.", C_YELLOW),
        ("Échap / Entrée : retour.", C_MAGENTA),
    ];
    let (sx0, sy0, sx1, sy1) = rect_px(wl, hl, R_STAR);
    let pw = sx1 - sx0;
    let ph = sy1 - sy0;
    // Taille de police pour que la ligne la plus longue tienne dans le panneau.
    let r100 = rpx(ui, 100.0);
    let mut max_w100 = 1.0f32;
    for (line, _) in &lines {
        max_w100 = max_w100.max(measure(ui, F_BOLD, r100, line));
    }
    let base_px = (100.0 * (pw - 30.0) / max_w100).clamp(18.0, 26.0);
    let r = rpx(ui, base_px);
    let (ascent, _lh) = line_box(ui, F_BOLD, base_px);

    let z_near = 2.5f32;
    let z_far = 5.5f32;
    let horizon_y = sy0 + ph * 0.235;
    let k_proj = (ph * 0.95 - ph * 0.235) * z_near;
    let st = t.rem_euclid(STAR_PERIOD);
    let crawl = st * 0.75;
    let gap = 0.72f32;
    let cx = sx0 + pw * 0.5;

    for (li, (text, color)) in lines.iter().enumerate() {
        let z = z_near + (z_far - z_near) + li as f32 * gap - crawl;
        if z < z_near - 0.1 || z > z_far + 0.6 {
            continue;
        }
        let s = z_near / z;
        let far_fade = smoothstep(z_far, z_far - 0.9, z);
        let near_fade = smoothstep(z_near, z_near + 0.22, z);
        let alpha = fade * far_fade * near_fade;
        if alpha < 0.01 {
            continue;
        }
        let baseline = horizon_y + k_proj / z;
        let w_near = measure(ui, F_BOLD, r, text);
        let mut pen = cx - w_near * 0.5;
        let glow = mixc(*color, C_WHITE, 0.3);
        for ch in text.chars() {
            let g = ui.atlas.glyph(F_BOLD, r, ch);
            let adv = g.advance / ui.scale;
            if g.w > 0 && g.h > 0 {
                let dx0 = pen + g.xmin as f32 / ui.scale;
                let dx1 = dx0 + g.w as f32 / ui.scale;
                let dy0 = ascent - (g.ymin as f32 + g.h as f32) / ui.scale;
                let dy1 = ascent - g.ymin as f32 / ui.scale;
                let mx = |x: f32| cx + (x - cx) * s;
                let my = |y: f32| baseline + (y - ascent) * s;
                let q = glyph_corners(mx(dx0), my(dy0), mx(dx1), my(dy1));
                glyph_with_fx(ui, q, g.uv, *color, glow, alpha);
            }
            pen += adv;
        }
    }
}

// ---------------------------------------------------------------------------
// Vecteurs Glenz : cube translucide + octaèdre filaire, triés en profondeur
// ---------------------------------------------------------------------------
fn rot_y(p: [f32; 3], ang: f32) -> [f32; 3] {
    let (s, c) = ang.sin_cos();
    [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]
}
fn rot_x(p: [f32; 3], ang: f32) -> [f32; 3] {
    let (s, c) = ang.sin_cos();
    [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
}
fn rot_z(p: [f32; 3], ang: f32) -> [f32; 3] {
    let (s, c) = ang.sin_cos();
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]
}
fn line_quad(a: [f32; 2], b: [f32; 2], thick: f32) -> [[f32; 2]; 4] {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = (dx * dx + dy * dy).sqrt().max(1e-4);
    let nx = -dy / len * thick * 0.5;
    let ny = dx / len * thick * 0.5;
    [[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]]
}

fn draw_glenz(ui: &mut UiBuilder, cx: f32, cy: f32, size: f32, t: f32, alpha: f32) {
    let proj = |p: [f32; 3]| -> [f32; 2] {
        let d = 4.4 - p[2];
        let s = 4.4 / d * size;
        [cx + p[0] * s, cy + p[1] * s]
    };
    let mut xf = |p: [f32; 3], scale: f32| -> ([f32; 3], [f32; 2]) {
        let mut q = [p[0] * scale, p[1] * scale, p[2] * scale];
        q = rot_y(q, t * 0.62 + 0.4);
        q = rot_x(q, 0.55 + 0.28 * (t * 0.7).sin());
        q = rot_z(q, 0.25 * (t * 0.5).cos());
        (q, proj(q))
    };
    // halo doux derrière le cube
    let halo = pal(0.12 + 0.05 * (t * 0.5).sin(), 0.06 * alpha);
    for k in 0..3 {
        let rr = size * (0.85 + 0.18 * k as f32);
        ui.glow(cx - rr, cy - rr, rr * 2.0, rr * 2.0, rr, 18.0, halo);
    }
    let verts3: [[f32; 3]; 8] = [
        [-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0],
    ];
    let faces: [[usize; 4]; 6] = [[0, 1, 2, 3], [4, 5, 6, 7], [0, 1, 5, 4], [3, 2, 6, 7], [0, 3, 7, 4], [1, 2, 6, 5]];
    let mut vp = [[0.0f32; 2]; 8];
    let mut vz = [0.0f32; 8];
    for (i, v) in verts3.iter().enumerate() {
        let (q, p2) = xf(*v, 1.0);
        vz[i] = q[2];
        vp[i] = p2;
    }
    let mut order: Vec<(f32, usize)> = (0..6)
        .map(|f| {
            let avg = faces[f].iter().map(|&i| vz[i]).sum::<f32>() / 4.0;
            (avg, f)
        })
        .collect();
    order.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    for (avgz, f) in order {
        let idx = faces[f];
        let hue = 0.05 + 0.11 * f as f32 + 0.05 * (t * 0.4).sin() + 0.05 * avgz;
        let c0 = pal(hue, 0.25 * alpha);
        let c1 = pal(hue + 0.06, 0.25 * alpha);
        let c2 = pal(hue + 0.12, 0.25 * alpha);
        let c3 = pal(hue + 0.03, 0.25 * alpha);
        let pts = [vp[idx[0]], vp[idx[1]], vp[idx[2]], vp[idx[3]]];
        ui.push_solid_tri([pts[0], pts[1], pts[2]], [c0, c1, c2]);
        ui.push_solid_tri([pts[0], pts[2], pts[3]], [c0, c2, c3]);
        let edge_col = a(mixc(pal(hue + 0.2, 1.0), C_WHITE, 0.45), 0.86 * alpha);
        for e in 0..4 {
            let q = line_quad(pts[e], pts[(e + 1) % 4], 1.8);
            ui.push_solid_rect(q, edge_col);
        }
    }
    // octaèdre filaire contre-rotatif
    let octa: [[f32; 3]; 6] = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
    let oedges: [(usize, usize); 12] = [(0, 2), (0, 3), (0, 4), (0, 5), (1, 2), (1, 3), (1, 4), (1, 5), (2, 4), (2, 5), (3, 4), (3, 5)];
    let mut op = [[0.0f32; 2]; 6];
    for (i, v) in octa.iter().enumerate() {
        let mut q = [v[0] * 0.55, v[1] * 0.55, v[2] * 0.55];
        q = rot_y(q, -t * 0.9 + 0.3);
        q = rot_x(q, 0.4 + 0.3 * t.sin());
        let s = 4.4 / (4.4 - q[2]) * size;
        op[i] = [cx + q[0] * s, cy + q[1] * s];
    }
    for (i, j) in oedges {
        let col = a(mixc(C_CYAN, C_MAGENTA, 0.5 + 0.5 * (t * 0.7 + i as f32).sin()), 0.75 * alpha);
        let q = line_quad(op[i], op[j], 1.6);
        ui.push_solid_rect(q, col);
    }
}

// ---------------------------------------------------------------------------
// Boîtes ASCII / ANSI
// ---------------------------------------------------------------------------
fn center_mono(s: &str, width: usize) -> String {
    let count = s.chars().count();
    if count >= width {
        return s.chars().take(width).collect();
    }
    let left = (width - count) / 2;
    let right = width - count - left;
    format!("{}{}{}", " ".repeat(left), s, " ".repeat(right))
}

#[allow(clippy::too_many_arguments)]
fn draw_ansi_box(ui: &mut UiBuilder, x: f32, y: f32, title: &str, lines: &[&str], accent: [f32; 4], fade: f32, highlight_last: bool) {
    const INNER: usize = 32;
    let px = 15.0f32;
    let r = rpx(ui, px);
    let (_asc, lh) = line_box(ui, F_MONO, px);
    let w = measure(ui, F_MONO, r, &format!("╔{}╗", "═".repeat(INNER)));
    let n_lines = lines.len() + 4;
    let h = lh * n_lines as f32;
    ui.glow(x - 10.0, y - 8.0, w + 20.0, h + 16.0, 12.0, 12.0, a(accent, 0.07 * fade));
    ui.round_rect(x - 10.0, y - 8.0, w + 20.0, h + 16.0, 12.0, [0.012, 0.016, 0.052, 0.84 * fade]);
    ui.round_stroke(x - 10.0, y - 8.0, w + 20.0, h + 16.0, 12.0, 1.2, a(accent, 0.5 * fade));

    let border = format!("╔{}╗", "═".repeat(INNER));
    let title_s = format!("║{}║", center_mono(title, INNER));
    let sep = format!("╠{}╣", "═".repeat(INNER));
    let bottom = format!("╚{}╝", "═".repeat(INNER));
    let mut row = 0usize;
    let mut put = |ui: &mut UiBuilder, s: &str, color: [f32; 4]| {
        ui.text(x, y + row as f32 * lh, s, F_MONO, px, color);
        row += 1;
    };
    put(ui, &border, a(accent, 0.95 * fade));
    put(ui, &title_s, a(mixc(accent, C_WHITE, 0.55), fade));
    put(ui, &sep, a(accent, 0.9 * fade));
    for (i, line) in lines.iter().enumerate() {
        let s = format!("║{}║", center_mono(line, INNER));
        let col = if highlight_last && i == lines.len() - 1 {
            a(C_YELLOW, fade)
        } else {
            a(C_WHITE, 0.92 * fade)
        };
        put(ui, &s, col);
    }
    put(ui, &bottom, a(accent, 0.95 * fade));
}

// ---------------------------------------------------------------------------
// Point d'entrée de l'overlay : tout est dessiné sur le même écran
// ---------------------------------------------------------------------------
pub fn build_overlay(ui: &mut UiBuilder, crack: &Cracktro) {
    let (wl, hl) = ui.logical_size();
    let t = crack.time;
    let fade = crack.fade();

    // --- 1) Étiquettes des panneaux (dans le même ordre que le shader) ---
    let (tx0, ty0, _, _) = rect_px(wl, hl, R_TUNNEL);
    panel_label(ui, tx0, ty0, "TUNNEL", C_CYAN, fade);
    let (rx0, ry0, _, _) = rect_px(wl, hl, R_ROTO);
    panel_label(ui, rx0, ry0, "ROTOZOOMER + WATER / RIPPLE", C_MAGENTA, fade);
    let (sx0, sy0, _, _) = rect_px(wl, hl, R_STAR);
    panel_label(ui, sx0, sy0, "STAR WARS SCROLLER", C_YELLOW, fade);
    let (bx0, by0, _, _) = rect_px(wl, hl, R_BOBS);
    panel_label(ui, bx0, by0, "BOBs & SPRITES", C_YELLOW, fade);
    let (vx0, vy0, _, _) = rect_px(wl, hl, R_VBALL);
    panel_label(ui, vx0, vy0, "VECTOR BALLS", C_CYAN, fade);
    let (gx0, gy0, gx1, gy1) = rect_px(wl, hl, R_GLENZ);
    panel_label(ui, gx0, gy0, "GLENZ VECTORS", C_GREEN, fade);
    let (hx0, hy0, hx1, hy1) = rect_px(wl, hl, R_SHADE);
    panel_label(ui, hx0, hy0, "FLAT · GOURAUD · PHONG", [0.65, 0.76, 1.0, 1.0], fade);
    let (mx0, my0, mx1, my1) = rect_px(wl, hl, R_MORPH);
    panel_label(ui, mx0, my0, "MORPHING SDF", C_YELLOW, fade);
    // Zone laissée au fond plasma + starfield (et aux fades) en bas à droite
    let (bgx0, bgy0, _, _) = rect_px(wl, hl, R_BOBS);
    let (_, rowb_y0, _, _) = rect_px(wl, hl, R_VBALL);
    panel_label(ui, bgx0, rowb_y0, "PLASMA · STARFIELD · FADES", C_YELLOW, fade);

    // Noms des trois modèles d'éclairage sous les sphères (positions miroir du shader)
    let names = [("FLAT", C_YELLOW), ("GOURAUD", C_CYAN), ("PHONG", C_MAGENTA)];
    for (i, (name, col)) in names.iter().enumerate() {
        let cx = hx0 + (hx1 - hx0) * (0.19 + 0.31 * i as f32);
        let cy = hy1 - 19.0;
        ui.text_centered_glow_cy(cx, cy, name, F_BOLD, 12.5, a(C_WHITE, fade), *col, 0.8);
    }
    ui.text_centered_glow_cy((mx0 + mx1) * 0.5, my1 - 17.0, "cercle > carré > étoile", F_SEMI, 12.5, a(C_YELLOW, 0.92 * fade), C_YELLOW, 0.5);

    // --- 2) Bannière : logo ondulant + copperbars (shader) + starfield ---
    let (_, bby0, _, bby1) = rect_px(wl, hl, R_BANNER);
    let cx = wl * 0.5;
    draw_wave_logo(ui, cx, bby0 + 3.0, "NEON CHOMP RT", F_DISPLAY, 62.0, t, 8.0, 0.016, fade);
    let tag_l = "• COPPERBARS · CRACKTRO 2026 •";
    let tlw = ui.text_width(tag_l, F_BOLD, 15.0);
    let tag_cy = (bby0 + bby1) * 0.5;
    ui.round_rect(24.0, tag_cy - 15.0, tlw + 24.0, 30.0, 15.0, [0.010, 0.014, 0.045, 0.72 * fade]);
    ui.round_stroke(24.0, tag_cy - 15.0, tlw + 24.0, 30.0, 15.0, 1.1, a(C_YELLOW, 0.55 * fade));
    text_with_shadow(ui, 36.0, tag_cy - 10.0, tag_l, F_BOLD, 15.0, C_YELLOW, fade);
    let tag_r = "MEGA DEMO · 17 EFFETS";
    let trw = ui.text_width(tag_r, F_BOLD, 15.0);
    let rxp = wl - 24.0 - (trw + 24.0);
    ui.round_rect(rxp, tag_cy - 15.0, trw + 24.0, 30.0, 15.0, [0.010, 0.014, 0.045, 0.72 * fade]);
    ui.round_stroke(rxp, tag_cy - 15.0, trw + 24.0, 30.0, 15.0, 1.1, a(C_YELLOW, 0.55 * fade));
    text_with_shadow(ui, rxp + 12.0, tag_cy - 10.0, tag_r, F_BOLD, 15.0, C_YELLOW, fade);

    // --- 3) Vecteurs Glenz (panneau du milieu gauche) ---
    draw_glenz(ui, (gx0 + gx1) * 0.5, (gy0 + gy1) * 0.5 + 8.0, (gy1 - gy0) * 0.27, t, fade);

    // --- 4) Crawl Star Wars (panneau du haut centre) ---
    draw_star_wars_crawl(ui, wl, hl, t, fade);

    // --- 5) Scrollers (bande centrale) : sinusoïdal + bouncing / swing ---
    let (_, sy_strip0, _, sy_strip1) = rect_px(wl, hl, R_STRIP);
    let sine_msg = "  •  SCROLLER SINUSOÏDAL  •  NEON CHOMP RT  •  PAC-MAN 3D EN RUST  •  RAY TRACING MATÉRIEL VULKAN  •  ASSETS BLENDER  •  MUSIQUE SYNTHWAVE  •  TOUS LES EFFETS SUR UN SEUL ÉCRAN  •  ";
    draw_sine_scroller(ui, sine_msg, sy_strip0 + 36.0, F_BOLD, 31.0, 13.0, 0.0105, 3.2, 170.0, t, C_YELLOW, C_CYAN, C_GOLD_GLOW, fade);
    let bounce_msg = "  •  BOUNCING / SWING SCROLLER  •  FLÈCHES / ZQSD : JOUER  •  C : CAMÉRA  •  F2 : QUALITÉ  •  F8 : TRICHE  •  F1 : ABOUT  •  P : PAUSE  •  M : SON  •  ";
    draw_bounce_scroller(ui, bounce_msg, sy_strip0 + 95.0, F_BOLD, 27.0, 19.0, 0.22, 3.6, 140.0, t, fade);
    let _ = sy_strip1;

    // --- 6) Quatre boîtes ASCII / ANSI (bas de l'écran) ---
    let jeu = ["Pac-Man 3D en Rust", "Labyrinthe 28 x 31", "4 fantômes + IA classique", "Fruits, combos, niveaux", "F8 : mode triche"];
    let moteur = ["Vulkan 1.3 natif (ash)", "Ray tracing matériel", "BLAS / TLAS + SBT", "Bloom HDR + ACES", "FXAA + SSAA x1.5"];
    let making = ["Modèles : Blender 5.2", "Script bpy : 11 GLB", "Audio : NumPy 16s + 11 SFX", "Audiowide + Rajdhani + DejaVu", "UI SDF : fontdue"];
    let commandes = ["F1 : cracktro / about", "F8 : mode triche", "C : caméra · F2 : qualité", "P : pause · M : son", "Échap / Entrée : retour"];
    let boxes: [(&str, &[&str], [f32; 4], bool); 4] = [
        ("JEU", &jeu, C_CYAN, true),
        ("MOTEUR", &moteur, C_MAGENTA, false),
        ("MAKING-OF", &making, C_YELLOW, false),
        ("COMMANDES", &commandes, C_GREEN, true),
    ];
    let r = rpx(ui, 15.0);
    let bw = measure(ui, F_MONO, r, &format!("╔{}╗", "═".repeat(32)));
    let gap = 14.0f32;
    let total = bw * 4.0 + gap * 3.0;
    let x0 = cx - total * 0.5;
    let top = hl * 0.797;
    for (i, (title, lines, accent, hl_last)) in boxes.iter().enumerate() {
        draw_ansi_box(ui, x0 + i as f32 * (bw + gap), top, title, lines, *accent, fade, *hl_last);
    }

    // --- 7) Chrome (barre supérieure, bouton RETOUR, aide) ---
    let chrome_alpha = 0.60 + 0.40 * fade;
    draw_chrome(ui, wl, hl, t, chrome_alpha);
}
