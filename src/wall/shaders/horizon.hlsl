// Horizon: turns the gas of the traced disk (see horizon.rs)
cbuffer C : register(b0) {
    float ta, tb, wa, wb;
    float oa, ob, omega, mu;
    float zmin, zscale, zk, rmax;
    int2 o1; int2 pad2;
};
Texture2D<float3> T_base : register(t0);
Texture2D<float3> T_s0 : register(t1);
Texture2D<float2> T_c0 : register(t2);
Texture2D<float3> T_s1 : register(t3);
Texture2D<float2> T_c1 : register(t4);
Texture2D<float2> T_gas : register(t5);
SamplerState S : register(s0);

float4 vs(uint id : SV_VertexID) : SV_Position {
    float2 p = float2((id << 1) & 2, id & 2);
    return float4(p * float2(2, -2) + float2(-1, 1), 0, 1);
}

float wrapd(float d) { return d - round(d); }

// where the gas at radius r, angle phi (turns) has been carried by Keplerian rotation, for both generations
struct G { float ua, ub, v; float2 dx, dy; };
G where_(float r, float phi) {
    G g;
    r = max(r, 1.0);
    float om = omega * pow(3.0 / r, 1.5) * 0.15915494;
    g.v = (sqrt(r) * zk - zmin) * zscale;
    g.ua = phi - om * ta + oa;
    g.ub = phi - om * tb + ob;
    g.dx = float2(wrapd(ddx(g.ua)), ddx(g.v));
    g.dy = float2(wrapd(ddy(g.ua)), ddy(g.v));
    return g;
}
float gas(G g) {
    float a = T_gas.SampleGrad(S, float2(g.ua, g.v), g.dx, g.dy).r;
    float b = T_gas.SampleGrad(S, float2(g.ub, g.v), g.dx, g.dy).g;
    return max(0.0, (wa * a + wb * b - mu) * rsqrt(wa * wa + wb * wb) + mu);
}

float3 tmenc(float3 x) {
    float3 t = 1.0 - exp(-max(x, 0.0));
    return t <= 0.0031308 ? 12.92 * t : 1.055 * pow(max(t, 1e-8), 1.0 / 2.4) - 0.055;
}

float4 ps(float4 pos : SV_Position) : SV_Target {
    int3 p = int3(pos.xy, 0);
    int3 q = int3(int2(pos.xy) - o1, 0); // the lensed image's own box (out of range loads read 0)
    float3 b = T_base.Load(p);
    float2 c0 = T_c0.Load(p);
    float2 c1 = T_c1.Load(q);
    float r0 = c0.x * rmax, r1 = c1.x * rmax;
    G w0 = where_(r0, c0.y);
    G w1 = where_(r1, c1.y);
    [branch] if (max(b.r, max(b.g, b.b)) <= 0 && r0 <= 0 && r1 <= 0) return 0;
    float3 e = b;
    [branch] if (r0 > 0) e += T_s0.Load(p) * gas(w0);
    [branch] if (r1 > 0) e += T_s1.Load(q) * gas(w1);
    float3 c = tmenc(e);
    float a = saturate(max(c.r, max(c.g, c.b)));
    return float4(min(c, a), a);
}
