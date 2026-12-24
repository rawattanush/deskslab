//! How busy the PC is: processor, graphics chip, memory and battery, and the programs that use most of it.
//!
//! While the bar is hidden, only `Meter` takes a glance now and then (0.06 ms). `Watch` measures on a thread of its own
//! from the moment the bar slides in until it is gone again. Nothing is kept, written down or sent.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Cpu,
    Gpu,
    Ram,
    Battery,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Now {
    /// Percent, all three; `None` until it has been measured.
    pub cpu: Option<f32>,
    pub gpu: Option<f32>,
    pub ram: f32,
    /// This PC has no graphics chip, or its driver does not count.
    pub no_gpu: bool,
    /// Bytes.
    pub used: u64,
    pub total: u64,
    /// `None` on a PC without one.
    pub battery: Option<Battery>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Battery {
    pub percent: u8,
    pub plugged: bool,
    pub charging: bool,
    /// Minutes, when Windows knows.
    pub left: Option<u32>,
}

impl Battery {
    fn read() -> Option<Self> {
        let mut s = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
        // 128: there is none; 255: not known
        if s.BatteryFlag & 128 != 0 || s.BatteryLifePercent == 255 {
            return None;
        }
        Some(Self {
            percent: s.BatteryLifePercent.min(100),
            plugged: s.ACLineStatus == 1,
            charging: s.BatteryFlag & 8 != 0,
            left: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60),
        })
    }

    pub fn note(&self) -> String {
        match self.left {
            _ if self.charging => "CHARGING".into(),
            _ if self.plugged => "PLUGGED IN".into(),
            None => "ON BATTERY".into(),
            Some(m) if m < 60 => format!("{m} MIN LEFT"),
            Some(m) => format!("{} H {:02} MIN LEFT", m / 60, m % 60),
        }
    }
}

fn system_folder() -> PathBuf {
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    PathBuf::from(if n > 0 && n < buf.len() {
        String::from_utf16_lossy(&buf[..n])
    } else {
        "C:\\Windows\\System32".into()
    })
}

pub fn task_manager() -> PathBuf {
    system_folder().join("taskmgr.exe")
}

/// A shorter stretch says nothing reliable.
const SHORTEST: Duration = Duration::from_millis(400);

#[derive(Clone)]
pub struct Meter {
    at: Instant,
    idle: u64,
    all: u64,
    pub now: Now,
}

impl Meter {
    pub fn new(cpu: Option<f32>) -> Self {
        let (idle, all) = cpu_times();
        Self { at: Instant::now(), idle, all, now: Now { cpu, battery: Battery::read(), ..memory() } }
    }

    /// The numbers since the last call (0.06 ms of work). Asked again too soon, it keeps the processor's.
    pub fn read(&mut self) {
        let mut now = Now { cpu: self.now.cpu, battery: Battery::read(), ..memory() };
        if self.at.elapsed() >= SHORTEST {
            self.at = Instant::now();
            let (idle, all) = cpu_times();
            let (di, da) = (idle.saturating_sub(self.idle), all.saturating_sub(self.all));
            (self.idle, self.all) = (idle, all);
            if da > 0 {
                now.cpu = Some((100.0 * (1.0 - di as f64 / da as f64)).clamp(0.0, 100.0) as f32);
            }
        }
        self.now = now;
    }
}

fn cpu_times() -> (u64, u64) {
    let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    unsafe {
        let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
    }
    (n(i), n(k) + n(u)) // "kernel" includes idle
}

fn memory() -> Now {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    let used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys);
    Now {
        ram: if m.ullTotalPhys > 0 { (100.0 * used as f64 / m.ullTotalPhys as f64) as f32 } else { 0.0 },
        used,
        total: m.ullTotalPhys,
        ..Default::default()
    }
}

// ------------------------------------------------------------------ the graphics chip

/// D3DKMT_QUERYSTATISTICS (d3dkmthk.h), 808 bytes and a little room to grow.
#[repr(C)]
struct Query {
    kind: i32, // 0 adapter, 5 engine, 6 engine for one process
    luid: LUID,
    process: HANDLE,
    result: [u64; 97],
    engine: u32,
    room: [u32; 33],
}
#[repr(C)]
struct Adapter {
    handle: u32,
    luid: LUID,
    sources: u32,
    precise: i32,
}
#[repr(C)]
struct Adapters {
    count: u32,
    list: *mut Adapter,
}

