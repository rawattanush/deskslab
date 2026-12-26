float slot(float x, float a, float hide) { // 0 = here, 1 = gone. Ducks out fast, comes back a little slower
    float o = saturate((x - a) / 0.34), i = saturate((x - a - 0.34 - hide) / 0.46); return o * o * o * pow(1 - i, 3);
}
float jig(float x, float a, float hide) { // lands with a wobble (px)
    float s = x - a - 0.34 - hide - 0.36; return s < 0 ? 0 : 11 * sin(s * 19) * exp(-s * 6.5);
}
#define EV(a, h) f = max(f, slot(x, a, h)); w += jig(x, a, h);
static const float ROUND = LOOP / 108, STAY = ROUND / 4; // seconds; the shadow cat stays in one of 3 places four times a round, and 108 is 3 x 36
float3 at(float2 p) {
    float x = fmod(t + 1, ROUND), n = wrapped(floor((t + 1) / ROUND), 108).x, j = 0.6 * h1(n * 3.3);  // the order of things; every round starts a little differently
    float2 dir[9] = { float2(0,0), float2(-500,-560), float2(0,-280), float2(0,-290), float2(12,-230), float2(510,-40), float2(290,22), float2(0,890), float2(-420,0) };
    float2 piv[9] = { float2(0,0), float2(0,0), float2(660,-60), float2(1030,-120), float2(1340,-60), float2(1960,200), float2(1960,840), float2(1000,1300), float2(-60,1000) };
    float4 here = m1(p); int own = (int)(m2(p).a * 255 / 24 + 0.5);
    // the shadow cat: fades until only its eyes are left, and is suddenly somewhere else
    float g = fmod(x + 3.5, STAY); int k = (int)(fmod(floor((x + 3.5) / STAY) + n, 3)); float2 so = k == 1 ? float2(-300, 14) : k == 2 ? float2(120, -34) : float2(0, 0);
    float seen = smoothstep(1.4, 3.4, g) * (1 - smoothstep(12.6, 14.2, g)), eyes = smoothstep(0.3, 0.7, g) * (1 - smoothstep(15.2, 15.5, g)) * (1 - lidp(g - 5.2, 0.1, 0.08, 0.16) - lidp(g - 9.7, 0.1, 0.08, 0.16) - lidp(g - 0.95, 0.08, 0.05, 0.1));
    float2 r = p - so; float3 c = m2(p).rgb; float inside = step(0, r.y) * step(r.y, 1200);
    float gl = max(1 - smoothstep(9, 17, length((r - float2(1041, 397)) * float2(1.3, 1))), 1 - smoothstep(9, 17, length((r - float2(1130, 412)) * float2(1.3, 1))));
    c += (m1(r).rgb - m2(r).rgb) * m3(r).r * lerp(seen, eyes, gl) * inside;
    [loop] for (int i = 1; i < 9; i++) {
        float f = 0, w = 0;
        if (i == 1) { EV(11.0 + j, 1.7) EV(30.6 - j, 1.4) EV(45.10, 5.3) }
        if (i == 2) { EV(3.0 + j, 0.5) EV(4.5 + j, 0.25) EV(21.4, 1.1) EV(33.0 + j, 0.5) EV(45.32, 3.9) EV(58.6, 0.3) EV(59.8, 0.3) }
        if (i == 3) { EV(7.4 - j, 1.5) EV(24.1 + j, 0.9) EV(36.2, 1.3) EV(45.20, 4.6) }
        if (i == 4) { EV(5.2 + j, 0.4) EV(14.6, 0.9) EV(27.2 + j, 0.4) EV(38.4, 0.7) EV(45.44, 3.7) EV(59.2, 0.3) }
        if (i == 5) { EV(17.0 + j, 1.5) EV(34.4, 1.1) EV(45.0, 5.7) EV(56.4, 0.8) }
        if (i == 6) { EV(9.4, 0.45) EV(19.6 + j, 0.4) EV(20.9 + j, 0.3) EV(28.9, 1.1) EV(40.2, 0.5) EV(45.38, 4.1) }
        if (i == 8) { EV(13.0 - j, 1.3) EV(26.2, 1.5) EV(39.0 + j, 0.9) EV(45.26, 5.0) }
        if (i == 7) { // the big one ducks, then comes back up slowly: ears, eyes, face
            float s = x < 44 ? x - 22.4 : x - 45.6, u = x < 44 ? 0 : 5.0, o = saturate(s / 0.42); s -= 1.9 + u;
            f = o * o * o * (1 - 0.56 * smoothstep(0, 0.55, s) - 0.20 * smoothstep(1.35, 1.7, s) - 0.24 * smoothstep(2.3, 2.62, s)); f = s > 2.7 ? 0 : f; w = s < 2.62 ? 0 : -9 * sin((s - 2.62) * 17) * exp(-(s - 2.62) * 6);
            w += 2.2 * sin(t * swing(1.5)) * step(f, 0.001);                                // breathing down your neck
        }
        float2 nd = normalize(dir[i]), q = p; float a = 0; int id = own;
        if (f > 0.0005 || abs(w) > 0.02) {
            float ang = 0.10 * f * (i % 2 ? 1 : -1) + w * 0.0011 * (i == 7 ? 0 : 1); q = p - dir[i] * f - nd * w; float2 v = q - piv[i]; q = piv[i] + v * cos(ang) + float2(-v.y, v.x) * sin(ang);
            id = (int)(m2(q).a * 255 / 24 + 0.5); a = m1(q).a;
            // nothing beyond the edge of the picture but a few px of fur
            a *= step(-14, q.x) * step(q.x, 1934) * step(-14, q.y) * step(q.y, 1214); if (id == i && a > 0.003) c = lerp(c, picc(q), a);
        } else if (own == i && here.a > 0.003) c = lerp(c, pic(p), here.a);
    }
    return c;
}
