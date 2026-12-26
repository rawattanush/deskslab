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

// The clock starts again after LOOP seconds (gpu.rs), before it gets too coarse for a 32-bit number. Whatever moves has to
// be back where it began by then, or the picture jumps. So the time goes through these, never straight into sin or noise.
static const float LOOP = 7200;
// the nearest speed (radians a second) that makes whole swings, and the nearest length (seconds) that fits a whole number of times
float swing(float w, float end) { return round(w * end / TAU) * TAU / end; }
float swing(float w) { return swing(w, LOOP); }
float period(float s, float end) { return end / round(end / s); }
float period(float s) { return period(s, LOOP); }
// whole numbers, counted round: 0 .. n - 1
float2 wrapped(float2 i, float2 n) { return i - n * floor((i + 0.5) / n); }
// noise(p + v * now): it repeats after exactly as many cells as go by until `now` reaches `end`
float drift(float2 p, float2 v, float now, float end) {
    float2 n = round(v * end), many = max(abs(n), 1); p += n * (now / end);
    float2 i = floor(p), f = p - i, k = i + 1, a = wrapped(i, many), b = a + 1;
    f = f * f * f * (f * (f * 6 - 15) + 10);
    i = n == 0 ? i : a; k = n == 0 ? k : b * (b < many); // which way it stands still, there is nothing to count round
    // hash() of the four corners, all at once
    float4 x = frac(float2(i.x, k.x) * 0.1031).xyxy, y = frac(float2(i.y, k.y) * 0.1031).xxyy, s = x * (x + 2 * y + 66.66) + y * 33.33, h = frac((x + y + 2 * s) * (x + s));
    float2 g = lerp(h.xz, h.yw, f.x); return lerp(g.x, g.y, f.y);
}
float drift(float2 p, float2 v) { return drift(p, v, t, LOOP); }
// fbm(p + v * t); every layer comes round by itself
float fbm(float2 p, float2 v, int n) { float2x2 m = float2x2(1.6, 1.2, -1.2, 1.6); float a = 0.5, s = 0, w = 0; for (int i = 0; i < n; i++) { s += a * drift(p, v); w += a; p = mul(m, p) + 17.3; v = mul(m, v); a *= 0.5; } return s / w; }

float3 film(float3 x) { x = max(0, x); return saturate(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)); }
float3 srgb(float3 c) { return c <= 0.0031308 ? 12.92 * c : 1.055 * pow(max(c, 1e-6), 1 / 2.4) - 0.055; }

float3 scene(float2 px);
float4 ps(float4 pos : SV_Position) : SV_Target {
    return float4(saturate(scene(pos.xy)) + (hash(pos.xy) - 0.5) / 255.0, 1); // the dither hides banding
}