#[link(name = "gdi32")]
extern "system" {
    fn D3DKMTQueryStatistics(q: *mut Query) -> i32;
    fn D3DKMTEnumAdapters2(a: *mut Adapters) -> i32;
    fn D3DKMTCloseAdapter(handle: *const u32) -> i32;
}

fn ask(kind: i32, luid: LUID, engine: u32, process: HANDLE) -> Option<Query> {
    unsafe {
        let mut q: Query = zeroed();
        (q.kind, q.luid, q.engine, q.process) = (kind, luid, engine, process);
        (D3DKMTQueryStatistics(&mut q) >= 0).then_some(q)
    }
}

fn engine_time(luid: LUID, engine: u32, process: HANDLE) -> Option<i64> {
    ask(if process.is_invalid() { 5 } else { 6 }, luid, engine, process).map(|q| q.result[0] as i64)
}

/// Every engine of every graphics chip (3D, copy, video ...). Software ones have none that count.
struct Gpu {
    engines: Vec<(LUID, u32)>,
    ran: Vec<i64>, // in 100 ns
    at: Instant,
    turn: u32,
}

impl Gpu {
    fn new() -> Self {
        let mut g = Self { engines: vec![], ran: vec![], at: Instant::now(), turn: 0 };
        unsafe {
            let mut list: [Adapter; 16] = zeroed();
            let mut a = Adapters { count: list.len() as u32, list: list.as_mut_ptr() };
            if D3DKMTEnumAdapters2(&mut a) < 0 {
                return g;
            }
            let mut seen: Vec<LUID> = vec![];
            for d in &list[..(a.count as usize).min(16)] {
                let software = is_software(d.handle);
                let _ = D3DKMTCloseAdapter(&d.handle);
                if software || seen.contains(&d.luid) {
                    continue;
                }
                seen.push(d.luid);
                let n = ask(0, d.luid, 0, HANDLE::default()).map_or(0, |q| (q.result[0] >> 32) as u32).min(64);
                g.engines.extend((0..n).map(|i| (d.luid, i)));
            }
        }
        let ran: Vec<_> = g.engines.iter().map(|&(l, i)| engine_time(l, i, HANDLE::default())).collect();
        // sometimes Windows says nothing about the chip as a whole, only about single programs: `ran` stays empty then
        if ran.iter().any(|t| t.is_some()) {
            g.ran = ran.into_iter().map(|t| t.unwrap_or(0)).collect();
        }
        g.at = Instant::now();
        g
    }

    /// Asking takes 0.6 ms for each engine, so those that never ran since the PC started get only every fifth look.
    fn times(&self) -> Option<Vec<i64>> {
        self.engines
            .iter()
            .zip(&self.ran)
            .map(|(&(l, i), &ran)| {
                let asleep = (ran == 0).then_some(0);
                let ask = || engine_time(l, i, HANDLE::default());
                asleep.filter(|_| self.turn % 5 != 0).or_else(ask).or(asleep)
            })
            .collect()
    }

    /// Like Task Manager: the chip is as busy as its busiest engine.
    fn read(&mut self) -> Option<f32> {
        self.turn += 1;
        if self.ran.is_empty() && self.turn % 10 != 0 {
            return None; // no chip, or no answer; that can still change, for example with a new driver
        }
        let begun = Instant::now();
        let span = begun.duration_since(self.at).as_nanos() as f64 / 100.0;
        let Some(now) = self.times().filter(|t| !t.is_empty()) else {
            *self = Self::new(); // the driver was updated or restarted
            return None;
        };
        let most = now.iter().zip(&self.ran).map(|(n, w)| if *w == 0 { 0 } else { n - w }).max().unwrap_or(0);
        (self.ran, self.at) = (now, begun);
        Some((100.0 * most as f64 / span).clamp(0.0, 100.0) as f32)
    }

    /// The engines' running times for one process; empty when it uses none, or Windows does not let us look.
    fn of(&self, pid: u32) -> Vec<i64> {
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_INFORMATION, false, pid) else { return vec![] };
            let mut v = vec![];
            for (n, &(luid, i)) in self.engines.iter().enumerate() {
                if self.ran.get(n) == Some(&0) && i > 0 {
                    continue;
                } // it never ran for anybody
                match engine_time(luid, i, h) {
                    Some(t) => {
                        v.resize(n, 0);
                        v.push(t);
                    }
                    None if i == 0 && self.engines.iter().all(|e| e.0 == luid) => break, // not a graphics user at all
                    None => {}
                }
            }
            let _ = CloseHandle(h);
            v
        }
    }
}

