// NEON CHOMP RT — types et utilitaires partagés par les shaders de ray tracing.
#ifndef RT_COMMON_GLSL
#define RT_COMMON_GLSL

const float PI = 3.14159265359;

struct Payload {
    vec3 worldPos;
    vec3 localPos;
    vec3 normal;
    vec3 albedo;
    vec3 emission;
    vec3 f0;        // réflectance spéculaire de base (override matériau)
    float roughness;
    float metallic;
    float t;
    float pad0;
    int material;
    int shadow;
};

struct ShadowPayload {
    int occluded;
};

struct SurfaceUbo {
    vec4 cam_pos;       // xyz = position, w = temps (s)
    vec4 cam_right;     // xyz = axe droite, w = tan(fov/2)*aspect
    vec4 cam_up;        // xyz = axe haut, w = tan(fov/2)
    vec4 cam_fwd;       // xyz = axe avant, w = numéro de frame
    vec4 resolution;    // xy = résolution de rendu, zw = résolution de sortie
    vec4 params;        // x = nb shadows point, y = nb AO, z = réflexions, w = flag
    vec4 light_dir;     // xyz = direction vers la lumière clé, w = intensité
    vec4 light_col;     // rgb = couleur, w = flash effrayé
    vec4 point_pos[4];  // xyz = position, w = rayon
    vec4 point_col[4];  // rgb = couleur, w = intensité
    vec4 ghost_col[4];  // rgb = couleur, w = état (0 normal, 1 bleu, 2 flash, 3 mangé)
    vec4 game;          // x = power restant, y = niveau, z = fruit, w = combo
    vec4 misc;          // x = seed, y = flags, z/w = libre
};

layout(set = 0, binding = 1, std140) uniform SceneBlock {
    SurfaceUbo U;
};

const vec3 C_CYAN = vec3(0.05, 0.72, 1.00);
const vec3 C_MAGENTA = vec3(1.00, 0.12, 0.62);
const vec3 C_VIOLET = vec3(0.42, 0.22, 1.00);
const vec3 C_GOLD = vec3(1.00, 0.70, 0.28);
const vec3 C_BLUE_FRIGHT = vec3(0.06, 0.20, 1.00);

