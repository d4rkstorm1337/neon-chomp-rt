#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_EXT_ray_tracing_position_fetch : require
#extension GL_GOOGLE_include_directive : require
#include "rt_common.glsl"

layout(location = 0) rayPayloadInEXT Payload payload;

void main() {
    vec3 rd = gl_WorldRayDirectionEXT;
    float t = gl_HitTEXT;
    vec3 P = gl_WorldRayOriginEXT + rd * t;
    vec3 Po = (gl_WorldToObjectEXT * vec4(P, 1.0)).xyz;
    int cust = gl_InstanceCustomIndexEXT;
    int geom = gl_GeometryIndexEXT;
    float time = U.cam_pos.w;

    // Normale géométrique (repère objet -> monde)
    vec3 a = gl_HitTriangleVertexPositionsEXT[0];
    vec3 b = gl_HitTriangleVertexPositionsEXT[1];
    vec3 c = gl_HitTriangleVertexPositionsEXT[2];
    vec3 ngObj = normalize(cross(b - a, c - a));
    vec3 ng = normalize(mat3(gl_ObjectToWorldEXT) * ngObj);
    if (dot(ng, rd) > 0.0) ng = -ng; // surfaces visibles des deux côtés

    vec3 N = ng;
    vec3 albedo = vec3(0.5);
    vec3 emission = vec3(0.0);
    vec3 f0 = vec3(0.04);
    float roughness = 0.5;
    float metallic = 0.0;
    int material = 0;
    mat3 o2w = mat3(gl_ObjectToWorldEXT);

    if (cust == 0) {
        // ----- Décor statique -----
        if (geom < 16) {
            wallTopMaterial(geom, P, albedo, emission, roughness, metallic);
            f0 = vec3(0.10, 0.13, 0.24);
            material = 1;
        } else if (geom == 16) {
            wallSideMaterial(P, albedo, emission, roughness, metallic);
            f0 = vec3(0.075, 0.095, 0.175);
            material = 1;
        } else if (geom < 19) {
            towerMaterial(P, geom == 17 ? 2 : 3, albedo, emission, roughness, metallic);
            material = 2;
        } else {
            // anneau néon central (tore)
            float ang = atan(P.z, P.x);
            vec3 col = mix(C_CYAN, C_MAGENTA, 0.5 + 0.5 * sin(ang * 3.0 + time * 0.35));
            col = mix(col, vec3(1.0, 0.85, 0.55), pow(0.5 + 0.5 * sin(ang * 9.0 - time * 1.2), 8.0) * 0.6);
            albedo = vec3(0.04);
            emission = col * (3.2 + 0.8 * sin(ang * 6.0 - time * 2.0));
            roughness = 0.2;
            metallic = 0.1;
            material = 3;
        }
    } else if (cust == 1) {
        // ----- Pac-Man -----
        if (geom == 0) {
            N = normalize(o2w * normalize(Po));
            albedo = vec3(1.0, 0.68, 0.035);
            float pulse = 0.90 + 0.10 * sin(time * 4.0);
            emission = vec3(1.0, 0.56, 0.02) * 0.58 * pulse;
            roughness = 0.18;
            metallic = 0.0;
            f0 = vec3(0.06);
            material = 10;
        } else {
            N = ng;
            albedo = vec3(0.014, 0.006, 0.022);
            float powered = step(0.01, U.game.x);
            emission = mix(vec3(0.0), vec3(0.85, 0.16, 0.55), powered * 0.22);
            roughness = 0.42;
            metallic = 0.0;
            material = 11;
        }
    } else if (cust >= 2 && cust <= 5) {
        // ----- Fantômes -----
        int gi = cust - 2;
        vec3 gcol = U.ghost_col[gi].rgb;
        int state = int(U.ghost_col[gi].w + 0.5);
        if (geom == 0) {
            // dôme analytique + jupe cylindrique
            vec3 nObj = (Po.y > 0.0) ? normalize(Po) : normalize(vec3(Po.x, 0.0, Po.z));
            N = normalize(o2w * nObj);
            if (state == 3) {
                // yeux seulement : corps en verre noir
                albedo = vec3(0.018, 0.024, 0.060);
                emission = gcol * 0.055;
                roughness = 0.06;
                metallic = 0.92;
                f0 = vec3(0.12, 0.15, 0.28);
                material = 20;
            } else if (state == 1 || state == 2) {
                float fl = (state == 2) ? step(0.5, fract(time * 5.0)) : 0.0;
                vec3 fr = mix(C_BLUE_FRIGHT, vec3(0.92, 0.95, 1.0), fl);
                albedo = fr * 0.85;
                emission = fr * (0.38 + 0.40 * fl);
                roughness = 0.24;
                metallic = 0.12;
                f0 = vec3(0.06);
                material = 21;
            } else {
                albedo = gcol * 0.85;
                emission = gcol * (0.14 + 0.03 * sin(time * 3.0 + float(gi) * 1.7));
                roughness = 0.20;
                metallic = 0.18;
                f0 = vec3(0.08);
                material = 22;
            }
        } else {
            float side = (Po.z >= 0.0) ? 1.0 : -1.0;
            if (geom == 1) {
                vec3 center = vec3(0.77, 0.23, 0.34 * side);
                N = normalize(o2w * normalize(Po - center));
                albedo = vec3(0.92, 0.95, 1.0);
                emission = vec3(0.42, 0.48, 0.66) * (state == 3 ? 1.3 : 0.28);
                roughness = 0.22;
                metallic = 0.0;
                material = 23;
            } else {
                vec3 center = vec3(0.935, 0.21, 0.335 * side);
                N = normalize(o2w * normalize(Po - center));
                albedo = vec3(0.03, 0.10, 0.60);
                emission = vec3(0.06, 0.28, 1.0) * ((state == 3 || state == 0) ? 0.95 : 0.40);
                roughness = 0.2;
                metallic = 0.0;
                material = 24;
            }
        }
    } else if (cust == 6) {
        // Super-gomme : pulsation magenta / orange
        N = normalize(o2w * normalize(Po));
        float p = 0.5 + 0.5 * sin(time * 6.0);
        vec3 col = mix(C_MAGENTA, vec3(1.0, 0.55, 0.12), 0.35 + 0.25 * sin(time * 2.1));
        albedo = col;
        emission = col * (2.0 + 1.2 * p);
        roughness = 0.14;
        metallic = 0.0;
        material = 30;
    } else if (cust == 7) {
        // Gomme : petit grain doré
        N = normalize(o2w * normalize(Po));
        float tw = 0.86 + 0.14 * sin(time * 4.0 + float(gl_InstanceID) * 1.37);
        albedo = vec3(1.0, 0.86, 0.60);
        emission = vec3(1.0, 0.70, 0.34) * 1.85 * tw;
        roughness = 0.12;
        metallic = 0.0;
        material = 31;
    } else if (cust == 8) {
        // Fruit bonus (géométrie 0 = chair, 1 = tige, 2 = feuille, 3 = graines)
        N = ng;
        int fruit = int(U.game.z + 0.5);
        vec3 flesh = vec3(1.0, 0.10, 0.10);
        if (fruit == 2) flesh = vec3(1.0, 0.16, 0.22);
        else if (fruit == 3) flesh = vec3(1.0, 0.46, 0.04);
        else if (fruit == 4) flesh = vec3(0.45, 0.16, 0.95);
        if (geom == 0) {
            albedo = flesh * 0.88;
            float spin = 0.82 + 0.18 * sin(time * 5.0);
            emission = flesh * 0.30 * spin;
            roughness = 0.11;
            metallic = 0.04;
            f0 = vec3(0.07);
            material = 40;
        } else if (geom == 1) {
            albedo = vec3(0.14, 0.42, 0.10);
            emission = vec3(0.035, 0.22, 0.035) * 0.45;
            roughness = 0.42;
            metallic = 0.0;
            material = 41;
        } else if (geom == 2) {
            albedo = vec3(0.20, 0.62, 0.15);
            emission = vec3(0.06, 0.36, 0.06) * 0.5;
            roughness = 0.34;
            metallic = 0.0;
            material = 42;
        } else {
            albedo = vec3(1.0, 0.82, 0.35);
            emission = vec3(1.0, 0.62, 0.18) * 0.5;
            roughness = 0.3;
            metallic = 0.0;
            material = 43;
        }
    }

    payload.worldPos = P;
    payload.localPos = Po;
    payload.normal = N;
    payload.albedo = albedo;
    payload.emission = emission;
    payload.f0 = f0;
    payload.roughness = roughness;
    payload.metallic = metallic;
    payload.t = t;
    payload.material = material;
    // payload.shadow est volontairement conservé (non utilisé pour ces rayons)
}
