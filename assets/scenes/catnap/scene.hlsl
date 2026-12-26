float3 at(float2 p) {
    float4 m = m1(p);
    float2 d = 0;
    // grass: gusts wander through, blades shiver
    float gust = drift(p / float2(420, 360), float2(-0.33, 0.12));
    if (m.r > 0) d += m.r * (0.25 + gust) * float2(6.5 * sin(t * swing(1.0) + p.x / 170 + p.y / 210) + 3.2 * sin(t * swing(2.6) + p.x / 31 + p.y / 23), 2.4 * sin(t * swing(1.4) + p.x / 90) + 1.6 * sin(t * swing(3.1) + p.y / 26));
    // breathing: in for 1.6 s, out for 2.6 s; the chest swells, the head rides on it
    float b = frac(t / period(4.2)); b = b < 0.38 ? 0.5 - 0.5 * cos(b / 0.38 * TAU / 2) : 0.5 + 0.5 * cos((b - 0.38) / 0.62 * TAU / 2);
    b = max(b, 1e-6); // never quite still: for that one moment it would be drawn as the plain picture, which is less crisp
    float2 q = p - float2(820, 1260);
    d += float2(q.x * 0.010, 9.5) * b * smoothstep(1, 0.15, length(q / float2(1000, 520)));
    d += float2(0.4, 3.2) * b * smoothstep(1, 0.45, length((p - float2(960, 640)) / float2(640, 560)));
    // the ear flicks, twice, every so often
    float e = frac(t / 15) * 15 - 6; float f = e > 0 && e < 1.1 ? sin(e * TAU * 2.3) * exp(-e * 2.6) * smoothstep(0, 0.08, e) : 0;
    float2 r = p - float2(1335, 520);
    float k = smoothstep(60, 210, -r.y) * smoothstep(190, 120, abs(r.x - 45 + (r.y + 150) * 0.30));
    d += k * f * radians(5.5) * float2(-r.y, r.x) * smoothstep(1.35, 1.0, length(r) / 300);
    // whiskers
    float w = smoothstep(1, 0.4, length((p - float2(1180, 900)) / float2(210, 190)));
    d += w * float2(0.9 * sin(t * swing(2.2) + p.x / 40), 0.7 * sin(t * swing(2.9) + p.y / 30)) * (0.4 + gust);
    float3 c = any(d != 0) ? picc(p + d) : pic(p);
    // sun through moving leaves: a slow play of light on the lawn
    c *= 1 + (0.4 + 0.6 * m.r) * 0.20 * (drift(p / 330, float2(0.09, -0.06)) - 0.5);
    return c;
}
