//! The side bar: slides in at the left edge of the main screen. How busy the PC is, folders, search, and the wallpaper
//! picker.
//!
//! It is one see-through window that is only drawn while it is open. Hidden, it looks where the mouse is 25 times a
//! second and does nothing else.

use crate::arrivals::{self, Desk, New};
use crate::gfx::*;
use crate::settings::{Icons, Settings};
use crate::shell::{self, Found};
use crate::style::*;
use crate::usage::{self, What};
use crate::wall::picture;
use crate::{auto, drop, log, paths::paths, setup, tidy, update};
use std::cell::RefCell;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{
    MonitorFromPoint, ScreenToClient, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const T_ANIM: usize = 1;
const T_POLL: usize = 2;
const POLL_MS: u32 = 40;
const WM_APPBAR: u32 = WM_APP + 2;
/// A background thread has read the folders, or added a picture.
const WM_READY: u32 = WM_APP + 3;
/// There are new numbers about the PC.
const WM_USAGE: u32 = WM_APP + 4;

struct Folder {
    label: String,
    /// "01" to "99" for the numbered folders of the Workspace.
    num: Option<String>,
    path: PathBuf,
    glyph: char,
    count: usize,
    open: bool,
    inside: Vec<(String, PathBuf, bool)>,
}

/// A search result. It is a copy: the list of files is read again now and then, also while somebody is typing, and what
/// is on the screen must stay what a click opens.
struct Hit {
    name: String,
    place: String,
    path: PathBuf,
    glyph: char,
}

#[derive(Clone, PartialEq)]
enum Row {
    Head,
    Update,
    /// How busy the PC is; below it, when one number is open, a line about it and the programs that use most.
    Usage,
    UsageNote,
    Program(usize),
    Search,
    Folder(usize),
    Item(usize, usize),
    Hit(usize),
    /// This PC and the Recycle Bin share a row.
    Place(Place),
    Tidy,
    Scenes,
}

/// Places that are not folders on a drive.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Pc,
    Bin,
}

impl Place {
    /// Its icon, its name, and what Explorer calls it.
    fn about(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Place::Pc => ("\u{E977}", "THIS PC", "shell:MyComputerFolder"),
            Place::Bin => ("\u{E74D}", "RECYCLE BIN", "shell:RecycleBinFolder"),
        }
    }
}

/// What the window procedure should do once the bar is no longer borrowed: these may show menus or dialogs.
#[derive(Default)]
enum Act {
    #[default]
    None,
    NoActivate,
    Open(PathBuf),
    Reveal(PathBuf),
    Place(Place),
    Menu,
    PictureMenu(String),
    AddPicture,
    Update,
    Focus,
    Tidy,
    /// Tell what stays on the desktop, and why.
    Why,
    PutBack(PathBuf),
    /// Into this folder, these things.
    Move(PathBuf, Vec<PathBuf>),
}

/// What came of moving files, on the row for tidying.
struct Moved {
    text: String,
    more: String,
    /// The record that takes it back.
    record: Option<PathBuf>,
    /// What did not move.
    stays: Vec<tidy::Stay>,
    at: Instant,
}

impl Moved {
    /// How long it can be read, and taken back with one click.
    const SECONDS: u64 = 20;

    fn new(text: impl Into<String>, more: &str, record: Option<PathBuf>) -> Self {
        Self { text: text.into(), more: more.to_uppercase(), record, stays: vec![], at: Instant::now() }
    }

    /// `more`: where things went. `stays`: what nobody tried to move, with the reasons.
    fn of(result: std::io::Result<tidy::Report>, more: &str, mut stays: Vec<tidy::Stay>) -> Self {
        match result {
            Ok(r) => {
                let text = match (r.moved, r.left.len()) {
                    (0, 0) => "ALREADY TIDY".into(),
                    (0, _) => "NOT MOVED".into(),
                    (n, _) => format!("{n} MOVED"),
                };
                stays.splice(0..0, r.left);
                let more = match (&stays[..], r.moved) {
                    ([], 0) => "nothing had to move".into(),
                    ([], _) => more.into(),
                    ([one], 0) if text == "NOT MOVED" => one.why.clone(),
                    ([_], _) => "1 stays: click to see why".into(),
                    (all, _) => format!("{} stay: click to see why", all.len()),
                };
                Self { stays, ..Self::new(text, &more, r.record) }
            }
            Err(e) => {
                log::note(&format!("nothing was moved: {e}"));
                Self::new("NOT MOVED", "the log file says why", None)
            }
        }
    }
}

/// Results from background threads.
#[derive(Default)]
struct Inbox {
    folders: Option<(Vec<Folder>, usize)>,
    picture: Option<std::result::Result<String, String>>,
    moved: Option<Moved>,
}

struct Fonts {
    date: Font,
    num: Font,
    label: Font,
    tag: Font,
    tag_right: Font,
    small: Font,
    sub: Font,
    icon: Font,
    icon_small: Font,
    value: Font,
    unit: Font,
    value_right: Font,
}

struct Bar {
    hwnd: HWND,
    surf: Surface,
    font: Fonts,
    /// Pixels per unit: 1 at 100 % scaling.
    s: f32,
    sh: f32,
    folders: Vec<Folder>,
    /// How many of them are in the Workspace; the rest are Downloads and so on.
    in_workspace: usize,
    workspace: PathBuf,
    pinned: bool,
    show: Spring,
    wide: Spring,
    slab_y: Spring,
    slab_h: Spring,
    /// It is under one half of a row, not under a whole one.
    slab_on: Option<Place>,
    slab_a: Ease,
    scroll: Ease,
    height: Ease,
    tick: Instant,
    content_h: f32,
    hover: Option<Row>,
    hover_button: bool,
    rows: Vec<(Rect, Row)>,
    panel: Rect,
    typing: bool,
    query: String,
    hits: Vec<Hit>,
    pick: usize,
    index: Arc<Mutex<Vec<Found>>>,
    index_at: Instant,
    /// How long the mouse has been at the edge, and away from the open bar (ms).
    dwell: u32,
    away: u32,
    moving: bool,
    tracking: bool,
    inbox: Arc<Mutex<Inbox>>,
    loading: bool,
    load_again: bool,
    loaded_at: Instant,
    scenes: Vec<Scene>,
    scene: usize,
    scene_hover: Option<usize>, // scenes.len() is the "+" tile
    adding: bool,
    note: Option<(String, Instant)>,
    watch: u32,
    seen: [Option<SystemTime>; 4],
    /// What has come and nobody has looked at yet, what is on the desktop, and when these last changed.
    new: New,
    desk: Desk,
    desk_seen: [Option<SystemTime>; 3],
    /// There is a newer Deskslab, and when to see next whether it is time to ask.
    newer: Option<update::Version>,
    ask_at: Instant,
    ask: update::When,
    /// Looks every three seconds while the bar is hidden, so the first number is right at once.
    meter: usage::Meter,
    /// Measures while the bar is on the screen.
    measuring: Option<usage::Watch>,
    now: usage::Now,
    /// The number whose programs are shown, those programs, and how many lines they have.
    usage_open: Option<What>,
    usage_hover: Option<What>,
    programs: Vec<usage::App>,
    program_rows: usize,
    /// Files are being moved, and what came of it the last time.
    busy: bool,
    moved: Option<Moved>,
    /// The desktop icons came back while the bar was away: hide them again.
    rest: bool,
    /// When to look for new things on the desktop, if that is switched on.
    tidy_at: Instant,
    /// What somebody is dragging over the bar, and since when it has been at the edge of the screen.
    drag: Vec<PathBuf>,
    drag_edge: Option<Instant>,
    pal_from: Pal,
    pal: Ease,
}

fn glyph_of(name: &str, is_dir: bool) -> char {
    if is_dir {
        return '\u{E8B7}';
    }
    match name.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "heic" => '\u{E91B}',
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "html" | "css" | "json" | "c" | "cpp" | "h" | "java" | "go"
        | "ps1" | "cs" | "toml" | "yml" | "yaml" | "ipynb" => '\u{E943}',
        "zip" | "rar" | "7z" | "tar" | "gz" => '\u{E7B8}',
        "mp4" | "mkv" | "mov" | "avi" | "webm" => '\u{E714}',
        "mp3" | "wav" | "flac" | "m4a" | "ogg" => '\u{E8D6}',
        "lnk" | "exe" | "url" | "msi" => '\u{E8A7}',
        _ => '\u{E8A5}',
    }
}

/// "01 Projects" is folder 01, "Projects".
fn split_number(name: &str) -> (Option<String>, String) {
    match name.trim().split_once(' ') {
        Some((n, rest)) if (1..=3).contains(&n.len()) && n.bytes().all(|c| c.is_ascii_digit()) => {
            (Some(n.into()), rest.trim().into())
        }
        _ => (None, name.trim().into()),
    }
}

/// The folders on the bar and how many of them belong to the Workspace. A folder on a sleeping or missing drive can
/// take long to answer, so this never runs on the thread that draws.
fn read_folders(workspace: &Path, open: &[PathBuf]) -> (Vec<Folder>, usize) {
    let folder = |label: String, num, path: PathBuf, glyph| {
        let is_open = open.contains(&path);
        let mut all = shell::list(&path, 1000);
        if path == paths().desktop {
            // Windows shows the desktop that all users share together with one's own
            all.extend(shell::list(&paths().public_desktop, 1000));
            all.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase()));
        }
        let inside = all.iter().take(if is_open { 250 } else { 0 });
        let inside = inside.map(|e| (e.name.clone(), e.path.clone(), e.is_dir)).collect();
        Folder { label, num, count: all.len(), path, glyph, open: is_open, inside }
    };
    let mut v = vec![];
    for e in shell::list(workspace, 60) {
        if !e.is_dir || e.name.starts_with(['_', '.']) {
            continue;
        }
        let (num, label) = split_number(&e.name);
        v.push(folder(label, num, e.path, '\u{E8B7}'));
    }
    let n = v.len();
    let p = paths();
    for (label, path, glyph) in [
        ("Downloads", &p.downloads, '\u{E896}'),
        ("Documents", &p.documents, '\u{E8A5}'),
        ("Pictures", &p.pictures, '\u{E91B}'),
        ("Desktop", &p.desktop, '\u{E7F4}'),
    ] {
        v.push(folder(label.into(), None, path.clone(), glyph));
    }
    (v, n)
}

fn stamp(p: PathBuf) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Scaling of the main screen.
fn scale() -> f32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let main = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let _ = GetDpiForMonitor(main, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x.clamp(96, 480) as f32 / 96.0
}

/// How high a folder's row is when `rows` of them share what is left. On a small screen they move closer together, so
/// that the closed bar still shows everything.
fn row_height(left: f32, rows: usize, s: f32) -> f32 {
    let (full, fit) = (42.0 * s, left / rows as f32);
    if fit < full {
        fit.floor().max(25.0 * s)
    } else {
        full
    }
}

/// Has the mouse been pushed against the left edge of the main screen? With another screen on the left the pointer
/// does not stop there, so the first few pixels count.
fn at_edge(p: POINT, sh: i32, screen_on_left: bool) -> bool {
    (0..if screen_on_left { 4 } else { 1 }).contains(&p.x) && (0..sh).contains(&p.y)
}

/// Best matches first: apps, then folders, then files; names that start with the words before others.
fn search(index: &[Found], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let Some(first) = words.first() else { return vec![] };
    let mut hits: Vec<(u32, usize, usize)> = index
        .iter()
        .enumerate()
        .filter(|(_, e)| words.iter().all(|w| e.key.contains(w)))
        .map(|(i, e)| {
            let kind = if e.is_app { 0 } else { 2 - e.is_dir as u32 };
            let place =
                if e.key.starts_with(first) { 0 } else { 20 + 30 * !e.key.contains(&format!(" {first}")) as u32 };
            (kind * 100 + place + e.depth as u32 * 3, e.name.len(), i)
        })
        .collect();
    hits.sort();
    hits.into_iter().take(40).map(|h| h.2).collect()
}

