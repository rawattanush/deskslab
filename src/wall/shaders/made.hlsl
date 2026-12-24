// Shared by the picture scenes (assets/scenes). The picture itself stays exactly as it is; each scene only moves what
// would really move: water, light, leaves, an eyelid. A scene supplies `float3 at(float2 p)`: the colour at pixel p of
// the picture. M0 is the picture; what M1 to M4 hold (masks, directions, painted parts) is up to the scene.
Texture2D M2 : register(t2);
Texture2D M3 : register(t3);
Texture2D M4 : register(t4);

float4 m1(float2 p) { return M1.SampleLevel(S, p / isz, 0); }
float4 m2(float2 p) { return M2.SampleLevel(S, p / isz, 0); }
float4 m3(float2 p) { return M3.SampleLevel(S, p / isz, 0); }
float4 m4(float2 p) { return M4.SampleLevel(S, p / isz, 0); }

// Catmull-Rom sampling: stays as crisp as the picture between its pixels
float4 sharp(Texture2D T, float2 p) {
    float2 c = floor(p - 0.5) + 0.5, f = p - c;
    float2 w0 = f * (-0.5 + f * (1 - 0.5 * f)), w1 = 1 + f * f * (-2.5 + 1.5 * f), w2 = f * (0.5 + f * (2 - 1.5 * f)), w3 = f * f * (-0.5 + 0.5 * f);
    float2 w = w1 + w2, m = (c + w2 / w) / isz, a = (c - 1) / isz, b = (c + 2) / isz;
    float4 r = T.SampleLevel(S, m, 0) * w.x * w.y + T.SampleLevel(S, float2(m.x, a.y), 0) * w.x * w0.y + T.SampleLevel(S, float2(m.x, b.y), 0) * w.x * w3.y
             + T.SampleLevel(S, float2(a.x, m.y), 0) * w0.x * w.y + T.SampleLevel(S, float2(b.x, m.y), 0) * w3.x * w.y;
    return saturate(r / (w.x * w.y + w.x * (w0.y + w3.y) + w.y * (w0.x + w3.x)));
}
float3 picc(float2 p) { return sharp(M0, p).rgb; }
// where nothing moves: the plain pixel, or a crisp enlargement on screens larger than the picture
float3 pic(float2 p) { return map.x < 0.999 ? picc(p) : M0.SampleLevel(S, p / isz, 0).rgb; }

float fbm(float2 p) { return fbm(p, 4); }

// For motion that repeats exactly every 3600 s. The clock starts again every 7200 s, and with these nothing jumps then.
// Noise that repeats every 64 cells: move it by whole multiples of ST per second.
static const float ST = 64.0 / 3600;
float lnoise(float2 p) {
    float2 i = floor(p), f = p - i; f = f * f * f * (f * (f * 6 - 15) + 10); float2 a = i - 64 * floor(i / 64), b = a + 1; b -= 64 * step(64, b);
    return lerp(lerp(hash(a), hash(float2(b.x, a.y)), f.x), lerp(hash(float2(a.x, b.y)), hash(b), f.x), f.y);
}
float osc(float n, float ph) { return sin(TAU * frac(t * n / 3600) + ph); } // a swing that comes n times an hour; n is a whole number

