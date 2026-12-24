//! "Horizon": a black hole, traced for real.
//!
//! A Schwarzschild black hole seen almost edge-on. Light is followed backwards through curved space once per
//! screen size (on all processor cores, then kept on disk): the thin disk of gas bends over and under the shadow,
//! a photon ring hugs it, and the stars behind are drawn out into arcs. For every pixel the trace records which
//! point of the disk it sees (radius and angle) in each image. A small pixel shader then turns the gas at Keplerian
//! speed, fast inside and slow outside, so the bent arcs flow exactly with the disk.

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::image::{q8, Img};
use super::noise::{fbm, hash3, unit, Rng};

pub const CACHE_VER: u32 = 1;
pub const RMAX: f32 = 32.0; // radii are stored as r / RMAX in 16 bits
const D_CAM: f64 = 44.0; // camera distance (units of the Schwarzschild radius: horizon r = 1)
const ELEV: f64 = 0.085; // camera height above the disk plane (rad): just above the gas
const ROLL: f64 = -0.16; // camera roll (rad): the disk sweeps up the frame on a diagonal
const FOV_K: f64 = 0.40; // tangent extent of one screen height
const R_IN: f64 = 1.75; // inner edge, as for a fast-spinning hole (its disk reaches nearly to the horizon)
const R_OUT: f64 = 26.0;
pub const GLOW_KEYS: [(f64, f32, bool); 3] = [(0.0, 0.9, false), (7.0, 0.68, true), (14.0, 0.9, true)];
// the flow
pub const OMEGA0: f32 = 0.45; // angular speed at the inner edge (rad/s); Keplerian ~ r^-1.5 outward
const FLOW_T: f64 = 14.0; // life of one texture generation before it is cross-faded out
pub const NW: usize = 1024; // gas texture: angle x radius, two independent channels (generations A, B)
pub const NH: usize = 2048;
pub const ZK: f32 = 16.0; // radial frequency of the gas striations (texture v = sqrt(r) * ZK)

#[derive(Clone, Copy)]
pub struct Geo {
    pub w: usize,
    pub h: usize,
    hf: f32,
    pub cx: f32, // the black hole's centre on screen (pixels)
    pub cy: f32,
}

impl Geo {
    pub fn new(w: usize, h: usize) -> Self {
        let hf = h as f32;
        Self { w, h, hf, cx: 0.63 * w as f32, cy: 0.45 * hf }
    }
    fn pix(&self) -> f64 {
        FOV_K / self.h as f64
    }
}