/// Windows' own software renderer is no graphics chip.
unsafe fn is_software(adapter: u32) -> bool {
    #[repr(C)]
    struct Info {
        adapter: u32,
        kind: i32,
        data: *mut c_void,
        size: u32,
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn D3DKMTQueryAdapterInfo(i: *mut Info) -> i32;
    }
    let mut bits = 0u32; // D3DKMT_ADAPTERTYPE
    let mut i = Info { adapter, kind: 15, data: &mut bits as *mut _ as *mut c_void, size: 4 };
    D3DKMTQueryAdapterInfo(&mut i) >= 0 && bits & 4 != 0
}

// ------------------------------------------------------------------ who is using it

#[derive(Clone, PartialEq, Debug)]
pub struct App {
    pub name: String,
    pub value: f64, // percent, or bytes for memory
}

/// SYSTEM_PROCESS_INFORMATION, as far as it is needed.
#[repr(C)]
struct Process {
    next: u32,
    threads: u32,
    private_set: i64, // Task Manager's "Memory"
    faults: u32,
    threads_most: u32,
    cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    image: UNICODE_STRING,
    priority: i32,
    pid: usize,
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: i32, to: *mut c_void, len: u32, needed: *mut u32) -> i32;
}

type Key = (u32, i64); // process number and birth: numbers are used again

/// Looked up once while the bar is open: the program file of each process, and the names of those shown.
#[derive(Default)]
struct Known {
    files: HashMap<Key, Rc<str>>,
    names: HashMap<Rc<str>, String>,
}

/// How much processor and graphics time every process had used at one moment.
struct Apps {
    at: Instant,
    cpu: HashMap<Key, i64>,
    /// Only measured when it is asked for.
    gpu: Option<GpuTimes>,
}

/// For each engine: all processes together, and each of them.
struct GpuTimes {
    all: Vec<i64>,
    each: HashMap<Key, Vec<i64>>,
}

/// How much of the time that is, in percent. A little too much is a matter of when each was asked; a lot is a mistake.
fn share(used: i64, of: f64) -> f64 {
    let p = 100.0 * used as f64 / of;
    debug_assert!(p < 130.0, "{p} %");
    p.min(100.0)
}

impl Apps {
    fn new(gpu: Option<&Gpu>) -> Self {
        let mut a = Self {
            at: Instant::now(),
            cpu: HashMap::new(),
            gpu: gpu.map(|g| GpuTimes { all: g.times().unwrap_or_default(), each: HashMap::new() }),
        };
        each_process(|p, _| {
            let key = (p.pid as u32, p.created);
            a.cpu.insert(key, p.user + p.kernel);
            if let (Some(g), Some(times)) = (gpu, &mut a.gpu) {
                let v = g.of(key.0);
                if !v.is_empty() {
                    times.each.insert(key, v);
                }
            }
        });
        a
    }

