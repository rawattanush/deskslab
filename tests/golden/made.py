# The test copy: Deskslab's own source with a few eyes, ears and made-up icons built in. The project itself is never touched.
#  - icons are a file ("away" = hidden, "stuck" = Explorer hangs), so that no test can touch the icons of this PC
#  - every lock is written down: who holds one while taking another (tests/order.py looks for circles in that)
#  - its locks have names of their own, so it can run next to the real program
#  - mistakes that can be switched on (GOLDEN_FAULT), to see that the tests notice them: golden.py prove
import ast, os, re, shutil
from kit import BUILD, PROJECT

COPY = os.path.join(BUILD, 'made')

GOLDEN = r'''
//! Only in the test copy.
use std::cell::RefCell;
use std::collections::HashSet;
use std::io::Write;
use std::ops::{Deref, DerefMut};
use std::sync::{LockResult, MutexGuard, PoisonError};
use std::time::Instant;
use windows::core::{HSTRING, PCWSTR};

pub fn fault(name: &str) -> bool {
    std::env::var("GOLDEN_FAULT").is_ok_and(|f| f == name)
}

/// Its own name for a lock of Windows, so that the real program is not in the way.
pub fn name(n: PCWSTR) -> HSTRING {
    let tag = std::env::var("GOLDEN_TAG").unwrap_or_else(|_| format!("Golden{}", std::process::id()));
    HSTRING::from(unsafe { n.to_string() }.unwrap().replace("Deskslab", &tag))
}

thread_local! { static HELD: RefCell<Vec<(String, Instant)>> = const { RefCell::new(vec![]) }; }
static SEEN: std::sync::Mutex<Option<HashSet<String>>> = std::sync::Mutex::new(None);

fn say(line: String) {
    let Some(to) = std::env::var_os("GOLDEN_TRACE") else { return };
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if seen.get_or_insert_with(HashSet::new).insert(line.clone()) {
        let to = std::path::PathBuf::from(to).join(format!("{}.txt", std::process::id()));
        if let Ok(mut f) = std::fs::File::options().create(true).append(true).open(to) {
            let _ = f.write_all((line + "\n").as_bytes());
        }
    }
}

pub fn taking(n: &str) {
    let _ = HELD.try_with(|h| h.borrow().iter().for_each(|(a, _)| say(format!("while\t{a}\t{n}"))));
}

pub fn took(n: &str) {
    say(format!("took\t{n}"));
    let _ = HELD.try_with(|h| h.borrow_mut().push((n.into(), Instant::now())));
}

pub fn gave(n: &str) {
    let _ = HELD.try_with(|h| {
        let mut h = h.borrow_mut();
        if let Some(i) = h.iter().rposition(|(a, _)| a == n) {
            let ms = h.remove(i).1.elapsed().as_millis();
            if ms > 200 {
                say(format!("long\t{n}\t{}", ms / 100 * 100));
            }
        }
    });
}

/// Like the one of the standard library, but it tells.
#[derive(Default)]
pub struct Mutex<T>(std::sync::Mutex<T>);
pub struct Guard<'a, T>(Option<MutexGuard<'a, T>>, &'static str);

impl<T> Mutex<T> {
    pub fn new(t: T) -> Self {
        Self(std::sync::Mutex::new(t))
    }
    pub fn lock(&self) -> LockResult<Guard<'_, T>> {
        let n = std::any::type_name::<T>();
        taking(n);
        let r = self.0.lock();
        took(n);
        match r {
            Ok(g) => Ok(Guard(Some(g), n)),
            Err(e) => Err(PoisonError::new(Guard(Some(e.into_inner()), n))),
        }
    }
}
impl<T> Deref for Guard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.0.as_ref().unwrap()
    }
}
impl<T> DerefMut for Guard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.0.as_mut().unwrap()
    }
}
impl<T> Drop for Guard<'_, T> {
    fn drop(&mut self) {
        self.0 = None;
        gave(self.1);
    }
}
'''

