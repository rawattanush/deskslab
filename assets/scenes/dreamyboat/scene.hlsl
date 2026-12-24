// DREAMY BOAT. The painted sky flows along its own brush strokes, the rings round the stars turn, the lake breathes and carries the gold;
// the lamps of the town glow, each at its own pace. The man, the boat and the hills stand still.
// M1 which way the strokes run (rg), how free the water is (b), rhythm (a). M2 lamps (r), their halo (g), rhythm (b), gold in the water (a)

static const float YH = 602;
static const float4 STAR[4] = { float4(707, 262, 46, 0.0), float4(828, 386, 104, 1.7), float4(1212, 148, 40, 3.4), float4(1680, 172, 38, 5.1) };
float lum(float3 c) { return dot(c, float3(0.30, 0.59, 0.11)); }
float2 flow(float2 p) { return (m1(p).rg * 255 - 128) / 120; }
float3 soft(float3 c) { return c < 0.82 ? c : 1 - 0.18 * exp(-(c - 0.82) / 0.18); }                                    // bright paint gets brighter without turning white
float3 stroke(float2 p, float2 v, float s) { float2 m = flow(p - v * s * 0.5); return picc(p - m * s); }              // the colour that was s px upstream, following the curve
float3 at(float2 p) {
    float4 f = m1(p);
    if (p.y < 552) {                                                                                                  // the sky
        float2 v = (f.rg * 255 - 128) / 120; float3 c;
        if (dot(v, v) > 0.0009) {
            const float D = 44; float a = frac(t * 316 / 3600 + f.a * 1.6), b = frac(a + 0.5);                         // each copy travels D px in 11 s, then starts afresh while the other one shows
            float3 A = stroke(p, v, (a - 0.5) * D), B = stroke(p, v, (b - 0.5) * D); float w = 1 - abs(2 * a - 1);
            c = lerp(B, A, smoothstep(0, 1, (w - 0.5) * 1.7 + 0.5 + (lum(A) - lum(B)) * 0.55));                         // stroke by stroke, not one ghost over the other
        } else c = pic(p);
        [unroll] for (int i = 0; i < 4; i++) {
            float2 d = p - STAR[i].xy; float r = length(d) / STAR[i].z; [branch] if (r < 2.6) {
                float g = 0.5 + 0.34 * osc(97 + 17 * i, STAR[i].w) + 0.16 * osc(171 + 19 * i, STAR[i].w * 3);                  // a breath of 25 to 37 s
                c += (c * 0.20 + float3(0.10, 0.066, 0.018)) * exp(-r * r * 0.9) * (g - 0.22);
            }
        }
        return soft(c + float3(1, 0.62, 0.22) * m2(p).g * 0.05);
    }
    float3 c; float4 l = m2(p); float s = max(p.y - YH, 0);
    [branch] if (f.b > 0.004) {                                                                                       // the lake: long low waves, smaller with distance, coming nearer
        float Y = 6.2 * log(s + 34), lx = 70 + s * 0.42, A = (0.8 + s * 0.0135) * f.b;
        float n1 = lnoise(float2(p.x / lx + t * ST * 3, Y * 1.0 - t * ST * 26)), n2 = lnoise(float2(p.x / lx * 1.9 + 20 - t * ST * 4, Y * 1.9 - t * ST * 41 + 9));
        float2 d = float2((n1 - 0.5) * 2.2 + (n2 - 0.5) * 1.1, (n2 - 0.5) * 0.5 + (n1 - 0.5) * 0.35) * A * 1.6; c = picc(p + d);
        float gd = m2(p + d).a, k1 = lnoise(float2(p.x / (26 + s * 0.12) + t * ST * 9, Y * 4.3 - t * ST * 30)), k2 = lnoise(float2(p.x / (34 + s * 0.15) - t * ST * 11, Y * 5.1 + t * ST * 17 + 30));
        float sh = smoothstep(0.30, 0.85, k1 * 0.5 + k2 * 0.5) - 0.42; c *= 1 + sh * (0.10 + 0.34 * gd) * f.b; c += float3(0.10, 0.055, 0.012) * max(sh, 0) * gd * f.b;
    } else c = pic(p);
    [branch] if (l.g > 0.004 || l.r > 0.004) {                                                                        // the town: every lamp swells and sinks on its own, slowly
        float ph = l.b * TAU, k = floor(l.b * 7.99), g = 0.62 * osc(190 + 37 * k, ph) + 0.38 * osc(433 + 29 * k, ph * 5);
        c *= 1 + 0.30 * g * l.r; c += float3(1, 0.60, 0.20) * l.g * (0.10 + 0.085 * g);
    }
    return soft(c);
}
