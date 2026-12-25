//! Interface 2D : atlas de polices dynamique (fontdue) + construction de la
//! géométrie (texte et formes SDF) pour les menus, le HUD, la mini-carte et
//! les popups de score.

use crate::game::{Game, Phase};
use crate::maze::{self, COLS, ROWS};
use bytemuck::{Pod, Zeroable};
use fontdue::{Font, FontSettings};
use glam::Vec3;
use std::collections::HashMap;

pub const ATLAS_W: usize = 4096;
pub const ATLAS_H: usize = 2048;

const FONT_BYTES: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/Audiowide-Regular.ttf"),
    include_bytes!("../assets/fonts/Rajdhani-Bold.ttf"),
    include_bytes!("../assets/fonts/Rajdhani-SemiBold.ttf"),
    include_bytes!("../assets/fonts/DejaVuSansMono.ttf"),
];
pub const F_DISPLAY: usize = 0;
pub const F_BOLD: usize = 1;
pub const F_SEMI: usize = 2;
pub const F_MONO: usize = 3;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct UiVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub params: [f32; 4],
    pub extra: [f32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UiAction {
    None,
    Play,
    ToggleCamera,
    ToggleQuality,
    Quit,
    Resume,
    Restart,
    ToTitle,
    About,
    CloseAbout,
    ToggleCheat,
}

#[derive(Clone, Copy, Debug)]
struct HitRegion {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    action: UiAction,
}

// ----------------------------------------------------------------------------
// Palette UI (couleurs affichées, espace gamma)
// ----------------------------------------------------------------------------
const C_WHITE: [f32; 4] = [0.95, 0.97, 1.0, 1.0];
const C_YELLOW: [f32; 4] = [1.0, 0.82, 0.22, 1.0];
const C_GOLD: [f32; 4] = [1.0, 0.68, 0.18, 1.0];
const C_CYAN: [f32; 4] = [0.28, 0.86, 1.0, 1.0];
const C_MAGENTA: [f32; 4] = [1.0, 0.30, 0.72, 1.0];
const C_RED: [f32; 4] = [1.0, 0.28, 0.36, 1.0];
const C_GREEN: [f32; 4] = [0.42, 1.0, 0.62, 1.0];
const C_DIM: [f32; 4] = [0.66, 0.72, 0.86, 1.0];
const C_NAVY: [f32; 4] = [0.025, 0.035, 0.085, 1.0];
const C_PANEL: [f32; 4] = [0.025, 0.035, 0.090, 0.80];
const C_PANEL_LIGHT: [f32; 4] = [0.07, 0.11, 0.22, 0.88];

fn with_alpha(c: [f32; 4], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], c[3] * a]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

// ----------------------------------------------------------------------------
// Atlas de polices
// ----------------------------------------------------------------------------
#[derive(Clone, Copy, Debug)]
pub(crate) struct GlyphInfo {
    pub uv: [f32; 4], // u0, v0, u1, v1
    pub w: usize,
    pub h: usize,
    pub xmin: i32,
    pub ymin: i32,
    pub advance: f32,
}

pub struct FontAtlas {
    pub pixels: Vec<u8>,
    pub dirty: bool,
    fonts: Vec<Font>,
    cache: HashMap<(u8, u32, u32), GlyphInfo>,
    shelf_x: usize,
    shelf_y: usize,
    shelf_h: usize,
    line_cache: HashMap<(u8, u32), (f32, f32, f32)>,
}

impl FontAtlas {
    pub fn new() -> Self {
        let fonts = FONT_BYTES
            .iter()
            .map(|b| Font::from_bytes(*b, FontSettings::default()).expect("police illisible"))
            .collect();
        Self {
            pixels: vec![0u8; ATLAS_W * ATLAS_H],
            dirty: true,
            fonts,
            cache: HashMap::new(),
            shelf_x: 0,
            shelf_y: 0,
            shelf_h: 0,
            line_cache: HashMap::new(),
        }
    }

    pub fn take_dirty(&mut self) -> bool {
        std::mem::replace(&mut self.dirty, false)
    }

    pub(crate) fn line_metrics(&mut self, font: usize, rpx: u32) -> (f32, f32, f32) {
        if let Some(v) = self.line_cache.get(&(font as u8, rpx)) {
            return *v;
        }
        let lm = self.fonts[font]
            .horizontal_line_metrics(rpx as f32)
            .or_else(|| self.fonts[font].horizontal_line_metrics(16.0))
            .unwrap();
        let v = (lm.ascent, lm.descent, lm.line_gap);
        self.line_cache.insert((font as u8, rpx), v);
        v
    }

    pub(crate) fn glyph(&mut self, font: usize, rpx: u32, ch: char) -> GlyphInfo {
        let key = (font as u8, rpx, ch as u32);
        if let Some(g) = self.cache.get(&key) {
            return *g;
        }
        let (metrics, bitmap) = self.fonts[font].rasterize(ch, rpx as f32);
        let w = metrics.width;
        let h = metrics.height;
        let mut info = GlyphInfo {
            uv: [0.0; 4],
            w,
            h,
            xmin: metrics.xmin,
            ymin: metrics.ymin,
            advance: metrics.advance_width,
        };
        if w > 0 && h > 0 {
            const PAD: usize = 1;
            if self.shelf_x + w + PAD > ATLAS_W {
                self.shelf_x = 0;
                self.shelf_y += self.shelf_h + PAD;
                self.shelf_h = 0;
            }
            if self.shelf_y + h + PAD > ATLAS_H {
                // Atlas saturé : on réinitialise (ne devrait arriver qu'après
                // de très nombreux redimensionnements).
                self.pixels.fill(0);
                self.cache.clear();
                self.shelf_x = 0;
                self.shelf_y = 0;
                self.shelf_h = 0;
                self.dirty = true;
            }
            let x = self.shelf_x;
            let y = self.shelf_y;
            for row in 0..h {
                let src = &bitmap[row * w..(row + 1) * w];
                let dst = &mut self.pixels[(y + row) * ATLAS_W + x..(y + row) * ATLAS_W + x + w];
                dst.copy_from_slice(src);
            }
            self.shelf_x += w + PAD;
            self.shelf_h = self.shelf_h.max(h);
            self.dirty = true;
            info.uv = [
                x as f32 / ATLAS_W as f32,
                y as f32 / ATLAS_H as f32,
                (x + w) as f32 / ATLAS_W as f32,
                (y + h) as f32 / ATLAS_H as f32,
            ];
        }
        self.cache.insert(key, info);
        info
    }
}