COST = r'''    #[test]
    #[ignore]
    fn golden_cost() {
        shell::com(|| {
            let d = Device::any().unwrap();
            for turn in 0..2 {
                for s in scenes::BUILT_IN.iter().filter(|s| s.key != scenes::HORIZON) {
                    let l = scenes::look(s.key, 1920, 1200).unwrap().unwrap();
                    let g = Gpu::look(&d, &l, (1920, 1200), false).unwrap();
                    let ms = (0..3).map(|_| time(&g, 24).unwrap()).fold(f64::MAX, f64::min);
                    println!("GOLDEN cost {turn} {} {ms:.3}", s.key);
                }
            }
        });
    }

'''

# file -> [(what is there, what the test copy has instead)]
CHANGES = {
    'main.rs': [('mod gfx;\n', 'mod gfx;\nmod golden;\n'),
                ('    let args: Vec<String> = std::env::args().skip(1).collect();\n    let has',
                 '    let args: Vec<String> = std::env::args().skip(1).collect();\n    if golden::fault("net") && args.first().is_some_and(|a| a == "--bar") {\n'
                 '        std::thread::spawn(|| { let _c = std::net::TcpStream::connect(("127.0.0.1", std::env::var("GOLDEN_PORT").unwrap().parse().unwrap())); std::thread::park(); });\n    }\n    let has'),
                ('    let first = !paths::paths().is_installed();', '    let first = !paths::paths().is_installed() || golden::fault("again");')],
    'bar.rs': [('use std::sync::{Arc, Mutex};', 'use crate::golden::Mutex;\nuse std::sync::Arc;'),
               ('CreateMutexW(None, true, w!("Local\\\\Deskslab.SideBar"))', 'CreateMutexW(None, true, &crate::golden::name(w!("Local\\\\Deskslab.SideBar")))'),
               ('    let act = with(|a| {\n        if m == a.taskbar_created', '    if crate::golden::fault("stuck") && m == WM_MOUSEMOVE {\n        std::thread::sleep(std::time::Duration::from_secs(8));\n    }\n'
                '    if crate::golden::fault("slow") {\n        let t = std::time::Instant::now();\n        while t.elapsed().as_millis() < 60 {}\n    }\n    let act = with(|a| {\n        if m == a.taskbar_created'),
               ('            std::thread::spawn(setup::rest_is_over);\n        }\n', '            std::thread::spawn(setup::rest_is_over);\n        }\n'
                '        if let Ok(f) = std::env::var("GOLDEN_LOOKS") {\n            let _ = std::fs::write(&f, "");\n            std::thread::sleep(std::time::Duration::from_millis(400));\n            let _ = std::fs::remove_file(f);\n        }\n'),
               ('        self.seen = now;\n', '        self.seen = if crate::golden::fault("blind") { stamps(&self.workspace) } else { now };\n'),
               ('let mut d = Dice::new(0x9E37_79B9);', 'let mut d = Dice::new(std::env::var("SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0x9E37_79B9));'),
               ('while start.elapsed().as_secs() < 3 {\n', 'while start.elapsed().as_secs() < std::env::var("STORM").ok().and_then(|v| v.parse().ok()).unwrap_or(3) {\n'
                '            if crate::golden::fault("leak") {\n                std::mem::forget(vec![1u8; 2000]);\n            }\n')],
    'shell.rs': [('use std::sync::{Arc, Mutex};', 'use crate::golden::Mutex;\nuse std::sync::Arc;')],
    'usage.rs': [('use std::sync::{Arc, Mutex};', 'use crate::golden::Mutex;\nuse std::sync::Arc;')],
    'window.rs': [('use std::sync::{Arc, Mutex};', 'use crate::golden::Mutex;\nuse std::sync::Arc;')],
    'update.rs': [('CreateMutexW(None, false, w!("Local\\\\Deskslab.Update"))', 'CreateMutexW(None, false, &crate::golden::name(w!("Local\\\\Deskslab.Update")))')],
    # a time from 1e9 on is one without the restart, to see what the restart changes
    'wall/gpu.rs': [('(t % 7200.0) as f32', '(if t >= 1e9 { t - 1e9 } else { t % 7200.0 }) as f32')],
    'wall/mod.rs': [('    let times: Vec<f64> = (0..n).map(|i| t + i as f64 * dt).collect();\n    let d = Device::any()?;',
                     '    let still = crate::golden::fault("still");\n    let times: Vec<f64> = (0..n).map(|i| if still { 0.0 } else { t + i as f64 * dt }).collect();\n    let d = Device::any()?;'),
                    ('CreateMutexW(None, true, w!("Local\\\\Deskslab.Wallpaper"))', 'CreateMutexW(None, true, &crate::golden::name(w!("Local\\\\Deskslab.Wallpaper")))'),
                    ('    #[test]\n    fn every_scene_draws_and_moves()', COST + '    #[test]\n    fn every_scene_draws_and_moves()')],
    'paths.rs': [('"Software\\\\Deskslab-Sandbox', '"Software\\\\Deskslab-Golden'),
                 ('    for _ in 0..20 {\n', '    for _ in 0..if crate::golden::fault("impatient") { 0 } else { 20 } {\n')],
    'tidy.rs': [('    matches!((parts.next(), parts.next()), (Some(Component::Normal(n)), None) if n == name)',
                 '    crate::golden::fault("escape") || matches!((parts.next(), parts.next()), (Some(Component::Normal(n)), None) if n == name)'),
                ('    for (n, (line, home, name, to)) in moves.into_iter().rev().enumerate() {\n',
                 '    for (n, (line, home, name, to)) in moves.into_iter().rev().enumerate() {\n'
                 '        if crate::golden::fault("lose") && n == 1 {\n            let _ = fs::remove_file(to);\n        }\n')],
    'setup.rs': [('pub struct Turn(HANDLE);', 'pub struct Turn(HANDLE, String);'),
                 ('            let h = CreateMutexW(None, false, name).ok()?;\n            let r = WaitForSingleObject(h, wait);\n',
                  '            let plain = name.to_string().unwrap();\n            crate::golden::taking(&plain);\n            let h = CreateMutexW(None, false, &crate::golden::name(name)).ok()?;\n'
                  '            let r = WaitForSingleObject(h, if crate::golden::fault("wait") { u32::MAX } else { wait });\n'),
                 ('                return Some(Self(h));\n', '                crate::golden::took(&plain);\n                return Some(Self(h, plain));\n'),
                 ('            let _ = ReleaseMutex(self.0);\n', '            crate::golden::gave(&self.1);\n            let _ = ReleaseMutex(self.0);\n'),
                 ('pub fn records() -> PathBuf {\n', 'pub fn records() -> PathBuf {\n    if crate::golden::fault("order") {\n'
                  '        let _a = Turn::at(w!("Local\\\\Deskslab.Icons"), 100);\n        let _b = Turn::at(w!("Local\\\\Deskslab.Settings"), 100);\n        drop(_a);\n'
                  '        let _c = Turn::at(w!("Local\\\\Deskslab.Icons"), 100);\n    }\n'),
                 ('true => Some(Settings::load().icons != Icons::Hidden),', 'true => Some(!paths().data.parent().unwrap().join("away").exists()),'),
                 ('    if !icons_back(false) {\n', '    if !crate::golden::fault("icons") && !icons_back(false) {\n'),
                 ('paths().sandbox || shell::switch_icons(on)', '''if paths().sandbox {
                let at = paths().data.parent().unwrap().to_path_buf();
                if at.join("stuck").exists() { return false; }
                let _ = if on { fs::remove_file(at.join("away")) } else { fs::write(at.join("away"), "") };
                true
            } else { shell::switch_icons(on) }'''),],
}


