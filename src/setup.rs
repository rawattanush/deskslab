//! Installing, starting, stopping and removing Deskslab.
//!
//! Everything is per user: no administrator rights, no services, no drivers, no network. What it changes on the
//! PC, in full:
//! * the program in `%LOCALAPPDATA%\Programs\Deskslab` and its data in `%LOCALAPPDATA%\Deskslab`;
//! * a Start menu shortcut, and an entry in "Installed apps" so Windows can remove it;
//! * one sign-in task (or, where tasks are not allowed, one entry in the user's Run key);
//! * the desktop picture, which is remembered first and put back on removal;
//! * whether the desktop icons are shown, if somebody chooses that; they come back on removal;
//! * a `Workspace` folder, which belongs to the user and stays.

use crate::paths::{paths, same, EXE};
use crate::settings::{Icons, Settings};
use crate::{auto, guide, log, shell, tidy, update};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper, DESKTOP_WALLPAPER_POSITION};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const TASK: &str = "Deskslab";
pub const BAR_CLASS: PCWSTR = w!("DeskslabSideBar");
pub const WALL_CLASS: PCWSTR = w!("DeskslabWallpaperControl");
pub const WINDOW_CLASS: PCWSTR = w!("DeskslabWindow");

/// What runs by itself. A type of its own, because two equal `PCWSTR` need not be `==`: that compares addresses.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Bar,
    Wall,
}

impl Part {
    fn class(self) -> PCWSTR {
        match self {
            Self::Bar => BAR_CLASS,
            Self::Wall => WALL_CLASS,
        }
    }

    fn arg(self) -> &'static str {
        match self {
            Self::Bar => "--bar",
            Self::Wall => "--wallpaper",
        }
    }
}

// ------------------------------------------------------------------ registry

fn registry_path(sub: &str) -> HSTRING {
    HSTRING::from(format!("{}\\Microsoft\\Windows\\CurrentVersion\\{sub}", paths().registry()))
}

enum Value<'a> {
    Text(&'a str),
    Number(u32),
}

fn write_registry(sub: &str, values: &[(&str, Value)]) -> Result<()> {
    unsafe {
        let mut key = HKEY::default();
        let path = registry_path(sub);
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &path,
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()?;
        let mut result = Ok(());
        for (name, v) in values {
            let (kind, bytes) = match v {
                Value::Text(s) => {
                    (REG_SZ, s.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>())
                }
                Value::Number(n) => (REG_DWORD, n.to_le_bytes().to_vec()),
            };
            result = result.and(RegSetValueExW(key, &HSTRING::from(*name), 0, kind, Some(&bytes)).ok());
        }
        let _ = RegCloseKey(key);
        result
    }
}

fn delete_value(sub: &str, name: &str) {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &registry_path(sub), &HSTRING::from(name));
    }
}

const UNINSTALL: &str = "Uninstall\\Deskslab";

fn register_app(exe: &Path) -> Result<()> {
    let (exe, dir) = (exe.display().to_string(), paths().install.display().to_string());
    let size = fs::metadata(&exe).map(|m| m.len() / 1024).unwrap_or(0) as u32;
    let remove = format!("\"{exe}\" --uninstall");
    write_registry(
        UNINSTALL,
        &[
            ("DisplayName", Value::Text("Deskslab")),
            ("DisplayVersion", Value::Text(env!("CARGO_PKG_VERSION"))),
            ("Publisher", Value::Text("Deskslab contributors")),
            ("DisplayIcon", Value::Text(&exe)),
            ("InstallLocation", Value::Text(&dir)),
            ("UninstallString", Value::Text(&remove)),
            ("QuietUninstallString", Value::Text(&format!("{remove} --quiet"))),
            ("URLInfoAbout", Value::Text(env!("CARGO_PKG_REPOSITORY"))),
            ("EstimatedSize", Value::Number(size)),
            ("NoModify", Value::Number(1)),
            ("NoRepair", Value::Number(1)),
        ],
    )
}

// ------------------------------------------------------------------ starting with Windows

/// `DOMAIN\user` of whoever runs this.
fn account() -> Option<String> {
    let (d, u) = (std::env::var("USERDOMAIN").ok()?, std::env::var("USERNAME").ok()?);
    (!u.is_empty()).then(|| format!("{d}\\{u}"))
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The sign-in task: this user only, never with raised rights, normal priority. A task starts the moment the
/// user signs in; Windows makes the Startup folder and the Run key wait.
fn task_xml(exe: &Path, user: &str) -> String {
    let (exe, user, dir) = (
        xml(&exe.display().to_string()),
        xml(user),
        xml(&exe.parent().map(|d| d.display().to_string()).unwrap_or_default()),
    );
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts the Deskslab side bar and wallpaper when you sign in.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>--start</Arguments><WorkingDirectory>{dir}</WorkingDirectory></Exec></Actions>
</Task>"#
    )
}

fn task_folder() -> Result<ITaskFolder> {
    unsafe {
        let none = VARIANT::default();
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        s.Connect(&none, &none, &none, &none)?;
        s.GetFolder(&BSTR::from("\\"))
    }
}

