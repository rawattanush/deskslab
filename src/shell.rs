//! Small helpers around the Windows shell: shortcuts, opening things, running programs, folder listings.

use crate::update::Version;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Security::{GetLengthSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// ------------------------------------------------------------------ shortcuts

fn from_wide(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

/// What a .lnk file points at. Never searches for a missing target and never shows anything.
pub fn shortcut_target(path: &Path) -> Option<PathBuf> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        Some(from_wide(&buf)).filter(|s| !s.is_empty()).map(PathBuf::from)
    }
}

/// The targets of every shortcut in `dir`, and in folders below it down to `depth`.
pub fn shortcut_targets(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if depth > 0 {
                shortcut_targets(&p, depth - 1, out);
            }
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            out.extend(shortcut_target(&p));
        }
    }
}

pub fn create_shortcut(at: &Path, target: &Path, about: &str) -> Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target))?;
        link.SetDescription(&HSTRING::from(about))?;
        link.SetIconLocation(&HSTRING::from(target), 0)?;
        if let Some(dir) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir))?;
        }
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(at), TRUE)
    }
}

// ------------------------------------------------------------------ programs

pub fn program_of(pid: u32) -> Option<PathBuf> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])))
    }
}

/// Is there only one personal account on this PC? If Windows doesn't say, the answer is no.
pub fn only_user() -> bool {
    let mut people = 0;
    unsafe {
        let mut key = HKEY::default();
        let path = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\ProfileList");
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, path, 0, KEY_READ, &mut key).is_err() {
            return false;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut n = name.len() as u32;
            if RegEnumKeyExW(key, i, PWSTR(name.as_mut_ptr()), &mut n, None, PWSTR::null(), None, None).is_err() {
                break;
            }
            // local and Microsoft accounts, and work accounts; the others belong to services
            let sid = String::from_utf16_lossy(&name[..n as usize]);
            people +=
                u32::from((sid.starts_with("S-1-5-21-") || sid.starts_with("S-1-12-1-")) && !sid.ends_with(".bak"));
        }
        let _ = RegCloseKey(key);
    }
    people == 1
}

/// The exe of every program that is running now (as far as Windows lets us see).
pub fn running_programs() -> Vec<PathBuf> {
    let mut pids = vec![0u32; 8192];
    let mut bytes = 0;
    let size = (pids.len() * 4) as u32;
    if unsafe { EnumProcesses(pids.as_mut_ptr(), size, &mut bytes) }.is_err() {
        return vec![];
    }
    pids.truncate(bytes as usize / 4);
    pids.into_iter().filter_map(program_of).collect()
}

/// The titles of all windows on the screen, in lower case. They tell which documents and folders are open.
pub fn window_titles() -> Vec<String> {
    unsafe extern "system" fn add(h: HWND, to: LPARAM) -> BOOL {
        let mut buf = [0u16; 512];
        if IsWindowVisible(h).as_bool() && GetWindowTextW(h, &mut buf) > 0 {
            (*(to.0 as *mut Vec<String>)).push(from_wide(&buf).to_lowercase());
        }
        TRUE
    }
    let mut v: Vec<String> = vec![];
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&mut v as *mut _ as isize)) };
    v
}

/// What Windows calls a new folder, in the language of this PC.
pub fn new_folder_name() -> String {
    const NEW_FOLDER: u32 = 16888;
    unsafe {
        let mut buf = [0u16; 128];
        if let Ok(shell) = LoadLibraryExW(w!("shell32.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) {
            LoadStringW(shell, NEW_FOLDER, PWSTR(buf.as_mut_ptr()), buf.len() as i32);
            let _ = FreeLibrary(shell);
        }
        Some(from_wide(&buf)).filter(|s| !s.is_empty()).unwrap_or_else(|| "New folder".into())
    }
}

/// The version that a program file says it is.
pub fn version_of(exe: &Path) -> Option<Version> {
    let file = HSTRING::from(exe);
    unsafe {
        let n = GetFileVersionInfoSizeW(&file, None);
        let mut info = vec![0u8; n as usize];
        GetFileVersionInfoW(&file, 0, n, info.as_mut_ptr() as *mut _).ok()?;
        let (mut at, mut size) = (std::ptr::null_mut(), 0);
        let found = VerQueryValueW(info.as_ptr() as *const _, w!("\\"), &mut at, &mut size).as_bool();
        if !found || (size as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let v = std::ptr::read_unaligned(at as *const VS_FIXEDFILEINFO);
        Some(Version::new((v.dwFileVersionMS >> 16) as u16, v.dwFileVersionMS as u16, (v.dwFileVersionLS >> 16) as u16))
    }
}

// ------------------------------------------------------------------ opening things

fn execute(file: &Path, args: &str, dir: &Path) {
    unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            &HSTRING::from(file),
            &HSTRING::from(args),
            &HSTRING::from(dir),
            SW_SHOWNORMAL,
        );
    }
}

