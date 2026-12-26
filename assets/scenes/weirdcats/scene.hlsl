float3 at(float2 p) {
    float2 d = 0; float f;
    // ears: each flicks on its own, rarely
    f = fmod(t + 3, period(13.7));  d += turn(p, float2(640, 800), float2(620, 790), float2(585, 715), 34, 70, 0.075 * wag(f - 6, 0.62));
    f = fmod(t, period(17.3));      d += turn(p, float2(1010, 745), float2(1025, 730), float2(1052, 655), 34, 70, -0.075 * wag(f - 9, 0.55));
    f = fmod(t + 5, period(21.1));  d += turn(p, float2(1735, 810), float2(1745, 780), float2(1735, 600), 70, 130, 0.045 * wag(f - 4, 0.7));
    f = fmod(t + 9, period(19.4));  d += turn(p, float2(450, 700), float2(455, 690), float2(490, 620), 32, 66, -0.075 * wag(f - 11, 0.55));
    f = fmod(t + 2, period(23.9));  d += turn(p, float2(1420, 350), float2(1425, 340), float2(1428, 262), 30, 60, 0.075 * wag(f - 7, 0.6));
    f = fmod(t + 14, period(26.3)); d += turn(p, float2(405, 440), float2(405, 430), float2(412, 370), 30, 60, 0.08 * wag(f - 15, 0.55));
    float2 q = p + d; float3 c = any(d != 0) ? picc(q) : pic(p);
    float id = floor(m2(p).r * 255 / 8 + 0.5);
    if (id > 0.5) {
        float x = fmod(t, period(53)), L = blinks(id, 5.5 + 6 * h1(id * 5.7)) * (x < 39 || x > 47); // the long stare ...
        L = max(L, lidp(x - 45, 0.32, 0.22, 0.5));                                          // ... and one slow blink, all together
        c = lids(c, q, L, float3(0.012, 0.018, 0.02), 4.5);
    }
    return c;
}
