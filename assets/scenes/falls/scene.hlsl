float3 at(float2 p) {
    float4 m = m2(p);
    float2 d = 0;
    if (m.r > 0) { // clouds: a slow drift, and a slower billow
        float2 n = float2(noise(p / 210 + float2(t * 0.030, 3)), noise(p / 210 + float2(9, t * 0.026))) - 0.5;
        d += m.r * (float2(15 * sin(t * TAU / 90), 0) + 16 * n);
    }
    if (m.b > 0) // the pool ripples
        d += m.b * float2(3.2 * (noise(float2(p.x / 38, p.y / 7 - t * 1.3)) - 0.5), 1.6 * (noise(float2(p.x / 60 + 5, p.y / 9 - t * 1.6)) - 0.5));
    if (m.a > 0) // blossom stirs in gusts
        d += m.a * (0.4 + noise(float2(t * 0.35, p.x / 700))) * float2(2.6 * sin(t * 1.3 + p.x / 90 + p.y / 130), 1.8 * sin(t * 1.7 + p.x / 70));
    float3 c = any(d != 0) ? picc(p + d) : pic(p);
    c *= exp(0.62 * run(m1(p), 1.6, 1.0)); // falling water
    if (m.b > 0) c *= 1 + m.b * 0.30 * (noise(float2(p.x / 26 + t * 0.5, p.y / 3.5 - t * 1.1)) - 0.5) * 2;
    if (m.g > 0) c += m.g * 0.34 * (fbm(p / float2(230, 150) + float2(t * 0.05, t * 0.075)) - 0.5) * float3(0.72, 0.86, 1.0);
    c = petals(c, p, 330, float2(24, 40), 6.5, 1, 0.5, float3(0.78, 0.40, 0.58), float3(1.0, 0.80, 0.90));
    c = petals(c, p, 520, float2(38, 62), 10, 11, 0.7, float3(0.78, 0.40, 0.58), float3(1.0, 0.80, 0.90));
    return c;
}
