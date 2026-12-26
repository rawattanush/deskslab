float3 sky(float2 p) { return M1.SampleLevel(S, float2((p.x + 200) / 2320, p.y / 1000), 0).rgb; }
float3 at(float2 p) {
    float2 d = 0; float pm = m2(p).b;
    if (pm > 0) { float g = 0.5 + drift(float2(0, 2), float2(0.3, 0)); d = pm * g * float2(3.2 * sin(t * swing(1.2) + p.y / 80 + p.x / 120) + 1.5 * sin(t * swing(2.7) + p.x / 30), 1.6 * sin(t * swing(1.5) + p.x / 50)); }
    float2 q = p + d;
    float3 c = pm > 0 ? picc(q) : pic(p);
    float4 m = m2(q);
    if (m.r > 0) { // the evening sky, sliding behind roofs and wires
        float a = frac(t / 100), b = frac(a + 0.5), w = smoothstep(0.32, 0.68, 1 - abs(2 * a - 1));
        float2 v = float2(3.2, 0.25) * 100;
        c += m.r * (sky(q - v * (a - 0.5)) * w + sky(q - v * (b - 0.5)) * (1 - w) - sky(q));
    }
    // signs: a faint mains hum; one tube at the end of its life stutters now and then
    float id = floor(m.g * 10);
    float h = 0.05 * sin(t * swing(2.1 + id * 0.37) + id * 2.0) + 0.04 * (drift(float2(0, id), float2(9, 0)) - 0.5);
    float fit = step(0.80, drift(float2(0, 5), float2(0.45, 0))) * step(0.45, drift(float2(0, 8), float2(17, 0)));
    if (id == 4) h -= 0.55 * fit;
    c *= 1 + m.a * h;
    float4 n = m3(p);
    // brake lights ripple down the queue
    c *= 1 + n.r * (0.55 * (drift(float2(p.y / 22, p.x / 40), float2(0.9, 0)) - 0.5) * 2 - 0.05);
    c *= 1 - n.g * 0.75 * smoothstep(0.55, 0.62, sin(TAU * (t / period(24 + 30 * m.g) + m.g * 17)));
    return c;
}
