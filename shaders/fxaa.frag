#version 460
// FXAA 3.11 (version console simplifiée, qualité raisonnable) sur l'image LDR.
layout(location = 0) in vec2 vUv;
layout(location = 0) out vec4 outColor;
layout(set = 0, binding = 0) uniform sampler2D ldrTex;
layout(push_constant) uniform PC {
    vec2 invRes;
    float enabled;
    float pad;
} pc;

float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

void main() {
    if (pc.enabled < 0.5) {
        outColor = vec4(texture(ldrTex, vUv).rgb, 1.0);
        return;
    }
    vec3 rgbM = texture(ldrTex, vUv).rgb;
    float lumaM = luma(rgbM);
    float lumaNW = luma(texture(ldrTex, vUv + vec2(-1.0, -1.0) * pc.invRes).rgb);
    float lumaNE = luma(texture(ldrTex, vUv + vec2( 1.0, -1.0) * pc.invRes).rgb);
    float lumaSW = luma(texture(ldrTex, vUv + vec2(-1.0,  1.0) * pc.invRes).rgb);
    float lumaSE = luma(texture(ldrTex, vUv + vec2( 1.0,  1.0) * pc.invRes).rgb);

    float lumaMin = min(lumaM, min(min(lumaNW, lumaNE), min(lumaSW, lumaSE)));
    float lumaMax = max(lumaM, max(max(lumaNW, lumaNE), max(lumaSW, lumaSE)));
    if (lumaMax - lumaMin < max(0.035, lumaMax * 0.12)) {
        outColor = vec4(rgbM, 1.0);
        return;
    }

    vec2 dir;
    dir.x = -((lumaNW + lumaNE) - (lumaSW + lumaSE));
    dir.y =  ((lumaNW + lumaSW) - (lumaNE + lumaSE));
    float dirReduce = max((lumaNW + lumaNE + lumaSW + lumaSE) * (0.125 * 0.25), 1.0 / 128.0);
    float rcpDirMin = 1.0 / (min(abs(dir.x), abs(dir.y)) + dirReduce);
    dir = clamp(dir * rcpDirMin, vec2(-8.0), vec2(8.0)) * pc.invRes;

    vec3 rgbA = 0.5 * (
        texture(ldrTex, vUv + dir * (1.0 / 3.0 - 0.5)).rgb +
        texture(ldrTex, vUv + dir * (2.0 / 3.0 - 0.5)).rgb);
    vec3 rgbB = rgbA * 0.5 + 0.25 * (
        texture(ldrTex, vUv + dir * -0.5).rgb +
        texture(ldrTex, vUv + dir * 0.5).rgb);
    float lumaB = luma(rgbB);
    outColor = vec4((lumaB < lumaMin || lumaB > lumaMax) ? rgbA : rgbB, 1.0);
}
