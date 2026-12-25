#version 460
// Interface 2D : texte (atlas de police) et formes SDF anti-aliasées.
layout(location = 0) in vec2 inPos;
layout(location = 1) in vec2 inUv;
layout(location = 2) in vec4 inColor;
layout(location = 3) in vec4 inParams; // x = mode, y = demi-largeur, z = demi-hauteur, w = rayon
layout(location = 4) in vec4 inExtra;  // x = épaisseur contour / lueur, y = ouverture (pac), z/w = réservé

layout(location = 0) out vec2 vUv;
layout(location = 1) out vec4 vColor;
layout(location = 2) flat out vec4 vParams;
layout(location = 3) flat out vec4 vExtra;

layout(push_constant) uniform PC {
    vec2 screenSize;
    float uiScale;
    float time;
} pc;

void main() {
    // Coordonnées écran (origine en haut à gauche) → NDC Vulkan (Y vers le bas).
    vec2 ndc = vec2(inPos.x / pc.screenSize.x * 2.0 - 1.0, inPos.y / pc.screenSize.y * 2.0 - 1.0);
    gl_Position = vec4(ndc, 0.0, 1.0);
    vUv = inUv;
    vColor = inColor;
    vParams = inParams;
    vExtra = inExtra;
}