// the web of light that waves throw on what is under them: thin bright lines, 0..1
float caustic(float2 p, float speed) {
    float2 q = mul(float2x2(0.8, 0.6, -0.6, 0.8), p), r = mul(float2x2(0.35, -0.94, 0.94, 0.35), p);
    float2 w = float2(noise(p * 0.7 + t * speed * 0.5), noise(p * 0.7 + 31 - t * speed * 0.4)) * 1.3;
    float a = noise(q + w + float2(t * speed, 0)), b = noise(r - w + float2(0, t * speed * 0.8) + 11);
    return pow(saturate(1 - 2.6 * abs(a - b)), 7);
}
// light running along lines: q holds two pairs of quarter-phase patterns (0.5 = nothing), periods in seconds
float run(float4 q, float per1, float per2) {
    q = (q - 128.0 / 255.0) * 2;
    float a = t * TAU / per1, b = t * TAU / per2;
    return q.x * cos(a) + q.y * sin(a) + q.z * cos(b) + q.w * sin(b);
}
// small things carried by the wind, one per cell at most, tumbling as they go
float3 petals(float3 c, float2 p, float cell, float2 wind, float size, float seed, float soft, float3 dark, float3 light) {
    float2 q = p - wind * t; float2 id = floor(q / cell);
    if (hash(id + seed) > 0.34) return c;
    float h1 = hash(id + seed + 5.3), h2 = hash(id * 1.7 + seed + 3.1), h3 = hash(id * 2.3 + seed + 7.7);
    float2 o = (q / cell - id - 0.5) * cell - (float2(h2, h3) - 0.5) * cell * 0.4;
    o.x += sin(t * (0.6 + h2) + h3 * 6.3) * cell * 0.12;
    float a = t * (0.5 + h3) + h2 * 6.3, s = sin(a), k = cos(a);
    o = float2(o.x * k - o.y * s, o.x * s + o.y * k);
    float w = 0.35 + 0.65 * abs(cos(t * (0.9 + h2 * 0.8) + h1 * 40)); // turning edge-on and back
    float d = length(o / float2(size, size * 0.62 * w)) + 0.25 * o.x / size;
    return lerp(c, lerp(dark, light, w), smoothstep(1, 1 - soft, d) * 0.9);
}

// ---- eyelids, glances, small turns, things that happen now and then
float ramp(float a, float b, float x) { return smoothstep(a, b, x); }
float h1(float n) { return frac(sin(n * 127.1 + 3.7) * 43758.5453); }
// one blink that starts at x = 0: shuts in `a` s, rests `h` s, opens in `o` s
float lidp(float x, float a, float h, float o) { return x < 0 ? 0 : ramp(0, a, x) * (1 - ramp(a + h, a + h + o, x)); }
// now and then: about every P seconds, never regular, sometimes twice in a row
float blinks(float id, float P) {
    float k = floor(t / P + h1(id)), x = (t / P + h1(id) - k) * P - h1(id * 7.3 + k) * (P - 1.6), s = h1(id * 3.1 + k * 1.7);
    float slow = s > 0.78 ? 2.6 : 1; // a slow, contented one
    float L = lidp(x, 0.13 * slow, 0.07 * slow, 0.21 * slow);
    return s < 0.2 ? max(L, lidp(x - 0.5, 0.12, 0.05, 0.2)) : L;
}
// c: colour with the eye open. q: place in the picture. L: how far shut
float3 lids(float3 c, float2 q, float L, float3 ink, float T) {
    float4 lid = m1(q); float2 e = m2(q).gb;
    if (L < 0.004 || e.x + e.y < 0.004) return c;
    float hh = m2(q).a * 255 / 2, s = L * (hh + 1.5) - lid.a * hh; // px behind the edge of the lid
    c = lerp(c, lid.rgb, e.y * ramp(0.1, 0.65, L));                     // the drawn rim of the open eye fades away
    c = lerp(c, lid.rgb, saturate(s) * e.x);
    float w = lerp(T, T * 0.62, L);
    return lerp(c, ink, saturate(s) * (1 - smoothstep(w - 1, w + 1, s)) * e.x * smoothstep(2, 9, hh)); // the lash line, running out at the corners
}
// turn a part of the picture around a point: full strength along the line a-b, fading out over r0..r1 px
float2 turn(float2 p, float2 piv, float2 a, float2 b, float r0, float r1, float ang) {
    float2 ab = b - a; float k = saturate(dot(p - a, ab) / dot(ab, ab)), w = 1 - smoothstep(r0, r1, length(p - a - ab * k)); float2 v = p - piv;
    return -ang * w * float2(-v.y, v.x);
}
// a glance: to v at time a, back at time b (eyes jump, they do not glide)
float2 glance(float x, float a, float b, float2 v) { return v * (smoothstep(a, a + 0.14, x) - smoothstep(b, b + 0.14, x)); }
float2 push(float2 p, float2 at, float r0, float r1, float2 v) { return -v * (1 - smoothstep(r0, r1, length(p - at))); }
float wag(float x, float len) { return x < 0 || x > len ? 0 : sin(x * 23) * sin(3.14159 * x / len); } // a quick flick

float3 at(float2 p);
float3 scene(float2 px) { return at(px * map.xy + map.zw); }
