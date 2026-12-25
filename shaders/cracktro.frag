#version 460
// NEON CHOMP RT — CRACKTRO « ABOUT » — MEGA DÉMO SUR UN SEUL ÉCRAN
// Tous les effets sont visibles simultanément dans des panneaux :
// fond plasma + starfield + copperbars, tunnel, rotozoomer + water/ripple,
// Star Wars (fond), BOBs & sprites, vector balls, Glenz (overlay CPU),
// flat/Gouraud/Phong, morphing SDF. Les scrollers, le logo ondulant, les
// boîtes ANSI et les vecteurs Glenz sont dessinés par-dessus (overlay UI).

layout(location = 0) in vec2 vUv;
layout(location = 0) out vec4 outColor;

layout(push_constant) uniform PC {
    float time;
    float fade;
    float aspect;
    float width;
    float height;
    float p0;
    float p1;
    float p2;
} pc;

const float PI = 3.14159265359;
const float TAU = 6.28318530718;

// Rectangles normalisés (x0, y0, x1, y1) — identiques à ceux de cracktro.rs
const vec4 R_TUNNEL = vec4(0.00833, 0.13519, 0.18333, 0.39444);
const vec4 R_ROTO   = vec4(0.18750, 0.13519, 0.36250, 0.39444);
const vec4 R_STAR   = vec4(0.36667, 0.13519, 0.72083, 0.39444);
const vec4 R_BOBS   = vec4(0.72500, 0.13519, 0.99167, 0.39444);
const vec4 R_VBALL  = vec4(0.00833, 0.40185, 0.18333, 0.66111);
const vec4 R_GLENZ  = vec4(0.18750, 0.40185, 0.36250, 0.66111);
const vec4 R_SHADE  = vec4(0.36667, 0.40185, 0.57500, 0.66111);
const vec4 R_MORPH  = vec4(0.57917, 0.40185, 0.72083, 0.66111);
const vec4 R_BANNER = vec4(0.00833, 0.04815, 0.99167, 0.12778);
const vec4 R_STRIP  = vec4(0.00833, 0.66852, 0.99167, 0.79444);

// ---------------------------------------------------------------------------
// Utilitaires
// ---------------------------------------------------------------------------
float hash11(float n) { return fract(sin(n * 127.1) * 43758.5453123); }