fn add_task(exe: &Path) -> Result<()> {
    let user = account().ok_or_else(|| Error::from(E_FAIL))?;
    unsafe {
        task_folder()?.RegisterTask(
            &BSTR::from(TASK),
            &BSTR::from(task_xml(exe, &user)),
            TASK_CREATE_OR_UPDATE.0,
            &VARIANT::from(BSTR::from(user)),
            &VARIANT::default(),
            TASK_LOGON_INTERACTIVE_TOKEN,
            &VARIANT::default(),
        )?;
    }
    Ok(())
}

/// Turn starting with Windows on or off. Returns how it was done, for the log.
pub fn set_autostart(on: bool) -> Result<&'static str> {
    let p = paths();
    if p.sandbox {
        return Ok("sandbox: not registered");
    }
    let exe = p.installed_exe();
    if !on {
        if let Ok(f) = task_folder() {
            let _ = unsafe { f.DeleteTask(&BSTR::from(TASK), 0) };
        }
        delete_value("Run", TASK);
        return Ok("off");
    }
    match add_task(&exe) {
        Ok(()) => {
            delete_value("Run", TASK);
            Ok("sign-in task")
        }
        Err(e) => {
            log::note(&format!("no sign-in task ({e}); using the Run key"));
            write_registry("Run", &[(TASK, Value::Text(&format!("\"{}\" --start", exe.display())))])?;
            Ok("Run key")
        }
    }
}

// ------------------------------------------------------------------ the desktop picture

/// Remember the desktop picture of every screen, with a copy of the file: Windows overwrites its own copy.
fn remember_wallpaper() -> Result<()> {
    let p = paths();
    let dir = p.data.join("before");
    if p.sandbox {
        return Ok(());
    }
    fs::create_dir_all(&dir)?;
    let mut lines = vec![];
    unsafe {
        let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        let ours = |i| -> Result<bool> {
            let id = take_string(d.GetMonitorDevicePathAt(i)?);
            Ok(crate::paths::within(Path::new(&take_string(d.GetWallpaper(&HSTRING::from(id))?)), &p.data))
        };
        if (0..d.GetMonitorDevicePathCount()?).any(|i| ours(i).unwrap_or(false)) {
            return Ok(()); // the picture is already Deskslab's; what was there before that is on record
        }
        lines.push(format!("position\t{}", d.GetPosition()?.0));
        lines.push(format!("colour\t{}", d.GetBackgroundColor()?.0));
        for i in 0..d.GetMonitorDevicePathCount()? {
            let Ok(id) = d.GetMonitorDevicePathAt(i) else { continue };
            let Ok(pic) = d.GetWallpaper(PCWSTR(id.0)) else { continue };
            let (id, mut pic) = (take_string(id), take_string(pic));
            if transcoded(Path::new(&pic)) {
                pic = chosen_picture().unwrap_or(pic);
            }
            let mut copy = PathBuf::new();
            if !pic.is_empty() {
                let ext = Path::new(&pic).extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or("jpg".into());
                copy = dir.join(format!("picture-{i}.{ext}"));
                if fs::copy(&pic, &copy).is_err() {
                    copy = PathBuf::new();
                }
            }
            lines.push(format!("screen\t{id}\t{pic}\t{}", copy.display()));
        }
    }
    fs::write(dir.join("wallpaper.txt"), lines.join("\r\n"))?;
    Ok(())
}

/// Windows' own copy of the desktop picture. It is overwritten with every change.
fn transcoded(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("TranscodedWallpaper"))
}

/// The file the person chose, for when Windows only names its copy of it.
fn chosen_picture() -> Option<String> {
    let mut b = [0u16; 1024];
    let to = Some(b.as_mut_ptr() as *mut _);
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, to, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }
        .ok()?;
    let pic = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0)?]);
    (Path::new(&pic).is_file() && !transcoded(Path::new(&pic))).then_some(pic)
}

