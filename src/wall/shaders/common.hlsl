// Shared by every scene except Horizon. A scene supplies `float3 scene(float2 px)`: the colour at screen pixel px.
cbuffer C : register(b0) {
    float t; float2 res; float pad0; // seconds; the drawing's size in pixels
    float2 isz; float2 pad1;         // a picture scene: the picture's size, and screen pixel -> picture pixel
    float4 map;
};
Texture2D M0 : register(t0); // what each of these holds is up to the scene (scenes.rs draws them)
Texture2D M1 : register(t1);
Texture2D SOFT : register(t5); // the scene's own `soft` pass, if it has one: light drawn small and smooth
SamplerState S : register(s0); // smooth, repeating
static const float TAU = 6.2831853;

float4 vs(uint id : SV_VertexID) : SV_Position {
    float2 p = float2((id << 1) & 2, id & 2);
    return float4(p * float2(2, -2) + float2(-1, 1), 0, 1);
}

float hash(float2 p) { float3 q = frac(p.xyx * 0.1031); q += dot(q, q.yzx + 33.33); return frac((q.x + q.y) * q.z); }
float2 hash2(float2 p) { float3 q = frac(p.xyx * float3(0.1031, 0.1030, 0.0973)); q += dot(q, q.yzx + 33.33); return frac((q.xx + q.yz) * q.zy); }
float noise(float2 p) {
    float2 i = floor(p), f = p - i;
    f = f * f * f * (f * (f * 6 - 15) + 10);
    return lerp(lerp(hash(i), hash(i + float2(1, 0)), f.x), lerp(hash(i + float2(0, 1)), hash(i + 1), f.x), f.y);
}
float fbm(float2 p, int n) { float a = 0.5, s = 0, w = 0; for (int i = 0; i < n; i++) { s += a * noise(p); w += a; p = mul(float2x2(1.6, 1.2, -1.2, 1.6), p) + 17.3; a *= 0.5; } return s / w; }
float3 film(float3 x) { x = max(0, x); return saturate(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)); }
float3 srgb(float3 c) { return c <= 0.0031308 ? 12.92 * c : 1.055 * pow(max(c, 1e-6), 1 / 2.4) - 0.055; }

float3 scene(float2 px);
float4 ps(float4 pos : SV_Position) : SV_Target {
    return float4(saturate(scene(pos.xy)) + (hash(pos.xy) - 0.5) / 255.0, 1); // the dither hides banding
}