fn sstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn sstepf(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn tm(x: f32) -> f32 {
    1.0 - (-x.max(0.0)).exp()
}
fn enc(x: f32) -> f32 {
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}
pub fn zmin() -> f32 {
    (R_IN as f32).sqrt() * ZK - 0.5
}
pub fn zscale() -> f32 {
    1.0 / ((R_OUT as f32).sqrt() * ZK + 0.5 - zmin())
}

fn f16(v: f32) -> u16 {
    let b = v.to_bits();
    let s = (b >> 16) & 0x8000;
    let e = ((b >> 23) & 0xff) as i32 - 112;
    let m = b & 0x7f_ffff;
    if e <= 0 {
        return s as u16;
    }
    if e >= 31 {
        return (s | 0x7bff) as u16;
    }
    ((s | ((e as u32) << 10)) + ((m + 0x1000) >> 13)) as u16
}
/// f16 -> packed R11G11B10_FLOAT (no sign; rounded), and back
fn p11(h: u16) -> u32 {
    if h & 0x8000 != 0 {
        0
    } else {
        ((h.min(0x7BFF) as u32 + 8) >> 4).min(0x7BF)
    }
}
fn p10(h: u16) -> u32 {
    if h & 0x8000 != 0 {
        0
    } else {
        ((h.min(0x7BFF) as u32 + 16) >> 5).min(0x3DF)
    }
}
fn pack3(c: &[u16]) -> u32 {
    p11(c[0]) | p11(c[1]) << 11 | p10(c[2]) << 22
}
fn unpack3(v: u32) -> [f32; 3] {
    [f16f(((v & 0x7FF) << 4) as u16), f16f((((v >> 11) & 0x7FF) << 4) as u16), f16f(((v >> 22) << 5) as u16)]
}
fn f16f(h: u16) -> f32 {
    let s = ((h & 0x8000) as u32) << 16;
    let e = ((h >> 10) & 0x1f) as u32;
    let m = (h & 0x3ff) as u32;
    if e == 0 {
        return f32::from_bits(s);
    }
    f32::from_bits(s | ((e + 112) << 23) | (m << 13))
}

#[derive(Clone, Copy)]
struct V(f64, f64, f64);
impl V {
    fn add(self, o: V) -> V {
        V(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }
    fn sub(self, o: V) -> V {
        V(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
    fn mul(self, k: f64) -> V {
        V(self.0 * k, self.1 * k, self.2 * k)
    }
    fn dot(self, o: V) -> f64 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    fn cross(self, o: V) -> V {
        V(self.1 * o.2 - self.2 * o.1, self.2 * o.0 - self.0 * o.2, self.0 * o.1 - self.1 * o.0)
    }
    fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    fn norm(self) -> V {
        self.mul(1.0 / self.len())
    }
}

struct Cam {
    pos: V,
    f: V,
    r: V,
    u: V,
}

fn camera() -> Cam {
    let pos = V(0.0, D_CAM * ELEV.sin(), -D_CAM * ELEV.cos());
    let f = pos.mul(-1.0).norm();
    let r0 = V(0.0, 1.0, 0.0).cross(f).norm();
    let u0 = f.cross(r0);
    let (c, s) = (ROLL.cos(), ROLL.sin());
    Cam { pos, f, r: r0.mul(c).add(u0.mul(s)), u: u0.mul(c).sub(r0.mul(s)) }
}

/// The disk's gas: ringlets long along the orbit and thin across it, with darker lanes. Indexed by
/// (angle in turns, radius mapped through sqrt), periodic in angle. Two independent channels.
fn gas_texture() -> (Vec<u8>, f32) {
    let mut px = vec![0u8; NW * NH * 2];
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let rows = NH.div_ceil(n);
    let (z0, zs) = (zmin(), zscale());
    std::thread::scope(|s| {
        for (ci, chunk) in px.chunks_mut(rows * NW * 2).enumerate() {
            s.spawn(move || {
                for (ri, row) in chunk.chunks_mut(NW * 2).enumerate() {
                    let y = ci * rows + ri;
                    let z = z0 + (y as f32 + 0.5) / NH as f32 / zs;
                    for x in 0..NW {
                        let phi = (x as f32 + 0.5) / NW as f32 * TAU;
                        let (cs, sn) = (phi.cos(), phi.sin());
                        for ch in 0..2u32 {
                            let sd = 100 * ch;
                            let lane = sstepf(0.3, 0.7, fbm(cs * 0.8 + 3.0, sn * 0.8, z * 0.12, 3, 40 + sd));
                            // each filament is a contour of a gently wandering radius
                            let hz = z + 1.6 * fbm(cs * 1.3, sn * 1.3, z * 0.3, 3, 7 + sd);
                            let line = |k: f32, p: i32, seed: u32| {
                                let q = hz * k;
                                let t = 1.0 - (2.0 * q.fract() - 1.0).abs();
                                t.powi(p) * (0.35 + 0.65 * unit(hash3(q.floor() as i32, 0, 0, seed)))
                            };
                            let fil = 0.75 * line(1.05, 3, 11 + sd) + 0.45 * line(2.6, 4, 13 + sd);
                            let knot = sstepf(0.6, 0.8, fbm(cs * 5.0 + 9.0, sn * 5.0, z * 0.8, 3, 70 + sd));
                            let v = (0.1 + fil) * (0.3 + 0.9 * lane) + 0.55 * knot * lane;
                            row[x * 2 + ch as usize] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                        }
                    }
                }
            });
        }
    });
    let mu = px.iter().map(|&v| v as f64).sum::<f64>() / px.len() as f64 / 255.0;
    (px, mu as f32)
}

/// Where the two texture generations are at time t (the shader gets the same numbers).
#[derive(Clone, Copy)]
pub struct Flow {
    pub ta: f32,
    pub tb: f32,
    pub wa: f32,
    pub wb: f32,
    pub oa: f32,
    pub ob: f32,
}

pub fn flow(t: f64) -> Flow {
    let ta = t.rem_euclid(FLOW_T);
    let tb = (t + FLOW_T / 2.0).rem_euclid(FLOW_T);
    let wa = 1.0 - (2.0 * ta / FLOW_T - 1.0).abs();
    let ca = (t / FLOW_T).floor();
    let cb = ((t + FLOW_T / 2.0) / FLOW_T).floor();
    Flow {
        ta: ta as f32,
        tb: tb as f32,
        wa: wa as f32,
        wb: (1.0 - wa) as f32,
        oa: (ca * 0.37).rem_euclid(1.0) as f32,
        ob: (cb * 0.37 + 0.5).rem_euclid(1.0) as f32,
    }
}

fn nsample(n: &[u8], ch: usize, u: f32, v: f32) -> f32 {
    let x = u.rem_euclid(1.0) * NW as f32 - 0.5;
    let y = (v * NH as f32 - 0.5).clamp(0.0, (NH - 1) as f32);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let xa = (x0 as i32).rem_euclid(NW as i32) as usize;
    let xb = (xa + 1) % NW;
    let (ya, yb) = (y0 as usize, (y0 as usize + 1).min(NH - 1));
    let at = |xx: usize, yy: usize| n[(yy * NW + xx) * 2 + ch] as f32 / 255.0;
    (at(xa, ya) * (1.0 - fx) + at(xb, ya) * fx) * (1.0 - fy) + (at(xa, yb) * (1.0 - fx) + at(xb, yb) * fx) * fy
}

/// The shader's gas lookup, on the CPU (for the still).
fn flow_tex(n: &[u8], mu: f32, f: &Flow, r: f32, phi: f32) -> f32 {
    let r = r.max(1.0);
    let om = OMEGA0 * (3.0 / r).powf(1.5) / TAU;
    let v = (r.sqrt() * ZK - zmin()) * zscale();
    let a = nsample(n, 0, phi - om * f.ta + f.oa, v);
    let b = nsample(n, 1, phi - om * f.tb + f.ob, v);
    ((f.wa * a + f.wb * b - mu) / (f.wa * f.wa + f.wb * f.wb).sqrt() + mu).max(0.0)
}

// ---- the sky behind the hole

fn star_layer(d: V, cell: f64, p: f32, sig: f64, bmax: f32, seed: u32) -> [f32; 3] {
    let q = d.mul(1.0 / cell);
    let (i, j, k) = (q.0.floor() as i32, q.1.floor() as i32, q.2.floor() as i32);
    let h = hash3(i, j, k, seed);
    if unit(h) > p {
        return [0.0; 3];
    }
    let h2 = hash3(i, j, k, seed ^ 0xA5A5_A5A5);
    let h3 = hash3(i, j, k, seed ^ 0x5A5A_1234);
    let s = V(
        i as f64 + 0.25 + 0.5 * unit(h2) as f64,
        j as f64 + 0.25 + 0.5 * unit(h2.rotate_left(11)) as f64,
        k as f64 + 0.25 + 0.5 * unit(h2.rotate_left(22)) as f64,
    );
    let s = s.norm().mul(q.len());
    let x = s.sub(q).len() * cell / sig;
    if x > 4.0 {
        return [0.0; 3];
    }
    let b = bmax * (0.03 + 0.97 * unit(h3).powi(4)) * (-(x * x) as f32 * 0.5).exp();
    let t = unit(h3.rotate_left(7));
    let tint = if t < 0.5 { [1.0, 0.86 + 0.2 * t, 0.7 + 0.5 * t] } else { [0.85 + 0.3 * (1.0 - t), 0.9, 1.0] };
    [b * tint[0], b * tint[1], b * tint[2]]
}

fn sky(d: V, pix: f64) -> [f32; 3] {
    let mut c = [0.0f32; 3];
    let n = V(0.30, 0.93, -0.12).norm();
    let lat = d.dot(n) as f32;
    let band = (-(lat / 0.16).powi(2)).exp();
    if band > 0.01 {
        let (x, y, z) = (d.0 as f32 * 4.5, d.1 as f32 * 4.5, d.2 as f32 * 4.5);
        let cloud = fbm(x, y, z, 5, 11);
        let dust = sstepf(0.44, 0.64, fbm(x * 2.2 + 7.0, y * 2.2, z * 2.2, 4, 23));
        let core = (-(lat / 0.06).powi(2)).exp();
        let v = band * (0.25 + 1.1 * sstepf(0.3, 0.75, cloud)) * (1.0 - 0.8 * dust * core.max(0.35)) * 0.0045;
        c = [v * (0.8 + 0.35 * core), v * (0.82 + 0.12 * core), v * (1.0 - 0.2 * core)];
    }
    for s in [
        star_layer(d, 0.034, 0.16, 0.9 * pix, 2.2, 1),
        star_layer(d, 0.011, 0.13, 0.7 * pix, 0.55, 2),
        star_layer(d, 0.0055, 0.05 + 0.35 * band, 0.6 * pix, 0.14, 3),
    ] {
        for k in 0..3 {
            c[k] += s[k];
        }
    }
    c
}

// ---- the disk

fn ramp(h: f32) -> [f32; 3] {
    const S: [(f32, [f32; 3]); 7] = [
        (0.0, [0.0, 0.0, 0.0]),
        (0.3, [0.5, 0.14, 0.03]),
        (0.5, [0.95, 0.32, 0.05]),
        (0.7, [1.0, 0.5, 0.12]),
        (0.9, [1.0, 0.68, 0.3]),
        (1.1, [1.0, 0.86, 0.6]),
        (1.35, [1.0, 0.97, 0.92]),
    ];
    if h <= 0.0 {
        return S[0].1;
    }
    for w in S.windows(2) {
        if h <= w[1].0 {
            let t = (h - w[0].0) / (w[1].0 - w[0].0);
            return [0, 1, 2].map(|c| w[0].1[c] + (w[1].1[c] - w[0].1[c]) * t);
        }
    }
    S[S.len() - 1].1
}

/// One image of the disk seen by a ray: the light it can carry (times the gas texture) and where it lands.
#[derive(Clone, Copy, Default)]
struct Slot {
    w: [f32; 3],
    r: f32,
    c: f32, // cos/sin of the angle (summed over samples for a circular mean)
    s: f32,
    n: f32,
}

#[derive(Clone, Copy, Default)]
struct Hit {
    eb: [f32; 3], // steady light (floor of the disk + higher-order images)
    slots: [Slot; 2],
    trans: f32,
    sky: [f32; 3],
}

fn shade_disk(c: V, r: f64, ray: V, idx: usize, mu: f32, h: &mut Hit) {
    let inner = sstep(R_IN, R_IN + 0.35, r) as f32;
    let outer = 1.0 - sstep(R_OUT * 0.28, R_OUT, r) as f32;
    let alpha = (inner * (0.97 - 0.45 * sstep(6.0, R_OUT, r) as f32) * outer.sqrt()).clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    // Doppler + gravitational shift (softened: the cinematic look keeps both sides readable)
    let beta = (0.5 / (r - 1.0).max(0.3)).sqrt().min(0.7);
    let gamma = 1.0 / (1.0 - beta * beta).sqrt();
    let t = V(-c.2, 0.0, c.0).mul(1.0 / r);
    let cos = t.dot(ray.norm().mul(-1.0));
    let g = (1.0 / (gamma * (1.0 - beta * cos))) * (1.0 - 1.0 / r).sqrt() / (1.0 - 1.0 / D_CAM).sqrt();
    let gs = (g as f32).powf(0.5);
    let rr = (3.0 / r) as f32;
    let col = ramp(rr.powf(0.45) * gs * 0.9);
    let inten = 2.0 * rr.powf(1.9) * inner * outer * gs * gs * gs;
    let w = h.trans * alpha;
    for i in 0..3 {
        h.eb[i] += w * col[i] * inten * 0.12;
    }
    let wl = [0, 1, 2].map(|i| w * col[i] * inten * 1.7);
    if idx < 2 {
        let phi = c.2.atan2(c.0) as f32;
        let sl = &mut h.slots[idx];
        sl.w = wl;
        sl.r = r as f32;
        sl.c = phi.cos();
        sl.s = phi.sin();
        sl.n = 1.0;
    } else {
        for i in 0..3 {
            h.eb[i] += wl[i] * mu * 0.45;
        } // the photon ring: steady, kept faint
    }
    h.trans *= 1.0 - alpha;
}

/// Follow one photon backwards from the camera. Null geodesics of Schwarzschild space are the paths
/// of x'' = -3/2 h^2 x / |x|^5 (h = |x cross x'|, Schwarzschild radius 1), integrated with RK4.
fn trace(cam: &Cam, dir: V, pix: f64, mu: f32) -> Hit {
    let mut p = cam.pos;
    let mut v = dir;
    let hv = p.cross(v);
    let h2 = hv.dot(hv);
    let acc = |q: V| {
        let r2 = q.dot(q);
        q.mul(-1.5 * h2 / (r2 * r2 * r2.sqrt()))
    };
    let mut out = Hit { trans: 1.0, ..Default::default() };
    let mut hits = 0usize;
    for _ in 0..6000 {
        let r = p.len();
        if r < 1.005 {
            return out;
        } // into the hole: the sky stays black
        if r > 110.0 && p.dot(v) > 0.0 {
            break;
        }
        let dt = if r > 8.0 { 0.12 * r } else { (0.04 * r).max(0.012) };
        let (k1p, k1v) = (v, acc(p));
        let (k2p, k2v) = (v.add(k1v.mul(dt / 2.0)), acc(p.add(k1p.mul(dt / 2.0))));
        let (k3p, k3v) = (v.add(k2v.mul(dt / 2.0)), acc(p.add(k2p.mul(dt / 2.0))));
        let (k4p, k4v) = (v.add(k3v.mul(dt)), acc(p.add(k3p.mul(dt))));
        let np = p.add(k1p.add(k2p.mul(2.0)).add(k3p.mul(2.0)).add(k4p).mul(dt / 6.0));
        let nv = v.add(k1v.add(k2v.mul(2.0)).add(k3v.mul(2.0)).add(k4v).mul(dt / 6.0));
        if (p.1 > 0.0) != (np.1 > 0.0) {
            let t = p.1 / (p.1 - np.1);
            let c = p.add(np.sub(p).mul(t));
            let rc = (c.0 * c.0 + c.2 * c.2).sqrt();
            if rc > R_IN && rc < R_OUT && hits < 5 && out.trans > 0.01 {
                shade_disk(c, rc, nv, hits, mu, &mut out);
                hits += 1;
            }
        }
        p = np;
        v = nv;
    }
    out.sky = sky(v.norm(), pix);
    out
}

// ---- images

pub fn star_sprite(size: usize, sigma: f32, tint: [f32; 3], spikes: bool) -> Img {
    let mut img = Img::new(size, size);
    let c = (size as f32 - 1.0) / 2.0;
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 - c, y as f32 - c);
            let d = (dx * dx + dy * dy).sqrt();
            let mut k = (-(d / sigma).powi(2)).exp() + 0.2 * (-d / (sigma * 2.2)).exp();
            if spikes {
                let fall = (1.0 - d / c).max(0.0).powi(2);
                k += 0.45 * fall * ((-(dx.abs() / 0.7)).exp() + (-(dy.abs() / 0.7)).exp());
            }
            img.light(x, y, [tint[0] * k, tint[1] * k, tint[2] * k], 0.0);
        }
    }
    img
}

pub struct Layers {
    pub sky: Img,  // opaque, full screen
    pub glow: Img, // bloom, at 1/gd resolution
    pub gd: usize,
    pub sprites: Vec<[f32; 4]>, // x, y, size, seed
    // the disk box and what the shader needs there
    pub bx: usize,
    pub by: usize,
    pub bw: usize,
    pub bh: usize,
    pub base: Vec<u32>, // R11G11B10: steady light
    pub s0: Vec<u32>,   // R11G11B10: first image's light
    pub c0: Vec<u32>,   // R16G16 unorm: first image's radius / RMAX, angle (turns); radius 0 = none
    // the second (lensed) image only exists near the hole: its own smaller box, relative to the disk box
    pub s1b: [usize; 4],
    pub s1: Vec<u32>,
    pub c1: Vec<u32>,
    pub noise: Vec<u8>, // NW x NH x 2
    pub mu: f32,
}

#[derive(Clone, Copy)]
struct Out<T>(*mut T);
unsafe impl<T> Send for Out<T> {}
unsafe impl<T> Sync for Out<T> {}
impl<T: Copy> Out<T> {
    fn put(self, i: usize, v: &[T]) {
        unsafe { std::ptr::copy_nonoverlapping(v.as_ptr(), self.0.add(i * v.len()), v.len()) }
    }
}

fn gauss_blur(src: &[[f32; 3]], w: usize, h: usize, sigma: f32) -> Vec<[f32; 3]> {
    let rad = (sigma * 3.0).ceil() as i32;
    let ker: Vec<f32> = (-rad..=rad).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let ks: f32 = ker.iter().sum();
    let pass = |src: &[[f32; 3]], horiz: bool| -> Vec<[f32; 3]> {
        let mut out = vec![[0.0f32; 3]; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut a = [0.0; 3];
                for (j, k) in ker.iter().enumerate() {
                    let o = j as i32 - rad;
                    let s = if horiz {
                        src[y * w + (x as i32 + o).clamp(0, w as i32 - 1) as usize]
                    } else {
                        src[(y as i32 + o).clamp(0, h as i32 - 1) as usize * w + x]
                    };
                    for c in 0..3 {
                        a[c] += s[c] * k;
                    }
                }
                out[y * w + x] = a.map(|v| v / ks);
            }
        }
        out
    };
    let t = pass(src, true);
    pass(&t, false)
}

