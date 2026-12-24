//! The wallpapers that come with Deskslab: some are drawn from numbers alone, the rest are pictures (assets/scenes)
//! with motion made for each of them by hand.

use super::image::{self, q8, Img};
use super::noise::{fbm, hash3, tiled, unit, Rng};
use windows::core::Result;

/// ink (the bar), ink2 (its fields), paper (text), accent (open rows), ember (the hard offset)
pub type Palette = [[u8; 3]; 5];

pub struct BuiltIn {
    pub key: &'static str,
    pub label: &'static str,
    pub palette: Palette,
    /// A small picture for the pickers, and one to crop for the window.
    pub thumb: &'static [u8],
    pub cover: &'static [u8],
    /// For a scene made from a picture: its motion, and what the shader needs besides the picture.
    made: Option<Made>,
}

struct Made {
    motion: &'static str,
    /// Picture files; where there are two, the second one is the alpha of the first.
    maps: &'static [(&'static [u8], Option<&'static [u8]>)],
}

/// A scene made from numbers alone.
macro_rules! drawn {
    ($key:literal, $label:literal, $palette:expr) => {
        BuiltIn {
            key: $key,
            label: $label,
            palette: $palette,
            thumb: include_bytes!(concat!("../../assets/thumb-", $key, ".jpg")),
            cover: include_bytes!(concat!("../../assets/cover-", $key, ".jpg")),
            made: None,
        }
    };
}

/// A picture with motion of its own.
macro_rules! made {
    ($key:literal, $label:literal, $palette:expr, [$($map:literal $(+ $alpha:literal)?),+]) => {
        BuiltIn {
            key: $key,
            label: $label,
            palette: $palette,
            thumb: include_bytes!(concat!("../../assets/scenes/", $key, "/thumb.jpg")),
            cover: include_bytes!(concat!("../../assets/scenes/", $key, "/still.jpg")),
            made: Some(Made {
                motion: include_str!(concat!("../../assets/scenes/", $key, "/scene.hlsl")),
                maps: &[$((
                    include_bytes!(concat!("../../assets/scenes/", $key, "/", $map)),
                    made!(@alpha $key $($alpha)?),
                )),+],
            }),
        }
    };
    (@alpha $key:literal) => { None };
    (@alpha $key:literal $alpha:literal) => { Some(include_bytes!(concat!("../../assets/scenes/", $key, "/", $alpha))) };
}

pub const HORIZON: &str = "horizon";

