//! Deskslab's window: setting up, the home page, tidying, and removing. One window, one file, no installer kit.
//!
//! Everything that takes time runs on a thread of its own and reports back through a queue, so the window always
//! answers. Drawing builds a list of the places that can be clicked; the mouse and the Tab key both use it.

use crate::gfx::*;
use crate::guide;
use crate::paths::{paths, short};
use crate::settings::Settings;
use crate::setup::{self, Choices, Outcome, State, Step};
use crate::style::*;
use crate::tidy::{self, Kind, Plan};
use crate::wall::picture;
use crate::{auto, log, news, shell, update};
use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = setup::WINDOW_CLASS;
const WM_NEWS: u32 = WM_APP + 2;
const WM_PAGE: u32 = WM_APP + 3;
/// Behind `WM_PAGE`: not a page, but a press on Update in the side bar.
const UPDATE: usize = 4;
const T_ANIM: usize = 1;
/// The page is laid out for this size and scaled as a whole.
const SIZE: (f32, f32) = (960.0, 620.0);
const LEFT: f32 = 388.0;
const RIGHT: f32 = 928.0;
const MANUAL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs/MANUAL.md");

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Setup,
    Files,
    Working,
    Done,
    Home,
    Remove,
    Guide,
    News,
    Gone,
    Failed,
}

/// Everything that can be clicked.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Id {
    Bar,
    Wall,
    Auto,
    Updates,
    Keep,
    Icons,
    GetUpdate,
    UpdatePage,
    ToNews,
    AskNow,
    Pin,
    Tidy,
    Of(Kind),
    Scene(usize),
    Add,
    SeeFiles,
    ToGuide,
    Tab(usize),
    Place(usize),
    Back,
    SetUp,
    TidyNow,
    PutBack,
    OpenWorkspace,
    Help,
    ToRemove,
    FilesToo,
    Remove,
    Close,
}

enum News {
    Scanned(Plan),
    Step(Step, State),
    Tell(String),
    Installed(std::result::Result<Outcome, String>),
    Tidied(std::result::Result<tidy::Report, String>),
    PutBack(Option<std::result::Result<tidy::Report, String>>),
    Removed(Vec<String>),
    Picture(std::result::Result<String, String>),
    Switched(bool),
    /// The desktop icons were shown or hidden. Did it work?
    Icons(bool),
    /// GitHub was asked for the latest version. Did it answer?
    Asked(bool),
    /// How far getting the new version is, and what came of it (`false`: there is none).
    Getting(usize, State),
    Got(std::result::Result<bool, String>),
}

/// Updating after a press on Update.
#[derive(Clone, Copy, PartialEq)]
enum Updating {
    No,
    /// This window gets the new version. It can be closed at any time: nothing has changed yet.
    Getting,
    /// This is the new version. It sets itself up without asking.
    Placing,
}

/// What came of asking for a new version with a click.
#[derive(Clone, Copy, PartialEq)]
enum Asked {
    Not,
    Waiting,
    Answered,
    Silent,
}

/// Carries news from a working thread to the window.
#[derive(Clone)]
struct Post {
    to: isize,
    queue: Arc<Mutex<Vec<News>>>,
}

impl Post {
    fn send(&self, n: News) {
        if let Ok(mut q) = self.queue.lock() {
            q.push(n);
        }
        let _ = unsafe { PostMessageW(HWND(self.to as _), WM_NEWS, WPARAM(0), LPARAM(0)) };
    }
}

struct Fonts {
    huge: Font,
    row: Font,
    button: Font,
    tag: Font,
    tag_right: Font,
    text: Font,
    small: Font,
    small_right: Font,
    icon: Font,
}

impl Fonts {
    fn new(g: &Gfx, s: f32) -> Result<Self> {
        Ok(Self {
            huge: g.font(Face::Head, 42.0 * s, 700, 3, Align::Left)?,
            row: g.font(Face::Head, 17.0 * s, 600, 3, Align::Left)?,
            button: g.font(Face::Head, 15.0 * s, 700, 3, Align::Center)?,
            tag: g.font(Face::Head, 11.0 * s, 600, 4, Align::Left)?,
            tag_right: g.font(Face::Head, 11.0 * s, 600, 4, Align::Right)?,
            text: g.paragraph(14.0 * s)?,
            small: g.font(Face::Body, 12.5 * s, 400, 5, Align::Left)?,
            small_right: g.font(Face::Body, 12.0 * s, 400, 5, Align::Right)?,
            icon: g.font(Face::Icons, 11.0 * s, 400, 5, Align::Center)?,
        })
    }
}

struct Win {
    hwnd: HWND,
    surf: Surface,
    font: Fonts,
    s: f32,
    page: Page,
    before: Page,
    /// The page the guide was opened from, and the part of it that shows.
    guide_from: Page,
    tab: usize,
    set: Settings,
    newer: Option<update::Version>,
    unanswered: bool,
    asked: Asked,
    updating: Updating,
    installed: bool,
    can_put_back: bool,
    plan: Option<Plan>,
    tidy: bool,
    /// Hide the desktop icons? And are they hidden now?
    hide: bool,
    hidden: bool,
    kinds: Vec<Kind>,
    scenes: Vec<Scene>,
    scene: usize,
    old_scene: usize,
    pal_from: Pal,
    pal: Ease,
    steps: Vec<(String, State)>,
    outcome: Outcome,
    /// An update is done: the version that was here before.
    updated: Option<update::Version>,
    /// What a page has to say: problems, or the result of the last click.
    notes: Vec<String>,
    notice: String,
    files_too: bool,
    busy: bool,
    closing: bool,
    post: Post,
    spots: Vec<(Rect, Id)>,
    mouse: (f32, f32),
    pressed: Option<Id>,
    focus: Option<Id>,
    /// Show the focus frame: only once somebody uses the keyboard.
    keyboard: bool,
    eases: HashMap<Id, Ease>,
    scroll: Ease,
    scroll_max: f32,
    moving: bool,
    tick: Instant,
}

