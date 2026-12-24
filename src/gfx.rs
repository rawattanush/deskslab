//! Drawing for the side bar and the window: Direct2D on the processor, into a bitmap Windows then shows.
//! Small surfaces are quick to draw this way, and no graphics driver has to be loaded for them.

use crate::wall::image::Img;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, transmute_copy, ManuallyDrop};
use std::rc::Rc;
use windows::core::*;
use windows::Foundation::Numerics::Matrix3x2;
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

/// Glyphs of one font in a row, placed from the top left of their text's box.
struct Run {
    face: Option<IDWriteFontFace>,
    size: f32,
    x: f32,
    y: f32,
    glyphs: Box<[u16]>,
    steps: Box<[f32]>,
    shifts: Box<[DWRITE_GLYPH_OFFSET]>,
    sideways: BOOL,
    level: u32,
}

/// A text that has been laid out.
struct Line {
    text: Box<str>,
    font: Font,
    w: f32,
    h: f32,
    track: f32,
    /// In any box from this width on it looks the same.
    fits: f32,
    /// How wide the text is.
    wide: f32,
    /// Does it reach the edge of its box, or stick out?
    clip: bool,
    runs: Vec<Run>,
}

/// More than any page of the window or the bar shows at once.
const LINES: usize = 128;

impl Line {
    fn new(g: &Gfx, s: &str, f: &Font, w: f32, h: f32, track: f32) -> Option<Self> {
        let l = g.layout(s, f, w, h, track)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        let runs = Rc::new(RefCell::new(vec![]));
        let to: IDWriteTextRenderer = Glyphs(runs.clone()).into();
        let (over, whole);
        let mut line = [DWRITE_LINE_METRICS::default()];
        unsafe {
            l.GetMetrics(&mut m).ok()?;
            over = l.GetOverhangMetrics().ok()?;
            l.Draw(None, &to, 0.0, 0.0).ok()?;
            // one line from the left that was not cut short: a wider box changes nothing
            whole = f.GetWordWrapping() == DWRITE_WORD_WRAPPING_NO_WRAP
                && f.GetTextAlignment() == DWRITE_TEXT_ALIGNMENT_LEADING
                && l.GetLineMetrics(Some(&mut line), &mut 0).is_ok()
                && !line[0].isTrimmed.as_bool();
        }
        let wide = m.widthIncludingTrailingWhitespace;
        Some(Self {
            text: s.into(),
            font: f.clone(),
            w,
            h,
            track,
            fits: if whole && wide + 1.0 <= w { wide + 1.0 } else { f32::INFINITY },
            wide,
            clip: [over.left, over.top, over.right, over.bottom].iter().any(|&o| o > -2.0),
            runs: runs.take(),
        })
    }

    fn is(&self, s: &str, f: &Font, w: f32, h: f32, track: f32) -> bool {
        (self.w == w || self.fits <= w)
            && self.h == h
            && self.track == track
            && self.font.as_raw() == f.as_raw()
            && *self.text == *s
    }
}

/// Takes down which glyphs a text consists of, instead of drawing them.
#[implement(IDWriteTextRenderer)]
struct Glyphs(Rc<RefCell<Vec<Run>>>);

impl IDWritePixelSnapping_Impl for Glyphs_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(TRUE) // that is done when they are drawn
    }
    fn GetCurrentTransform(&self, _: *const c_void, m: *mut DWRITE_MATRIX) -> Result<()> {
        unsafe { *m = DWRITE_MATRIX { m11: 1.0, m22: 1.0, ..Default::default() } };
        Ok(())
    }
    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(1.0)
    }
}

