//! The live wallpaper.
//!
//! A window sits between the desktop picture and the desktop icons. A small shader draws into it 24 times a second,
//! and only while the desktop can be seen: with a maximised window in front, the screen locked or off, battery saver
//! on or a remote session, nothing runs at all and an identical still picture shows. PCs without a graphics chip, and
//! ones where drawing would take too long, simply keep the still picture.

mod gpu;
mod horizon;
pub mod image;
mod noise;
pub mod picture;
pub mod scenes;

use crate::paths::paths;
use crate::settings::Settings;
use crate::setup::WALL_CLASS;
use crate::{log, shell};
use gpu::{Device, Gpu};
use horizon::Geo;
use image::Img;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Instant;
use windows::core::*;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper, DWPOS_FILL};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Drawn scenes are never larger than this many pixels; bigger screens get them enlarged.
const MOST_PIXELS: f32 = 2560.0 * 1600.0;

fn drawn_size(w: i32, h: i32, quality: f32) -> (u32, u32) {
    let k = (MOST_PIXELS / (w as f32 * h as f32)).sqrt().min(1.0) * quality;
    (((w as f32 * k).round() as u32).max(16), ((h as f32 * k).round() as u32).max(16))
}

fn is_own(key: &str) -> bool {
    key.starts_with('p') && picture::file(key).is_file()
}

fn known(key: &str) -> bool {
    scenes::BUILT_IN.iter().any(|s| s.key == key) || is_own(key)
}

/// The chosen scene, or Horizon if that one is gone.
fn chosen() -> String {
    Some(Settings::load().scene).filter(|k| known(k)).unwrap_or_else(|| scenes::HORIZON.into())
}

// ------------------------------------------------------------------ still pictures

/// One moment of a scene, in memory.
pub fn draw(
    d: &Device,
    key: &str,
    w: u32,
    h: u32,
    times: &[f64],
    out: &mut dyn FnMut(usize, Img) -> Result<()>,
) -> Result<()> {
    if key == scenes::HORIZON {
        let l = horizon::layers(&Geo::new(w as usize, h as usize));
        let gpu = Gpu::disk(d, &l, false);
        for (n, &t) in times.iter().enumerate() {
            // the same shader as the moving wallpaper, so the two match exactly; the processor does it if that fails
            let disk = gpu.as_ref().ok().and_then(|g| g.frame(t).and_then(|_| g.read()).ok());
            out(n, horizon::compose(&l, &disk.unwrap_or_else(|| horizon::disk_at(&l, t))))?;
        }
        return Ok(());
    }
    let look = if is_own(key) { picture::look(key)? } else { scenes::look(key, w as usize, h as usize)? };
    let Some(look) = look else {
        return out(0, image::read(&picture::file(key), Some((w, h)))?);
    };
    let gpu = Gpu::look(d, &look, (w, h), false)?;
    for (n, &t) in times.iter().enumerate() {
        gpu.frame(t)?;
        out(n, gpu.read()?)?;
    }
    Ok(())
}

/// `--draw`: frames of a scene as files, for checking and for the documentation.
pub fn draw_files(key: &str, out: &Path, w: u32, h: u32, t: f64, n: usize, dt: f64) -> Result<()> {
    let times: Vec<f64> = (0..n).map(|i| t + i as f64 * dt).collect();
    let d = Device::any()?;
    draw(&d, key, w, h, &times, &mut |i, img| {
        if n == 1 {
            return image::write(out, &img);
        }
        let stem = out.file_stem().unwrap_or_default().to_string_lossy();
        let ext = out.extension().unwrap_or_default().to_string_lossy();
        image::write(&out.with_file_name(format!("{stem}-{i:03}.{ext}")), &img)
    })
}

/// How long one frame takes here, in milliseconds.
fn time(gpu: &Gpu, frames: u32) -> Result<f64> {
    gpu.frame(0.0)?;
    gpu.read()?;
    let t = Instant::now();
    gpu.read()?;
    let reading = t.elapsed();
    let t = Instant::now();
    for i in 0..frames {
        gpu.frame(i as f64 / 24.0)?;
    }
    gpu.read()?; // waits for all of them
    Ok(t.elapsed().saturating_sub(reading).as_secs_f64() * 1000.0 / frames as f64)
}

