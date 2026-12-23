//! Drawing for the side bar and the window: Direct2D on the processor, into a bitmap Windows then shows.
//! Small surfaces are quick to draw this way, and no graphics driver has to be loaded for them.

use crate::wall::image::Img;
use std::collections::HashMap;
use std::mem::size_of;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub type Rect = D2D_RECT_F;
pub type Color = D2D1_COLOR_F;
pub type Font = IDWriteTextFormat;

pub const fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
    Rect { left, top, right, bottom }
}

pub fn inside(r: &Rect, x: f32, y: f32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// The same colour, more see-through.
pub fn fade(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Face {
    /// Condensed capitals and numbers.
    Head,
    Body,
    Icons,
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Gfx {
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    /// Font families that this version of Windows really has, by `Face`.
    faces: [&'static str; 3],
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            let d2d = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = None;
            dw.GetSystemFontCollection(&mut fonts, false)?;
            let has = |name: &str| {
                let (mut at, mut found) = (0, BOOL(0));
                let look = fonts.as_ref().map(|f| f.FindFamilyName(&HSTRING::from(name), &mut at, &mut found));
                matches!(look, Some(Ok(()))) && found.as_bool()
            };
            // Windows 11 names first, then their Windows 10 equivalents
            let pick = |names: &[&'static str]| names.iter().copied().find(|n| has(n)).unwrap_or("Segoe UI");
            let faces = [
                pick(&["Bahnschrift", "Segoe UI"]),
                pick(&["Segoe UI Variable Text", "Segoe UI"]),
                pick(&["Segoe Fluent Icons", "Segoe MDL2 Assets", "Segoe UI Symbol"]),
            ];
            Ok(Self { d2d, dw, faces })
        }
    }

    /// `narrow`: 3 condensed, 4 a little condensed, 5 normal.
    pub fn font(&self, face: Face, size: f32, weight: i32, narrow: i32, align: Align) -> Result<Font> {
        unsafe {
            let f = self.dw.CreateTextFormat(
                &HSTRING::from(self.faces[face as usize]),
                None,
                DWRITE_FONT_WEIGHT(weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH(narrow),
                size,
                w!("en-us"),
            )?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let dots = self.dw.CreateEllipsisTrimmingSign(&f)?;
            let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            f.SetTrimming(&trim, &dots)?;
            Ok(f)
        }
    }

    /// For running text: starts at the top of its box and wraps.
    pub fn paragraph(&self, size: f32) -> Result<Font> {
        let f = self.font(Face::Body, size, 400, 5, Align::Left)?;
        unsafe {
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, size * 1.5, size * 1.17)?;
        }
        Ok(f)
    }

    fn layout(&self, s: &str, f: &Font, w: f32, h: f32, track: f32) -> Option<IDWriteTextLayout> {
        let t: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let l = self.dw.CreateTextLayout(&t, f, w.max(1.0), h.max(1.0)).ok()?;
            if track != 0.0 {
                let all = DWRITE_TEXT_RANGE { startPosition: 0, length: t.len() as u32 };
                let _ = l.cast::<IDWriteTextLayout1>().and_then(|l| l.SetCharacterSpacing(0.0, track, 0.0, all));
            }
            Some(l)
        }
    }

    /// Width of a line of text with `track` extra pixels after every character.
    pub fn width(&self, s: &str, f: &Font, track: f32) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        match self.layout(s, f, 8000.0, 400.0, track) {
            Some(l) if unsafe { l.GetMetrics(&mut m) }.is_ok() => m.widthIncludingTrailingWhitespace,
            _ => 0.0,
        }
    }

    /// Height of a paragraph `w` wide.
    pub fn height(&self, s: &str, f: &Font, w: f32) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        match self.layout(s, f, w, 8000.0, 0.0) {
            Some(l) if unsafe { l.GetMetrics(&mut m) }.is_ok() => m.height,
            _ => 0.0,
        }
    }
}

const PIXELS: D2D1_PIXEL_FORMAT =
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

fn info(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top row first
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

pub struct Surface {
    hwnd: HWND,
    dc: HDC,
    bmp: HBITMAP,
    first: HGDIOBJ,
    pub w: i32,
    pub h: i32,
    rt: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    pictures: HashMap<String, ID2D1Bitmap>,
    /// Opacity of the whole (layered) window.
    pub alpha: u8,
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.first);
            let _ = DeleteObject(self.bmp);
            let _ = DeleteDC(self.dc);
        }
    }
}