    /// The `n` programs that used most of it since the last call.
    fn top(&mut self, what: What, n: usize, chip: &Gpu, all: Vec<i64>, known: &mut Known) -> Vec<App> {
        #[derive(Default)]
        struct Sum {
            cpu: i64,
            ram: i64,
            gpu: Vec<i64>,
        }
        let mut sums: HashMap<Rc<str>, Sum> = HashMap::new();
        let mut files = HashMap::with_capacity(self.cpu.len() + 16);
        let was = std::mem::replace(
            self,
            Self { at: Instant::now(), cpu: HashMap::with_capacity(self.cpu.len() + 16), gpu: None },
        );
        let span = was.at.elapsed().as_nanos() as f64 / 100.0;
        let mut each = HashMap::new();
        each_process(|p, image| {
            let key = (p.pid as u32, p.created);
            let t = p.user + p.kernel;
            self.cpu.insert(key, t);
            let file = known
                .files
                .get(&key)
                .cloned()
                .unwrap_or_else(|| file_of(key.0).unwrap_or_else(|| image.to_string()).to_lowercase().into());
            files.insert(key, file.clone());
            let s = sums.entry(file).or_default();
            let was_here = was.cpu.contains_key(&key);
            s.cpu += t - was.cpu.get(&key).copied().unwrap_or(0);
            s.ram += p.private_set;
            if what == What::Gpu {
                let now = chip.of(key.0);
                if now.is_empty() {
                    return;
                }
                if let Some(was) = &was.gpu {
                    // without an earlier look there is nothing to compare with
                    let old = was.each.get(&key);
                    s.gpu.resize(s.gpu.len().max(now.len()), 0);
                    let before = if was_here { None } else { Some(0) }; // all a new process has used is since then
                    for (i, v) in now.iter().enumerate() {
                        s.gpu[i] += old.and_then(|o| o.get(i)).copied().or(before).map_or(0, |o| v - o);
                    }
                }
                each.insert(key, now);
            }
        });
        if what == What::Gpu {
            // Windows keeps its own desktop process closed to others: it is what the rest does not explain
            let mut rest: Vec<i64> = match &was.gpu {
                Some(w) if w.all.len() == all.len() => {
                    all.iter().zip(&w.all).map(|(a, b)| if *b == 0 { 0 } else { a - b }).collect()
                }
                _ => vec![],
            };
            for s in sums.values() {
                for (r, v) in rest.iter_mut().zip(&s.gpu) {
                    *r -= v;
                }
            }
            let dwm = sums.keys().find(|k| is_windows_own(k, "dwm.exe")).cloned().unwrap_or_else(|| "dwm.exe".into());
            sums.entry(dwm).or_default().gpu = rest;
            self.gpu = Some(GpuTimes { all, each });
        }
        known.files = files;
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let mut v: Vec<(Rc<str>, f64)> = sums
            .into_iter()
            .map(|(file, s)| {
                let value = match what {
                    What::Cpu => share(s.cpu, span * cores),
                    What::Gpu => share(s.gpu.iter().copied().max().unwrap_or(0), span),
                    _ => s.ram as f64,
                };
                (file, value)
            })
            .filter(|v| v.1 >= 0.05)
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(n);
        v.into_iter()
            .map(|(file, value)| App {
                name: known.names.entry(file).or_insert_with_key(|f| name_of(f)).clone(),
                value,
            })
            .collect()
    }
}

/// Memory straight from Windows and straight back: from the heap, most of a megabyte would stay with the bar.
struct Pages(*mut c_void);
impl Pages {
    fn new(size: usize) -> Self {
        Self(unsafe { VirtualAlloc(None, size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) })
    }
}
impl Drop for Pages {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = VirtualFree(self.0, 0, MEM_RELEASE);
            }
        }
    }
}

/// Every process with its program's file name, in one question to Windows. The answer (about 1 MB) is freed right away.
fn each_process(mut f: impl FnMut(&Process, &str)) {
    unsafe {
        let mut need = 0u32;
        let _ = NtQuerySystemInformation(5, std::ptr::null_mut(), 0, &mut need);
        for _ in 0..4 {
            let buf = Pages::new(need as usize + 65536);
            if buf.0.is_null() || NtQuerySystemInformation(5, buf.0, need + 65536, &mut need) < 0 {
                continue;
            }
            let mut at = buf.0 as *const u8;
            loop {
                let p = &*(at as *const Process);
                if p.pid != 0 {
                    let image = if p.image.Buffer.is_null() {
                        String::new()
                    } else {
                        String::from_utf16_lossy(std::slice::from_raw_parts(
                            p.image.Buffer.0,
                            p.image.Length as usize / 2,
                        ))
                    };
                    f(p, &image);
                }
                if p.next == 0 {
                    return;
                }
                at = at.add(p.next as usize);
            }
        }
    }
}

/// The program file of a process, as Windows itself writes it (\Device\...). Works for protected ones too.
fn file_of(pid: u32) -> Option<String> {
    #[repr(C)]
    struct Ask {
        pid: usize,
        image: UNICODE_STRING,
    }
    unsafe {
        let mut b = [0u16; 1024];
        let mut a = Ask {
            pid: pid as usize,
            image: UNICODE_STRING { Length: 0, MaximumLength: (b.len() * 2) as u16, Buffer: PWSTR(b.as_mut_ptr()) },
        };
        if NtQuerySystemInformation(88, &mut a as *mut _ as *mut _, size_of::<Ask>() as u32, &mut 0) < 0
            || a.image.Length == 0
        {
            return None;
        }
        Some(String::from_utf16_lossy(&b[..a.image.Length as usize / 2]))
    }
}

/// Is this Windows' own program? The name alone proves nothing: anybody can call a file svchost.exe.
fn is_windows_own(file: &str, name: &str) -> bool {
    file.strip_prefix("\\device\\harddiskvolume")
        .map(|f| f.trim_start_matches(|c: char| c.is_ascii_digit()))
        .and_then(|f| f.strip_prefix("\\windows\\system32\\").or_else(|| f.strip_prefix("\\windows\\syswow64\\")))
        == Some(name)
}