const NOT_MOVING: &str = "STAYS ON THE DESKTOP";

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Win {
    fn new(g: &Gfx, hwnd: HWND, s: f32, page: Page) -> Result<Self> {
        let mut set = Settings::load();
        if page == Page::Setup {
            // shown switched on to those who have not chosen yet; it counts once they press the button
            set.updates.get_or_insert(true);
        }
        let scenes = scenes();
        let scene = scene_index(&scenes, &set.scene);
        set_colours(scenes[scene].pal);
        let installed = paths().is_installed();
        let kinds = set.kinds();
        let hidden = setup::icons_hidden();
        Ok(Self {
            hwnd,
            surf: Surface::new(g, hwnd, (SIZE.0 * s).round() as i32, (SIZE.1 * s).round() as i32)?,
            font: Fonts::new(g, s)?,
            s,
            page,
            before: page,
            guide_from: Page::Home,
            tab: 0,
            set,
            newer: update::news(),
            unanswered: update::unanswered(),
            asked: Asked::Not,
            updating: Updating::No,
            installed,
            can_put_back: !tidy::open_records(&setup::records()).is_empty(),
            plan: None,
            tidy: !installed,
            hide: !installed || hidden,
            hidden,
            kinds,
            scenes,
            scene,
            old_scene: scene,
            pal_from: colours(),
            pal: Ease::new(1.0, 0.16, 0.002),
            steps: vec![],
            outcome: Outcome::default(),
            updated: None,
            notes: vec![],
            notice: String::new(),
            files_too: false,
            busy: false,
            closing: false,
            post: Post { to: hwnd.0 as isize, queue: Arc::default() },
            spots: vec![],
            mouse: (-1.0, -1.0),
            pressed: None,
            focus: None,
            keyboard: false,
            eases: HashMap::new(),
            scroll: Ease::new(0.0, 0.07, 0.3),
            scroll_max: 0.0,
            moving: false,
            tick: Instant::now(),
        })
    }

    // ---- work in the background

    /// Run something that takes time. While it runs, nothing else can be started.
    fn work(&mut self, f: impl FnOnce(&Post) + Send + 'static) {
        self.busy = true;
        self.notice.clear();
        let post = self.post.clone();
        std::thread::spawn(move || shell::com(|| f(&post)));
    }

    fn scan(&mut self) {
        self.plan = None;
        let (post, saved) = (self.post.clone(), self.set.workspace.clone());
        std::thread::spawn(move || {
            shell::com(|| {
                let p = paths();
                let workspace = tidy::choose_workspace(&p.desktop, &saved);
                let plan = tidy::scan(&p.desktop, &tidy::Around::here(&workspace)).unwrap_or_else(|e| {
                    log::note(&format!("the desktop could not be read: {e}"));
                    Plan::default()
                });
                post.send(News::Scanned(plan));
            })
        });
    }

    /// Where the Workspace is, or will be.
    fn workspace(&self) -> PathBuf {
        tidy::choose_workspace(&paths().desktop, &self.set.workspace)
    }

    fn chosen(&self) -> usize {
        self.plan.as_ref().map_or(0, |p| p.items.iter().filter(|i| self.kinds.contains(&i.kind)).count())
    }

    fn set_up(&mut self) {
        let tidy = self.plan.clone().filter(|_| self.tidy && self.chosen() > 0).map(|p| (p, self.kinds.clone()));
        self.set.scene = self.scenes[self.scene].key.clone();
        let hide_icons = (self.set.bar && self.hide != self.hidden).then_some(self.hide);
        let choices = Choices { settings: self.set.clone(), tidy, hide_icons };
        self.steps = choices.steps().into_iter().map(|s| (s.label().into(), State::Working(0, 0))).collect();
        self.go(Page::Working);
        self.steps.iter_mut().skip(1).for_each(|s| s.1 = State::Waiting);
        self.work(move |post| {
            let r = setup::install(&choices, &mut |step, state| post.send(News::Step(step, state)));
            post.send(News::Installed(r));
        });
    }

    /// Somebody pressed Update: that is the one question, and it is answered.
    fn get_update(&mut self) {
        self.updating = Updating::Getting;
        self.steps = update::STEPS.iter().map(|s| (s.to_string(), State::Waiting)).collect();
        self.go(Page::Working);
        self.work(|post| {
            let r = update::get(&mut |step, state| post.send(News::Getting(step, state)));
            post.send(News::Got(r));
        });
    }

    fn tidy_now(&mut self) {
        let Some(plan) = self.plan.clone() else { return };
        let (kinds, workspace) = (self.kinds.clone(), self.set.workspace.clone());
        self.steps = vec![(Step::Tidy.label().into(), State::Working(0, 0))];
        self.go(Page::Working);
        self.work(move |post| {
            let mut tell = |a, b| post.send(News::Step(Step::Tidy, State::Working(a, b)));
            let r = tidy::make_workspace(&workspace)
                .and_then(|_| setup::tidy_now(&plan, &kinds, &workspace, &mut tell))
                .map_err(|e| e.to_string());
            post.send(News::Tidied(r));
        });
    }

    fn put_back(&mut self) {
        self.steps = vec![("Putting your files back".into(), State::Working(0, 0))];
        self.go(Page::Working);
        self.work(|post| {
            let mut tell = |a, b| post.send(News::Step(Step::Tidy, State::Working(a, b)));
            post.send(News::PutBack(setup::put_back(&mut tell).map(|r| r.map_err(|e| e.to_string()))));
        });
    }

    fn remove(&mut self) {
        let files_too = self.files_too;
        self.steps.clear();
        self.go(Page::Working);
        self.work(move |post| {
            let left = setup::uninstall(files_too, &mut |what| post.send(News::Tell(what.into())));
            post.send(News::Removed(left));
        });
    }

    fn news(&mut self) {
        let all = self.post.queue.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
        for n in all {
            match n {
                News::Scanned(p) => self.plan = Some(p),
                News::Step(step, state) => {
                    let at = self.steps.iter().position(|s| s.0 == step.label()).unwrap_or(0);
                    if let Some(s) = self.steps.get_mut(at) {
                        s.1 = state;
                    }
                }
                News::Getting(at, state) => {
                    if let Some(s) = self.steps.get_mut(at) {
                        s.1 = state;
                    }
                }
                // the window of the new version is there and goes on
                News::Got(Ok(true)) => unsafe { PostQuitMessage(0) },
                News::Got(Ok(false)) => {
                    self.finished();
                    self.go(Page::Home);
                    self.notice = "This is the latest version already.".into();
                }
                News::Got(Err(e)) => {
                    self.finished();
                    self.notes = vec![e];
                    self.go(Page::Failed);
                }
                News::Tell(what) => {
                    self.steps.iter_mut().for_each(|s| s.1 = State::Done);
                    self.steps.push((what, State::Working(0, 0)));
                }
                News::Installed(Ok(o)) => {
                    self.finished();
                    self.notes = o.notes.clone();
                    self.updated = o.from.filter(|v| news::since(Some(*v)).next().is_some());
                    self.outcome = o;
                    self.go(if self.updated.is_some() { Page::News } else { Page::Done });
                }
                News::Installed(Err(e)) => {
                    self.finished();
                    self.notes = vec![e];
                    self.go(Page::Failed);
                }
                News::Tidied(r) => {
                    self.finished();
                    self.go(Page::Home);
                    self.notice = match r {
                        Ok(r) if r.left.is_empty() => {
                            format!("{} moved into your Workspace.", plural(r.moved, "item", "items"))
                        }
                        Ok(r) => {
                            let stays = &r.left[0];
                            let more = match r.left.len() {
                                1 => String::new(),
                                n => format!(" (and {} more)", n - 1),
                            };
                            let moved = plural(r.moved, "item", "items");
                            format!("{moved} moved. \"{}\" stayed: {}{more}.", stays.name, stays.why)
                        }
                        Err(e) => format!("The desktop was not tidied: {e}"),
                    };
                    self.scan();
                }
                News::PutBack(r) => {
                    self.finished();
                    self.go(Page::Home);
                    self.notice = match r {
                        None => "There is nothing to put back.".into(),
                        Some(Ok(r)) if r.left.is_empty() => {
                            format!("{} back on your desktop.", plural(r.moved, "item is", "items are"))
                        }
                        Some(Ok(r)) => {
                            let (n, s) = (plural(r.moved, "item is", "items are"), &r.left[0]);
                            format!("{n} back. {} could not move, for example \"{}\": {}.", r.left.len(), s.name, s.why)
                        }
                        Some(Err(e)) => format!("Some files could not be put back: {e}"),
                    };
                    self.scan();
                }
                News::Removed(left) => {
                    self.finished();
                    self.notes = left;
                    self.go(Page::Gone);
                }
                News::Picture(Ok(key)) => {
                    self.finished();
                    self.scenes = scenes();
                    self.choose(scene_index(&self.scenes, &key));
                }
                News::Picture(Err(e)) => {
                    self.finished();
                    self.notice = format!("That picture can't be read: {e}");
                }
                News::Asked(ok) => {
                    self.asked = if ok { Asked::Answered } else { Asked::Silent };
                    (self.newer, self.unanswered) = (update::news(), update::unanswered());
                }
                News::Icons(ok) => {
                    self.finished();
                    if !ok {
                        self.notice = format!("Windows did not do that. {}", setup::ICONS_BY_HAND);
                    }
                }
                News::Switched(ok) => {
                    self.finished();
                    if !ok {
                        self.notice = "It did not start. The log file in %LOCALAPPDATA%\\Deskslab says why.".into();
                    }
                }
            }
        }
    }

    fn finished(&mut self) {
        self.busy = false;
        self.installed = paths().is_installed();
        self.can_put_back = !tidy::open_records(&setup::records()).is_empty();
        self.set = if self.installed { Settings::load() } else { self.set.clone() };
        if self.installed && self.page != Page::Setup {
            self.hidden = setup::icons_hidden();
            self.hide = self.hidden;
        }
        (self.newer, self.unanswered) = (update::news(), update::unanswered());
        if self.closing {
            unsafe { PostQuitMessage(0) };
        }
    }

    // ---- pages and choices

    fn go(&mut self, page: Page) {
        match page {
            Page::Files if self.page != Page::Guide => self.before = self.page,
            Page::Guide if self.page != Page::Guide => self.guide_from = self.page,
            _ => {}
        }
        self.page = page;
        self.notice.clear();
        if !matches!(page, Page::Working | Page::Done | Page::Failed | Page::Guide | Page::News) {
            self.updating = Updating::No;
        }
        if self.asked != Asked::Waiting {
            self.asked = Asked::Not; // an old answer says nothing about now
        }
        self.focus = None;
        self.scroll.snap(0.0);
        self.animate(true);
    }

    fn choose(&mut self, i: usize) {
        if i == self.scene || i >= self.scenes.len() {
            return;
        }
        self.old_scene = self.scene;
        self.scene = i;
        self.pal_from = colours();
        self.pal.snap(0.0);
        self.pal.to = 1.0;
        self.set.scene = self.scenes[i].key.clone();
        if self.page == Page::Home {
            let key = self.set.scene.clone();
            Settings::update(|s| s.scene = key);
            setup::changed(setup::WALL_CLASS);
            setup::changed(setup::BAR_CLASS);
        }
        self.animate(true);
    }

    fn click(&mut self, id: Id) {
        if self.busy {
            return;
        }
        let live = self.page == Page::Home;
        match id {
            Id::Bar | Id::Wall => {
                let (part, on) = match id {
                    Id::Bar => (setup::Part::Bar, &mut self.set.bar),
                    _ => (setup::Part::Wall, &mut self.set.wallpaper),
                };
                *on = !*on;
                let on = *on;
                if live {
                    self.work(move |post| post.send(News::Switched(setup::switch(part, on))));
                }
            }
            Id::Auto => {
                self.set.autostart = !self.set.autostart;
                if live {
                    let on = self.set.autostart;
                    Settings::update(|s| s.autostart = on);
                    if let Err(e) = setup::set_autostart(on) {
                        self.notice = format!("That did not work: {}", e.message());
                    }
                }
            }
            Id::Updates => {
                let on = !self.set.wants_updates();
                self.set.updates = Some(on);
                if live {
                    Settings::update(|s| s.updates = Some(on));
                    self.newer = update::news();
                    setup::changed(setup::BAR_CLASS);
                    std::thread::spawn(|| update::ask(update::When::Start));
                }
            }
            Id::Keep => {
                let on = !self.set.auto;
                if live {
                    // first what stays, then the switch: nothing that is there now may count as new
                    if let Err(e) = auto::switched(on) {
                        self.notice = format!("That did not work: {e}");
                        return;
                    }
                    Settings::update(|s| s.auto = on);
                    setup::changed(setup::BAR_CLASS);
                }
                self.set.auto = on;
            }
            Id::Icons if !self.hides() && !self.set.bar => {} // nothing would show what is on the desktop then
            Id::Icons => {
                self.hide = !self.hides();
                if live {
                    let show = !self.hide;
                    self.work(move |post| post.send(News::Icons(setup::show_icons(show))));
                }
            }
            Id::GetUpdate => self.get_update(),
            Id::UpdatePage => shell::browse(update::PAGE),
            Id::ToNews => self.go(Page::News),
            Id::AskNow => {
                self.asked = Asked::Waiting;
                let post = self.post.clone();
                std::thread::spawn(move || post.send(News::Asked(update::ask_now())));
            }
            Id::Pin => {
                self.set.pinned = !self.set.pinned;
                let on = self.set.pinned;
                Settings::update(|s| s.pinned = on);
                setup::changed(setup::BAR_CLASS);
            }
            Id::Tidy => self.tidy = !self.tidy,
            Id::FilesToo => self.files_too = !self.files_too,
            Id::Of(k) => {
                match self.kinds.iter().position(|x| *x == k) {
                    Some(i) => drop(self.kinds.remove(i)),
                    None => self.kinds.push(k),
                }
                let leave: Vec<Kind> = Kind::ALL.into_iter().filter(|k| !self.kinds.contains(k)).collect();
                self.set.leave = leave.clone();
                if self.installed {
                    Settings::update(|s| s.leave = leave);
                }
            }
            Id::Scene(i) => self.choose(i),
            Id::Add => {} // opens a dialog, so the window procedure does it
            Id::SeeFiles => self.go(Page::Files),
            Id::ToGuide => self.go(Page::Guide),
            Id::Tab(n) => {
                self.tab = n;
                self.scroll.snap(0.0);
            }
            Id::Place(n) => {
                let place = guide::tab(self.tab, &self.workspace()).into_iter().nth(n).and_then(|e| e.place);
                place.iter().for_each(|p| shell::open(p));
            }
            Id::Back => self.go(match self.page {
                Page::Files => self.before,
                Page::Guide => self.guide_from,
                _ => Page::Home,
            }),
            Id::SetUp => self.set_up(),
            Id::TidyNow => self.tidy_now(),
            Id::PutBack => self.put_back(),
            Id::OpenWorkspace => shell::open(&self.set.workspace),
            Id::Help => shell::browse(MANUAL),
            Id::ToRemove => self.go(Page::Remove),
            Id::Remove => self.remove(),
            Id::Close => unsafe { PostQuitMessage(0) },
        }
        self.animate(true);
    }

    fn add_picture(&mut self, from: PathBuf) {
        self.work(move |post| {
            let (w, h) = shell::screen();
            post.send(News::Picture(picture::import(&from, w as u32, h as u32).map_err(|e| e.message())));
        });
        self.notice = "Adding your picture...".into();
    }

    // ---- motion

    fn animate(&mut self, on: bool) {
        if on != self.moving {
            self.moving = on;
            self.tick = Instant::now();
            unsafe {
                if on {
                    SetTimer(self.hwnd, T_ANIM, 10, None);
                } else {
                    let _ = KillTimer(self.hwnd, T_ANIM);
                }
            }
        }
    }

    fn frame(&mut self, g: &Gfx) {
        let dt = self.tick.elapsed().as_secs_f32().clamp(0.001, 0.05);
        self.tick = Instant::now();
        let mut busy = self.scroll.step(dt);
        for e in self.eases.values_mut() {
            busy |= e.step(dt);
        }
        if self.pal.v < 1.0 {
            busy |= self.pal.step(dt);
            set_colours(mix(&self.pal_from, &self.scenes[self.scene].pal, self.pal.v));
        }
        if !busy {
            self.animate(false);
        }
        self.render(g);
    }

    /// 0 to 1, gliding after `on`.
    fn glide(&mut self, id: Id, on: bool) -> f32 {
        let to = on as u8 as f32;
        let e = self.eases.entry(id).or_insert(Ease::new(to, 0.055, 0.004));
        if e.to != to {
            e.to = to;
        }
        let (v, still) = (e.v, e.v == to);
        if !still {
            self.animate(true);
        }
        v
    }

    // ---- drawing, in page units

    fn r(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        rect(x0 * self.s, y0 * self.s, x1 * self.s, y1 * self.s)
    }

    fn spot(&mut self, r: Rect, id: Id) -> bool {
        self.spots.push((r, id));
        let hot = !self.busy && inside(&r, self.mouse.0, self.mouse.1);
        if self.keyboard && self.focus == Some(id) {
            let d = 3.0 * self.s;
            let f = rect(r.left - d, r.top - d, r.right + d, r.bottom + d);
            self.surf.stroke_poly(&slab(f, 0.0), accent(0.9), 1.5 * self.s);
        }
        hot
    }

    fn heading(&mut self, g: &Gfx, tag: &str, title: &str) {
        let (a, b) = (self.r(LEFT, 26.0, RIGHT, 42.0), self.r(LEFT - 2.0, 42.0, RIGHT, 94.0));
        self.surf.text(g, tag, &self.font.tag, a, accent(1.0), 2.4 * self.s);
        self.surf.text(g, title, &self.font.huge, b, paper(0.97), 0.3 * self.s);
    }

    /// A paragraph; returns where it ends.
    fn say(&mut self, g: &Gfx, y: f32, text: &str, a: f32) -> f32 {
        let h = g.height(text, &self.font.text, (RIGHT - LEFT) * self.s) / self.s;
        let r = self.r(LEFT, y, RIGHT, y + h + 4.0);
        self.surf.text(g, text, &self.font.text, r, paper(a), 0.0);
        y + h
    }

    fn switch(&mut self, g: &Gfx, y: f32, id: Id, on: bool, title: &str, about: &str) {
        self.switch_in(g, LEFT, RIGHT, y, id, on, title, about);
    }

    /// Two short ones side by side.
    fn start_and_updates(&mut self, g: &Gfx, y: f32) {
        let (auto, updates) = (self.set.autostart, self.set.wants_updates());
        let half = (LEFT + RIGHT) / 2.0;
        self.switch_in(g, LEFT, half - 8.0, y, Id::Auto, auto, "START WITH WINDOWS", "Ready when you sign in");
        let about = match updates && self.unanswered {
            true => "No answer from GitHub lately",
            false => "Asks GitHub for a newer version",
        };
        self.switch_in(g, half + 12.0, RIGHT, y, Id::Updates, updates, "UPDATE NOTICE", about);
    }

    /// Are the desktop icons hidden, or going to be? Not without the side bar, unless they already are.
    fn hides(&self) -> bool {
        self.hide && (self.set.bar || self.hidden)
    }

    /// Two that need the side bar.
    fn tidy_and_icons(&mut self, g: &Gfx, y: f32) {
        let (keep, hide, half) = (self.set.auto, self.hides(), (LEFT + RIGHT) / 2.0);
        let about = |text| if self.set.bar { text } else { "Needs the side bar" };
        let (a, b) = (about("Tidies new things after 10 minutes"), about("The side bar shows them instead"));
        self.switch_in(g, LEFT, half - 8.0, y, Id::Keep, keep, "KEEP IT TIDY", a);
        self.switch_in(g, half + 12.0, RIGHT, y, Id::Icons, hide, "HIDE DESKTOP ICONS", b);
    }

    /// The side bar, and something about as short next to it.
    fn bar_and(&mut self, g: &Gfx, y: f32, id: Id, on: bool, title: &str, about: &str) {
        let half = (LEFT + RIGHT) / 2.0;
        self.switch_in(g, LEFT, half - 8.0, y, Id::Bar, self.set.bar, "SIDE BAR", "Folders and search at the left");
        self.switch_in(g, half + 12.0, RIGHT, y, id, on, title, about);
    }

    #[allow(clippy::too_many_arguments)]
    fn switch_in(&mut self, g: &Gfx, x0: f32, x1: f32, y: f32, id: Id, on: bool, title: &str, about: &str) {
        let s = self.s;
        let hit = self.r(x0 - 10.0, y + 1.0, x1, y + 46.0); // rows are 46 apart at the closest
        let hot = self.spot(hit, id);
        let k = self.glide(id, on);
        if hot {
            self.surf.fill_poly(&slab(hit, 7.0 * s), ink2(1.0));
        }
        let (a, b) = (self.r(x0, y + 4.0, x1 - 64.0, y + 27.0), self.r(x0, y + 25.0, x1 - 64.0, y + 44.0));
        self.surf.text(g, title, &self.font.row, a, paper(0.95), 0.5 * s);
        self.surf.text(g, about, &self.font.small, b, paper(0.58), 0.0);
        let track = self.r(x1 - 58.0, y + 14.0, x1 - 12.0, y + 34.0);
        self.surf.fill_poly(&slab(track, 6.0 * s), if hot { ink(1.0) } else { ink2(1.0) });
        self.surf.fill_poly(&slab(track, 6.0 * s), accent(k));
        self.surf.stroke_poly(&slab(track, 6.0 * s), paper(0.35 * (1.0 - k)), s);
        let x = track.left + (4.0 + 20.0 * k) * s;
        let knob = rect(x, track.top + 4.0 * s, x + 18.0 * s, track.bottom - 4.0 * s);
        self.surf.fill_poly(&slab(knob, 3.6 * s), if k > 0.5 { ink(1.0) } else { paper(0.6) });
    }

    /// `strong` for the one thing the page is about.
    fn button(&mut self, g: &Gfx, x0: f32, x1: f32, y: f32, id: Id, label: &str, strong: bool, on: bool) {
        let s = self.s;
        let r = self.r(x0, y, x1, y + if strong { 46.0 } else { 38.0 });
        let hot = if on { self.spot(r, id) } else { false };
        let k = self.glide(id, hot && self.pressed != Some(id));
        if strong {
            let a = if on { 1.0 } else { 0.35 };
            let up = offset(r, -2.0 * s * k);
            self.surf.fill_poly(&slab(offset(r, 5.0 * s), 8.0 * s), ember(a));
            self.surf.fill_poly(&slab(up, 8.0 * s), ink(1.0));
            self.surf.fill_poly(&slab(up, 8.0 * s), accent(a));
            self.surf.fill_poly(&slab(up, 8.0 * s), paper(k));
            self.surf.text(g, label, &self.font.button, up, ink(1.0), 1.4 * s);
        } else {
            let a = if on { 1.0 } else { 0.3 };
            self.surf.fill_poly(&slab(r, 7.0 * s), ink2(a));
            self.surf.fill_poly(&slab(r, 7.0 * s), paper(k));
            self.surf.stroke_poly(&slab(r, 7.0 * s), paper(0.28 * a), s);
            let c = if k > 0.5 { ink(1.0) } else { paper(0.88 * a) };
            self.surf.text(g, label, &self.font.button, r, c, 0.9 * s);
        }
    }

    /// Small words that can be clicked.
    fn link(&mut self, g: &Gfx, x: f32, y: f32, id: Id, label: &str) -> f32 {
        let s = self.s;
        let w = g.width(label, &self.font.tag, 1.6 * s) / s;
        let r = self.r(x, y, x + w, y + 20.0);
        let hot = self.spot(r, id) || id == Id::GetUpdate; // news always stands out
        let wide = rect(r.left, r.top, r.right + 8.0 * s, r.bottom); // rounding must not cut the last letter
        self.surf.text(g, label, &self.font.tag, wide, if hot { accent(1.0) } else { paper(0.72) }, 1.6 * s);
        let y = r.bottom - 1.0 * s;
        self.surf.line(r.left, y, r.right - 1.6 * s, y, if hot { accent(1.0) } else { paper(0.3) }, s);
        x + w
    }

    /// The wallpapers to choose from. On the home page people can also add their own picture.
    fn tiles(&mut self, y: f32, on: bool) {
        let s = self.s;
        let own = self.page == Page::Home;
        let shown = self.scenes.len().min(if own { 29 } else { 20 });
        for i in 0..shown + own as usize {
            let (x, y) = (LEFT + (i % 10) as f32 * 54.5, y + (i / 10) as f32 * 41.0);
            let r = self.r(x, y, x + 49.5, y + 34.0);
            if i == shown {
                let hot = self.spot(r, Id::Add);
                let c = paper(if hot { 0.95 } else { 0.5 });
                self.surf.fill(r, ink2(1.0));
                self.surf.stroke_poly(&slab(r, 0.0), paper(if hot { 0.8 } else { 0.2 }), s);
                let (cx, cy, d) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0, 7.0 * s);
                self.surf.line(cx - d, cy, cx + d, cy, c, 1.8 * s);
                self.surf.line(cx, cy - d, cx, cy + d, c, 1.8 * s);
                continue;
            }
            let hot = self.spot(r, Id::Scene(i));
            let active = i == self.scene;
            if active {
                self.surf.fill(offset(r, 3.0 * s), accent(if on { 1.0 } else { 0.4 }));
            }
            let key = self.scenes[i].key.clone();
            let a = if !on {
                0.35
            } else if active || hot {
                1.0
            } else {
                0.78
            };
            self.surf.fill(r, ink(1.0));
            if !self.surf.picture(&key, r, a, || thumb(&key)) {
                self.surf.fill(r, ink2(1.0));
            }
            self.surf.stroke_poly(
                &slab(r, 0.0),
                paper(if active {
                    0.95
                } else if hot {
                    0.8
                } else {
                    0.2
                }),
                1.2 * s,
            );
        }
    }

    /// One switch per kind of thing on the desktop. Returns the height used.
    fn chips(&mut self, g: &Gfx, y0: f32, on: bool) -> f32 {
        let s = self.s;
        let Some(plan) = &self.plan else { return 0.0 };
        let kinds: Vec<(Kind, usize)> = Kind::ALL.into_iter().map(|k| (k, plan.count(k))).filter(|k| k.1 > 0).collect();
        let (mut x, mut y) = (LEFT, y0);
        for (kind, n) in kinds {
            let label = kind.label().to_uppercase();
            let w = g.width(&format!("{label}  {n}"), &self.font.tag, 1.0 * s) / s + 26.0;
            if x + w > RIGHT {
                (x, y) = (LEFT, y + 32.0);
            }
            let r = self.r(x, y, x + w, y + 26.0);
            let picked = self.kinds.contains(&kind) && on;
            let hot = on && self.spot(r, Id::Of(kind));
            self.surf.fill_poly(&slab(r, 5.0 * s), if picked { paper(0.92) } else { ink2(1.0) });
            self.surf.stroke_poly(&slab(r, 5.0 * s), if hot { accent(1.0) } else { paper(0.25) }, 1.2 * s);
            let at = rect(r.left + 13.0 * s, r.top, r.right, r.bottom);
            let c = if picked { ink(1.0) } else { paper(if on { 0.6 } else { 0.3 }) };
            self.surf.text(g, &format!("{label}  {n}"), &self.font.tag, at, c, 1.0 * s);
            x += w + 7.0;
        }
        y + 26.0 - y0
    }

    fn render(&mut self, g: &Gfx) {
        self.spots.clear();
        self.surf.begin(ink(1.0));
        let whole = self.r(0.0, 0.0, SIZE.0, SIZE.1);
        halftone(&self.surf, whole, self.s * 1.3);
        self.art(g);
        match self.page {
            Page::Setup => self.setup_page(g),
            Page::Files => self.files_page(g),
            Page::Working => self.working_page(g),
            Page::Done => self.done_page(g),
            Page::Home => self.home_page(g),
            Page::Remove => self.remove_page(g),
            Page::Guide => self.guide_page(g),
            Page::News => self.news_page(g),
            Page::Gone => self.gone_page(g),
            Page::Failed => self.failed_page(g),
        }
        self.surf.end_window();
    }

    /// The wallpaper on the left, in the frame of the side bar.
    fn art(&mut self, g: &Gfx) {
        let s = self.s;
        let r = self.r(28.0, 26.0, 348.0, 588.0);
        let cut = 22.0 * s;
        self.surf.fill_poly(&shift(chamfered(r, cut, 0.0), 8.0 * s), ember(1.0));
        self.surf.fill_poly(&chamfered(r, cut, 0.0), ink(1.0));
        let pic = rect(r.left, r.top, r.right, r.bottom);
        for (i, a) in [(self.old_scene, 1.0), (self.scene, self.pal.v)] {
            if a > 0.0 && (i != self.scene || a == self.pal.v) {
                let key = self.scenes[i.min(self.scenes.len() - 1)].key.clone();
                self.surf.picture(&format!("cover {key}"), pic, a, || cover(&key));
            }
        }
        // cut the corners of the picture: the page shows top right, the hard shadow's colour is never under it
        let d = cut;
        self.surf.fill_poly(&[(r.right - d, r.top - s), (r.right + s, r.top - s), (r.right + s, r.top + d)], ink(1.0));
        self.surf
            .fill_poly(&[(r.left - s, r.bottom - d), (r.left - s, r.bottom + s), (r.left + d, r.bottom + s)], ink(1.0));
        let o = 8.0 * s;
        if o < d {
            // the shadow peeks out along both cuts, as it does around the side bar
            self.surf.fill_poly(
                &[
                    (r.right - d + o, r.top + o),
                    (r.right, r.top + d),
                    (r.right + s, r.top + d + s),
                    (r.right + s, r.top + d),
                ],
                ember(1.0),
            );
        }
        self.surf.stroke_poly(&chamfered(r, cut, 5.0 * s), paper(0.9), 1.4 * s);
        let name = self.r(46.0, 520.0, 190.0, 562.0);
        self.surf.fill_poly(&slab(offset(name, 4.0 * s), 8.0 * s), accent(1.0));
        self.surf.fill_poly(&slab(name, 8.0 * s), ink(1.0));
        let at = rect(name.left + 20.0 * s, name.top, name.right, name.bottom);
        self.surf.text(g, "DESKSLAB", &self.font.row, at, paper(1.0), 3.0 * s);
    }

    fn setup_page(&mut self, g: &Gfx) {
        let (tag, title) = if self.installed {
            (concat!("VERSION ", env!("CARGO_PKG_VERSION")), "UPDATE DESKSLAB")
        } else {
            (concat!("VERSION ", env!("CARGO_PKG_VERSION")), "SET UP DESKSLAB")
        };
        self.heading(g, tag, title);
        let wall = self.set.wallpaper;
        self.bar_and(g, 100.0, Id::Wall, wall, "LIVE WALLPAPER", "Rests when it is covered");
        self.tiles(154.0, wall);
        self.start_and_updates(g, 244.0);
        let (total, n) = (self.plan.as_ref().map(|p| p.items.len()), self.chosen());
        let (on, about) = match total {
            None => (false, "Looking at your desktop...".to_string()),
            Some(0) => (false, "Your desktop is already tidy".to_string()),
            Some(n) if !self.tidy => (false, format!("{} where they are", plural(n, "item stays", "items stay"))),
            Some(_) => (true, format!("{} into {}", plural(n, "item moves", "items move"), short(&self.workspace()))),
        };
        self.switch(g, 292.0, Id::Tidy, self.tidy && total != Some(0), "TIDY MY DESKTOP", &about);
        self.tidy_and_icons(g, 340.0);
        let (mut x, mut y) = (LEFT, 402.0);
        if total.unwrap_or(0) > 0 {
            y = 394.0 + self.chips(g, 394.0, on) + 8.0;
            x = self.link(g, x, y, Id::SeeFiles, "SEE EVERY FILE") + 26.0;
        }
        self.link(g, x, y, Id::ToGuide, "HOW IT WORKS");
        let line = self.r(LEFT, 508.0, RIGHT, 509.0);
        self.surf.fill(line, paper(0.14));
        let (a, b) = (self.r(LEFT, 526.0, 738.0, 546.0), self.r(LEFT, 545.0, 738.0, 565.0));
        let (first, second) = (
            "Nothing is deleted, and one click puts every file back.",
            "Free software without warranty: use it at your own risk.",
        );
        self.surf.text(g, first, &self.font.small, a, paper(0.85), 0.0);
        self.surf.text(g, second, &self.font.small, b, paper(0.55), 0.0);
        let ready = self.plan.is_some() || !self.tidy;
        let label = if self.installed { "UPDATE" } else { "SET UP" };
        self.button(g, 748.0, 922.0, 522.0, Id::SetUp, label, true, ready);
    }

    fn files_page(&mut self, g: &Gfx) {
        let s = self.s;
        let from_setup = self.before == Page::Setup;
        self.heading(g, "YOUR DESKTOP", if from_setup { "WHAT WILL MOVE" } else { "TIDY THE DESKTOP" });
        let h = self.chips(g, 104.0, true);
        let top = 104.0 + h + 14.0;
        let area = self.r(LEFT - 8.0, top, RIGHT, 500.0);
        // (text, right side, is a heading)
        let mut lines: Vec<(String, String, bool)> = vec![];
        if let Some(p) = &self.plan {
            for k in Kind::ALL.into_iter().filter(|k| p.count(*k) > 0) {
                let picked = self.kinds.contains(&k);
                let to = if picked { format!("TO {}", k.folder().to_uppercase()) } else { "NOT CHOSEN".into() };
                lines.push((k.label().to_uppercase(), to, true));
                let folder = if picked { k.folder().to_string() } else { "stays".into() };
                lines.extend(p.items.iter().filter(|i| i.kind == k).map(|i| (i.name.clone(), folder.clone(), false)));
            }
            if !p.stays.is_empty() {
                lines.push((NOT_MOVING.into(), "WHY".into(), true));
                lines.extend(p.stays.iter().map(|x| (x.name.clone(), x.why.clone(), false)));
            }
            if p.items.is_empty() && p.stays.is_empty() {
                lines.push(("Your desktop is empty. Nothing to do.".into(), String::new(), false));
            }
        } else {
            lines.push(("Looking at your desktop...".into(), String::new(), false));
        }
        let height: f32 = lines.iter().map(|l| if l.2 { 34.0 } else { 25.0 }).sum::<f32>() * s;
        self.surf.clip(area);
        let mut y = area.top - self.scroll.v;
        for (a, b, head) in &lines {
            let h = if *head { 34.0 } else { 25.0 } * s;
            if y + h > area.top && y < area.bottom {
                let r = rect(area.left + 8.0 * s, y, area.right - 16.0 * s, y + h);
                if *head {
                    let t = rect(r.left, r.top + 8.0 * s, r.right, r.bottom);
                    self.surf.text(g, a, &self.font.tag, t, accent(1.0), 1.8 * s);
                    self.surf.text(g, b, &self.font.tag_right, t, paper(0.5), 1.4 * s);
                    self.surf.fill(rect(r.left, r.bottom - s, r.right, r.bottom), paper(0.14));
                } else {
                    let split = r.left + (r.right - r.left) * 0.52;
                    let (l, w) =
                        (rect(r.left, r.top, split - 8.0 * s, r.bottom), rect(split, r.top, r.right, r.bottom));
                    self.surf.text(g, a, &self.font.small, l, paper(0.88), 0.0);
                    self.surf.text(g, b, &self.font.small_right, w, paper(0.5), 0.0);
                }
            }
            y += h;
        }
        self.surf.unclip();
        self.scroll_bar(area, height);
        self.surf.fill(self.r(LEFT, 508.0, RIGHT, 509.0), paper(0.14));
        let n = self.chosen();
        if from_setup {
            self.button(g, 748.0, 922.0, 522.0, Id::Back, "BACK", true, true);
        } else {
            self.button(g, LEFT, LEFT + 110.0, 526.0, Id::Back, "BACK", false, true);
            self.button(
                g,
                700.0,
                922.0,
                522.0,
                Id::TidyNow,
                &format!("MOVE {}", plural(n, "ITEM", "ITEMS")),
                true,
                n > 0,
            );
        }
    }

    fn working_page(&mut self, g: &Gfx) {
        let s = self.s;
        self.heading(g, "ONE MOMENT", if self.updating == Updating::No { "WORKING" } else { "UPDATING" });
        if self.updating == Updating::Getting {
            let at = self.r(LEFT, 534.0, RIGHT, 556.0);
            let text = "The rest happens by itself. Closing this window stops it, and nothing changes.";
            self.surf.text(g, text, &self.font.small, at, paper(0.6), 0.0);
        }
        let steps = std::mem::take(&mut self.steps);
        for (i, (label, state)) in steps.iter().enumerate() {
            let y = 122.0 + i as f32 * 40.0;
            let mark = self.r(LEFT + 2.0, y + 9.0, LEFT + 26.0, y + 23.0);
            let shape = slab(mark, 5.0 * s);
            let (a, right) = match state {
                State::Waiting => (0.35, String::new()),
                State::Working(n, of) if *of > 0 => (1.0, format!("{n} OF {of}")),
                State::Working(..) => (1.0, String::new()),
                State::Megabytes(n, of) => (1.0, format!("{n} OF {of} MB")),
                State::Done => (0.8, "DONE".into()),
                State::Skipped => (0.8, "SKIPPED".into()),
            };
            match state {
                State::Done => {
                    self.surf.fill_poly(&shape, accent(1.0));
                    self.surf.text(g, "\u{E73E}", &self.font.icon, mark, ink(1.0), 0.0);
                }
                State::Working(n, of) | State::Megabytes(n, of) => {
                    self.surf.stroke_poly(&shape, accent(1.0), 1.4 * s);
                    let k = if *of > 0 { *n as f32 / *of as f32 } else { 0.45 };
                    let part =
                        rect(mark.left, mark.top, mark.left + (mark.right - mark.left) * k.max(0.3), mark.bottom);
                    self.surf.fill_poly(&slab(part, 5.0 * s), accent(0.8));
                }
                _ => self.surf.stroke_poly(&shape, paper(0.35), 1.2 * s),
            }
            let r = self.r(LEFT + 44.0, y, RIGHT, y + 32.0);
            self.surf.text(g, &label.to_uppercase(), &self.font.row, r, paper(a), 0.4 * s);
            self.surf.text(g, &right, &self.font.tag_right, r, paper(0.5 * a), 1.4 * s);
        }
        self.steps = steps;
    }

    fn done_page(&mut self, g: &Gfx) {
        self.heading(g, "ALL SET", "DESKSLAB IS READY");
        let mut y = 112.0;
        if self.set.bar {
            y = self.say(g, y, "Push the mouse against the left edge of the screen to open the side bar. It has your folders, search and the wallpapers.", 0.88) + 12.0;
        }
        if self.hides() {
            y = self.say(g, y, "The desktop icons are hidden. Everything is under Desktop in the side bar, and a dot shows what is new. To have them back, right-click the top of the side bar.", 0.88) + 12.0;
        }
        if self.outcome.report.moved > 0 {
            let n = plural(self.outcome.report.moved, "item is", "items are");
            y = self.say(g, y, &format!("{n} now in {}", self.outcome.workspace.display()), 0.88) + 12.0;
        }
        if !self.outcome.report.left.is_empty() {
            let l = &self.outcome.report.left;
            let text = format!("{} stayed on the desktop. \"{}\": {}.", l.len(), l[0].name, l[0].why);
            y = self.say(g, y, &text, 0.6) + 12.0;
        }
        for n in self.notes.clone().iter().take(4) {
            y = self.say(g, y, n, 0.6) + 8.0;
        }
        let bw = 172.0;
        self.button(g, LEFT, LEFT + bw, 462.0, Id::OpenWorkspace, "OPEN WORKSPACE", false, true);
        if self.can_put_back {
            self.button(g, LEFT + bw + 10.0, LEFT + bw + 214.0, 462.0, Id::PutBack, "PUT MY DESKTOP BACK", false, true);
        }
        self.button(g, RIGHT - 144.0, RIGHT, 462.0, Id::ToGuide, "HOW TO USE IT", false, true);
        self.surf.fill(self.r(LEFT, 508.0, RIGHT, 509.0), paper(0.14));
        let a = self.r(LEFT, 534.0, 720.0, 556.0);
        self.surf.text(
            g,
            "Open Deskslab from the Start menu to change any of this.",
            &self.font.small,
            a,
            paper(0.6),
            0.0,
        );
        if !std::env::current_exe().is_ok_and(|e| crate::paths::same(&e, &paths().installed_exe())) {
            let b = self.r(LEFT, 553.0, 720.0, 573.0);
            self.surf.text(g, "You can delete the downloaded file now.", &self.font.small, b, paper(0.6), 0.0);
        }
        self.button(g, 748.0, 922.0, 522.0, Id::Close, "CLOSE", true, true);
    }

    fn home_page(&mut self, g: &Gfx) {
        self.heading(g, concat!("VERSION ", env!("CARGO_PKG_VERSION")), "YOUR DESKTOP");
        let updates = self.set.wants_updates();
        let (id, label) = match (self.newer, self.asked) {
            (Some(v), _) => (Some(Id::GetUpdate), format!("UPDATE NOW TO {v}")),
            _ if !updates => (None, String::new()), // switched off means that it never goes online
            (_, Asked::Not) => (Some(Id::AskNow), "CHECK FOR UPDATES NOW".into()),
            (_, Asked::Waiting) => (None, "ASKING GITHUB...".into()),
            (_, Asked::Answered) => (Some(Id::AskNow), "THIS IS THE LATEST VERSION".into()),
            (_, Asked::Silent) => (Some(Id::AskNow), "NO ANSWER, TRY AGAIN".into()),
        };
        let x = RIGHT - 12.0 - g.width(&label, &self.font.tag, 1.6 * self.s) / self.s;
        if let Some(id) = id {
            self.link(g, x, 24.0, id, &label);
        } else {
            let r = self.r(x, 24.0, RIGHT, 44.0);
            self.surf.text(g, &label, &self.font.tag, r, paper(0.5), 1.6 * self.s);
        }
        self.bar_and(g, 100.0, Id::Pin, self.set.pinned, "KEEP IT VISIBLE", "Otherwise it slides away");
        self.tidy_and_icons(g, 146.0);
        self.start_and_updates(g, 192.0);
        let wall = self.set.wallpaper;
        self.switch(g, 238.0, Id::Wall, wall, "LIVE WALLPAPER", "Moves only while you can see the desktop");
        self.tiles(290.0, wall);
        let text = if self.notice.is_empty() {
            match self.plan.as_ref().map(|_| self.chosen()) {
                None => "Looking at your desktop...".into(),
                Some(0) => "Your desktop is tidy.".into(),
                Some(n) => format!("{} on your desktop could move into the Workspace.", plural(n, "item", "items")),
            }
        } else {
            self.notice.clone()
        };
        let r = self.r(LEFT, 430.0, RIGHT, 460.0);
        self.surf.text(g, &text, &self.font.text, r, paper(0.75), 0.0);
        let on = !self.busy;
        self.button(g, LEFT, LEFT + 170.0, 462.0, Id::SeeFiles, "TIDY THE DESKTOP", false, on);
        self.button(g, LEFT + 180.0, LEFT + 350.0, 462.0, Id::PutBack, "PUT IT BACK", false, on && self.can_put_back);
        self.button(g, LEFT + 360.0, RIGHT, 462.0, Id::OpenWorkspace, "OPEN WORKSPACE", false, on);
        self.surf.fill(self.r(LEFT, 516.0, RIGHT, 517.0), paper(0.14));
        let x = self.link(g, LEFT, 536.0, Id::ToGuide, "HOW IT WORKS");
        let x = self.link(g, x + 20.0, 536.0, Id::ToNews, "WHAT'S NEW");
        self.link(g, x + 20.0, 536.0, Id::ToRemove, "REMOVE DESKSLAB");
        self.button(g, 748.0, 922.0, 526.0, Id::Close, "CLOSE", true, true);
    }

    fn remove_page(&mut self, g: &Gfx) {
        self.heading(g, "UNINSTALL", "REMOVE DESKSLAB");
        let y = self.say(g, 112.0, "The side bar, the live wallpaper, the settings and the program itself will be removed. Your old desktop picture comes back, and so do the desktop icons if Deskslab has hidden them.", 0.88);
        let text = format!("Your Workspace and everything in it stay: {}", short(&self.set.workspace));
        let y = self.say(g, y + 12.0, &text, 0.88);
        if self.can_put_back {
            let about = "Moves tidied files from the Workspace to where they were";
            self.switch(g, y + 20.0, Id::FilesToo, self.files_too, "PUT MY FILES BACK FIRST", about);
        }
        self.surf.fill(self.r(LEFT, 508.0, RIGHT, 509.0), paper(0.14));
        self.button(g, LEFT, LEFT + 110.0, 526.0, Id::Back, "CANCEL", false, true);
        self.button(g, 748.0, 922.0, 522.0, Id::Remove, "REMOVE", true, true);
    }

    fn guide_page(&mut self, g: &Gfx) {
        let s = self.s;
        self.heading(g, "GUIDE", "HOW IT WORKS");
        let mut x = LEFT;
        for (i, label) in guide::TABS.into_iter().enumerate() {
            let w = g.width(label, &self.font.tag, 1.4 * s) / s + 30.0;
            let r = self.r(x, 104.0, x + w, 132.0);
            let (hot, on) = (self.spot(r, Id::Tab(i)), self.tab == i);
            self.surf.fill_poly(&slab(r, 5.0 * s), if on { accent(1.0) } else { ink2(1.0) });
            self.surf.stroke_poly(&slab(r, 5.0 * s), if hot || on { accent(1.0) } else { paper(0.25) }, 1.2 * s);
            let at = rect(r.left + 15.0 * s, r.top, r.right + 8.0 * s, r.bottom);
            self.surf.text(g, label, &self.font.tag, at, if on { ink(1.0) } else { paper(0.8) }, 1.4 * s);
            x += w + 7.0;
        }
        let area = self.r(LEFT - 8.0, 146.0, RIGHT, 500.0);
        let (left, right) = (area.left + 8.0 * s, area.right - 18.0 * s);
        let entries = guide::tab(self.tab, &self.workspace());
        self.surf.clip(area);
        let mut y = area.top - self.scroll.v;
        for (i, e) in entries.iter().enumerate() {
            let text_h = g.height(&e.text, &self.font.text, right - left);
            let path_h = if e.place.is_some() { 21.0 * s } else { 0.0 };
            let h = 25.0 * s + path_h + text_h + 15.0 * s;
            if y + h > area.top && y < area.bottom {
                let head = rect(left, y, right, y + 25.0 * s);
                self.surf.text(g, &e.title, &self.font.row, head, paper(0.95), 0.5 * s);
                if let Some(p) = &e.place {
                    let line = rect(left, y + 24.0 * s, right, y + 45.0 * s);
                    let c = if p.exists() {
                        // only the part that shows can be clicked
                        let seen = rect(left, y.max(area.top), right, line.bottom.min(area.bottom));
                        let hot = seen.bottom > seen.top && self.spot(seen, Id::Place(i));
                        self.surf.text(
                            g,
                            "\u{E8A7}",
                            &self.font.icon,
                            rect(right - 20.0 * s, line.top, right, line.bottom),
                            accent(1.0),
                            0.0,
                        );
                        if hot {
                            paper(1.0)
                        } else {
                            accent(1.0)
                        }
                    } else {
                        paper(0.5) // not there yet: nothing to open
                    };
                    let line = rect(line.left, line.top, line.right - 26.0 * s, line.bottom);
                    self.surf.text(g, &p.display().to_string(), &self.font.small, line, c, 0.0);
                }
                let body = rect(left, y + 25.0 * s + path_h, right, y + h);
                self.surf.text(g, &e.text, &self.font.text, body, paper(0.66), 0.0);
            }
            y += h;
        }
        self.surf.unclip();
        self.scroll_bar(area, y - (area.top - self.scroll.v) - 15.0 * s);
        self.surf.fill(self.r(LEFT, 508.0, RIGHT, 509.0), paper(0.14));
        self.link(g, LEFT, 536.0, Id::Help, "FULL MANUAL");
        self.button(g, 748.0, 922.0, 522.0, Id::Back, "BACK", true, true);
    }

    /// What has changed: since the version that was here before, or in all versions.
    fn news_page(&mut self, g: &Gfx) {
        let s = self.s;
        let tag =
            if self.updated.is_some() { "UPDATE FINISHED" } else { concat!("VERSION ", env!("CARGO_PKG_VERSION")) };
        self.heading(g, tag, "WHAT'S NEW");
        let area = self.r(LEFT - 8.0, 104.0, RIGHT, 500.0);
        let (left, right) = (area.left + 8.0 * s, area.right - 18.0 * s);
        self.surf.clip(area);
        let mut y = area.top - self.scroll.v;
        let seen = |y: f32, h: f32| y + h > area.top && y < area.bottom;
        if let Some(from) = self.updated {
            let done = format!("Updated from {from}. Your settings, Workspace and desktop are as you left them.");
            let all: Vec<String> = [done].into_iter().chain(self.notes.iter().take(4).cloned()).collect();
            for text in &all {
                let h = g.height(text, &self.font.text, right - left);
                self.surf.text(g, text, &self.font.text, rect(left, y, right, y + h + 4.0 * s), paper(0.88), 0.0);
                y += h + 14.0 * s;
            }
        }
        let releases: Vec<_> = news::since(self.updated).collect();
        for r in &releases {
            if releases.len() > 1 {
                let line = rect(left, y, right, y + 20.0 * s);
                self.surf.text(g, &format!("VERSION {}", r.version), &self.font.tag, line, accent(1.0), 2.0 * s);
                y += 28.0 * s;
            }
            for f in r.features {
                let (w, h) = (200.0 * s, 125.0 * s);
                let x = left + w + 18.0 * s;
                let text = g.height(f.text, &self.font.text, right - x);
                let row = h.max(28.0 * s + text);
                if seen(y, row) {
                    let at = rect(left, y, left + w, y + h);
                    self.surf.fill(offset(at, 4.0 * s), ember(1.0));
                    let (name, bytes) = f.picture;
                    if !self.surf.picture(name, at, 1.0, || crate::wall::image::read_bytes(bytes, None).ok()) {
                        self.surf.fill(at, ink2(1.0));
                    }
                    self.surf.stroke_poly(&slab(at, 0.0), paper(0.35), 1.2 * s);
                    let head = rect(x, y - 3.0 * s, right, y + 23.0 * s);
                    self.surf.text(g, f.title, &self.font.row, head, paper(0.95), 0.5 * s);
                    let body = rect(x, y + 26.0 * s, right, y + 30.0 * s + text);
                    self.surf.text(g, f.text, &self.font.text, body, paper(0.72), 0.0);
                }
                y += row + 22.0 * s;
            }
            if !r.features.is_empty() && !r.fixes.is_empty() {
                let line = rect(left, y - 2.0 * s, right, y + 18.0 * s);
                self.surf.text(g, "ALSO", &self.font.tag, line, paper(0.55), 2.0 * s);
                y += 24.0 * s;
            }
            for text in r.fixes {
                let x = left + 18.0 * s;
                let h = g.height(text, &self.font.text, right - x);
                if seen(y, h) {
                    self.surf
                        .fill_poly(&slab(rect(left, y + 6.0 * s, left + 9.0 * s, y + 13.0 * s), 2.0 * s), accent(1.0));
                    self.surf.text(g, text, &self.font.text, rect(x, y, right, y + h + 4.0 * s), paper(0.8), 0.0);
                }
                y += h + 9.0 * s;
            }
            y += 18.0 * s;
        }
        self.surf.unclip();
        self.scroll_bar(area, y - (area.top - self.scroll.v) - 18.0 * s);
        self.surf.fill(self.r(LEFT, 508.0, RIGHT, 509.0), paper(0.14));
        let x = self.link(g, LEFT, 536.0, Id::ToGuide, "HOW IT WORKS");
        self.link(g, x + 26.0, 536.0, Id::UpdatePage, "ALL THE DETAILS");
        let (id, label) = if self.updated.is_some() { (Id::Close, "CLOSE") } else { (Id::Back, "BACK") };
        self.button(g, 748.0, 922.0, 522.0, id, label, true, true);
    }

    /// Note how far a list of this height can scroll, and draw the bar for it.
    fn scroll_bar(&mut self, area: Rect, height: f32) {
        let track = area.bottom - area.top;
        self.scroll_max = (height - track).max(0.0);
        self.scroll.to = self.scroll.to.clamp(0.0, self.scroll_max);
        self.scroll.v = self.scroll.v.clamp(0.0, self.scroll_max);
        if self.scroll_max > 0.0 {
            let size = (track * track / height).max(28.0 * self.s);
            let y = area.top + (track - size) * self.scroll.v / self.scroll_max;
            self.surf.fill(rect(area.right - 5.0 * self.s, y, area.right - 2.0 * self.s, y + size), paper(0.4));
        }
    }

    fn gone_page(&mut self, g: &Gfx) {
        self.heading(g, "DONE", "DESKSLAB IS REMOVED");
        let mut y = 112.0;
        if self.notes.is_empty() {
            let text = "Everything it added is gone. Your Workspace is still there, with your files in it.";
            self.say(g, y, text, 0.88);
        } else {
            y = self.say(g, y, "It is removed, except for this:", 0.88) + 10.0;
            for n in self.notes.clone().iter().take(8) {
                y = self.say(g, y, n, 0.62) + 8.0;
            }
        }
        self.button(g, 748.0, 922.0, 522.0, Id::Close, "CLOSE", true, true);
    }

    fn failed_page(&mut self, g: &Gfx) {
        let getting = self.updating == Updating::Getting;
        self.heading(g, if getting { "UPDATE STOPPED" } else { "SETUP STOPPED" }, "THAT DID NOT WORK");
        let mut y = 112.0;
        for n in self.notes.clone() {
            y = self.say(g, y, &n, 0.88) + 10.0;
        }
        let (text, again) = match getting {
            true => (
                "Nothing has changed: the version you have goes on as before. If it keeps happening, you can get the new one from the download page.",
                Id::GetUpdate,
            ),
            false => {
                ("You can try again; nothing is lost. If it keeps happening, the manual lists what may help.", Id::SetUp)
            }
        };
        self.say(g, y + 4.0, text, 0.62);
        let x = self.link(g, LEFT, 536.0, Id::Help, "MANUAL");
        if getting {
            self.link(g, x + 26.0, 536.0, Id::UpdatePage, "DOWNLOAD PAGE");
        }
        self.button(g, 580.0, 728.0, 526.0, again, "TRY AGAIN", false, true);
        self.button(g, 748.0, 922.0, 522.0, Id::Close, "CLOSE", true, true);
    }

    // ---- mouse and keyboard

    fn at(&self, x: f32, y: f32) -> Option<Id> {
        self.spots.iter().rev().find(|(r, _)| inside(r, x, y)).map(|s| s.1)
    }

    fn tab(&mut self, back: bool) {
        let n = self.spots.len();
        if n == 0 {
            return;
        }
        let now = self.focus.and_then(|f| self.spots.iter().position(|s| s.1 == f));
        let next = match now {
            Some(i) => (i + if back { n - 1 } else { 1 }) % n,
            None if back => n - 1,
            None => 0,
        };
        self.focus = Some(self.spots[next].1);
        self.keyboard = true;
    }

    /// What Enter does when nothing has the focus.
    fn main_button(&self) -> Option<Id> {
        let wanted = match self.page {
            Page::Setup => Id::SetUp,
            Page::Files if self.before == Page::Setup => Id::Back,
            Page::News if self.updated.is_some() => Id::Close,
            Page::Guide | Page::News => Id::Back,
            Page::Done | Page::Gone | Page::Failed => Id::Close,
            _ => return None, // moving files or removing needs a click, or Tab and Enter
        };
        self.spots.iter().any(|s| s.1 == wanted).then_some(wanted)
    }

    /// A click for the window procedure to carry out, once this is no longer borrowed.
    fn key(&mut self, vk: VIRTUAL_KEY, shift: bool) -> Option<Id> {
        match vk {
            VK_TAB => self.tab(shift),
            VK_RETURN | VK_SPACE => {
                let known = self.focus.filter(|f| self.spots.iter().any(|s| s.1 == *f));
                return known.or(self.main_button().filter(|_| vk == VK_RETURN));
            }
            VK_ESCAPE => match self.page {
                Page::News if self.updated.is_some() => return Some(Id::Close),
                Page::Files | Page::Remove | Page::Guide | Page::News => return Some(Id::Back),
                Page::Working => {}
                _ => return Some(Id::Close),
            },
            VK_DOWN | VK_UP | VK_NEXT | VK_PRIOR => {
                let step = if matches!(vk, VK_DOWN | VK_UP) { 50.0 } else { 300.0 } * self.s;
                self.wheel(if matches!(vk, VK_DOWN | VK_NEXT) { step } else { -step });
            }
            _ => {}
        }
        self.animate(true);
        None
    }

    fn wheel(&mut self, by: f32) {
        if matches!(self.page, Page::Files | Page::Guide | Page::News) {
            self.scroll.to = (self.scroll.to + by).clamp(0.0, self.scroll_max);
            self.animate(true);
        }
    }

    /// The window moved to a screen with another scaling.
    fn rescale(&mut self, g: &Gfx, s: f32) -> Result<()> {
        self.surf = Surface::new(g, self.hwnd, (SIZE.0 * s).round() as i32, (SIZE.1 * s).round() as i32)?;
        self.font = Fonts::new(g, s)?;
        self.s = s;
        Ok(())
    }
}