unsafe fn take_string(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// Put the remembered desktop pictures back, unless the person has chosen another one since.
pub fn restore_wallpaper() -> Result<()> {
    let p = paths();
    let Ok(text) = fs::read_to_string(p.data.join("before").join("wallpaper.txt")) else { return Ok(()) };
    if p.sandbox {
        return Ok(());
    }
    let mut screens: Vec<(HSTRING, &str, &Path)> = vec![];
    let mut theirs = false; // did the person choose a picture of their own on some screen?
    unsafe {
        let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        for l in text.lines() {
            match l.split('\t').collect::<Vec<_>>()[..] {
                ["position", n] => {
                    if let Ok(n) = n.parse() {
                        let _ = d.SetPosition(DESKTOP_WALLPAPER_POSITION(n));
                    }
                }
                ["colour", n] => {
                    if let Ok(n) = n.parse() {
                        let _ = d.SetBackgroundColor(COLORREF(n));
                    }
                }
                ["screen", id, was, copy] => {
                    let id = HSTRING::from(id);
                    let now = d.GetWallpaper(&id).map(|p| take_string(p)).unwrap_or_default();
                    if !now.is_empty() && !crate::paths::within(Path::new(&now), &p.data) {
                        theirs = true; // made since: keep it
                        continue;
                    }
                    let own = Path::new(was);
                    let pic = if own.is_file() && !transcoded(own) { own } else { Path::new(copy) };
                    screens.push((id, was, pic));
                }
                _ => {}
            }
        }
        let Some((_, first, pic)) = screens.first() else { return Ok(()) };
        if !theirs && screens.iter().all(|(_, was, _)| was == first) {
            if pic.as_os_str().is_empty() {
                let mut none = [0u16]; // there was only a colour
                let (none, save) = (none.as_mut_ptr() as *mut _, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
                return SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(none), save);
            }
            // one picture for all: set screen by screen, Windows would forget which file it came from
            return d.SetWallpaper(PCWSTR::null(), &HSTRING::from(*pic));
        }
        for (id, _, pic) in &screens {
            let _ = d.SetWallpaper(id, &HSTRING::from(*pic));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ starting and stopping

/// Windows of a running Deskslab, with their process ids. The program file is checked, not just the window's name.
fn running(class: PCWSTR) -> Vec<(HWND, u32)> {
    let mut v = vec![];
    let mut after = HWND::default();
    while let Ok(h) = unsafe { FindWindowExW(None, after, class, None) } {
        after = h;
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        let mine = shell::program_of(pid).is_some_and(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(EXE)));
        if mine && pid != std::process::id() {
            v.push((h, pid));
        }
    }
    v
}

pub fn is_running(class: PCWSTR) -> bool {
    !running(class).is_empty()
}

/// Has this process opened Deskslab's window?
pub fn has_window(process: u32) -> bool {
    running(WINDOW_CLASS).iter().any(|(_, pid)| *pid == process)
}

/// Close one part politely; if it does not listen within five seconds, end it.
pub fn stop(class: PCWSTR) {
    for (h, pid) in running(class) {
        unsafe {
            let p = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid);
            let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
            if let Ok(p) = p {
                if WaitForSingleObject(p, 5000) != WAIT_OBJECT_0 {
                    log::note("a part did not close by itself; ended it");
                    let _ = TerminateProcess(p, 1);
                    WaitForSingleObject(p, 2000);
                }
                let _ = CloseHandle(p);
            }
        }
    }
}

/// Ask Deskslab windows of other processes to close. One that is moving files finishes that first, so none is ended.
fn close_windows() {
    let t = Instant::now();
    for (h, _) in running(WINDOW_CLASS) {
        let _ = unsafe { PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    while is_running(WINDOW_CLASS) && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub fn spawn(exe: &Path, arg: &str) -> io::Result<()> {
    let dir = exe.parent().unwrap_or(Path::new("."));
    std::process::Command::new(exe).arg(arg).current_dir(dir).spawn().map(|_| ())
}

/// Was this process given administrator rights? Setup does not need them, and the parts should not inherit them.
pub fn elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let (mut kind, mut n) = (TOKEN_ELEVATION_TYPE::default(), 0);
        let size = std::mem::size_of::<TOKEN_ELEVATION_TYPE>() as u32;
        let ok = GetTokenInformation(token, TokenElevationType, Some(&mut kind as *mut _ as *mut _), size, &mut n);
        let _ = CloseHandle(token);
        ok.is_ok() && kind == TokenElevationTypeFull
    }
}

/// Start what is switched on through the sign-in task, which always runs with normal rights.
fn start_as_user() -> Result<()> {
    add_task(&paths().installed_exe())?;
    unsafe {
        let folder = task_folder()?;
        folder.GetTask(&BSTR::from(TASK))?.Run(&VARIANT::default())?;
        if !Settings::load().autostart {
            folder.DeleteTask(&BSTR::from(TASK), 0)?;
        }
    }
    Ok(())
}

/// Start one part from the installed program, and wait until it is there.
pub fn start(part: Part) -> bool {
    let (class, arg) = (part.class(), part.arg());
    if is_running(class) {
        return true;
    }
    if !elevated() || start_as_user().is_err() {
        if let Err(e) = spawn(&paths().installed_exe(), arg) {
            log::note(&format!("could not start {arg}: {e}"));
            return false;
        }
    }
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        if is_running(class) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// The settings changed: the side bar and the wallpaper read them again.
pub const WM_CHANGED: u32 = WM_APP + 1;

pub fn changed(class: PCWSTR) {
    for (h, _) in running(class) {
        let _ = unsafe { PostMessageW(h, WM_CHANGED, WPARAM(0), LPARAM(0)) };
    }
}

/// `--start`, at sign-in: the wallpaper in a process of its own, the side bar in this one.
pub fn start_all() -> Result<()> {
    let set = Settings::load();
    if !paths().is_installed() {
        return Ok(());
    }
    sweep();
    if set.wallpaper && !is_running(WALL_CLASS) {
        if let Err(e) = spawn(&paths().installed_exe(), "--wallpaper") {
            log::note(&format!("could not start the wallpaper: {e}"));
        }
    }
    if set.bar {
        crate::bar::main()?;
    }
    Ok(())
}

/// Switch the side bar or the wallpaper on or off, now and for later.
pub fn switch(part: Part, on: bool) -> bool {
    Settings::update(|s| match part {
        Part::Bar => s.bar = on,
        Part::Wall => s.wallpaper = on,
    });
    if part == Part::Bar && !on {
        icons_back(true);
    }
    if paths().sandbox {
        return true;
    }
    if on {
        if part == Part::Wall {
            let _ = remember_wallpaper();
        }
        return start(part);
    }
    stop(part.class());
    if part == Part::Wall {
        if let Err(e) = restore_wallpaper() {
            log::note(&format!("the old desktop picture could not be restored: {}", e.message()));
        }
    }
    true
}

/// Open Deskslab's window, from the side bar.
pub fn open_window(page: Option<&str>) {
    let exe = std::env::current_exe().unwrap_or_else(|_| paths().installed_exe());
    if let Err(e) = std::process::Command::new(exe).args(page).spawn() {
        log::note(&format!("the window did not open: {e}"));
    }
}

// ------------------------------------------------------------------ the icons on the desktop

/// Are the desktop icons shown? `None` when Windows doesn't say.
pub fn icons_shown() -> Option<bool> {
    match paths().sandbox {
        true => Some(Settings::load().icons != Icons::Hidden),
        false => shell::icons_shown(),
    }
}

/// Will the icons be hidden as soon as the side bar is there?
pub fn icons_hidden() -> bool {
    let s = Settings::load();
    s.bar && s.icons == Icons::Resting || icons_shown() == Some(false)
}

/// Show or hide the desktop icons, now and for later. That Deskslab has hidden them is remembered, so that they can come
/// back; what somebody has hidden on their own stays their affair.
pub fn show_icons(on: bool) -> bool {
    // Windows only knows "the other way round": two at once would undo each other
    let _turn = Turn::at(w!("Local\\Deskslab.Icons"), 10_000);
    let remember = |icons| drop(Settings::update(|s| s.icons = icons));
    let done = match icons_shown() {
        Some(now) if now == on => {
            if !on && Settings::load().icons == Icons::Resting {
                remember(Icons::Hidden);
            }
            true
        }
        Some(_) => {
            if !on {
                remember(Icons::Hidden); // first, in case it only happens later
            }
            paths().sandbox || shell::switch_icons(on)
        }
        // Explorer reads this when it starts
        None => on && write_registry("Explorer\\Advanced", &[("HideIcons", Value::Number(0))]).is_ok(),
    };
    if on && done {
        remember(Icons::Untouched);
    }
    done
}

/// The side bar goes, so icons that Deskslab has hidden have to be back. `rest`: only until the side bar is back, too.
pub fn icons_back(rest: bool) -> bool {
    if Settings::load().icons != Icons::Hidden {
        return true;
    }
    let by_hand = icons_shown() == Some(true); // somebody wants to see them, also when the side bar is back
    let done = show_icons(true);
    if rest && done && !by_hand {
        Settings::update(|s| s.icons = Icons::Resting);
    }
    done
}

// ------------------------------------------------------------------ installing

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Program,
    Folders,
    Tidy,
    Wallpaper,
    Register,
    Start,
}

impl Step {
    pub fn label(self) -> &'static str {
        match self {
            Step::Program => "Copying the program",
            Step::Folders => "Making your Workspace",
            Step::Tidy => "Tidying the desktop",
            Step::Wallpaper => "Drawing the wallpaper for your screen",
            Step::Register => "Adding it to the Start menu",
            Step::Start => "Starting it",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Waiting,
    Working(usize, usize),
    /// A download: how much of how much.
    Megabytes(usize, usize),
    Done,
    /// It went on without this step; the text says why.
    Skipped,
}

/// The side bar is back, so the icons need not be. Asked again here, because it may just have been switched off.
pub fn rest_is_over() {
    let _turn = Turn::at(w!("Local\\Deskslab.Icons"), 10_000);
    let s = Settings::load();
    if s.bar && s.icons == Icons::Resting {
        show_icons(false);
    }
}

/// What to do when Explorer doesn't listen.
pub const ICONS_BY_HAND: &str = "Right-click the desktop and choose View, then Show desktop icons.";

pub struct Choices {
    pub settings: Settings,
    pub tidy: Option<(tidy::Plan, Vec<tidy::Kind>)>,
    /// Hide the desktop icons, or show them. `None`: leave them as they are.
    pub hide_icons: Option<bool>,
}

impl Choices {
    pub fn steps(&self) -> Vec<Step> {
        let mut v = vec![Step::Program, Step::Folders];
        if self.tidy.is_some() {
            v.push(Step::Tidy);
        }
        if self.settings.wallpaper {
            v.push(Step::Wallpaper);
        }
        v.extend([Step::Register, Step::Start]);
        v
    }
}

#[derive(Default, Debug)]
pub struct Outcome {
    pub report: tidy::Report,
    pub workspace: PathBuf,
    /// The version that was here before.
    pub from: Option<update::Version>,
    /// Things that did not work but did not stop the setup.
    pub notes: Vec<String>,
}

/// A virus scanner may hold a program that was just written, so this tries for about three seconds.
pub fn patiently<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for wait in [50, 100, 200, 400, 800, 1600] {
        match f() {
            // access denied, in use, locked, looked into
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33 | 1224)) => {
                std::thread::sleep(Duration::from_millis(wait))
            }
            r => return r,
        }
    }
    f()
}

fn place_program(from: &Path, to: &Path) -> io::Result<()> {
    if same(from, to) {
        return Ok(());
    }
    patiently(|| place_now(from, to))
}

/// In one step, so that there is a program to start at every moment, even if the power fails. Windows does not allow that
/// while the old one is running: then it is moved out of the way first, and goes back if the new one does not get there.
fn place_now(from: &Path, to: &Path) -> io::Result<()> {
    let new = to.with_extension("new");
    let r = place_by(&new, from, to);
    if r.is_err() {
        let _ = fs::remove_file(&new); // or half of it, when the disk is full
    }
    r
}

fn place_by(new: &Path, from: &Path, to: &Path) -> io::Result<()> {
    let bytes = fs::read(from)?;
    let mut file = fs::File::create(new)?;
    file.write_all(&bytes)?;
    file.sync_all()?; // on the disk, not only in memory, before the old one goes
    drop(file);
    if fs::read(new)? != bytes {
        return Err(io::Error::other("the copy is not the same as the original"));
    }
    // everything that was running has just been told to close, and may need a moment to end
    for _ in 0..15 {
        if fs::rename(new, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let old = if to.exists() { Some(park(to)?) } else { None };
    let r = fs::rename(new, to);
    if let Some(old) = old {
        let _ = if r.is_ok() { fs::remove_file(old) } else { fs::rename(old, to) };
    }
    r
}

const ASIDE: &str = "deskslab-old-";

/// Delete program files that were still running when they were set aside.
fn sweep() {
    let places = [std::env::temp_dir(), paths().install.clone()]; // the two that `set_aside` uses
    for e in places.iter().filter_map(|d| fs::read_dir(d).ok()).flatten().flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(ASIDE) && name.ends_with(".tmp") && e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = fs::remove_file(e.path());
        }
    }
    update::clear();
}

/// Get rid of a program file that may be running.
fn set_aside(exe: &Path) -> io::Result<()> {
    fs::remove_file(exe).or_else(|_| park(exe).map(|_| ()))
}

/// Move a program file that may be running to the Temp folder. The next start deletes it, or Windows does.
fn park(exe: &Path) -> io::Result<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let name = format!("{ASIDE}{stamp}.tmp");
    // Temp is nearly always on the same drive; if not, park it next to the program
    let to = |place: PathBuf| fs::rename(exe, &place).map(|_| place);
    to(std::env::temp_dir().join(&name)).or_else(|_| to(exe.with_file_name(&name)))
}

