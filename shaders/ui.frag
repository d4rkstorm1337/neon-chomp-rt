#version 460
layout(location = 0) in vec2 vUv;
layout(location = 1) in vec4 vColor;
layout(location = 2) flat in vec4 vParams;
layout(location = 3) flat in vec4 vExtra;

layout(location = 0) out vec4 outColor;
layout(set = 0, binding = 0) uniform sampler2D atlasTex;

layout(push_constant) uniform PC {
    vec2 screenSize;
    float uiScale;
    float time;
} pc;

float sdRoundBox(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

void main() {
    int mode = int(vParams.x + 0.5);
    float alpha = 0.0;

    if (mode == 0) {
        // Texte / glyphe
        alpha = texture(atlasTex, vUv).r * vColor.a;
    } else if (mode == 1 || mode == 2) {
        // Rectangle arrondi (contour ou remplissage) ; mode 2 = halo doux
        vec2 halfSize = vParams.yz;
        float radius = min(vParams.w, min(halfSize.x, halfSize.y));
        vec2 local = vUv * halfSize;
        float d = sdRoundBox(local, halfSize - vec2(0.5), max(radius - 0.5, 0.0));
        if (mode == 2) {
            float glow = max(vExtra.y, 0.5);
            vec2 coreHalf = max(halfSize - vec2(vExtra.z), vec2(0.5));
            float coreRadius = min(vParams.w, min(coreHalf.x, coreHalf.y));
            float dg = sdRoundBox(local, coreHalf, coreRadius);
            alpha = exp(-max(dg, 0.0) / glow) * vColor.a;
        } else {
            float border = vExtra.x;
            float aa = 1.15;
            float cov;
            if (border > 0.01) {
                float db = abs(d + border * 0.5) - border * 0.5;
                cov = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, db);
            } else {
                cov = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d);
            }
            alpha = cov * vColor.a;
        }
    } else if (mode == 3) {
        // Icône Pac-Man : disque avec coin de bouche orienté vers +X
        vec2 halfSize = vParams.yz;
        vec2 local = vUv * min(halfSize.x, halfSize.y);
        float d = length(local) - min(halfSize.x, halfSize.y) + 1.0;
        float ang = abs(atan(local.y, local.x));
        float open = vExtra.y;
        float wedge = smoothstep(open - 0.05, open + 0.05, ang);
        float cov = (1.0 - smoothstep(-0.9, 0.9, d)) * wedge;
        alpha = cov * vColor.a;
    } else if (mode == 5) {
        // Triangle / polygone plein avec couleur par sommet (Glenz, facettes, etc.)
        alpha = vColor.a;
    } else if (mode == 4) {
        // Rectangle arrondi à dégradé horizontal (couleur A = vColor, couleur B = vExtra.zw non utilisé ici)
        float aa = 1.15;
        vec2 halfSize = vParams.yz;
        float radius = min(vParams.w, min(halfSize.x, halfSize.y));
        vec2 local = vUv * halfSize;
        float d = sdRoundBox(local, halfSize, radius);
        alpha = (1.0 - smoothstep(-aa * 0.5, aa * 0.5, d)) * vColor.a;
    }

    alpha = clamp(alpha, 0.0, 1.0);
    outColor = vec4(vColor.rgb, alpha);
}
