// JUNGLE: a slow breeze crosses the canopy. Each leaf turns about its own stem, the gust reaching the tip a moment after the root;
// behind them the clouds drift. The trunks stand still.

float gust(float2 p, float g) { // how hard the wind blows here: long lulls, soft swells, travelling from the left
    float s = dot(p, float2(0.8, 0.6)); return 0.34 + 0.66 * smoothstep(0.22, 0.78, lnoise(float2(t * ST * 8 - s / 1500, g * 5 + 2.5)));
}
float sway(float2 p, float g, float n, float n2, float ph) {
    float lag = dot(p, float2(0.8, 0.6)) / 900; float w = gust(p, g);
    return w * (0.30 + 0.62 * osc(n, ph - lag * 1.7) + 0.24 * osc(n2, ph * 2.3 - lag * 3.1)) - 0.15;
}
float3 sky(float2 p) { // the clouds drift about 1.4 px a second one way, come to rest over minutes, and drift back
    const float2 z = float2(2384, 1200); p += float2(232 + 130 * osc(6, 0), 5 * osc(8, 1) - 4.2);
    float2 c = floor(p - 0.5) + 0.5, f = p - c, w0 = f * (-0.5 + f * (1 - 0.5 * f)), w1 = 1 + f * f * (-2.5 + 1.5 * f), w2 = f * (0.5 + f * (2 - 1.5 * f)), w3 = f * f * (-0.5 + 0.5 * f), w = w1 + w2;
    float2 m = (c + w2 / w) / z, a = (c - 1) / z, b = (c + 2) / z; float4 s = float4(M2.SampleLevel(S, m, 0).rgb, 1) * w.x * w.y;
    s += float4(M2.SampleLevel(S, float2(m.x, a.y), 0).rgb, 1) * w.x * w0.y + float4(M2.SampleLevel(S, float2(m.x, b.y), 0).rgb, 1) * w.x * w3.y;
    s += float4(M2.SampleLevel(S, float2(a.x, m.y), 0).rgb, 1) * w0.x * w.y + float4(M2.SampleLevel(S, float2(b.x, m.y), 0).rgb, 1) * w3.x * w.y; return saturate(s.rgb / s.a);
}
float3 at(float2 p) {
    float4 u = (m3(p) * 255 - 128) / 127 * 14, v = (m4(p) * 255 - 128) / 127 * 14;
    float s0 = sway(p, 0, 612, 1043, 0.4), s1 = sway(p, 1, 497, 871, 2.2), s2 = sway(p, 2, 741, 1301, 4.1), s3 = sway(p, 3, 823, 1409, 5.3);
    float2 d = u.xy * s0 + u.zw * s1 + v.xy * s2 + v.zw * s3; float lift = saturate(length(u) / 9 + length(v) / 9);
    float2 q = p / 62; d += lift * gust(p, 0) * float2(osc(1733, q.x + q.y * 0.6), osc(1987, q.y - q.x * 0.5 + 2)) * 0.55;                      // the edges of the leaves tremble a little
    float4 f = sharp(M1, p - d); float al = saturate(f.a);
    float turn = dot(float4(s0, s1, s2, s3), float4(length(u.xy), length(u.zw), length(v.xy), length(v.zw))) / 10;
    float3 c = f.rgb; float green = saturate((c.g - max(c.r, c.b)) * 6); c *= 1 + green * 0.075 * turn;                                      // a turned leaf lets more light through
    return al > 0.996 ? c : lerp(sky(p), c, al);
}
