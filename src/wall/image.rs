//! Pictures in memory, and reading and writing them with Windows' own decoder (WIC).

use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::{E_FAIL, GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

/// BGRA, eight bits each; premultiplied where there is transparency.
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

pub fn q8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

impl Img {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![0; w * h * 4] }
    }

    /// Light: premultiplied, with the brightest channel as alpha, so it reads as glow over anything.
    pub fn light(&mut self, x: usize, y: usize, c: [f32; 3], dither: f32) {
        let q = |v: f32| ((v + dither).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let o = (y * self.w + x) * 4;
        let (r, g, b) = (q(c[0]), q(c[1]), q(c[2]));
        self.px[o..o + 4].copy_from_slice(&[b, g, r, r.max(g).max(b)]);
    }
}

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// How the camera was held (EXIF), as the turn that puts the picture upright.
unsafe fn upright(frame: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    let read = || -> Option<u16> {
        let m = frame.GetMetadataQueryReader().ok()?;
        for q in [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}"), w!("System.Photo.Orientation")] {
            let mut v = Default::default();
            if m.GetMetadataByName(q, &mut v).is_ok() {
                if let Ok(n) = u16::try_from(&v) {
                    return Some(n);
                }
            }
        }
        None
    };
    match read() {
        Some(2) => WICBitmapTransformFlipHorizontal,
        Some(3) => WICBitmapTransformRotate180,
        Some(4) => WICBitmapTransformFlipVertical,
        Some(5) => WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0),
        Some(6) => WICBitmapTransformRotate90,
        Some(7) => WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0),
        Some(8) => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}

/// Read a picture file. With `cover`, it is cropped around the middle and shrunk to fill that size (a picture that
/// is smaller than that keeps its own pixels).
pub fn read(path: &Path, cover: Option<(u32, u32)>) -> Result<Img> {
    unsafe {
        let wic = factory()?;
        let name = HSTRING::from(path);
        let dec = wic.CreateDecoderFromFilename(&name, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        decode(&wic, &dec, cover)
    }
}

/// Read a picture that is part of the program.
pub fn read_bytes(bytes: &'static [u8], cover: Option<(u32, u32)>) -> Result<Img> {
    unsafe {
        let wic = factory()?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let dec = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)?;
        decode(&wic, &dec, cover)
    }
}

unsafe fn decode(wic: &IWICImagingFactory, dec: &IWICBitmapDecoder, cover: Option<(u32, u32)>) -> Result<Img> {
    unsafe {
        let frame = dec.GetFrame(0)?;
        let turn = upright(&frame);
        let mut src: IWICBitmapSource = frame.cast()?;
        let (mut w, mut h) = (0, 0);
        if turn != WICBitmapTransformRotate0 {
            // a turned picture is read out of order: decode it once first
            let whole = wic.CreateBitmapFromSource(&src, WICBitmapCacheOnLoad)?;
            let t = wic.CreateBitmapFlipRotator()?;
            t.Initialize(&whole, turn)?;
            src = t.cast()?;
        }
        src.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || w as u64 * h as u64 > 400_000_000 {
            return Err(Error::new(E_FAIL, "the picture is empty or far too large"));
        }
        if let Some((tw, th)) = cover {
            let k = (tw as f64 / w as f64).max(th as f64 / h as f64);
            let (cw, ch) = ((tw as f64 / k).round().clamp(1.0, w as f64), (th as f64 / k).round().clamp(1.0, h as f64));
            let clip = wic.CreateBitmapClipper()?;
            let (cw, ch) = (cw as i32, ch as i32);
            let rect = WICRect { X: (w as i32 - cw) / 2, Y: (h as i32 - ch) / 2, Width: cw, Height: ch };
            clip.Initialize(&src, &rect)?;
            src = clip.cast()?;
            (w, h) = (cw as u32, ch as u32);
            if k < 1.0 {
                let s = wic.CreateBitmapScaler()?;
                s.Initialize(&src, tw, th, WICBitmapInterpolationModeFant)?;
                src = s.cast()?;
                (w, h) = (tw, th);
            }
        }
        let conv = wic.CreateFormatConverter()?;
        conv.Initialize(
            &src,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None::<&IWICPalette>,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut img = Img::new(w as usize, h as usize);
        conv.CopyPixels(std::ptr::null(), w * 4, &mut img.px)?;
        Ok(img)
    }
}

/// Write a picture as PNG (or JPEG, going by the file name), beside the old one first and then swapped in.
pub fn write(path: &Path, img: &Img) -> Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let new = path.with_extension("new");
    let jpeg = path.extension().is_some_and(|x| x == "jpg");
    let bgr: Vec<u8> = img.px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    unsafe {
        let wic = factory()?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(new.as_path()), GENERIC_WRITE.0)?;
        let kind = if jpeg { GUID_ContainerFormatJpeg } else { GUID_ContainerFormatPng };
        let enc = wic.CreateEncoder(&kind, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(|| Error::from(E_FAIL))?;
        frame.Initialize(None)?;
        frame.SetSize(img.w as u32, img.h as u32)?;
        let mut fmt = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut fmt)?;
        frame.WritePixels(img.h as u32, (img.w * 3) as u32, &bgr)?;
        frame.Commit()?;
        enc.Commit()?;
    }
    std::fs::rename(&new, path)?;
    Ok(())
}