/// The disk exactly as the shader draws it at time t (premultiplied BGRA, disk box size).
pub fn disk_at(l: &Layers, t: f64) -> Img {
    let f = flow(t);
    let mut img = Img::new(l.bw, l.bh);
    let [sx, sy, sw, sh] = l.s1b;
    for y in 0..l.bh {
        for x in 0..l.bw {
            let i = y * l.bw + x;
            let mut e = unpack3(l.base[i]);
            let mut add = |lv: u32, cv: u32| {
                let r = (cv & 0xFFFF) as f32 / 65535.0 * RMAX;
                if r > 0.0 {
                    let k = flow_tex(&l.noise, l.mu, &f, r, (cv >> 16) as f32 / 65535.0);
                    let lc = unpack3(lv);
                    for c in 0..3 {
                        e[c] += lc[c] * k;
                    }
                }
            };
            add(l.s0[i], l.c0[i]);
            if x >= sx && y >= sy && x < sx + sw && y < sy + sh {
                let j = (y - sy) * sw + x - sx;
                add(l.s1[j], l.c1[j]);
            }
            let c = e.map(|v| enc(tm(v)));
            let a = c[0].max(c[1]).max(c[2]).clamp(0.0, 1.0);
            img.px[i * 4..i * 4 + 4].copy_from_slice(&[q8(c[2].min(a)), q8(c[1].min(a)), q8(c[0].min(a)), q8(a)]);
        }
    }
    img
}