// ------------------------------------------------------------------ the window itself

struct App {
    g: Gfx,
    win: Win,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);

/// Scaling for a screen, smaller when the page would not fit on it.
fn fit(dpi: u32, work: RECT) -> f32 {
    let mut frame = RECT::default();
    let _ = unsafe { AdjustWindowRectExForDpi(&mut frame, STYLE, false, WINDOW_EX_STYLE(0), dpi) };
    let (fw, fh) = (frame.right - frame.left, frame.bottom - frame.top);
    let w = (work.right - work.left - fw - 16) as f32 / SIZE.0;
    let h = (work.bottom - work.top - fh - 16) as f32 / SIZE.1;
    (dpi as f32 / 96.0).min(w).min(h).max(0.5)
}

fn outer(s: f32, dpi: u32) -> (i32, i32) {
    let mut r = RECT { left: 0, top: 0, right: (SIZE.0 * s).round() as i32, bottom: (SIZE.1 * s).round() as i32 };
    let _ = unsafe { AdjustWindowRectExForDpi(&mut r, STYLE, false, WINDOW_EX_STYLE(0), dpi) };
    (r.right - r.left, r.bottom - r.top)
}

fn work_of(h: HWND) -> RECT {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let ok = unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut m) };
    if ok.as_bool() {
        m.rcWork
    } else {
        shell::work_area()
    }
}

