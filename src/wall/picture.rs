//! People's own pictures as wallpapers: shown exactly as they are, with the side bar in matching colours. In dark
//! pictures the small lights (lamps, stars, windows) breathe a little; nothing else ever moves.

use super::image::{self, q8, Img};
use super::noise::Rng;
use super::scenes::{Look, Map, Palette};
use crate::settings::is_key;
use std::path::{Path, PathBuf};
use windows::core::Result;

pub struct Own {
    pub key: String,
    pub label: String,
    pub palette: Palette,
}

fn dir() -> PathBuf {
    crate::paths::paths().data.join("pictures")
}

pub fn file(key: &str) -> PathBuf {
    dir().join(format!("{key}.png"))
}

/// The pictures that were added, oldest first.
pub fn list() -> Vec<Own> {
    let mut v: Vec<_> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let key = name.strip_suffix(".txt").filter(|k| is_key(k))?.to_string();
            let text = std::fs::read_to_string(e.path()).ok()?;
            let (label, colours) = text.split_once('\n')?;
            let n: Vec<u8> = colours.split_whitespace().filter_map(|t| t.parse().ok()).collect();
            if n.len() != 15 || !file(&key).is_file() {
                return None;
            }
            let palette = std::array::from_fn(|i| std::array::from_fn(|c| n[i * 3 + c]));
            let own = Own { key, label: label.trim().chars().take(20).collect(), palette };
            Some((e.metadata().and_then(|m| m.modified()).ok(), own))
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.key.cmp(&b.1.key)));
    v.into_iter().map(|x| x.1).collect()
}

/// Add a picture, fitted to a screen of `w` x `h`. The original file is only read. Returns the new scene's name.
pub fn import(from: &Path, w: u32, h: u32) -> Result<String> {
    let img = image::read(from, Some((w, h)))?;
    let hash = img.px.iter().fold(0xCBF2_9CE4_8422_2325u64, |a, &b| (a ^ b as u64).wrapping_mul(0x100_0000_01B3));
    let key = format!("p{hash:016x}");
    image::write(&file(&key), &img)?;
    let name = from.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let label: String = name.replace(['_', '-'], " ").to_uppercase().chars().filter(|c| !c.is_control()).collect();
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    let label = if label.is_empty() { "PICTURE".into() } else { label };
    let colours: Vec<String> = palette(&img).iter().flatten().map(|v| v.to_string()).collect();
    std::fs::write(dir().join(format!("{key}.txt")), format!("{label}\n{}\n", colours.join(" ")))?;
    Ok(key)
}

/// Take a picture out of the picker. Only Deskslab's own copy is deleted.
pub fn remove(key: &str) {
    if is_key(key) && key.starts_with('p') {
        let _ = std::fs::remove_file(dir().join(format!("{key}.txt")));
        let _ = std::fs::remove_file(file(key));
    }
}

/// `None` when nothing in the picture should move: then it is simply the Windows wallpaper, at no cost at all.
pub fn look(key: &str) -> Result<Option<Look>> {
    let img = image::read(&file(key), None)?;
    let Some(lights) = lights(&img) else { return Ok(None) };
    let maps = vec![Map { img, rgba: false, mips: true }, Map { img: lights, rgba: true, mips: false }];
    Ok(Some(Look { shader: include_str!("shaders/picture.hlsl").into(), maps, soft: 0, mirror: true }))
}

// ------------------------------------------------------------------ the lights