fn render(g: &Geo) -> Layers {
    let (noise, mu) = gas_texture();
    let cam = camera();
    let (w, h) = (g.w, g.h);
    let pix = g.pix();
    let mut sky_i = Img::new(w, h);
    let mut base = vec![0u16; w * h * 4];
    let mut s0 = vec![0u16; w * h * 4];
    let mut s1 = vec![0u16; w * h * 4];
    let mut phi = vec![0u16; w * h * 2];
    let (o_sky, o_base, o_s0, o_s1, o_phi) = (
        Out(sky_i.px.as_mut_ptr()),
        Out(base.as_mut_ptr()),
        Out(s0.as_mut_ptr()),
        Out(s1.as_mut_ptr()),
        Out(phi.as_mut_ptr()),
    );
    let next = AtomicUsize::new(0);
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    std::thread::scope(|s| {
        for _ in 0..n {
            let (cam, next) = (&cam, &next);
            s.spawn(move || loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= h {
                    break;
                }
                let mut rng = Rng(0x9E37_79B9 ^ (y as u32).wrapping_mul(7919).wrapping_add(1));
                for x in 0..w {
                    let (dx, dy) = ((x as f32 + 0.5 - g.cx) / g.hf, (y as f32 + 0.5 - g.cy) / g.hf);
                    let ss = dx.abs() < 1.3 && dy.abs() < 0.6;
                    let offs: &[(f64, f64)] =
                        if ss { &[(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] } else { &[(0.0, 0.0)] };
                    let mut a = Hit::default();
                    for &(ox, oy) in offs {
                        let u = (x as f64 + 0.5 + ox - g.cx as f64) * pix;
                        let v = (g.cy as f64 - (y as f64 + 0.5 + oy)) * pix;
                        let hit = trace(cam, cam.f.add(cam.r.mul(u)).add(cam.u.mul(v)).norm(), pix, mu);
                        for c in 0..3 {
                            a.eb[c] += hit.eb[c];
                            a.sky[c] += hit.sky[c];
                        }
                        a.trans += hit.trans;
                        for k in 0..2 {
                            let (d, s) = (&mut a.slots[k], &hit.slots[k]);
                            for c in 0..3 {
                                d.w[c] += s.w[c];
                            }
                            d.r += s.r;
                            d.c += s.c;
                            d.s += s.s;
                            d.n += s.n;
                        }
                    }
                    let inv = 1.0 / offs.len() as f32;
                    let i = y * w + x;
                    let dz = (rng.next() - 0.5) / 255.0;
                    let sk = a.sky.map(|v| enc(tm(v * inv)) + dz);
                    o_sky.put(i, &[q8(sk[2]), q8(sk[1]), q8(sk[0]), 255]);
                    let cov = 1.0 - a.trans * inv;
                    o_base.put(i, &[f16(a.eb[0] * inv), f16(a.eb[1] * inv), f16(a.eb[2] * inv), f16(cov)]);
                    let mut ph = [0u16; 2];
                    for (k, o) in [o_s0, o_s1].into_iter().enumerate() {
                        let sl = a.slots[k];
                        if sl.n > 0.0 {
                            let turns = (sl.s.atan2(sl.c) / TAU).rem_euclid(1.0);
                            ph[k] = (turns * 65535.0 + 0.5) as u16;
                            o.put(i, &[f16(sl.w[0] * inv), f16(sl.w[1] * inv), f16(sl.w[2] * inv), f16(sl.r / sl.n)]);
                        }
                    }
                    o_phi.put(i, &ph);
                }
            });
        }
    });
    // crop the disk to the box it covers
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if base[i * 4 + 3] != 0 || base[i * 4] != 0 || s0[i * 4 + 3] != 0 || s1[i * 4 + 3] != 0 {
                x0 = x0.min(x);
                x1 = x1.max(x + 1);
                y0 = y0.min(y);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 {
        (x0, y0, x1, y1) = (0, 0, 1, 1);
    }
    let (bw, bh) = (x1 - x0, y1 - y0);
    let (mut u0, mut v0, mut u1, mut v1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if s1[(y * w + x) * 4 + 3] != 0 {
                u0 = u0.min(x);
                u1 = u1.max(x + 1);
                v0 = v0.min(y);
                v1 = v1.max(y + 1);
            }
        }
    }
    if u1 <= u0 {
        (u0, v0, u1, v1) = (x0, y0, x0 + 1, y0 + 1);
    }
    let coord = |sv: &[u16], k: usize, i: usize| -> u32 {
        let r = f16f(sv[i * 4 + 3]);
        if r <= 0.0 {
            return 0;
        }
        let rq = ((r / RMAX).clamp(1.0 / 65535.0, 1.0) * 65535.0 + 0.5) as u32;
        rq | (phi[i * 2 + k] as u32) << 16
    };
    let boxed = |bx: usize, by: usize, bw: usize, bh: usize, f: &dyn Fn(usize) -> u32| -> Vec<u32> {
        let mut v = Vec::with_capacity(bw * bh);
        for y in by..by + bh {
            for x in bx..bx + bw {
                v.push(f(y * w + x));
            }
        }
        v
    };
    let (sw, sh) = (u1 - u0, v1 - v0);
    let mut l = Layers {
        sky: sky_i,
        glow: Img::new(1, 1),
        gd: 4,
        sprites: vec![],
        bx: x0,
        by: y0,
        bw,
        bh,
        base: boxed(x0, y0, bw, bh, &|i| pack3(&base[i * 4..i * 4 + 3])),
        s0: boxed(x0, y0, bw, bh, &|i| pack3(&s0[i * 4..i * 4 + 3])),
        c0: boxed(x0, y0, bw, bh, &|i| coord(&s0, 0, i)),
        s1b: [u0 - x0, v0 - y0, sw, sh],
        s1: boxed(u0, v0, sw, sh, &|i| pack3(&s1[i * 4..i * 4 + 3])),
        c1: boxed(u0, v0, sw, sh, &|i| coord(&s1, 1, i)),
        noise,
        mu,
    };
    drop((base, s0, s1, phi));
    let disk = disk_at(&l, 0.0);
    // bloom from the bright parts of the disk, at quarter resolution
    let gd = l.gd;
    let (gw, gh) = (w / gd, h / gd);
    let mut src = vec![[0.0f32; 3]; gw * gh];
    for gy in 0..gh {
        for gx in 0..gw {
            let mut s = [0.0f32; 3];
            for yy in 0..gd {
                for xx in 0..gd {
                    let (px, py) = (gx * gd + xx, gy * gd + yy);
                    if px < l.bx || py < l.by || px >= l.bx + bw || py >= l.by + bh {
                        continue;
                    }
                    let i = ((py - l.by) * bw + px - l.bx) * 4;
                    for c in 0..3 {
                        s[c] += disk.px[i + 2 - c] as f32 / 255.0;
                    }
                }
            }
            src[gy * gw + gx] = s.map(|v| ((v / (gd * gd) as f32) - 0.55).max(0.0) * 1.7);
        }
    }
    let b1 = gauss_blur(&src, gw, gh, 4.0);
    let b2 = gauss_blur(&src, gw, gh, 18.0);
    let mut glow = Img::new(gw, gh);
    let mut rng = Rng(0x1234_5677);
    for i in 0..gw * gh {
        let c = [0, 1, 2].map(|c| 0.45 * b1[i][c] + 0.4 * b2[i][c]);
        glow.light(i % gw, i / gw, [c[0], c[1] * 0.8, c[2] * 0.6], (rng.next() - 0.5) * 2.0 / 255.0);
        // mostly additive: a lens glow brightens, it doesn't cover the striations or fog the shadow
        glow.px[i * 4 + 3] /= 5;
    }
    l.glow = glow;
    // twinkling stars where nothing else is
    let mut rng = Rng(0x0BAD_F00D);
    for _ in 0..400 {
        if l.sprites.len() >= 34 {
            break;
        }
        let (x, y) = (rng.next() * (w as f32 - 40.0) + 20.0, rng.next() * (h as f32 - 40.0) + 20.0);
        let (dx, dy) = ((x - g.cx) / g.hf, (y - g.cy) / g.hf);
        if (dx * dx + dy * dy * 4.0).sqrt() < 0.42 {
            continue;
        }
        let (xi, yi) = (x as usize, y as usize);
        if xi >= l.bx
            && yi >= l.by
            && xi < l.bx + bw
            && yi < l.by + bh
            && disk.px[((yi - l.by) * bw + xi - l.bx) * 4 + 3] > 2
        {
            continue;
        }
        l.sprites.push([x, y, if rng.next() < 0.25 { 15.0 } else { 9.0 }, rng.next()]);
    }
    l
}

