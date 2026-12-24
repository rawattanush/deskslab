//! Tidying by itself: new things on the desktop move into the Workspace, if somebody has switched that on.
//!
//! On top of the rules in `tidy.rs`:
//!
//! * Only new things move. What is on the desktop when the switch is turned on stays there, and so does what somebody
//!   puts back or brings back later. It is known by the number Windows gives every file, so it may be renamed.
//! * Only what has been left alone for ten minutes moves, and nothing that is open in a window. A folder also waits
//!   until it has a name and something in it.
//! * It runs in a process of its own (`--auto`) that ends as soon as it is done, never during a game or a presentation,
//!   never with administrator rights, and only while the switch is on.

use crate::paths::paths;
use crate::settings::Settings;
use crate::tidy::{self, HIDDEN_OR_SYSTEM};
use crate::{arrivals, log, setup, shell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

/// Times are counted as Windows does, in tenths of a microsecond.
const MINUTE: u64 = 60 * 10_000_000;
/// How long something has to be left alone.
const QUIET: u64 = 10 * MINUTE;
/// When to look again at something that is open in a window, or that could not move.
const SOON: u64 = 10 * MINUTE;
const LATER: u64 = 30 * MINUTE;

fn now() -> u64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

// ------------------------------------------------------------------ what is remembered

/// The number of the drive, and of the file on it.
type Id = (u32, u64);

/// What stays on the desktop, and what is looked at again later.
#[derive(Default, Debug, PartialEq)]
struct Memory {
    /// With the date it was made and its name: programs that save a file by replacing it give it a new number, but
    /// Windows keeps these two.
    stays: HashMap<Id, (u64, String)>,
    later: HashMap<Id, u64>,
}

const HEADER: &str = "deskslab stays 1";
/// More than any desktop holds. Beyond this, what is no longer on the desktop is forgotten.
const MANY: usize = 5000;

fn file() -> PathBuf {
    paths().data.join("stays.txt")
}

impl Memory {
    /// `None` when there is none, or it can't be read.
    fn load() -> Option<Self> {
        let mut text = String::new();
        fs::File::open(file()).and_then(|f| f.take(16 << 20).read_to_string(&mut text)).ok()?;
        Self::parse(&text)
    }

    fn parse(text: &str) -> Option<Self> {
        // the last line says how many there are: half a list would send away what should stay
        let mut lines = text.lines();
        let (first, last) = (lines.next()?, lines.next_back()?);
        if first != HEADER || last != format!("end\t{}", lines.clone().count()) {
            return None;
        }
        let mut m = Self::default();
        for l in lines {
            let mut parts = l.splitn(5, '\t');
            let word = parts.next()?;
            let id = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
            let time = parts.next()?.parse().ok()?;
            match word {
                "stay" => drop(m.stays.insert(id, (time, parts.next()?.into()))),
                "later" => drop(m.later.insert(id, time)),
                _ => return None,
            }
        }
        Some(m)
    }

    fn text(&self) -> String {
        let stays = self.stays.iter().map(|(id, (made, name))| format!("stay\t{}\t{}\t{made}\t{name}\r\n", id.0, id.1));
        let later = self.later.iter().map(|(id, until)| format!("later\t{}\t{}\t{until}\r\n", id.0, id.1));
        let lines: String = stays.chain(later).collect();
        format!("{HEADER}\r\n{lines}end\t{}\r\n", self.stays.len() + self.later.len())
    }

    /// Does not make the folder: when it is gone, Deskslab has just been removed.
    fn save(&self) -> io::Result<()> {
        let new = file().with_extension(format!("new{}", std::process::id()));
        fs::write(&new, self.text())?;
        fs::rename(&new, file()).inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })
    }

    /// Everything on the desktop stays.
    fn of_now(desktops: &[&Path]) -> Self {
        let mut m = Self::default();
        entries(desktops).iter().for_each(|e| m.keep(&e.path));
        m
    }

    fn keep(&mut self, path: &Path) {
        if let (Some(s), Some(name)) = (Sight::of(path), path.file_name()) {
            self.later.remove(&s.id);
            self.stays.insert(s.id, (s.made, name.to_string_lossy().to_lowercase()));
        }
    }

    /// Forget what is over, and, if there is too much, what is not on the desktop any more.
    fn shorten(&mut self, desktops: &[&Path], now: u64) {
        self.later.retain(|_, until| *until > now);
        if self.stays.len() > MANY {
            let here: HashSet<Id> = entries(desktops).iter().filter_map(|e| Some(Sight::of(&e.path)?.id)).collect();
            self.stays.retain(|id, _| here.contains(id));
        }
    }
}

