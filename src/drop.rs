//! Files and folders that somebody drags onto the side bar.
//!
//! Windows only tells a window about a drag when the mouse is over it, and a hidden bar has nothing to be over. So a
//! nearly invisible strip waits at the edge of the screen, but only while a mouse button is held down near it.
//!
//! The bar moves the files itself (`setup::drop_into`) and always answers that nothing was dropped: a program that is
//! told "moved" may delete what it thinks are its copies.

use crate::bar;
use std::cell::Cell;
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// More than anybody drags on purpose.
const MANY: u32 = 10_000;

thread_local! { static STRIP: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) }; }

/// Let things be dropped on the bar.
pub fn start(bar: HWND) -> Result<()> {
    unsafe extern "system" fn strip(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
    unsafe {
        OleInitialize(None)?;
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("DeskslabEdge");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(strip),
            hInstance: hinst,
            lpszClassName: class,
            ..Default::default()
        });
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let edge = CreateWindowExW(ex, class, None, WS_POPUP, 0, 0, 1, 1, None, None, hinst, None)?;
        SetLayeredWindowAttributes(edge, COLORREF(0), 1, LWA_ALPHA)?;
        // shows the picture of what is being dragged over our windows, too
        let helper: Option<IDropTargetHelper> =
            CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        for (window, at_edge) in [(bar, false), (edge, true)] {
            let target: IDropTarget =
                Target { window, at_edge, helper: helper.clone(), usable: Cell::new(false) }.into();
            RegisterDragDrop(window, &target)?;
        }
        STRIP.set(edge);
    }
    Ok(())
}

pub fn stop(bar: HWND) {
    for h in [bar, STRIP.take()] {
        if !h.is_invalid() {
            let _ = unsafe { RevokeDragDrop(h) };
        }
    }
}

/// Put the strip at the left edge of the main screen, or take it away (`None`).
pub fn edge(size: Option<(i32, i32)>) {
    let h = STRIP.get();
    unsafe {
        if h.is_invalid() || IsWindowVisible(h).as_bool() == size.is_some() {
            return;
        }
        let _ = match size {
            Some((w, high)) => SetWindowPos(h, HWND_TOPMOST, 0, 0, w, high, SWP_NOACTIVATE | SWP_SHOWWINDOW),
            None => ShowWindow(h, SW_HIDE).ok(),
        };
    }
}

#[implement(IDropTarget)]
struct Target {
    window: HWND,
    at_edge: bool,
    helper: Option<IDropTargetHelper>,
    /// What is being dragged are files that may move.
    usable: Cell<bool>,
}

impl Target {
    /// With Ctrl or Alt held down people expect a copy or a link, and with the right button a menu.
    fn answer(&self, keys: MODIFIERKEYS_FLAGS, over_a_folder: bool) -> DROPEFFECT {
        const ALT: u32 = 0x20;
        let other = keys.0 & (MK_CONTROL.0 | MK_RBUTTON.0 | ALT) != 0;
        if self.usable.get() && over_a_folder && !other {
            DROPEFFECT_MOVE
        } else {
            DROPEFFECT_NONE
        }
    }
}

/// The files and folders in it, if that is what it is.
unsafe fn files(data: &IDataObject) -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let Ok(mut medium) = data.GetData(&format) else { return vec![] };
    let mut v = vec![];
    if medium.tymed == TYMED_HGLOBAL.0 as u32 {
        let drop = HDROP(medium.u.hGlobal.0);
        let n = DragQueryFileW(drop, u32::MAX, None);
        for i in 0..if n > MANY { 0 } else { n } {
            let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
            let len = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
            v.push(std::ffi::OsString::from_wide(&buf[..len.min(buf.len())]).into());
        }
    }
    ReleaseStgMedium(&mut medium);
    v
}

fn point(p: &POINTL) -> POINT {
    POINT { x: p.x, y: p.y }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Option<&IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe {
            // a program that only lets copies be made, such as one that unpacks an archive, is not asked for the names
            let things = match data {
                Some(d) if (*effect).contains(DROPEFFECT_MOVE) && keys.0 & MK_RBUTTON.0 == 0 => files(d),
                _ => vec![],
            };
            self.usable.set(!things.is_empty());
            let over = !things.is_empty() && bar::drag_enter(things, self.at_edge, point(at));
            *effect = self.answer(keys, over);
            if let (Some(h), Some(d)) = (&self.helper, data) {
                let _ = h.DragEnter(self.window, d, &point(at), *effect);
            }
        }
        Ok(())
    }

    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *effect = self.answer(keys, self.usable.get() && bar::drag_over(point(at)));
            if let Some(h) = &self.helper {
                let _ = h.DragOver(&point(at), *effect);
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if let Some(h) = &self.helper {
            let _ = unsafe { h.DragLeave() };
        }
        if self.usable.take() {
            bar::drag_leave();
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Option<&IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe {
            if let (Some(h), Some(d)) = (&self.helper, data) {
                let _ = h.Drop(d, &point(at), DROPEFFECT_NONE);
            }
            let go = self.answer(keys, self.usable.get() && bar::drag_over(point(at))) == DROPEFFECT_MOVE;
            self.usable.set(false);
            bar::dropped(self.window, go.then(|| point(at)));
            *effect = DROPEFFECT_NONE;
        }
        Ok(())
    }
}