// ---- cache: the trace takes a few seconds, and signing in should not pay for it every time

const MAGIC: &[u8; 4] = b"GBH1";

fn cache_file(g: &Geo) -> PathBuf {
    crate::paths::paths().data.join("cache").join(format!("horizon-{}x{}-v{CACHE_VER}.bin", g.w, g.h))
}

fn bytes_of(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn save(l: &Layers, p: &Path) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
        for e in std::fs::read_dir(d)?.flatten() {
            if e.file_name().to_string_lossy().starts_with("horizon-") {
                let _ = std::fs::remove_file(e.path()); // another screen size, or an older version
            }
        }
    }
    let mut b: Vec<u8> = MAGIC.to_vec();
    let num = |b: &mut Vec<u8>, v: usize| b.extend_from_slice(&(v as u32).to_le_bytes());
    let [sx, sy, sw, sh] = l.s1b;
    for v in [l.sky.w, l.sky.h, l.glow.w, l.glow.h, l.gd, l.bx, l.by, l.bw, l.bh, l.sprites.len(), sx, sy, sw, sh] {
        num(&mut b, v);
    }
    b.extend_from_slice(&l.mu.to_le_bytes());
    l.sprites.iter().flatten().for_each(|v| b.extend_from_slice(&v.to_le_bytes()));
    let words = [&l.base, &l.s0, &l.c0, &l.s1, &l.c1].map(|v| bytes_of(v));
    for part in [&l.sky.px, &l.glow.px].into_iter().chain(&words).chain([&l.noise]) {
        num(&mut b, part.len());
        b.extend_from_slice(part);
    }
    let new = p.with_extension("new");
    std::fs::write(&new, b)?;
    std::fs::rename(&new, p)
}