pub fn desktops() -> [&'static Path; 2] {
    [&paths().desktop, &paths().public_desktop]
}

/// The switch has been turned on or off. When it is turned on, everything that is on the desktop at that moment stays.
pub fn switched(on: bool) -> io::Result<()> {
    if on {
        return Memory::of_now(&desktops()).save();
    }
    match fs::remove_file(file()) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// After setup: an update goes on with the list there is.
pub fn installed(on: bool) -> io::Result<()> {
    if on && Memory::load().is_some() {
        return Ok(());
    }
    switched(on)
}

/// Somebody has put these where they are, or may bring them back to the desktop: leave them there from now on.
pub fn stay(things: &[PathBuf]) {
    if things.is_empty() || !Settings::load().auto {
        return;
    }
    let Some(mut m) = Memory::load() else { return }; // the next look at the desktop begins a new list
    things.iter().for_each(|t| m.keep(t));
    m.shorten(&desktops(), now());
    if let Err(e) = m.save() {
        log::note(&format!("could not note what stays on the desktop: {e}"));
    }
}

// ------------------------------------------------------------------ looking

/// What Windows knows about a file or folder itself.
struct Sight {
    id: Id,
    made: u64,
    /// The latest of: made, written, renamed, moved here.
    touched: u64,
}

impl Sight {
    fn of(path: &Path) -> Option<Self> {
        const READ_ATTRIBUTES: u32 = 0x80;
        let f = tidy::open_for(path, READ_ATTRIBUTES).ok()?;
        let h = HANDLE(f.as_raw_handle());
        let (mut a, mut b) = (BY_HANDLE_FILE_INFORMATION::default(), FILE_BASIC_INFO::default());
        unsafe {
            GetFileInformationByHandle(h, &mut a).ok()?;
            let size = size_of::<FILE_BASIC_INFO>() as u32;
            GetFileInformationByHandleEx(h, FileBasicInfo, &mut b as *mut _ as *mut _, size).ok()?;
        }
        let id = (a.dwVolumeSerialNumber, (a.nFileIndexHigh as u64) << 32 | a.nFileIndexLow as u64);
        let (made, written, changed) = (b.CreationTime as u64, b.LastWriteTime as u64, b.ChangeTime as u64);
        Some(Self { id, made, touched: made.max(written).max(changed) })
    }
}

pub struct Entry {
    name: String,
    pub path: PathBuf,
    /// It is on the desktop that all users of the PC share.
    shared: bool,
    pub made: u64,
    is_dir: bool,
    empty: bool,
}

/// What can be seen on the desktop.
pub fn entries(desktops: &[&Path]) -> Vec<Entry> {
    let mut v = vec![];
    for (i, dir) in desktops.iter().enumerate() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let (Ok(md), Ok(name)) = (e.metadata(), e.file_name().into_string()) else { continue };
            if md.file_attributes() & HIDDEN_OR_SYSTEM == 0 {
                let (made, is_dir, empty) = (md.creation_time(), md.is_dir(), !md.is_dir() && md.len() == 0);
                v.push(Entry { name, path: e.path(), shared: i > 0, made, is_dir, empty });
            }
        }
    }
    v
}