fn still_file(key: &str) -> PathBuf {
    if is_own(key) {
        return picture::file(key);
    }
    let (w, h) = shell::screen();
    paths().data.join("stills").join(format!("{key}-{w}x{h}-v{}.png", env!("CARGO_PKG_VERSION")))
}

/// Was this file drawn by another version of Deskslab? Only names that Deskslab gives count: `aurora-1920x1200-v1.0.0.png`
/// and `horizon-1920x1200-v1.bin`.
fn outdated(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let Some((left, version)) = name.rsplit_once("-v") else { return false };
    let Some((key, size)) = left.rsplit_once('-') else { return false };
    // also scenes that this version no longer has
    if !crate::settings::is_key(key) || !size.split_once('x').is_some_and(|(w, h)| digits(w) && digits(h)) {
        return false;
    }
    match (version.strip_suffix(".png"), version.strip_suffix(".bin")) {
        (Some(v), _) => v != env!("CARGO_PKG_VERSION") && v.split('.').all(digits),
        (_, Some(v)) => v != horizon::CACHE_VER.to_string() && digits(v),
        _ => false,
    }
}

/// After an update: delete what earlier versions drew and this one does not use. Returns how many files that were.
pub fn clear_outdated() -> usize {
    let real = |d: &PathBuf| std::fs::symlink_metadata(d).is_ok_and(|m| m.is_dir()); // not a link to somewhere else
    let dirs = ["stills", "cache"].map(|d| paths().data.join(d));
    let files = dirs.iter().filter(|d| real(d)).filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten();
    files.filter(|e| outdated(&e.file_name().to_string_lossy()) && std::fs::remove_file(e.path()).is_ok()).count()
}

/// Draw the still picture of a scene for this screen, if it is not there yet.
pub fn prepare(key: &str) -> Result<()> {
    let key = if known(key) { key } else { scenes::HORIZON };
    let file = still_file(key);
    if file.is_file() {
        return Ok(());
    }
    let (sw, sh) = shell::screen();
    let (w, h) = drawn_size(sw, sh, 1.0);
    for e in file.parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(&format!("{key}-")) {
            let _ = std::fs::remove_file(e.path()); // drawn for another screen or by another version
        }
    }
    draw(&Device::any()?, key, w, h, &[0.0], &mut |_, img| image::write(&file, &img))
}

/// Make the still the Windows desktop picture: it shows wherever the moving one does not.
fn apply_still(key: &str) -> Result<()> {
    prepare(key)?;
    if paths().sandbox {
        return Ok(());
    }
    let file = still_file(key);
    unsafe {
        let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        let now = d.GetWallpaper(PCWSTR::null()).map(|p| {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        });
        if d.GetPosition()? != DWPOS_FILL {
            d.SetPosition(DWPOS_FILL)?;
        }
        if now.is_ok_and(|n| crate::paths::same(Path::new(&n), &file)) {
            return Ok(());
        }
        d.SetWallpaper(PCWSTR::null(), &HSTRING::from(file.as_path()))
    }
}

// ------------------------------------------------------------------ the moving picture

/// One keyframe: (seconds, value, eased-into?)
type Key = (f64, f32, bool);

struct Comp {
    dc: IDCompositionDevice,
    ctx: ID3D11DeviceContext,
}

fn grow(kx: f32, ky: f32) -> Matrix3x2 {
    Matrix3x2 { M11: kx, M12: 0.0, M21: 0.0, M22: ky, M31: 0.0, M32: 0.0 }
}