/// The name Task Manager shows: the description inside the program file. `file` is in small letters.
fn name_of(file: &str) -> String {
    match file {
        "" | "system" => return "System".into(),
        "memcompression" => return "Memory compression".into(),
        "dwm.exe" => return "Windows desktop".into(), // our own entry for it, see `top`
        f if is_windows_own(f, "dwm.exe") => return "Windows desktop".into(),
        f if is_windows_own(f, "svchost.exe") => return "Windows services".into(), // all of them together
        _ => {}
    }
    let image = file.rsplit('\\').next().unwrap_or(file);
    let name =
        description(file).map(|d| clean(&d)).filter(|d| !d.is_empty()).unwrap_or_else(|| clean(&from_file(image)));
    ["(R)", "(TM)", "\u{AE}", "\u{2122}"]
        .iter()
        .fold(name, |n, m| n.replace(m, ""))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A program without a description: its file name.
fn from_file(image: &str) -> String {
    let name = image.strip_suffix(".exe").unwrap_or(image);
    let mut c = name.chars();
    c.next().map_or(String::new(), |first| first.to_uppercase().chain(c).collect())
}

/// Any program can write anything into its description: no control or direction marks (they can turn a name
/// around on screen), and not endlessly long.
fn clean(name: &str) -> String {
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
    };
    name.chars().filter(|&c| !odd(c)).take(64).collect::<String>().trim().to_string()
}

fn description(file: &str) -> Option<String> {
    if !file.starts_with("\\device\\harddiskvolume") {
        return None;
    } // never reach out to a network drive for a name
    unsafe {
        let file = HSTRING::from(format!("\\\\?\\GLOBALROOT{file}"));
        let n = GetFileVersionInfoSizeW(&file, None);
        if n == 0 || n > 1 << 20 {
            return None;
        }
        let mut info = vec![0u16; n as usize / 2 + 1];
        GetFileVersionInfoW(&file, 0, n, info.as_mut_ptr() as *mut _).ok()?;
        description_in(&info)
    }
}

/// One block of a version resource: its key, everything after the key, and the blocks inside it.
struct Block<'a> {
    key: String,
    value: &'a [u16],
    inner: &'a [u16],
}

/// Read here instead of with VerQueryValueW, which runs past the end when a file lies about its lengths.
/// Nothing in this can leave the slice, whatever the file says.
fn blocks(mut at: &[u16]) -> Vec<Block<'_>> {
    let mut v = vec![];
    while at.len() > 4 && v.len() < 200 {
        let len = (at[0] as usize).div_ceil(2);
        if len < 5 {
            break;
        }
        let whole = &at[..len.min(at.len())];
        let Some(k) = whole[3..].iter().position(|&c| c == 0) else { break };
        let value = whole.get((3 + k + 1).next_multiple_of(2)..).unwrap_or(&[]);
        let size = if whole[2] == 1 { whole[1] as usize } else { (whole[1] as usize).div_ceil(2) };
        v.push(Block {
            key: String::from_utf16_lossy(&whole[3..3 + k]),
            value,
            inner: value.get(size.next_multiple_of(2)..).unwrap_or(&[]),
        });
        at = at.get(len.next_multiple_of(2)..).unwrap_or(&[]);
    }
    v
}

fn description_in(info: &[u16]) -> Option<String> {
    let root = blocks(info).into_iter().next().filter(|r| r.key == "VS_VERSION_INFO")?;
    let parts = blocks(root.inner);
    let inside = |key: &str| parts.iter().filter(|p| p.key == key).flat_map(|p| blocks(p.inner)).collect::<Vec<_>>();
    let language = inside("VarFileInfo").iter().find(|b| b.key == "Translation").and_then(|b| match b.value {
        [a, b, ..] => Some(format!("{a:04x}{b:04x}")),
        _ => None,
    });
    let mut tables = inside("StringFileInfo");
    tables.sort_by_key(|t| !language.as_ref().is_some_and(|l| t.key.eq_ignore_ascii_case(l))); // the file's own language first
    tables.iter().flat_map(|t| blocks(t.inner)).filter(|b| b.key == "FileDescription").find_map(|b| {
        let text = String::from_utf16_lossy(b.value.split(|&c| c == 0).next()?).trim().to_string();
        (!text.is_empty()).then_some(text)
    })
}

// ------------------------------------------------------------------ the helper that measures while the bar is open