impl Bar {
    fn new(g: &Gfx, hwnd: HWND) -> Result<Self> {
        let s = scale();
        let sh = shell::screen().1;
        let set = Settings::load();
        let scenes = scenes();
        let scene = scene_index(&scenes, &set.scene);
        set_colours(scenes[scene].pal);
        let head = |size: f32, weight, narrow, align| g.font(Face::Head, size * s, weight, narrow, align);
        let font = Fonts {
            date: head(30.0, 700, 3, Align::Center)?,
            num: head(17.0, 700, 3, Align::Center)?,
            label: head(16.5, 600, 3, Align::Left)?,
            tag: head(10.5, 600, 4, Align::Left)?,
            tag_right: head(10.5, 600, 4, Align::Right)?,
            small: g.font(Face::Body, 12.5 * s, 400, 5, Align::Left)?,
            sub: head(11.0, 400, 4, Align::Left)?,
            icon: g.font(Face::Icons, 16.0 * s, 400, 5, Align::Center)?,
            icon_small: g.font(Face::Icons, 10.0 * s, 400, 5, Align::Center)?,
            value: head(20.0, 700, 3, Align::Left)?,
            unit: head(11.0, 600, 4, Align::Left)?,
            value_right: head(14.0, 600, 3, Align::Right)?,
        };
        let now = Instant::now();
        let mut b = Self {
            hwnd,
            surf: Surface::new(g, hwnd, ((300.0 + 20.0 + 48.0) * s) as i32, sh)?,
            font,
            s,
            sh: sh as f32,
            folders: vec![],
            in_workspace: 0,
            workspace: set.workspace,
            pinned: set.pinned,
            show: Spring::new(0.0, 24.0, 0.8, 0.002),
            wide: Spring::new(0.0, 27.0, 0.74, 0.002),
            slab_y: Spring::new(0.0, 34.0, 0.62, 0.15),
            slab_h: Spring::new(0.0, 34.0, 0.85, 0.15),
            slab_on: None,
            slab_a: Ease::new(0.0, 0.05, 0.004),
            scroll: Ease::new(0.0, 0.07, 0.3),
            height: Ease::new(0.0, 0.06, 0.3),
            tick: now,
            content_h: 0.0,
            hover: None,
            hover_button: false,
            rows: vec![],
            panel: rect(0.0, 0.0, 0.0, 0.0),
            typing: false,
            query: String::new(),
            hits: vec![],
            pick: 0,
            index: Arc::default(),
            index_at: now,
            dwell: 0,
            away: 0,
            moving: false,
            tracking: false,
            inbox: Arc::default(),
            loading: false,
            load_again: false,
            loaded_at: now,
            scenes,
            scene,
            scene_hover: None,
            adding: false,
            note: None,
            watch: 0,
            seen: [None; 4],
            new: New::default(),
            desk: Desk::default(),
            desk_seen: [None; 3],
            newer: update::news(),
            ask_at: now + Duration::from_secs(60), // signing in is busy enough
            ask: update::When::Start,
            meter: usage::Meter::new(None),
            measuring: None,
            now: usage::Now::default(),
            usage_open: None,
            usage_hover: None,
            programs: vec![],
            program_rows: 0,
            busy: false,
            moved: None,
            rest: set.icons == Icons::Resting,
            tidy_at: now + Duration::from_secs(120),
            drag: vec![],
            drag_edge: None,
            pal_from: colours(),
            pal: Ease::new(1.0, 0.22, 0.002),
        };
        b.seen = b.stamps();
        if b.pinned {
            b.show.snap(1.0);
        }
        Ok(b)
    }

    fn start(&mut self, g: &Gfx) {
        self.load();
        self.look_at_desktop();
        shell::build_index(self.index.clone(), self.workspace.clone());
        self.register(true);
        if self.show.to == 1.0 {
            self.measure();
        }
        self.render(g);
        unsafe {
            SetTimer(self.hwnd, T_POLL, POLL_MS, None);
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }

    /// Windows tells registered bars when a program goes full screen. No screen space is reserved.
    fn register(&self, on: bool) {
        let mut d = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: WM_APPBAR,
            ..Default::default()
        };
        unsafe {
            SHAppBarMessage(ABM_REMOVE, &mut d);
            if on {
                SHAppBarMessage(ABM_NEW, &mut d);
            }
        }
    }

    // ---- keeping up with the disk