/// Read the cache back. Every size is checked, because the graphics driver trusts what it is given.
fn load(p: &Path, g: &Geo) -> Option<Layers> {
    let b = std::fs::read(p).ok()?;
    let mut rest = b.strip_prefix(MAGIC)?;
    fn take<'a>(rest: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        if n > rest.len() {
            return None;
        }
        let (a, b) = rest.split_at(n);
        *rest = b;
        Some(a)
    }
    fn num(rest: &mut &[u8]) -> Option<usize> {
        Some(u32::from_le_bytes(take(rest, 4)?.try_into().ok()?) as usize)
    }
    fn float(rest: &mut &[u8]) -> Option<f32> {
        Some(f32::from_le_bytes(take(rest, 4)?.try_into().ok()?)).filter(|f| f.is_finite())
    }
    fn words(b: &[u8]) -> Vec<u32> {
        b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
    }
    let mut v = [0usize; 14];
    for x in v.iter_mut() {
        *x = num(&mut rest).filter(|&n| n <= 20_000)?;
    }
    let [w, h, gw, gh, gd, bx, by, bw, bh, stars, sx, sy, sw, sh] = v;
    let mu = float(&mut rest)?;
    let mut sprites = vec![];
    for _ in 0..stars.min(1000) {
        sprites.push([float(&mut rest)?, float(&mut rest)?, float(&mut rest)?, float(&mut rest)?]);
    }
    let sizes = [w * h * 4, gw * gh * 4, bw * bh * 4, bw * bh * 4, bw * bh * 4, sw * sh * 4, sw * sh * 4, NW * NH * 2];
    let mut parts: [&[u8]; 8] = [&[]; 8];
    for (part, size) in parts.iter_mut().zip(sizes) {
        if num(&mut rest)? != size {
            return None;
        }
        *part = take(&mut rest, size)?;
    }
    let fits = w == g.w && h == g.h && bw > 0 && bh > 0 && bx + bw <= w && by + bh <= h && sw > 0 && sh > 0 && gd > 0;
    fits.then(|| Layers {
        sky: Img { w, h, px: parts[0].to_vec() },
        glow: Img { w: gw, h: gh, px: parts[1].to_vec() },
        gd,
        sprites,
        bx,
        by,
        bw,
        bh,
        base: words(parts[2]),
        s0: words(parts[3]),
        c0: words(parts[4]),
        s1b: [sx, sy, sw, sh],
        s1: words(parts[5]),
        c1: words(parts[6]),
        noise: parts[7].to_vec(),
        mu,
    })
}