impl Comp {
    fn surface(&self, img: &Img, opaque: bool) -> Result<IDCompositionSurface> {
        unsafe {
            let alpha = if opaque { DXGI_ALPHA_MODE_IGNORE } else { DXGI_ALPHA_MODE_PREMULTIPLIED };
            let (w, h) = (img.w as u32, img.h as u32);
            let s = self.dc.CreateSurface(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, alpha)?;
            let mut off = POINT::default();
            let dxgi: IDXGISurface = s.BeginDraw(None, &mut off)?;
            let tex: ID3D11Texture2D = dxgi.cast()?;
            let (x, y) = (off.x as u32, off.y as u32);
            let b = D3D11_BOX { left: x, top: y, front: 0, right: x + w, bottom: y + h, back: 1 };
            self.ctx.UpdateSubresource(&tex, 0, Some(&b), img.px.as_ptr() as _, w * 4, 0);
            s.EndDraw()?;
            Ok(s)
        }
    }

    fn visual(&self, parent: &IDCompositionVisual, after: Option<&IDCompositionVisual>) -> Result<IDCompositionVisual> {
        unsafe {
            let v = self.dc.CreateVisual()?;
            match after {
                Some(a) => parent.AddVisual(&v, true, a)?,
                None => parent.AddVisual(&v, false, None::<&IDCompositionVisual>)?,
            }
            Ok(v)
        }
    }

    /// A looping animation through keyframes; the desktop compositor plays it without waking this program.
    fn animation(&self, keys: &[Key], period: f64) -> Result<IDCompositionAnimation> {
        unsafe {
            let a = self.dc.CreateAnimation()?;
            for (i, &(t0, v0, _)) in keys.iter().enumerate() {
                match keys.get(i + 1) {
                    Some(&(t1, v1, eased)) => {
                        let (d, dv) = ((t1 - t0) as f32, v1 - v0);
                        if eased {
                            a.AddCubic(t0, v0, 0.0, 3.0 * dv / (d * d), -2.0 * dv / (d * d * d))?;
                        } else {
                            a.AddCubic(t0, v0, dv / d, 0.0, 0.0)?;
                        }
                    }
                    None => a.AddCubic(t0, v0, 0.0, 0.0, 0.0)?,
                }
            }
            a.AddRepeat(period, period)?;
            Ok(a)
        }
    }

    fn opacity(&self, v: &IDCompositionVisual, keys: &[Key], period: f64) -> Result<()> {
        unsafe {
            let e = self.dc.CreateEffectGroup()?;
            e.SetOpacity(&self.animation(keys, period)?)?;
            v.SetEffect(&e)
        }
    }

    fn fade_in(&self, v: &IDCompositionVisual, secs: f64) -> Result<()> {
        unsafe {
            let a = self.dc.CreateAnimation()?;
            a.AddCubic(0.0, 0.0, (1.0 / secs) as f32, 0.0, 0.0)?;
            a.End(secs, 1.0)?;
            let e = self.dc.CreateEffectGroup()?;
            e.SetOpacity(&a)?;
            v.SetEffect(&e)
        }
    }
}

struct Scene {
    hwnd: HWND,
    parent: HWND,
    comp: Comp,
    _target: IDCompositionTarget,
    root: IDCompositionVisual,
    live: IDCompositionVisual,
    gpu: Gpu,
    timer: HANDLE,
    t0: Instant,
    paused: bool,
    failed: bool,
}

impl Drop for Scene {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.timer);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn start_ticks(t: HANDLE) {
    // 24 a second, the film rate: smooth enough for slow light, and the chip sleeps in between
    let _ = unsafe { SetWaitableTimer(t, &-416_667i64, 42, None, None, false) };
}

impl Scene {
    /// Paused, the moving picture is taken away (the identical still shows through) and drawing stops.
    fn set_paused(&mut self, p: bool) {
        if p == self.paused {
            return;
        }
        self.paused = p;
        unsafe {
            if p {
                let _ = self.root.RemoveVisual(&self.live);
                let _ = CancelWaitableTimer(self.timer);
            } else {
                let _ = self.root.AddVisual(&self.live, false, None::<&IDCompositionVisual>);
                let _ = self.comp.fade_in(&self.live, 1.2);
                start_ticks(self.timer);
            }
            let _ = self.comp.dc.Commit();
        }
    }