    /// Read the folders again, in the background; `WM_READY` brings the result.
    fn load(&mut self) {
        if self.loading {
            self.load_again = true;
            return;
        }
        self.loading = true;
        self.loaded_at = Instant::now();
        let open: Vec<PathBuf> = self.folders.iter().filter(|f| f.open).map(|f| f.path.clone()).collect();
        let (inbox, workspace, to) = (self.inbox.clone(), self.workspace.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            let v = read_folders(&workspace, &open);
            if let Ok(mut i) = inbox.lock() {
                i.folders = Some(v);
            }
            let _ = unsafe { PostMessageW(HWND(to as _), WM_READY, WPARAM(0), LPARAM(0)) };
        });
    }

    fn ready(&mut self, g: &Gfx) {
        let new = self.inbox.lock().map(|mut i| std::mem::take(&mut *i)).unwrap_or_default();
        if let Some((mut v, n)) = new.folders {
            self.loading = false;
            for f in &mut v {
                // opened or closed while the thread was reading
                if let Some(old) = self.folders.iter().find(|o| o.path == f.path) {
                    f.open = old.open;
                }
            }
            (self.folders, self.in_workspace) = (v, n);
            if !matches!(self.hover, Some(Row::Search | Row::Scenes)) {
                self.set_hover(None);
            }
            if std::mem::take(&mut self.load_again) {
                self.load();
            }
        }
        match new.picture {
            Some(Ok(key)) => {
                self.adding = false;
                self.load_scenes();
                if let Some(i) = self.scenes.iter().position(|s| s.key == key) {
                    self.choose_scene(i);
                }
            }
            Some(Err(e)) => {
                self.adding = false;
                log::note(&format!("a picture could not be added: {e}"));
                self.note = Some(("CAN'T READ THAT PICTURE".into(), Instant::now()));
            }
            None => {}
        }
        if let Some(m) = new.moved {
            (self.busy, self.moved) = (false, Some(m));
            let _ = self.desk.look(&auto::desktops(), &self.new); // what has just been put back is not news
            self.load();
        }
        self.set_moving(true);
        self.render(g);
    }

    /// Move files in the background; `WM_READY` brings the result.
    fn work(&mut self, f: impl FnOnce() -> Moved + Send + 'static) {
        if std::mem::replace(&mut self.busy, true) {
            return;
        }
        self.moved = None;
        let (inbox, to) = (self.inbox.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            let r = shell::com(f);
            if let Ok(mut i) = inbox.lock() {
                i.moved = Some(r);
            }
            let _ = unsafe { PostMessageW(HWND(to as _), WM_READY, WPARAM(0), LPARAM(0)) };
        });
        self.set_moving(true);
    }

    /// A place on the screen, as this window counts.
    fn on_window(&self, mut p: POINT) -> (f32, f32) {
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        (p.x as f32, p.y as f32)
    }

    fn stamps(&self) -> [Option<SystemTime>; 4] {
        let d = &paths().data;
        let news = stamp(update::file());
        [stamp(d.join("settings.ini")), stamp(d.join("pictures")), stamp(self.workspace.clone()), news]
    }

    /// Something changed in the window, or a folder was added. Every three seconds this compares four dates.
    fn look_around(&mut self) {
        if self.measuring.is_none() {
            self.meter.read();
        }
        let now = self.stamps();
        if now[0] != self.seen[0] || now[1] != self.seen[1] {
            let set = Settings::load();
            self.rest = set.bar && set.icons == Icons::Resting;
            if set.workspace != self.workspace {
                self.workspace = set.workspace;
                self.load();
            }
            if set.pinned != self.pinned {
                self.pin(set.pinned);
            }
            self.load_scenes();
        }
        if now[2] != self.seen[2] {
            self.load();
        }
        if now[0] != self.seen[0] || now[3] != self.seen[3] {
            let newer = update::news();
            if newer != self.newer {
                self.newer = newer;
                self.set_moving(true);
            }
        }
        self.look_at_desktop();
        if Instant::now() >= self.ask_at && !shell::shell_fullscreen() {
            self.ask_at = Instant::now() + Duration::from_secs(600);
            let when = std::mem::replace(&mut self.ask, update::When::Due);
            std::thread::spawn(move || update::ask(when)); // starting a program can take a moment
        }
        if Instant::now() >= self.tidy_at {
            self.tidy_at = Instant::now() + Duration::from_secs(60);
            if !self.busy && !shell::shell_fullscreen() && !shell::game_running() {
                std::thread::spawn(auto::tidy_if_due);
            }
        }
        if self.moved.as_ref().is_some_and(|m| m.at.elapsed().as_secs() >= Moved::SECONDS) {
            self.moved = None;
            self.set_moving(true);
        }
        // right after signing in, Explorer may not be there yet
        if self.rest && setup::icons_shown().is_some() {
            self.rest = false;
            std::thread::spawn(setup::rest_is_over);
        }
        self.seen = self.stamps();
    }

    /// Notice what comes to the desktop, and what the process that tidies has moved.
    fn look_at_desktop(&mut self) {
        let desktops = auto::desktops();
        let now = [stamp(desktops[0].into()), stamp(desktops[1].into()), stamp(arrivals::file())];
        if now == self.desk_seen {
            return;
        }
        if now[..2] != self.desk_seen[..2] {
            let come = self.desk.look(&desktops, &self.new);
            if !come.is_empty() && setup::icons_shown() == Some(false) {
                arrivals::arrived(&come); // with the icons shown, everybody sees it on the desktop
            }
            self.load();
        }
        self.desk_seen = now;
        self.new = New::load(&self.workspace);
        self.set_moving(true);
    }

    /// Is there something new in this folder?
    fn has_news(&self, dir: &Path) -> bool {
        self.new.is_in(dir) || dir == paths().desktop && self.new.is_in(&paths().public_desktop)
    }

    /// Somebody has seen what is in there.
    fn looked(&mut self, dir: &Path) {
        self.new.looked(dir);
        if dir == paths().desktop {
            self.new.looked(&paths().public_desktop);
        }
    }

    fn load_scenes(&mut self) {
        let was = self.scenes[self.scene].pal;
        self.scenes = scenes();
        self.scene = scene_index(&self.scenes, &Settings::load().scene);
        self.scene_hover = None;
        if self.scenes[self.scene].pal != was {
            self.recolour();
        }
        self.set_moving(true);
    }

    fn recolour(&mut self) {
        self.pal_from = colours();
        self.pal.snap(0.0);
        self.pal.to = 1.0;
        self.set_moving(true);
    }

    fn choose_scene(&mut self, i: usize) {
        if i >= self.scenes.len() {
            return;
        }
        let key = self.scenes[i].key.clone();
        Settings::update(|s| {
            s.scene = key;
            s.wallpaper = true;
        });
        self.seen = self.stamps();
        // starting it can take a moment, so not on this thread
        std::thread::spawn(|| {
            if setup::is_running(setup::WALL_CLASS) {
                setup::changed(setup::WALL_CLASS);
            } else {
                setup::start(setup::Part::Wall);
            }
        });
        if i != self.scene {
            self.scene = i;
            self.recolour();
        }
    }

    fn add_picture(&mut self, from: PathBuf) {
        self.adding = true;
        let (inbox, to) = (self.inbox.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            shell::com(|| {
                let (w, h) = shell::screen();
                let r = picture::import(&from, w as u32, h as u32).map_err(|e| e.message());
                if let Ok(mut i) = inbox.lock() {
                    i.picture = Some(r);
                }
                let _ = unsafe { PostMessageW(HWND(to as _), WM_READY, WPARAM(0), LPARAM(0)) };
            });
        });
        self.reveal();
    }

    fn remove_picture(&mut self, key: &str) {
        if self.scenes[self.scene].key == key {
            self.choose_scene(0);
        }
        picture::remove(key);
        self.load_scenes();
    }

    // ---- how busy the PC is

    /// The bar comes on the screen: the first numbers now, then the helper sends new ones every second.
    fn measure(&mut self) {
        if self.measuring.is_some() {
            return;
        }
        self.meter.read();
        self.meter.now.no_gpu = self.now.no_gpu;
        self.now = self.meter.now;
        self.measuring = usage::Watch::start(self.hwnd, WM_USAGE, self.meter.clone());
        if let Some(w) = &self.measuring {
            w.list(self.usage_open);
        }
    }

    fn stop_measuring(&mut self) {
        self.measuring = None;
        self.meter = usage::Meter::new(self.now.cpu);
    }

    fn open_usage(&mut self, what: Option<What>) {
        self.usage_open = what;
        self.programs.clear();
        self.program_rows = match what {
            None | Some(What::Battery) => 0,
            Some(What::Gpu) => 1, // often only one program uses it
            _ => usage::TOP,
        };
        if let Some(w) = &self.measuring {
            w.list(what);
        }
    }

    /// The numbers this PC has: many have no battery, some no graphics chip.
    fn numbers(&self) -> Vec<What> {
        let has = |w: &What| match w {
            What::Gpu => !self.now.no_gpu,
            What::Battery => self.now.battery.is_some(),
            _ => true,
        };
        [What::Cpu, What::Gpu, What::Ram, What::Battery].into_iter().filter(has).collect()
    }

    /// Where they stand in the open bar, one slab each, on whole pixels.
    fn number_rects(&self, r: Rect) -> Vec<(What, Rect)> {
        let (s, v) = (self.s, self.numbers());
        let (x0, x1) = (self.panel.left + self.narrow() - 13.0 * s, self.panel.right - 11.0 * s);
        let at = |i: usize| (x0 + (x1 - x0) * i as f32 / v.len() as f32).round();
        let (top, bottom) = ((r.top + 3.0 * s).round(), (r.bottom - 3.0 * s).round());
        v.iter().enumerate().map(|(i, &what)| (what, rect(at(i), top, at(i + 1), bottom))).collect()
    }

    fn new_numbers(&mut self, g: &Gfx) {
        let Some(new) = self.measuring.as_ref().map(|w| w.look()) else { return };
        let note = |n: &usage::Now| n.battery.map(|b| b.note());
        let seen = |n: &usage::Now| {
            let battery = n.battery.map(|b| (b.percent, b.plugged));
            (n.cpu.map(f32::round), n.gpu.map(f32::round), n.no_gpu, n.ram.round(), battery)
        };
        let mut changed = seen(&new.now) != seen(&self.now)
            || match self.usage_open {
                Some(What::Ram) => true,
                Some(What::Battery) => note(&new.now) != note(&self.now),
                _ => false,
            };
        self.now = new.now;
        if let Some((_, list)) = new.list.filter(|l| Some(l.0) == self.usage_open) {
            // it never gets shorter while it is open: the rows below would jump about
            self.program_rows = self.program_rows.max(list.len());
            changed |= list != self.programs;
            self.programs = list;
        }
        if self.usage_open.is_some_and(|w| !self.numbers().contains(&w)) {
            self.open_usage(None);
            changed = true;
        }
        if changed && !self.moving {
            self.render(g); // otherwise the next frame shows it anyway
        }
    }

    // ---- showing and hiding

    fn set_moving(&mut self, on: bool) {
        if on == self.moving {
            return;
        }
        self.moving = on;
        unsafe {
            if on {
                self.tick = Instant::now();
                SetTimer(self.hwnd, T_ANIM, 8, None);
            } else {
                let _ = KillTimer(self.hwnd, T_ANIM);
            }
        }
    }

    fn pin(&mut self, on: bool) {
        self.pinned = on;
        if on {
            self.reveal();
        } else {
            self.hide();
        }
    }

    fn reveal(&mut self) {
        if self.show.to == 1.0 {
            return;
        }
        self.show.to = 1.0;
        if self.index_at.elapsed().as_secs() > 300 {
            self.index_at = Instant::now();
            shell::build_index(self.index.clone(), self.workspace.clone());
        }
        if self.loaded_at.elapsed().as_secs() > 5 {
            self.load(); // so the numbers of files are right
        }
        self.measure();
        self.set_moving(true);
    }

    fn hide(&mut self) {
        for dir in self.folders.iter().filter(|f| f.open).map(|f| f.path.clone()).collect::<Vec<_>>() {
            self.looked(&dir);
        }
        if !self.pinned {
            self.show.to = 0.0;
            self.stop_measuring();
        }
        self.wide.to = 0.0;
        self.slab_a.to = 0.0;
        self.typing = false;
        self.query.clear();
        self.hits.clear();
        self.set_moving(true);
    }

    fn poll(&mut self) {
        self.watch += POLL_MS;
        if self.watch >= 3000 {
            self.watch = 0;
            self.look_around();
        }
        let p = shell::cursor();
        let hidden = self.show.to == 0.0;
        // somebody may be dragging something here
        let near = (0..(90.0 * self.s) as i32).contains(&p.x) && (0..self.sh as i32).contains(&p.y);
        let wait = hidden && near && shell::mouse_down() && !shell::shell_fullscreen() && !shell::game_running();
        drop::edge(wait.then_some((2, self.sh as i32)));
        if hidden {
            let left = || unsafe { !MonitorFromPoint(POINT { x: -1, y: p.y }, MONITOR_DEFAULTTONULL).is_invalid() };
            if let Some(since) = self.drag_edge {
                // on the way to another screen it has to be on purpose
                let ms = if left() { 400 } else { 120 };
                if since.elapsed().as_millis() >= ms {
                    self.drag_edge = None;
                    self.wide.to = 1.0;
                    self.reveal();
                }
                return;
            }
            let edge = (0..4).contains(&p.x) && at_edge(p, self.sh as i32, left());
            if edge && !shell::mouse_down() && !shell::game_running() {
                self.dwell += POLL_MS;
                // over a full-screen window, or between two screens, it has to be on purpose
                if self.dwell >= if shell::shell_fullscreen() || p.x > 0 { 240 } else { 80 } {
                    self.dwell = 0;
                    self.reveal();
                }
            } else {
                self.dwell = 0;
            }
            return;
        }
        let (x, y, pad) = (p.x as f32, p.y as f32, 30.0 * self.s);
        let level = y >= self.panel.top - pad && y <= self.panel.bottom + pad;
        let near = x >= 0.0 && (x <= 1.0 || x <= self.panel.right + pad && level);
        if !self.drag.is_empty() && level {
            // there is no wheel while dragging
            let room = 34.0 * self.s;
            let by = if y < self.panel.top + room { -1.0 } else { (y > self.panel.bottom - room) as i32 as f32 };
            if by != 0.0 {
                self.scroll.to += by * 12.0 * self.s;
                self.set_moving(true);
            }
        }
        if near || self.typing {
            self.away = 0;
            return;
        }
        self.away += POLL_MS;
        if self.away >= 360 {
            self.away = 0;
            if !self.pinned || self.wide.to != 0.0 {
                self.hide();
            }
        }
    }

    fn animate(&mut self, g: &Gfx) {
        let dt = self.tick.elapsed().as_secs_f32().clamp(0.001, 0.05);
        self.tick = Instant::now();
        let mut busy = false;
        for x in [&mut self.show, &mut self.wide, &mut self.slab_y, &mut self.slab_h] {
            busy |= x.step(dt);
        }
        for x in [&mut self.scroll, &mut self.height, &mut self.slab_a] {
            busy |= x.step(dt);
        }
        if self.pal.v < 1.0 {
            busy |= self.pal.step(dt);
            set_colours(mix(&self.pal_from, &self.scenes[self.scene].pal, self.pal.v));
        }
        if let Some(w) = &self.measuring {
            w.slow(self.wide.to == 0.0);
        }
        // an open list closes when nobody sees it close
        let unseen = if self.pinned { self.wide.v < 0.35 } else { self.show.to == 0.0 && self.show.v < 0.004 };
        if self.usage_open.is_some() && self.wide.to == 0.0 && unseen {
            self.open_usage(None);
            if !self.pinned {
                self.height.snap(0.0); // the right height at once next time
            }
        }
        // stop first: drawing may find out that something has to move after all
        if !busy {
            self.set_moving(false);
        }
        self.render(g);
    }

    fn search(&mut self) {
        self.pick = 0;
        let Ok(index) = self.index.lock() else { return };
        let copy = |e: &Found| Hit {
            name: e.name.clone(),
            place: e.place.clone(),
            path: e.path.clone(),
            glyph: if e.is_app { '\u{E8A7}' } else { glyph_of(&e.name, e.is_dir) },
        };
        self.hits = search(&index, &self.query).into_iter().filter_map(|i| index.get(i)).map(copy).collect();
    }

    // ---- drawing

    fn narrow(&self) -> f32 {
        60.0 * self.s
    }

    /// The rows above the folders, with their heights.
    fn top_rows(&self, expanded: bool) -> Vec<(Row, f32)> {
        let mut v = vec![(Row::Head, 62.0)];
        if self.newer.is_some() {
            v.push((Row::Update, 42.0));
        }
        v.push((Row::Usage, 56.0));
        if expanded {
            if matches!(self.usage_open, Some(What::Ram | What::Battery)) {
                v.push((Row::UsageNote, 26.0));
            }
            v.extend((0..self.program_rows).map(|k| (Row::Program(k), 28.0)));
        }
        v.push((Row::Search, 46.0));
        v.into_iter().map(|(row, h)| (row, h * self.s)).collect()
    }

    /// The wallpaper tiles, four to a line; the last one is "+".
    fn tiles(&self, r: Rect) -> Vec<Rect> {
        let s = self.s;
        let x0 = self.panel.left + self.narrow() - 4.0 * s;
        let (w, h, gap) = (52.0 * s, 33.0 * s, 6.0 * s);
        let at = |i: usize| {
            let (x, y) = (x0 + (i % 4) as f32 * (w + gap), r.top + 9.0 * s + (i / 4) as f32 * (h + gap));
            rect(x, y, x + w, y + h)
        };
        (0..=self.scenes.len()).map(at).collect()
    }

    fn tile_at(&self, r: Rect, x: f32, y: f32) -> Option<usize> {
        let d = 3.0 * self.s;
        self.tiles(r).iter().position(|t| inside(&rect(t.left - d, t.top - d, t.right + d, t.bottom + d), x, y))
    }

    fn render(&mut self, g: &Gfx) {
        let s = self.s;
        let (narrow, w) = (self.narrow(), self.wide.v);
        let width = (narrow + (300.0 * s - narrow) * w).max(narrow * 0.9);
        let expanded = w > 0.35;
        let searching = expanded && !self.query.is_empty();

        let div = 28.0 * s;
        let has_div = !searching && (1..self.folders.len()).contains(&self.in_workspace);
        let dividers = if searching { 0.0 } else { div } + if has_div { div } else { 0.0 };
        let pad = 4.0 * s;
        let extra = pad + 12.0 * s + dividers;
        let work = shell::work_area();
        let (highest, bottom) = (work.top as f32 + 10.0 * s, work.bottom as f32 - 14.0 * s);
        // the closed bar: these rows, and all others together
        let rows = self.folders.len() + 2;
        let others = self.top_rows(false).iter().map(|r| r.1).sum::<f32>() + 66.0 * s + extra;
        let folders_h = row_height(bottom - highest - others, rows, s);

        let mut list = self.top_rows(expanded);
        if searching {
            list.extend((0..self.hits.len()).map(|k| (Row::Hit(k), 46.0 * s)));
        } else {
            for (i, f) in self.folders.iter().enumerate() {
                list.push((Row::Folder(i), folders_h));
                if expanded && f.open {
                    list.extend((0..f.inside.len()).map(|k| (Row::Item(i, k), 30.0 * s)));
                }
            }
            list.push((Row::Place(Place::Pc), folders_h));
            list.push((Row::Tidy, folders_h));
            let lines = if expanded { self.scenes.len() / 4 } else { 0 };
            list.push((Row::Scenes, (66.0 + 39.0 * lines as f32) * s));
        }
        self.content_h = list.iter().map(|r| r.1).sum::<f32>() + extra;
        let closed_h = others + rows as f32 * folders_h;
        let top = ((bottom + work.top as f32 - closed_h) / 2.0).max(highest);
        let h = self.content_h.min(bottom - top).max(80.0 * s);
        if self.height.v == 0.0 {
            self.height.snap(h);
        }
        if (self.height.to - h).abs() > 0.5 {
            self.height.to = h;
            self.set_moving(true);
        }
        let h = self.height.v;
        let max_scroll = (self.content_h - h).max(0.0);
        self.scroll.to = self.scroll.to.clamp(0.0, max_scroll);
        self.scroll.v = self.scroll.v.clamp(0.0, max_scroll);

        let shown = self.show.v;
        let x = (10.0 - (1.0 - shown) * 30.0) * s;
        let p = rect(x, top, x + width, top + h);
        self.panel = p;
        self.surf.alpha = (shown.clamp(0.0, 1.0) * 255.0) as u8;
        let (cut, edge) = (14.0 * s, 6.0 * s);
        let used = rect(p.left, p.top, p.right + edge, p.bottom + edge);
        self.surf.begin_layered(if shown > 0.004 { used } else { Rect::default() });
        if shown > 0.004 {
            // the second slab shows only at the right and at the bottom, so the rest of it is not painted
            let (x1, y1) = ((p.right - cut).floor() - 2.0, (p.bottom - cut).floor() - 2.0);
            for part in [
                rect(x1, p.top, p.right + 2.0 * edge, p.bottom + 2.0 * edge),
                rect(p.left, y1, x1, p.bottom + 2.0 * edge),
            ] {
                self.surf.clip(part);
                self.surf.fill_poly(&shift(chamfered(p, cut, 0.0), edge), ember(1.0));
                self.surf.unclip();
            }
            self.surf.fill_poly(&chamfered(p, cut, 0.0), ink(1.0));
            halftone(&self.surf, p, s);
            self.surf.stroke_poly(&chamfered(p, cut, 4.0 * s), paper(0.9), 1.3 * s);
            self.surf.clip(offset(rect(p.left + 5.0 * s, p.top + 5.0 * s, p.right - 5.0 * s, p.bottom - 5.0 * s), 0.0));
            let a = ((w - 0.35) / 0.65).clamp(0.0, 1.0); // of everything the narrow bar does not have
            if self.slab_a.v > 0.01 {
                // the light slab under the row the mouse is on; an open row keeps it as an offset
                let on_open = matches!(self.hover, Some(Row::Folder(i)) if self.folders.get(i).is_some_and(|f| f.open));
                let d = if on_open && a > 0.0 { 4.0 * s } else { 0.0 };
                let (y0, y1) = (self.slab_y.v + 3.0 * s, self.slab_y.v + self.slab_h.v - 3.0 * s);
                let (x0, x1) = match self.slab_on {
                    Some(place) => self.half(place),
                    None => (p.left + 9.0 * s, p.right - 11.0 * s),
                };
                let r = offset(rect(x0, y0, x1, y1), d);
                self.surf.fill_poly(&slab(r, 7.0 * s), paper(self.slab_a.v));
            }
            self.rows.clear();
            let mut y = p.top + pad - self.scroll.v;
            for (row, row_h) in list {
                if has_div && row == Row::Folder(self.in_workspace) {
                    self.divider(g, y, div, a, "SYSTEM");
                    y += div;
                }
                if row == Row::Scenes {
                    self.divider(g, y, div, a, "WALLPAPER");
                    y += div;
                }
                let r = rect(p.left + 6.0 * s, y, p.right - 6.0 * s, y + row_h);
                if r.bottom >= p.top && r.top <= p.bottom {
                    if let Row::Place(_) = row {
                        for place in [Place::Pc, Place::Bin] {
                            let (x0, x1) = self.half(place);
                            if x1 > x0 {
                                let r = rect(x0, r.top, x1, r.bottom);
                                self.draw_row(g, &Row::Place(place), r, a);
                                self.rows.push((r, Row::Place(place)));
                            }
                        }
                    } else {
                        self.draw_row(g, &row, r, a);
                        self.rows.push((r, row));
                    }
                }
                y += row_h;
            }
            if max_scroll > 1.0 && a > 0.0 {
                let track = h - 2.0 * cut;
                let size = (track * h / self.content_h).max(24.0 * s);
                let y = p.top + cut + (track - size) * (self.scroll.v / max_scroll);
                self.surf.fill(rect(p.right - 9.0 * s, y, p.right - 7.0 * s, y + size), paper(0.35 * a));
            }
            self.surf.unclip();
        } else {
            self.surf.forget_lines();
        }
        self.surf.end_layered(work.left, 0);
    }

    fn divider(&self, g: &Gfx, y: f32, h: f32, a: f32, label: &str) {
        let (s, p) = (self.s, self.panel);
        let cy = (y + h / 2.0).round() + 0.5;
        let ix = p.left + self.narrow() / 2.0;
        self.surf.fill_poly(&slab(rect(ix - 7.0 * s, cy - 1.5 * s, ix + 7.0 * s, cy + 1.5 * s), 2.0 * s), accent(0.9));
        if a > 0.0 {
            let x = p.left + self.narrow() - 4.0 * s;
            let r = rect(x, y, x + 120.0 * s, y + h);
            let w = self.surf.text(g, label, &self.font.tag, r, paper(0.4 * a), 2.0 * s);
            self.surf.line(x + w + 8.0 * s, cy, p.right - 16.0 * s, cy, paper(0.12 * a), 1.0);
        }
    }

    /// Where in their row This PC and the Recycle Bin begin and end. On the narrow bar there is only the first.
    fn half(&self, place: Place) -> (f32, f32) {
        let (s, p) = (self.s, self.panel);
        let (left, right) = (p.left + 9.0 * s, p.right - 11.0 * s);
        let middle = (p.left + 132.0 * s).min(right);
        match place {
            Place::Pc => (left, middle),
            Place::Bin => (middle, right),
        }
    }

    fn draw_row(&mut self, g: &Gfx, row: &Row, r: Rect, a: f32) {
        let (s, p) = (self.s, self.panel);
        let ix = p.left + self.narrow() / 2.0; // the middle of the narrow column
        let cy = (r.top + r.bottom) / 2.0;
        let icon = rect(ix - 14.0 * s, cy - 12.0 * s, ix + 14.0 * s, cy + 12.0 * s);
        let hovered = self.hover.as_ref() == Some(row) && self.slab_a.to > 0.0;
        let lx = p.left + self.narrow() - 4.0 * s;
        let rx = r.right - 8.0 * s;
        let bar = slab(rect(p.left + 9.0 * s, r.top + 3.0 * s, p.right - 11.0 * s, r.bottom - 3.0 * s), 7.0 * s);
        let f = &self.font;
        match row {
            Row::Head => {
                const MONTHS: [&str; 12] =
                    ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
                const DAYS: [&str; 7] = ["SUNDAY", "MONDAY", "TUESDAY", "WEDNESDAY", "THURSDAY", "FRIDAY", "SATURDAY"];
                let t = unsafe { GetLocalTime() };
                let day = rect(ix - 24.0 * s, r.top + 6.0 * s, ix + 24.0 * s, r.bottom - 4.0 * s);
                self.surf.text(g, &format!("{:02}", t.wDay), &f.date, day, paper(0.96), 0.0);
                if a > 0.0 {
                    let month = MONTHS[(t.wMonth as usize).clamp(1, 12) - 1];
                    let line = |y: f32| rect(lx, cy + y * s, rx - 4.0 * s, cy + (y + 14.0) * s);
                    self.surf.text(g, month, &f.tag, line(-13.0), accent(a), 2.0 * s);
                    self.surf.text(g, DAYS[t.wDayOfWeek as usize % 7], &f.tag, line(1.0), paper(0.55 * a), 2.0 * s);
                    self.surf.text(g, "DESKSLAB", &f.tag_right, line(-13.0), paper(0.35 * a), 2.0 * s);
                }
                let y = (r.bottom - s).round() + 0.5;
                self.surf.line(p.left + 14.0 * s, y, p.right - 16.0 * s, y, paper(0.12), 1.0);
            }
            Row::Update => {
                let c = if hovered { ink(1.0) } else { accent(1.0) };
                self.surf.text(g, "\u{E777}", &f.icon, icon, c, 0.0);
                if a > 0.0 {
                    let name = rect(lx, r.top, rx - 48.0 * s, r.bottom);
                    self.surf.text(g, "UPDATE NOW", &f.label, name, fade(c, a), 0.6 * s);
                    let version = self.newer.map(|v| v.to_string()).unwrap_or_default();
                    let c = if hovered { ink(0.62 * a) } else { paper(0.5 * a) };
                    self.surf.text(g, &version, &f.tag_right, rect(rx - 90.0 * s, r.top, rx - 4.0 * s, r.bottom), c, s);
                }
            }
            Row::Usage => self.draw_usage(g, r, a, ix),
            Row::UsageNote => {
                self.surf.fill(self.stem(ix, r), accent(a));
                let gb = |bytes: u64| bytes as f64 / 1_073_741_824.0;
                let text = match (self.usage_open, self.now.battery) {
                    (Some(What::Battery), Some(b)) => b.note(),
                    _ => format!("{:.1} OF {:.1} GB IN USE", gb(self.now.used), gb(self.now.total)),
                };
                let at = rect(lx + 2.0 * s, r.top + 2.0 * s, rx, r.bottom);
                self.surf.text(g, &text, &f.tag, at, paper(0.55 * a), 1.5 * s);
            }
            Row::Program(k) => {
                let stem = self.stem(ix, r);
                self.surf.fill(stem, accent(a));
                let Some(app) = self.programs.get(*k) else { return };
                let y = cy.round();
                self.surf.fill(rect(stem.right, y, (ix + 10.0 * s).round(), y + 1.0), paper(0.25 * a));
                let value = match self.usage_open {
                    Some(What::Ram) if app.value >= 1_073_741_824.0 => format!("{:.1} GB", app.value / 1_073_741_824.0),
                    Some(What::Ram) => format!("{:.0} MB", app.value / 1_048_576.0),
                    _ => format!("{:.1} %", app.value),
                };
                let (name, at) = (rect(lx + 2.0 * s, r.top, rx - 62.0 * s, r.bottom), rx - 3.0 * s);
                self.surf.text(g, &app.name, &f.small, name, paper(0.8 * a), 0.0);
                let c = paper(0.95 * a);
                self.surf.text(g, &value, &f.value_right, rect(at - 57.0 * s, r.top, at, r.bottom), c, 0.0);
            }
            Row::Search => {
                let field = rect(p.left + 10.0 * s, cy - 16.0 * s, p.right - 14.0 * s, cy + 16.0 * s);
                if a > 0.0 {
                    self.surf.fill_poly(&slab(field, 7.0 * s), if self.typing { paper(a) } else { ink2(a) });
                    let tr = rect(lx, field.top, field.right - 12.0 * s, field.bottom);
                    if !self.query.is_empty() {
                        self.surf.text(g, &self.query, &f.small, tr, ink(a), 0.0);
                    } else if !self.typing {
                        self.surf.text(g, "SEARCH", &f.tag, tr, paper(0.45 * a), 2.5 * s);
                    }
                    if self.typing {
                        let x = (lx + g.width(&self.query, &f.small, 0.0) + 1.5 * s).min(tr.right);
                        self.surf.fill(rect(x, cy - 8.0 * s, x + 2.0 * s, cy + 8.0 * s), ember(a));
                    }
                }
                let c = if self.typing && a > 0.5 { ink(1.0) } else { paper(0.8) };
                self.surf.text(g, "\u{E721}", &f.icon, icon, c, 0.0);
            }
            Row::Folder(i) => {
                let t = &self.folders[*i];
                let open = t.open && a > 0.0;
                if open {
                    self.surf.fill_poly(&bar, accent(a));
                }
                let lit = hovered && !open;
                let (fg, dim) = if lit || open { (ink(1.0), ink(0.62)) } else { (paper(0.86), paper(0.5)) };
                let (mark, font, c) = match &t.num {
                    Some(n) if lit => (n.clone(), &f.num, ember(1.0)),
                    Some(n) => (n.clone(), &f.num, if open { ink(1.0) } else { dim }),
                    None => (t.glyph.to_string(), &f.icon, if lit { ink(1.0) } else { dim }),
                };
                self.surf.text(g, &mark, font, icon, c, 0.0);
                if !open && self.has_news(&t.path) {
                    // beside the name, or at the corner of the number while the bar is narrow
                    self.surf.dot(lx - 9.0 * s, cy, 3.0 * s, fade(accent(1.0), a));
                    self.surf.dot(ix + 14.0 * s, cy - 9.0 * s, 3.0 * s, fade(accent(1.0), 1.0 - a));
                }
                if a > 0.0 {
                    let name = rect(lx, r.top, rx - 64.0 * s, r.bottom);
                    self.surf.text(g, &t.label.to_uppercase(), &f.label, name, fade(fg, a), 0.6 * s);
                    if hovered {
                        let b = rect(rx - 46.0 * s, cy - 11.0 * s, rx - 22.0 * s, cy + 11.0 * s);
                        if self.hover_button {
                            self.surf.fill(b, ink(a));
                        }
                        let c = if self.hover_button { paper(1.0) } else { dim };
                        self.surf.text(g, "\u{E8A7}", &f.icon_small, b, fade(c, a), 0.0);
                    } else if t.count > 0 {
                        let n = if t.count > 999 { "999+".into() } else { t.count.to_string() };
                        let at = rect(rx - 70.0 * s, r.top, rx - 22.0 * s, r.bottom);
                        self.surf.text(g, &n, &f.tag_right, at, fade(dim, a * 0.8), s);
                    }
                    let arrow = if t.open { "\u{E70D}" } else { "\u{E76C}" };
                    self.surf.text(
                        g,
                        arrow,
                        &f.icon_small,
                        rect(rx - 16.0 * s, r.top, rx, r.bottom),
                        fade(dim, a),
                        0.0,
                    );
                }
            }
            Row::Item(i, k) => {
                let (name, path, is_dir) = &self.folders[*i].inside[*k];
                let new = self.new.is(path);
                if new {
                    self.surf.dot(lx - 7.0 * s, cy, 3.0 * s, accent(a));
                }
                self.surf.fill(rect(ix - s, r.top, ix + s, r.bottom), accent(0.9 * a));
                self.surf.line(ix + s, cy, ix + 10.0 * s, cy, paper(0.25 * a), 1.0);
                let x = lx + 2.0 * s;
                let (c1, c2) =
                    if hovered { (ink(a), ink(a)) } else { (paper(0.45 * a), paper(if new { a } else { 0.72 * a })) };
                let at = rect(x - 2.0 * s, r.top, x + 14.0 * s, r.bottom);
                self.surf.text(g, &glyph_of(name, *is_dir).to_string(), &f.icon_small, at, c1, 0.0);
                self.surf.text(g, name, &f.small, rect(x + 22.0 * s, r.top, rx, r.bottom), c2, 0.0);
            }
            Row::Hit(k) => {
                let Some(e) = self.hits.get(*k) else { return };
                let chosen = *k == self.pick && self.typing;
                if chosen {
                    self.surf.fill_poly(&bar, accent(a));
                }
                let lit = hovered || chosen;
                self.surf.text(g, &e.glyph.to_string(), &f.icon, icon, if lit { ink(1.0) } else { paper(0.55) }, 0.0);
                let c = |x: f32| if lit { ink((x + 0.2).min(1.0) * a) } else { paper(x * a) };
                self.surf.text(g, &e.name, &f.small, rect(lx, r.top + 5.0 * s, rx, cy + 2.0 * s), c(0.92), 0.0);
                self.surf.text(g, &e.place, &f.sub, rect(lx, cy, rx, r.bottom - 5.0 * s), c(0.4), 0.0);
            }
            Row::Place(place) => {
                let (glyph, name, _) = place.about();
                let (c, dim) = if hovered { (ink(1.0), ink(1.0)) } else { (paper(0.86), paper(0.5)) };
                if *place == Place::Pc {
                    self.surf.text(g, glyph, &f.icon, icon, dim, 0.0);
                    self.surf.text(g, name, &f.label, rect(lx, r.top, r.right, r.bottom), fade(c, a), 0.6 * s);
                } else {
                    let icon = rect(r.left + 11.0 * s, icon.top, r.left + 39.0 * s, icon.bottom);
                    self.surf.text(g, glyph, &f.icon, icon, fade(dim, a), 0.0);
                    let name_at = rect(r.left + 47.0 * s, r.top, r.right, r.bottom);
                    self.surf.text(g, name, &f.label, name_at, fade(c, a), 0.6 * s);
                }
            }
            Row::Tidy => {
                let (c, dim) = if hovered { (ink(1.0), ink(0.62)) } else { (paper(0.86), paper(0.5)) };
                let mark = if self.busy { accent(1.0) } else { dim };
                self.surf.text(g, "\u{EA99}", &f.icon, icon, mark, 0.0);
                if a <= 0.0 {
                    return;
                }
                let undo = self.moved.as_ref().is_some_and(|m| m.record.is_some());
                let line =
                    |y0: f32, y1: f32| rect(lx, cy + y0 * s, rx - if undo { 52.0 * s } else { 0.0 }, cy + y1 * s);
                match &self.moved {
                    Some(m) if !self.busy => {
                        self.surf.text(g, &m.text, &f.label, line(-18.0, 4.0), fade(c, a), 0.6 * s);
                        self.surf.text(g, &m.more, &f.sub, line(2.0, 17.0), fade(dim, a), 0.4 * s);
                    }
                    _ => {
                        let text = if self.busy { "MOVING..." } else { "TIDY THE DESKTOP" };
                        self.surf.text(g, text, &f.label, line(-21.0, 21.0), fade(c, a), 0.6 * s);
                    }
                }
                if undo {
                    let b = rect(rx - 50.0 * s, cy - 11.0 * s, rx, cy + 11.0 * s);
                    if hovered && self.hover_button {
                        self.surf.fill(b, ink(a));
                    }
                    let c = if hovered && self.hover_button {
                        paper(a)
                    } else {
                        fade(if hovered { ink(1.0) } else { accent(1.0) }, a)
                    };
                    self.surf.text(
                        g,
                        "UNDO",
                        &f.tag_right,
                        rect(b.left, b.top, b.right - 8.0 * s, b.bottom),
                        c,
                        1.4 * s,
                    );
                }
            }
            Row::Scenes => self.draw_scenes(g, r, a, ix, rx),
        }
    }

    /// The coloured line that ties an open list to its number, on whole pixels.
    fn stem(&self, ix: f32, r: Rect) -> Rect {
        let x = (ix - self.s).round();
        rect(x, r.top.round(), x + (2.0 * self.s).round(), r.bottom.round())
    }

    /// Bars and slabs stand on whole pixels, so that their edges stay hard.
    fn draw_usage(&self, g: &Gfx, r: Rect, a: f32, ix: f32) {
        let (s, now) = (self.s, self.now);
        let cy = (r.top + r.bottom) / 2.0;
        let value = |w: What| match w {
            What::Cpu => now.cpu,
            What::Gpu => now.gpu,
            What::Ram => Some(now.ram),
            What::Battery => now.battery.map(|b| b.percent as f32),
        };
        let plugged = now.battery.is_some_and(|b| b.plugged);
        let tight = |w: What| match w {
            What::Battery => !plugged && value(w).is_some_and(|v| v <= 20.0),
            _ => value(w).is_some_and(|v| v >= 90.0),
        };
        let cells = self.number_rects(r);
        if a < 1.0 {
            // the narrow bar: the same numbers as short lines, one under the other
            let (w, h, step) = ((26.0 * s).round(), (3.0 * s).round(), (9.0 * s).round());
            let x = (ix - w / 2.0).round();
            let mut y = (cy - ((cells.len() - 1) as f32 * step + h) / 2.0).round();
            for &(what, _) in &cells {
                let part = (w * value(what).unwrap_or(0.0) / 100.0).round();
                self.surf.fill(rect(x, y, x + w, y + h), paper(0.16 * (1.0 - a)));
                let c = if tight(what) { paper(1.0 - a) } else { accent(1.0 - a) };
                self.surf.fill(rect(x, y, x + part, y + h), c);
                y += step;
            }
        }
        if a <= 0.0 {
            return;
        }
        let f = &self.font;
        let icon = rect(ix - 14.0 * s, cy - 12.0 * s, ix + 14.0 * s, cy + 12.0 * s);
        self.surf.text(g, "\u{E9D9}", &f.icon, icon, paper(0.7 * a), 0.0);
        for (what, c) in cells {
            let open = self.usage_open == Some(what);
            let lit = open || self.usage_hover == Some(what) && self.hover == Some(Row::Usage);
            if lit {
                self.surf.fill_poly(&slab(c, 5.0 * s), if open { accent(a) } else { paper(a) });
            }
            let dim = if lit { ink(0.62 * a) } else { paper(0.5 * a) };
            let strong = if lit { ink(a) } else { accent(a) };
            let (x, end) = ((c.left + 10.0 * s).round(), (c.right - 10.0 * s).round());
            let label = match what {
                What::Cpu => "CPU",
                What::Gpu => "GPU",
                What::Ram => "RAM",
                What::Battery => "BAT",
            };
            let line = rect(x, c.top + 5.0 * s, x + 48.0 * s, c.top + 17.0 * s);
            let tag = self.surf.text(g, label, &f.tag, line, dim, 1.5 * s);
            if what == What::Battery && plugged {
                let (x, y) = ((x + tag + 2.0 * s).round(), (c.top + 6.0 * s).round());
                let bolt = [(4.6, 0.0), (0.0, 5.6), (2.9, 5.6), (1.6, 10.0), (6.6, 4.0), (3.6, 4.0)];
                self.surf.fill_poly(&bolt.map(|(a, b)| (x + a * s, y + b * s)), strong);
            }
            let text = value(what).map_or("\u{2013}".into(), |v| format!("{v:.0}"));
            let line = rect(x, c.top + 17.0 * s, x + 48.0 * s, c.top + 38.0 * s);
            let colour = if lit || tight(what) { strong } else { paper(0.95 * a) };
            let wide = self.surf.text(g, &text, &f.value, line, colour, 0.0);
            if value(what).is_some() {
                let x = x + wide + 1.5 * s;
                self.surf.text(g, "%", &f.unit, rect(x, line.top + 5.0 * s, x + 20.0 * s, line.bottom), dim, 0.0);
            }
            let (y, h) = ((c.bottom - 8.0 * s).round(), (2.0 * s).round().max(2.0));
            let part = ((end - x) * value(what).unwrap_or(0.0) / 100.0).round();
            self.surf.fill(rect(x, y, end, y + h), if lit { ink(0.22 * a) } else { paper(0.16 * a) });
            self.surf.fill(rect(x, y, x + part, y + h), strong);
        }
    }

    fn draw_scenes(&mut self, g: &Gfx, r: Rect, a: f32, ix: f32, rx: f32) {
        let s = self.s;
        let over = self.scene_hover.filter(|_| self.hover == Some(Row::Scenes));
        let tiles = self.tiles(r);
        let cy = (tiles[0].top + tiles[0].bottom) / 2.0;
        // the narrow bar shows the present wallpaper, small and framed
        let mini = rect(ix - 15.0 * s, cy - 9.5 * s, ix + 15.0 * s, cy + 9.5 * s);
        self.surf.fill(offset(mini, 3.0 * s), accent(0.9));
        let key = self.scenes[self.scene].key.clone();
        self.surf.picture(&key, mini, 1.0, || thumb(&key));
        self.surf.stroke_poly(&slab(mini, 0.0), paper(0.85), s);
        if a <= 0.0 {
            return;
        }
        for (i, t) in tiles.iter().enumerate() {
            let hot = over == Some(i);
            if i == self.scenes.len() {
                let c = if self.adding { accent(a) } else { paper(if hot { 0.95 } else { 0.45 } * a) };
                self.surf.fill(*t, ink2(if hot { a } else { 0.55 * a }));
                let edge = if hot || self.adding { c } else { paper(0.18 * a) };
                self.surf.stroke_poly(&slab(*t, 0.0), edge, if hot { 1.3 * s } else { s });
                let (x, y, d) = ((t.left + t.right) / 2.0, (t.top + t.bottom) / 2.0, 6.0 * s);
                self.surf.line(x - d, y, x + d, y, c, 1.6 * s);
                self.surf.line(x, y - d, x, y + d, c, 1.6 * s);
                continue;
            }
            let active = i == self.scene;
            if active {
                self.surf.fill(offset(*t, 4.0 * s), accent(a));
            }
            let key = self.scenes[i].key.clone();
            if !self.surf.picture(&key, *t, a * if active || hot { 1.0 } else { 0.5 }, || thumb(&key)) {
                self.surf.fill(*t, ink2(a));
            }
            let edge = paper(
                a * if active {
                    0.95
                } else if hot {
                    0.8
                } else {
                    0.18
                },
            );
            self.surf.stroke_poly(&slab(*t, 0.0), edge, if active || hot { 1.3 * s } else { s });
        }
        let last = tiles[tiles.len() - 1];
        let line = rect(tiles[0].left, last.bottom + 7.0 * s, rx - 2.0 * s, r.bottom - 2.0 * s);
        self.note = self.note.take().filter(|n| n.1.elapsed().as_secs() < 8);
        let (text, c) = match over {
            Some(i) if i == self.scenes.len() => ("ADD YOUR OWN PICTURE", paper(0.8 * a)),
            Some(i) => (self.scenes[i].label.as_str(), if i == self.scene { accent(a) } else { paper(0.8 * a) }),
            None if self.adding => ("ADDING YOUR PICTURE", accent(a)),
            None => match &self.note {
                Some((n, _)) => (n.as_str(), accent(a)),
                None => (self.scenes[self.scene].label.as_str(), accent(a)),
            },
        };
        self.surf.text(g, text, &self.font.tag, line, c, 2.0 * s);
    }

    // ---- mouse and keyboard

    fn row_at(&self, x: f32, y: f32) -> Option<(Rect, Row)> {
        if !inside(&self.panel, x, y) {
            return None;
        }
        self.rows.iter().find(|(r, _)| inside(r, x, y)).cloned()
    }

    /// Is `x` on the small "open this folder" button?
    fn on_button(&self, x: f32) -> bool {
        let right = self.panel.right - 14.0 * self.s;
        self.wide.v > 0.5 && x > right - 46.0 * self.s && x < right - 22.0 * self.s
    }

    /// Is `x` on "undo", after files have been moved?
    fn on_undo(&self, x: f32) -> bool {
        let right = self.panel.right - 14.0 * self.s;
        self.wide.v > 0.5 && x > right - 52.0 * self.s && self.moved.as_ref().is_some_and(|m| m.record.is_some())
    }

    /// The folder something would go into if it was dropped here, unless none of it can.
    fn drop_place(&self, x: f32, y: f32) -> Option<PathBuf> {
        let dir = match self.row_at(x, y)?.1 {
            Row::Folder(i) => self.folders.get(i)?.path.clone(),
            Row::Item(i, k) => {
                let f = self.folders.get(i)?;
                f.inside.get(k).filter(|x| x.2).map_or(&f.path, |x| &x.1).clone()
            }
            _ => return None,
        };
        let fits = !self.busy && self.drag.iter().any(|t| tidy::misfit(t, &dir).is_none());
        fits.then_some(dir)
    }

    fn hit_path(&self, k: usize) -> Option<PathBuf> {
        self.hits.get(k).map(|h| h.path.clone())
    }

    fn go(&mut self, p: Option<PathBuf>, f: fn(PathBuf) -> Act) -> Act {
        self.hide();
        p.map(f).unwrap_or_default()
    }

    /// In Explorer.
    fn open_folder(&mut self, i: usize) -> Act {
        let p = self.folders.get(i).map(|f| f.path.clone());
        p.iter().for_each(|dir| self.looked(dir));
        self.go(p, Act::Open)
    }

    fn click(&mut self, g: &Gfx, row: &Row, x: f32) -> Act {
        match row {
            Row::Head | Row::UsageNote | Row::Program(_) => {}
            Row::Usage => {
                self.wide.to = 1.0;
                if let Some(w) = self.usage_hover {
                    self.open_usage((self.usage_open != Some(w)).then_some(w)); // a second click closes it
                }
            }
            Row::Update if self.wide.v <= 0.5 => self.wide.to = 1.0, // first show what it is
            Row::Update => {
                self.hide();
                return Act::Update;
            }
            Row::Scenes if self.wide.v > 0.5 => match self.scene_hover {
                Some(i) if i == self.scenes.len() => {
                    if !self.adding {
                        self.hide();
                        return Act::AddPicture;
                    }
                }
                Some(i) => self.choose_scene(i),
                None => {}
            },
            Row::Scenes => self.wide.to = 1.0,
            // on the narrow bar a click could be meant for something else
            Row::Place(_) if self.wide.v <= 0.5 => self.wide.to = 1.0,
            Row::Place(place) => {
                self.hide();
                return Act::Place(*place);
            }
            // the second half of a double-click must not tidy again what the first has just put back, or the reverse
            Row::Tidy if self.busy || self.moved.as_ref().is_some_and(|m| m.at.elapsed().as_millis() < 900) => {}
            Row::Tidy if self.on_undo(x) => {
                if let Some(record) = self.moved.take().and_then(|m| m.record) {
                    return Act::PutBack(record);
                }
            }
            Row::Tidy if self.wide.v <= 0.5 => self.wide.to = 1.0, // as above
            Row::Tidy if self.moved.as_ref().is_some_and(|m| !m.stays.is_empty()) => return Act::Why,
            Row::Tidy => return Act::Tidy,
            Row::Search => {
                self.typing = true;
                self.wide.to = 1.0;
                self.set_moving(true);
                return Act::Focus;
            }
            Row::Folder(i) if self.on_button(x) => return self.open_folder(*i),
            Row::Folder(i) => {
                if let Some(f) = self.folders.get_mut(*i) {
                    f.open = !f.open;
                    if !f.open {
                        let dir = f.path.clone();
                        self.looked(&dir);
                    }
                    self.wide.to = 1.0;
                    self.load();
                }
            }
            Row::Item(i, k) => {
                let p = self.folders.get(*i).and_then(|f| f.inside.get(*k)).map(|x| x.1.clone());
                return self.go(p, Act::Open);
            }
            Row::Hit(k) => {
                let p = self.hit_path(*k);
                return self.go(p, Act::Open);
            }
        }
        self.set_moving(true);
        self.render(g);
        Act::None
    }

    fn right_click(&mut self, row: &Row) -> Act {
        match row {
            Row::Folder(i) => self.open_folder(*i),
            Row::Item(i, k) => {
                let p = self.folders.get(*i).and_then(|f| f.inside.get(*k)).map(|x| x.1.clone());
                self.go(p, Act::Reveal)
            }
            Row::Hit(k) => {
                let p = self.hit_path(*k);
                self.go(p, Act::Reveal)
            }
            Row::Scenes => match self.scene_hover.and_then(|i| self.scenes.get(i)).filter(|s| s.own) {
                Some(s) => Act::PictureMenu(s.key.clone()),
                None => Act::Menu,
            },
            Row::Usage | Row::UsageNote | Row::Program(_) => self.go(Some(usage::task_manager()), Act::Open),
            Row::Place(place) => {
                self.hide();
                Act::Place(*place)
            }
            Row::Search | Row::Head | Row::Update | Row::Tidy => Act::Menu,
        }
    }

    fn set_hover(&mut self, h: Option<(Rect, Row)>) {
        self.slab_a.to = 0.0;
        self.hover = h.map(|(r, row)| {
            if !matches!(row, Row::Head | Row::Usage | Row::UsageNote | Row::Program(_) | Row::Search | Row::Scenes) {
                if self.slab_a.v < 0.05 {
                    self.slab_y.snap(r.top); // appear in place, then jump from row to row
                    self.slab_h.snap(r.bottom - r.top);
                }
                self.slab_on = if let Row::Place(place) = row { Some(place) } else { None };
                self.slab_y.to = r.top;
                self.slab_h.to = r.bottom - r.top;
                self.slab_a.to = 1.0;
            }
            row
        });
        self.set_moving(true);
    }

    /// The mouse is on one of the numbers, or no longer. The helper gets ready for a click.
    fn point_at(&mut self, number: Option<What>) {
        if number != self.usage_hover {
            self.usage_hover = number;
            if let Some(w) = &self.measuring {
                w.near(number.is_some());
            }
            self.set_moving(true);
        }
    }

    fn mouse_move(&mut self, x: f32, y: f32) {
        if !self.tracking {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            self.tracking = unsafe { TrackMouseEvent(&mut t) }.is_ok();
        }
        self.pass_over(x, y);
    }

    /// The mouse is here, with or without something it drags.
    fn pass_over(&mut self, x: f32, y: f32) {
        if inside(&self.panel, x, y) && self.wide.to != 1.0 {
            self.wide.to = 1.0;
            self.set_moving(true);
        }
        let h = self.row_at(x, y);
        let tile = match &h {
            Some((r, Row::Scenes)) if self.wide.v > 0.5 => self.tile_at(*r, x, y),
            _ => None,
        };
        if tile != self.scene_hover {
            self.scene_hover = tile;
            self.set_moving(true);
        }
        let number = match &h {
            Some((r, Row::Usage)) if self.wide.v > 0.5 => {
                self.number_rects(*r).iter().find(|(_, c)| x >= c.left && x < c.right).map(|c| c.0)
            }
            _ => None,
        };
        self.point_at(number);
        let button = if matches!(h, Some((_, Row::Tidy))) { self.on_undo(x) } else { self.on_button(x) };
        if h.as_ref().map(|v| &v.1) != self.hover.as_ref() || button != self.hover_button {
            self.hover_button = button;
            self.set_hover(h);
        }
    }

    /// The mouse has left the bar.
    fn leave(&mut self) {
        self.scene_hover = None;
        self.point_at(None);
        self.set_hover(None);
        if !self.typing {
            self.wide.to = 0.0;
        }
    }

    fn typed(&mut self, g: &Gfx, c: u32) {
        match c {
            8 => {
                self.query.pop();
            }
            _ => match char::from_u32(c).filter(|c| !c.is_control()) {
                Some(c) if self.query.len() < 200 => self.query.push(c),
                _ => return,
            },
        }
        self.search();
        self.scroll.to = 0.0;
        self.slab_a.to = 0.0;
        self.set_moving(true);
        self.render(g);
    }

    fn key(&mut self, g: &Gfx, vk: VIRTUAL_KEY) -> Act {
        match vk {
            VK_ESCAPE if self.query.is_empty() => self.hide(),
            VK_ESCAPE => {
                self.query.clear();
                self.hits.clear();
            }
            VK_DOWN => self.pick = (self.pick + 1).min(self.hits.len().saturating_sub(1)),
            VK_UP => self.pick = self.pick.saturating_sub(1),
            VK_RETURN if !self.hits.is_empty() => return self.click(g, &Row::Hit(self.pick), 0.0),
            _ => return Act::None,
        }
        // keep the chosen line in view
        let above: f32 = self.top_rows(true).iter().map(|r| r.1).sum();
        let y = above + (4.0 + 46.0 * self.pick as f32) * self.s;
        let room = self.panel.bottom - self.panel.top;
        self.scroll.to = self.scroll.to.clamp((y + 60.0 * self.s - room).max(0.0), y.max(0.0));
        self.set_moving(true);
        self.render(g);
        Act::None
    }

    /// `None`: Windows should handle this message.
    fn message(&mut self, g: &Gfx, m: u32, wp: WPARAM, lp: LPARAM) -> Option<Act> {
        let (x, y) = (lp.0 as i16 as f32, (lp.0 >> 16) as i16 as f32);
        match m {
            WM_TIMER if wp.0 == T_ANIM => self.animate(g),
            WM_TIMER if wp.0 == T_POLL => self.poll(),
            WM_READY => self.ready(g),
            WM_USAGE => self.new_numbers(g),
            WM_MOUSEMOVE => self.mouse_move(x, y),
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.leave();
            }
            WM_MOUSEWHEEL => {
                self.scroll.to -= (wp.0 >> 16) as i16 as f32 / 120.0 * 105.0 * self.s;
                self.slab_a.to = 0.0; // the rows move under the mouse
                self.hover = None;
                self.set_moving(true);
            }
            WM_LBUTTONUP => {
                let row = self.row_at(x, y)?.1;
                return Some(self.click(g, &row, x));
            }
            WM_RBUTTONUP => {
                let row = self.row_at(x, y)?.1;
                return Some(self.right_click(&row));
            }
            WM_CHAR if self.typing => self.typed(g, wp.0 as u32),
            WM_KEYDOWN if self.typing => return Some(self.key(g, VIRTUAL_KEY(wp.0 as u16))),
            WM_ACTIVATE => {
                if wp.0 & 0xFFFF == 0 && self.typing {
                    self.typing = false;
                    let p = shell::cursor();
                    if !inside(&self.panel, p.x as f32, p.y as f32) {
                        self.hide();
                    }
                    self.render(g);
                }
                return None;
            }
            WM_APPBAR => {
                if wp.0 as u32 == ABN_FULLSCREENAPP {
                    shell::FULLSCREEN.store(lp.0 != 0, std::sync::atomic::Ordering::Relaxed);
                }
            }
            WM_MOUSEACTIVATE => return Some(Act::NoActivate),
            setup::WM_CHANGED => self.look_around(),
            _ => return None,
        }
        Some(Act::None)
    }
}