// ----------------------------------------------------------------------------
// Constructeur d'interface
// ----------------------------------------------------------------------------
pub struct UiInfo<'a> {
    pub fps: f32,
    pub quality_label: &'a str,
    pub mouse_phys: Option<(f32, f32)>,
    pub render_tag: &'a str,
}

pub struct UiBuilder {
    pub atlas: FontAtlas,
    pub vertices: Vec<UiVertex>,
    regions: Vec<HitRegion>,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub mouse: Option<(f32, f32)>, // coordonnées logiques
}

impl UiBuilder {
    pub fn new() -> Self {
        Self {
            atlas: FontAtlas::new(),
            vertices: Vec::with_capacity(8192),
            regions: Vec::new(),
            width: 1920.0,
            height: 1080.0,
            scale: 1.0,
            mouse: None,
        }
    }

    pub fn begin_frame(&mut self, width: f32, height: f32, mouse_phys: Option<(f32, f32)>) {
        self.width = width;
        self.height = height;
        self.scale = (height / 1080.0).clamp(0.5, 2.4);
        self.mouse = mouse_phys.map(|(x, y)| (x / self.scale, y / self.scale));
        self.vertices.clear();
        self.regions.clear();
    }

    #[inline]
    pub fn logical_w(&self) -> f32 {
        self.width / self.scale
    }

    #[inline]
    pub fn logical_size(&self) -> (f32, f32) {
        (self.width / self.scale, self.height / self.scale)
    }

    #[inline]
    pub fn mouse_logical(&self) -> Option<(f32, f32)> {
        self.mouse
    }

    /// Quad texturé libre (coordonnées logiques, coins TL, TR, BR, BL).
    /// Utilisé par la cracktro pour les scrollers déformés (sinus, rebond,
    /// rotation, perspective « Star Wars »).
    pub fn push_textured_quad(&mut self, corners: [[f32; 2]; 4], uv: [f32; 4], color: [f32; 4]) {
        let s = self.scale;
        let uvs = [
            [uv[0], uv[1]],
            [uv[2], uv[1]],
            [uv[2], uv[3]],
            [uv[0], uv[3]],
        ];
        let mut v = [UiVertex::zeroed(); 4];
        for i in 0..4 {
            v[i] = UiVertex {
                pos: [corners[i][0] * s, corners[i][1] * s],
                uv: uvs[i],
                color,
                params: [0.0; 4],
                extra: [0.0; 4],
            };
        }
        self.vertices.extend_from_slice(&[v[0], v[1], v[2], v[0], v[2], v[3]]);
    }

    /// Triangle plein avec couleur par sommet (Gouraud / Glenz / facettes).
    pub fn push_solid_tri(&mut self, pts: [[f32; 2]; 3], colors: [[f32; 4]; 3]) {
        let s = self.scale;
        for i in 0..3 {
            self.vertices.push(UiVertex {
                pos: [pts[i][0] * s, pts[i][1] * s],
                uv: [0.0, 0.0],
                color: colors[i],
                params: [5.0, 0.0, 0.0, 0.0],
                extra: [0.0; 4],
            });
        }
    }

    /// Quad plein (deux triangles) avec couleur par sommet, coins TL, TR, BR, BL.
    pub fn push_solid_quad(&mut self, pts: [[f32; 2]; 4], colors: [[f32; 4]; 4]) {
        self.push_solid_tri([pts[0], pts[1], pts[2]], [colors[0], colors[1], colors[2]]);
        self.push_solid_tri([pts[0], pts[2], pts[3]], [colors[0], colors[2], colors[3]]);
    }

    /// Quad plein de couleur uniforme.
    pub fn push_solid_rect(&mut self, pts: [[f32; 2]; 4], color: [f32; 4]) {
        self.push_solid_quad(pts, [color; 4]);
    }

    pub fn hit_test_phys(&self, x: f32, y: f32) -> Option<UiAction> {
        self.regions
            .iter()
            .rev()
            .find(|r| x >= r.x0 && x <= r.x1 && y >= r.y0 && y <= r.y1)
            .map(|r| r.action)
    }

    #[inline]
    fn hovered(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.mouse
            .map(|(mx, my)| mx >= x && mx <= x + w && my >= y && my <= y + h)
            .unwrap_or(false)
    }

    pub fn add_hit_region(&mut self, x: f32, y: f32, w: f32, h: f32, action: UiAction) {
        let s = self.scale;
        self.regions.push(HitRegion {
            x0: x * s,
            y0: y * s,
            x1: (x + w) * s,
            y1: (y + h) * s,
            action,
        });
    }