/// Open a file or folder as a double-click in File Explorer would.
pub fn open(path: &Path) {
    execute(path, "", path.parent().unwrap_or(Path::new("")));
}

/// Open one of the places that Explorer knows by a name, such as the Recycle Bin.
pub fn open_place(name: &'static str) {
    execute(&crate::paths::explorer(), name, Path::new(""));
}

/// Open a web page in the browser. `'static`: only addresses that are part of the program, never one that was read or
/// received. From a window with administrator rights the desktop opens it instead, so the browser does not get them.
pub fn browse(page: &'static str) {
    if crate::setup::elevated() {
        execute(&crate::paths::explorer(), &format!("\"{page}\""), Path::new(""));
    } else {
        execute(Path::new(page), "", Path::new(""));
    }
}

/// Show a file in its folder, selected.
pub fn reveal(path: &Path) {
    execute(&crate::paths::explorer(), &format!("/select,\"{}\"", path.display()), Path::new(""));
}

/// Tell Explorer that a folder's contents changed.
pub fn refresh(dir: &Path) {
    unsafe {
        SHChangeNotify(SHCNE_UPDATEDIR, SHCNF_PATHW | SHCNF_FLUSHNOWAIT, Some(HSTRING::from(dir).as_ptr() as _), None)
    };
}

/// Let the person choose a picture. `None` when they change their mind.
pub fn pick_picture(owner: HWND) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let pictures = w!("*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.tif;*.tiff;*.heic;*.avif");
        let _ = d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Pictures"), pszSpec: pictures }]);
        let _ = d.SetTitle(w!("Choose a picture for the wallpaper"));
        d.Show(owner).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// Give a window the keyboard. Says whether that worked.
pub fn bring_to_front(h: HWND) -> bool {
    unsafe {
        // Windows allows it to a program that has just been clicked, or whose shortcut has just been pressed
        let _ = SetForegroundWindow(h);
        let front = GetForegroundWindow();
        if front == h {
            return true;
        }
        if IsHungAppWindow(front).as_bool() {
            return false; // tied to that one, this window would hang with it
        }
        let fg = GetWindowThreadProcessId(front, None);
        let me = GetCurrentThreadId();
        let attach = fg != 0 && fg != me;
        if attach {
            let _ = AttachThreadInput(fg, me, true);
        }
        let _ = BringWindowToTop(h);
        let _ = SetForegroundWindow(h);
        if attach {
            let _ = AttachThreadInput(fg, me, false);
        }
        GetForegroundWindow() == h
    }
}

/// The window that has the keyboard.
pub fn front() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// `me` no longer needs the keyboard: it goes back to the window it came from or, if that is gone, to the desktop. When
/// something else has come to the front meanwhile, that is left alone.
pub fn give_back(me: HWND, to: HWND) {
    unsafe {
        let _ = EndMenu();
        if GetForegroundWindow() != me {
            return;
        }
        let mut cloaked = 0u32; // Start and Search hide like this once somebody else has the keyboard
        let _ = DwmGetWindowAttribute(to, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
        let there = IsWindow(to).as_bool() && IsWindowVisible(to).as_bool() && !IsIconic(to).as_bool() && cloaked == 0;
        let mut class = [0u16; 32];
        let n = GetClassNameW(to, &mut class) as usize;
        // the taskbar would stay up as long as it has it
        let taskbar = String::from_utf16_lossy(&class[..n]) == "Shell_TrayWnd";
        if there && to != me && !taskbar && SetForegroundWindow(to).as_bool() {
            return;
        }
        if let Ok(desk) = FindWindowW(w!("Progman"), None) {
            let _ = SetForegroundWindow(desk);
        }
    }
}

/// Put text on the clipboard. Says whether that worked: another program may be holding it.
pub fn copy_text(owner: HWND, text: &str) -> bool {
    let text: Vec<u16> = text.encode_utf16().filter(|&c| c != 0).chain([0]).collect();
    let mut open = false;
    for i in 0..20 {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        open = unsafe { OpenClipboard(owner) }.is_ok();
        if open {
            break;
        }
    }
    if !open {
        return false;
    }
    let put = || unsafe {
        let m = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2).ok()?;
        let to = GlobalLock(m) as *mut u16;
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(text.as_ptr(), to, text.len());
            let _ = GlobalUnlock(m);
            if EmptyClipboard().is_ok() && SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(m.0)).is_ok() {
                return Some(()); // now it belongs to Windows
            }
        }
        let _ = GlobalFree(m);
        None
    };
    let done = put().is_some();
    let _ = unsafe { CloseClipboard() };
    done
}

// ------------------------------------------------------------------ the icons on the desktop

