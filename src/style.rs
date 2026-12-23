//! The look shared by the side bar and the window: black slabs with cut corners, a light keyline, a hard coloured
//! offset, condensed capitals. The five colours follow the wallpaper.

use crate::gfx::{rect, Color, Rect, Surface};
use crate::wall::image::{self, Img};
use crate::wall::picture::{self, Own};
use crate::wall::scenes::{self, Palette, BUILT_IN};
use std::cell::Cell;

pub type Pal = [[f32; 3]; 5];

fn floats(p: &Palette) -> Pal {
    p.map(|c| c.map(|v| v as f32 / 255.0))
}

thread_local! { static PAL: Cell<Pal> = Cell::new(floats(&BUILT_IN[0].palette)); }

pub fn colours() -> Pal {
    PAL.with(|p| p.get())
}

pub fn set_colours(p: Pal) {
    PAL.with(|c| c.set(p))
}

pub fn mix(a: &Pal, b: &Pal, k: f32) -> Pal {
    std::array::from_fn(|i| std::array::from_fn(|c| a[i][c] + (b[i][c] - a[i][c]) * k))
}

fn colour(i: usize, a: f32) -> Color {
    let c = colours()[i];
    Color { r: c[0], g: c[1], b: c[2], a }
}
/// The slab.
pub fn ink(a: f32) -> Color {
    colour(0, a)
}
/// Fields on the slab.
pub fn ink2(a: f32) -> Color {
    colour(1, a)
}
/// Text and lines.
pub fn paper(a: f32) -> Color {
    colour(2, a)
}
pub fn accent(a: f32) -> Color {
    colour(3, a)
}
pub fn ember(a: f32) -> Color {
    colour(4, a)
}

/// A wallpaper in a picker.
pub struct Scene {
    pub key: String,
    pub label: String,
    pub pal: Pal,
    /// Added by the person.
    pub own: bool,
}

pub fn scenes() -> Vec<Scene> {
    let built = BUILT_IN.iter().map(|s| Scene {
        key: s.key.into(),
        label: s.label.into(),
        pal: floats(&s.palette),
        own: false,
    });
    let own = |o: Own| Scene { key: o.key, label: o.label, pal: floats(&o.palette), own: true };
    built.chain(picture::list().into_iter().map(own)).collect()
}

pub fn scene_index(v: &[Scene], key: &str) -> usize {
    v.iter().position(|s| s.key == key).or_else(|| v.iter().position(|s| s.key == scenes::HORIZON)).unwrap_or(0)
}

pub fn thumb(key: &str) -> Option<Img> {
    match BUILT_IN.iter().find(|s| s.key == key) {
        Some(s) => image::read_bytes(s.thumb, None).ok(),
        None => image::read(&picture::file(key), Some((192, 120))).ok(),
    }
}

const COVER: (u32, u32) = (640, 1160);

/// The tall picture on the left of the window.
pub fn cover(key: &str) -> Option<Img> {
    match BUILT_IN.iter().find(|s| s.key == key) {
        Some(s) => image::read_bytes(s.cover, Some(COVER)).ok(),
        None => image::read(&picture::file(key), Some(COVER)).ok(),
    }
}

/// A slab that leans to the right by `lean`.
pub fn slab(r: Rect, lean: f32) -> [(f32, f32); 4] {
    [(r.left + lean, r.top), (r.right, r.top), (r.right - lean, r.bottom), (r.left, r.bottom)]
}

/// An outline with the top right and bottom left corners cut off, `d` inside of `r`.
pub fn chamfered(r: Rect, cut: f32, d: f32) -> [(f32, f32); 6] {
    let k = cut + d * (std::f32::consts::SQRT_2 - 1.0);
    [
        (r.left + d, r.top + d),
        (r.right - k, r.top + d),
        (r.right - d, r.top + k),
        (r.right - d, r.bottom - d),
        (r.left + k, r.bottom - d),
        (r.left + d, r.bottom - k),
    ]
}

pub fn shift<const N: usize>(p: [(f32, f32); N], d: f32) -> [(f32, f32); N] {
    p.map(|(x, y)| (x + d, y + d))
}

pub fn offset(r: Rect, d: f32) -> Rect {
    rect(r.left + d, r.top + d, r.right + d, r.bottom + d)
}

/// Dots that gather in the bottom right corner.
pub fn halftone(surf: &Surface, p: Rect, s: f32) {
    let (pitch, reach) = (7.0 * s, 150.0 * s);
    let mut y = p.bottom - 10.0 * s;
    let mut odd = false;
    while y > p.bottom - reach {
        let mut x = p.right - 10.0 * s - if odd { pitch / 2.0 } else { 0.0 };
        while x > p.left + 8.0 * s {
            let d = ((p.right - x) + (p.bottom - y)) / reach; // 0 in the corner
            let r = pitch * 0.42 * (1.0 - d).max(0.0).powf(1.4);
            if r < 0.35 {
                break;
            }
            surf.dot(x, y, r, paper(0.07));
            x -= pitch;
        }
        y -= pitch;
        odd = !odd;
    }
}

/// Glide towards a target, the same at any frame rate.
#[derive(Clone, Copy)]
pub struct Ease {
    pub v: f32,
    pub to: f32,
    time: f32,
    close: f32,
}

impl Ease {
    pub const fn new(v: f32, time: f32, close: f32) -> Self {
        Self { v, to: v, time, close }
    }
    /// Returns whether it is still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.v == self.to {
            return false;
        }
        self.v += (self.to - self.v) * (1.0 - (-dt / self.time).exp());
        if (self.to - self.v).abs() < self.close {
            self.v = self.to;
            return false;
        }
        true
    }
    pub fn snap(&mut self, v: f32) {
        (self.v, self.to) = (v, v);
    }
}

/// A damped spring: `w` is its stiffness; below 1, `z` lets it swing a little past the target.
#[derive(Clone, Copy)]
pub struct Spring {
    pub v: f32,
    pub to: f32,
    speed: f32,
    w: f32,
    z: f32,
    close: f32,
}

impl Spring {
    pub const fn new(v: f32, w: f32, z: f32, close: f32) -> Self {
        Self { v, to: v, speed: 0.0, w, z, close }
    }
    pub fn step(&mut self, dt: f32) -> bool {
        if self.v == self.to && self.speed == 0.0 {
            return false;
        }
        let n = (dt / 0.004).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as i32 {
            self.speed += (self.w * self.w * (self.to - self.v) - 2.0 * self.z * self.w * self.speed) * h;
            self.v += self.speed * h;
        }
        if (self.to - self.v).abs() < self.close && self.speed.abs() < self.close * 8.0 {
            self.snap(self.to);
            return false;
        }
        true
    }
    pub fn snap(&mut self, v: f32) {
        (self.v, self.to, self.speed) = (v, v, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_and_glides_settle() {
        let (mut s, mut e) = (Spring::new(0.0, 27.0, 0.74, 0.002), Ease::new(0.0, 0.07, 0.3));
        (s.to, e.to) = (1.0, 300.0);
        for dt in [0.05, 0.001, 0.016].iter().cycle().take(200) {
            s.step(*dt);
            e.step(*dt);
        }
        assert!(!s.step(0.016) && !e.step(0.016));
        assert_eq!((s.v, e.v), (1.0, 300.0));
    }

    #[test]
    fn unknown_scenes_become_horizon() {
        let v = scenes();
        assert_eq!(v[scene_index(&v, "gone")].key, scenes::HORIZON);
        assert_eq!(v[scene_index(&v, "swell")].label, "SWELL");
    }
}