/// Set everything up. Only a missing program or Workspace is a failure; anything else is noted and passed over.
pub fn install(c: &Choices, tell: &mut dyn FnMut(Step, State)) -> std::result::Result<Outcome, String> {
    let p = paths();
    let mut out = Outcome::default();
    let mut settings = c.settings.clone();
    let updating = p.is_installed();

    tell(Step::Program, State::Working(0, 0));
    sweep();
    close_windows();
    stop(BAR_CLASS);
    stop(WALL_CLASS);
    let me = std::env::current_exe().map_err(|e| format!("Windows would not say where this program is: {e}"))?;
    let exe = p.installed_exe();
    out.from = shell::version_of(&exe);
    let placed =
        fs::create_dir_all(&p.install).and_then(|_| fs::create_dir_all(&p.data)).and_then(|_| place_program(&me, &exe));
    if let Err(e) = placed {
        if updating && !p.sandbox {
            // the old version is still there: nobody should be left without their side bar
            let parts = [(settings.wallpaper, Part::Wall), (settings.bar, Part::Bar)];
            for (_, part) in parts.into_iter().filter(|(on, _)| *on) {
                start(part);
            }
        }
        let why = format!("Could not copy the program to {}: {e}", p.install.display());
        log::note(&why);
        return Err(why);
    }
    // a missing text file is no reason to stop
    if let Err(e) = fs::write(p.install.join(guide::LEGAL_FILE), guide::LEGAL_TEXT.replace('\n', "\r\n")) {
        log::note(&format!("the licence file could not be written: {e}"));
    }
    log::note(&format!("{} {}", if updating { "updating to" } else { "installing" }, env!("CARGO_PKG_VERSION")));
    tell(Step::Program, State::Done);

    tell(Step::Folders, State::Working(0, 0));
    settings.workspace = tidy::choose_workspace(&p.desktop, &settings.workspace);
    let made = tidy::make_workspace(&settings.workspace)
        .map_err(|e| format!("Could not make the folder {}: {e}", settings.workspace.display()))?;
    remember_folders(&made);
    settings.icons = Settings::load().icons; // may have changed since the window was opened
    settings.save().map_err(|e| format!("Could not save the settings: {e}"))?;
    if let Err(e) = auto::installed(settings.auto) {
        log::note(&format!("could not note what stays on the desktop: {e}"));
    }
    out.workspace = settings.workspace.clone();
    tell(Step::Folders, State::Done);

    if let Some((plan, kinds)) = &c.tidy {
        match tidy_now(plan, kinds, &settings.workspace, &mut |a, b| tell(Step::Tidy, State::Working(a, b))) {
            Ok(r) => {
                out.report = r;
                tell(Step::Tidy, State::Done);
            }
            Err(e) => {
                out.notes.push(format!("The desktop was not tidied: {e}"));
                tell(Step::Tidy, State::Skipped);
            }
        }
    }

    if settings.wallpaper {
        tell(Step::Wallpaper, State::Working(0, 0));
        if let Err(e) = remember_wallpaper() {
            log::note(&format!("the old desktop picture could not be read: {e}"));
        }
        match crate::wall::prepare(&settings.scene) {
            Ok(()) => tell(Step::Wallpaper, State::Done),
            Err(e) => {
                out.notes.push(format!("The wallpaper could not be drawn: {}", e.message()));
                tell(Step::Wallpaper, State::Skipped);
            }
        }
    }

    tell(Step::Register, State::Working(0, 0));
    let shortcut = fs::create_dir_all(&p.start_menu).map_err(Error::from).and_then(|_| {
        shell::create_shortcut(&p.start_menu.join("Deskslab.lnk"), &exe, "Side bar, wallpaper and desktop tidy-up")
    });
    let entry = register_app(&exe);
    let auto = set_autostart(settings.autostart);
    log::note(&format!("starts with Windows: {auto:?}"));
    let mut fine = true;
    for (r, what) in [
        (shortcut, "The Start menu shortcut could not be made"),
        (entry, "It could not be listed under Installed apps"),
        (auto.map(|_| ()), "It could not be set to start with Windows"),
    ] {
        if let Err(e) = r {
            out.notes.push(format!("{what}: {}", e.message()));
            fine = false;
        }
    }
    tell(Step::Register, if fine { State::Done } else { State::Skipped });

    tell(Step::Start, State::Working(0, 0));
    let (mut ok, mut bar) = (true, settings.bar);
    if !p.sandbox {
        for (on, part, what) in
            [(settings.wallpaper, Part::Wall, "The wallpaper"), (settings.bar, Part::Bar, "The side bar")]
        {
            if on && !start(part) {
                out.notes.push(format!("{what} did not start. The log file says why."));
                ok = false;
                bar &= part != Part::Bar;
            }
        }
    }
    // without the side bar, nobody would find what is on the desktop
    let fine = match c.hide_icons {
        _ if !bar => icons_back(true),
        Some(hide) => show_icons(!hide),
        None => true,
    };
    if !fine {
        let what = if bar && c.hide_icons == Some(true) { "hidden" } else { "shown again" };
        out.notes.push(format!("The desktop icons could not be {what}. {ICONS_BY_HAND}"));
        ok = false;
    }
    tell(Step::Start, if ok { State::Done } else { State::Skipped });
    if updating {
        sweep();
        let n = crate::wall::clear_outdated();
        log::note(&format!("cleared {n} old wallpaper files"));
    }
    out.notes.iter().for_each(|n| log::note(n));
    log::note("setup finished");
    Ok(out)
}