/// Carry out a click. Dialogs have a message loop of their own, so nothing may be borrowed while one is open.
fn do_click(h: HWND, id: Id) {
    if id == Id::Add {
        if with(|a| a.win.busy) == Some(false) {
            if let Some(p) = shell::pick_picture(h) {
                with(|a| a.win.add_picture(p));
            }
        }
    } else {
        with(|a| a.win.click(id));
    }
    with(|a| a.win.render(&a.g));
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = (lp.0 as i16 as f32, (lp.0 >> 16) as i16 as f32);
    match m {
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            with(|a| a.win.surf.paint(dc));
            let _ = EndPaint(h, &p);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER if wp.0 == T_ANIM => {
            with(|a| a.win.frame(&a.g));
        }
        WM_NEWS => {
            with(|a| {
                a.win.news();
                a.win.render(&a.g);
            });
        }
        WM_PAGE => {
            with(|a| {
                if !a.win.busy {
                    let page = [Page::Home, Page::Files, Page::Remove, Page::Guide].get(wp.0).copied();
                    a.win.go(page.unwrap_or(Page::Home));
                    (a.win.before, a.win.guide_from) = (Page::Home, Page::Home);
                    if wp.0 == UPDATE {
                        a.win.get_update();
                    }
                }
                a.win.render(&a.g);
            });
            shell::bring_to_front(h);
        }
        WM_MOUSEMOVE => {
            with(|a| {
                a.win.mouse = (x, y);
                let was = a.win.keyboard;
                a.win.keyboard = false;
                let hand = !a.win.busy && a.win.at(x, y).is_some();
                let _ = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).map(|c| SetCursor(c));
                if was || !a.win.moving {
                    a.win.render(&a.g);
                }
            });
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut t);
        }
        WM_MOUSELEAVE => {
            with(|a| {
                a.win.mouse = (-1.0, -1.0);
                a.win.render(&a.g);
            });
        }
        WM_LBUTTONDOWN => {
            SetCapture(h);
            with(|a| {
                a.win.mouse = (x, y);
                a.win.pressed = a.win.at(x, y);
                a.win.render(&a.g);
            });
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let id = with(|a| a.win.pressed.take().filter(|p| a.win.at(x, y) == Some(*p))).flatten();
            match id {
                Some(id) => do_click(h, id),
                None => {
                    with(|a| a.win.render(&a.g));
                }
            }
        }
        WM_MOUSEWHEEL => {
            with(|a| {
                let by = -((wp.0 >> 16) as i16 as f32) / 120.0 * 75.0 * a.win.s;
                a.win.wheel(by);
            });
        }
        WM_KEYDOWN => {
            let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
            if let Some(id) = with(|a| a.win.key(VIRTUAL_KEY(wp.0 as u16), shift)).flatten() {
                do_click(h, id);
            }
            with(|a| a.win.render(&a.g));
        }
        WM_DPICHANGED => {
            let dpi = (wp.0 & 0xFFFF) as u32;
            let r = &*(lp.0 as *const RECT);
            let s = fit(dpi, work_of(h));
            let (w, hh) = outer(s, dpi);
            let _ = SetWindowPos(h, None, r.left, r.top, w, hh, SWP_NOZORDER | SWP_NOACTIVATE);
            with(|a| {
                if let Err(e) = a.win.rescale(&a.g, s) {
                    log::note(&format!("the window could not change its size: {}", e.message()));
                }
                a.win.render(&a.g);
            });
        }
        WM_CLOSE => {
            // files may be on the move: finish that first, out of sight. A download just stops
            let busy = with(|a| {
                a.win.closing = a.win.busy && a.win.updating != Updating::Getting;
                a.win.closing
            });
            if busy == Some(true) {
                let _ = ShowWindow(h, SW_HIDE);
            } else {
                PostQuitMessage(0);
            }
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

/// Which page a command line asks for.
fn page_for(arg: Option<&str>) -> Page {
    let here = std::env::current_exe().is_ok_and(|e| crate::paths::same(&e, &paths().installed_exe()));
    match arg {
        _ if !paths().is_installed() => Page::Setup,
        Some("--tidy") => Page::Files,
        Some("--uninstall") => Page::Remove,
        Some("--guide") => Page::Guide,
        _ if here => Page::Home,
        _ => Page::Setup, // a newer download, opened by hand
    }
}

pub fn main(arg: Option<&str>) -> Result<()> {
    let page = page_for(arg);
    unsafe {
        if let Ok(h) = FindWindowW(CLASS, None) {
            // already open: show the page there, unless that window belongs to a different copy of the program
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if shell::program_of(pid).is_some_and(|p| std::env::current_exe().is_ok_and(|e| crate::paths::same(&p, &e)))
            {
                let _ = AllowSetForegroundWindow(pid);
                let n = match page {
                    Page::Home if arg == Some("--update") => UPDATE,
                    Page::Files => 1,
                    Page::Remove => 2,
                    Page::Guide => 3,
                    _ => 0,
                };
                if page == Page::Setup {
                    shell::bring_to_front(h);
                } else {
                    let _ = PostMessageW(h, WM_PAGE, WPARAM(n), LPARAM(0));
                }
                return Ok(());
            }
        }
        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        #[allow(clippy::manual_dangling_ptr)] // not a pointer: MAKEINTRESOURCE(1), the first icon in the program
        let icon = LoadIconW(hinst, PCWSTR(1 as *const u16)).unwrap_or_default();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: CLASS,
            hIcon: icon,
            ..Default::default()
        });
        let dpi = GetDpiForSystem();
        let work = shell::work_area();
        let s = fit(dpi, work);
        let (w, h) = outer(s, dpi);
        let (x, y) = ((work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2);
        let hwnd =
            CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!("Deskslab"), STYLE, x, y, w, h, None, None, hinst, None)?;
        let dark = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        let g = Gfx::new()?;
        let mut win = Win::new(&g, hwnd, s, page)?;
        win.before = Page::Home;
        if !matches!(page, Page::Remove) {
            win.scan();
        }
        match arg {
            Some("--update") if page == Page::Home => win.get_update(),
            Some("--renew") if page == Page::Setup && win.installed => {
                win.updating = Updating::Placing;
                win.set_up();
            }
            // the side bar may be switched off
            _ if page == Page::Home => drop(std::thread::spawn(|| update::ask(update::When::Start))),
            _ => {}
        }
        win.render(&g);
        APP.with(|a| *a.borrow_mut() = Some(App { g, win }));
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.with(|a| *a.borrow_mut() = None);
        let _ = DestroyWindow(hwnd);
        Ok(())
    }
}