# The update with one press: the test copy asks a made-up GitHub on this PC, if there is one, and believes a made-up key.
GOLDEN += r'''
/// The port of a made-up GitHub on this PC.
pub fn site() -> Option<u16> {
    std::env::var("GOLDEN_SITE").ok()?.parse().ok()
}

/// The public half of a made-up key.
pub fn key(real: [u8; 64]) -> [u8; 64] {
    let Ok(hex) = std::env::var("GOLDEN_KEY") else { return real };
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
}

/// Where the pointer is said to be: on a screen that nobody sees, Windows does not tell.
pub fn pointer() -> Option<windows::Win32::Foundation::POINT> {
    let (x, y) = std::env::var("GOLDEN_POINTER").ok()?.split_once(',').map(|(x, y)| (x.parse(), y.parse()))?;
    Some(windows::Win32::Foundation::POINT { x: x.ok()?, y: y.ok()? })
}

/// A file instead of the clipboard, where Windows does not allow one. Somebody else may hold it, just the same.
fn paper() -> Option<std::io::Result<std::fs::File>> {
    use std::os::windows::fs::OpenOptionsExt;
    let to = std::env::var_os("GOLDEN_CLIPBOARD")?;
    Some(std::fs::File::options().write(true).create(true).truncate(false).share_mode(0).open(to))
}

pub fn paper_opens() -> Option<bool> {
    paper().map(|f| f.is_ok())
}

pub fn paper_takes(text: &[u16]) -> Option<bool> {
    let text = String::from_utf16_lossy(&text[..text.len() - 1]);
    paper().map(|f| f.and_then(|mut f| f.set_len(0).and_then(|_| std::io::Write::write_all(&mut f, text.as_bytes()))).is_ok())
}

/// A full disk, at the begin or at the end of a download.
pub fn full(at: &str) -> std::io::Result<()> {
    match std::env::var("GOLDEN_FULL") {
        Ok(w) if w == at => Err(std::io::Error::from_raw_os_error(112)),
        _ => Ok(()),
    }
}

/// Where everything stands on the bar, so that a test can click on exactly one thing and never on another.
pub fn rows(panel: [f32; 4], [show, wide]: [f32; 2], typing: bool, copied: Option<bool>, rows: impl Iterator<Item = String>) {
    let Some(to) = std::env::var_os("GOLDEN_ROWS") else { return };
    let text = format!("panel\t{panel:?}\nshow\t{show}\nwide\t{wide}\ncopied\t{copied:?}\ntyping\t{typing}\n{}\n", rows.collect::<Vec<_>>().join("\n"));
    let new = std::path::PathBuf::from(&to).with_extension("new");
    let _ = std::fs::write(&new, text).and_then(|_| std::fs::rename(new, to));
}
'''
# when this one goes red, it says what was different and where
CHANGES['gfx.rs'] = CHANGES.get('gfx.rs', []) + [('    painted: bool,\n', '    pub painted: bool,\n')]
CHANGES['bar.rs'] += [('            b.render(&g);\n            let part = b.surf.image().px;\n', '            let room = |r: RECT| (r.left, r.top, r.right, r.bottom);\n            let work = room(shell::work_area());\n            b.render(&g);\n            let whole = b.surf.painted;\n            let part = b.surf.image().px;\n'),
                      ('            assert!(same, "frame {i}");\n', '''            if !same {
                let (all, wide) = (b.surf.image(), b.surf.image().w);
                let odd: Vec<_> = part.iter().zip(&all.px).enumerate().filter(|(_, (a, b))| a.abs_diff(**b) > 1).map(|(k, (a, b))| (k / 4 % wide, k / 4 / wide, *a, *b)).collect();
                let most = odd.iter().map(|o| o.2.abs_diff(o.3)).max();
                let (x, y) = (odd.iter().map(|o| o.0), odd.iter().map(|o| o.1));
                panic!("frame {i}: {} bytes differ by up to {most:?}, x {:?}..{:?}, y {:?}..{:?}, work area {work:?} then {:?}, drawn whole {whole} then {}, show {} wide {} typing {} copied {} panel {:?}", odd.len(), x.clone().min(), x.max(), y.clone().min(), y.max(), room(shell::work_area()), b.surf.painted, b.show.v, b.wide.v, b.typing, b.copied.is_some(), (b.panel.left, b.panel.top, b.panel.right, b.panel.bottom));
            }
''')]
CHANGES['bar.rs'].append(('            y += row_h;\n        }\n        self.mark();\n', '''            y += row_h;
        }
        self.mark();
        let p_ = [self.panel.left, self.panel.top, self.panel.right, self.panel.bottom];
        crate::golden::rows(p_, [self.show.v, self.wide.v], self.typing, self.copied.as_ref().map(|c| c.1), self.spots.iter().map(|(r, y, h)| format!("{r:?}\\t{y}\\t{h}\\t{}", self.folder_of(r).map(|p| p.display().to_string()).unwrap_or_default())));
'''))
for f, pairs in {'update.rs': [('    let question = || question(HOST, INTERNET_DEFAULT_HTTPS_PORT, PATH, WINHTTP_FLAG_SECURE);\n', '    let question = || match crate::golden::site() {\n        Some(port) => question(w!("127.0.0.1"), port, PATH, WINHTTP_OPEN_REQUEST_FLAGS(0)),\n        None => question(HOST, INTERNET_DEFAULT_HTTPS_PORT, PATH, WINHTTP_FLAG_SECURE),\n    };\n')],
                'update/fetch.rs': [('        let host = unsafe { HOST.to_string() }.unwrap_or_default();\n        let (port, flags) = (INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_FLAG_SECURE);\n', '        let mut host = unsafe { HOST.to_string() }.unwrap_or_default();\n        let (mut port, mut flags) = (INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_FLAG_SECURE);\n        if let Some(p) = crate::golden::site() {\n            (host, port, flags) = ("127.0.0.1".into(), p, WINHTTP_OPEN_REQUEST_FLAGS(0));\n        }\n'),
                           ('version, &KEY, &dir, tell)', 'version, &crate::golden::key(KEY), &dir, tell)'),
                           ('    file.set_len(seal.size).map_err(', '    crate::golden::full("begin").and_then(|_| file.set_len(seal.size)).map_err('),
                           ('    file.sync_all().map_err(', '    crate::golden::full("end").and_then(|_| file.sync_all()).map_err('),
                           # mistakes that the tests have to notice
                           ('.filter(|s| s.version == version)', '.filter(|s| s.version == version || crate::golden::fault("older"))'),
                           ('    if !is_what_was_sealed(&file, &seal) {', '    if !is_what_was_sealed(&file, &seal) && !crate::golden::fault("changed") {'),
                           ('                from = Place::store(&to).ok_or(', '                if crate::golden::fault("redirect") && String::from_utf16_lossy(&to).starts_with("http") {\n                    return Ok(());\n                }\n                from = Place::store(&to).ok_or('),
                           ('        r.0 == 0\n', '        r.0 == 0 || crate::golden::fault("unsigned")\n')],
                'setup.rs': [('    for _ in 0..15 {\n        if fs::rename(new, to)', '    for _ in 0..if crate::golden::fault("gap") { 0 } else { 15 } {\n        if fs::rename(new, to)')],
                'keys.rs': [('        if std::mem::take(&mut self.held) {', '        if std::mem::take(&mut self.held) && !crate::golden::fault("greedy") {')],
                'shell.rs': [('    for i in 0..20 {\n        if i > 0 {', '    for i in 0..if crate::golden::fault("paste") { 1000 } else { 20 } {\n        if i > 0 {'),
                             ('        open = unsafe { OpenClipboard(owner) }.is_ok();', '        open = crate::golden::paper_opens().unwrap_or_else(|| unsafe { OpenClipboard(owner) }.is_ok());'),
                             ('    let put = || unsafe {\n        let m = GlobalAlloc(', '    if let Some(done) = crate::golden::paper_takes(&text) {\n        return done;\n    }\n    let put = || unsafe {\n        let m = GlobalAlloc('),
                             ('pub fn cursor() -> POINT {\n', 'pub fn cursor() -> POINT {\n    if let Some(p) = crate::golden::pointer() {\n        return p;\n    }\n')]}.items():
    CHANGES[f] = CHANGES.get(f, []) + pairs