/// Find small bright spots with dark around them. Returns a map (r strength, g phase, b pace), or `None` when there
/// are too few to be anything but a glint in someone's eye.
fn lights(img: &Img) -> Option<Img> {
    let step = (img.h / 600).max(1);
    let (w, h) = (img.w / step, img.h / step);
    if w < 16 || h < 16 {
        return None;
    }
    // brightness: the brightest pixel of each block, so small lights are not averaged away
    let luma = |p: &[u8]| (0.07 * p[0] as f32 + 0.72 * p[1] as f32 + 0.21 * p[2] as f32) / 255.0;
    let mut l = vec![0f32; w * h];
    for y in 0..h * step {
        for x in 0..w * step {
            let i = y / step * w + x / step;
            l[i] = l[i].max(luma(&img.px[(y * img.w + x) * 4..]));
        }
    }
    let mut sorted = l.clone();
    sorted.sort_by(f32::total_cmp);
    if sorted[sorted.len() / 2] > 0.42 {
        return None; // a bright picture
    }
    let around = blur(&l, w, h, h / 24);
    let lit = |i: usize| l[i] > 0.64 && l[i] - around[i] > 0.28 && around[i] < 0.40;
    let mut seen = vec![false; w * h];
    let mut map = Img::new(w, h);
    let (mut rng, mut found, mut stack) = (Rng(0x1F35_77AB), 0, vec![]);
    for start in 0..w * h {
        if seen[start] || !lit(start) {
            continue;
        }
        let (mut n, mut sx, mut sy) = (0usize, 0usize, 0usize);
        let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
        seen[start] = true;
        stack.push(start);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            (n, sx, sy) = (n + 1, sx + x, sy + y);
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            for (ok, j) in
                [(x > 0, i.wrapping_sub(1)), (x + 1 < w, i + 1), (y > 0, i.wrapping_sub(w)), (y + 1 < h, i + w)]
            {
                if ok && !seen[j] && lit(j) {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        // a light is small and roughly round; letters, edges and the moon are not
        let (bw, bh) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
        let r = (n as f32 / std::f32::consts::PI).sqrt();
        if n < 3 || r > h as f32 / 34.0 || bw.max(bh) > 2.6 * bw.min(bh) || (n as f32) < 0.45 * bw * bh {
            continue;
        }
        found += 1;
        let (cx, cy) = (sx as f32 / n as f32, sy as f32 / n as f32);
        let (phase, pace) = (q8(rng.next()), q8(rng.next()));
        let reach = r * 2.6 + 2.0;
        for y in (cy - reach).max(0.0) as usize..((cy + reach) as usize + 1).min(h) {
            for x in (cx - reach).max(0.0) as usize..((cx + reach) as usize + 1).min(w) {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                let t = ((reach - d) / (reach - r)).clamp(0.0, 1.0);
                let s = q8(t * t * (3.0 - 2.0 * t));
                let o = (y * w + x) * 4;
                if s > map.px[o] {
                    map.px[o..o + 4].copy_from_slice(&[s, phase, pace, 255]);
                }
            }
        }
    }
    (found >= 4).then_some(map)
}

/// The average over a square around each pixel.
fn blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut sum = vec![0f64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0f64;
        for x in 0..w {
            row += v[y * w + x] as f64;
            sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1] + row;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let (a, b) = (y.saturating_sub(r), (y + r + 1).min(h));
        for x in 0..w {
            let (c, d) = (x.saturating_sub(r), (x + r + 1).min(w));
            let at = |yy: usize, xx: usize| sum[yy * (w + 1) + xx];
            out[y * w + x] = ((at(b, d) - at(a, d) - at(b, c) + at(a, c)) / ((b - a) * (d - c)) as f64) as f32;
        }
    }
    out
}

// ------------------------------------------------------------------ the colours

/// Lightness, chroma, hue (Oklab, in which equal steps look equal).
fn to_lch(p: &[u8]) -> [f32; 3] {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let (b, g, r) = (lin(p[0]), lin(p[1]), lin(p[2]));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, a.hypot(bb), bb.atan2(a)]
}

/// Back to red, green, blue; colours a screen can't show lose strength until it can.
fn from_lch(l: f32, mut c: f32, h: f32) -> [u8; 3] {
    loop {
        let (a, b) = (c * h.cos(), c * h.sin());
        let lms = [
            l + 0.396_337_78 * a + 0.215_803_76 * b,
            l - 0.105_561_346 * a - 0.063_854_17 * b,
            l - 0.089_484_18 * a - 1.291_485_5 * b,
        ]
        .map(|v| v * v * v);
        let rgb = [
            4.076_741_7 * lms[0] - 3.307_711_6 * lms[1] + 0.230_969_94 * lms[2],
            -1.268_438 * lms[0] + 2.609_757_4 * lms[1] - 0.341_319_38 * lms[2],
            -0.004_196_086 * lms[0] - 0.703_418_6 * lms[1] + 1.707_614_7 * lms[2],
        ];
        if c < 0.004 || rgb.iter().all(|v| (-0.001..=1.001).contains(v)) {
            return rgb.map(|v| {
                let v = v.clamp(0.0, 1.0);
                q8(if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 })
            });
        }
        c *= 0.94;
    }
}