/// Look through a folder: is there anything in it, and has all of it been left alone since `before`? Only the first
/// levels, and not without end; that is enough to notice something that is being copied or unpacked.
fn settled(top: &Path, before: u64) -> bool {
    let (mut found, mut seen) = (false, 0);
    let mut queue = VecDeque::from([(top.to_path_buf(), 0)]);
    while let Some((dir, level)) = queue.pop_front() {
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            seen += 1;
            let Ok(md) = e.metadata() else { continue };
            // files that were unpacked or copied can have old dates, or wrong ones from the future
            if [md.creation_time(), md.last_write_time()].iter().any(|t| (before..=now()).contains(t)) {
                return false;
            }
            found |= !md.is_dir() && md.file_attributes() & HIDDEN_OR_SYSTEM == 0;
            if md.is_dir() && level < 3 {
                queue.push_back((e.path(), level + 1));
            }
            if seen == 5000 {
                return found;
            }
        }
    }
    found
}

/// "New folder", or "New folder (2)".
fn has_no_name_yet(name: &str, new_folder: &str) -> bool {
    let rest = name.to_lowercase();
    let Some(rest) = rest.strip_prefix(&new_folder.to_lowercase()).map(str::trim) else { return false };
    let number = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')).unwrap_or("");
    rest.is_empty() || !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
}

/// Is this open in a window? Programs write the file or folder they show into their title, such as
/// "● notes.txt - Notepad", "report - Word" or "website - Visual Studio Code".
fn in_a_title(name: &str, path: &Path, titles: &[String]) -> bool {
    let (name, path) = (name.to_lowercase(), path.to_string_lossy().to_lowercase());
    let stem = name.rsplit_once('.').map_or(&*name, |(s, _)| s);
    titles.iter().any(|t| {
        let t = t.replace(['\u{2013}', '\u{2014}', '|'], "-");
        let mut parts = t.split(" - ").map(|p| p.trim_matches(|c: char| "*\u{25CF}".contains(c) || c.is_whitespace()));
        t.contains(&path)
            || name.contains('.') && t.contains(&name)
            // File Explorer: "Holiday and 2 more tabs"
            || parts.any(|p| p == stem || p.strip_prefix(&*name).is_some_and(|r| r.is_empty() || r.starts_with(" and ")))
    })
}

/// The new things that have been left alone long enough.
fn ripe(m: &Memory, desktops: &[&Path], now: u64) -> Vec<Entry> {
    let known: HashSet<(u64, &str)> = m.stays.values().map(|(made, name)| (*made, &**name)).collect();
    let mut new_folder = None;
    let mut v = entries(desktops);
    v.retain(|e| {
        if e.empty || known.contains(&(e.made, &*e.name.to_lowercase())) {
            return false;
        }
        let Some(s) = Sight::of(&e.path) else { return false };
        if m.stays.contains_key(&s.id) || m.later.get(&s.id).is_some_and(|until| *until > now) {
            return false;
        }
        let before = now.saturating_sub(QUIET);
        if s.touched > before {
            return false;
        }
        let nameless = |new: &str| has_no_name_yet(&e.name, new) || has_no_name_yet(&e.name, "New folder");
        !e.is_dir || !nameless(new_folder.get_or_insert_with(shell::new_folder_name)) && settled(&e.path, before)
    });
    v
}

// ------------------------------------------------------------------ doing it

fn wanted() -> bool {
    paths().is_installed() && Settings::load().auto
}

/// Start the process that tidies, if the switch is on and there is something to move. The side bar asks once a minute;
/// this reads one small file and the names on the desktop.
pub fn tidy_if_due() {
    if !wanted() {
        let _ = switched(false); // an old list would be wrong when the switch is turned on again by hand
        return;
    }
    if Memory::load().is_none_or(|m| !ripe(&m, &desktops(), now()).is_empty()) {
        if let Err(e) = setup::spawn(&paths().installed_exe(), "--auto") {
            log::note(&format!("could not tidy new things: {e}"));
        }
    }
}