pub static BUILT_IN: [BuiltIn; 19] = [
    drawn!("horizon", "HORIZON", [[7, 6, 6], [24, 21, 19], [252, 239, 220], [255, 156, 66], [168, 74, 26]]),
    drawn!("aurora", "AURORA", [[4, 9, 13], [14, 28, 34], [232, 248, 242], [92, 232, 158], [44, 96, 128]]),
    drawn!("rain", "NIGHT RAIN", [[8, 9, 14], [25, 28, 40], [246, 238, 228], [255, 170, 84], [150, 46, 52]]),
    drawn!("swell", "SWELL", [[9, 9, 10], [29, 28, 30], [245, 241, 234], [255, 92, 56], [112, 30, 22]]),
    made!(
        "falls",
        "MOONLIT FALLS",
        [[10, 11, 20], [26, 30, 48], [244, 238, 250], [255, 150, 190], [74, 92, 150]],
        ["1.png", "2.png"]
    ),
    made!(
        "stillwater",
        "STILL WATER",
        [[4, 14, 26], [12, 38, 58], [232, 246, 252], [64, 214, 236], [104, 84, 170]],
        ["1.png"]
    ),
    made!(
        "bloodmoon",
        "BLOOD MOON",
        [[8, 8, 8], [28, 27, 28], [244, 242, 240], [232, 44, 62], [96, 14, 26]],
        ["1.png", "2.png", "3.png"]
    ),
    made!(
        "tokyo",
        "TOKYO DUSK",
        [[7, 10, 18], [20, 28, 44], [236, 238, 246], [255, 120, 52], [30, 72, 120]],
        ["1.jpg", "2.png", "3.png"]
    ),
    made!(
        "lowtide",
        "LOW TIDE",
        [[6, 22, 26], [18, 50, 56], [252, 244, 230], [255, 186, 134], [28, 140, 144]],
        ["1.jpg" + "1-alpha.png", "2.png", "3.png"]
    ),
    made!(
        "jungle",
        "JUNGLE",
        [[7, 18, 11], [24, 48, 33], [240, 247, 230], [159, 235, 52], [22, 107, 60]],
        ["1.jpg" + "1-alpha.png", "2.jpg", "3.png", "4.png"]
    ),
    made!(
        "countryside",
        "COUNTRYSIDE",
        [[7, 15, 18], [24, 43, 48], [230, 239, 247], [53, 145, 239], [126, 148, 30]],
        ["1.jpg" + "1-alpha.png", "2.jpg", "3.jpg" + "3-alpha.png", "4.png"]
    ),
    made!(
        "dreamyboat",
        "DREAMY BOAT",
        [[7, 13, 18], [24, 37, 48], [230, 241, 247], [242, 190, 92], [36, 98, 148]],
        ["1.png", "2.png"]
    ),
    made!(
        "burnout",
        "BURNOUT",
        [[18, 17, 18], [48, 47, 48], [247, 239, 230], [235, 186, 129], [148, 117, 81]],
        ["1.jpg" + "1-alpha.png", "2.png", "3.jpg" + "3-alpha.png", "4.png"]
    ),
    made!(
        "taillights",
        "TAIL LIGHTS",
        [[8, 11, 18], [27, 35, 48], [247, 233, 230], [235, 78, 52], [81, 118, 148]],
        ["1.png", "2.png"]
    ),
    made!("catnap", "CAT NAP", [[10, 13, 8], [30, 36, 24], [244, 240, 232], [240, 150, 92], [74, 104, 38]], ["1.png"]),
    made!(
        "hiddencat",
        "HIDDEN CAT",
        [[18, 17, 12], [48, 47, 36], [247, 244, 230], [235, 208, 84], [148, 131, 53]],
        ["1.png", "2.png", "3.png", "4.png"]
    ),
    made!(
        "twocats",
        "TWO CATS",
        [[18, 16, 13], [48, 45, 38], [243, 247, 230], [201, 235, 94], [107, 89, 59]],
        ["1.png", "2.png", "3.png", "4.png"]
    ),
    made!(
        "weirdcats",
        "WEIRD CATS",
        [[11, 15, 18], [33, 41, 48], [247, 238, 230], [235, 177, 129], [65, 135, 148]],
        ["1.png", "2.png"]
    ),
    made!(
        "catgroup",
        "CAT GROUP",
        [[17, 14, 18], [46, 41, 48], [247, 235, 230], [235, 160, 129], [148, 101, 81]],
        ["1.jpg" + "1-alpha.png", "2.jpg" + "2-alpha.png", "3.png"]
    ),
];

/// Something for a shader to read.
pub struct Map {
    pub img: Img,
    /// Four plain numbers (red, green, blue, alpha in that order) rather than a picture.
    pub rgba: bool,
    /// Also make shrunken copies.
    pub mips: bool,
}

/// All a scene needs to be drawn, except for the time.
pub struct Look {
    pub shader: String,
    pub maps: Vec<Map>,
    /// Draw the `soft` pass at 1/n of the size; 0 for none.
    pub soft: u32,
    /// Past its edges, a map goes on as its mirror image; otherwise it repeats.
    pub mirror: bool,
}

impl Made {
    fn look(&self, picture: &'static [u8]) -> Result<Look> {
        let mut maps = vec![Map { img: image::read_bytes(picture, None)?, rgba: false, mips: false }];
        for (colour, alpha) in self.maps {
            let mut img = image::read_bytes(colour, None)?;
            if let Some(a) = alpha {
                let a = image::read_bytes(a, None)?;
                img.px.chunks_exact_mut(4).zip(a.px.chunks_exact(4)).for_each(|(p, a)| p[3] = a[0]);
            }
            maps.push(Map { img, rgba: false, mips: false });
        }
        Ok(Look {
            shader: format!("{}\n#line 1 \"motion\"\n{}", include_str!("shaders/made.hlsl"), self.motion),
            maps,
            soft: 0,
            mirror: true,
        })
    }
}

