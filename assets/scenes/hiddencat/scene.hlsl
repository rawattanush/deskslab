// look around: the pupil is its own layer (m4) over the white of the eye (m3), held inside the eye
float3 gaze(float3 c, float2 q, float2 g) {
    float e = m2(q).g; if (e < 0.004) return c;
    float4 s = sharp(M4, q - g); return lerp(c, lerp(m3(q).rgb, s.rgb, saturate(s.a)), e * saturate(length(g) * 4));
}

float3 at(float2 p) {
    float w = m3(p).a, x = fmod(t, period(19)); float2 d = 0;
    d += w * (0.35 + drift(float2(0, p.x / 700), float2(0.35, 0))) * float2(2.2 * sin(t * swing(1.3) + p.x / 90 + p.y / 130), 1.4 * sin(t * swing(1.7) + p.x / 70)); // leaves
    float ear = 0.050 * wag(x - 5.2, 0.62) + 0.045 * wag(x - 14.6, 0.75);
    d += turn(p, float2(752, 392), float2(742, 330), float2(655, 130), 78, 140, ear);
    d += push(p, float2(997, 358), 26, 52, float2(0, -5 * abs(wag(x - 5.3, 0.8)) - 5 * abs(wag(x - 14.7, 0.9))));     // the leaf on its head hops along
    float sn = max(0, sin(x * 19)) * (smoothstep(9.0, 9.1, x) - smoothstep(9.9, 10.0, x));                          // sniff, sniff
    d += push(p, float2(1024, 722), 11, 34, float2(0, -2.6 * sn));
    float2 q = p + d; float3 c = any(d != 0) ? picc(q) : pic(p);
    // look right, look left, up at the light, back to you
    float2 g = glance(x, 3.0, 5.0, float2(10, -1)) + glance(x, 5.0, 7.4, float2(-13, 1)) + glance(x, 11.5, 13.6, float2(-3, -9));
    c = gaze(c, q, g);
    float L = max(blinks(1, 6.1), max(lidp(x - 7.30, 0.12, 0.06, 0.2), lidp(x - 13.5, 0.12, 0.06, 0.2)));
    return lids(c, q, L, float3(0.035, 0.025, 0.02), 6);
}