/// Lives from the moment the bar slides in until it is gone again, on a thread of its own so that drawing never waits.
pub struct Watch {
    to: Arc<Shared>,
    thread: std::thread::Thread,
}

struct Shared {
    on: AtomicBool,
    near: AtomicBool, // the pointer is on the numbers: be ready for a click
    slow: AtomicBool,
    list: AtomicU8, // What + 1, 0 for none
    news: Mutex<News>,
}

#[derive(Default, Clone)]
pub struct News {
    pub now: Now,
    pub list: Option<(What, Vec<App>)>,
}

pub const TOP: usize = 5;

impl Watch {
    /// `hwnd` gets `msg` whenever there is something new to `look` at.
    pub fn start(hwnd: HWND, msg: u32, meter: Meter) -> Option<Self> {
        let to = Arc::new(Shared {
            on: AtomicBool::new(true),
            near: AtomicBool::new(false),
            slow: AtomicBool::new(false),
            list: AtomicU8::new(0),
            news: Mutex::new(News { now: meter.now, list: None }),
        });
        let (shared, hwnd) = (to.clone(), hwnd.0 as isize);
        let t = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || measure(&shared, hwnd, msg, meter))
            .ok()?;
        Some(Self { to, thread: t.thread().clone() })
    }

    pub fn near(&self, yes: bool) {
        if self.to.near.swap(yes, Relaxed) != yes && yes {
            self.thread.unpark();
        }
    }
    pub fn slow(&self, yes: bool) {
        self.to.slow.store(yes, Relaxed);
    }
    pub fn list(&self, what: Option<What>) {
        self.to.list.store(what.map_or(0, |w| w as u8 + 1), Relaxed);
        self.thread.unpark();
    }
    pub fn look(&self) -> News {
        self.to.news.lock().map(|n| n.clone()).unwrap_or_default()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.to.on.store(false, Relaxed);
        self.thread.unpark();
    }
}