float hash12(vec2 p) {
    vec3 p3 = fract(vec3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

float hash13(vec3 p3) {
    p3 = fract(p3 * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

float sdRoundBox2(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float luma(vec3 c) {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

// Ciel synthwave : dégradé crépusculaire, soleil rayé, étoiles.
vec3 skyColor(vec3 d) {
    float h = clamp(d.y, -0.15, 1.0);
    float t = U.cam_pos.w;

    vec3 zenith = vec3(0.003, 0.004, 0.020);
    vec3 horizon = vec3(0.090, 0.018, 0.120);
    vec3 col = mix(horizon, zenith, smoothstep(0.0, 0.50, h));
    col += vec3(1.0, 0.22, 0.45) * 0.22 * exp(-max(h, 0.0) * 18.0);

    // Soleil synthwave rétro placé au nord (vers -Z)
    vec3 sunDir = normalize(vec3(0.20, 0.135, -0.97));
    float ang = acos(clamp(dot(d, sunDir), -1.0, 1.0));
    const float SUN_RADIUS = 0.31;
    if (ang < SUN_RADIUS) {
        float r = ang / SUN_RADIUS;
        vec3 sunTop = vec3(1.0, 0.86, 0.28);
        vec3 sunBottom = vec3(1.0, 0.16, 0.50);
        vec3 sun = mix(sunTop, sunBottom, smoothstep(0.0, 1.0, clamp((0.22 - d.y + 0.14) / 0.52, 0.0, 1.0)));
        // rayures horizontales dans la moitié basse
        float sy = (d.y - sunDir.y) / SUN_RADIUS;
        float stripe = step(0.0, sy);                         // 1 dans la moitié basse
        float period = 7.0;
        float cut = fract(sy * period - t * 0.12);
        float gap = smoothstep(0.0, 0.10, cut) * (1.0 - smoothstep(0.55, 0.70, cut));
        float stripes = mix(1.0, gap, stripe * smoothstep(0.0, 0.25, sy / 0.85));
        float edge = smoothstep(1.0, 0.92, r);
        col = mix(col, sun * 3.2, edge * stripes);
        col += vec3(1.0, 0.25, 0.45) * 0.35 * exp(-max(r - 0.9, 0.0) * 5.0);
    }

    // Étoiles (au-dessus de l'horizon)
    if (d.y > 0.08) {
        vec2 sp = vec2(atan(d.x, -d.z) * 95.0, d.y * 150.0);
        vec2 id = floor(sp);
        vec2 f = fract(sp) - 0.5;
        float rnd = hash12(id);
        if (rnd > 0.965) {
            vec2 off = (vec2(hash12(id + 3.1), hash12(id + 7.7)) - 0.5) * 0.6;
            float dist = length(f - off);
            float tw = 0.55 + 0.45 * sin(t * (1.0 + rnd * 3.0) + rnd * 40.0);
            col += vec3(0.70, 0.82, 1.0) * smoothstep(0.065, 0.0, dist) * tw * 0.6 * smoothstep(0.08, 0.3, d.y);
        }
    }
    // fine bande de brume magenta au ras de l'horizon
    col += vec3(0.50, 0.10, 0.45) * exp(-abs(h) * 32.0) * 0.10;
    return col;
}

// Dessus de mur : dalle de verre bleu nuit. Le masque (0..15) indique les
// voisins murs ; le liseré néon n'est dessiné que sur les bords exposés,
// ce qui donne de grandes masses de murs entourées d'un contour continu.
void wallTopMaterial(int mask, vec3 P, out vec3 albedo, out vec3 emission, out float roughness, out float metallic) {
    vec2 mc = vec2(P.x + 14.0, P.z + 15.5);
    vec2 cell = floor(mc);
    vec2 q = fract(mc);              // x vers la droite, y vers le bas (row)
    vec2 dq = q - 0.5;

    // Distance à la bordure exposée la plus proche.
    float dEdge = 1.0;
    if ((mask & 1) == 0) dEdge = min(dEdge, q.y);
    if ((mask & 2) == 0) dEdge = min(dEdge, 1.0 - q.x);
    if ((mask & 4) == 0) dEdge = min(dEdge, 1.0 - q.y);
    if ((mask & 8) == 0) dEdge = min(dEdge, q.x);

    // Liseré néon : fin trait blanc-cyan avec halo coloré.
    float line = exp(-pow((dEdge - 0.070) / 0.026, 2.0));
    float inner = exp(-pow((dEdge - 0.070) / 0.060, 2.0));
    float halo = exp(-max(dEdge - 0.070, 0.0) / 0.16) * 0.32;

    // Zone de la maison des fantômes : accent magenta ; ailleurs cyan.
    bool ghostZone = (cell.x > 7.5 && cell.x < 19.5 && cell.y > 9.5 && cell.y < 18.5);
    float accentMix = ghostZone ? 1.0 : 0.0;
    float cellRnd = hash12(cell + 5.7);
    if (cellRnd > 0.94 && !ghostZone) accentMix = 0.55;
    vec3 accent = mix(C_CYAN, C_MAGENTA, accentMix);
    vec3 accentAlt = mix(C_VIOLET, C_MAGENTA, accentMix);

    // Corps de la dalle : verre profond, plus sombre vers les bords exposés.
    float core = smoothstep(0.015, 0.20, dEdge);
    vec3 base = mix(vec3(0.018, 0.024, 0.062), vec3(0.065, 0.085, 0.220), core);
    base += 0.012 * hash12(cell + 1.3) * vec3(0.4, 0.3, 1.0);

    // Motif de circuit discret (anneau central + petites diodes)
    float ring = smoothstep(0.014, 0.0, abs(sdRoundBox2(dq, vec2(0.27), 0.10)));
    float ring2 = smoothstep(0.010, 0.0, abs(sdRoundBox2(dq, vec2(0.17), 0.06)));
    float dotc = smoothstep(0.028, 0.0, length(dq));
    float trail = step(0.62, hash12(cell + 2.3));

    albedo = base;
    emission = accent * (line * 2.65 + inner * 0.16 + halo * 0.24)
             + accentAlt * (ring * 0.10 + ring2 * 0.14 + dotc * 0.18)
             + accent * step(1.0, trail) * 0.0;
    roughness = 0.15;
    metallic = 0.58;
}

// Côtés exposés des murs : verre sombre + lignes néon horizontales.
void wallSideMaterial(vec3 P, out vec3 albedo, out vec3 emission, out float roughness, out float metallic) {
    float v = clamp(P.y, 0.0, 1.0);
    float topLine = exp(-pow((v - 0.925) / 0.036, 2.0));
    float midLine = exp(-pow((v - 0.11) / 0.024, 2.0));
    float hatch = smoothstep(0.86, 1.0, sin((v * 22.0 + P.x * 1.1 + P.z * 0.9) * 3.0)) * 0.16;
    bool ghostZone = (P.z > -5.6 && P.z < 3.6 && P.x > -6.4 && P.x < 6.4);
    vec3 accent = ghostZone ? C_MAGENTA : C_CYAN;
    vec3 base = mix(vec3(0.012, 0.016, 0.044), vec3(0.036, 0.040, 0.110), smoothstep(0.0, 0.85, v));
    albedo = base;
    emission = accent * (topLine * 1.50 + midLine * 0.34 + hatch * 0.10);
    roughness = 0.14;
    metallic = 0.66;
}

// Tour de décor : verre noir et fenêtres néon.
void towerMaterial(vec3 P, int geom, out vec3 albedo, out vec3 emission, out float roughness, out float metallic) {
    vec3 accent = (geom == 2) ? C_CYAN : C_MAGENTA;
    float u = abs(P.x) * 0.35 + abs(P.z) * 0.55;
    float bands = fract(P.y * 0.62 + 0.2);
    float cols = fract(u * 2.2);
    float win = smoothstep(0.10, 0.18, cols) * (1.0 - smoothstep(0.55, 0.63, cols))
              * smoothstep(0.18, 0.26, bands) * (1.0 - smoothstep(0.68, 0.76, bands));
    float rnd = hash12(floor(vec2(u * 2.2, P.y * 0.62 + 0.2)) + vec2(P.x * 0.13, P.z * 0.17));
    win *= step(0.25, rnd) * (0.35 + 0.65 * rnd);
    float edgeStripe = smoothstep(0.46, 0.5, abs(fract(u * 0.25) - 0.5));
    albedo = vec3(0.018, 0.022, 0.055);
    emission = accent * win * 1.15 + accent * edgeStripe * 0.45 * smoothstep(0.0, 0.2, P.y);
    roughness = 0.10;
    metallic = 0.88;
}

#endif