    fn frame(&mut self) {
        if !self.paused && !self.failed && self.gpu.frame(self.t0.elapsed().as_secs_f64()).is_err() {
            self.failed = true; // the driver restarted, for example: the next tick builds the scene again
        }
    }

    fn healthy(&self) -> bool {
        unsafe {
            !self.failed
                && IsWindow(self.hwnd).as_bool()
                && IsWindow(self.parent).as_bool()
                && GetParent(self.hwnd).ok() == Some(self.parent)
        }
    }
}

/// `Ok(None)`: this scene, on this PC, is the still picture.
/// `always`: a test, so without a graphics chip the processor draws.
fn build(hinst: HINSTANCE, key: &str, always: bool) -> Result<Option<Scene>> {
    let (sw, sh) = shell::screen();
    let (device, software) = match Device::hardware() {
        Ok(d) => (d, false),
        Err(_) if always => (Device::software()?, true),
        Err(e) => {
            log::note(&format!("the wallpaper stays still: {}", e.message()));
            return Ok(None);
        }
    };
    let (w, h) = drawn_size(sw, sh, 1.0);
    let layers = (key == scenes::HORIZON).then(|| horizon::layers(&Geo::new(w as usize, h as usize)));
    let gpu = if let Some(l) = &layers {
        if !software && time(&Gpu::disk(&device, l, false)?, 6)? > 25.0 {
            log::note("the wallpaper stays still: this graphics chip is too slow for it");
            return Ok(None);
        }
        Gpu::disk(&device, l, true)?
    } else {
        let Some(look) = (if is_own(key) { picture::look(key)? } else { scenes::look(key, w as usize, h as usize)? })
        else {
            return Ok(None);
        };
        // older chips draw fewer pixels
        let mut size = if is_own(key) { (sw as u32, sh as u32) } else { (w, h) };
        if !software {
            let ms = time(&Gpu::look(&device, &look, size, false)?, 6)?;
            let quality = if ms > 28.0 {
                0.5
            } else if ms > 12.0 {
                0.7
            } else {
                1.0
            };
            if ms > 110.0 {
                log::note(&format!("the wallpaper stays still: one frame would take {ms:.0} ms"));
                return Ok(None);
            }
            size = ((size.0 as f32 * quality) as u32, (size.1 as f32 * quality) as u32);
        }
        Gpu::look(&device, &look, size, true)?
    };
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("DeskslabWallpaper"),
            w!("Deskslab wallpaper"),
            WS_POPUP,
            0,
            0,
            sw,
            sh,
            None,
            None,
            hinst,
            None,
        )?;
        let scene = compose(&device, hwnd, gpu, layers.as_ref(), (sw as f32, sh as f32));
        if scene.is_err() {
            let _ = DestroyWindow(hwnd);
        }
        scene.map(Some)
    }
}