/// Everything but Horizon, which is drawn its own way.
pub fn look(key: &str, w: usize, h: usize) -> Result<Option<Look>> {
    match BUILT_IN.iter().find(|s| s.key == key) {
        Some(BuiltIn { cover, made: Some(m), .. }) => m.look(cover).map(Some),
        _ => Ok(drawn(key, w, h)),
    }
}

fn drawn(key: &str, w: usize, h: usize) -> Option<Look> {
    let (shader, maps, soft) = match key {
        "aurora" => (include_str!("shaders/aurora.hlsl"), vec![data(shore(w, h)), data(smooth_noise())], 3),
        "rain" => (include_str!("shaders/rain.hlsl"), vec![data(street(w / 2, h / 2)), data(droplets(w, h))], 2),
        "swell" => (include_str!("shaders/swell.hlsl"), vec![], 0),
        _ => return None,
    };
    let shader = format!("static const float SOFT_SCALE = {}.0;\n{shader}", soft.max(1));
    Some(Look { shader, maps, soft, mirror: false })
}

fn data(img: Img) -> Map {
    Map { img, rgba: true, mips: true }
}

/// Fill a picture on all processor cores.
fn paint(w: usize, h: usize, f: impl Fn(usize, usize) -> [f32; 4] + Sync) -> Img {
    let mut img = Img::new(w, h);
    let rows = h.div_ceil(std::thread::available_parallelism().map_or(4, |n| n.get())).max(1);
    std::thread::scope(|s| {
        for (c, part) in img.px.chunks_mut(rows * w * 4).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (i, px) in part.chunks_exact_mut(4).enumerate() {
                    px.copy_from_slice(&f(i % w, c * rows + i / w).map(q8));
                }
            });
        }
    });
    img
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ------------------------------------------------------------------ Aurora

const SHORE: f32 = 0.735;

fn smooth_noise() -> Img {
    paint(512, 512, |x, y| {
        let at = |cells: i32, seed: u32| {
            let k = cells as f32 / 512.0;
            tiled(x as f32 * k, y as f32 * k, cells, seed)
        };
        let two = |c: i32, s: u32| (at(c, s) * 0.68 + at(c * 2, s + 1) * 0.32).clamp(0.0, 1.0);
        [two(6, 1), two(5, 11), two(4, 21), (at(24, 31) * 0.6 + at(48, 32) * 0.4 - 0.12) * 1.3]
    })
}

/// A summit of the far range: where it is, how high, how steep on either side (all in screen heights).
struct Summit {
    u: f32,
    high: f32,
    left: f32,
    right: f32,
    seed: f32,
    /// 0 far, 1 near
    near: f32,
}

impl Summit {
    fn at(&self, u: f32) -> f32 {
        let d = u - self.u;
        let rough = fbm(u * 30.0 + self.seed, self.seed, 0.0, 6, 60) - 0.5;
        let broad = fbm(u * 8.0 + self.seed, self.seed, 5.0, 2, 65) - 0.5;
        let away = d.abs().min(0.25);
        // steep at the top, gentler below
        let fall = away.powf(0.88) * if d > 0.0 { self.right } else { self.left };
        self.high - fall + rough * (0.012 + 0.24 * away) + broad * 0.42 * away
    }
}

fn range(half: f32) -> Vec<Summit> {
    let mut rng = Rng(0x3C6E_F372);
    let mut v = vec![];
    let mut u = -half - 0.2;
    while u < half + 0.2 {
        let valley = 0.42 + 0.58 * smooth(0.05, 0.62, (u - 0.12).abs()); // lower in the middle, where the light is
        let near = rng.next();
        let high = (0.055 + 0.175 * rng.next().powf(0.9) * (1.0 - 0.55 * near)) * valley + 0.012;
        let (left, right) = (0.40 + 0.34 * rng.next(), 0.40 + 0.34 * rng.next());
        v.push(Summit { u, high, left, right, seed: rng.next() * 90.0, near });
        u += 0.030 + 0.060 * rng.next();
    }
    v.sort_by(|a, b| a.near.total_cmp(&b.near));
    v
}

