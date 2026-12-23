//! Repeatable randomness for drawing: the same scene comes out the same on every PC.

pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343)
        ^ (y as u32).wrapping_mul(0xD816_3841)
        ^ (z as u32).wrapping_mul(0xCB1A_B31F)
        ^ seed.wrapping_mul(0x9E37_79B1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h
}
pub fn unit(h: u32) -> f32 {
    (h & 0xFF_FFFF) as f32 / 16_777_215.0
}
fn vnoise(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let (xi, yi, zi) = (x.floor(), y.floor(), z.floor());
    let (fx, fy, fz) = (x - xi, y - yi, z - zi);
    let (ux, uy, uz) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy), fz * fz * (3.0 - 2.0 * fz));
    let (i, j, k) = (xi as i32, yi as i32, zi as i32);
    let c = |a: i32, b: i32, d: i32| unit(hash3(i + a, j + b, k + d, seed));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let z0 = l(l(c(0, 0, 0), c(1, 0, 0), ux), l(c(0, 1, 0), c(1, 1, 0), ux), uy);
    let z1 = l(l(c(0, 0, 1), c(1, 0, 1), ux), l(c(0, 1, 1), c(1, 1, 1), ux), uy);
    l(z0, z1, uz)
}
pub fn fbm(x: f32, y: f32, z: f32, oct: u32, seed: u32) -> f32 {
    let (mut a, mut s, mut n) = (0.5, 0.0, 0.0);
    let (mut x, mut y, mut z) = (x, y, z);
    for o in 0..oct {
        s += a * vnoise(x, y, z, seed + o);
        n += a;
        a *= 0.5;
        x *= 2.03;
        y *= 2.03;
        z *= 2.03;
    }
    s / n
}

pub struct Rng(pub u32);
impl Rng {
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 & 0xFF_FFFF) as f32 / 16_777_215.0
    }
}

/// Smooth noise that repeats every `period` cells in both directions.
pub fn tiled(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let s = |f: f32| f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let at =
        |i: i32, j: i32| unit(hash3((xi as i32 + i).rem_euclid(period), (yi as i32 + j).rem_euclid(period), 0, seed));
    let (a, b) = (at(0, 0) + (at(1, 0) - at(0, 0)) * s(fx), at(0, 1) + (at(1, 1) - at(0, 1)) * s(fx));
    a + (b - a) * s(fy)
}