unsafe fn compose(
    d: &Device,
    hwnd: HWND,
    gpu: Gpu,
    layers: Option<&horizon::Layers>,
    (sw, sh): (f32, f32),
) -> Result<Scene> {
    let parent = attach(hwnd, sw as i32, sh as i32)?;
    let comp = Comp { dc: DCompositionCreateDevice(&d.dxgi)?, ctx: d.ctx.clone() };
    let target = comp.dc.CreateTargetForHwnd(hwnd, true)?;
    let root = comp.dc.CreateVisual()?;
    root.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
    target.SetRoot(&root)?;
    let live = comp.visual(&root, None)?;
    let sc = gpu.sc.clone().ok_or_else(|| Error::from(E_FAIL))?;
    d.dxgi.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(1)?;
    gpu.frame(0.0)?;

    if let Some(l) = layers {
        // enlarge the traced picture on very large screens; on the rest this is 1:1
        let g = Geo::new(l.sky.w, l.sky.h);
        let sized = comp.visual(&live, None)?;
        sized.SetTransform2(&grow(sw / l.sky.w as f32, sh / l.sky.h as f32))?;
        let all = comp.visual(&sized, None)?;
        // a very slow push towards the hole and back
        let push = comp.dc.CreateScaleTransform()?;
        push.SetCenterX2(g.cx)?;
        push.SetCenterY2(g.cy)?;
        let keys = [(0.0, 1.0, false), (45.0, 1.015, true), (90.0, 1.0, true)];
        push.SetScaleX(&comp.animation(&keys, 90.0)?)?;
        push.SetScaleY(&comp.animation(&keys, 90.0)?)?;
        all.SetTransform(&push)?;

        let sky = comp.visual(&all, None)?;
        sky.SetContent(&comp.surface(&l.sky, true)?)?;
        let disk = comp.visual(&all, Some(&sky))?;
        disk.SetContent(&sc)?;
        disk.SetOffsetX2(l.bx as f32)?;
        disk.SetOffsetY2(l.by as f32)?;
        let glow = comp.visual(&all, Some(&disk))?;
        glow.SetContent(&comp.surface(&l.glow, false)?)?;
        glow.SetTransform2(&grow(l.gd as f32, l.gd as f32))?;
        comp.opacity(&glow, &horizon::GLOW_KEYS, 14.0)?;

        let stars = comp.visual(&all, Some(&glow))?;
        let small = comp.surface(&horizon::star_sprite(9, 0.9, [0.95, 0.97, 1.0], false), false)?;
        let big = comp.surface(&horizon::star_sprite(15, 1.1, [1.0, 0.95, 0.88], true), false)?;
        for &[x, y, size, seed] in &l.sprites {
            let v = comp.visual(&stars, None)?;
            v.SetContent(if size > 10.0 { &big } else { &small })?;
            v.SetOffsetX2(x - size / 2.0)?;
            v.SetOffsetY2(y - size / 2.0)?;
            let p = 4.0 + 6.0 * seed as f64;
            let at = p * 0.45 * (seed * 7.3).fract() as f64;
            let keys = [(0.0, 0.05, false), (at, 0.05, false), (at + p * 0.25, 0.95, true), (at + p * 0.5, 0.05, true)];
            comp.opacity(&v, &keys, p)?;
        }
    } else {
        let desc = sc.GetDesc1()?;
        let pic = comp.visual(&live, None)?;
        pic.SetContent(&sc)?;
        pic.SetTransform2(&grow(sw / desc.Width as f32, sh / desc.Height as f32))?;
    }

    comp.fade_in(&live, 1.2)?;
    comp.dc.Commit()?;
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    let timer =
        CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)?;
    start_ticks(timer);
    let t0 = Instant::now();
    Ok(Scene { hwnd, parent, comp, _target: target, root, live, gpu, timer, t0, paused: false, failed: false })
}

// ------------------------------------------------------------------ the desktop

fn class_of(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

/// Put `hwnd` behind the desktop icons, in front of the still picture. Returns its new parent.
unsafe fn attach(hwnd: HWND, sw: i32, sh: i32) -> Result<HWND> {
    let progman = FindWindowW(w!("Progman"), None)?;
    // ask Explorer to give the desktop picture a window of its own
    SendMessageTimeoutW(progman, 0x052C, WPARAM(0), LPARAM(0), SMTO_NORMAL, 1000, None);
    let place = |parent: HWND, after: HWND| -> Result<HWND> {
        SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS).0 as isize);
        SetParent(hwnd, parent)?;
        // the parent covers every screen; ours is only the main one
        let mut pt = POINT { x: 0, y: 0 };
        let _ = ScreenToClient(parent, &mut pt);
        SetWindowPos(hwnd, after, pt.x, pt.y, sw, sh, SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
        Ok(parent)
    };
    // Windows 11 24H2 and later: icons and picture are both children of Progman, so go in between
    if let Ok(view) = FindWindowExW(progman, None, w!("SHELLDLL_DefView"), None) {
        if FindWindowExW(progman, None, w!("WorkerW"), None).is_ok() {
            return place(progman, view);
        }
    }
    // before that: the picture's window is the one after the window that holds the icons
    let (mut worker, mut cur) = (HWND::default(), HWND::default());
    while let Ok(w) = FindWindowExW(None, cur, w!("WorkerW"), None) {
        if FindWindowExW(w, None, w!("SHELLDLL_DefView"), None).is_ok() {
            if let Ok(next) = FindWindowExW(None, w, w!("WorkerW"), None) {
                worker = next;
            }
        }
        cur = w;
    }
    if worker.is_invalid() {
        worker = FindWindowExW(None, progman, w!("WorkerW"), None)?;
    }
    place(worker, HWND_TOP)
}