fn shore(w: usize, h: usize) -> Img {
    let hf = h as f32;
    let half = w as f32 / hf / 2.0;
    let summits = range(half);
    let mut img = paint(w, h, |x, y| {
        let up = SHORE - (y as f32 + 0.5) / hf;
        let u = (x as f32 - w as f32 / 2.0) / hf;
        if !(-0.002..0.26).contains(&up) {
            return [0.0; 4];
        }
        // the nearest mountain that reaches this high; behind its edge, the next one shows
        let (mut far, mut m) = (0.0f32, &summits[0]);
        for s in &summits {
            let cover = ((s.at(u) - up) * hf + 0.5).clamp(0.0, 1.0);
            far = far.max(cover);
            if cover > 0.5 {
                m = s;
            }
        }
        if far <= 0.0 {
            return [0.0; 4];
        }
        // the crest wanders down from the summit; the face on its left catches the light
        let down = (m.high - up).max(0.0);
        let crest = m.u + (fbm(down * 16.0, m.seed, 1.0, 4, 61) - 0.5) * (0.35 * down + 0.02).min(0.05) * 2.0;
        let side = smooth(0.004, -0.004, u - crest - 0.012 * (fbm(u * 60.0, up * 60.0, 2.0, 3, 62) - 0.5));
        // gullies run outwards from the summit
        let out = (u - m.u) / (down + 0.015);
        let gully = fbm(out * 5.5 + m.seed, down * 7.0, 3.0, 5, 63);
        let grain = fbm(u * 120.0, up * 95.0, 4.0, 4, 64);
        let bare = smooth(0.34, 0.60, gully * 0.68 + grain * 0.32);
        let cover = smooth(0.10, 0.62, up / m.high.max(0.03) + 0.5 * (grain - 0.5));
        [0.0, far, (0.10 + 0.90 * side) * (0.10 + 0.90 * bare) * (0.25 + 0.75 * cover) * (0.62 + 0.38 * m.near), 0.0]
    });
    let mut rng = Rng(0x51AB_70C3);
    // stars: many faint, few bright
    let unit_px = hf / 1200.0;
    for _ in 0..(3400.0 * w as f32 / hf / 1.6) as usize {
        let (x, y) = (rng.next() * w as f32, rng.next() * SHORE * hf);
        let b = 0.05 + 0.95 * rng.next().powi(14);
        let size = (0.55 + 0.75 * b) * unit_px.max(0.6);
        splat(&mut img, x, y, size * 3.2, 3, |d| b.sqrt() * (-(d / size).powi(2) * 0.5).exp());
    }
    // pines along the shore, taller towards the edges of the picture
    let mut u = -half - 0.02;
    while u < half + 0.02 {
        let side = smooth(0.18, half, u.abs());
        let clump = fbm(u * 5.0 + 9.0, 0.0, 0.0, 3, 77);
        let ground = -0.002 + 0.020 * side + 0.010 * clump * side;
        let tall = (0.013 + 0.062 * side.powf(1.3)) * (0.45 + 0.9 * clump) * (0.62 + 0.6 * rng.next());
        pine(&mut img, u * hf + w as f32 / 2.0, (SHORE - ground) * hf, tall * hf, rng.next());
        u += 0.0030 + tall * (0.10 + 0.13 * rng.next());
    }
    for x in 0..w {
        // the ground the pines stand on
        let u = (x as f32 - w as f32 / 2.0) / hf;
        let side = smooth(0.18, half, u.abs());
        let ground = 0.0015 + 0.022 * side + 0.012 * fbm(u * 9.0, 2.0, 0.0, 4, 78) * side;
        for y in ((SHORE - ground - 0.004) * hf) as usize..((SHORE * hf) as usize + 2).min(h) {
            let c = ((y as f32 + 0.5) - (SHORE - ground) * hf + 0.5).clamp(0.0, 1.0);
            let o = (y * w + x) * 4;
            img.px[o] = img.px[o].max(q8(c));
        }
    }
    img
}