float hash21(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

vec3 hash33(vec3 p3) {
    p3 = fract(p3 * vec3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yxz + 33.33);
    return fract((p3.xxy + p3.yxx) * p3.zyx);
}

mat2 rot(float a) {
    float c = cos(a), s = sin(a);
    return mat2(c, -s, s, c);
}

float bayer2(vec2 a) { a = floor(a); return fract(a.x / 2.0 + a.y * a.y * 0.75); }
float bayer4(vec2 a) { return bayer2(0.5 * a) * 0.25 + bayer2(a); }

float sdRoundBox(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

vec3 pal(float t, float shift) {
    return 0.5 + 0.5 * cos(TAU * (t + vec3(0.0, 0.33, 0.67) + shift));
}

bool inRect(vec2 uv, vec4 r) {
    return uv.x >= r.x && uv.x <= r.z && uv.y >= r.y && uv.y <= r.w;
}
vec2 luvOf(vec2 uv, vec4 r) { return (uv - r.xy) / (r.zw - r.xy); }
float panelAspect(vec4 r) { return (r.z - r.x) * pc.aspect / (r.w - r.y); }
vec2 lposOf(vec2 luv, vec4 r) { return (luv - 0.5) * vec2(panelAspect(r), 1.0); }

// Cadre néon commun à tous les panneaux.
vec3 finishPanel(vec2 uv, vec4 r, vec3 effect, vec3 accent, float t) {
    vec2 luv = luvOf(uv, r);
    float pa = panelAspect(r);
    vec2 e = min(luv, 1.0 - luv) * vec2(pa, 1.0);
    float edge = min(e.x, e.y);
    float border = smoothstep(0.014, 0.006, edge);
    vec3 c = mix(effect, vec3(0.008, 0.010, 0.035), border * 0.72);
    float line = exp(-pow((edge - 0.0065) / 0.0022, 2.0));
    c += accent * line * (0.72 + 0.18 * sin(t * 2.0 + r.x * 20.0));
    c += accent * exp(-max(edge - 0.0065, 0.0) * 90.0) * 0.14;
    return c;
}

// ---------------------------------------------------------------------------
// Starfield 3D
// ---------------------------------------------------------------------------
vec3 starfield(vec2 p, float t, float speed, float seed, float layers) {
    vec3 col = vec3(0.0);
    for (int L = 0; L < 2; L++) {
        if (float(L) >= layers) break;
        float fl = float(L);
        for (int i = 0; i < 22; i++) {
            float fi = float(i);
            vec3 h = hash33(vec3(fi * 1.37 + seed * 13.1 + fl * 41.0, fi * 2.11 + seed * 3.3, fi * 0.73 + fl * 7.7));
            float z = fract(h.z - t * speed * (0.7 + 0.5 * fl) + 1.0);
            float zc = z + 0.10;
            vec2 pos = (h.xy * 2.0 - 1.0) * (0.62 / zc) * (0.75 + 0.25 * fl);
            float d = length(p - pos);
            float size = 0.004 + 0.010 * (1.0 - z) * (1.0 + fl * 0.4);
            float tw = 0.55 + 0.45 * sin(t * (2.0 + h.x * 3.0) + h.y * 40.0);
            vec3 sc = mix(vec3(0.55, 0.80, 1.0), vec3(1.0, 0.90, 0.75), h.x);
            float core = smoothstep(size, 0.0, d);
            float halo = exp(-d * d / (size * size * 12.0 + 1e-5)) * 0.25;
            col += sc * (core + halo) * tw * (0.35 + 0.65 * z) * (1.0 - fl * 0.3);
        }
    }
    return col;
}

// ---------------------------------------------------------------------------
// Plasma & copperbars
// ---------------------------------------------------------------------------
float plasma(vec2 p, float t) {
    float v = sin(p.x * 3.4 + t * 0.9) + sin(p.y * 4.3 - t * 0.7)
            + sin((p.x + p.y) * 3.1 + t * 0.5)
            + sin(length(p * 1.8 + vec2(sin(t * 0.4), cos(t * 0.33))) * 5.2 - t * 1.3);
    return v * 0.25;
}
vec3 plasmaColor(float v, float t) { return pal(v * 0.85 + t * 0.045, 0.06); }

vec3 copperColor(float x, float phase) {
    float v = clamp(x, 0.0, 1.0);
    vec3 c = mix(vec3(0.25, 0.05, 0.01), vec3(1.0, 0.45, 0.08), smoothstep(0.0, 0.45, v));
    c = mix(c, vec3(1.0, 0.88, 0.45), smoothstep(0.42, 0.80, v));
    c = mix(c, vec3(1.0, 0.98, 0.90), smoothstep(0.82, 1.0, v));
    vec3 neon = pal(v * 0.8 + phase * 0.13, 0.08);
    return mix(c, neon, 0.35 + 0.25 * sin(phase * 1.7));
}

vec3 copperBand(vec2 uv, float t, float y0, float y1, int count, float phase) {
    vec3 col = vec3(0.0);
    for (int i = 0; i < 10; i++) {
        if (i >= count) break;
        float fi = float(i) / float(max(count - 1, 1));
        float x = uv.x;
        float y = mix(y0, y1, fi)
                + 0.017 * sin(x * TAU * 1.35 + t * 1.3 + float(i) * 0.85 + phase)
                + 0.006 * sin(x * TAU * 3.1 - t * 2.2 + float(i) * 1.7);
        float d = abs(uv.y - y);
        float bar = smoothstep(0.010, 0.0, d);
        float core = smoothstep(0.003, 0.0, d);
        float halo = exp(-d * 44.0) * 0.22;
        float shade = clamp(1.0 - d / 0.012, 0.0, 1.0);
        vec3 c = copperColor(shade, float(i) * 0.7 + phase + x * 0.25);
        col += c * (bar * 0.62 + core * 0.38 + halo);
    }
    return col;
}

// ---------------------------------------------------------------------------
// Tunnel (panneau)
// ---------------------------------------------------------------------------
vec3 tunnelPanel(vec2 lp, float t) {
    float r = length(lp) + 0.035;
    float a = atan(lp.y, lp.x);
    float d = 1.0 / r;
    float twist = 0.22 * sin(t * 0.6);
    float u = a / TAU + d * 0.22 + twist + t * 0.10;
    float v = d * 0.42 - t * 0.85;
    vec2 cell = floor(vec2(u * 10.0, v * 9.0));
    float checker = mod(cell.x + cell.y, 2.0);
    vec3 c1 = vec3(0.04, 0.62, 1.0);
    vec3 c2 = vec3(1.0, 0.12, 0.62);
    vec3 c3 = vec3(0.35, 0.10, 0.95);
    vec3 base = mix(c1, c2, checker);
    base = mix(base, c3, 0.35 * (0.5 + 0.5 * sin(u * TAU * 2.0 + t)));
    vec2 f = fract(vec2(u * 10.0, v * 9.0));
    float ring = smoothstep(0.10, 0.0, abs(length(f - 0.5) - 0.30));
    base += vec3(0.9, 0.95, 1.0) * ring * 0.35;
    float fog = smoothstep(0.04, 0.42, r);
    vec3 col = base * fog * 0.95;
    col += vec3(0.9, 0.5, 1.0) * 0.85 * exp(-r * 14.0);
    col += vec3(0.15, 0.35, 0.9) * 0.35 * exp(-r * 3.5);
    col += vec3(0.6, 0.9, 1.0) * 0.12 * pow(0.5 + 0.5 * sin(v * 20.0), 6.0) * fog;
    return col;
}

// ---------------------------------------------------------------------------
// Rotozoomer + water / ripple (panneau)
// ---------------------------------------------------------------------------
float waterHeight(vec2 q, float t) {
    float h = 0.0;
    h += sin(q.x * 16.0 + t * 2.1 + sin(q.y * 7.0 + t * 0.8));
    h += 0.6 * sin(q.y * 21.0 - t * 2.8 + sin(q.x * 9.0 - t * 0.6));
    h += 0.5 * sin(length(q - vec2(0.18 * sin(t * 0.5), 0.10 * cos(t * 0.7))) * 28.0 - t * 4.0);
    return h / 2.1;
}

vec3 rotozoomWaterPanel(vec2 lp, float t) {
    float eps = 0.006;
    float h0 = waterHeight(lp, t);
    float hx = waterHeight(lp + vec2(eps, 0.0), t);
    float hy = waterHeight(lp + vec2(0.0, eps), t);
    vec3 n = normalize(vec3((h0 - hx) / eps * 0.045, (h0 - hy) / eps * 0.045, 1.0));
    vec2 disp = n.xy * 0.085;

    vec2 q = lp + disp;
    float ang = t * 0.38 + 0.30 * sin(t * 0.55);
    float zoom = 1.25 + 0.45 * sin(t * 0.8);
    q = rot(ang) * q * zoom;
    vec2 cell = floor(q * 5.5);
    float chk = mod(cell.x + cell.y, 2.0);
    vec3 colA = vec3(0.03, 0.08, 0.30);
    vec3 colB = vec3(0.95, 0.22, 0.62);
    vec3 roto = mix(colA, colB, chk);
    roto += vec3(0.10, 0.45, 0.65) * (0.25 + 0.25 * sin(q.x * 4.0 + q.y * 3.0 + t));
    vec2 f = fract(q * 5.5);
    float grid = smoothstep(0.05, 0.0, min(min(f.x, 1.0 - f.x), min(f.y, 1.0 - f.y)));
    roto += vec3(0.4, 0.9, 1.0) * grid * 0.45;

    vec3 lightDir = normalize(vec3(0.35, -0.55, 0.75));
    vec3 viewDir = vec3(0.0, 0.0, 1.0);
    vec3 hv = normalize(lightDir + viewDir);
    float spec = pow(max(dot(n, hv), 0.0), 80.0);
    float fres = pow(1.0 - max(n.z, 0.0), 2.0);
    vec3 waterTint = mix(vec3(0.01, 0.12, 0.22), vec3(0.05, 0.42, 0.55), 0.5 + 0.5 * h0);
    vec3 col = mix(roto * 0.88, waterTint * 1.1, 0.22 + 0.25 * fres);
    col += vec3(0.85, 0.97, 1.0) * spec * 1.5;
    float caust = pow(abs(sin(lp.x * 15.0 + 2.0 * h0 + t * 1.5) * sin(lp.y * 17.0 - 1.6 * h0 - t * 1.2)), 5.0);
    col += vec3(0.25, 0.75, 0.95) * caust * 0.45;
    col += vec3(0.1, 0.45, 0.8) * smoothstep(0.55, 1.0, h0) * 0.25;
    return col;
}

// ---------------------------------------------------------------------------
// Fond Star Wars (panneau) : soleil rétro + grille + étoiles
// ---------------------------------------------------------------------------
vec3 starWarsBackdrop(vec2 uv, float t) {
    vec2 luv = luvOf(uv, R_STAR);
    float pa = panelAspect(R_STAR);
    vec2 lp = lposOf(luv, R_STAR);
    vec3 col = vec3(0.006, 0.005, 0.026) + starfield(lp * 1.6, t, 0.07, 3.0, 1.0) * 0.95;

    const float HORIZON = 0.235;
    vec2 suv = vec2((luv.x - 0.5) * pa, luv.y - 0.125);
    float sr = length(suv);
    float disk = smoothstep(0.105, 0.100, sr);
    float stripe = smoothstep(0.30, 0.62, fract((suv.y + 0.20) * 44.0 - t * 0.35));
    float lower = smoothstep(-0.01, 0.05, suv.y);
    float sun = disk * mix(1.0, stripe, lower);
    vec3 sunCol = mix(vec3(1.0, 0.86, 0.25), vec3(1.0, 0.16, 0.52), smoothstep(-0.10, 0.10, suv.y));
    col = mix(col, sunCol * 1.5, sun);
    col += vec3(1.0, 0.25, 0.55) * 0.28 * exp(-abs(luv.y - HORIZON) * 34.0);
    col += vec3(0.55, 0.20, 0.9) * 0.18 * exp(-abs(luv.y - HORIZON) * 8.0);

    if (luv.y > HORIZON) {
        float gy = luv.y - HORIZON;
        vec2 g = vec2((luv.x - 0.5) * pa, gy);
        vec2 gp = vec2(g.x / (gy + 0.035) * 0.55, 0.32 / (gy + 0.035) + t * 0.70);
        vec2 gf = abs(fract(gp) - 0.5);
        float line = smoothstep(0.045, 0.0, min(gf.x, gf.y));
        float fadeG = smoothstep(0.0, 0.035, gy) * smoothstep(0.42, 0.05, gy);
        col += vec3(0.95, 0.20, 0.70) * line * 0.60 * fadeG;
        col += vec3(0.07, 0.02, 0.13) * fadeG;
    }
    return col;
}

// ---------------------------------------------------------------------------
// BOBs & sprites (panneau) : Pac-Man, fantômes et orbes rebondissants
// ---------------------------------------------------------------------------
vec3 bobsPanel(vec2 uv, float t) {
    vec2 luv = luvOf(uv, R_BOBS);
    float pa = panelAspect(R_BOBS);
    vec2 lp = lposOf(luv, R_BOBS);
    vec3 col = vec3(0.010, 0.012, 0.040) + starfield(lp * 1.5, t, 0.10, 15.0, 1.0) * 0.55;

    // grille de sol en bas
    float floorMask = smoothstep(0.80, 0.86, luv.y);
    vec2 fg = vec2((luv.x - 0.5) * pa, luv.y - 0.82);
    vec2 fgp = vec2(fg.x / (fg.y + 0.08) * 0.55, 0.30 / (fg.y + 0.08) - t * 0.55);
    vec2 fgf = abs(fract(fgp) - 0.5);
    float fline = smoothstep(0.05, 0.0, min(fgf.x, fgf.y));
    col += vec3(0.10, 0.45, 0.85) * fline * floorMask * 0.55;
    col += vec3(0.02, 0.01, 0.07) * floorMask;

    // 4 Pac-Man BOBs
    for (int i = 0; i < 4; i++) {
        float fi = float(i);
        float cx = 0.095 + 0.155 * fi + 0.014 * sin(t * 0.8 + fi * 1.7);
        float bounce = abs(sin(t * (1.15 + 0.13 * fi) + fi * 1.9));
        float cy = 0.47 - 0.20 * bounce;
        float rad = 0.072 + 0.010 * sin(fi * 2.1);
        vec2 q = vec2((luv.x - cx) * pa, luv.y - cy);
        float ang = abs(atan(q.y, q.x));
        float open = 0.14 + 0.40 * abs(sin(t * 7.5 + fi * 1.2));
        float d = length(q) - rad;
        float body = smoothstep(0.006, -0.006, d) * smoothstep(open - 0.05, open + 0.05, ang);
        float glow = exp(-max(d, 0.0) * 22.0) * 0.35;
        vec2 sq = vec2((luv.x - cx) * pa, luv.y - 0.74);
        float sh = exp(-dot(sq * vec2(1.0, 5.5), sq * vec2(1.0, 5.5)) * 260.0) * (1.0 - bounce) * 0.45;
        col *= 1.0 - sh;
        vec3 pacCol = mix(vec3(1.0, 0.86, 0.12), vec3(1.0, 0.62, 0.08), 0.5 + 0.5 * sin(fi + t * 2.0));
        col += pacCol * glow;
        col = mix(col, pacCol, body);
        col += vec3(1.0, 0.98, 0.85) * smoothstep(rad * 0.36, 0.0, length(q - vec2(-rad * 0.32, -rad * 0.38))) * body * 0.55;
    }

    // 3 fantômes BOBs
    for (int i = 0; i < 3; i++) {
        float fi = float(i);
        float cx = 0.19 + 0.31 * fi + 0.018 * sin(t * 0.95 + fi * 2.2);
        float bounce = abs(cos(t * (0.95 + 0.11 * fi) + fi * 1.4));
        float cy = 0.64 - 0.19 * bounce;
        float r = 0.082;
        vec2 q = vec2((luv.x - cx) * pa, luv.y - cy);
        vec2 cq = vec2(q.x, min(q.y + 0.022, 0.0));
        float dc = length(cq) - r;
        float bottom = q.y - (r * 1.10 + 0.020 * sin(q.x / r * PI * 3.0 + t * 6.0 + fi * 1.3));
        float d = max(dc, bottom);
        float body = smoothstep(0.006, -0.006, d);
        float glow = exp(-max(d, 0.0) * 20.0) * 0.30;
        vec3 gcol = vec3(1.0, 0.16, 0.24);
        if (i == 1) gcol = vec3(1.0, 0.50, 0.84);
        if (i == 2) gcol = vec3(0.12, 0.84, 1.0);
        col += gcol * glow;
        col = mix(col, gcol * (0.78 + 0.22 * smoothstep(0.0, -r * 1.4, q.y)), body);
        for (int e = 0; e < 2; e++) {
            float sx = (e == 0) ? -1.0 : 1.0;
            vec2 ec = vec2(sx * r * 0.36, -r * 0.18);
            float ew = length((q - ec) / vec2(0.030, 0.039)) - 1.0;
            float eye = smoothstep(0.14, -0.14, ew) * body;
            col = mix(col, vec3(0.96, 0.98, 1.0), eye);
            vec2 pc2 = ec + vec2(0.011 + 0.007 * sin(t * 4.0 + fi), 0.003);
            float pu = smoothstep(0.022, 0.012, length(q - pc2)) * body;
            col = mix(col, vec3(0.08, 0.22, 0.85), pu);
        }
    }

    // 4 orbes « bobs » scintillants
    for (int i = 0; i < 4; i++) {
        float fi = float(i);
        float cx = 0.115 + 0.235 * fi + 0.02 * sin(t * 1.3 + fi * 2.7);
        float cy = 0.87 - 0.04 * abs(sin(t * 2.1 + fi * 1.1));
        vec2 q = vec2((luv.x - cx) * pa, luv.y - cy);
        float r = 0.026 + 0.006 * sin(t * 3.0 + fi);
        float d = length(q);
        vec3 oc = pal(0.25 + fi * 0.18, 0.1);
        col += oc * (smoothstep(r, 0.0, d) * 0.9 + exp(-d * 22.0) * 0.35);
        col += vec3(1.0) * smoothstep(r * 0.35, 0.0, length(q - vec2(-r * 0.3, -r * 0.3))) * 0.6;
    }
    return col;
}

// ---------------------------------------------------------------------------
// Vector balls (panneau) : nœud de tore (2,3) + globe
// ---------------------------------------------------------------------------
vec3 vballsPanel(vec2 uv, float t) {
    vec2 lp = lposOf(luvOf(uv, R_VBALL), R_VBALL);
    vec3 col = vec3(0.008, 0.010, 0.035) + starfield(lp * 2.2, t, 0.08, 21.0, 1.0) * 0.35;
    vec2 vc = vec2(0.02, -0.02);
    col += vec3(0.05, 0.10, 0.30) * 0.45 * exp(-length(lp - vc) * 3.2);

    // Nœud de tore (p=2, q=3)
    for (int i = 0; i < 56; i++) {
        float fi = float(i) / 56.0;
        float a = fi * TAU * 2.0 + t * 0.55;
        float rr = 1.9 + cos(3.0 * a);
        vec3 P = vec3(rr * cos(2.0 * a), rr * sin(2.0 * a), sin(3.0 * a) * 1.4) * 0.155;
        float ay = t * 0.65;
        float ax = 0.62 + 0.35 * sin(t * 0.45);
        P = vec3(P.x * cos(ay) + P.z * sin(ay), P.y, -P.x * sin(ay) + P.z * cos(ay));
        P = vec3(P.x, P.y * cos(ax) - P.z * sin(ax), P.y * sin(ax) + P.z * cos(ax));
        float persp = 1.25 / (1.25 - P.z * 1.8);
        vec2 sp = vc + P.xy * persp * 1.12;
        float size = 0.016 * persp;
        float d = length(lp - sp);
        vec3 bc = pal(fi * 1.5 + t * 0.12, 0.05);
        float tw = 0.65 + 0.35 * sin(t * 6.0 + fi * 40.0);
        col += bc * (smoothstep(size * 1.8, 0.0, d) * 1.05 + exp(-d * 24.0) * 0.30) * tw;
        col += vec3(1.0) * smoothstep(size * 0.45, 0.0, d) * 0.55 * tw;
    }
    // Globe de vector balls
    vec2 gc = vec2(-0.35, 0.22);
    col += vec3(0.04, 0.09, 0.25) * 0.35 * exp(-length(lp - gc) * 5.0);
    for (int i = 0; i < 26; i++) {
        float fi = float(i);
        float y = 1.0 - 2.0 * (fi + 0.5) / 26.0;
        float rad = sqrt(max(0.0, 1.0 - y * y));
        float th = fi * 2.39996323 + t * 0.8;
        vec3 P = vec3(cos(th) * rad, y, sin(th) * rad) * 0.115;
        float ay = t * 0.9;
        P = vec3(P.x * cos(ay) + P.z * sin(ay), P.y, -P.x * sin(ay) + P.z * cos(ay));
        float persp = 1.25 / (1.25 - P.z * 1.6);
        vec2 sp = gc + P.xy * persp;
        float d = length(lp - sp);
        float size = 0.014 * persp;
        vec3 bc = pal(fi * 0.07 + t * 0.15, 0.30);
        col += bc * (smoothstep(size * 1.8, 0.0, d) + exp(-d * 26.0) * 0.25);
    }
    return col;
}

// ---------------------------------------------------------------------------
// Flat / Gouraud / Phong (panneau)
// ---------------------------------------------------------------------------
vec3 shadeSphere(vec2 q, float rad, int mode, vec3 L, vec3 baseCol) {
    float d2 = dot(q, q);
    if (d2 > rad * rad) return vec3(0.0);
    float d = sqrt(d2);
    float z = sqrt(max(rad * rad - d2, 0.0));
    vec3 N = normalize(vec3(q.x, q.y, z));
    float ndl = max(dot(N, L), 0.0);
    vec3 col;
    if (mode == 0) {
        float lon = atan(N.x, N.z);
        float lat = asin(clamp(N.y, -1.0, 1.0));
        float nl = 8.0, na = 5.0;
        float il = floor((lon / TAU + 0.5) * nl);
        float ia = floor((lat / PI + 0.5) * na);
        float clon = ((il + 0.5) / nl - 0.5) * TAU;
        float clat = ((ia + 0.5) / na - 0.5) * PI;
        vec3 Nf = vec3(cos(clat) * sin(clon), sin(clat), cos(clat) * cos(clon));
        float l = max(dot(Nf, L), 0.0);
        col = baseCol * (0.10 + 0.95 * l);
        float el = abs(fract((lon / TAU + 0.5) * nl) - 0.5);
        float ea = abs(fract((lat / PI + 0.5) * na) - 0.5);
        float edge = smoothstep(0.43, 0.50, max(el, ea));
        col = mix(col, baseCol * 0.18 + vec3(0.02), edge * 0.65);
        col += vec3(1.0) * pow(max(dot(Nf, normalize(L + vec3(0.0, 0.0, 1.0))), 0.0), 16.0) * 0.20;
    } else if (mode == 1) {
        col = baseCol * (0.10 + 0.90 * ndl);
        col += vec3(0.10, 0.14, 0.25) * (0.5 + 0.5 * N.y);
        col *= 0.96 + 0.04 * sin(N.x * 20.0 + N.y * 16.0);
    } else {
        vec3 V = vec3(0.0, 0.0, 1.0);
        vec3 H = normalize(L + V);
        float spec = pow(max(dot(N, H), 0.0), 42.0);
        col = baseCol * (0.08 + 0.88 * ndl);
        col += vec3(1.0, 0.95, 0.86) * spec * 1.35;
        col += baseCol * pow(1.0 - max(N.z, 0.0), 2.5) * 0.55;
    }
    col *= 0.55 + 0.45 * smoothstep(rad, rad * 0.93, d);
    return col;
}

vec3 shadingPanel(vec2 uv, float t) {
    vec2 luv = luvOf(uv, R_SHADE);
    float pa = panelAspect(R_SHADE);
    vec2 lp = lposOf(luv, R_SHADE);
    vec3 col = vec3(0.008, 0.010, 0.030) + starfield(lp * 1.8, t, 0.07, 21.0, 1.0) * 0.5;
    col += vec3(0.04, 0.05, 0.14) * exp(-length(lp - vec2(0.0, -0.06)) * 2.6);

    vec3 L = normalize(vec3(0.45 * sin(t * 0.75), -0.55, 0.72));
    float rad = 0.165;
    float xs[3];
    xs[0] = -pa * 0.31;
    xs[1] = 0.0;
    xs[2] = pa * 0.31;
    vec3 baseCols[3];
    baseCols[0] = vec3(1.00, 0.55, 0.14);
    baseCols[1] = vec3(0.12, 0.72, 1.00);
    baseCols[2] = vec3(1.00, 0.28, 0.72);
    for (int i = 0; i < 3; i++) {
        vec2 q = vec2(lp.x - xs[i], lp.y + 0.055);
        if (dot(q, q) < rad * rad) {
            col = shadeSphere(q, rad, i, L, baseCols[i]);
        }
        vec2 sq = vec2(q.x, (q.y - rad * 1.08) * 5.0);
        col *= 1.0 - 0.32 * exp(-dot(sq, sq) * 220.0) * smoothstep(rad * 1.05, rad * 0.7, length(q));
        float d = length(q) - rad;
        col += baseCols[i] * exp(-abs(d) * 46.0) * 0.32 * (0.6 + 0.4 * sin(t * 3.0 + float(i)));
    }
    return col;
}

// ---------------------------------------------------------------------------
// Morphing SDF (panneau)
// ---------------------------------------------------------------------------
vec3 morphPanel(vec2 uv, float t) {
    vec2 lp = lposOf(luvOf(uv, R_MORPH), R_MORPH);
    vec3 col = vec3(0.008, 0.010, 0.035) + starfield(lp * 2.0, t, 0.08, 31.0, 1.0) * 0.45;
    vec2 mc = vec2(0.0, 0.02);
    vec2 q = rot(0.35 * sin(t * 0.6)) * (lp - mc);
    float ph = fract(t * 0.17);
    float a = smoothstep(0.0, 0.22, ph) * (1.0 - smoothstep(0.22, 0.42, ph));
    float b = smoothstep(0.52, 0.72, ph) * (1.0 - smoothstep(0.72, 0.94, ph));
    float sdCirc = length(q) - 0.205;
    float sdSq = sdRoundBox(q, vec2(0.180), 0.040);
    float ang = atan(q.y, q.x);
    float starR = 0.27 * (0.62 + 0.38 * cos(5.0 * ang + 0.3));
    float sdStar = length(q) - starR;
    float d = mix(sdCirc, sdSq, a);
    d = mix(d, sdStar, b);
    float fill = smoothstep(0.010, -0.010, d);
    float rim = exp(-abs(d) * 26.0);
    float halo = exp(-max(d, 0.0) * 6.0) * 0.28;
    vec3 mcol = pal(0.58 + 0.20 * sin(t * 0.55) + 0.16 * ph, 0.04);
    vec3 inner = mcol * (0.35 + 0.45 * (0.5 + 0.5 * plasma(q * 7.0 + vec2(t * 0.3), t))) + vec3(0.05);
    col = mix(col, inner, fill);
    col += mcol * (rim * 0.95 + halo) + vec3(1.0) * rim * 0.22;
    for (int i = 0; i < 8; i++) {
        float fi = float(i);
        float an = fi / 8.0 * TAU + t * 0.5;
        vec2 sp = mc + vec2(cos(an), sin(an)) * (0.31 + 0.03 * sin(t * 2.0 + fi));
        col += pal(fi * 0.12 + t * 0.1, 0.2) * exp(-length(lp - sp) * 62.0) * 0.85;
    }
    return col;
}

// ---------------------------------------------------------------------------
// Panneau Glenz : fond sombre + halo (le cube est dessiné par l'overlay CPU)
// ---------------------------------------------------------------------------
vec3 glenzBackdrop(vec2 uv, float t) {
    vec2 lp = lposOf(luvOf(uv, R_GLENZ), R_GLENZ);
    vec3 col = vec3(0.008, 0.010, 0.035) + starfield(lp * 2.2, t, 0.07, 41.0, 1.0) * 0.45;
    col += vec3(0.05, 0.12, 0.25) * 0.35 * exp(-length(lp) * 3.0);
    return col;
}

// ---------------------------------------------------------------------------
// Programme principal : composition de tous les panneaux sur un seul écran
// ---------------------------------------------------------------------------
void main() {
    vec2 uv = vUv;
    vec2 p = (uv - 0.5) * vec2(pc.aspect, 1.0);
    float t = pc.time;

    // Fond global : plasma + starfield
    vec3 bg = plasmaColor(plasma(p * 0.9, t * 0.65), t) * 0.34 + vec3(0.008, 0.008, 0.030);
    bg += starfield(p, t, 0.16, 7.0, 2.0);

    // Bande des scrollers assombrie pour la lisibilité
    float stripMask = smoothstep(R_STRIP.y - 0.008, R_STRIP.y + 0.004, uv.y)
                    * (1.0 - smoothstep(R_STRIP.w - 0.004, R_STRIP.w + 0.008, uv.y));
    bg *= 1.0 - 0.52 * stripMask;

    vec3 col = bg;

    // Bannière : copperbars + starfield (le logo ondulant est en overlay)
    float bannerMask = smoothstep(R_BANNER.y - 0.004, R_BANNER.y + 0.008, uv.y)
                     * (1.0 - smoothstep(R_BANNER.w - 0.008, R_BANNER.w + 0.004, uv.y));
    vec3 cop = copperBand(uv, t, 0.064, 0.112, 6, 0.0) + 0.35 * copperBand(uv, t, 0.072, 0.104, 4, 2.3);
    // assombrit le centre de la bannière pour détacher le logo ondulant
    float dk = exp(-pow((uv.x - 0.5) / 0.27, 2.0));
    cop *= 1.0 - 0.55 * dk;
    col = mix(col, col * 0.24 + cop, bannerMask);

    // Panneaux — tous visibles simultanément
    if (inRect(uv, R_TUNNEL)) {
        vec2 lp = lposOf(luvOf(uv, R_TUNNEL), R_TUNNEL);
        col = finishPanel(uv, R_TUNNEL, tunnelPanel(lp, t), vec3(0.25, 0.80, 1.0), t);
    }
    if (inRect(uv, R_ROTO)) {
        vec2 lp = lposOf(luvOf(uv, R_ROTO), R_ROTO);
        col = finishPanel(uv, R_ROTO, rotozoomWaterPanel(lp, t), vec3(1.0, 0.30, 0.72), t);
    }
    if (inRect(uv, R_STAR)) {
        col = finishPanel(uv, R_STAR, starWarsBackdrop(uv, t), vec3(1.0, 0.78, 0.25), t);
    }
    if (inRect(uv, R_BOBS)) {
        col = finishPanel(uv, R_BOBS, bobsPanel(uv, t), vec3(1.0, 0.80, 0.22), t);
    }
    if (inRect(uv, R_VBALL)) {
        col = finishPanel(uv, R_VBALL, vballsPanel(uv, t), vec3(0.25, 0.82, 1.0), t);
    }
    if (inRect(uv, R_GLENZ)) {
        col = finishPanel(uv, R_GLENZ, glenzBackdrop(uv, t), vec3(0.42, 1.0, 0.62), t);
    }
    if (inRect(uv, R_SHADE)) {
        col = finishPanel(uv, R_SHADE, shadingPanel(uv, t), vec3(0.60, 0.72, 1.0), t);
    }
    if (inRect(uv, R_MORPH)) {
        col = finishPanel(uv, R_MORPH, morphPanel(uv, t), vec3(1.0, 0.82, 0.22), t);
    }

    // Vignette, balayages CRT, tramage rétro, fondu global
    float vig = 1.0 - 0.22 * smoothstep(0.45, 1.10, length(p * vec2(0.75, 0.92)));
    col *= vig;
    col *= 0.972 + 0.028 * sin(uv.y * 360.0 * PI);
    float bayer = bayer4(gl_FragCoord.xy);
    col = floor(col * 56.0 + bayer) / 56.0;
    col *= clamp(pc.fade, 0.0, 1.0);
    col = max(col, vec3(0.0));
    outColor = vec4(col, 1.0);
}