    // ------------------------------ Formes ------------------------------
    fn push_quad_shape(
        &mut self,
        cx: f32,
        cy: f32,
        half_w: f32,
        half_h: f32,
        mode: f32,
        color: [f32; 4],
        radius: f32,
        extra: [f32; 4],
    ) {
        let s = self.scale;
        let hw = half_w * s;
        let hh = half_h * s;
        let cxp = cx * s;
        let cyp = cy * s;
        let corners = [
            (cxp - hw, cyp - hh, [-1.0, -1.0]),
            (cxp + hw, cyp - hh, [1.0, -1.0]),
            (cxp + hw, cyp + hh, [1.0, 1.0]),
            (cxp - hw, cyp + hh, [-1.0, 1.0]),
        ];
        let make = |(x, y, uv): (f32, f32, [f32; 2])| UiVertex {
            pos: [x, y],
            uv,
            color,
            params: [mode, hw, hh, radius * s],
            extra: [extra[0] * s, extra[1], extra[2] * s, extra[3]],
        };
        let v0 = make(corners[0]);
        let v1 = make(corners[1]);
        let v2 = make(corners[2]);
        let v3 = make(corners[3]);
        self.vertices.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.push_quad_shape(x + w * 0.5, y + h * 0.5, w * 0.5, h * 0.5, 1.0, color, 0.0, [0.0; 4]);
    }

    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: [f32; 4]) {
        self.push_quad_shape(x + w * 0.5, y + h * 0.5, w * 0.5, h * 0.5, 1.0, color, radius, [0.0; 4]);
    }

    pub fn round_stroke(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        border: f32,
        color: [f32; 4],
    ) {
        self.push_quad_shape(
            x + w * 0.5,
            y + h * 0.5,
            w * 0.5,
            h * 0.5,
            1.0,
            color,
            radius,
            [border, 0.0, 0.0, 0.0],
        );
    }

    pub fn glow(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, glow_px: f32, color: [f32; 4]) {
        let pad = glow_px * 3.0;
        self.push_quad_shape(
            x + w * 0.5,
            y + h * 0.5,
            w * 0.5 + pad,
            h * 0.5 + pad,
            2.0,
            color,
            radius,
            [0.0, glow_px, pad, 0.0],
        );
    }

    pub fn pac_icon(&mut self, cx: f32, cy: f32, radius: f32, open_angle: f32, color: [f32; 4]) {
        self.push_quad_shape(cx, cy, radius, radius, 3.0, color, 0.0, [0.0, open_angle, 0.0, 0.0]);
    }

    // ------------------------------ Texte ------------------------------
    fn raster_px(&self, px: f32) -> u32 {
        (px * self.scale).round().max(1.0) as u32
    }

    pub fn text_width(&mut self, text: &str, font: usize, px: f32) -> f32 {
        self.text_width_tracked(text, font, px, 0.0)
    }

    pub fn text_width_tracked(&mut self, text: &str, font: usize, px: f32, tracking: f32) -> f32 {
        let rpx = self.raster_px(px);
        let mut w = 0.0f32;
        let mut n = 0usize;
        for ch in text.chars() {
            let g = self.atlas.glyph(font, rpx, ch);
            w += g.advance;
            n += 1;
        }
        if n > 1 {
            w += tracking * self.scale * (n as f32 - 1.0);
        }
        w / self.scale
    }

    fn line_height(&mut self, font: usize, px: f32) -> f32 {
        let rpx = self.raster_px(px);
        let (asc, desc, _) = self.atlas.line_metrics(font, rpx);
        (asc - desc) / self.scale
    }

    /// Texte avec `top` = haut de la boîte de ligne (coordonnées logiques).
    pub fn text(&mut self, x: f32, top: f32, text: &str, font: usize, px: f32, color: [f32; 4]) -> f32 {
        self.text_tracked(x, top, text, font, px, color, 0.0)
    }

    pub fn text_tracked(
        &mut self,
        x: f32,
        top: f32,
        text: &str,
        font: usize,
        px: f32,
        color: [f32; 4],
        tracking: f32,
    ) -> f32 {
        let s = self.scale;
        let rpx = self.raster_px(px);
        let (ascent, _descent, _) = self.atlas.line_metrics(font, rpx);
        let mut pen = x * s;
        let baseline = top * s + ascent;
        let start = pen;
        let chars: Vec<char> = text.chars().collect();
        let n = chars.len();
        for (i, &ch) in chars.iter().enumerate() {
            let g = self.atlas.glyph(font, rpx, ch);
            if g.w > 0 && g.h > 0 {
                let left = pen + g.xmin as f32;
                let top_px = baseline - (g.ymin as f32 + g.h as f32);
                let right = left + g.w as f32;
                let bottom = top_px + g.h as f32;
                let mut v = [
                    UiVertex {
                        pos: [left, top_px],
                        uv: [g.uv[0], g.uv[1]],
                        color,
                        params: [0.0; 4],
                        extra: [0.0; 4],
                    },
                    UiVertex {
                        pos: [right, top_px],
                        uv: [g.uv[2], g.uv[1]],
                        color,
                        params: [0.0; 4],
                        extra: [0.0; 4],
                    },
                    UiVertex {
                        pos: [right, bottom],
                        uv: [g.uv[2], g.uv[3]],
                        color,
                        params: [0.0; 4],
                        extra: [0.0; 4],
                    },
                    UiVertex {
                        pos: [left, bottom],
                        uv: [g.uv[0], g.uv[3]],
                        color,
                        params: [0.0; 4],
                        extra: [0.0; 4],
                    },
                ];
                self.vertices.extend_from_slice(&[v[0], v[1], v[2], v[0], v[2], v[3]]);
                let _ = &mut v;
            }
            pen += g.advance;
            if i + 1 < n {
                pen += tracking * s;
            }
        }
        (pen - start) / s
    }

    /// Texte centré horizontalement, `top` = haut de ligne.
    pub fn text_centered(&mut self, cx: f32, top: f32, text: &str, font: usize, px: f32, color: [f32; 4]) -> f32 {
        let w = self.text_width(text, font, px);
        self.text(cx - w * 0.5, top, text, font, px, color);
        w
    }

    pub fn text_centered_tracked(
        &mut self,
        cx: f32,
        top: f32,
        text: &str,
        font: usize,
        px: f32,
        color: [f32; 4],
        tracking: f32,
    ) -> f32 {
        let w = self.text_width_tracked(text, font, px, tracking);
        self.text_tracked(cx - w * 0.5, top, text, font, px, color, tracking);
        w
    }

    /// Texte centré verticalement et horizontalement autour de (cx, cy).
    pub fn text_center_cy(
        &mut self,
        cx: f32,
        cy: f32,
        text: &str,
        font: usize,
        px: f32,
        color: [f32; 4],
        tracking: f32,
    ) -> f32 {
        let lh = self.line_height(font, px);
        self.text_centered_tracked(cx, cy - lh * 0.5, text, font, px, color, tracking)
    }

    pub fn text_left_cy(&mut self, x: f32, cy: f32, text: &str, font: usize, px: f32, color: [f32; 4]) -> f32 {
        let lh = self.line_height(font, px);
        self.text(x, cy - lh * 0.5, text, font, px, color)
    }

    pub fn text_right(x: f32, width: f32) -> f32 {
        x - width
    }

    /// Texte avec halo néon (plusieurs passes décalées).
    pub fn text_glow(
        &mut self,
        x: f32,
        top: f32,
        text: &str,
        font: usize,
        px: f32,
        color: [f32; 4],
        glow_color: [f32; 4],
    ) -> f32 {
        let offs = [(0.0, 2.2), (2.0, 0.0), (-2.0, 0.0), (0.0, -2.2), (1.5, 1.5), (-1.5, 1.5)];
        for (dx, dy) in offs {
            self.text(x + dx, top + dy, text, font, px, with_alpha(glow_color, 0.16));
        }
        self.text(x, top, text, font, px, color)
    }

    pub fn text_centered_glow(
        &mut self,
        cx: f32,
        top: f32,
        text: &str,
        font: usize,
        px: f32,
        color: [f32; 4],
        glow_color: [f32; 4],
    ) -> f32 {
        let w = self.text_width(text, font, px);
        self.text_glow(cx - w * 0.5, top, text, font, px, color, glow_color);
        w
    }

    pub fn text_centered_glow_cy(
        &mut self,
        cx: f32,
        cy: f32,
        text: &str,
        font: usize,
        px: f32,
        color: [f32; 4],
        glow_color: [f32; 4],
        tracking: f32,
    ) -> f32 {
        let lh = self.line_height(font, px);
        let w = self.text_width_tracked(text, font, px, tracking);
        let x = cx - w * 0.5;
        let top = cy - lh * 0.5;
        let offs = [(0.0, 2.2), (2.0, 0.0), (-2.0, 0.0), (0.0, -2.2), (1.5, 1.5), (-1.5, 1.5)];
        for (dx, dy) in offs {
            self.text_tracked(x + dx, top + dy, text, font, px, with_alpha(glow_color, 0.16), tracking);
        }
        self.text_tracked(x, top, text, font, px, color, tracking);
        w
    }

    // --------------------------- Panneaux / boutons ---------------------------
    fn glass_panel(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, accent: [f32; 4], accent2: [f32; 4]) {
        self.glow(x + 6.0, y + 6.0, w - 12.0, h - 12.0, radius, 16.0, with_alpha(accent, 0.05));
        self.round_rect(x, y, w, h, radius, C_PANEL);
        self.round_stroke(x, y, w, h, radius, 1.4, with_alpha(accent, 0.42));
        // liseré supérieur bicolore
        let half = w * 0.5;
        self.round_rect(x + radius, y + 1.0, half - radius - 2.0, 2.0, 1.0, with_alpha(accent, 0.78));
        self.round_rect(x + half + 1.0, y + 1.0, half - radius - 2.0, 2.0, 1.0, with_alpha(accent2, 0.78));
    }

    fn menu_button(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        left: &str,
        right: Option<&str>,
        style: BtnStyle,
        action: UiAction,
    ) {
        let hov = self.hovered(x, y, w, h);
        self.add_hit_region(x, y, w, h, action);
        let r = 14.0;
        match style {
            BtnStyle::Primary => {
                if hov {
                    self.glow(x, y, w, h, r, 16.0, with_alpha(C_YELLOW, 0.24));
                } else {
                    self.glow(x, y, w, h, r, 12.0, with_alpha(C_GOLD, 0.12));
                }
                let fill = if hov { [1.0, 0.90, 0.50, 1.0] } else { C_YELLOW };
                self.round_rect(x, y, w, h, r, fill);
                self.round_rect(x + 2.0, y + 2.0, w - 4.0, h * 0.45, r - 2.0, [1.0, 1.0, 0.85, 0.16]);
                let txt = [0.05, 0.06, 0.14, 1.0];
                let px = 25.0;
                self.text_left_cy(x + 28.0, y + h * 0.5, left, F_DISPLAY, px, txt);
                if let Some(rt) = right {
                    let ww = self.text_width(rt, F_BOLD, 15.0);
                    self.text_left_cy(x + w - 24.0 - ww, y + h * 0.5, rt, F_BOLD, 15.0, [0.15, 0.12, 0.05, 0.75]);
                }
            }
            BtnStyle::Normal | BtnStyle::Danger => {
                let accent = if style == BtnStyle::Danger { C_RED } else { C_CYAN };
                if hov {
                    let a = if style == BtnStyle::Danger { C_RED } else { C_CYAN };
                    self.glow(x, y, w, h, r, 12.0, with_alpha(a, 0.20));
                }
                let fill = if hov {
                    if style == BtnStyle::Danger { [0.22, 0.06, 0.10, 0.94] } else { [0.08, 0.15, 0.28, 0.94] }
                } else {
                    C_PANEL_LIGHT
                };
                self.round_rect(x, y, w, h, r, fill);
                self.round_stroke(x, y, w, h, r, 1.6, with_alpha(accent, if hov { 0.95 } else { 0.34 }));
                let txt_col = if style == BtnStyle::Danger && !hov { with_alpha(C_DIM, 0.9) } else { C_WHITE };
                self.text_left_cy(x + 24.0, y + h * 0.5, left, F_SEMI, 17.0, txt_col);
                if let Some(rt) = right {
                    let ww = self.text_width(rt, F_BOLD, 16.0);
                    let rc = if hov { C_WHITE } else { accent };
                    self.text_left_cy(x + w - 24.0 - ww, y + h * 0.5, rt, F_BOLD, 16.0, rc);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Construction d'une frame complète
    // ------------------------------------------------------------------
    pub fn build(&mut self, g: &Game, info: &UiInfo<'_>) {
        if g.attract {
            self.build_title(g, info);
        } else {
            match g.phase {
                Phase::GameOver => self.build_game_over(g),
                Phase::Paused => {
                    self.build_hud(g, info);
                    self.build_pause(g, info);
                }
                _ => {
                    self.build_hud(g, info);
                    self.build_popups(g);
                }
            }
        }
    }

    fn build_title(&mut self, g: &Game, info: &UiInfo<'_>) {
        let wl = self.logical_w();
        let t = g.time;
        // Bandeau technique en haut à droite
        let pill_w = 430.0;
        let px = (wl - 36.0 - pill_w).max(24.0);
        let py = 28.0;
        self.glow(px, py, pill_w, 48.0, 24.0, 12.0, with_alpha(C_CYAN, 0.10));
        self.round_rect(px, py, pill_w, 48.0, 24.0, [0.02, 0.03, 0.08, 0.72]);
        self.round_stroke(px, py, pill_w, 48.0, 24.0, 1.3, with_alpha(C_CYAN, 0.35));
        let pulse = 0.55 + 0.45 * (t * 3.2).sin();
        self.pac_icon(px + 27.0, py + 24.0, 8.0, 0.55, with_alpha(C_YELLOW, 0.95));
        self.text_left_cy(px + 44.0, py + 24.0, info.render_tag, F_SEMI, 14.5, with_alpha(C_CYAN, 0.95));
        let fps_txt = format!("{:.0} IPS", info.fps);
        let fw = self.text_width(&fps_txt, F_BOLD, 15.0);
        self.text_left_cy(px + pill_w - 18.0 - fw, py + 24.0, &fps_txt, F_BOLD, 15.0, with_alpha(C_GREEN, 0.6 + 0.4 * pulse));

        // Panneau de menu à gauche
        let pw = 480.0;
        let ph = 752.0;
        let px0 = 48.0;
        let py0 = (1080.0 - ph) * 0.5 - 2.0;
        self.glass_panel(px0, py0, pw, ph, 26.0, C_CYAN, C_MAGENTA);

        let ix = px0 + 42.0;
        let iw = pw - 84.0;

        // Tag
        self.text_left_cy(ix, py0 + 30.0, "ARCADE RAY-TRACED  ·  VULKAN  ·  CRACKTRO", F_SEMI, 13.5, with_alpha(C_CYAN, 0.95));

        // Titre
        self.text_glow(ix - 2.0, py0 + 50.0, "NEON", F_DISPLAY, 68.0, C_YELLOW, C_GOLD);
        let chomp_w = self.text_width("CHOMP", F_DISPLAY, 68.0);
        self.text_glow(ix - 2.0, py0 + 124.0, "CHOMP", F_DISPLAY, 68.0, C_CYAN, C_CYAN);
        let bx = ix + chomp_w + 12.0;
        let by = py0 + 148.0;
        let b_hov = (t * 2.0).sin() * 0.5 + 0.5;
        self.glow(bx, by, 58.0, 38.0, 11.0, 9.0, with_alpha(C_MAGENTA, 0.10 + 0.08 * b_hov));
        self.round_rect(bx, by, 58.0, 38.0, 11.0, [0.20, 0.03, 0.14, 0.92]);
        self.round_stroke(bx, by, 58.0, 38.0, 11.0, 1.6, with_alpha(C_MAGENTA, 0.85));
        self.text_center_cy(bx + 29.0, by + 19.0, "RT", F_DISPLAY, 20.0, C_MAGENTA, 0.0);

        self.text(ix, py0 + 208.0, "PAC-MAN 3D  ·  RAY TRACING MATÉRIEL", F_SEMI, 14.5, with_alpha(C_DIM, 0.95));
        // Séparateur dégradé
        self.round_rect(ix, py0 + 236.0, iw * 0.5, 2.0, 1.0, with_alpha(C_CYAN, 0.55));
        self.round_rect(ix + iw * 0.5, py0 + 236.0, iw * 0.5, 2.0, 1.0, with_alpha(C_MAGENTA, 0.55));

        // Boutons
        let mut y = py0 + 252.0;
        let gap = 8.0;
        self.menu_button(ix, y, iw, 56.0, "JOUER", Some("ENTRÉE"), BtnStyle::Primary, UiAction::Play);
        y += 56.0 + gap;
        self.menu_button(ix, y, iw, 48.0, "ABOUT · CRACKTRO", Some("F1  ›"), BtnStyle::Normal, UiAction::About);
        y += 48.0 + gap;
        self.menu_button(ix, y, iw, 46.0, "CAMÉRA", Some(&format!("{}  ›", g.rig.mode.label())), BtnStyle::Normal, UiAction::ToggleCamera);
        y += 46.0 + gap;
        self.menu_button(ix, y, iw, 46.0, "QUALITÉ", Some(&format!("{}  ›", info.quality_label)), BtnStyle::Normal, UiAction::ToggleQuality);
        y += 46.0 + gap;
        let cheat_label = if g.cheat_mode { "ACTIVÉE" } else { "F8" };
        self.menu_button(ix, y, iw, 46.0, "MODE TRICHE", Some(cheat_label), BtnStyle::Normal, UiAction::ToggleCheat);
        y += 46.0 + gap;
        self.menu_button(ix, y, iw, 46.0, "QUITTER", Some("ÉCHAP"), BtnStyle::Danger, UiAction::Quit);
        y += 46.0;

        // Meilleur score
        let hy = y + 24.0;
        self.text_left_cy(ix, hy, "MEILLEUR SCORE", F_SEMI, 13.0, with_alpha(C_DIM, 0.85));
        let hs = format!("{:06}", g.high_score);
        let hw = self.text_width(&hs, F_BOLD, 34.0);
        self.text_left_cy(ix + iw - hw, hy, &hs, F_BOLD, 34.0, C_YELLOW);
        self.pac_icon(ix + 12.0, hy + 25.0, 7.0, 0.50 + 0.25 * (t * 7.0).sin().abs(), with_alpha(C_YELLOW, 0.95));

        // Aide commandes
        let help_col = with_alpha(C_DIM, 0.78);
        let hy0 = hy + 40.0;
        self.text(ix, hy0, "FLÈCHES / ZQSD  ·  SE DÉPLACER", F_SEMI, 13.5, help_col);
        self.text(ix, hy0 + 23.0, "C CAMÉRA  ·  F2 QUALITÉ  ·  P PAUSE  ·  M SON", F_SEMI, 13.5, help_col);
        self.text(ix, hy0 + 46.0, "F1 ABOUT  ·  F8 TRICHE  ·  F11 PLEIN ÉCRAN  ·  ÉCHAP QUITTER", F_SEMI, 13.5, help_col);
    }

    fn draw_score_panel(&mut self, g: &Game) {
        let x = 34.0;
        let y = 26.0;
        let w = 318.0;
        let h = 142.0;
        self.glow(x, y, w, h, 18.0, 12.0, with_alpha(C_CYAN, 0.08));
        self.round_rect(x, y, w, h, 18.0, C_PANEL);
        self.round_stroke(x, y, w, h, 18.0, 1.4, with_alpha(C_CYAN, 0.35));
        self.round_rect(x + 18.0, y + 1.0, w * 0.5 - 20.0, 2.0, 1.0, with_alpha(C_YELLOW, 0.75));
        self.text(x + 22.0, y + 14.0, "SCORE", F_SEMI, 14.0, with_alpha(C_CYAN, 0.95));
        let score_txt = format!("{:06}", g.score);
        self.text_glow(x + 20.0, y + 34.0, &score_txt, F_BOLD, 47.0, C_YELLOW, C_GOLD);
        // Vies
        self.text_left_cy(x + 22.0, y + 112.0, "VIES", F_SEMI, 13.0, with_alpha(C_DIM, 0.82));
        let lives = g.lives.min(5);
        for i in 0..lives {
            let open = 0.42 + 0.22 * ((g.time * 5.0 + i as f32 * 0.7).sin() * 0.5 + 0.5);
            self.pac_icon(x + 84.0 + i as f32 * 29.0, y + 112.0, 10.0, open, C_YELLOW);
        }
        // Niveau à droite
        let lvl = format!("NIV. {:02}", g.level);
        let lw = self.text_width(&lvl, F_BOLD, 17.0);
        self.text_left_cy(x + w - 20.0 - lw, y + 112.0, &lvl, F_BOLD, 17.0, C_WHITE);
    }

    fn build_hud(&mut self, g: &Game, info: &UiInfo<'_>) {
        let wl = self.logical_w();
        self.draw_score_panel(g);

        // Panneau central : niveau + meilleur score
        let cw = 290.0;
        let cx = wl * 0.5 - cw * 0.5;
        let cy = 26.0;
        self.round_rect(cx, cy, cw, 70.0, 18.0, C_PANEL);
        self.round_stroke(cx, cy, cw, 70.0, 18.0, 1.3, with_alpha(C_MAGENTA, 0.32));
        self.text_center_cy(wl * 0.5, cy + 23.0, &format!("NIVEAU {:02}", g.level), F_BOLD, 22.0, C_WHITE, 1.2);
        self.text_center_cy(
            wl * 0.5,
            cy + 48.0,
            &format!("MEILLEUR  {:06}", g.high_score),
            F_SEMI,
            14.0,
            with_alpha(C_DIM, 0.9),
            1.0,
        );

        // Barre d'effet super-gomme
        if g.fright_timer > 0.0 {
            let frac = (g.fright_timer / g.fright_duration.max(0.1)).clamp(0.0, 1.0);
            let bw = 330.0;
            let bh = 12.0;
            let bx = wl * 0.5 - bw * 0.5;
            let by = cy + 96.0;
            let flash = g.fright_timer <= 2.0 && ((g.time * 9.0) as i32 % 2 == 0);
            let col = if flash {
                [1.0, 0.96, 0.82, 1.0]
            } else {
                let m = mix([C_CYAN[0], C_CYAN[1], C_CYAN[2]], [C_MAGENTA[0], C_MAGENTA[1], C_MAGENTA[2]], 1.0 - frac);
                [m[0], m[1], m[2], 1.0]
            };
            let label = if g.ghost_combo > 0 {
                format!("SUPER GOMME  ·  COMBO ×{}", g.ghost_combo)
            } else {
                "SUPER GOMME".to_string()
            };
            self.text_centered_tracked(wl * 0.5, by - 24.0, &label, F_SEMI, 14.0, with_alpha(col, 0.95), 2.0);
            self.round_rect(bx, by, bw, bh, bh * 0.5, [0.02, 0.03, 0.08, 0.82]);
            self.round_stroke(bx, by, bw, bh, bh * 0.5, 1.4, with_alpha(col, 0.55));
            if frac > 0.01 {
                let fw = (bw - 4.0) * frac;
                self.glow(bx + 2.0, by + 2.0, fw, bh - 4.0, (bh - 4.0) * 0.5, 6.0, with_alpha(col, 0.28));
                self.round_rect(bx + 2.0, by + 2.0, fw, bh - 4.0, (bh - 4.0) * 0.5, col);
            }
        }

        // Panneau d'infos à droite (caméra, qualité, IPS)
        let iw = 262.0;
        let ix = wl - 34.0 - iw;
        let iy = 26.0;
        self.round_rect(ix, iy, iw, 112.0, 18.0, C_PANEL);
        self.round_stroke(ix, iy, iw, 112.0, 18.0, 1.3, with_alpha(C_CYAN, 0.30));
        self.round_rect(ix + 18.0, iy + 1.0, iw - 36.0, 2.0, 1.0, with_alpha(C_CYAN, 0.55));
        self.text_left_cy(ix + 18.0, iy + 25.0, "CAMÉRA", F_SEMI, 13.0, with_alpha(C_DIM, 0.85));
        let cam = g.rig.mode.label();
        let cw2 = self.text_width(cam, F_BOLD, 16.0);
        self.text_left_cy(ix + iw - 18.0 - cw2, iy + 25.0, cam, F_BOLD, 16.0, C_CYAN);
        self.text_left_cy(ix + 18.0, iy + 51.0, "QUALITÉ", F_SEMI, 13.0, with_alpha(C_DIM, 0.85));
        let qw = self.text_width(info.quality_label, F_BOLD, 16.0);
        self.text_left_cy(ix + iw - 18.0 - qw, iy + 51.0, info.quality_label, F_BOLD, 16.0, C_MAGENTA);
        // séparateur
        self.round_rect(ix + 18.0, iy + 68.0, iw - 36.0, 1.0, 0.5, [1.0, 1.0, 1.0, 0.10]);
        let fps_col = if info.fps >= 55.0 { C_GREEN } else if info.fps >= 35.0 { C_YELLOW } else { C_RED };
        self.text_left_cy(ix + 18.0, iy + 88.0, "PERFORMANCE", F_SEMI, 13.0, with_alpha(C_DIM, 0.85));
        let fps_txt = format!("{:.0} IPS", info.fps);
        let fw = self.text_width(&fps_txt, F_BOLD, 19.0);
        self.text_left_cy(ix + iw - 18.0 - fw, iy + 88.0, &fps_txt, F_BOLD, 19.0, fps_col);

        // Badge mode triche (F8)
        if g.cheat_mode {
            let bw = 196.0;
            let bx = wl - 34.0 - bw;
            let byy = iy + 122.0;
            let pulse = 0.72 + 0.28 * (g.time * 6.0).sin().abs();
            self.glow(bx, byy, bw, 34.0, 17.0, 10.0, with_alpha(C_YELLOW, 0.16 * pulse));
            self.round_rect(bx, byy, bw, 34.0, 17.0, [0.22, 0.14, 0.02, 0.90]);
            self.round_stroke(bx, byy, bw, 34.0, 17.0, 1.4, with_alpha(C_YELLOW, 0.85));
            self.text_center_cy(bx + bw * 0.5, byy + 17.0, "MODE TRICHE  ·  F8", F_BOLD, 14.5, with_alpha(C_YELLOW, pulse), 1.2);
        }

        // Mini-carte en caméra Poursuite
        if g.rig.mode == crate::camera::CamMode::Poursuite && !matches!(g.phase, Phase::GameOver) {
            self.draw_minimap(g, ix, iy + if g.cheat_mode { 166.0 } else { 126.0 }, iw);
        }

        // Aide en bas
        if !matches!(g.phase, Phase::GameOver) {
            let help = "FLÈCHES / ZQSD  ·  C CAMÉRA  ·  F2 QUALITÉ  ·  P PAUSE  ·  M SON  ·  F11 PLEIN ÉCRAN";
            self.text(40.0, 1046.0, help, F_SEMI, 13.5, [0.02, 0.02, 0.05, 0.65]);
            self.text(38.5, 1044.5, help, F_SEMI, 13.5, with_alpha(C_DIM, 0.80));
        }

        // Bannières d'état
        if g.phase == Phase::Playing && g.ready_timer > 0.0 {
            let s = self.scale;
            let cx = wl * 0.5;
            let cy = 355.0;
            self.glow(cx - 150.0, cy - 44.0, 300.0, 88.0, 24.0, 26.0, with_alpha(C_YELLOW, 0.07));
            let pulse = 0.82 + 0.18 * (g.time * 6.0).sin().abs();
            self.text_centered_glow(
                cx,
                cy - 36.0,
                "PRÊT !",
                F_DISPLAY,
                46.0,
                with_alpha(C_YELLOW, pulse.max(0.8)),
                C_GOLD,
            );
            let _ = s;
        }
        if g.phase == Phase::LevelClear {
            let cx = wl * 0.5;
            let cy = 390.0;
            self.rect(0.0, cy - 90.0, wl, 180.0, [0.01, 0.01, 0.04, 0.55]);
            self.text_centered_glow(cx, cy - 58.0, "LABYRINTHE NETTOYÉ !", F_DISPLAY, 40.0, C_YELLOW, C_GOLD);
            self.text_center_cy(
                cx,
                cy + 22.0,
                &format!("NIVEAU {} TERMINÉ  ·  PRÉPARATION DU NIVEAU {}", g.level, g.level + 1),
                F_SEMI,
                18.0,
                C_CYAN,
                1.0,
            );
        }
    }

    fn draw_minimap(&mut self, g: &Game, x: f32, y: f32, w: f32) {
        let pad = 14.0;
        let cell = ((w - pad * 2.0) / COLS as f32).min(6.0);
        let map_w = cell * COLS as f32;
        let map_h = cell * ROWS as f32;
        let h = map_h + pad * 2.0 + 22.0;
        self.round_rect(x, y, w, h, 18.0, C_PANEL);
        self.round_stroke(x, y, w, h, 18.0, 1.3, with_alpha(C_MAGENTA, 0.30));
        self.text_left_cy(x + pad, y + 17.0, "MINI-CARTE", F_SEMI, 12.5, with_alpha(C_CYAN, 0.9));
        let mx = x + (w - map_w) * 0.5;
        let my = y + pad + 20.0;
        // fond
        self.round_rect(mx - 4.0, my - 4.0, map_w + 8.0, map_h + 8.0, 8.0, [0.01, 0.015, 0.04, 0.75]);

        // murs
        for row in 0..ROWS {
            for col in 0..COLS {
                let ch = maze::cell_char(col, row);
                let cx = mx + (col as f32 + 0.5) * cell;
                let cy = my + (row as f32 + 0.5) * cell;
                if ch == b'#' {
                    let wall = (col < 6 || col > 21) && row == maze::TUNNEL_ROW;
                    if !(wall && (col == 0 || col == COLS - 1)) {
                        let c = if ch == b'#' { [0.10, 0.32, 0.55, 0.72] } else { [0.1, 0.1, 0.2, 0.4] };
                        self.round_rect(cx - cell * 0.5, cy - cell * 0.5, cell, cell, 1.2, c);
                    }
                } else if ch == b'=' {
                    self.round_rect(cx - cell * 0.5, cy - cell * 0.22, cell, cell * 0.44, 0.8, with_alpha(C_MAGENTA, 0.9));
                } else if ch == b'o' {
                    self.round_rect(cx - cell * 0.36, cy - cell * 0.36, cell * 0.72, cell * 0.72, cell * 0.36, with_alpha(C_MAGENTA, 0.95));
                }
            }
        }
        // gommes actives
        for p in &g.pellets {
            if !p.active || p.power {
                continue;
            }
            let cx = mx + (p.col as f32 + 0.5) * cell;
            let cy = my + (p.row as f32 + 0.5) * cell;
            self.round_rect(cx - cell * 0.18, cy - cell * 0.18, cell * 0.36, cell * 0.36, cell * 0.18, [1.0, 0.86, 0.52, 0.85]);
        }
        // fruit
        if g.fruit.is_some() {
            let cx = mx + (maze::FRUIT_GX) * cell;
            let cy = my + (maze::FRUIT_GZ) * cell;
            self.round_rect(cx - 3.0, cy - 3.0, 6.0, 6.0, 1.5, C_YELLOW);
        }
        // fantômes
        for gh in &g.ghosts {
            if gh.behavior == crate::game::GhostBehavior::InHouse {
                continue;
            }
            let cx = mx + gh.pos.x * cell;
            let cy = my + gh.pos.y * cell;
            let col = if gh.behavior == crate::game::GhostBehavior::Eaten {
                [0.7, 0.85, 1.0, 0.9]
            } else if g.fright_timer > 0.0 && gh.behavior == crate::game::GhostBehavior::Roam {
                if g.fright_timer <= 2.0 && ((g.time * 5.0) as i32 % 2 == 0) {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [0.25, 0.45, 1.0, 1.0]
                }
            } else {
                let c = crate::game::GHOST_COLORS[gh.index];
                [c[0], c[1], c[2], 1.0]
            };
            self.round_rect(cx - 3.6, cy - 3.6, 7.2, 7.2, 3.0, col);
        }
        // Pac-Man
        let pxc = mx + clamp_grid_x(g.pac.pos.x, 0.0, COLS as f32) * cell;
        let pyc = my + clamp_grid_x(g.pac.pos.y, 0.0, ROWS as f32) * cell;
        self.pac_icon(pxc, pyc, 4.3, 0.55, C_YELLOW);
    }

    fn build_popups(&mut self, g: &Game) {
        if g.popups.is_empty() {
            return;
        }
        let view_w = self.width;
        let view_h = self.height;
        for p in &g.popups {
            let frac = (p.age / p.life).clamp(0.0, 1.0);
            let world = Vec3::new(p.world.x, p.height + frac * 0.9, p.world.y);
            if let Some((sx, sy)) = g.camera.project(world, view_w, view_h) {
                let lx = sx / self.scale;
                let ly = sy / self.scale;
                let alpha = (1.0 - smoothstep_f(0.62, 1.0, frac)) * smoothstep_f(0.0, 0.12, frac);
                let pop = 1.0 + 0.25 * (1.0 - smoothstep_f(0.0, 0.25, frac));
                let px = 24.0 * pop;
                let col = with_alpha([p.color[0], p.color[1], p.color[2], 1.0], alpha * p.color[3]);
                let w = self.text_width(&p.text, F_BOLD, px);
                self.text_center_cy(lx + 1.5, ly + 2.0, &p.text, F_BOLD, px, [0.0, 0.0, 0.02, alpha * 0.75], 0.0);
                let _ = w;
                self.text_centered_glow_cy(lx, ly, &p.text, F_BOLD, px, col, col, 0.0);
            }
        }
    }

    fn dim_screen(&mut self, alpha: f32) {
        let wl = self.logical_w();
        self.rect(-10.0, -10.0, wl + 20.0, 1100.0, [0.008, 0.008, 0.035, alpha]);
    }

    fn build_pause(&mut self, g: &Game, info: &UiInfo<'_>) {
        let wl = self.logical_w();
        self.dim_screen(0.60);
        let pw = 500.0;
        let ph = 620.0;
        let x = wl * 0.5 - pw * 0.5;
        let y = 1080.0 * 0.5 - ph * 0.5;
        self.glass_panel(x, y, pw, ph, 26.0, C_CYAN, C_MAGENTA);
        let ix = x + 46.0;
        let iw = pw - 92.0;
        self.text_centered_glow(wl * 0.5, y + 40.0, "PAUSE", F_DISPLAY, 58.0, C_CYAN, C_CYAN);
        self.text_center_cy(wl * 0.5, y + 124.0, "LE LABYRINTHE REPREND SON SOUFFLE", F_SEMI, 14.0, with_alpha(C_DIM, 0.9), 1.6);
        self.round_rect(ix, y + 146.0, iw * 0.5, 2.0, 1.0, with_alpha(C_CYAN, 0.5));
        self.round_rect(ix + iw * 0.5, y + 146.0, iw * 0.5, 2.0, 1.0, with_alpha(C_MAGENTA, 0.5));
        let mut by = y + 172.0;
        let bh = 56.0;
        let gap = 12.0;
        self.menu_button(ix, by, iw, 62.0, "REPRENDRE", Some("ÉCHAP"), BtnStyle::Primary, UiAction::Resume);
        by += 62.0 + gap;
        self.menu_button(ix, by, iw, bh, "RECOMMENCER", None, BtnStyle::Normal, UiAction::Restart);
        by += bh + gap;
        self.menu_button(
            ix,
            by,
            iw,
            bh,
            "CAMÉRA",
            Some(&format!("{}  ›", g.rig.mode.label())),
            BtnStyle::Normal,
            UiAction::ToggleCamera,
        );
        by += bh + gap;
        self.menu_button(
            ix,
            by,
            iw,
            bh,
            "QUALITÉ",
            Some(&format!("{}  ›", info.quality_label)),
            BtnStyle::Normal,
            UiAction::ToggleQuality,
        );
        by += bh + gap;
        self.menu_button(ix, by, iw, bh, "MENU PRINCIPAL", None, BtnStyle::Danger, UiAction::ToTitle);
        by += bh;
        let help = "SCORE ACTUEL  {:06}  ·  NIVEAU {:02}";
        self.text_center_cy(
            wl * 0.5,
            y + ph - 34.0,
            &help.replacen("{:06}", &format!("{:06}", g.score), 1).replacen("{:02}", &format!("{:02}", g.level), 1),
            F_SEMI,
            13.5,
            with_alpha(C_DIM, 0.8),
            1.0,
        );
    }

    fn build_game_over(&mut self, g: &Game) {
        let wl = self.logical_w();
        self.dim_screen(0.66);
        let pw = 640.0;
        let ph = 610.0;
        let x = wl * 0.5 - pw * 0.5;
        let y = 1080.0 * 0.5 - ph * 0.5;
        self.glass_panel(x, y, pw, ph, 26.0, C_MAGENTA, C_CYAN);
        let ix = x + 54.0;
        let iw = pw - 108.0;

        self.text_centered_glow(wl * 0.5, y + 40.0, "PARTIE TERMINÉE", F_DISPLAY, 38.0, C_MAGENTA, C_MAGENTA);
        let record = g.score > 0 && g.score >= g.high_score;
        if record {
            let pulse = 0.65 + 0.35 * (g.time * 5.0).sin().abs();
            self.text_center_cy(
                wl * 0.5,
                y + 112.0,
                "★  NOUVEAU RECORD  ★",
                F_BOLD,
                20.0,
                with_alpha(C_YELLOW, pulse),
                2.6,
            );
        } else {
            self.text_center_cy(
                wl * 0.5,
                y + 112.0,
                "LE LABYRINTHE A EU RAISON DE VOUS",
                F_SEMI,
                15.0,
                with_alpha(C_DIM, 0.9),
                1.6,
            );
        }

        // Bloc score
        let bx = ix;
        let by = y + 146.0;
        self.round_rect(bx, by, iw, 160.0, 18.0, [0.02, 0.03, 0.08, 0.72]);
        self.round_stroke(bx, by, iw, 160.0, 18.0, 1.2, with_alpha(C_CYAN, 0.26));
        self.text_center_cy(wl * 0.5, by + 27.0, "SCORE FINAL", F_SEMI, 14.0, with_alpha(C_CYAN, 0.95), 2.4);
        let score_txt = format!("{:06}", g.score);
        self.text_centered_glow(wl * 0.5, by + 48.0, &score_txt, F_BOLD, 76.0, C_YELLOW, C_GOLD);
        self.text_center_cy(
            wl * 0.5,
            by + 136.0,
            &format!("MEILLEUR  {:06}   ·   NIVEAU ATTEINT  {:02}", g.high_score.max(g.score), g.level),
            F_SEMI,
            15.0,
            with_alpha(C_DIM, 0.9),
            0.8,
        );

        let mut by2 = by + 186.0;
        let bh = 58.0;
        let gap = 12.0;
        self.menu_button(ix, by2, iw, 64.0, "REJOUER", Some("ENTRÉE"), BtnStyle::Primary, UiAction::Restart);
        by2 += 64.0 + gap;
        self.menu_button(ix, by2, iw, bh, "MENU PRINCIPAL", None, BtnStyle::Normal, UiAction::ToTitle);
        by2 += bh + gap;
        self.menu_button(ix, by2, iw, bh, "QUITTER", Some("ÉCHAP"), BtnStyle::Danger, UiAction::Quit);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnStyle {
    Primary,
    Normal,
    Danger,
}

fn smoothstep_f(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn clamp_grid_x(v: f32, lo: f32, hi: f32) -> f32 {
    v.clamp(lo, hi)
}

// Utilitaire de formatage pour les tests / le HUD
#[allow(dead_code)]
pub fn format_score(v: u32) -> String {
    format!("{:06}", v)
}
