// Swell: slow folds, like sheets of paper sliding over each other, printed as halftone. Every dot asks how much light
// falls on the fold at its centre, so the dots stay round and crisp at any size.
static const float PITCH = 1.0 / 104.0; // rows of dots per screen height

// x: light 0..1, y: which fold, z: distance behind the fold's edge
float3 fold(float2 p) {
    float2 q = mul(float2x2(0.906, 0.423, -0.423, 0.906), p);
    float drift = t * 0.011;
    float bend = (noise(q * float2(0.85, 0.7) + float2(drift, 3.1)) - 0.5) * 1.15
               + (noise(q * float2(2.1, 1.3) + float2(7.7, -drift * 1.6)) - 0.5) * 0.34;
    float s = q.y * 2.15 + bend + drift * 0.9;
    float f = frac(s), id = floor(s);
    float wave = 0.5 + 0.5 * sin(q.x * 2.1 + id * 2.4 + bend * 3.0 + drift * 5);
    float light = pow(f, 2.6) * (0.16 + 0.74 * wave * wave);
    return float3(light, id, 1 - f);
}

float3 scene(float2 px) {
    float2 p = float2((px.x - res.x * 0.5) / res.y, px.y / res.y);
    float2 g = p / float2(PITCH, PITCH * 0.8660254);
    float3 ink = float3(9, 9, 10) / 255, ink2 = float3(15, 15, 17) / 255;
    float3 paper = float3(240, 236, 229) / 255, accent = float3(255, 92, 56) / 255;
    float3 here = fold(p);
    float3 c = lerp(ink, ink2, here.x);
    float aa = 0.75 / (res.y * PITCH);
    // dots from the nearest two rows can reach this pixel
    float row = floor(g.y);
    for (int k = 0; k < 2; k++) {
        float r = row + k, odd = 0.5 * fmod(abs(r), 2);
        float2 id = float2(round(g.x - odd) + odd, r);
        float2 at = id * float2(PITCH, PITCH * 0.8660254);
        float3 f = fold(at);
        float rad = 0.515 * sqrt(saturate(f.x));
        float d = length(p - at) / PITCH;
        float hot = step(0.5, frac(f.y / 3 + 0.17) * step(frac(f.y / 3 + 0.17), 0.6));
        float3 col = lerp(paper * 0.92, accent, hot) * (0.42 + 0.58 * smoothstep(0, 0.45, f.x));
        c = lerp(c, col, saturate((rad - d) / aa + 0.5) * smoothstep(0.02, 0.05, rad));
    }
    return c * (1 - 0.35 * smoothstep(0.55, 1.15, length(float2(p.x * 0.8, p.y - 0.5))));
}