/// Brighten channel `ch` around a point.
fn splat(img: &mut Img, x: f32, y: f32, reach: f32, ch: usize, f: impl Fn(f32) -> f32) {
    let (x0, x1) = ((x - reach).floor().max(0.0) as usize, ((x + reach).ceil() as usize).min(img.w));
    let (y0, y1) = ((y - reach).floor().max(0.0) as usize, ((y + reach).ceil() as usize).min(img.h));
    for yy in y0..y1 {
        for xx in x0..x1 {
            let d = ((xx as f32 + 0.5 - x).powi(2) + (yy as f32 + 0.5 - y).powi(2)).sqrt();
            let o = (yy * img.w + xx) * 4 + ch;
            img.px[o] = img.px[o].max(q8(f(d)));
        }
    }
}

/// A pine as a silhouette: branches in tiers, a little uneven. `x`, `base` and `tall` in pixels.
fn pine(img: &mut Img, x: f32, base: f32, tall: f32, seed: f32) {
    let wide = tall * (0.15 + 0.06 * seed);
    let tiers = 7.0 + 6.0 * seed;
    let lean = (seed - 0.5) * 0.05;
    let cover = |px: f32, py: f32| {
        let q = (py - (base - tall)) / tall; // 0 at the tip, 1 at the foot
        if !(0.0..1.0).contains(&q) {
            return 0.0;
        }
        let dx = px - x - lean * (base - py);
        let side = if dx < 0.0 { 0 } else { 1 };
        let tier = q * tiers;
        let ragged = unit(hash3(tier as i32, side, (seed * 1e6) as i32, 5));
        let reach = wide * q.powf(0.85) * (0.45 + 0.55 * tier.fract()) * (0.7 + 0.5 * ragged) + 0.012 * tall;
        (dx.abs() < reach) as u32 as f32
    };
    let (x0, x1) = (((x - wide * 1.4).max(0.0)) as usize, ((x + wide * 1.4 + 2.0).max(0.0) as usize).min(img.w));
    let (y0, y1) = (((base - tall).max(0.0)) as usize, ((base + 1.0).max(0.0) as usize).min(img.h));
    const SUB: [(f32, f32); 8] = [
        (0.06, 0.44),
        (0.19, 0.94),
        (0.31, 0.19),
        (0.44, 0.69),
        (0.56, 0.31),
        (0.69, 0.81),
        (0.81, 0.06),
        (0.94, 0.56),
    ];
    for yy in y0..y1 {
        for xx in x0..x1 {
            let c = SUB.iter().map(|(a, b)| cover(xx as f32 + a, yy as f32 + b)).sum::<f32>() / 8.0;
            let o = (yy * img.w + xx) * 4;
            img.px[o] = img.px[o].max(q8(c));
        }
    }
}

// ------------------------------------------------------------------ Night rain

