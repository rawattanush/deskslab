float3 cloud(float2 p) { return (M1.SampleLevel(S, float2((p.x + 200) / 2320, p.y / 1200), 0).rgb - 128.0 / 255.0) * 2; }
float3 at(float2 p) {
    float4 m = m2(p);
    float2 d = 0;
    if (m.b > 0) { // the crown leans with the wind, more at the tips
        float g = 0.45 + drift(float2(0, 4), float2(0.22, 0));
        float r = saturate(length(p - float2(1350, 640)) / 420);
        d += m.b * r * g * float2(5.5 * sin(t * swing(0.9) + p.y / 260) + 2.0 * sin(t * swing(2.3) + p.x / 46 + p.y / 60), 2.2 * sin(t * swing(1.1) + p.x / 180));
    }
    float rc = m3(p).g; // clouds past the tree creep along their own line
    if (rc > 0) d += rc * float2(1, -0.16) * (13 * sin(t * TAU / 80) + 12 * (drift(p / float2(240, 60), float2(-0.02, 0)) - 0.5));
    float bend = saturate((905 - p.y) / 130);
    if (m.a > 0) d.x += m.a * bend * bend * 9 * (sin(t * swing(1.3) + p.x / 60) * 0.6 + sin(t * swing(2.1) + p.x / 23) * 0.3 + 0.3);
    // wind over the flowers: a gust front sweeps left to right
    float gust = 0;
    if (m.g > 0) {
        gust = drift(p / float2(330, 190), float2(-0.55, 0.05)) - 0.5;
        float depth = saturate((p.y - 930) / 270);
        d += m.g * (0.35 + depth) * float2(9 * gust + 2.2 * sin(t * swing(1.9) + p.x / 38 + p.y / 27), 2.6 * gust);
    }
    float3 c = any(d != 0) ? picc(p + d) : pic(p);
    c *= 1 + m.g * 0.75 * gust;
    float s = m3(p).r;
    if (s > 0) { // clouds: two generations of a steady drift, dissolved into each other
        float a = frac(t / 80), b = frac(a + 0.5), w = smoothstep(0.3, 0.7, 1 - abs(2 * a - 1));
        float2 v = float2(-3.0, -0.35) * 80;
        c += s * (cloud(p + v * (a - 0.5)) * w + cloud(p + v * (b - 0.5)) * (1 - w) - cloud(p));
    }
    { float id = floor(p.x / 64 + 0.3); c *= 1 + m.r * 0.5 * sin(t * swing(1.1 + 0.17 * id) + id * 2.4); }
    c = petals(c, p, 560, float2(46, -9), 6.5, 2, 0.45, float3(0.34, 0.02, 0.05), float3(0.80, 0.08, 0.13));
    return c;
}