/// A real, visible window on the main screen (not minimised, and not on another virtual desktop).
fn shown_on_main(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return false;
        }
        let class = class_of(h);
        if class.starts_with("Deskslab") && class != "DeskslabWindow"
            || matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
        {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as _, 4);
        let main = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        cloaked == 0 && MonitorFromWindow(h, MONITOR_DEFAULTTONULL) == main
    }
}

struct Cover {
    found: bool,
    sw: i32,
    sh: i32,
}

unsafe extern "system" fn find_cover(h: HWND, lp: LPARAM) -> BOOL {
    let c = &mut *(lp.0 as *mut Cover);
    if !shown_on_main(h) {
        return TRUE;
    }
    if IsZoomed(h).as_bool() {
        c.found = true;
        return FALSE;
    }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if ex & (WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0) != 0 {
        return TRUE; // overlays and palettes
    }
    let mut r = RECT::default();
    let size = std::mem::size_of::<RECT>() as u32;
    if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as _, size).is_err() {
        let _ = GetWindowRect(h, &mut r);
    }
    let w = (r.right.min(c.sw) - r.left.max(0)).max(0) as i64;
    let hh = (r.bottom.min(c.sh) - r.top.max(0)).max(0) as i64;
    if w * hh * 100 >= c.sw as i64 * c.sh as i64 * 80 {
        c.found = true;
        return FALSE;
    }
    TRUE
}

/// Is the desktop hidden by a full-screen or maximised window, or one that covers four fifths of the screen?
fn covered() -> bool {
    let (sw, sh) = shell::screen();
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.is_invalid() && shown_on_main(fg) {
            let mut r = RECT::default();
            let _ = GetWindowRect(fg, &mut r);
            if r.left <= 0 && r.top <= 0 && r.right >= sw && r.bottom >= sh {
                return true;
            }
        }
        let mut c = Cover { found: false, sw, sh };
        let _ = EnumWindows(Some(find_cover), LPARAM(&mut c as *mut Cover as isize));
        c.found
    }
}

/// Battery saver is on, or somebody is working on this PC from far away.
fn saving() -> bool {
    unsafe {
        let mut s = SYSTEM_POWER_STATUS::default();
        let saver = GetSystemPowerStatus(&mut s).is_ok() && s.SystemStatusFlag == 1;
        saver || GetSystemMetrics(SM_REMOTESESSION) != 0
    }
}

// ------------------------------------------------------------------ the program

struct App {
    hinst: HINSTANCE,
    ctl: HWND,
    scene: Option<Scene>,
    /// This scene needs no moving picture; nothing to check or rebuild.
    still: bool,
    failures: u32,
    wait: u32,
    always: bool,
    taskbar_created: u32,
    locked: bool,
    dark: bool,
    leaving: bool,
}

/// GUID_CONSOLE_DISPLAY_STATE: the screen was switched off or on.
const DISPLAY_STATE: GUID = GUID::from_u128(0x6FE69556_704A_47A0_8F24_C28D936FDA47);

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

fn with(f: impl FnOnce(&mut App)) {
    APP.with(|a| {
        if let Ok(mut b) = a.try_borrow_mut() {
            if let Some(app) = b.as_mut() {
                f(app)
            }
        }
    })
}