/// `--shot PAGE`: a page drawn without a window, for the documentation and for checks.
pub fn shot(page: &str, s: f32) -> Result<crate::wall::image::Img> {
    let g = Gfx::new()?;
    let p = paths();
    let which = match page {
        "files" | "tidy" => Page::Files,
        "working" => Page::Working,
        "done" => Page::Done,
        "home" => Page::Home,
        "remove" => Page::Remove,
        "guide" | "guide-use" | "guide-questions" | "guide-legal" => Page::Guide,
        "gone" => Page::Gone,
        "failed" | "update-failed" => Page::Failed,
        "updating" => Page::Working,
        "news" | "updated" => Page::News,
        _ => Page::Setup,
    };
    let mut w = Win::new(&g, HWND::default(), s, which)?;
    let workspace = tidy::choose_workspace(&p.desktop, &w.set.workspace);
    w.before = if page == "tidy" { Page::Home } else { Page::Setup };
    w.plan = tidy::scan(&p.desktop, &tidy::Around::here(&workspace)).ok();
    w.set.workspace = workspace.clone();
    w.tab = ["guide", "guide-use", "guide-questions", "guide-legal"].iter().position(|t| *t == page).unwrap_or(0);
    w.updating = match page {
        "updating" | "update-failed" => Updating::Getting,
        _ => Updating::No,
    };
    match which {
        Page::Working if w.updating == Updating::Getting => {
            let state = [State::Megabytes(21, 35), State::Waiting, State::Waiting];
            w.steps = update::STEPS.iter().map(|s| s.to_string()).zip(state).collect();
        }
        Page::News if page == "updated" => w.updated = Some(update::Version::new(1, 1, 0)),
        Page::Failed if w.updating == Updating::Getting => {
            w.notes = vec!["GitHub did not answer. Is this PC online?".into()]
        }
        Page::Working => {
            let c = Choices { settings: w.set.clone(), tidy: w.plan.clone().map(|p| (p, vec![])), hide_icons: None };
            let state = [State::Done, State::Done, State::Working(14, 23)];
            let at = |i: usize| state.get(i).copied().unwrap_or(State::Waiting);
            w.steps = c.steps().iter().enumerate().map(|(i, x)| (x.label().to_string(), at(i))).collect();
        }
        Page::Done => {
            w.outcome =
                Outcome { report: tidy::Report { moved: 23, ..Default::default() }, workspace, ..Default::default() }
        }
        Page::Failed => w.notes = vec!["Could not copy the program: the disk is full.".into()],
        _ => {}
    }
    w.can_put_back |= which == Page::Done;
    w.render(&g);
    Ok(w.surf.image())
}