// ------------------------------------------------------------------ the window

struct App {
    g: Gfx,
    bar: Bar,
    taskbar_created: u32,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_CLOSE => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        WM_ENDSESSION if wp.0 != 0 => PostQuitMessage(0),
        // another screen or scaling: begin afresh, everything is measured in the new size
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            with(|a| match Bar::new(&a.g, h) {
                Ok(b) => {
                    a.bar.set_moving(false);
                    a.bar = b;
                    a.bar.start(&a.g);
                }
                Err(e) => log::note(&format!("the side bar could not adapt to the screen: {}", e.message())),
            });
            return LRESULT(0);
        }
        _ => {}
    }
    let act = with(|a| {
        if m == a.taskbar_created && m != 0 {
            a.bar.register(true); // Explorer started again and has forgotten this window
        }
        a.bar.message(&a.g, m, wp, lp)
    });
    match act.flatten() {
        Some(Act::NoActivate) => LRESULT(MA_NOACTIVATE as isize),
        Some(act) => {
            run(h, act);
            LRESULT(0)
        }
        None => DefWindowProcW(h, m, wp, lp),
    }
}

/// Somebody drags these over the bar, or (`at_edge`) to where it is hidden. Can they be dropped here?
pub fn drag_enter(things: Vec<PathBuf>, at_edge: bool, p: POINT) -> bool {
    with(|a| {
        a.bar.drag = things;
        a.bar.drag_edge = at_edge.then(Instant::now);
    });
    drag_over(p)
}

