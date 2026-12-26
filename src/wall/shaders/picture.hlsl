// Someone's own picture. Everything stays exactly as it is, pixel for pixel; only small lights in dark places breathe
// a little (M1: r how much, g when, b how fast; found by picture.rs).
float3 plain(float2 q) {                                       // q: picture pixels
    if (abs(map.x - 1) < 0.001 && abs(map.y - 1) < 0.001) return M0.Load(int3(q, 0)).rgb;
    if (map.x > 1) return M0.SampleLevel(S, clamp(q, 0.5, isz - 0.5) / isz, 0).rgb;
    // smaller than the screen: Catmull-Rom keeps edges crisp when enlarging
    float2 c = floor(q - 0.5) + 0.5, f = q - c;
    float2 w0 = f * (-0.5 + f * (1 - 0.5 * f)), w1 = 1 + f * f * (-2.5 + 1.5 * f), w2 = f * (0.5 + f * (2 - 1.5 * f)), w3 = f * f * (-0.5 + 0.5 * f);
    float2 lo = 0.5 / isz, hi = 1 - lo;
    float2 w = w1 + w2, m = clamp((c + w2 / w) / isz, lo, hi), a = clamp((c - 1) / isz, lo, hi), b = clamp((c + 2) / isz, lo, hi);
    float3 r = M0.SampleLevel(S, m, 0).rgb * w.x * w.y + M0.SampleLevel(S, float2(m.x, a.y), 0).rgb * w.x * w0.y + M0.SampleLevel(S, float2(m.x, b.y), 0).rgb * w.x * w3.y
             + M0.SampleLevel(S, float2(a.x, m.y), 0).rgb * w0.x * w.y + M0.SampleLevel(S, float2(b.x, m.y), 0).rgb * w3.x * w.y;
    return saturate(r / (w.x * w.y + w.x * (w0.y + w3.y) + w.y * (w0.x + w3.x)));
}

float3 scene(float2 px) {
    float2 q = px * map.xy + map.zw;
    float3 c = plain(q);
    float3 m = M1.SampleLevel(S, q / isz, 0).rgb;
    if (m.r <= 0.004) return c;
    float pace = 0.35 + 0.5 * m.b, h = m.g * 61;
    float wave = drift(float2(0, h), float2(pace, 0)) * 0.7 + drift(float2(0, h + 9), float2(pace * 2.7, 0)) * 0.3; // slow and uneven, like a real lamp
    return c * (1 + m.r * (wave - 0.5) * 0.62);
}