impl App {
    fn rebuild(&mut self) {
        self.scene = None;
        match build(self.hinst, &chosen(), self.always) {
            Ok(s) => {
                self.still = s.is_none();
                self.scene = s;
                self.failures = 0;
            }
            Err(e) => {
                // at sign-in the desktop may not be there yet: try again soon, then less and less often
                self.failures += 1;
                self.wait = if self.failures < 30 { 1 } else { 60 };
                if self.failures == 1 || self.failures == 30 {
                    log::note(&format!("the moving wallpaper did not start (try {}): {}", self.failures, e.message()));
                }
            }
        }
        // give memory that was only needed for building back to Windows
        let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    }

    /// Another scene was chosen, or the screen changed: a fresh copy of this program takes over, because graphics
    /// drivers keep hundreds of megabytes of earlier scenes for as long as a process lives.
    fn hand_over(&mut self) {
        if self.leaving {
            return;
        }
        let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--takeover").collect();
        let next = std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe).args(args).arg("--takeover").spawn());
        if next.is_ok() {
            self.leaving = true;
            self.scene = None;
            unsafe { PostQuitMessage(0) };
        } else {
            let _ = apply_still(&chosen());
            self.rebuild();
        }
    }

    fn tick(&mut self) {
        if self.leaving || self.still {
            return;
        }
        if !self.scene.as_ref().is_some_and(|s| s.healthy()) {
            self.wait = self.wait.saturating_sub(1);
            if self.wait == 0 {
                self.rebuild();
            }
            return;
        }
        let pause = !self.always && (self.locked || self.dark || covered() || saving());
        if let Some(s) = self.scene.as_mut().filter(|s| s.paused != pause) {
            s.set_paused(pause);
            // for anyone who wants to check: the control window's title says what it is doing
            let title = if pause { w!("Deskslab wallpaper (paused)") } else { w!("Deskslab wallpaper") };
            let _ = unsafe { SetWindowTextW(self.ctl, title) };
        }
    }
}