/// `--auto`
pub fn main() -> Result<(), String> {
    let Some(_turn) = setup::Turn::take(0) else { return Ok(()) };
    if !wanted() || setup::elevated() {
        return Ok(());
    }
    let (desktops, now) = (desktops(), now());
    let Some(mut m) = Memory::load() else {
        // nobody knows any more what is new, so nothing is
        return Memory::of_now(&desktops).save().map_err(|e| format!("could not note what stays on the desktop: {e}"));
    };
    let new = ripe(&m, &desktops, now);
    if new.is_empty() {
        return Ok(());
    }
    let set = Settings::load();
    let titles = shell::window_titles();
    let (open, ready): (Vec<Entry>, Vec<Entry>) = new.into_iter().partition(|e| in_a_title(&e.name, &e.path, &titles));
    let is_ready = |name: &str| ready.iter().any(|e| e.name == name);
    let around = tidy::Around::here(&set.workspace);
    let mut plan = tidy::scan_some(&paths().desktop, &around, &is_ready).map_err(|e| e.to_string())?;
    // both desktops can have something with this name
    plan.items.retain(|i| ready.iter().any(|e| e.name == i.name && e.shared == i.shared));
    // what does not move now is not worth another look every minute
    for (list, wait) in [(&open, SOON), (&ready, LATER)] {
        m.later.extend(list.iter().filter_map(|e| Some((Sight::of(&e.path)?.id, now + wait))));
    }
    m.shorten(&desktops, now);
    m.save().map_err(|e| format!("new things were not tidied, because that could not be noted: {e}"))?;
    if !wanted() {
        return switched(false).map_err(|e| e.to_string()); // turned off in the meantime
    }
    if plan.items.iter().any(|i| set.kinds().contains(&i.kind)) {
        let r = setup::move_out(&plan, &set.kinds(), &set.workspace, true, &mut |_, _| {});
        arrivals::arrived(&r.map_err(|e| e.to_string())?.places);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A throwaway desktop.
    struct Desk(PathBuf);

    impl Desk {
        fn new() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let d = std::env::temp_dir().join(format!("deskslab-auto-{}-{n}", std::process::id()));
            fs::create_dir_all(d.join("desk")).unwrap();
            Self(d)
        }
        fn at(&self, s: &str) -> PathBuf {
            self.0.join("desk").join(s)
        }
        fn file(&self, s: &str) -> PathBuf {
            fs::create_dir_all(self.at(s).parent().unwrap()).unwrap();
            fs::write(self.at(s), "x").unwrap();
            self.at(s)
        }
        fn memory(&self) -> Memory {
            Memory::of_now(&[&self.0.join("desk")])
        }
        /// What would move so many minutes from now.
        fn ripe(&self, m: &Memory, minutes: u64) -> Vec<String> {
            let mut v: Vec<String> =
                ripe(m, &[&self.0.join("desk")], now() + minutes * MINUTE).into_iter().map(|e| e.name).collect();
            v.sort();
            v
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_new_things_that_were_left_alone() {
        let d = Desk::new();
        d.file("old.txt");
        d.file("Old folder/a.txt");
        let m = d.memory();
        assert!(d.ripe(&m, 60).is_empty());
        d.file("new.txt");
        d.file("Trip/plan.txt");
        assert!(d.ripe(&m, 9).is_empty());
        assert_eq!(d.ripe(&m, 11), ["Trip", "new.txt"]);
        // more goes into the old folder, and the old file gets another name
        d.file("Old folder/b.txt");
        fs::rename(d.at("old.txt"), d.at("older.txt")).unwrap();
        assert_eq!(d.ripe(&m, 11), ["Trip", "new.txt"]);
    }

    #[test]
    fn a_new_folder_waits_for_a_name_and_something_in_it() {
        let d = Desk::new();
        let m = d.memory();
        let new = shell::new_folder_name();
        d.file(&format!("{new}/a.txt"));
        d.file(&format!("{new} (2)/a.txt"));
        d.file("New folder/a.txt");
        fs::create_dir_all(d.at("Holiday/pictures")).unwrap();
        fs::write(d.at("empty.txt"), "").unwrap();
        assert!(d.ripe(&m, 60).is_empty());
        fs::rename(d.at(&format!("{new} (2)")), d.at("Taxes")).unwrap();
        d.file("Holiday/pictures/sea.jpg");
        fs::write(d.at("empty.txt"), "not any more").unwrap();
        assert_eq!(d.ripe(&m, 60), ["Holiday", "Taxes", "empty.txt"]);
        assert!(!has_no_name_yet("New folders", "New folder") && !has_no_name_yet("New folder (old)", "New folder"));
    }

    #[test]
    fn what_comes_back_stays() {
        let d = Desk::new();
        let mut m = d.memory();
        d.file("a.txt");
        assert_eq!(d.ripe(&m, 11), ["a.txt"]);
        let away = d.0.join("a.txt");
        fs::rename(d.at("a.txt"), &away).unwrap();
        m.keep(&away);
        fs::rename(&away, d.at("a new name.txt")).unwrap();
        assert!(d.ripe(&m, 60).is_empty());
    }

    #[test]
    fn a_file_that_is_saved_by_replacing_it_stays() {
        let d = Desk::new();
        d.file("letter.docx");
        let m = d.memory();
        // as Word does it: Windows gives the new file the date of the old one with this name
        d.file("~new.tmp");
        fs::rename(d.at("letter.docx"), d.at("~old.tmp")).unwrap();
        fs::rename(d.at("~new.tmp"), d.at("letter.docx")).unwrap();
        fs::remove_file(d.at("~old.tmp")).unwrap();
        assert!(d.ripe(&m, 60).is_empty());
    }

    #[test]
    fn something_that_could_not_move_is_left_for_a_while() {
        let d = Desk::new();
        let mut m = d.memory();
        let id = Sight::of(&d.file("a.txt")).unwrap().id;
        m.later.insert(id, now() + 40 * MINUTE);
        assert!(d.ripe(&m, 39).is_empty());
        assert_eq!(d.ripe(&m, 41), ["a.txt"]);
        m.shorten(&[], now() + 41 * MINUTE);
        assert!(m.later.is_empty());
    }

    #[test]
    fn half_a_list_is_no_list() {
        let d = Desk::new();
        for n in ["a.txt", "ünï 中.txt", "end\u{2003}3"] {
            d.file(n);
        }
        let mut m = d.memory();
        m.later.insert((7, 9), 11);
        let text = m.text();
        assert_eq!(m.stays.len(), 3);
        assert_eq!(Memory::parse(&text).as_ref(), Some(&m));
        for (i, _) in text.trim_end().char_indices() {
            assert_eq!(Memory::parse(&text[..i]), None, "{}", &text[..i]);
        }
        assert_eq!(Memory::parse(&text.replace("stay", "play")), None);
        assert_eq!(Memory::parse(&Memory::default().text()), Some(Memory::default()));
    }

    #[test]
    fn open_windows_are_noticed() {
        let open = |name: &str, title: &str| {
            in_a_title(name, &Path::new("C:\\Users\\Me\\Desktop").join(name), &[title.to_lowercase()])
        };
        for (name, title) in [
            ("notes.txt", "notes.txt - Notepad"),
            ("notes.txt", "*notes - Notepad"),
            ("notes.txt", "\u{25CF} notes.txt - website - Visual Studio Code"),
            ("Report.docx", "Report  -  Compatibility Mode - Word"),
            ("website", "index.html - website - Visual Studio Code"),
            ("website", "website \u{2013} index.html"),
            ("Holiday", "Holiday"),
            ("Holiday", "Holiday and 2 more tabs - File Explorer"),
            ("Holiday", "C:\\Users\\Me\\Desktop\\Holiday"),
            ("Holiday", "MINGW64:C:\\Users\\Me\\Desktop\\Holiday\\2026"),
        ] {
            assert!(open(name, title), "{name}: {title}");
        }
        for (name, title) in [
            ("Music", "YouTube Music - Chrome"),
            ("a.txt", "Calculator"),
            ("New", "New Tab - Chrome"),
            ("Holiday", "Holidays in Spain - Edge"),
        ] {
            assert!(!open(name, title), "{name}: {title}");
        }
    }
}
