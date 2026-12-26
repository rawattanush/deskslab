// look around: the pupil is its own layer (m4) over the white of the eye (m3), held inside the eye
float3 gaze(float3 c, float2 q, float2 g) {
    float e = m2(q).g; if (e < 0.004) return c;
    float4 s = sharp(M4, q - g); return lerp(c, lerp(m3(q).rgb, s.rgb, saturate(s.a)), e * saturate(length(g) * 4));
}

float3 at(float2 p) {
    float w = m3(p).a, x = fmod(t, period(21)); float2 d = 0;
    d += w * (0.35 + drift(float2(0, p.x / 700), float2(0.35, 0))) * float2(2.2 * sin(t * swing(1.3) + p.x / 90 + p.y / 130), 1.4 * sin(t * swing(1.7) + p.x / 70)); // leaves
    // the white cat tilts its head towards the black one, holds, and straightens up
    float tilt = smoothstep(5.4, 6.1, x) - smoothstep(9.6, 10.5, x);
    d += turn(p, float2(1245, 770), float2(1245, 640), float2(1245, 600), 185, 285, -0.034 * tilt) * (1 - smoothstep(705, 775, p.y));
    d += turn(p, float2(870, 420), float2(870, 400), float2(868, 262), 52, 96, 0.075 * wag(x - 13.2, 0.6));          // black: right ear
    d += turn(p, float2(520, 440), float2(520, 420), float2(512, 300), 52, 96, 0.075 * wag(x - 2.2, 0.55));           // black: left ear
    float tap = pow(max(0, sin((x - 15) * 9.5)), 2) * step(15, x) * step(x, 16.98);                                  // tap tap tap
    d += push(p, float2(1108, 790), 34, 74, float2(0, -6 * tap));
    d += push(p, float2(843, 722), 46, 84, float2(0, -5 * pow(max(0, sin((x - 18) * 8)), 2) * step(18, x) * step(x, 18.78)));
    float2 q = p + d; float3 c = any(d != 0) ? picc(q) : pic(p); float id = floor(m2(p).r * 255 / 8 + 0.5);
    if (id > 0.5) {
        float2 g = id < 1.5 ? glance(x, 4.2, 10.2, float2(9, 4)) + glance(x, 15.6, 17.4, float2(8, 5))              // black looks over at the white one ...
                            : glance(x, 4.9, 9.8, float2(-13, -3));                                                // ... who looks back
        c = gaze(c, q, g);
        float L = id < 1.5 ? max(lidp(x - 6.6, 0.3, 0.3, 0.45), blinks(3, 7.3) * (x < 4 || x > 11))                 // slow blinks, one after the other
                           : max(lidp(x - 7.9, 0.3, 0.3, 0.45), blinks(8, 6.4) * (x < 4 || x > 11));
        c = lids(c, q, L, id < 1.5 ? float3(0.0, 0.0, 0.0) : float3(0.16, 0.10, 0.09), id < 1.5 ? 4 : 5);
    }
    return c;
}