/// Only one Deskslab process at a time moves files, switches the desktop icons or changes the settings.
pub struct Turn(HANDLE);

impl Turn {
    /// `None` when another one is still at it after `wait` milliseconds.
    pub fn take(wait: u32) -> Option<Self> {
        Self::at(w!("Local\\Deskslab.Files"), wait)
    }

    /// The same thread can take a turn that it already has.
    pub fn at(name: PCWSTR, wait: u32) -> Option<Self> {
        unsafe {
            let h = CreateMutexW(None, false, name).ok()?;
            let r = WaitForSingleObject(h, wait);
            if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                return Some(Self(h));
            }
            let _ = CloseHandle(h);
            None
        }
    }

    /// For somebody who has clicked and waits for the result.
    fn soon() -> io::Result<Self> {
        Self::take(20_000).ok_or_else(|| io::Error::other("Deskslab is still moving other files"))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn records() -> PathBuf {
    paths().data.join("tidy")
}

pub fn tidy_now(
    plan: &tidy::Plan,
    kinds: &[tidy::Kind],
    workspace: &Path,
    progress: &mut dyn FnMut(usize, usize),
) -> io::Result<tidy::Report> {
    let _turn = Turn::soon()?;
    move_out(plan, kinds, workspace, false, progress)
}

/// `auto`: Deskslab does this by itself. The caller has the turn.
pub fn move_out(
    plan: &tidy::Plan,
    kinds: &[tidy::Kind],
    workspace: &Path,
    auto: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> io::Result<tidy::Report> {
    let p = paths();
    let chosen = |k| kinds.contains(&k);
    let r = tidy::run(plan, &chosen, (&p.desktop, &p.public_desktop), workspace, &records(), auto, progress)?;
    shell::refresh(&p.desktop);
    shell::refresh(&p.public_desktop);
    note_report(if auto { "tidied new things" } else { "tidied the desktop" }, &r);
    auto::stay(&r.places); // when somebody brings one of them back
    Ok(r)
}

/// Move what was dropped on a folder of the side bar into that folder.
pub fn drop_into(dir: &Path, things: &[PathBuf]) -> io::Result<tidy::Report> {
    let p = paths();
    let _turn = Turn::soon()?;
    let mut keep = vec![p.desktop.clone(), p.public_desktop.clone(), p.documents.clone(), p.downloads.clone()];
    keep.extend([p.pictures.clone(), p.install.clone(), p.data.clone(), Settings::load().workspace]);
    keep.extend(p.personal.clone());
    keep.retain(|k| !k.as_os_str().is_empty());
    let r = tidy::drop_into(dir, things, &keep, &records())?;
    let mut places: Vec<&Path> = things.iter().filter_map(|t| t.parent()).chain([dir]).collect();
    places.sort();
    places.dedup();
    places.into_iter().filter(|d| tidy::drive(d).is_some()).for_each(shell::refresh);
    note_report(&format!("dropped into {}", dir.display()), &r);
    auto::stay(&r.places); // on the desktop, too: somebody has put it there on purpose
    Ok(r)
}

fn note_report(what: &str, r: &tidy::Report) {
    log::note(&format!("{what}: {} moved, {} left", r.moved, r.left.len()));
    r.left.iter().for_each(|s| log::note(&format!("  \"{}\" stayed: {}", s.name, s.why)));
}

/// Undo the latest tidy-up. `None` when there is nothing to undo.
pub fn put_back(progress: &mut dyn FnMut(usize, usize)) -> Option<io::Result<tidy::Report>> {
    let _turn = match Turn::soon() {
        Ok(t) => t,
        Err(e) => return Some(Err(e)),
    };
    Some(take_back(&tidy::open_records(&records()).into_iter().next()?, progress))
}

/// Undo one record. The caller has the turn.
fn take_back(record: &Path, progress: &mut dyn FnMut(usize, usize)) -> io::Result<tidy::Report> {
    let p = paths();
    let r = tidy::undo(record, (&p.desktop, &p.public_desktop), !elevated(), progress)?;
    let mut places: Vec<&Path> = r.places.iter().filter_map(|t| t.parent()).chain([&*p.desktop]).collect();
    places.sort();
    places.dedup();
    places.into_iter().for_each(shell::refresh);
    note_report("put things back", &r);
    auto::stay(&r.places);
    Ok(r)
}

/// Undo one particular record: what the side bar has just done.
pub fn put_back_one(record: &Path) -> io::Result<tidy::Report> {
    let _turn = Turn::soon()?;
    take_back(record, &mut |_, _| {})
}

fn made_list() -> PathBuf {
    paths().data.join("folders.txt")
}

fn remember_folders(made: &[PathBuf]) {
    let mut all = fs::read_to_string(made_list()).unwrap_or_default();
    for d in made {
        all += &format!("{}\r\n", d.display());
    }
    let _ = fs::write(made_list(), all);
}

// ------------------------------------------------------------------ removing

/// Remove everything Deskslab added. The Workspace and the files in it stay; its own folders go only if empty.
pub fn uninstall(put_files_back: bool, tell: &mut dyn FnMut(&str)) -> Vec<String> {
    let p = paths();
    let mut problems = vec![];
    close_windows();
    if put_files_back {
        tell("Putting your files back");
        let _turn = Turn::take(20_000);
        for record in tidy::open_records(&records()) {
            match take_back(&record, &mut |_, _| {}) {
                Ok(r) => problems.extend(r.left.into_iter().map(|s| format!("{} stayed: {}", s.name, s.why))),
                Err(e) => problems.push(format!("Some files could not be put back: {e}")),
            }
        }
    }
    tell("Closing the side bar and wallpaper");
    stop(BAR_CLASS);
    stop(WALL_CLASS);
    tell("Restoring your desktop");
    if !icons_back(false) {
        problems.push(format!("Your desktop icons are still hidden. {ICONS_BY_HAND}"));
    }
    if let Err(e) = restore_wallpaper() {
        problems.push(format!("Your old desktop picture could not be restored: {}", e.message()));
    }
    tell("Removing the program");
    let _ = set_autostart(false);
    let _ = fs::remove_file(p.start_menu.join("Deskslab.lnk"));
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &registry_path(UNINSTALL));
        if p.sandbox {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(p.registry()));
        }
    }
    let made = fs::read_to_string(made_list()).unwrap_or_default();
    tidy::remove_if_empty(made.lines().map(PathBuf::from).collect());
    // a downloaded version that was just closed may need a moment to end
    let _ = patiently(update::folder_is_gone);
    // this includes the undo records: from here on, tidied files are simply files in the Workspace
    if let Err(e) = remove_own_folder(&p.data) {
        problems.push(format!("{} could not be removed: {e}", p.data.display()));
    }
    let exe = p.installed_exe();
    if exe.exists() {
        if let Err(e) = set_aside(&exe) {
            problems.push(format!("{} could not be removed: {e}", exe.display()));
        }
    }
    let _ = fs::remove_file(exe.with_extension("new"));
    let _ = fs::remove_file(p.install.join(guide::LEGAL_FILE));
    let _ = fs::remove_dir(&p.install);
    problems
}