unsafe extern "system" fn control(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let mut created = 0;
    if m >= 0xC000 {
        with(|a| created = a.taskbar_created);
    }
    match m {
        WM_TIMER => with(|a| a.tick()),
        WM_DISPLAYCHANGE => with(|a| a.hand_over()),
        WM_WTSSESSION_CHANGE => match wp.0 as u32 {
            WTS_SESSION_LOCK => with(|a| {
                a.locked = true;
                a.tick()
            }),
            WTS_SESSION_UNLOCK => with(|a| {
                a.locked = false;
                a.tick()
            }),
            _ => {}
        },
        WM_POWERBROADCAST if wp.0 as u32 == PBT_POWERSETTINGCHANGE && lp.0 != 0 => {
            let ps = &*(lp.0 as *const POWERBROADCAST_SETTING);
            if ps.PowerSetting == DISPLAY_STATE {
                let off = ps.Data[0] == 0;
                with(|a| {
                    a.dark = off;
                    a.tick()
                });
            }
            return LRESULT(1);
        }
        crate::setup::WM_CHANGED => with(|a| a.hand_over()),
        _ if m == created && created != 0 => with(|a| a.hand_over()), // Explorer restarted
        WM_CLOSE | WM_ENDSESSION => {
            with(|a| {
                a.leaving = true;
                a.scene = None;
            });
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

unsafe extern "system" fn canvas(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let _ = ValidateRect(h, None);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// `--wallpaper`
pub fn main(args: &[String]) -> Result<()> {
    unsafe {
        let me = CreateMutexW(None, true, w!("Local\\Deskslab.Wallpaper"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // after a change of scene: wait until the copy that started us is gone, then take its place
            let next = args.iter().any(|a| a == "--takeover");
            if !next || WaitForSingleObject(me, 10_000) == WAIT_TIMEOUT {
                return Ok(());
            }
        }
        let always = args.iter().any(|a| a == "--always"); // for tests: never pause, and draw without a graphics chip
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        for (class, f) in [
            (WALL_CLASS, control as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT),
            (w!("DeskslabWallpaper"), canvas),
        ] {
            let wc = WNDCLASSW { lpfnWndProc: Some(f), hInstance: hinst, lpszClassName: class, ..Default::default() };
            RegisterClassW(&wc);
        }
        let ctl = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            WALL_CLASS,
            w!("Deskslab wallpaper"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        )?;
        let app = App {
            hinst,
            ctl,
            scene: None,
            still: false,
            failures: 0,
            wait: 0,
            always,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            locked: false,
            dark: false,
            leaving: false,
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        if let Err(e) = apply_still(&chosen()) {
            log::note(&format!("the desktop picture could not be set: {}", e.message()));
        }
        with(|a| a.rebuild());
        SetTimer(ctl, 1, 1000, None);
        let _ = WTSRegisterSessionNotification(ctl, NOTIFY_FOR_THIS_SESSION);
        let _ = RegisterPowerSettingNotification(HANDLE(ctl.0), &DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);

        let mut msg = MSG::default();
        'run: loop {
            let mut timer = None;
            with(|a| timer = a.scene.as_ref().filter(|s| !s.paused && !s.failed).map(|s| s.timer));
            let r = MsgWaitForMultipleObjectsEx(
                timer.as_ref().map(std::slice::from_ref),
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
            if timer.is_some() && r == WAIT_OBJECT_0 {
                with(|a| {
                    if let Some(s) = a.scene.as_mut() {
                        s.frame()
                    }
                });
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'run;
                }
                DispatchMessageW(&msg);
            }
        }
        APP.with(|a| *a.borrow_mut() = None);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_drawings_of_other_versions_are_outdated() {
        for name in ["aurora-1920x1200-v0.9.0.png", "retired-800x600-v0.0.1.png", "horizon-1920x1200-v0.bin"] {
            assert!(outdated(name), "{name}");
        }
        let now = format!("aurora-1920x1200-v{}.png", env!("CARGO_PKG_VERSION"));
        let cache = format!("horizon-1920x1200-v{}.bin", horizon::CACHE_VER);
        for name in
            [&now, &cache, "", "holiday-v0.9.0.png", "aurora.png", "aurora-v0.9.0.png", "My photo-1x1-v0.9.0.png"]
        {
            assert!(!outdated(name), "{name}");
        }
        for name in
            ["aurora-1920x1200-v0.9.0.jpg", "aurora-x-v0.9.0.png", "aurora-1x1-vfinal.png", "aurora-1x1-v0.9.0.png.txt"]
        {
            assert!(!outdated(name), "{name}");
        }
    }

    /// Every scene compiles, shows something, moves, gives the same picture for the same moment, and does not jump when
    /// its clock starts again (gpu.rs). Drawn by the processor, so this also runs where there is no graphics chip.
    #[test]
    fn every_scene_draws_and_moves() {
        const END: f64 = 7199.9999; // the last moment before that: as a 32-bit number it is 7200
        shell::com(|| {
            let d = Device::software().unwrap();
            for s in scenes::BUILT_IN.iter().filter(|s| s.key != scenes::HORIZON) {
                let mut v = vec![];
                draw(&d, s.key, 480, 300, &[0.0, 9.3, 0.0, END], &mut |_, i| {
                    v.push(i.px);
                    Ok(())
                })
                .unwrap();
                let (least, most) = v[0].iter().fold((255, 0), |(a, b), &p| (p.min(a), p.max(b)));
                assert!(most - least > 60, "{} is almost one colour", s.key);
                assert!(v[0].iter().zip(&v[1]).any(|(a, b)| a.abs_diff(*b) > 12), "{} does not move", s.key);
                assert!(v[0] == v[2], "{} differs from itself", s.key);
                let mut tiles = [0; 24 * 15]; // of 20 x 20 pixels: what jumps may be small
                for (i, (a, b)) in v[0].iter().zip(&v[3]).enumerate() {
                    tiles[i / (480 * 4 * 20) * 24 + i / (4 * 20) % 24] += a.abs_diff(*b) as u32;
                }
                let jump = tiles.iter().max().unwrap() / (20 * 20 * 3);
                assert!(jump < 2, "{} jumps when its clock starts again: {jump}", s.key);
            }
        });
    }
}