/// The street outside, far out of focus: lamps, windows, signs, and their light on the wet road. Red, green, blue
/// as light, to be added up.
fn street(w: usize, h: usize) -> Img {
    let hf = h as f32;
    let mut rng = Rng(0x2F6E_2B1D);
    struct Lamp {
        x: f32,
        y: f32,
        r: f32,
        c: [f32; 3],
        long: f32, // the length of its reflection
    }
    let mut lamps = vec![];
    let half = w as f32 / hf / 2.0;
    // two rows of street lamps running to the vanishing point
    for i in 0..9 {
        let z = 1.0 + i as f32 * 0.75;
        for side in [-1.0f32, 1.0] {
            let c = if side < 0.0 { [1.0, 0.62, 0.24] } else { [1.0, 0.70, 0.36] };
            let x = 0.10 + side * (0.95 + 0.05 * rng.next()) / z;
            let k = 1.0 / z.powf(0.35);
            lamps.push(Lamp {
                x,
                y: 0.50 - 0.44 / z,
                r: 0.016 + 0.040 / z,
                c: c.map(|v| v * 0.78 * k),
                long: 0.32 / z,
            });
        }
    }
    // windows and signs of the buildings on both sides
    const SIGNS: [[f32; 3]; 7] = [
        [1.0, 0.30, 0.22],
        [0.20, 0.72, 0.86],
        [1.0, 0.78, 0.48],
        [1.0, 0.72, 0.40],
        [0.95, 0.34, 0.52],
        [0.36, 0.86, 0.62],
        [0.90, 0.86, 0.80],
    ];
    for _ in 0..64 {
        let a = rng.next();
        let x = (if rng.next() < 0.5 { -1.0 } else { 1.0 }) * (0.10 + (half - 0.06) * a.powf(0.75)) + 0.10;
        let y = 0.47 - (0.02 + 0.36 * a) * rng.next();
        let c = SIGNS[(rng.next() * 6.99) as usize];
        let b = 0.12 + 0.46 * rng.next().powi(2);
        let long = 0.10 + 0.14 * rng.next();
        lamps.push(Lamp { x, y, r: 0.012 + 0.020 * a + 0.008 * rng.next(), c: c.map(|v| v * b), long });
    }
    paint(w, h, |px, py| {
        let (x, y) = ((px as f32 + 0.5 - w as f32 / 2.0) / hf, (py as f32 + 0.5) / hf);
        let road = smooth(0.49, 0.66, y);
        let mist = (-((y - 0.47) / 0.16).powi(2)).exp();
        let mut c = [0.006 + 0.024 * mist, 0.009 + 0.019 * mist, 0.019 + 0.022 * mist];
        for l in &lamps {
            let d = ((x - l.x).powi(2) + (y - l.y).powi(2)).sqrt() / l.r;
            let rim = 0.72 + 0.28 * smooth(0.45, 0.95, d);
            let disc = rim * (1.0 - smooth(0.93, 1.07, d));
            let halo = 0.055 * (-d * 0.42).exp();
            // on the road: a tall smear under the lamp
            let sx = (x - l.x) / (l.r * (1.15 + 1.4 * (y - 0.5).max(0.0)));
            let sy = (y - 0.53) / l.long;
            let smear = road * 0.42 * (-sx * sx * 1.1).exp() * (-sy.max(0.0) * 1.7).exp();
            for k in 0..3 {
                c[k] += l.c[k] * (disc + halo + smear);
            }
        }
        // stored as a square root, so dark tones keep their steps
        let [r, g, b] = c.map(|v| (v / 1.6).clamp(0.0, 1.0).sqrt());
        [r, g, b, 1.0]
    })
}

/// Small drops that sit still on the glass. Red and green: which way the surface leans; blue: drop or no drop.
fn droplets(w: usize, h: usize) -> Img {
    let mut img = Img::new(w, h);
    img.px.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[128, 128, 0, 0]));
    let hf = h as f32;
    let unit_px = hf / 1200.0;
    let mut rng = Rng(0x7A31_99E5);
    for i in 0..(5200.0 * w as f32 / hf / 1.6) as usize {
        let big = (1.0 - i as f32 / 5200.0).max(0.0).powi(9);
        let r = (1.4 + 2.6 * rng.next().powi(3) + 7.5 * big * rng.next()) * unit_px;
        let (x, y) = (rng.next() * w as f32, rng.next() * hf);
        let (squash, seed) = (0.92 + 0.35 * rng.next(), rng.next() * 50.0);
        let reach = r * 1.6 + 1.0;
        for yy in (y - reach).max(0.0) as usize..((y + reach) as usize + 1).min(h) {
            for xx in (x - reach).max(0.0) as usize..((x + reach) as usize + 1).min(w) {
                let (dx, dy) = ((xx as f32 + 0.5 - x) / r, (yy as f32 + 0.5 - y) / (r * squash));
                let a = dy.atan2(dx);
                let edge = 1.0 + 0.10 * (a * 2.0 + seed).sin() + 0.06 * (a * 3.0 + seed * 1.7).sin();
                let d = (dx * dx + dy * dy).sqrt() / edge;
                let m = ((1.0 - d) * r + 0.5).clamp(0.0, 1.0);
                if m <= 0.0 {
                    continue;
                }
                let o = (yy * w + xx) * 4;
                let lean = |v: f32| q8(0.5 + 0.5 * (v / edge).clamp(-1.0, 1.0));
                if q8(m) >= img.px[o + 2] {
                    img.px[o..o + 4].copy_from_slice(&[lean(dx), lean(dy), q8(m), q8((r / unit_px) / 12.0)]);
                }
            }
        }
    }
    img
}