pub fn drag_over(p: POINT) -> bool {
    let over = |a: &mut App| {
        if a.bar.show.to == 0.0 {
            return false;
        }
        let (x, y) = a.bar.on_window(p);
        a.bar.pass_over(x, y);
        a.bar.drop_place(x, y).is_some()
    };
    with(over).unwrap_or(false)
}

pub fn drag_leave() {
    with(|a| {
        a.bar.drag.clear();
        a.bar.drag_edge = None;
        a.bar.leave();
    });
}

/// The mouse button was let go; `at` when it was over a folder that can take what is being dragged.
pub fn dropped(h: HWND, at: Option<POINT>) {
    let act = with(|a| {
        let place = at.map(|p| a.bar.on_window(p)).and_then(|(x, y)| a.bar.drop_place(x, y));
        a.bar.drag_edge = None;
        let things = std::mem::take(&mut a.bar.drag);
        a.bar.set_moving(true);
        place.map_or(Act::None, |dir| Act::Move(dir, things))
    });
    run(h, act.unwrap_or_default());
}

/// Tidy the desktop as "Tidy the desktop" in the window does.
fn tidy_all() -> Moved {
    let set = Settings::load();
    let around = tidy::Around::here(&set.workspace);
    let (kinds, more) = (set.kinds(), "into the Workspace");
    match tidy::scan(&paths().desktop, &around) {
        Ok(p) => {
            let r = setup::tidy_now(&p, &kinds, &set.workspace, &mut |_, _| {});
            let left_out = |k: tidy::Kind| format!("you left out: {}", k.label().to_lowercase());
            let chosen = p.items.into_iter().filter(|i| !kinds.contains(&i.kind));
            let more_stay = chosen.map(|i| tidy::Stay { why: left_out(i.kind), name: i.name });
            Moved::of(r, more, p.stays.into_iter().chain(more_stay).collect())
        }
        Err(e) => Moved::of(Err(e), more, vec![]),
    }
}