/// Delete one of Deskslab's own folders. The name is checked, and links are not followed.
fn remove_own_folder(dir: &Path) -> io::Result<()> {
    let ours = dir.is_absolute() && dir.file_name().is_some_and(|n| n == "Deskslab");
    match fs::symlink_metadata(dir) {
        Err(_) => Ok(()),
        Ok(m) if !ours || m.file_type().is_symlink() => Err(io::Error::other("it is not Deskslab's own folder")),
        Ok(_) => fs::remove_dir_all(dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_text_is_escaped() {
        let x = task_xml(Path::new("C:\\Users\\R&D <x>\\Deskslab.exe"), "PC\\R&D");
        assert!(x.contains("C:\\Users\\R&amp;D &lt;x&gt;\\Deskslab.exe"));
        assert!(x.contains("<UserId>PC\\R&amp;D</UserId>"));
        assert!(!x.contains("R&D"));
    }

    #[test]
    fn a_program_that_is_held_for_a_moment_is_put_in_place() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = crate::paths::empty("held");
        let (from, to) = (dir.join("from.exe"), dir.join("to.exe"));
        fs::write(&from, "new").unwrap();
        fs::write(&to, "old").unwrap();
        let held = fs::File::options().create(true).append(true).share_mode(0).open(dir.join("to.new")).unwrap();
        let scanner = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        place_program(&from, &to).unwrap();
        scanner.join().unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"new");
        // what does not go away by itself is still an error, and at once
        let t = Instant::now();
        assert!(place_program(&dir.join("gone.exe"), &to).is_err() && t.elapsed() < Duration::from_secs(2));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn when_the_new_program_does_not_get_there_the_old_one_goes_back() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = crate::paths::empty("back");
        let (from, to) = (dir.join("from.exe"), dir.join("to.exe"));
        fs::write(&from, "new").unwrap();
        fs::write(&to, "old").unwrap();
        // held in a way that lets it be written and read, but not be renamed
        let hold = || fs::File::options().create(true).append(true).share_mode(3).open(dir.join("to.new")).unwrap();
        let held = hold();
        assert!(place_now(&from, &to).is_err());
        assert_eq!(fs::read(&to).unwrap(), b"old");
        drop(held);
        // the old one itself is held: it stays, and no half new one beside it
        let held = fs::File::options().read(true).share_mode(1).open(&to).unwrap();
        assert!(place_now(&from, &to).is_err());
        assert_eq!(fs::read(&to).unwrap(), b"old");
        assert!(!dir.join("to.new").exists());
        drop(held);
        place_now(&from, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"new");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_part_is_itself() {
        let text = |p: PCWSTR| unsafe { p.to_string() }.unwrap();
        assert_eq!((text(Part::Bar.class()), Part::Bar.arg()), (text(BAR_CLASS), "--bar"));
        assert_eq!((text(Part::Wall.class()), Part::Wall.arg()), (text(WALL_CLASS), "--wallpaper"));
        assert!(Part::Bar != Part::Wall && text(BAR_CLASS) != text(WALL_CLASS));
    }

    #[test]
    fn a_turn_is_for_one_thread_at_a_time() {
        let name = w!("Local\\Deskslab.Test.Turn");
        let first = Turn::at(name, 0);
        assert!(first.is_some() && Turn::at(name, 0).is_some(), "the same thread may");
        assert!(std::thread::spawn(|| Turn::at(w!("Local\\Deskslab.Test.Turn"), 0).is_none()).join().unwrap());
        drop(first);
        assert!(std::thread::spawn(|| Turn::at(w!("Local\\Deskslab.Test.Turn"), 0).is_some()).join().unwrap());
    }

    #[test]
    fn only_its_own_folder_can_be_deleted() {
        let d = crate::paths::empty("own");
        fs::create_dir_all(d.join("Deskslab")).unwrap();
        assert!(remove_own_folder(&d).is_err());
        assert!(d.is_dir());
        remove_own_folder(&d.join("Deskslab")).unwrap();
        assert!(!d.join("Deskslab").exists());
        fs::remove_dir(&d).unwrap();
    }
}