/// Side bar colours that belong to the picture, always with enough contrast to read.
fn palette(img: &Img) -> Palette {
    const BINS: usize = 36;
    let mut hues = [0f32; BINS];
    let (mut dark, mut chroma, mut n) = ([0f32; 2], 0.0, 0.0);
    let step = (img.w * img.h / 40_000).max(1);
    for p in img.px.chunks_exact(4).step_by(step) {
        let [l, c, h] = to_lch(p);
        let bin = ((h / std::f32::consts::TAU).rem_euclid(1.0) * BINS as f32) as usize % BINS;
        if (0.25..0.96).contains(&l) {
            hues[bin] += c.powf(1.6) * (0.3 + l);
        }
        if l < 0.4 {
            dark = [dark[0] + c * h.cos(), dark[1] + c * h.sin()];
        }
        chroma += c;
        n += 1.0;
    }
    let smooth: Vec<f32> =
        (0..BINS).map(|i| hues[(i + BINS - 1) % BINS] * 0.5 + hues[i] + hues[(i + 1) % BINS] * 0.5).collect();
    let best = (0..BINS).max_by(|&a, &b| smooth[a].total_cmp(&smooth[b])).unwrap_or(0);
    let hue = |bin: usize| (bin as f32 + 0.5) / BINS as f32 * std::f32::consts::TAU;
    // a black and white picture gets a quiet bar
    let strength = (chroma / n / 0.045).clamp(0.12, 1.0);
    let second = (0..BINS)
        .filter(|&b| {
            (b as i32 - best as i32).rem_euclid(BINS as i32).min((best as i32 - b as i32).rem_euclid(BINS as i32)) >= 5
        })
        .max_by(|&a, &b| smooth[a].total_cmp(&smooth[b]))
        .filter(|&b| smooth[b] > 0.2 * smooth[best])
        .unwrap_or(best);
    let shade = dark[1].atan2(dark[0]);
    [
        from_lch(0.145, 0.016 * strength, shade),
        from_lch(0.255, 0.024 * strength, shade),
        from_lch(0.962, 0.014 * strength, hue(best)),
        from_lch(0.765, 0.155 * strength, hue(best)),
        from_lch(0.430, 0.105 * strength, hue(second)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(f: impl Fn(usize, usize) -> [u8; 3]) -> Img {
        let mut i = Img::new(480, 300);
        for (n, p) in i.px.chunks_exact_mut(4).enumerate() {
            let [r, g, b] = f(n % 480, n / 480);
            p.copy_from_slice(&[b, g, r, 255]);
        }
        i
    }
    fn near(x: usize, y: usize, cx: usize, cy: usize, r: usize) -> bool {
        x.abs_diff(cx).pow(2) + y.abs_diff(cy).pow(2) < r * r
    }

    #[test]
    fn colours_survive_the_round_trip() {
        for c in [[255u8, 255, 255], [0, 0, 0], [200, 40, 90], [12, 130, 220], [90, 200, 60]] {
            let [l, ch, h] = to_lch(&[c[2], c[1], c[0], 255]);
            let back = from_lch(l, ch, h);
            assert!(back.iter().zip(c).all(|(a, b)| a.abs_diff(b) <= 3), "{c:?} -> {back:?}");
        }
    }

    #[test]
    fn text_on_the_bar_is_readable_for_any_picture() {
        let lum = |c: [u8; 3]| {
            let l = c.map(|v| (v as f32 / 255.0).powf(2.2));
            0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
        };
        for i in 0..64u32 {
            let c = [(i % 4 * 85) as u8, (i / 4 % 4 * 85) as u8, (i / 16 * 85) as u8];
            let p = palette(&picture(|x, _| if x % 3 == 0 { [20, 20, 30] } else { c }));
            for (a, b) in [(2, 0), (2, 1), (3, 0)] {
                let ratio = (lum(p[a]) + 0.05) / (lum(p[b]) + 0.05);
                assert!(ratio > 6.0, "{c:?}: {:?} on {:?} = {ratio}", p[a], p[b]);
            }
        }
    }

    #[test]
    fn lamps_breathe_but_nothing_else() {
        let lamps = [(60, 60), (200, 90), (330, 40), (400, 200), (120, 220)];
        let night =
            picture(
                |x, y| {
                    if lamps.iter().any(|&(a, b)| near(x, y, a, b, 4)) {
                        [255, 230, 180]
                    } else {
                        [18, 20, 34]
                    }
                },
            );
        let m = lights(&night).expect("lamps are found");
        let at = |x: usize, y: usize| m.px[(y * m.w + x) * 4];
        assert!(lamps.iter().all(|&(x, y)| at(x, y) > 240));
        assert_eq!(at(260, 250), 0);
        let day = picture(|x, y| if near(x, y, 100, 100, 5) { [255; 3] } else { [170, 190, 210] });
        assert!(lights(&day).is_none(), "daylight");
        let face =
            picture(|x, y| if near(x, y, 200, 100, 3) || near(x, y, 260, 100, 3) { [250; 3] } else { [40, 30, 28] });
        assert!(lights(&face).is_none(), "the glints in two eyes");
        let stripes = picture(|_, y| if y % 60 < 3 { [255; 3] } else { [10; 3] });
        assert!(lights(&stripes).is_none(), "lines");
    }
}