fn put_back(record: &Path) -> Moved {
    match setup::put_back_one(record) {
        Ok(r) if r.moved > 0 && r.left.is_empty() => Moved::new("PUT BACK", "everything is where it was", None),
        Ok(r) if r.moved == 0 && r.left.is_empty() => Moved::new("NOT THERE", "somebody has moved it since", None),
        Ok(r) => {
            let more = r.left.first().map_or("", |s| &s.why);
            Moved::new(format!("{} PUT BACK, {} NOT", r.moved, r.left.len()), more, None)
        }
        Err(e) => Moved::of(Err(e), "", vec![]),
    }
}

fn run(h: HWND, act: Act) {
    match act {
        Act::None | Act::NoActivate => {}
        Act::Open(p) => shell::open(&p),
        Act::Reveal(p) => shell::reveal(&p),
        Act::Place(place) => shell::open_place(place.about().2),
        Act::Focus => shell::bring_to_front(h),
        Act::Update => setup::open_window(Some("--update")),
        Act::Menu => menu(h),
        Act::Tidy => {
            with(|a| a.bar.work(tidy_all));
        }
        Act::Why => why(h),
        Act::PutBack(record) => {
            with(|a| a.bar.work(move || put_back(&record)));
        }
        Act::Move(dir, things) => {
            let name = dir.file_name().map(|n| split_number(&n.to_string_lossy()).1).unwrap_or_default();
            let go = move || Moved::of(setup::drop_into(&dir, &things), &format!("into {name}"), vec![]);
            with(|a| a.bar.work(go));
        }
        Act::PictureMenu(key) => {
            if popup(h, &[(1, "Remove from Deskslab (keeps your picture)", false)]) == 1 {
                with(|a| a.bar.remove_picture(&key));
            }
        }
        Act::AddPicture => {
            shell::bring_to_front(h);
            if let Some(p) = shell::pick_picture(h) {
                with(|a| a.bar.add_picture(p));
            }
        }
    }
}