/// The account a process runs under.
fn user_of(pid: u32) -> Option<Vec<u8>> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut token, mut buf, mut n) = (HANDLE::default(), [0u64; 32], 0);
        let mut user = None;
        if OpenProcessToken(p, TOKEN_QUERY, &mut token).is_ok() {
            let to = Some(buf.as_mut_ptr() as *mut c_void);
            if GetTokenInformation(token, TokenUser, to, size_of_val(&buf) as u32, &mut n).is_ok() {
                let sid = (*(buf.as_ptr() as *const TOKEN_USER)).User.Sid;
                user = Some(std::slice::from_raw_parts(sid.0 as *const u8, GetLengthSid(sid) as usize).to_vec());
            }
            let _ = CloseHandle(token);
        }
        let _ = CloseHandle(p);
        user
    }
}

/// Explorer's view of the desktop, and the list of icons in it. `None` while Explorer is not there, or when it belongs
/// to somebody else: Deskslab was started with another account's administrator rights then.
fn desktop_icons() -> Option<(HWND, HWND)> {
    struct Search {
        explorer: u32,
        view: Option<HWND>,
    }
    unsafe extern "system" fn look(h: HWND, to: LPARAM) -> BOOL {
        let (s, mut name, mut pid) = (&mut *(to.0 as *mut Search), [0u16; 16], 0);
        GetClassNameW(h, &mut name);
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == s.explorer && matches!(&*from_wide(&name), "Progman" | "WorkerW") {
            s.view = FindWindowExW(h, None, w!("SHELLDLL_DefView"), None).ok();
        }
        s.view.is_none().into()
    }
    unsafe {
        let mut s = Search { explorer: 0, view: None };
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut s.explorer));
        if s.explorer == 0 || user_of(s.explorer)? != user_of(std::process::id())? {
            return None;
        }
        let _ = EnumWindows(Some(look), LPARAM(&mut s as *mut _ as isize)); // an error only says that it was found
        let view = s.view?;
        Some((view, FindWindowExW(view, None, w!("SysListView32"), None).ok()?))
    }
}

pub fn icons_shown() -> Option<bool> {
    let (_, list) = desktop_icons()?;
    Some(unsafe { GetWindowLongW(list, GWL_STYLE) } as u32 & WS_VISIBLE.0 != 0)
}

/// Do what "Show desktop icons" in the menu of the desktop does; Explorer remembers it by itself. It works in its own
/// time, so this waits until the icons are as they should be.
pub fn switch_icons(on: bool) -> bool {
    const SHOW_DESKTOP_ICONS: usize = 0x7402;
    let Some((view, _)) = desktop_icons() else { return false };
    if unsafe { PostMessageW(view, WM_COMMAND, WPARAM(SHOW_DESKTOP_ICONS), LPARAM(0)) }.is_err() {
        return false;
    }
    (0..100).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(30));
        icons_shown() == Some(on)
    })
}

// ------------------------------------------------------------------ the screen and the mouse

/// Set from the shell's ABN_FULLSCREENAPP message.
pub static FULLSCREEN: AtomicBool = AtomicBool::new(false);

pub fn shell_fullscreen() -> bool {
    FULLSCREEN.load(Ordering::Relaxed)
}

/// A game or a presentation owns the screen (or has hidden the mouse pointer).
pub fn game_running() -> bool {
    unsafe {
        if matches!(SHQueryUserNotificationState(), Ok(q) if q == QUNS_RUNNING_D3D_FULL_SCREEN || q == QUNS_PRESENTATION_MODE)
        {
            return true;
        }
        let mut ci = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        GetCursorInfo(&mut ci).is_ok() && ci.flags.0 == 0
    }
}

/// The same for the shortcut: many programs hide the pointer while somebody types, so that alone does not make a game.
pub fn game_in_front() -> bool {
    let quiet = unsafe { SHQueryUserNotificationState() };
    let exclusive = matches!(quiet, Ok(q) if q == QUNS_RUNNING_D3D_FULL_SCREEN || q == QUNS_PRESENTATION_MODE);
    exclusive || game_running() && fills_the_screen(front())
}

/// Does this window cover all of the main screen? The desktop itself does not count.
fn fills_the_screen(h: HWND) -> bool {
    let (mut r, mut class) = (RECT::default(), [0u16; 32]);
    let (n, ok) = unsafe { (GetClassNameW(h, &mut class) as usize, GetWindowRect(h, &mut r).is_ok()) };
    let desktop = ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&class[..n]).as_str());
    let (w, h) = screen();
    ok && !desktop && r.left <= 0 && r.top <= 0 && r.right >= w && r.bottom >= h
}

pub fn screen() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// The part of the main screen the taskbar leaves free.
pub fn work_area() -> RECT {
    let mut r = RECT::default();
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut r as *mut _ as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_err() || r.bottom <= r.top || r.right <= r.left {
        let (w, h) = screen();
        return RECT { left: 0, top: 0, right: w, bottom: h };
    }
    r
}

