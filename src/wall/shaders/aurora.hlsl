// Aurora: northern lights over a lake. The light is added up along each line of sight, through curtains that hang
// in the air: a thin wandering line on the ground plan, stretched upwards. That gives folds and rays the right
// perspective by itself.
// M0 (land): r pines, g far mountains, b snow on them, a stars.   M1: smooth repeating noise.
static const float SHORE = 0.735; // the far shore, in screen heights from the top

float4 n(float2 p, float lod) { return M1.SampleLevel(S, p, lod); }
// How far something has gone in M1, which repeats after 1: this many whole rounds by the time the clock starts again.
float2 gone(float2 rounds) { return frac(rounds * (t / LOOP)); }

float4 soft(float4 pos : SV_Position) : SV_Target {
    float2 size = ceil(res / SOFT_SCALE); float w = size.x, h = size.y;
    float2 p = float2((pos.x - w * 0.5) / h, SHORE - pos.y / h);
    float up = max(p.y, -0.02) * 1.05 + 0.055;                 // the camera looks up a little
    float3 d = normalize(float3(p.x * 1.05, up, 1.0));
    float2 bends = gone(float2(10, -5)), course = gone(float2(2, 0)), rays = gone(float2(45, 15)), gaps = gone(float2(-8, 0)) + float2(0, 0.2);
    float3 sum = 0;
    const int N = 64;
    for (int i = 0; i < N; i++) {
        float k = (i + 0.5) / N;
        float height = 1.0 + 1.35 * k * k + 0.25 * k;           // closer together near the bright lower edge
        float2 g = d.xz * (height / d.y) * 0.105;
        // detail finer than one step would show the steps, so read it that much softer
        float lod = max(0, log2(length(d.xz) / d.y * 0.105 * (2.7 * k + 0.25) / N * 512) + 0.6);
        float far = length(g);
        g += float2(0.31, 0.12);
        float2 bend = n(g * 0.50 + bends, lod - 1).rg - 0.5;
        float2 q = g + bend * 0.50;
        float line_ = 1 - abs(2 * n(q * float2(0.42, 1.05) + course, lod).b - 1);  // the curtain's course
        float sheet = pow(saturate(line_), 20);
        float ray = n(float2(q.x * 5.1 + q.y * 1.3, q.y * 4.0 - q.x) + rays, lod + 2.1).a; // rays along it
        float patchy = (0.12 + 0.88 * smoothstep(0.30, 0.66, n(g * 0.36 + gaps, lod - 1).g));
        float edge = smoothstep(0, 0.045, k);                   // a crisp hem ...
        float tail = exp(-k * (3.1 + 2.4 * ray));               // ... and a long fade above it
        float e = sheet * (0.25 + 1.5 * ray * ray) * patchy * edge * tail * exp(-far * 1.05);
        float3 c = lerp(float3(0.10, 1.0, 0.42), float3(0.12, 0.72, 0.78), smoothstep(0.08, 0.35, k));
        c = lerp(c, float3(0.62, 0.20, 0.85), smoothstep(0.30, 0.85, k));
        sum += e * c * (0.5 + 1.5 * k + 0.25);
    }
    return float4(sum * (17.0 / N) * smoothstep(-0.02, 0.03, p.y), 1);
}

float3 sky(float2 p, float4 land, float2 id) {                 // p: screen heights, y up from the shore
    float2 uv = float2(p.x * res.y / res.x + 0.5, SHORE - p.y);
    float3 a = SOFT.SampleLevel(S, uv, 0).rgb;
    float3 glow = SOFT.SampleLevel(S, uv, 4).rgb;
    float3 c = lerp(float3(0.0075, 0.019, 0.034), float3(0.0012, 0.0032, 0.0095), saturate(p.y * 1.7));
    c += glow * 0.10;
    float tw = 0.72 + 0.28 * sin(t * swing(0.6 + 1.7 * hash(id)) + 40 * hash(id + 7));
    float star = land.a * land.a * tw * smoothstep(0.0, 0.16, p.y);
    c += star * 1.5 * lerp(float3(0.72, 0.84, 1), float3(1, 0.88, 0.74), hash(id + 3)) * saturate(1 - dot(a, 0.5));
    return c + a;
}

float3 world(float2 p) {
    float2 uv = float2(p.x * res.y / res.x + 0.5, SHORE - p.y);
    float4 land = M0.SampleLevel(S, uv, 0);
    float3 c = sky(p, land, floor(uv * res / (5 * res.y / 1200)));
    float3 light = SOFT.SampleLevel(S, float2(uv.x, SHORE - 0.24), 5).rgb;
    float3 rock = float3(0.0032, 0.0066, 0.0125) + light * 0.018 + land.b * (float3(0.020, 0.034, 0.052) + light * 0.21);
    rock = lerp(rock, float3(0.007, 0.018, 0.028) + light * 0.05, saturate(1 - p.y * 11) * 0.65); // mist by the water
    c = lerp(c, rock, land.g);
    return lerp(c, float3(0.0008, 0.0014, 0.0022) + light * 0.004, land.r);
}

float3 scene(float2 px) {
    float2 p = float2((px.x - res.x * 0.5) / res.y, SHORE - px.y / res.y);
    float3 c;
    if (p.y >= 0) {
        c = world(p);
    } else {
        // the lake: the same view upside down, broken by ripples that open out towards us
        float dist = 0.03 / (0.012 - p.y);
        float2 w = float2(p.x * dist * 9, dist * 26);
        float r1 = drift(w, float2(0.10, 0.55)) - 0.5;
        float r2 = drift(w * float2(2.3, 2.6), float2(-0.14, 0.80)) - 0.5;
        float rip = (r1 + 0.6 * r2) * (0.004 + 0.055 * -p.y);
        float2 q = float2(p.x + rip * 0.35, -p.y * 0.96 + rip * 2.2);
        q.y = abs(q.y);
        c = world(q) * lerp(0.80, 0.36, saturate(-p.y * 3.4)) + float3(0.0006, 0.0022, 0.0036);
        c += 0.0045 * smoothstep(0.006, 0, -p.y);               // the waterline
    }
    float v = length(float2(p.x * 0.62, p.y - 0.18));
    c *= 1 - 0.38 * smoothstep(0.35, 1.05, v);
    return srgb(film(c * 1.25));
}
