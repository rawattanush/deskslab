float hold(float x, float a, float b, float up, float down) { return smoothstep(a, a + up, x) * (1 - smoothstep(b, b + down, x)); }
float3 at(float2 p) {
    float x = fmod(t + 2, 25);
    // the right foot: two stabs, a long pull against the limiter, later two more
    float pull = hold(x, 6.3, 9.4, 0.9, 0.9), rev = max(max(hold(x, 3.3, 3.55, 0.16, 0.55), hold(x, 4.5, 4.8, 0.16, 0.6)), max(pull, max(hold(x, 17.0, 17.2, 0.16, 0.5), hold(x, 18.0, 18.4, 0.16, 0.75))));
    float lim = pull * smoothstep(7.4, 7.6, x) * (1 - smoothstep(9.4, 9.6, x)), chop = 0.5 + 0.5 * sin(t * swing(62));
    // the left foot is on the brake while he does it; bulbs take a moment to heat up and to cool down
    float brake = max(max(hold(x, 2.5, 10.4, 0.16, 0.38), hold(x, 13.2, 13.6, 0.16, 0.38)), hold(x, 16.2, 20.4, 0.16, 0.38));
    float glow = 0.36 + 0.06 * sin(t * swing(1.3)) + brake * (0.62 + 0.38 * rev - 0.20 * lim * chop) + 0.015 * sin(t * swing(47)) * brake;
    // the body rocks on its springs when he stabs it, and trembles with the engine
    float kick = 0; float at_[5] = { 3.3, 4.5, 6.4, 17.0, 18.0 }; for (int i = 0; i < 5; i++) { float s = x - at_[i]; if (s > 0) kick += exp(-s * 2.6) * sin(s * 11) * (i == 2 ? 1.3 : 1); }
    float4 k = m2(p), a = m1(p); float2 v = p - float2(1120, 800), d = k.a * (0.0024 * kick * float2(v.y, -v.x) + float2(0.25 + 0.5 * rev, 0.35 + 0.8 * rev) * float2(sin(t * swing(53)), sin(t * swing(71) + 1)) * 0.8);
    float2 e = p - float2(1262, 884); float blast = (0.25 + 1.6 * rev) * exp(-dot(e / float2(230, 90), e / float2(230, 90)));
    d += a.a * (0.35 + drift(float2(0, p.x / 700), float2(0.35, 0))) * float2(2.2 * sin(t * swing(1.3) + p.x / 90 + p.y / 130), 1.4 * sin(t * swing(1.7) + p.x / 70)); // flowers in the wind ...
    d += a.a * blast * float2(2.6 * sin(t * swing(17) + p.x / 23) - 2.5, 1.6 * sin(t * swing(21) + p.x / 31)) * smoothstep(850, 880, p.y);                      // ... and in front of the exhaust
    float2 q = p + d; float3 c = any(d != 0) ? picc(q) : pic(p); float3 l = m1(q).rgb; float hot = m2(q).r, lum = dot(c, float3(0.3, 0.59, 0.11));
    float3 red = float3(1.0, 0.10, 0.035); float g = max(0, glow);
    // the lamps: deep red when only the tail light is on, white-hot in the middle under full braking
    float3 lamp = c * lerp(float3(0.62, 0.20, 0.10), float3(1, 1, 1), smoothstep(0.28, 0.95, g)) + max(0, g - 0.95) * (l.r * float3(0.32, 0.10, 0.02) + hot * float3(0.3, 0.5, 0.34)); c = lerp(c, lamp, l.r);
    // their light: haze close to the glass, then on the paint and the flowers around
    float on = max(0, g - 0.42); c += red * l.g * on * 0.42 * (1 - l.r * 0.7); c += (lum + 0.035) * red * l.b * on * 2.6 * (1 - l.r);
    // breath of the exhaust in the cold air, coloured by the lamps
    if (p.y > 700 && p.x > 860 && p.x < 1680) {
        float2 u = p - float2(1262, 872); u.x += u.y * 0.35; float up = -u.y, w = 46 + 0.55 * max(0, up) + 0.25 * abs(u.x); float2 z = float2(u.x / 95, up / 70), rise = float2(0.12, -0.62);
        float n = fbm(z + 0.8 * float2(drift(z * 0.9 + 3, rise * 0.9), drift(z * 0.9 + 7, rise * 0.9 - 0.2)), rise, 4); float dens = exp(-u.x * u.x / (w * w * 1.6)) * smoothstep(-26, 4, up) * exp(-max(0, up) / 95) * smoothstep(0.30, 0.74, n) * (0.22 + 0.9 * rev);
        c = lerp(c, float3(0.30, 0.31, 0.37) + red * (0.10 + 0.55 * on) * (0.35 + l.b), saturate(dens) * 0.6);
    }
    return c;
}
