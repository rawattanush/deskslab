// COUNTRYSIDE. One wind for everything: gusts travel across the rice and bend it, the trees answer a little later, the leaves over the
// road sway and so do their shadows. Clouds drift behind the hills, their shadows cross the fields, the canal runs towards you.
// Houses, walls, road, pole and mountains stand still.
// M1 what the wind moves (a: where), M2 the sky by itself, M3 what stays (a: 0 where the sky shows), M4 how far and when each plant leans

static const float2 VP = float2(296, 571);                                                      // where the canal comes from
float lum(float3 c) { return dot(c, float3(0.30, 0.59, 0.11)); }
float4 plant(float2 p) { return M4.SampleLevel(S, float2(p.x / 1920, min(p.y / 2400, 0.49958)), 0); }
float4 place(float2 p) { return M4.SampleLevel(S, float2(p.x / 1920, max(p.y / 2400, 0.00042) + 0.5), 0); }
float2 ground(float2 p) { float z = max(p.y - 600, 40); return float2(3 * (p.x - 1140) / z, 900 / z); }   // where on the plain this is
float3 sky(float2 p) {                                                                          // out for minutes, and slowly back; the higher clouds a little faster
    const float2 z = float2(2400, 640); p += float2(60 + (180 + 236 * osc(4, -0.866)) * (1.12 - p.y / 3400), 0);
    float2 c = floor(p - 0.5) + 0.5, f = p - c, w0 = f * (-0.5 + f * (1 - 0.5 * f)), w1 = 1 + f * f * (-2.5 + 1.5 * f), w2 = f * (0.5 + f * (2 - 1.5 * f)), w3 = f * f * (-0.5 + 0.5 * f), w = w1 + w2;
    float2 m = (c + w2 / w) / z, a = (c - 1) / z, b = (c + 2) / z; float4 s = float4(M2.SampleLevel(S, m, 0).rgb, 1) * w.x * w.y;
    s += float4(M2.SampleLevel(S, float2(m.x, a.y), 0).rgb, 1) * w.x * w0.y + float4(M2.SampleLevel(S, float2(m.x, b.y), 0).rgb, 1) * w.x * w3.y;
    s += float4(M2.SampleLevel(S, float2(a.x, m.y), 0).rgb, 1) * w0.x * w.y + float4(M2.SampleLevel(S, float2(b.x, m.y), 0).rgb, 1) * w3.x * w.y; return saturate(s.rgb / s.a);
}
float3 canal(float2 p) {                                                                        // two copies carried downstream, each fading before it has gone far
    float2 q = p - VP; float2 g = float2(q.x / q.y, log(q.y)); float n1 = lnoise(float2(g.x * 24, g.y * 26 - t * ST * 44)), n2 = lnoise(float2(g.x * 19 + 9, g.y * 33 - t * ST * 51 + 5));
    float a = frac(t * 930 / 3600 + n1 * 0.10 + g.x * 0.7), b = frac(a + 0.5), go = 0.118 * smoothstep(806, 850, p.y);
    float2 wob = float2(n1 - 0.5, (n2 - 0.5) * 0.5) * q.y / 600 * 7;
    float3 A = sharp(M3, VP + q * exp((0.5 - a) * go) + wob).rgb, B = sharp(M3, VP + q * exp((0.5 - b) * go) + wob).rgb; float w = 1 - abs(2 * a - 1);
    float3 c = lerp(B, A, smoothstep(0, 1, (w - 0.5) * 1.6 + 0.5 + (lum(A) - lum(B)) * 0.5));
    float l = pow(saturate(1 - 3.2 * abs(n1 - n2)), 3) * smoothstep(0.35, 0.6, n1); return c * (0.94 + 0.12 * n2) + float3(0.62, 0.82, 0.95) * l * 0.09 * smoothstep(800, 860, p.y);
}
float3 at(float2 p) {
    if (p.y < 128 && p.x > 408) return sky(p);                                                  // nothing but sky up here
    float4 k = plant(p), h = place(p); float2 G = ground(p);
    float gt = smoothstep(0.22, 0.78, lnoise(float2((p.x * 0.9 + p.y * 0.3) / 520 - t * ST * 11, 3.3))), gr = 0;     // the gust among the trees, and on the rice
    [branch] if (h.a > 0.004) gr = smoothstep(0.26, 0.80, lnoise(float2(G.x * 0.5 + G.y * 0.5 - t * ST * 17, G.y * 0.7 + 7)));
    float st = 0.10 + 0.62 * gt + (0.16 + 0.26 * gt) * osc(700, k.b * 5 - p.x / 300) + 0.11 * osc(1630, k.b * 11 + p.y / 90);
    float sr = 0.06 + 0.92 * gr + (0.08 + 0.20 * gr) * osc(1250, k.b * 3.2 - p.x / 130) + 0.05 * osc(2070, k.b * 7);
    float s = lerp(st, sr, k.a); float2 d = (k.rg * 255 - 128) / 127 * 14 * s; float4 f = sharp(M1, p - d);
    float3 c = f.rgb; float light = lerp(0.055 * (st - 0.45), 0.21 * (gr - 0.30) * h.g, step(0.004, h.a)); c *= 1 + light;                  // leaning leaves show their bright side
    [branch] if (k.a > 0.5) { float bl = saturate((c.b - max(c.r, c.g)) * 6); if (bl > 0) c += bl * 0.13 * (lnoise(float2(p.x / 15 + t * ST * 20, p.y / 7 - t * ST * 31)) - 0.4); }     // the sky in the water between the rice
    if (f.a < 0.996) {
        float4 b = M3.SampleLevel(S, p / isz, 0); float3 u = b.rgb;
        [branch] if (h.b > 0.004) { float r = h.b * 8; u = sharp(M3, p - r * float2(0.55 * osc(612, p.y / 170) + 0.30 * osc(1130, p.x / 130 + p.y / 60) + 0.5 * (gt - 0.5), 0.22 * osc(871, p.x / 150))).rgb; }
        [branch] if (h.r > 0.01) u = lerp(u, canal(p), h.r);
        if (b.a < 0.996) u = lerp(sky(p), u, b.a);
        c = lerp(u, c, saturate(f.a));
    }
    float sh = h.a > 0.004 ? smoothstep(0.50, 0.76, lnoise(float2(G.x * 0.16 + G.y * 0.25 - t * ST * 2, G.y * 0.32 + 20))) * h.a : 0; return c * lerp(1, float3(0.70, 0.77, 0.87), sh * 0.85);       // the shadow of a cloud
}
