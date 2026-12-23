float2 turn(float2 p, float2 c, float r, float ph, float amp) { // a palm (or its shadow) turning a little in the breeze
    float2 q = p - c; float k = smoothstep(1, 0.6, length(q) / r); if (k <= 0) return 0;
    float th = atan2(q.y, q.x);
    float a = radians(amp) * (0.6 + noise(float2(t * 0.25, ph))) * (sin(t * 1.1 + ph) + 0.6 * sin(t * 1.9 + th * 2 + ph));
    return k * float2(-q.y, q.x) * a;
}
float3 at(float2 p) {
    float4 m = m1(p);
    float s = (m.a - 0.25) * 800;                // distance out to sea
    float along = noise(float2(p.x / 420, 3)) * 2.2;
    float ph = t * TAU / 9 + along;              // one wave every nine seconds, reaching different places in turn
    float2 d = 0;
    if (m.r > 0) {
        float swash = sin(ph - s / 210) + 0.22 * sin(2 * (ph - s / 210) + 0.7);
        d += m.r * float2(0.35 * sin(ph * 0.5), -1) * (15 * swash + 7 * (noise(float2(p.x / 90, t * 0.22)) - 0.5));
    }
    if (m.g > 0) d += m.g * (2.6 * float2(sin(p.y / 40 + t * 0.9), cos(p.x / 52 - t * 0.8)) + 5 * (float2(noise(p / 40 + float2(t * 0.4, 0)), noise(p / 40 + float2(9, t * 0.35))) - 0.5));
    float sand = saturate(1 - m.r * 1.4) * step(s, 0);
    d += turn(p, float2(313, 1070), 190, 0.7, 1.3);
    d += turn(p, float2(925, 1165), 175, 1.7, 1.3);
    d += turn(p, float2(1512, 1165), 175, 2.7, 1.3);
    d += turn(p, float2(790, 825), 330, 0.7, 0.8) * sand;
    d += turn(p, float2(1310, 925), 280, 1.7, 0.8) * sand;
    d += turn(p, float2(215, 860), 260, 2.7, 0.8) * sand;

    float3 c = any(d != 0) ? picc(p + d) : pic(p);
    if (m.g > 0) // the light web on the sea bed, softer in the foam
        c += m.g * (1 - 0.8 * m1(p + d).b) * float3(0.55, 0.72, 0.62) * (0.24 * caustic(p / 62, 0.22) + 0.10 * caustic(p / 27 + 40, 0.35) - 0.03);
    return c;
}