fn measure(to: &Shared, hwnd: isize, msg: u32, mut meter: Meter) {
    let mut chip = Gpu::new();
    let mut known = Known::default();
    let mut apps: Option<Apps> = None;
    let mut shown: Option<What> = None; // the list that is on screen
    let mut beat = Instant::now() + SHORTEST + Duration::from_millis(20); // the first numbers come quickly
    let mut beats = 0u32;
    while to.on.load(Relaxed) {
        let want = match to.list.load(Relaxed) {
            1 => Some(What::Cpu),
            2 => Some(What::Gpu),
            3 => Some(What::Ram),
            _ => None,
        };
        let near = to.near.load(Relaxed);
        let mut fresh = false;

        if want.is_none() && !near {
            (apps, known) = (None, Known::default());
        }
        let lacks = |a: &Option<Apps>| match a {
            None => true,
            Some(a) => want == Some(What::Gpu) && a.gpu.is_none(),
        };
        if (want.is_some() || near) && lacks(&apps) {
            apps = Some(Apps::new((want == Some(What::Gpu)).then_some(&chip)));
        }

        let now = Instant::now();
        if now >= beat {
            meter.read();
            let gpu = chip.read();
            if let Ok(mut n) = to.news.lock() {
                n.now = Now { gpu, no_gpu: chip.engines.is_empty(), ..meter.now };
            }
            beat = now + Duration::from_millis(if to.slow.load(Relaxed) { 2000 } else { 1000 });
            beats += 1;
            fresh = true;
            if want.is_none() && apps.as_ref().is_some_and(|a| a.at.elapsed() > Duration::from_secs(3)) {
                apps = Some(Apps::new(None));
            }
        }
        let mut soon = beat;
        if let (Some(what), Some(a)) = (want, &mut apps) {
            // at once when it is new on screen, then with every third beat
            let ready = what == What::Ram || a.at.elapsed() >= SHORTEST;
            if ready && (shown != want || fresh && beats % 3 == 0) {
                let all = match what {
                    What::Gpu if fresh => chip.ran.clone(),
                    What::Gpu => chip.times().unwrap_or_default(),
                    _ => vec![],
                };
                let v = a.top(what, TOP, &chip, all, &mut known);
                if let Ok(mut n) = to.news.lock() {
                    n.list = Some((what, v));
                }
                shown = want;
                fresh = true;
            } else if !ready && shown != want {
                soon = soon.min(a.at + SHORTEST);
            }
        } else {
            shown = None;
        }
        if fresh {
            unsafe {
                let _ = PostMessageW(HWND(hwnd as *mut c_void), msg, WPARAM(0), LPARAM(0));
            }
        }
        std::thread::park_timeout(soon.saturating_duration_since(Instant::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_battery_says() {
        let b = |plugged, charging, left| Battery { percent: 50, plugged, charging, left }.note();
        assert_eq!(b(true, true, None), "CHARGING");
        assert_eq!(b(true, false, None), "PLUGGED IN");
        assert_eq!(b(false, false, None), "ON BATTERY");
        assert_eq!(b(false, false, Some(59)), "59 MIN LEFT");
        assert_eq!(b(false, false, Some(125)), "2 H 05 MIN LEFT");
    }

    /// The numbers against what Windows says elsewhere, and none out of range.
    #[test]
    fn the_numbers_are_possible() {
        let mut m = Meter::new(None);
        m.read();
        assert_eq!(m.now.cpu, None, "asked too soon");
        std::thread::sleep(SHORTEST + Duration::from_millis(20));
        m.read();
        let n = m.now;
        assert!(
            n.cpu.is_some_and(|c| (0.0..=100.0).contains(&c)) && n.ram > 0.0 && n.ram < 100.0 && n.used < n.total,
            "{n:?}"
        );
        let mut kb = 0;
        if unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) }.is_ok() {
            assert!(n.total <= kb * 1024, "{n:?}");
        }
        assert!(task_manager().is_file());
    }

    #[test]
    fn a_name_alone_proves_nothing() {
        let own = "\\device\\harddiskvolume3\\windows\\system32\\svchost.exe";
        assert_eq!(name_of(own), "Windows services");
        for fake in [
            "\\device\\harddiskvolume3\\users\\me\\svchost.exe",
            "\\device\\harddiskvolume3\\users\\me\\windows\\system32\\svchost.exe",
            "\\device\\mup\\pc\\windows\\system32\\svchost.exe",
            "svchost.exe",
        ] {
            assert_ne!(name_of(fake), "Windows services", "{fake}");
        }
        assert_ne!(name_of("\\device\\harddiskvolume3\\users\\me\\dwm.exe"), "Windows desktop");
    }

    #[test]
    fn odd_names_are_cleaned() {
        assert_eq!(clean("Nice\u{202E}exe.cod\u{0}\u{7}\n App\u{200B}"), "Niceexe.cod App");
        assert_eq!(clean(&"x".repeat(5000)).len(), 64);
        assert_eq!(clean("\u{202E}\u{202D}"), "");
    }

    #[test]
    fn network_programs_are_not_asked() {
        assert_eq!(description("\\device\\mup\\nobody\\share\\app.exe"), None);
        assert_eq!(description("app.exe"), None);
    }

    /// Damaged version blocks, each right in front of forbidden memory: reading one byte too far ends the test program.
    #[test]
    fn broken_files_cannot_crash_it() {
        const ROOM: usize = 1 << 20;
        let mem = unsafe { VirtualAlloc(None, ROOM + 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) } as *mut u8;
        let mut old = PAGE_PROTECTION_FLAGS::default();
        unsafe {
            VirtualProtect(mem.add(ROOM) as *const c_void, 4096, PAGE_NOACCESS, &mut old).unwrap();
        }
        let dir = system_folder();
        let (mut tried, mut named, mut x) = (0u32, 0u32, 0x2545F4914F6CDD1Du64);
        let mut dice = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 16) as usize % n.max(1)
        };
        for f in ["notepad.exe", "cmd.exe", "svchost.exe", "taskmgr.exe", "d2d1.dll"] {
            let file = HSTRING::from(dir.join(f).as_os_str());
            let n = unsafe { GetFileVersionInfoSizeW(&file, None) };
            assert!(n > 0, "{f}");
            let mut good = vec![0u16; n as usize / 2 + 1];
            unsafe {
                GetFileVersionInfoW(&file, 0, n, good.as_mut_ptr() as *mut _).unwrap();
            }
            assert!(description_in(&good).is_some(), "{f}");
            for _ in 0..40_000 {
                let mut bad = good.clone();
                let bytes = unsafe { std::slice::from_raw_parts_mut(bad.as_mut_ptr() as *mut u8, bad.len() * 2) };
                let used = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
                for _ in 0..1 + dice(6) {
                    let at = dice(used.min(bytes.len() - 2)) & !1;
                    let v: u16 = match dice(5) {
                        0 => 0,
                        1 => 0xFFFF,
                        2 => 0x7FFF,
                        3 => dice(65536) as u16,
                        _ => bytes[at].wrapping_add(dice(9) as u8) as u16,
                    };
                    bytes[at..at + 2].copy_from_slice(&v.to_le_bytes());
                }
                let at = unsafe { mem.add(ROOM - bad.len() * 2) } as *mut u16;
                let block = unsafe {
                    std::ptr::copy_nonoverlapping(bad.as_ptr(), at, bad.len());
                    std::slice::from_raw_parts(at, bad.len())
                };
                tried += 1;
                if let Some(d) = description_in(block) {
                    named += 1;
                    assert!(clean(&d).chars().count() <= 64);
                }
            }
        }
        println!("{tried} damaged blocks, {named} still gave a name, none read too far");
        unsafe {
            let _ = VirtualFree(mem as *mut c_void, 0, MEM_RELEASE);
        }
    }

    /// On healthy files the names are the ones Windows' own function gives.
    #[test]
    fn names_are_the_ones_windows_gives() {
        let (mut same, mut none) = (0, 0);
        for f in std::fs::read_dir(system_folder())
            .unwrap()
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e == "exe"))
        {
            let file = HSTRING::from(f.as_os_str());
            unsafe {
                let n = GetFileVersionInfoSizeW(&file, None);
                if n == 0 {
                    none += 1;
                    continue;
                }
                let mut info = vec![0u16; n as usize / 2 + 1];
                GetFileVersionInfoW(&file, 0, n, info.as_mut_ptr() as *mut _).unwrap();
                let (mut p, mut len) = (std::ptr::null_mut::<c_void>(), 0u32);
                let lang =
                    if VerQueryValueW(info.as_ptr() as *const _, w!("\\VarFileInfo\\Translation"), &mut p, &mut len)
                        .as_bool()
                        && len >= 4
                    {
                        format!("{:04x}{:04x}", *(p as *const u16), *(p as *const u16).add(1))
                    } else {
                        "040904b0".into()
                    };
                if !VerQueryValueW(
                    info.as_ptr() as *const _,
                    &HSTRING::from(format!("\\StringFileInfo\\{lang}\\FileDescription")),
                    &mut p,
                    &mut len,
                )
                .as_bool()
                    || len == 0
                {
                    none += 1;
                    continue;
                }
                let theirs = PCWSTR(p as *const u16).to_string().unwrap().trim().to_string();
                assert_eq!(description_in(&info).unwrap_or_default(), theirs, "{f:?}");
                same += 1;
            }
        }
        println!("{same} programs of Windows: same name; {none} have none");
        assert!(same > 100);
    }

    /// Programs starting and ending all the time while every list is open.
    #[test]
    fn programs_come_and_go() {
        use std::os::windows::process::CommandExt;
        let stop = Arc::new(AtomicBool::new(false));
        let makers: Vec<_> = (0..3)
            .map(|_| {
                let s = stop.clone();
                std::thread::spawn(move || {
                    let mut n = 0;
                    while !s.load(Relaxed) {
                        if std::process::Command::new(system_folder().join("where.exe"))
                            .arg("/?")
                            .creation_flags(0x0800_0000) // no window: Windows would open a terminal for each
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .status()
                            .is_ok()
                        {
                            n += 1;
                        }
                    }
                    n
                })
            })
            .collect();
        let (mut known, mut chip, mut lists) = (Known::default(), Gpu::new(), 0);
        let (mut a, mut b) = (Apps::new(None), Apps::new(Some(&chip)));
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(3) {
            for what in [What::Cpu, What::Gpu, What::Ram] {
                std::thread::sleep(Duration::from_millis(60));
                let g = chip.read();
                assert!(g.is_none_or(|g| (0.0..=100.0).contains(&g)));
                assert!(what != What::Gpu || a.top(what, TOP, &chip, chip.ran.clone(), &mut known).is_empty()); // no earlier look
                let v =
                    if what == What::Gpu { &mut b } else { &mut a }.top(what, TOP, &chip, chip.ran.clone(), &mut known);
                assert!(v.len() <= TOP && v.windows(2).all(|w| w[0].value >= w[1].value));
                assert!(
                    v.iter()
                        .all(|x| x.value.is_finite() && !x.name.is_empty() && (what == What::Ram || x.value <= 100.0)),
                    "{what:?} {v:?}"
                );
                lists += 1;
            }
        }
        stop.store(true, Relaxed);
        println!(
            "{lists} lists while {} programs came and went",
            makers.into_iter().map(|m| m.join().unwrap()).sum::<i32>()
        );
    }
}