pub fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

pub fn mouse_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } as u16 & 0x8000 != 0)
}

// ------------------------------------------------------------------ folders

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

/// What is in a folder: folders first, then files; hidden and system things left out.
pub fn list(dir: &Path, cap: usize) -> Vec<Entry> {
    use std::os::windows::fs::MetadataExt;
    let mut v: Vec<Entry> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            let name = e.file_name().to_string_lossy().into_owned();
            let shown = md.file_attributes() & 0x6 == 0 && !name.eq_ignore_ascii_case("desktop.ini");
            shown.then(|| Entry { name, path: e.path(), is_dir: md.is_dir() })
        })
        .collect();
    v.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
    v.truncate(cap);
    v
}

pub fn name_without_ext(p: &str) -> &str {
    p.rsplit_once('.').map_or(p, |(s, _)| s)
}

/// One thing the side bar's search can find.
pub struct Found {
    pub name: String,
    pub key: String,
    pub path: PathBuf,
    /// Where it is, in words: `App`, or the folders above it.
    pub place: String,
    pub is_app: bool,
    pub is_dir: bool,
    pub depth: u8,
}

const MAX_FOUND: usize = 30_000;
/// Folders full of generated files: nobody searches these by name.
const SKIP: [&str; 14] = [
    "node_modules",
    ".git",
    ".venv",
    "venv",
    "__pycache__",
    "target",
    "dist",
    "build",
    ".next",
    ".idea",
    ".vscode",
    ".cache",
    ".gradle",
    "obj",
];

fn walk(root: &Path, dir: &Path, depth: u8, out: &mut Vec<Found>) {
    let place = match dir.strip_prefix(root) {
        Ok(r) if r.as_os_str().is_empty() => "Workspace".to_string(),
        Ok(r) => r.to_string_lossy().replace('\\', "  \u{203A}  "),
        Err(_) => return,
    };
    for e in list(dir, 5000) {
        if out.len() >= MAX_FOUND {
            return;
        }
        if e.is_dir && SKIP.iter().any(|s| s.eq_ignore_ascii_case(&e.name)) {
            continue;
        }
        let link = std::fs::symlink_metadata(&e.path).is_ok_and(|m| m.file_type().is_symlink());
        let below = (e.is_dir && depth < 5 && !link).then(|| e.path.clone());
        out.push(Found {
            key: format!("{} {place}", e.name).to_lowercase(),
            name: e.name,
            path: e.path,
            place: place.clone(),
            is_app: false,
            is_dir: e.is_dir,
            depth,
        });
        if let Some(d) = below {
            walk(root, &d, depth + 1, out);
        }
    }
}

fn apps(dir: &Path, depth: u8, out: &mut Vec<Found>) {
    for e in list(dir, 2000) {
        if e.is_dir {
            if depth < 4 {
                apps(&e.path, depth + 1, out);
            }
            continue;
        }
        let ext = e.path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !matches!(ext.as_str(), "lnk" | "url" | "appref-ms") {
            continue;
        }
        let name = name_without_ext(&e.name).to_string();
        let key = name.to_lowercase();
        if key.contains("uninstall") || out.iter().any(|f| f.key == key) {
            continue;
        }
        out.push(Found { name, key, path: e.path, place: "App".into(), is_app: true, is_dir: false, depth: 0 });
    }
}

/// Read the names of apps and of everything in the Workspace.
pub fn build_index_now(target: &Mutex<Vec<Found>>, workspace: &Path) {
    let p = crate::paths::paths();
    let mut v = vec![];
    for d in [&workspace.join("Shortcuts"), &p.start_menu, &p.common_start_menu] {
        apps(d, 0, &mut v);
    }
    walk(workspace, workspace, 0, &mut v);
    if let Ok(mut t) = target.lock() {
        *t = v;
    }
}

pub fn build_index(target: Arc<Mutex<Vec<Found>>>, workspace: PathBuf) {
    std::thread::spawn(move || build_index_now(&target, &workspace));
}

/// Run something that needs COM on a thread of its own.
pub fn com<R>(f: impl FnOnce() -> R) -> R {
    unsafe {
        let ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let r = f();
        if ok {
            CoUninitialize();
        }
        r
    }
}

/// Dark context menus where Windows is in dark mode. The two functions have numbers instead of names; when a Windows
/// version lacks them, menus stay light.
pub fn dark_menus() {
    unsafe {
        let Ok(ux) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        if let Some(f) = GetProcAddress(ux, PCSTR(135 as *const u8)) {
            let set_mode: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            set_mode(1);
        }
        if let Some(f) = GetProcAddress(ux, PCSTR(136 as *const u8)) {
            let apply: extern "system" fn() = std::mem::transmute(f);
            apply();
        }
    }
}