impl IDWriteTextRenderer_Impl for Glyphs_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        _: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        _: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Option<&IUnknown>,
    ) -> Result<()> {
        unsafe {
            let r = &*run;
            let n = r.glyphCount as usize;
            if n == 0 || r.glyphIndices.is_null() || r.glyphAdvances.is_null() {
                return Ok(());
            }
            self.0.borrow_mut().push(Run {
                face: (*r.fontFace).clone(),
                size: r.fontEmSize,
                x,
                y,
                glyphs: std::slice::from_raw_parts(r.glyphIndices, n).into(),
                steps: std::slice::from_raw_parts(r.glyphAdvances, n).into(),
                shifts: match r.glyphOffsets.is_null() {
                    true => Box::default(),
                    false => std::slice::from_raw_parts(r.glyphOffsets, n).into(),
                },
                sideways: r.isSideways,
                level: r.bidiLevel,
            });
        }
        Ok(())
    }
    fn DrawUnderline(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: Option<&IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Option<&IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
    /// The dots at the end of a text that is too long.
    fn DrawInlineObject(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        what: Option<&IDWriteInlineObject>,
        sideways: BOOL,
        right_to_left: BOOL,
        _: Option<&IUnknown>,
    ) -> Result<()> {
        let to: IDWriteTextRenderer = Glyphs(self.0.clone()).into();
        what.map_or(Ok(()), |o| unsafe { o.Draw(None, &to, x, y, sideways, right_to_left, None) })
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
    lines: RefCell<Vec<Line>>,
    /// What the last frame covered, and what this one paints.
    last: RECT,
    part: RECT,
    /// The bitmap holds a complete picture; the window shows one, at this place.
    painted: bool,
    shown: Option<(i32, i32)>,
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
            Ok(Self {
                hwnd,
                dc,
                bmp,
                first,
                w,
                h,
                rt,
                brush,
                pictures: HashMap::new(),
                lines: RefCell::default(),
                last: RECT::default(),
                part: RECT::default(),
                painted: false,
                shown: None,
                alpha: 255,
            })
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

    fn all(&self) -> RECT {
        RECT { left: 0, top: 0, right: self.w, bottom: self.h }
    }

    /// Start a frame that fills the window.
    pub fn begin(&mut self, back: Color) {
        self.part = self.all();
        self.start(back);
    }

    /// Start a frame of a see-through window that draws nothing outside `used`. Only that and what the last frame
    /// covered is painted: most of the window is empty, and clearing it was a good part of the work.
    pub fn begin_layered(&mut self, used: Rect) {
        let used = RECT {
            left: (used.left.floor() as i32 - 2).clamp(0, self.w),
            top: (used.top.floor() as i32 - 2).clamp(0, self.h),
            right: if used.right > used.left { (used.right.ceil() as i32 + 2).clamp(0, self.w) } else { 0 },
            bottom: (used.bottom.ceil() as i32 + 2).clamp(0, self.h),
        };
        let empty = |r: &RECT| r.right <= r.left || r.bottom <= r.top;
        let last = std::mem::replace(&mut self.last, used);
        self.part = match (empty(&used), empty(&last)) {
            _ if !self.painted => self.all(),
            (true, true) => RECT { left: 0, top: 0, right: 1, bottom: 1 },
            (true, false) => last,
            (false, true) => used,
            (false, false) => RECT {
                left: used.left.min(last.left),
                top: used.top.min(last.top),
                right: used.right.max(last.right),
                bottom: used.bottom.max(last.bottom),
            },
        };
        self.part = coarse(self.part, self.w, self.h);
        self.start(Color::default());
    }

    fn start(&self, back: Color) {
        unsafe {
            let _ = self.rt.BindDC(self.dc, &self.part);
            self.rt.BeginDraw();
            // the target is just that part, but everything is drawn in the window's own coordinates
            let (x, y) = (-self.part.left as f32, -self.part.top as f32);
            self.rt.SetTransform(&Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: x, M32: y });
            self.rt.Clear(Some(&back));
        }
    }

    fn end(&mut self) {
        self.painted = unsafe { self.rt.EndDraw(None, None) }.is_ok();
        if !self.painted {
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
        let old = self.shown.replace((x, y)) == Some((x, y));
        if old && self.show(x, y, Some(self.part)) || self.show(x, y, None) {
            return;
        }
        // Some screen tools switch windows to one opacity for all pixels, and Windows then refuses this call until the
        // window has been made layered anew.
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as isize));
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        }
        if !self.show(x, y, None) {
            self.shown = None;
        }
    }

    /// Give Windows the picture, or only the changed `part` of it.
    fn show(&self, x: i32, y: i32, part: Option<RECT>) -> bool {
        let (from, to, size) = (POINT::default(), POINT { x, y }, SIZE { cx: self.w, cy: self.h });
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: self.alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let i = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &to,
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &from,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: part.as_ref().map_or(std::ptr::null(), |r| r),
            ..Default::default()
        };
        unsafe { UpdateLayeredWindowIndirect(self.hwnd, &i) }.as_bool()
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

    /// Draw a text, and return how wide it is. Laying it out is most of the work, so the result is kept: not Windows'
    /// own text object, which takes 18 KB, but only which glyphs go where.
    pub fn text(&self, g: &Gfx, s: &str, f: &Font, r: Rect, c: Color, track: f32) -> f32 {
        let (w, h) = ((r.right - r.left).max(1.0), (r.bottom - r.top).max(1.0));
        let mut lines = self.lines.borrow_mut();
        match lines.iter().position(|l| l.is(s, f, w, h, track)) {
            Some(i) => lines[i..].rotate_left(1), // the ones in use stay longest
            None => {
                let Some(l) = Line::new(g, s, f, w, h, track) else { return 0.0 };
                if lines.len() >= LINES {
                    lines.remove(0);
                }
                lines.push(l);
            }
        }
        let Some(l) = lines.last() else { return 0.0 };
        if l.clip {
            // with a soft edge, as Windows does it
            unsafe { self.rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        }
        for run in &l.runs {
            // everything in here stays with `run`, so it must not be released
            let glyphs = ManuallyDrop::new(DWRITE_GLYPH_RUN {
                fontFace: unsafe { transmute_copy(&run.face) },
                fontEmSize: run.size,
                glyphCount: run.glyphs.len() as u32,
                glyphIndices: run.glyphs.as_ptr(),
                glyphAdvances: run.steps.as_ptr(),
                glyphOffsets: if run.shifts.is_empty() { std::ptr::null() } else { run.shifts.as_ptr() },
                isSideways: run.sideways,
                bidiLevel: run.level,
            });
            // the letters stand on a whole pixel, also as Windows does it
            let at = D2D_POINT_2F { x: r.left + run.x, y: (r.top + run.y + 0.5).floor() };
            unsafe {
                self.brush.SetColor(&c);
                self.rt.DrawGlyphRun(at, &*glyphs, &self.brush, DWRITE_MEASURING_MODE_NATURAL);
            }
        }
        if l.clip {
            self.unclip();
        }
        l.wide
    }

    /// Give back the memory of the texts drawn so far.
    pub fn forget_lines(&self) {
        *self.lines.borrow_mut() = vec![];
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

#[cfg(test)]
impl Surface {
    /// Paint everything in the next frame.
    pub fn repaint(&mut self) {
        self.painted = false;
    }

    /// `text`, drawn by Windows itself.
    fn text_by_windows(&self, g: &Gfx, s: &str, f: &Font, r: Rect, c: Color, track: f32) {
        let l = g.layout(s, f, r.right - r.left, r.bottom - r.top, track).unwrap();
        unsafe {
            self.brush.SetColor(&c);
            self.rt.DrawTextLayout(D2D_POINT_2F { x: r.left, y: r.top }, &l, &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
}

/// The part of a `w` by `h` window to paint, rounded out to quarters. Windows makes a new drawing surface for every new
/// size, and the dozens of sizes of one opening left its memory in pieces: 8 MB more after a thousand openings.
fn coarse(r: RECT, w: i32, h: i32) -> RECT {
    let (x, y) = ((w + 3) / 4, (h + 3) / 4);
    let up = |v: i32, step: i32, most: i32| ((v + step - 1) / step * step).min(most);
    RECT { left: r.left / x * x, top: r.top / y * y, right: up(r.right, x, w), bottom: up(r.bottom, y, h) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_painted_part_has_few_sizes_and_covers_what_changed() {
        for (w, h) in [(1, 1), (3, 5), (460, 1200), (575, 1501), (1000, 2160)] {
            let mut sizes = std::collections::HashSet::new();
            for i in 0..20_000 {
                let (l, t) = (i * 7 % w, i * 13 % h);
                let r = RECT { left: l, top: t, right: l + 1 + i * 31 % (w - l), bottom: t + 1 + i * 17 % (h - t) };
                let c = coarse(r, w, h);
                assert!(0 <= c.left && c.left <= r.left && r.right <= c.right && c.right <= w, "{r:?} {c:?}");
                assert!(0 <= c.top && c.top <= r.top && r.bottom <= c.bottom && c.bottom <= h, "{r:?} {c:?}");
                sizes.insert((c.left, c.top, c.right, c.bottom));
            }
            assert!(sizes.len() <= 100, "{}", sizes.len());
        }
    }

    #[test]
    fn kept_texts_look_like_new_ones() {
        let g = Gfx::new().unwrap();
        let mut surf = Surface::new(&g, HWND::default(), 420, 260).unwrap();
        let fonts = [
            g.font(Face::Head, 20.6, 600, 3, Align::Left).unwrap(),
            g.font(Face::Head, 13.1, 600, 4, Align::Right).unwrap(),
            g.font(Face::Head, 37.5, 700, 3, Align::Center).unwrap(),
            g.font(Face::Body, 15.6, 400, 5, Align::Left).unwrap(),
            g.font(Face::Icons, 20.0, 400, 5, Align::Center).unwrap(),
            g.paragraph(16.0).unwrap(),
        ];
        let words = [
            "PROJECTS",
            "24",
            "",
            " two  words ",
            "A very long name of a folder that cannot fit in here, whatever the size of the window may be",
            "\u{939}\u{93F}\u{928}\u{94D}\u{926}\u{940} NOTES",
            "\u{639}\u{631}\u{628}\u{64A} mix 12",
            "\u{65E5}\u{672C}\u{8A9E}",
            "CAT \u{1F408} PICS",
            "\u{E76C}",
            "Gr\u{FC}\u{DF}e e\u{301}",
        ];
        let mut seed = 4711u32;
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % n
        };
        for i in 0..600 {
            let (s, f, track) = (words[roll(words.len())], &fonts[roll(fonts.len())], [0.0, 0.75, 2.5][roll(3)]);
            let (x, y) = (roll(1600) as f32 / 16.0, roll(1600) as f32 / 16.0);
            let r = rect(x, y, x + 10.0 + roll(4500) as f32 / 16.0, y + 20.0 * (1 + roll(4)) as f32);
            let c = Color { r: 1.0, g: 0.9, b: 0.8, a: 0.9 };
            surf.begin(Color::default());
            let wide = surf.text(&g, s, f, r, c, track);
            surf.end();
            let ours = surf.image().px;
            surf.begin(Color::default());
            surf.text_by_windows(&g, s, f, r, c, track);
            surf.end();
            assert!(ours == surf.image().px, "{i}: {s:?} in {r:?}");
            if g.width(s, f, track) < r.right - r.left {
                assert!((wide - g.width(s, f, track)).abs() < 0.01, "{i}: {s:?}");
            }
        }
        assert!(surf.lines.borrow().len() <= LINES);
        surf.forget_lines();
        assert!(surf.lines.borrow().is_empty());
    }
}
