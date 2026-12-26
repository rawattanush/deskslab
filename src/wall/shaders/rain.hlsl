// Night rain: a street at night, far out of focus, through a misted window. Drops hold a small upside-down view of
// it; now and then one lets go, runs down and wipes the glass clear behind it.
// M0: the light of the street (as a square root).   M1: small drops at rest (rg lean, b drop, a size).
static const float2 AWAY = float2(0.10, 0.50); // where the street vanishes: screen heights, x from the middle

float3 lamp(float2 p, float2 at, float r, float3 c) {
    float d = length(p - at) / r;
    float disc = (0.72 + 0.28 * smoothstep(0.45, 0.95, d)) * (1 - smoothstep(0.90, 1.10, d));
    float2 s = float2((p.x - at.x) / (r * 1.3), (p.y - at.y) / (r * 7));
    float wet = 0.34 * exp(-s.x * s.x) * exp(-max(s.y, 0) * 1.6) * smoothstep(0.0, 0.35, s.y);
    return c * (disc + 0.05 * exp(-d * 0.45) + wet);
}

float3 cars(float2 p) {
    float3 c = 0;
    for (int i = 0; i < 7; i++) {
        float h = hash(float2(i, 4.7));
        bool near = i < 4;                                     // coming towards us, or driving away
        float f = frac(t / period(17 + 12 * h) + i * 0.29 + h);
        float z = near ? lerp(11, 0.55, f) : lerp(0.75, 12, f);
        float x = (near ? 0.42 : -0.36) + (h - 0.5) * 0.16;
        float show = smoothstep(0, 0.12, f) * smoothstep(1, near ? 0.98 : 0.8, f);
        float3 col = near ? float3(0.95, 0.90, 0.78) * 0.85 : float3(1.0, 0.13, 0.08) * 0.62;
        float2 at = AWAY + float2(x, 0.115) / z;
        float gap = 0.052 / z, r = 0.012 + 0.022 / z;
        [branch] if (show > 0.001 && abs(p.x - at.x) < 0.5)
            c += (lamp(p, at - float2(gap, 0), r, col) + lamp(p, at + float2(gap, 0), r, col)) * show;
    }
    return c;
}

float4 soft(float4 pos : SV_Position) : SV_Target {
    float2 uv = pos.xy / ceil(res / SOFT_SCALE);
    float3 c = M0.SampleLevel(S, uv, 0).rgb;
    float2 p = float2((uv.x - 0.5) * res.x / res.y, uv.y);
    return float4(c * c * 1.6 + cars(p), 1);
}

float3 street(float2 p, float lod) {                           // p: screen heights, x from the middle
    float2 uv = float2(p.x * res.y / res.x + 0.5, p.y);
    return SOFT.SampleLevel(S, clamp(uv, 0.006, 0.994), lod).rgb;
}

float wander(float y, float h) { return (sin(y * 21 + h * 40) * 0.55 + sin(y * 47 + h * 17) * 0.22) * 0.0075; }

// one running drop per column: xy lean, z drop, w wiped clear
float4 running(float2 p, float wide, float every, float seed) {
    float col = floor(p.x / wide), h = hash(float2(col, seed));
    float many = round(LOOP / (every * (0.7 + 0.8 * h))), turn = t * many / LOOP + h * 9; // drops until the clock starts again
    float f = frac(turn), g = hash(float2(col * 1.3 + 5, wrapped(floor(turn), many).x + seed));
    float y = (f + 0.045 * sin(f * 19 + g * 6)) * 1.5 - 0.2;    // it sticks, then slides
    float x = (col + 0.5 + (g - 0.5) * 0.45) * wide;
    float r = wide * (0.085 + 0.055 * g);
    float2 d = (p - float2(x + wander(y, g), y)) / r;
    d.y *= d.y < 0 ? 0.52 : 1.05;                              // round below, drawn out above
    d.x *= 1 + 0.45 * saturate(-d.y);
    float drop = smoothstep(1.0, 0.86, length(d));
    float above = y - p.y, side = abs(p.x - x - wander(p.y, g)) / r;
    float path = smoothstep(0.95, 0.60, side + 0.25 * noise(float2(p.y * 90, col))) * smoothstep(0, r * 0.8, above);
    float clear_ = path * exp(-above * 2.1);
    // beads left standing in the path
    float2 b = float2((p.x - x - wander(p.y, g)) / r, frac(p.y / (r * 2.3)) * 2.3 - 1.15);
    float bh = hash(float2(floor(p.y / (r * 2.3)), col + seed));
    b.x -= (bh - 0.5) * 0.7;
    float br = 0.15 + 0.24 * bh, bead = smoothstep(br, br * 0.75, length(b)) * step(0.3, bh) * step(r * 2, above) * exp(-above * 1.4);
    return float4(drop > 0 ? d : b / br, max(drop, bead), clear_);
}

float3 scene(float2 px) {
    float2 p = float2((px.x - res.x * 0.5) / res.y, px.y / res.y);
    float4 a = running(p, 0.105, 34, 1), b = running(p + float2(0.047, 0), 0.071, 47, 2);
    float wiped = saturate(a.w + b.w);
    float4 still = M1.SampleLevel(S, px / res, 0);
    float2 lean = (still.rg - 128.0 / 255.0) * 2;
    float drop = still.b * saturate(1 - wiped * 1.6), deep = 0.35 + 0.65 * still.a;
    if (b.z > 0) { lean = lerp(lean, b.xy, b.z); drop = max(drop, b.z); deep = lerp(deep, 1, b.z); }
    if (a.z > 0) { lean = lerp(lean, a.xy, a.z); drop = max(drop, a.z); deep = lerp(deep, 1, a.z); }

    // misted glass: the lights bleed into it
    float mist = saturate(0.86 + 0.28 * (fbm(p * 3.1 + 4, 3) - 0.5)) * (1 - 0.92 * wiped);
    float3 clear_ = street(p, 0);
    float3 fogged = street(p, 2.2) * 0.50 + street(p, 4.2) * 0.26 + float3(0.0030, 0.0042, 0.0070);
    float3 c = lerp(clear_, fogged, mist);

    // inside a drop: the street upside down, dark towards the rim, a glint at the top
    [branch] if (drop > 0) {
        float l = saturate(length(lean));
        float2 q = float2(p.x - lean.x * 0.34, lerp(p.y, 0.47, 0.6) - lean.y * 0.40);
        float3 in_ = street(q, lerp(4.2, 1.6, saturate(deep * 1.6 - 0.6))) * 1.25 + 0.002;
        in_ *= 1 - 0.80 * pow(l, 3.5);
        in_ += street(p, 4) * 0.55 * smoothstep(0.35, 1.0, lean.y) * smoothstep(1.02, 0.80, l); // light gathers below
        in_ += 0.16 * smoothstep(0.30, 0.0, length(lean - float2(-0.30, -0.42))) * deep;
        c = lerp(c, in_, drop);
    }
    float v = length(float2(p.x * 0.62, p.y - 0.48));
    c *= 1 - 0.45 * smoothstep(0.30, 0.95, v);
    // keep the colour of the lamps: tone-map by the brightest channel
    float top = max(c.r, max(c.g, c.b)) + 1e-5;
    return srgb(c * (lerp(1 - exp(-top * 1.5), film(top.xxx * 1.2).r, 0.35) / top));
}
