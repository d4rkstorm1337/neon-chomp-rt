#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require
#include "rt_common.glsl"

layout(location = 0) rayPayloadInEXT Payload payload;

void main() {
    payload.worldPos = vec3(0.0);
    payload.localPos = vec3(0.0);
    payload.normal = vec3(0.0);
    payload.albedo = vec3(0.0);
    payload.emission = vec3(0.0);
    payload.f0 = vec3(0.0);
    payload.roughness = 0.0;
    payload.metallic = 0.0;
    payload.t = -1.0;
    payload.pad0 = 0.0;
    payload.material = 0;
    payload.shadow = 0;
    // La couleur du ciel est évaluée directement dans le raygen ; ce miss
    // sert surtout de garde-fou si un shader secondaire consultait le payload.
}