fn popup(owner: HWND, items: &[(usize, &str, bool)]) -> i32 {
    let p = shell::cursor();
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return 0 };
        for &(id, text, on) in items {
            let _ = match id {
                0 => AppendMenuW(menu, MF_SEPARATOR, 0, None),
                _ => AppendMenuW(menu, if on { MF_CHECKED } else { MF_STRING }, id, &HSTRING::from(text)),
            };
        }
        let _ = SetForegroundWindow(owner);
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, owner, None);
        let _ = DestroyMenu(menu);
        picked.0
    }
}

/// What did not move, each with its reason; a click shows it in Explorer.
fn why(h: HWND) {
    const ROOM: usize = 15;
    let stays = with(|a| a.bar.moved.as_ref().map(|m| m.stays.clone())).flatten().unwrap_or_default();
    let line = |s: &tidy::Stay| {
        let name: String = s.name.chars().take(48).collect();
        let cut = if name.len() < s.name.len() { "..." } else { "" };
        format!("{name}{cut}:  {}", s.why).replace('&', "&&") // one would underline the next letter
    };
    let lines: Vec<String> = stays.iter().take(ROOM).map(line).collect();
    let more = format!("and {} more", stays.len().saturating_sub(ROOM));
    let mut items: Vec<(usize, &str, bool)> = lines.iter().enumerate().map(|(i, l)| (10 + i, &**l, false)).collect();
    if stays.len() > ROOM {
        items.push((2, &more, false));
    }
    items.extend([(0, "", false), (1, "Tidy again", false), (2, "See every file...", false)]);
    match popup(h, &items) {
        1 => {
            with(|a| a.bar.work(tidy_all));
        }
        2 => setup::open_window(Some("--tidy")),
        n => {
            let Some(s) = usize::try_from(n).ok().and_then(|n| n.checked_sub(10)).and_then(|i| stays.get(i)) else {
                return;
            };
            let p = paths();
            if let Some(at) = [&p.desktop, &p.public_desktop].map(|d| d.join(&s.name)).iter().find(|f| f.exists()) {
                shell::reveal(at);
            }
        }
    }
}

fn menu(h: HWND) {
    let Some((pinned, workspace)) = with(|a| (a.bar.pinned, a.bar.workspace.clone())) else { return };
    let icons = setup::icons_shown();
    let items = [
        (1, "Open Workspace", false),
        (2, "Tidy the desktop...", false),
        (3, "Keep the bar visible", pinned),
        (7, "Show desktop icons", icons == Some(true)),
        (4, "Settings...", false),
        (6, "How it works...", false),
        (0, "", false),
        (5, "Close until next sign-in", false),
    ];
    match popup(h, &items) {
        1 => shell::open(&workspace),
        2 => setup::open_window(Some("--tidy")),
        3 => {
            Settings::update(|s| s.pinned = !pinned);
            with(|a| a.bar.look_around());
        }
        4 => setup::open_window(None),
        6 => setup::open_window(Some("--guide")),
        7 => {
            let Some(shown) = icons else { return };
            std::thread::spawn(move || {
                if !setup::show_icons(!shown) {
                    log::note("Explorer did not switch the desktop icons");
                }
            });
        }
        5 => {
            setup::icons_back(true); // with neither bar nor icons, nobody would find anything
            unsafe { PostQuitMessage(0) }
        }
        _ => {}
    }
}