def later(version):
    """The same copy says that it is a much later version: something to update to."""
    was = re.search(r'name = "deskslab-made"\s+version = "([^"]+)"', open(os.path.join(COPY, 'Cargo.toml'), encoding='utf8').read())[1]
    numbers = lambda v: ', '.join(v.split('.'))
    for f, a, b in (('Cargo.toml', f'version = "{was}"', f'version = "{version}"'), ('Cargo.lock', f'name = "deskslab-made"\nversion = "{was}"', f'name = "deskslab-made"\nversion = "{version}"'),
                    (os.path.join('src', 'news.rs'), f'Version::new({numbers(was)})', f'Version::new({numbers(version)})')):  # every version has something to tell
        p = os.path.join(COPY, f)
        with open(p, encoding='utf8') as h:
            s = h.read()
        assert a in s, (f, a)
        with open(p, 'w', encoding='utf8', newline='\n') as h:
            h.write(s.replace(a, b, 1))


def make():
    """Fresh from the project every time, so that it can never be behind."""
    with open(__file__, encoding='utf8') as f:
        lists = [[k.value for k in d.keys if isinstance(k, ast.Constant)] for d in ast.walk(ast.parse(f.read())) if isinstance(d, ast.Dict)]
    if twice := [k for keys in lists for k in set(keys) if keys.count(k) > 1]:
        raise SystemExit(f'made.py names a file twice, and Python would only take the last one: {twice}')
    shutil.rmtree(COPY, ignore_errors=True)
    os.makedirs(COPY)
    for f in os.listdir(PROJECT):
        a, b = os.path.join(PROJECT, f), os.path.join(COPY, f)
        if f in ('.git', '.github', 'target', 'docs', 'tests', 'dist', 'sandbox'):
            continue
        shutil.copytree(a, b) if os.path.isdir(a) else shutil.copyfile(a, b)

    def change(path, pairs):
        with open(path, encoding='utf8', newline='') as f:
            s = f.read().replace('\r\n', '\n')
        for a, b in pairs:
            if s.count(a) != 1:
                raise SystemExit(f'made.py has to be brought up to date: {os.path.relpath(path, COPY)} has {s.count(a)} times: {a[:120]!r}')
            s = s.replace(a, b)
        with open(path, 'w', encoding='utf8', newline='\n') as f:
            f.write(s)

    for f, pairs in CHANGES.items():
        change(os.path.join(COPY, 'src', *f.split('/')), pairs)
    with open(os.path.join(COPY, 'src', 'golden.rs'), 'w', encoding='utf8', newline='\n') as f:
        f.write(GOLDEN)
    # a name of its own: cargo takes two copies with the same name for one, and quietly uses the older program
    change(os.path.join(COPY, 'Cargo.toml'), [('name = "deskslab"', 'name = "deskslab-made"'), ('name = "Deskslab"', 'name = "made"')])
    change(os.path.join(COPY, 'Cargo.lock'), [('name = "deskslab"', 'name = "deskslab-made"')])
    # any lock that this file does not know about would go unwatched
    left = []
    for q, _, fs in os.walk(os.path.join(COPY, 'src')):
        for f in fs:
            if f.endswith('.rs') and f != 'golden.rs':
                with open(os.path.join(q, f), encoding='utf8') as h:
                    s = h.read()
                left += [f'{f}: {m}' for m in re.findall(r'std::sync::[^;\n]*Mutex[^;\n]*|\bRwLock\b|\bCondvar\b', s)]
                left += [f'{f}: {m}' for m in re.findall(r'CreateMutexW\([^)]*w!\([^)]*\)', s) if 'golden::name' not in m]
    if left:
        raise SystemExit(f'made.py has to be brought up to date: locks nobody watches: {left}')


if __name__ == '__main__':
    make()
    print('made', COPY)
