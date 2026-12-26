float2 paddle(float2 p, float2 c, float r, float ph, float2 dir) { // a turtle gliding on the spot
    float k = smoothstep(1, 0.35, length((p - c) / r)); if (k <= 0) return 0;
    float2 q = p - c; float a = radians(1.6) * sin(t * TAU / 9 + ph);
    return k * (dir * 7 * sin(t * TAU / period(14) + ph) + float2(-q.y, q.x) * a);
}
float3 at(float2 p) {
    float4 m = m1(p);
    float2 d = 0;
    if (m.r > 0) {
        // the surface bends what lies below it: two slow wave trains and a finer ripple
        d += m.r * (3.4 * float2(sin(p.y / 58 + t * swing(0.9) + 1.5 * sin(p.x / 170 + t * swing(0.21))), cos(p.x / 66 - t * swing(0.8) + 1.4 * sin(p.y / 150 - t * swing(0.17))))
                  + 2.6 * (float2(drift(p / 34, float2(0.42, 0)), drift(p / 34 + float2(7, 0), float2(0, -0.38))) - 0.5));
        d += m.r * (paddle(p, float2(225, 190), 190, 0, float2(1, -0.4)) + paddle(p, float2(150, 490), 205, 2.1, float2(0.9, -0.5)) + paddle(p, float2(1760, 195), 190, 4, float2(-1, -0.2)) + paddle(p, float2(350, 1030), 205, 1.2, float2(0.9, -0.6)));
        float2 j = p - float2(1870, 455); float jk = smoothstep(1, 0.3, length(j / float2(90, 190))); // the jellyfish pulses
        d += jk * j * 0.07 * sin(t * TAU / 3.6 - max(j.y, 0) / 60);
    }
    float3 c = any(d != 0) ? picc(p + d) : pic(p);
    float g = drift(p / 46, float2(0.55, -0.4)) * drift(p / 71 + 9, float2(-0.4, 0.5)); // glitter wandering along the light web
    float w = m1(p + d).g;
    c *= 1 + w * (1.7 * g - 0.16);
    if (m.b > 0) { float s = (p.x + p.y * 0.52); c += m.b * float3(0.55, 0.85, 1) * 0.20 * (drift(float2(s / 42, 0), float2(0.10, 0.16)) - 0.42); }
    return c;
}
