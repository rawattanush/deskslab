// LOW TIDE. Every wave is one instance: it comes in as a swell, breaks, runs up the sand, stops, slides back and thins out.
// M1 the picture without foam (a: 0 on rocks), M2 the picture's foam laid straight along the shore, M3 ripples and palm shade
static const float4 TR = float4(731.790, 87.285, -25.770, -8.511);

static const float WT = 9, WN = 400, WC = 92;                   // seconds between waves, px/s coming in
float shoreY(float x) { float X = x / 960 - 1; return TR.x + X * (TR.y + X * (TR.z + X * TR.w)); }
float4 foamTex(float x, float q) { return M2.SampleLevel(S, float2((x + 106) / 2132, clamp(q + 470.5, 1, 638) / 640), 0); }
float ripples(float2 p) { return (M3.SampleLevel(S, p / isz, 0).r * 255 - 100) / 510; }
float tnoise(float2 p) { return M3.SampleLevel(S, frac(p / 64), 0).b; } // the same kind of noise, looked up instead of worked out
float web2(float2 p, float2 w, float n) { // the net of light under small waves
    float2 q = mul(float2x2(0.8, 0.6, -0.6, 0.8), p), r = mul(float2x2(0.35, -0.94, 0.94, 0.35), p);
    return pow(saturate(1 - 2.6 * abs(tnoise(q + w + float2(t * ST * n, 0)) - tnoise(r - w + float2(0, t * ST * n) + 11))), 7);
}
// a palm seen from above, and its shadow: the whole crown leans with the breeze, each frond a little on its own
float2 palm(float2 p, float2 c, float r, float ph, float amp) {
    float2 q = p - c; float l = length(q) / r, k = l * smoothstep(1.12, 0.9, l); if (k <= 0) return 0;
    float th = atan2(q.y, q.x), g = 0.45 + 0.9 * lnoise(float2(t * ST * 7, ph * 3.1));
    float a = osc(476, ph) + 0.45 * osc(785, ph * 2 + 1.3) + 0.4 * osc(1089, th * 3 + ph) + 0.25 * osc(1490, ph * 1.7 - th * 5);
    return k * g * amp * (float2(-q.y, q.x) / (length(q) + 1) * a + float2(0.6, -0.5) * osc(350, ph));
}
float3 at(float2 p) {
    float ty = shoreY(p.x), v = p.y - ty;               // v: px up the beach from the mean waterline, negative at sea
    if (v > 175) {                                      // dry sand, plants and palms
        float2 d = palm(p, float2(308, 1076), 178, 0.4, 3.6) + palm(p, float2(922, 1152), 168, 2.1, 3.6) + palm(p, float2(1520, 1150), 172, 4.0, 3.6);
        float2 e = 0;
        if (v < 420) e = palm(p, float2(790, 830), 330, 2.1, 3.4) * smoothstep(985, 915, p.y) + palm(p, float2(1330, 915), 265, 4.0, 3.4) * smoothstep(1030, 960, p.y) + palm(p, float2(187, 850), 270, 0.4, 3.4) * smoothstep(960, 890, p.y);
        d += e; return any(d != 0) ? picc(p + d) : pic(p);
    }
    // ---- what each wave does here
    float foam = 0, tone = 0, wet = 0, film = 0, swell = 0, slope = 0, lead = 0; float2 push = 0;
    float K = floor((t + 12.5) / WT);
    if (v > -900) [unroll] for (int i = 0; i < 4; i++) {
        float kr = K - i, k = kr - WN * floor(kr / WN), h1 = hash(float2(k, 3.7)), h2 = hash(float2(k, 9.1)), h3 = hash(float2(k, 17.3));
        float tw = t - kr * WT; [branch] if (tw < 16 && v - tw * WC < 400) {     // else this wave is long gone, or still far out
        float al = tnoise(float2(p.x / 430 + k * 7.3, k)), al2 = tnoise(float2(p.x / 170 + k * 3.1, k + 40));
        float ta = t - kr * WT - (h1 - 0.5) * 1.6 - (al - 0.5) * 2.2;          // time since this wave met the beach, here
        float up = (62 + 62 * h2) * (0.62 + 0.55 * al + 0.35 * al2);          // how far it will run up
        float tu = 2 * up / WC, td = max(ta - tu, 0);                         // it slows to a stop, then slides back
        float f = ta < 0 ? ta * WC : ta < tu ? WC * ta - 0.5 * WC / tu * ta * ta : up - 6.5 * td * td;
        f = ta > tu ? max(f, -70 - 25 * al2) : f;
        bool flip = h3 > 0.5; float x = (flip ? 1920 - p.x : p.x) + (h1 - 0.5) * 110;    // a different stretch of foam each time
        float D = max(f, 0) + min(f, 0) * step(tu, ta);                       // how far the water itself has been carried
        float q = v - D; [unroll] for (int s = 0; s < 3; s++) q = v - smoothstep(-230, 0, q) * D;
        float4 F = foamTex(x, q); float e = 256 * lerp((F.a - 0.5) * 0.8, (F.b - 0.5) * 0.9, smoothstep(-1.5, 0.7, ta));
        float rag = saturate(0.4 - ta); float2 rp = float2(p.x, q - min(ta, 0) * WC); float ahead = q - e - min(ta, 0) * WC; [branch] if (rag > 0 && abs(ahead) < 20) ahead += rag * (15 * (tnoise(rp / 17 + float2(k * 9, ta * 0.9)) - 0.5) + 8 * (tnoise(rp / 6.5 + float2(k * 5, ta * 1.6)) - 0.5));                                // > 0: the wave has not got here yet
        float age = ta + max(e - q, 0) / WC;
        // the swell before it breaks: a smooth ridge catching the light
        float far = smoothstep(-900, -520, v), z = (v - e * 0.4 - ta * WC) / 46;
        if (ta < 0.6) { float r = exp(-z * z) * far * smoothstep(0.6, -0.8, ta); swell += r; slope += -z * r; }
        push.y += 10 * exp(-0.5 * z * z) * step(ta, 2);
        // foam: solid where it has just broken, then lace, then a few threads
        float brk = -330 + 150 * (tnoise(float2(p.x / 210 + k * 5, k * 1.3)) - 0.5);
        [branch] if (ahead < 6 && age < 14 && q > brk - 50) {
            float th = -0.30 + 0.62 * (1 - exp(-age / 0.7)) + 0.062 * age + 0.30 * (tnoise(float2(x / 95, q / 60 + k * 4)) - 0.5);
            float a = smoothstep(th, th + 0.46, F.r) * smoothstep(brk - 50, brk + 45, q) * smoothstep(5, -3, ahead);
            a *= smoothstep(14, 8.5, age) * (1 - 0.8 * smoothstep(2.5, 6.5, td) * smoothstep(-60, 0, q - e));
            if (a > foam) tone = 0.55 * F.r + 0.45 * F.g + 0.55 * (foamTex(x, q - 3).r - foamTex(x, q + 3).r) + 0.18 * saturate(0.8 - age); foam = 1 - (1 - foam) * (1 - a);
        }
        lead += exp(-max(ahead, 0) / 7) * step(0, ahead) * step(-3.4, ta) * step(ta, tu + 0.8) * smoothstep(brk, brk + 60, q);
        // the sheet of water on the sand, and the wet sand it leaves
        if (ta > -0.5) {
            film = max(film, smoothstep(3, -4, ahead) * smoothstep(0, 1, ta + 0.5) * smoothstep(8.5, 5, ta));
            float top = up + e - v, since = ta - tu - sqrt(max(top, 0) / 6.5);
            wet = max(wet, smoothstep(-5, 7, top) * step(0, ta) * smoothstep(3, -4, min(ahead, 0) == 0 && ta < tu ? ahead : -9) * exp(-max(since, 0) / 7.5) * smoothstep(14, 8, ta));
        } }
    }
    // ---- the water: small waves bend what is seen through them and gather the light
    float sea = saturate(-v / 60 + 0.2), H = 0; float2 g = 0;
    float2 w0 = float2(tnoise(p / 190 + float2(t * ST * 2, 0)), tnoise(p / 190 + float2(40, t * ST * 2))) * 2 - 1, w1 = float2(tnoise(p / 75 + 7), tnoise(p / 75 + float2(9, -t * ST * 3))) * 2 - 1;
    float2 dir[5] = { float2(0.10, 0.995), float2(-0.27, 0.963), float2(0.36, 0.933), float2(-0.48, 0.877), float2(0.62, 0.785) };
    float len[5] = { 236, 149, 103, 67, 47 }, per[5] = { 515, 648, 779, 966, 1153 };
    [unroll] for (int j = 0; j < 5; j++) {              // small waves in deep water: the longer, the faster; their crests are never straight
        float kk = TAU / len[j], ph = dot(dir[j], p + w0 * 85 + w1 * 26) * kk - TAU * frac(t * per[j] / 3600) + j * 1.9;
        float am = smoothstep(0.25, 0.75, tnoise(p / (len[j] * 2.1) + j * 9 - float2(0, t * ST * 3))) * 1.3; g += dir[j] * cos(ph) * am; H += sin(ph) * am * 0.6;
    }
    float open = M1.SampleLevel(S, p / isz, 0).a;       // 0 on the rocks: they stand still
    float2 bend = (g * 0.85 + push * 0.35) * sea * open;
    float3 c = v > 30 ? sharp(M1, p + (palm(p, float2(790, 830), 330, 2.1, 3.4) + palm(p, float2(1330, 915), 265, 4.0, 3.4) + palm(p, float2(187, 850), 270, 0.4, 3.4))).rgb : sharp(M1, p + bend).rgb;
    [branch] if (sea > 0) {
        // the fine ripples travel towards the beach, each lot fading in and out
        float A = t / 6, B = A + 0.5; float2 fl = float2(0.10, 1) * 84;
        float2 oa = float2(hash(float2(fmod(floor(A), 600), 1)), hash(float2(fmod(floor(A), 600), 2))) * 60 - 30, ob = float2(hash(float2(fmod(floor(B), 600), 3)), hash(float2(fmod(floor(B), 600), 4))) * 60 - 30;
        float wa = 1 - abs(2 * frac(A) - 1), wb = 1 - wa;
        float r = (wa * ripples(p + bend + oa - fl * (frac(A) - 0.5)) + wb * ripples(p + bend + ob - fl * (frac(B) - 0.5))) / sqrt(wa * wa + wb * wb);
        c += sea * open * r * (0.85 + 0.35 * H * 0.4) * float3(1.05, 0.95, 0.92);
        c *= 1 + sea * open * (0.017 * H + 0.07 * swell + 0.10 * slope);
        float web = smoothstep(-330, -170, v) * smoothstep(-15, -90, v); [branch] if (web > 0) c += web * open * float3(0.9, 1, 0.8) * (0.05 * web2((p + w0 * 10) / 24, w1 * 0.9, 18) + 0.03 * web2((p - w1 * 8) / 15, w0.yx * 1.6 + w1, 23) - 0.007); // light net on the shallow bottom
        c += sea * open * 0.05 * saturate(swell) * float3(0.5, 1, 0.9);
    }
    float sh = M3.SampleLevel(S, p / isz, 0).g; float sand = smoothstep(-70, 10, v);
    wet = max(wet, film) * sand; float3 cw = c * lerp(float3(0.70, 0.68, 0.70), float3(0.86, 0.87, 0.90), sh);
    c = lerp(c, cw, wet * 0.85); c = lerp(c, c * float3(0.90, 1.0, 1.0) + float3(0.015, 0.035, 0.04), film * sand);
    c *= 1 - 0.09 * saturate(lead) * (1 - foam);
    float3 white = lerp(float3(0.70, 0.85, 0.87), float3(1.0, 0.995, 0.975), smoothstep(0.22, 0.88, tone)) * lerp(1, float3(0.62, 0.74, 0.84), sh);
    return lerp(c, white, foam * 0.94 * open);
}
