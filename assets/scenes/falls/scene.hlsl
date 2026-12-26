float3 at(float2 p) {
    float4 m = m2(p);
    float2 d = 0;
    if (m.r > 0) { // clouds: a slow drift, and a slower billow
        float2 n = float2(drift(p / 210 + float2(0, 3), float2(0.030, 0)), drift(p / 210 + float2(9, 0), float2(0, 0.026))) - 0.5;
        d += m.r * (float2(15 * sin(t * TAU / 90), 0) + 16 * n);
    }
    if (m.b > 0) // the pool ripples
        d += m.b * float2(3.2 * (drift(p / float2(38, 7), float2(0, -1.3)) - 0.5), 1.6 * (drift(p / float2(60, 9) + float2(5, 0), float2(0, -1.6)) - 0.5));
    if (m.a > 0) // blossom stirs in gusts
        d += m.a * (0.4 + drift(float2(0, p.x / 700), float2(0.35, 0))) * float2(2.6 * sin(t * swing(1.3) + p.x / 90 + p.y / 130), 1.8 * sin(t * swing(1.7) + p.x / 70));
    float3 c = any(d != 0) ? picc(p + d) : pic(p);
    c *= exp(0.62 * run(m1(p), 1.6, 1.0)); // falling water
    if (m.b > 0) c *= 1 + m.b * 0.30 * (drift(p / float2(26, 3.5), float2(0.5, -1.1)) - 0.5) * 2;
    if (m.g > 0) c += m.g * 0.34 * (fbm(p / float2(230, 150), float2(0.05, 0.075), 4) - 0.5) * float3(0.72, 0.86, 1.0);
    c = petals(c, p, 330, float2(24, 40), 6.5, 1, 0.5, float3(0.78, 0.40, 0.58), float3(1.0, 0.80, 0.90));
    c = petals(c, p, 520, float2(38, 62), 10, 11, 0.7, float3(0.78, 0.40, 0.58), float3(1.0, 0.80, 0.90));
    return c;
}