impl Surface {
    pub fn new(g: &Gfx, hwnd: HWND, w: i32, h: i32) -> Result<Self> {
        unsafe {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: PIXELS,
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = g.d2d.CreateDCRenderTarget(&props)?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt.CreateSolidColorBrush(&Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(screen);
            ReleaseDC(None, screen);
            let mut bits = std::ptr::null_mut();
            let (w, h) = (w.max(1), h.max(1));
            let bmp = match CreateDIBSection(dc, &info(w, h), DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            let first = SelectObject(dc, bmp);
            Ok(Self { hwnd, dc, bmp, first, w, h, rt, brush, pictures: HashMap::new(), alpha: 255 })
        }
    }

    /// What was drawn, as a picture (for the documentation, and for checks without looking at the screen).
    pub fn image(&self) -> Img {
        let mut img = Img::new(self.w as usize, self.h as usize);
        unsafe {
            let _ = GdiFlush();
            GetDIBits(
                self.dc,
                self.bmp,
                0,
                self.h as u32,
                Some(img.px.as_mut_ptr() as _),
                &mut info(self.w, self.h),
                DIB_RGB_COLORS,
            );
        }
        img
    }

    pub fn begin(&self, back: Color) {
        unsafe {
            let _ = self.rt.BindDC(self.dc, &RECT { left: 0, top: 0, right: self.w, bottom: self.h });
            self.rt.BeginDraw();
            self.rt.Clear(Some(&back));
        }
    }

    fn end(&mut self) {
        if unsafe { self.rt.EndDraw(None, None) }.is_err() {
            self.pictures.clear(); // they belong to the lost device; they are read again when needed
        }
    }

    /// Finish, and put the picture into an ordinary window.
    pub fn end_window(&mut self) {
        self.end();
        unsafe {
            let dc = GetDC(self.hwnd);
            self.paint(dc);
            ReleaseDC(self.hwnd, dc);
        }
    }

    pub fn paint(&self, to: HDC) {
        let _ = unsafe { BitBlt(to, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY) };
    }

    /// Finish, and show the picture as a see-through window at `x`, `y`.
    pub fn end_layered(&mut self, x: i32, y: i32) {
        self.end();
        unsafe {
            let (from, to) = (POINT::default(), POINT { x, y });
            let size = SIZE { cx: self.w, cy: self.h };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: self.alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let show = || {
                let (to, size, from) = (Some(&to as _), Some(&size as _), Some(&from as _));
                UpdateLayeredWindow(self.hwnd, None, to, size, self.dc, from, COLORREF(0), Some(&blend), ULW_ALPHA)
            };
            if show().is_err() {
                // Some screen tools switch windows to one opacity for all pixels, and Windows then refuses this call
                // until the window has been made layered anew.
                let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as isize));
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
                let _ = show();
            }
        }
    }

    pub fn clip(&self, r: Rect) {
        unsafe { self.rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED) };
    }

    pub fn unclip(&self) {
        unsafe { self.rt.PopAxisAlignedClip() };
    }

    pub fn fill(&self, r: Rect, c: Color) {
        unsafe {
            self.brush.SetColor(&c);
            self.rt.FillRectangle(&r, &self.brush);
        }
    }

    pub fn dot(&self, x: f32, y: f32, radius: f32, c: Color) {
        unsafe {
            self.brush.SetColor(&c);
            let e = D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: radius, radiusY: radius };
            self.rt.FillEllipse(&e, &self.brush);
        }
    }

    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, c: Color, w: f32) {
        unsafe {
            self.brush.SetColor(&c);
            self.rt.DrawLine(D2D_POINT_2F { x: x1, y: y1 }, D2D_POINT_2F { x: x2, y: y2 }, &self.brush, w, None);
        }
    }

    fn shape(&self, pts: &[(f32, f32)]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let geo = self.rt.GetFactory()?.CreatePathGeometry()?;
            let sink = geo.Open()?;
            let p: Vec<D2D_POINT_2F> = pts.iter().map(|&(x, y)| D2D_POINT_2F { x, y }).collect();
            sink.BeginFigure(p[0], D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&p[1..]);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            Ok(geo)
        }
    }

    pub fn fill_poly(&self, pts: &[(f32, f32)], c: Color) {
        if let Ok(geo) = self.shape(pts) {
            unsafe {
                self.brush.SetColor(&c);
                self.rt.FillGeometry(&geo, &self.brush, None);
            }
        }
    }

    pub fn stroke_poly(&self, pts: &[(f32, f32)], c: Color, w: f32) {
        if let Ok(geo) = self.shape(pts) {
            unsafe {
                self.brush.SetColor(&c);
                self.rt.DrawGeometry(&geo, &self.brush, w, None);
            }
        }
    }

    pub fn text(&self, g: &Gfx, s: &str, f: &Font, r: Rect, c: Color, track: f32) {
        let Some(l) = g.layout(s, f, r.right - r.left, r.bottom - r.top, track) else { return };
        unsafe {
            self.brush.SetColor(&c);
            let at = D2D_POINT_2F { x: r.left, y: r.top };
            self.rt.DrawTextLayout(at, &l, &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }

    /// Draw a picture, reading it with `load` the first time. `false` when it can't be read.
    pub fn picture(&mut self, key: &str, r: Rect, opacity: f32, load: impl FnOnce() -> Option<Img>) -> bool {
        if !self.pictures.contains_key(key) {
            let props = D2D1_BITMAP_PROPERTIES { pixelFormat: PIXELS, dpiX: 96.0, dpiY: 96.0 };
            let Some(b) = load().and_then(|i| {
                let size = D2D_SIZE_U { width: i.w as u32, height: i.h as u32 };
                unsafe { self.rt.CreateBitmap(size, Some(i.px.as_ptr() as _), i.w as u32 * 4, &props) }.ok()
            }) else {
                return false;
            };
            self.pictures.insert(key.into(), b);
        }
        if let Some(b) = self.pictures.get(key) {
            unsafe { self.rt.DrawBitmap(b, Some(&r), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) };
        }
        true
    }
}