/// `--bar`
pub fn main() -> Result<()> {
    unsafe {
        let _one = CreateMutexW(None, true, w!("Local\\Deskslab.SideBar"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        shell::dark_menus();
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: setup::BAR_CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let class = setup::BAR_CLASS;
        let h = CreateWindowExW(ex, class, w!("Deskslab side bar"), WS_POPUP, 0, 0, 1, 1, None, None, hinst, None)?;
        let g = Gfx::new()?;
        let bar = Bar::new(&g, h)?;
        APP.with(|a| {
            *a.borrow_mut() = Some(App { g, bar, taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")) })
        });
        with(|a| a.bar.start(&a.g));
        if let Err(e) = drop::start(h) {
            log::note(&format!("nothing can be dropped on the side bar: {}", e.message()));
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        drop::stop(h);
        with(|a| a.bar.register(false));
        APP.with(|a| *a.borrow_mut() = None);
        Ok(())
    }
}

/// `--shot bar`: the open bar, drawn without a window. `open` is what to unfold: a folder by its place, or a number by
/// its name; `query` is a search to type. The numbers and programs are made up, so that no picture shows a real PC's.
pub fn shot(open: &str, query: &str) -> Result<crate::wall::image::Img> {
    let g = Gfx::new()?;
    let mut b = Bar::new(&g, HWND::default())?;
    (b.folders, b.in_workspace) = read_folders(&b.workspace, &[]);
    b.new = New::load(&b.workspace);
    let battery = usage::Battery { percent: 82, plugged: false, charging: false, left: Some(312) };
    let gb = |n: f64| (n * 1_073_741_824.0) as u64;
    b.now = usage::Now {
        cpu: Some(12.0),
        gpu: Some(4.0),
        no_gpu: false,
        ram: 41.0,
        used: gb(6.5),
        total: gb(15.8),
        battery: Some(battery),
    };
    let what = match open {
        "cpu" => Some(What::Cpu),
        "gpu" => Some(What::Gpu),
        "ram" => Some(What::Ram),
        "battery" => Some(What::Battery),
        _ => None,
    };
    b.open_usage(what);
    let size = |ram: f64, percent: f64| if what == Some(What::Ram) { ram * 1_048_576.0 } else { percent };
    b.programs = [
        ("Microsoft Edge", size(1940.0, 5.2)),
        ("Windows desktop", size(612.0, 2.4)),
        ("Photos", size(388.0, 1.1)),
        ("Windows services", size(301.0, 0.6)),
        ("Notepad", size(74.0, 0.1)),
    ]
    .map(|(name, value)| usage::App { name: name.into(), value })
    .into_iter()
    .take(b.program_rows)
    .collect();
    if let Some(p) = open.parse().ok().and_then(|i: usize| b.folders.get(i)).map(|f| f.path.clone()) {
        (b.folders, b.in_workspace) = read_folders(&b.workspace, &[p]);
    }
    b.show.snap(1.0);
    b.wide.snap(if !open.is_empty() || !query.is_empty() { 1.0 } else { 0.0 });
    if !query.is_empty() {
        shell::build_index_now(&b.index, &b.workspace);
        (b.query, b.typing) = (query.into(), true);
        b.search();
    }
    b.render(&g);
    b.height.snap(b.height.to);
    b.render(&g);
    Ok(b.surf.image())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(name: &str, place: &str, is_app: bool, is_dir: bool, depth: u8) -> Found {
        let key = if is_app { name.to_lowercase() } else { format!("{name} {place}").to_lowercase() };
        Found { name: name.into(), key, path: name.into(), place: place.into(), is_app, is_dir, depth }
    }

    #[test]
    fn folder_numbers() {
        assert_eq!(split_number("01 Projects"), (Some("01".into()), "Projects".into()));
        assert_eq!(split_number("Shortcuts"), (None, "Shortcuts".into()));
        assert_eq!(split_number("2024 taxes"), (None, "2024 taxes".into()));
        assert_eq!(split_number("My stuff"), (None, "My stuff".into()));
    }

    #[test]
    fn best_matches_come_first() {
        let v = [
            found("notes on word.txt", "Docs", false, false, 1),
            found("Word", "App", true, false, 0),
            found("Words", "Workspace", false, true, 0),
            found("WordPad", "App", true, false, 0),
            found("picture.png", "Images", false, false, 1),
        ];
        assert_eq!(search(&v, " word "), [1, 3, 2, 0]);
        assert_eq!(search(&v, "word docs"), [0]);
        assert!(search(&v, "   ").is_empty());
        assert!(search(&v, "xyz").is_empty());
    }

    #[test]
    fn the_edge_belongs_to_the_main_screen() {
        let p = |x, y| POINT { x, y };
        assert!(at_edge(p(0, 500), 1080, false));
        assert!(!at_edge(p(2, 500), 1080, false));
        assert!(at_edge(p(2, 500), 1080, true));
        assert!(!at_edge(p(-300, 500), 1080, true), "on the other screen");
        assert!(!at_edge(p(0, 1500), 1080, false), "below the main screen");
    }

    /// The bar on a hidden window, with a made-up Workspace. What a click would open is only returned, not opened.
    fn bar(name: &str) -> (Gfx, Bar) {
        unsafe extern "system" fn quiet(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            DefWindowProcW(h, m, w, l)
        }
        let dir = std::env::temp_dir().join(format!("deskslab-bar-{name}-{}", std::process::id()));
        for d in ["01 Projects/website", "02 Docs/2026", "03 A folder with quite a long name", "Shortcuts", "_Hidden"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        for i in 0..60 {
            std::fs::write(dir.join(format!("02 Docs/note {i} about something or other.txt")), "").unwrap();
        }
        unsafe {
            use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); // the wallpaper tiles are read with it
            let class = w!("Deskslab.Test");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(quiet), lpszClassName: class, ..Default::default() });
            let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let h = CreateWindowExW(ex, class, None, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
            let g = Gfx::new().unwrap();
            let mut b = Bar::new(&g, h).unwrap();
            b.workspace = dir;
            b.seen = b.stamps();
            (b.folders, b.in_workspace) = read_folders(&b.workspace, &[]);
            shell::build_index_now(&b.index, &b.workspace);
            (g, b)
        }
    }

    fn finish(b: Bar) {
        std::thread::sleep(std::time::Duration::from_millis(300)); // folders may still be being read
        assert!(b.workspace.starts_with(std::env::temp_dir()));
        let _ = std::fs::remove_dir_all(&b.workspace);
        let _ = unsafe { DestroyWindow(b.hwnd) };
    }

    struct Dice(u64);

    impl Dice {
        fn new(seed: u64) -> Self {
            Self(seed)
        }
        fn roll(&mut self, n: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 20) as u32 % n
        }
    }

    /// One thing that a person, Windows or another program could do at any time.
    fn anything(d: &mut Dice, g: &Gfx, b: &mut Bar) {
        let (x, y) = (d.roll((330.0 * b.s) as u32) as i32 - 5, d.roll(b.sh as u32 + 10) as i32 - 5);
        let at = LPARAM((((y & 0xFFFF) << 16) | (x & 0xFFFF)) as isize);
        let mut send = |m: u32, w: usize| {
            // a click on a wallpaper would really change it
            if m != WM_LBUTTONUP || b.scene_hover.is_none() {
                b.message(g, m, WPARAM(w), at);
            }
        };
        match d.roll(48) {
            0..=9 => send(WM_MOUSEMOVE, 0),
            10..=14 => {
                send(WM_MOUSEMOVE, 0);
                send(WM_LBUTTONUP, 0);
            }
            15 => send(WM_LBUTTONUP, 0),
            16 => send(WM_RBUTTONUP, 0),
            17..=18 => send(WM_MOUSEWHEEL, ([120i16, -240][d.roll(2) as usize] as u16 as usize) << 16),
            19..=21 => {
                send(WM_CHAR, ['n', 'o', 't', ' ', '\u{8}', '1', '\u{E9}', '\u{4E2D}'][d.roll(8) as usize] as usize)
            }
            22..=23 => send(WM_KEYDOWN, [VK_ESCAPE, VK_DOWN, VK_UP, VK_RETURN][d.roll(4) as usize].0 as usize),
            24 => send(WM_MOUSELEAVE, 0),
            25 => send(WM_ACTIVATE, d.roll(2) as usize),
            26 => send(WM_READY, 0),
            27 => send(setup::WM_CHANGED, 0),
            28 => b.hide(),
            29..=31 => b.reveal(),
            32 => b.pin(d.roll(3) == 0),
            // folders and files disappear
            33 => b.folders.truncate(1 + d.roll(9) as usize),
            34 => b.load(),
            36..=37 => send(WM_USAGE, 0),
            38 => b.open_usage([What::Cpu, What::Gpu, What::Ram, What::Battery].get(d.roll(5) as usize).copied()),
            // the battery is taken out, a graphics driver ends, everything is at its limit
            39 => b.now = usage::Now { no_gpu: d.roll(2) == 0, battery: None, ..b.now },
            40 => (b.now.cpu, b.now.gpu, b.now.ram) = (Some(100.0), Some(100.0), 100.0),
            // somebody drags something over it
            41..=44 => {
                b.drag = vec![b.workspace.join("02 Docs\\note 1 about something or other.txt")];
                b.pass_over(x as f32, y as f32);
                if let Some(dir) = b.drop_place(x as f32, y as f32) {
                    assert!(dir.is_absolute() && !dir.ends_with("02 Docs"), "{dir:?}");
                }
            }
            45 => {
                b.drag.clear();
                b.busy = d.roll(3) == 0;
                let record = (d.roll(2) == 0).then(|| b.workspace.join("a record"));
                let stays = (0..d.roll(3)).map(|_| tidy::Stay { name: "A game".into(), why: "it runs".into() });
                let moved = Moved { stays: stays.collect(), ..Moved::new("12 MOVED", "into the Workspace", record) };
                b.moved = (d.roll(3) > 0).then_some(moved);
            }
            35 => b.newer = (d.roll(3) > 0).then(update::Version::long),
            // something comes, or everything has been seen
            46 => {
                let all = b.folders.iter().flat_map(|f| f.inside.iter().map(|x| x.1.clone()));
                b.new = New::of(&all.take(d.roll(90) as usize).collect::<Vec<_>>());
            }
            _ => b.index.lock().unwrap().truncate(d.roll(60) as usize),
        }
        for _ in 0..d.roll(4) {
            std::thread::sleep(std::time::Duration::from_millis(1));
            b.animate(g);
        }
    }

    #[test]
    fn results_stay_when_files_are_read_again() {
        let (g, mut b) = bar("results");
        (b.query, b.typing) = ("note 7".into(), true);
        b.search();
        let was: Vec<PathBuf> = (0..b.hits.len()).filter_map(|k| b.hit_path(k)).collect();
        assert!(was[0].ends_with("note 7 about something or other.txt"), "{was:?}");
        b.index.lock().unwrap().reverse();
        assert_eq!((0..was.len()).filter_map(|k| b.hit_path(k)).collect::<Vec<_>>(), was);
        b.index.lock().unwrap().clear();
        b.render(&g);
        assert_eq!((0..was.len()).filter_map(|k| b.hit_path(k)).collect::<Vec<_>>(), was);
        finish(b);
    }

    #[test]
    fn rows_move_closer_together_on_a_small_screen() {
        for s in [1.0, 1.25, 1.5, 2.0, 3.0] {
            assert_eq!(row_height(462.0 * s, 11, s), 42.0 * s);
            assert_eq!(row_height(9000.0, 1, s), 42.0 * s);
            let h = row_height(346.0 * s, 11, s);
            assert!(h > 30.0 * s && 11.0 * h <= 346.0 * s, "{h}");
            assert!(13.0 * row_height(346.0 * s, 13, s) <= 346.0 * s);
            assert_eq!(row_height(100.0 * s, 11, s), 25.0 * s); // still easy to hit; the rest can be scrolled to
            assert_eq!(row_height(-500.0, 40, s), 25.0 * s);
        }
    }

    #[test]
    fn this_pc_and_the_recycle_bin_share_a_row() {
        let (g, mut b) = bar("places");
        b.show.snap(1.0);
        b.wide.snap(1.0);
        b.render(&g);
        b.height.snap(b.height.to);
        b.render(&g);
        let at = |b: &Bar, place| b.rows.iter().find(|r| r.1 == Row::Place(place)).map(|r| r.0);
        let (pc, bin) = (at(&b, Place::Pc).unwrap(), at(&b, Place::Bin).unwrap());
        assert!(pc.top == bin.top && pc.bottom == bin.bottom && pc.right == bin.left && bin.right < b.panel.right);
        let y = (pc.top + pc.bottom) / 2.0;
        for (x, place) in [(pc.left + 1.0, Place::Pc), (pc.right - 1.0, Place::Pc), (bin.left + 1.0, Place::Bin)] {
            let row = b.row_at(x, y).unwrap().1;
            assert!(matches!(b.click(&g, &row, x), Act::Place(p) if p == place), "{x}");
            assert!(matches!(b.right_click(&row), Act::Place(p) if p == place), "{x}");
        }
        // the narrow bar shows only the first, and opens before a click counts
        b.wide.snap(0.0);
        b.render(&g);
        assert!(at(&b, Place::Pc).is_some() && at(&b, Place::Bin).is_none());
        assert!(matches!(b.click(&g, &Row::Place(Place::Pc), b.panel.left + 30.0), Act::None));
        finish(b);
    }

    #[test]
    fn a_dot_stays_until_somebody_has_looked() {
        let (g, mut b) = bar("dots");
        let docs = b.folders.iter().position(|f| f.label == "Docs").unwrap();
        let desk = b.folders.iter().position(|f| f.label == "Desktop").unwrap();
        let dir = b.folders[docs].path.clone();
        let news = [dir.join("2026"), paths().desktop.join("New folder"), paths().public_desktop.join("App.lnk")];
        b.show.snap(1.0);
        let picture = |b: &mut Bar, wide: f32| {
            b.wide.snap(wide);
            b.render(&g);
            b.surf.image().px
        };
        let (wide, narrow) = (picture(&mut b, 1.0), picture(&mut b, 0.0));
        b.new = New::of(&news);
        assert!(b.has_news(&dir) && b.has_news(&paths().desktop) && !b.has_news(&paths().downloads));
        assert!(picture(&mut b, 1.0) != wide && picture(&mut b, 0.0) != narrow, "the dots can be seen");
        // opening the list shows what is new; closing it, or the bar, means that it was seen
        let row = Row::Folder(docs);
        b.click(&g, &row, 100.0);
        assert!(b.folders[docs].open && b.has_news(&dir));
        b.click(&g, &row, 100.0);
        assert!(!b.has_news(&dir) && b.has_news(&paths().desktop));
        b.folders[desk].open = true;
        b.hide();
        assert!(!b.has_news(&paths().desktop), "both desktops are in one list");
        b.new = New::of(&news);
        assert!(matches!(b.right_click(&row), Act::Open(p) if p == dir) && !b.has_news(&dir));
        finish(b);
    }

    #[test]
    fn a_double_click_on_undo_does_not_tidy_again() {
        let (g, mut b) = bar("undo");
        b.wide.snap(1.0);
        b.render(&g);
        let (tidy, undo) = (b.panel.left + 90.0 * b.s, b.panel.right - 30.0 * b.s);
        let ago = |s| Instant::now() - Duration::from_millis(s);
        assert!(matches!(b.click(&g, &Row::Tidy, tidy), Act::Tidy));
        b.moved = Some(Moved { at: ago(2000), ..Moved::new("1 MOVED", "", Some("a record".into())) });
        assert!(matches!(b.click(&g, &Row::Tidy, undo), Act::PutBack(r) if r == Path::new("a record")));
        b.busy = true;
        assert!(matches!(b.click(&g, &Row::Tidy, undo), Act::None));
        (b.busy, b.moved) = (false, Some(Moved::new("PUT BACK", "", None)));
        assert!(matches!(b.click(&g, &Row::Tidy, undo), Act::None));
        b.moved = Some(Moved { at: ago(2000), ..Moved::new("PUT BACK", "", None) });
        assert!(matches!(b.click(&g, &Row::Tidy, undo), Act::Tidy));
        b.wide.snap(0.0);
        assert!(matches!(b.click(&g, &Row::Tidy, tidy), Act::None));
        finish(b);
    }

    #[test]
    fn what_stays_is_said() {
        let report = |moved, left: &[&str]| {
            let left = left.iter().map(|n| tidy::Stay { name: n.to_string(), why: "it is open".into() }).collect();
            Ok(tidy::Report { moved, left, record: (moved > 0).then(|| "a record".into()), ..Default::default() })
        };
        let game = || vec![tidy::Stay { name: "Game".into(), why: "there is a program inside".into() }];
        let said = |m: &Moved| format!("{} / {} / {}", m.text, m.more, m.stays.len());
        assert_eq!(said(&Moved::of(report(3, &[]), "into Docs", vec![])), "3 MOVED / INTO DOCS / 0");
        assert_eq!(said(&Moved::of(report(3, &[]), "", game())), "3 MOVED / 1 STAYS: CLICK TO SEE WHY / 1");
        assert_eq!(said(&Moved::of(report(3, &["a", "b"]), "", game())), "3 MOVED / 3 STAY: CLICK TO SEE WHY / 3");
        assert_eq!(said(&Moved::of(report(0, &[]), "", vec![])), "ALREADY TIDY / NOTHING HAD TO MOVE / 0");
        assert_eq!(said(&Moved::of(report(0, &[]), "", game())), "ALREADY TIDY / 1 STAYS: CLICK TO SEE WHY / 1");
        assert_eq!(said(&Moved::of(report(0, &["a"]), "", vec![])), "NOT MOVED / IT IS OPEN / 1");
        assert_eq!(said(&Moved::of(report(0, &["a"]), "", game())), "NOT MOVED / 2 STAY: CLICK TO SEE WHY / 2");

        let (g, mut b) = bar("why");
        b.wide.snap(1.0);
        b.render(&g);
        let (tidy, undo) = (b.panel.left + 90.0 * b.s, b.panel.right - 30.0 * b.s);
        let ago = Instant::now() - Duration::from_millis(2000);
        b.moved = Some(Moved { at: ago, ..Moved::of(report(3, &["a"]), "", game()) });
        assert!(matches!(b.click(&g, &Row::Tidy, tidy), Act::Why));
        assert!(matches!(b.click(&g, &Row::Tidy, undo), Act::PutBack(_)));
        b.moved = Some(Moved { at: ago, ..Moved::of(report(3, &[]), "", vec![]) });
        assert!(matches!(b.click(&g, &Row::Tidy, tidy), Act::Tidy));
        finish(b);
    }

    #[test]
    fn painting_only_what_changed_is_enough() {
        let (g, mut b) = bar("parts");
        let (mut d, mut seen) = (Dice::new(77), 0);
        for i in 0..400 {
            anything(&mut d, &g, &mut b);
            b.render(&g);
            let part = b.surf.image().px;
            b.surf.repaint();
            b.surf.forget_lines();
            b.render(&g);
            // shrunken pictures may be rounded to the next shade
            let same = part.iter().zip(&b.surf.image().px).all(|(a, b)| a.abs_diff(*b) <= 1);
            assert!(same, "frame {i}");
            seen += (b.show.v > 0.004) as i32;
        }
        assert!(seen > 100);
        finish(b);
    }

    #[test]
    fn any_input_is_survived() {
        let (g, mut b) = bar("input");
        let mut d = Dice::new(0x9E37_79B9);
        let start = Instant::now();
        while start.elapsed().as_secs() < 3 {
            anything(&mut d, &g, &mut b);
        }
        finish(b);
    }
}
