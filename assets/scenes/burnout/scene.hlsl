// the throttle: how far along each stab of it is. .x = extra time gone by (the smoke lives on it), .y = revs now
float2 stab(float x, float a, float d, float k) { float u = saturate((x - a) / d); return float2(k * u * u * (3 - 2 * u), 4 * u * (1 - u)); }
float3 smoke(float2 p, float T, float2 v, out float lum) {
    // two copies of the smoke, each carried along for a while; blended so that it stays as crisp as the picture
    const float C = 2.1; float ph = noise(p / 420) * 0.45, a = frac(T / C + ph), b = frac(a + 0.5), wa = 1 - abs(2 * a - 1), wb = 1 - wa; wa = wa * wa * (3 - 2 * wa); wb = 1 - wa;
    float2 curl = float2(noise(p / 95 + float2(3.1, T * 0.33)) - 0.5, noise(p / 95 + float2(T * 0.33, 8.7)) - 0.5) * 44;
    float2 da = (v * C + curl) * (a - 0.5), db = (v * C + curl) * (b - 0.5);
    float3 m = m3(p).rgb, ca = m1(p - da).rgb - m3(p - da).rgb, cb = m1(p - db).rgb - m3(p - db).rgb, lo = m3(p - da).rgb * wa + m3(p - db).rgb * wb;
    lum = 0; return lo + (ca * wa + cb * wb) / sqrt(wa * wa + wb * wb);
}
float3 spin(float2 p, float2 ce, float2 ax, float2 r, float ang, float blurr, out float w) {
    float2 v = p - ce, u = float2(dot(v, ax), dot(v, float2(-ax.y, ax.x))) / r; float l = length(u); w = 1 - smoothstep(0.90, 0.99, l); float3 c = 0; if (w < 0.004) return c;
    [loop] for (int i = 0; i < 9; i++) { float a = ang + blurr * (i / 8.0 - 0.5); float2 q = float2(u.x * cos(a) + u.y * sin(a), -u.x * sin(a) + u.y * cos(a)) * r; c += sharp(M0, ce + ax * q.x + float2(-ax.y, ax.x) * q.y).rgb; }
    return c / 9;
}
float3 at(float2 p) {
    float x = fmod(t, 19), n = floor(t / 19); float2 s = stab(x, 1.0, 2.6, 1.7) + stab(x, 4.4, 1.0, 0.6) + stab(x, 5.7, 1.0, 0.6) + stab(x, 8.5, 5.5, 4.2);
    float T = t + n * 7.1 + s.x, rev = 0.25 + 0.75 * saturate(s.y);
    // the body shivers on its springs
    float cm = m3(p).a; float2 sh = float2(noise(float2(t * 17, 1.3)) - 0.5, noise(float2(t * 21, 7.7)) - 0.5) * float2(1.6, 2.6) * rev + float2(0, 1.6 * saturate(s.y) * saturate((700 - p.x) / 500)) * -1;
    float2 q = p - sh * cm; float3 c = cm > 0.004 ? picc(q) : pic(p); float w;
    { float3 f = spin(q, float2(1132, 780), float2(1, 0), float2(87, 84), -T * 5.2, 0.42, w); c = lerp(c, f, w); }
    { float3 f = spin(q, float2(388, 806), float2(0.562, 0.827), float2(74, 40), -T * 11, 1.5, w); c = lerp(c, f, w * 0.9); }
    // light running round the burning track
    float4 k = m2(p); float ang = atan2((p.y - 740) * 1.9, p.x - 1050);
    float run_ = noise(float2(ang * 2.6 - T * 1.5, 2.1)) * 0.65 + noise(float2(ang * 7 - T * 3.6, 5.3)) * 0.35, hot = lerp(0.72, 1.9, smoothstep(0.3, 0.75, run_)) * (0.8 + 0.45 * rev);
    c = lerp(c, c * hot + float3(0.10, 0.03, 0) * saturate(hot - 1), k.b);
    // smoke
    float a = m1(p).a, lum;
    if (a > 0.004) {
        float2 v = (k.rg * 255 - 128) / 127 * 1.2 * 52; float3 f = smoke(p, T, v, lum);
        float2 e = p - float2(330, 880); float roll = noise((p - v * T * 0.9) / 70) * 0.6 + noise((p - v * T * 1.15) / 31) * 0.4; f *= 1 + (roll - 0.5) * 0.34 * exp(-dot(e, e) / 160000);
        c = lerp(c, f, a);
    }
    // stones thrown up by the tyres (the picture's own, taken out of the still smoke)
    c = lerp(c, m1(p).rgb, smoothstep(1010, 1040, p.x) * smoothstep(318, 314, p.y) * (1 - a) * step(cm, 0.004));
    if (p.y < 460 && p.x > 380) {
for (int i = 0; i < 4; i++) { float u = frac(T / 2.6 + i * 0.25), h = u - 0.5; float2 o = float2(250, -110) * h + float2(0, 170) * (h * h - 0.02); float d = m4(p - o)[i] * smoothstep(0, 0.1, u) * smoothstep(1, 0.9, u) * (1 - cm); c = lerp(c, float3(0.07, 0.05, 0.04), d * 0.94); }
    }
    return c;
}