pub fn layers(g: &Geo) -> Layers {
    let p = cache_file(g);
    if let Some(l) = load(&p, g) {
        return l;
    }
    let l = render(g);
    if let Err(e) = save(&l, &p) {
        crate::log::note(&format!("the traced scene was not kept: {e}"));
    }
    l
}

/// The whole picture at one moment. `disk` is the gas as the shader (or `disk_at`) draws it.
pub fn compose(l: &Layers, disk: &Img) -> Img {
    let (w, h) = (l.sky.w, l.sky.h);
    let mut out = Img::new(w, h);
    let glow_op = GLOW_KEYS[0].1;
    let g = &l.glow;
    for y in 0..h {
        let gy = ((y as f32 + 0.5) / l.gd as f32 - 0.5).max(0.0);
        let (y0, y1) = ((gy as usize).min(g.h - 1), (gy as usize + 1).min(g.h - 1));
        let fy = gy - y0 as f32;
        for x in 0..w {
            let i = (y * w + x) * 4;
            let mut c = [0, 1, 2].map(|k| l.sky.px[i + k] as f32 / 255.0);
            if x >= l.bx && y >= l.by && x < l.bx + l.bw && y < l.by + l.bh {
                let j = ((y - l.by) * l.bw + (x - l.bx)) * 4;
                let a = disk.px[j + 3] as f32 / 255.0;
                for (k, v) in c.iter_mut().enumerate() {
                    *v = disk.px[j + k] as f32 / 255.0 + *v * (1.0 - a);
                }
            }
            let gx = ((x as f32 + 0.5) / l.gd as f32 - 0.5).max(0.0);
            let (x0, x1) = ((gx as usize).min(g.w - 1), (gx as usize + 1).min(g.w - 1));
            let fx = gx - x0 as f32;
            let at = |xx: usize, yy: usize, k: usize| g.px[(yy * g.w + xx) * 4 + k] as f32 / 255.0;
            let mix = |k: usize| {
                (at(x0, y0, k) * (1.0 - fx) + at(x1, y0, k) * fx) * (1.0 - fy)
                    + (at(x0, y1, k) * (1.0 - fx) + at(x1, y1, k) * fx) * fy
            };
            let ga = mix(3) * glow_op;
            for (k, v) in c.iter().enumerate() {
                out.px[i + k] = q8(mix(k) * glow_op + v * (1.0 - ga));
            }
            out.px[i + 3] = 255;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_round_trip_and_damage() {
        let g = Geo::new(160, 100);
        let l = render(&g);
        let p = std::env::temp_dir().join(format!("deskslab-hzn-{}.bin", std::process::id()));
        save(&l, &p).unwrap();
        let back = load(&p, &g).expect("an intact cache loads");
        assert_eq!((back.base == l.base, back.sky.px == l.sky.px, back.s1b == l.s1b), (true, true, true));
        assert!(load(&p, &Geo::new(161, 100)).is_none(), "another screen size");
        let good = std::fs::read(&p).unwrap();
        for cut in [0, 3, 10, 59, 100, good.len() / 2, good.len() - 1] {
            std::fs::write(&p, &good[..cut]).unwrap();
            assert!(load(&p, &g).is_none(), "cut at {cut}");
        }
        for at in 4..60 {
            let mut bad = good.clone();
            bad[at] ^= 0xFF;
            std::fs::write(&p, &bad).unwrap();
            if let Some(l) = load(&p, &g) {
                assert_eq!(l.s0.len(), l.bw * l.bh); // whatever loads is still the right size
            }
        }
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn the_middle_is_a_black_hole() {
        let g = Geo::new(320, 200);
        let l = render(&g);
        let pic = compose(&l, &disk_at(&l, 0.0));
        let at = |x: usize, y: usize| pic.px[(y * g.w + x) * 4..][..3].iter().map(|&v| v as u32).sum::<u32>();
        // just above the centre is shadow, and the disk beside it is bright
        assert!(at(g.cx as usize, g.cy as usize - 6) < 60);
        assert!((0..g.w).any(|x| at(x, g.cy as usize) > 450));
    }
}
