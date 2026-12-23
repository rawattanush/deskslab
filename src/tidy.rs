//! Tidying the desktop, and putting it back.
//!
//! The rules that keep this safe:
//! * nothing is ever deleted, overwritten or copied: things are renamed into the Workspace on the same drive,
//!   which Windows does in one step or not at all;
//! * every move is written to a record on disk *before* it happens, so it can be undone even after a power cut;
//! * anything that might stop working if it moved stays put: programs, things a program is using, things a
//!   shortcut points at, keys, virtual disks, links, hidden and system files.

use crate::paths::{self, within};
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Docs,
    Images,
    Media,
    Code,
    Installers,
    Folders,
    Other,
    Projects,
    Shortcuts,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Docs,
        Kind::Images,
        Kind::Media,
        Kind::Code,
        Kind::Installers,
        Kind::Folders,
        Kind::Other,
        Kind::Projects,
        Kind::Shortcuts,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Docs => "Docs",
            Kind::Images => "Images",
            Kind::Media => "Music and videos",
            Kind::Code => "Code files",
            Kind::Installers => "Installers and zips",
            Kind::Folders => "Folders",
            Kind::Other => "Other files",
            Kind::Projects => "Code projects",
            Kind::Shortcuts => "App shortcuts",
        }
    }

    /// Where it goes inside the Workspace.
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Code | Kind::Projects => "01 Projects",
            Kind::Docs => "02 Docs",
            Kind::Images => "03 Images",
            Kind::Media => "04 Media",
            Kind::Folders => "05 Folders",
            Kind::Installers => "06 Installers",
            Kind::Other => "07 Other",
            Kind::Shortcuts => "Shortcuts",
        }
    }

    /// Project folders can hold full paths to themselves, and people look for app icons on the desktop, so those
    /// two move only when asked for.
    pub fn on_by_default(self) -> bool {
        !matches!(self, Kind::Projects | Kind::Shortcuts)
    }
}

/// The folders a new Workspace starts with.
pub const FOLDERS: [&str; 6] = ["01 Projects", "02 Docs", "03 Images", "04 Media", "05 Folders", "06 Installers"];

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub struct Stay {
    pub name: String,
    pub why: String,
}

#[derive(Clone, Default, Debug)]
pub struct Plan {
    pub items: Vec<Item>,
    pub stays: Vec<Stay>,
}

impl Plan {
    pub fn count(&self, kind: Kind) -> usize {
        self.items.iter().filter(|i| i.kind == kind).count()
    }
}

/// What the rest of the PC is doing with things on the desktop.
#[derive(Default)]
pub struct Around {
    /// Programs running right now.
    pub running: Vec<PathBuf>,
    /// What shortcuts, and the PATH setting, point at.
    pub targets: Vec<PathBuf>,
    /// Folders that must not move: Documents, the Workspace, Deskslab itself, ...
    pub keep: Vec<PathBuf>,
}

impl Around {
    /// Look at this PC. Takes a moment: it reads every Start menu shortcut.
    pub fn here(workspace: &Path) -> Self {
        let p = paths::paths();
        let mut targets = vec![];
        for (dir, depth) in
            [(&p.desktop, 0), (&p.public_desktop, 0), (&p.start_menu, 4), (&p.common_start_menu, 4), (&p.pinned, 4)]
        {
            crate::shell::shortcut_targets(dir, depth, &mut targets);
        }
        if let Some(path) = std::env::var_os("PATH") {
            targets.extend(std::env::split_paths(&path));
        }
        targets.retain(|t| within(t, &p.desktop) && !paths::same(t, &p.desktop));
        let mut keep = vec![p.documents.clone(), p.downloads.clone(), p.pictures.clone()];
        keep.extend([p.install.clone(), p.data.clone(), workspace.to_path_buf()]);
        keep.extend(p.personal.clone());
        keep.extend(std::env::current_exe());
        Self { running: crate::shell::running_programs(), targets, keep }
    }
}

const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;

/// Decide what would happen to everything on the desktop. Changes nothing.
pub fn scan(desktop: &Path, around: &Around) -> io::Result<Plan> {
    let mut entries = vec![];
    let mut plan = Plan::default();
    for e in fs::read_dir(desktop)?.flatten() {
        let Ok(name) = e.file_name().into_string() else {
            plan.stays.push(Stay {
                name: e.file_name().to_string_lossy().into_owned(),
                why: "its name has characters that can't be written down safely".into(),
            });
            continue;
        };
        let Ok(md) = fs::symlink_metadata(e.path()) else { continue };
        if md.file_attributes() & HIDDEN_OR_SYSTEM == 0 {
            entries.push((name, e.path(), md));
        }
    }
    entries.sort_by_key(|e| e.0.to_lowercase());
    let names: Vec<String> = entries.iter().map(|e| e.0.to_lowercase()).collect();
    let programs: Vec<String> =
        names.iter().filter(|n| ext(n) == "exe" && !is_installer(n)).map(|n| stem(n).to_string()).collect();

    for (name, path, md) in entries {
        let verdict = if md.file_type().is_symlink() {
            Err("it is a link to somewhere else")
        } else if around.keep.iter().any(|k| within(k, &path)) {
            Err("Windows or Deskslab uses this place")
        } else if around.running.iter().any(|r| within(r, &path)) {
            Err("it is running right now")
        } else if !is_shortcut(&name) && around.targets.iter().any(|t| within(t, &path)) {
            Err("a shortcut points to it here")
        } else if md.is_dir() {
            folder_kind(&name, &path, &names)
        } else {
            file_kind(&name, &programs)
        };
        match verdict {
            Ok(kind) => plan.items.push(Item { name, kind }),
            Err(why) => plan.stays.push(Stay { name, why: why.into() }),
        }
    }
    Ok(plan)
}

fn ext(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

fn is_shortcut(name: &str) -> bool {
    matches!(ext(name).as_str(), "lnk" | "url" | "appref-ms" | "rdp")
}

fn is_installer(name: &str) -> bool {
    let n = name.to_lowercase();
    ["setup", "install"].iter().any(|w| n.contains(w))
}

fn file_kind(name: &str, programs: &[String]) -> Result<Kind, &'static str> {
    let low = name.to_lowercase();
    if low.starts_with("~$") || low.starts_with(".~") {
        return Err("a program is still using it");
    }
    if is_shortcut(name) {
        return Ok(Kind::Shortcuts);
    }
    if programs.iter().any(|p| p == stem(&low)) && ext(name) != "exe" {
        return Err("it belongs to the program next to it");
    }
    Ok(match ext(name).as_str() {
        "crdownload" | "part" | "partial" | "download" | "opdownload" | "aria2" | "tmp" => {
            return Err("it is still downloading, or temporary")
        }
        "pem" | "key" | "ppk" | "pfx" | "p12" | "kdbx" | "ovpn" => {
            return Err("it is a key or password file, and programs expect it here")
        }
        "pst" | "ost" | "vhd" | "vhdx" | "vmdk" | "vdi" | "qcow2" | "db" | "sqlite" | "mdb" | "accdb" => {
            return Err("programs open it by its location")
        }
        "exe" if is_installer(name) => Kind::Installers,
        "exe" | "com" | "scr" | "dll" | "sys" | "bat" | "cmd" | "vbs" | "ahk" => return Err("it is a program"),
        "pdf" | "doc" | "docx" | "docm" | "dot" | "dotx" | "rtf" | "odt" | "txt" | "md" | "tex" | "xls" | "xlsx"
        | "xlsm" | "xlsb" | "csv" | "tsv" | "ods" | "ppt" | "pptx" | "pptm" | "ppsx" | "odp" | "epub" | "mobi"
        | "djvu" | "xps" | "eml" | "msg" | "ics" | "vcf" | "html" | "htm" | "mht" | "mhtml" | "pages" | "numbers" => {
            Kind::Docs
        }
        "png" | "jpg" | "jpeg" | "jfif" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "heif" | "avif"
        | "svg" | "ico" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "orf" | "rw2" | "psd" | "ai" | "xcf"
        | "kra" => Kind::Images,
        "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg" | "3gp" | "flv" | "srt" | "mp3"
        | "wav" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wma" | "mid" | "midi" => Kind::Media,
        "py" | "ipynb" | "js" | "mjs" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "hpp" | "cc" | "cs" | "java"
        | "rs" | "go" | "rb" | "php" | "swift" | "kt" | "sql" | "json" | "xml" | "yml" | "yaml" | "toml" | "r"
        | "css" | "scss" | "sh" | "ps1" | "lua" | "dart" | "vue" | "svelte" => Kind::Code,
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "iso" | "msi" | "msix" | "msixbundle" | "appx"
        | "appxbundle" | "cab" | "apk" => Kind::Installers,
        _ if !programs.is_empty() => return Err("it may belong to a program on the desktop"),
        _ => Kind::Other,
    })
}

fn folder_kind(name: &str, path: &Path, names: &[String]) -> Result<Kind, &'static str> {
    // "Page.html" saved from a browser comes with a "Page_files" folder: they only work side by side
    if let Some(page) = name.to_lowercase().strip_suffix("_files") {
        if names.iter().any(|n| *n == format!("{page}.html") || *n == format!("{page}.htm")) {
            return Ok(Kind::Docs);
        }
    }
    let mut budget = 3000;
    match look_inside(path, 2, &mut budget) {
        Ok(Inside::Project) => Ok(Kind::Projects),
        Ok(Inside::Program) => Err("there is a program inside"),
        Ok(Inside::Plain) => Ok(Kind::Folders),
        Err(_) => Err("Windows does not let Deskslab look inside"),
    }
}

#[derive(PartialEq)]
enum Inside {
    Plain,
    Project,
    Program,
}

fn look_inside(dir: &Path, levels: u32, budget: &mut u32) -> io::Result<Inside> {
    const PROJECT: [&str; 17] = [
        ".git",
        ".hg",
        ".svn",
        ".venv",
        "venv",
        "node_modules",
        "package.json",
        "cargo.toml",
        "pyproject.toml",
        "requirements.txt",
        "cmakelists.txt",
        "makefile",
        "go.mod",
        "pom.xml",
        "build.gradle",
        "build.gradle.kts",
        "pubspec.yaml",
    ];
    let (mut found, mut below) = (Inside::Plain, vec![]);
    for e in fs::read_dir(dir)?.flatten() {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let name = e.file_name().to_string_lossy().to_lowercase();
        let x = ext(&name);
        if PROJECT.contains(&name.as_str()) || matches!(x.as_str(), "sln" | "csproj" | "vcxproj" | "uproject") {
            return Ok(Inside::Project);
        }
        if (x == "exe" && !is_installer(&name)) || x == "dll" {
            found = Inside::Program;
        }
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            below.push(e.path());
        }
    }
    if levels > 1 && found == Inside::Plain {
        for d in below {
            // a folder of projects is itself just a folder; a program one level down still counts
            if let Ok(Inside::Program) = look_inside(&d, levels - 1, budget) {
                return Ok(Inside::Program);
            }
        }
    }
    Ok(found)
}

// ------------------------------------------------------------------ the Workspace

/// The Workspace sits beside the Desktop folder. That keeps it on the same drive (so moving is instant), and in
/// OneDrive when the desktop is backed up there. A folder called "Workspace" that is someone else's is left alone.
pub fn choose_workspace(desktop: &Path, saved: &Path) -> PathBuf {
    let drive = |p: &Path| match p.components().next() {
        Some(Component::Prefix(d)) => d.as_os_str().to_string_lossy().to_lowercase(),
        _ => String::new(),
    };
    if saved.is_dir() && drive(saved) == drive(desktop) {
        return saved.to_path_buf();
    }
    let parent = desktop.parent().unwrap_or(desktop);
    let ours = |p: &Path| match fs::read_dir(p) {
        Ok(rd) => {
            let names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.is_empty() || FOLDERS.iter().filter(|f| names.iter().any(|n| n == *f)).count() >= 2
        }
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    };
    let first = parent.join("Workspace");
    if ours(&first) {
        return first;
    }
    (1..100)
        .map(|n| parent.join(if n == 1 { "Deskslab Workspace".to_string() } else { format!("Deskslab Workspace {n}") }))
        .find(|p| ours(p))
        .unwrap_or(first)
}

/// Create the Workspace and its folders; returns the ones that are new.
pub fn make_workspace(workspace: &Path) -> io::Result<Vec<PathBuf>> {
    let mut made = vec![];
    for dir in [workspace.to_path_buf()].into_iter().chain(FOLDERS.iter().map(|f| workspace.join(f))) {
        if !dir.is_dir() {
            fs::create_dir(&dir)?;
            made.push(dir);
        }
    }
    Ok(made)
}

/// Remove folders Deskslab made, if they are still empty. (Windows refuses to remove a folder with anything in it.)
pub fn remove_if_empty(mut dirs: Vec<PathBuf>) {
    dirs.sort_by_key(|d| std::cmp::Reverse(d.as_os_str().len()));
    for d in dirs {
        let _ = fs::remove_dir(d);
    }
}

// ------------------------------------------------------------------ moving

#[derive(Default, Debug)]
pub struct Report {
    pub moved: usize,
    pub left: Vec<Stay>,
}

const HEADER: &str = "deskslab tidy record 1";
const OPEN: &str = "tidy";
const DONE: &str = "undone";

/// Move the chosen kinds into the Workspace.
pub fn run(
    plan: &Plan,
    chosen: &dyn Fn(Kind) -> bool,
    desktop: &Path,
    workspace: &Path,
    records: &Path,
    progress: &mut dyn FnMut(usize, usize),
) -> io::Result<Report> {
    let items: Vec<&Item> = plan.items.iter().filter(|i| chosen(i.kind)).collect();
    let mut report = Report::default();
    if items.is_empty() {
        return Ok(report);
    }
    fs::create_dir_all(workspace)?;
    let mut record = Record::create(records)?; // no record, no moves
    for (n, item) in items.iter().enumerate() {
        progress(n, items.len());
        let dir = workspace.join(item.kind.folder());
        if !dir.is_dir() {
            fs::create_dir(&dir)?;
            record.line(&["made", &dir.to_string_lossy()])?;
        }
        match move_free(&desktop.join(&item.name), &dir, &item.name, &mut |to| {
            record.line(&["move", &item.name, &to.to_string_lossy()])
        })? {
            Ok(_) => report.moved += 1,
            Err(why) => report.left.push(Stay { name: item.name.clone(), why }),
        }
    }
    progress(items.len(), items.len());
    if report.moved == 0 {
        record.discard();
    }
    Ok(report)
}

/// Put back everything from one record. What can't go back now stays in the record, to try again later.
pub fn undo(record: &Path, desktop: &Path, progress: &mut dyn FnMut(usize, usize)) -> io::Result<Report> {
    let text = fs::read_to_string(record)?;
    if text.lines().next() != Some(HEADER) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a tidy record"));
    }
    let (mut moves, mut made): (Vec<(&str, &str)>, Vec<PathBuf>) = (vec![], vec![]);
    for l in text.lines().skip(1) {
        match l.split('\t').collect::<Vec<_>>()[..] {
            // a plain name only: a damaged record must not send anything outside the desktop
            ["move", name, to] if Path::new(name).components().count() == 1 && !name.contains("..") => {
                moves.push((name, to))
            }
            ["made", dir] => made.push(dir.into()),
            _ => {}
        }
    }
    let mut report = Report::default();
    let mut kept = vec![];
    let total = moves.len();
    for (n, (name, to)) in moves.into_iter().rev().enumerate() {
        progress(n, total);
        // a line without a file behind it is a move that failed, or something its owner has since moved or deleted
        if fs::symlink_metadata(to).is_err() {
            continue;
        }
        match move_free(Path::new(to), desktop, name, &mut |_| Ok(()))? {
            Ok(_) => report.moved += 1,
            Err(why) => {
                report.left.push(Stay { name: name.into(), why });
                kept.push(format!("move\t{name}\t{to}"));
            }
        }
    }
    progress(total, total);
    if kept.is_empty() {
        remove_if_empty(made);
        fs::rename(record, record.with_extension(DONE))?;
    } else {
        kept.reverse();
        let made = made.iter().map(|d| format!("made\t{}", d.display()));
        let lines: Vec<String> = [HEADER.to_string()].into_iter().chain(made).chain(kept).collect();
        let new = record.with_extension("new");
        fs::write(&new, lines.join("\r\n") + "\r\n")?;
        fs::rename(&new, record)?;
    }
    Ok(report)
}

/// Records that can still be undone, newest first.
pub fn open_records(records: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(records)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == OPEN))
        .collect();
    v.sort();
    v.reverse();
    v
}

struct Record {
    path: PathBuf,
    file: File,
}

impl Record {
    fn create(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let stamp = crate::log::now().replace([':', ' '], "-");
        for n in 0..100 {
            let path = dir.join(format!("{stamp}-{n:02}.{OPEN}"));
            match File::options().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    let mut r = Self { path, file };
                    r.line(&[HEADER])?;
                    return Ok(r);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// Append a line and wait until it is really on the disk.
    fn line(&mut self, parts: &[&str]) -> io::Result<()> {
        self.file.write_all((parts.join("\t") + "\r\n").as_bytes())?;
        self.file.sync_data()
    }

    fn discard(self) {
        drop(self.file);
        let _ = fs::remove_file(self.path);
    }
}

/// Move `from` into `dir` as `name`, or as `name (2)` and so on if that is taken. `before` runs ahead of each try.
/// The outer error stops everything (the record can't be written); the inner one is about this item only.
fn move_free(
    from: &Path,
    dir: &Path,
    name: &str,
    before: &mut dyn FnMut(&Path) -> io::Result<()>,
) -> io::Result<Result<PathBuf, String>> {
    let is_dir = from.is_dir();
    for n in 1..1000 {
        let to = dir.join(match (n, name.rsplit_once('.')) {
            (1, _) => name.to_string(),
            (_, Some((s, e))) if !is_dir && !s.is_empty() => format!("{s} ({n}).{e}"),
            _ => format!("{name} ({n})"),
        });
        if fs::symlink_metadata(&to).is_ok() {
            continue;
        }
        before(&to)?;
        match rename_only(from, &to) {
            Ok(()) => return Ok(Ok(to)),
            Err(80 | 183) => continue, // something took the name in the meantime
            Err(code) => return Ok(Err(reason(code))),
        }
    }
    Ok(Err("too many things have the same name".into()))
}

/// Rename, and nothing else: never replaces a file and never copies to another drive.
fn rename_only(from: &Path, to: &Path) -> Result<(), u32> {
    let (f, t) = (wide(from), wide(to));
    unsafe { MoveFileExW(PCWSTR(f.as_ptr()), PCWSTR(t.as_ptr()), MOVE_FILE_FLAGS(0)) }
        .map_err(|e| e.code().0 as u32 & 0xFFFF)
}

/// A path for the Windows API that may be longer than 260 characters.
fn wide(p: &Path) -> Vec<u16> {
    let s = p.as_os_str().to_string_lossy();
    let prefix = if s.starts_with("\\\\?\\") {
        ""
    } else if s.starts_with("\\\\") {
        "\\\\?\\UNC\\"
    } else {
        "\\\\?\\"
    };
    let skip = if prefix.ends_with("UNC\\") { 2 } else { 0 };
    // in this form Windows takes every character as it is, so "/" would be part of a name
    let path = p.as_os_str().encode_wide().skip(skip).map(|c| if c == b'/' as u16 { b'\\' as u16 } else { c });
    prefix.encode_utf16().chain(path).chain([0]).collect()
}

fn reason(code: u32) -> String {
    match code {
        32 | 33 => "it is open in another program".into(),
        5 => "Windows did not allow it (it may be open, or protected)".into(),
        2 | 3 => "it is no longer there".into(),
        17 => "it is on another drive".into(),
        112 => "the disk is full".into(),
        206 => "its name is too long".into(),
        362..=404 => "OneDrive is not ready; try again when it has finished syncing".into(),
        n => format!("Windows error {n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A throwaway folder with a desktop in it.
    struct Pc(PathBuf);
    impl Pc {
        fn new() -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!("deskslab-test-{}-{n}", std::process::id()));
            fs::create_dir_all(root.join("Desktop")).unwrap();
            Self(root)
        }
        fn at(&self, s: &str) -> PathBuf {
            self.0.join(s)
        }
        fn file(&self, s: &str) -> PathBuf {
            let p = self.0.join(s);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, s).unwrap();
            p
        }
        fn scan(&self) -> Plan {
            scan(&self.at("Desktop"), &Around::default()).unwrap()
        }
        fn tidy(&self, plan: &Plan, chosen: &dyn Fn(Kind) -> bool) -> Report {
            run(plan, chosen, &self.at("Desktop"), &self.at("Workspace"), &self.at("records"), &mut |_, _| {}).unwrap()
        }
        fn undo(&self) -> Report {
            let r = open_records(&self.at("records"));
            undo(&r[0], &self.at("Desktop"), &mut |_, _| {}).unwrap()
        }
        /// Every file and folder below `s`, with file contents.
        fn tree(&self, s: &str) -> Vec<String> {
            fn go(dir: &Path, root: &Path, out: &mut Vec<String>) {
                for e in fs::read_dir(dir).unwrap().flatten() {
                    let p = e.path();
                    let rel = p.strip_prefix(root).unwrap().display().to_string();
                    if p.is_dir() {
                        out.push(rel + "\\");
                        go(&p, root, out);
                    } else {
                        out.push(format!("{rel}={}", String::from_utf8_lossy(&fs::read(&p).unwrap())));
                    }
                }
            }
            let mut v = vec![];
            if self.at(s).is_dir() {
                go(&self.at(s), &self.at(s), &mut v);
            }
            v.sort();
            v
        }
    }
    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn kind_of(plan: &Plan, name: &str) -> Option<Kind> {
        plan.items.iter().find(|i| i.name == name).map(|i| i.kind)
    }
    fn why(plan: &Plan, name: &str) -> String {
        plan.stays.iter().find(|i| i.name == name).map(|s| s.why.clone()).unwrap_or_default()
    }

    #[test]
    fn paths_with_forward_slashes_work() {
        let pc = Pc::new();
        pc.file("Desktop/a.pdf");
        let root = pc.0.to_string_lossy().replace('\\', "/");
        let (from, dir) = (PathBuf::from(format!("{root}/Desktop/a.pdf")), PathBuf::from(format!("{root}/Desktop")));
        assert!(move_free(&from, &dir, "b.pdf", &mut |_| Ok(())).unwrap().is_ok());
        assert!(pc.at("Desktop/b.pdf").is_file() && !pc.at("Desktop/a.pdf").exists());
    }

    #[test]
    fn sorts_by_kind() {
        let pc = Pc::new();
        for f in ["report.PDF", "cat.jpg", "song.mp3", "main.py", "archive.zip", "AppSetup.exe", "Chrome.lnk", "x.qqq"]
        {
            pc.file(&format!("Desktop/{f}"));
        }
        pc.file("Desktop/Holiday/plan.docx");
        pc.file("Desktop/my-app/package.json");
        let p = pc.scan();
        assert!(p.stays.is_empty(), "{:?}", p.stays);
        for (n, k) in [
            ("report.PDF", Kind::Docs),
            ("cat.jpg", Kind::Images),
            ("song.mp3", Kind::Media),
            ("main.py", Kind::Code),
            ("archive.zip", Kind::Installers),
            ("AppSetup.exe", Kind::Installers),
            ("Chrome.lnk", Kind::Shortcuts),
            ("x.qqq", Kind::Other),
            ("Holiday", Kind::Folders),
            ("my-app", Kind::Projects),
        ] {
            assert_eq!(kind_of(&p, n), Some(k), "{n}");
        }
    }

    #[test]
    fn leaves_what_could_break() {
        let pc = Pc::new();
        for f in [
            "tool.exe",
            "tool.ini",
            "saves.dat",
            "video.mp4.crdownload",
            "~$letter.docx",
            "server.pem",
            "mail.pst",
            "run.bat",
        ] {
            pc.file(&format!("Desktop/{f}"));
        }
        pc.file("Desktop/Game/bin/game.exe");
        let p = pc.scan();
        assert!(p.items.is_empty(), "{:?}", p.items);
        assert_eq!(p.stays.len(), 9);
        assert!(why(&p, "Game").contains("program"));
    }

    #[test]
    fn respects_running_programs_shortcuts_and_special_folders() {
        let pc = Pc::new();
        let busy = pc.file("Desktop/Busy/a.txt");
        let target = pc.file("Desktop/notes.txt");
        pc.file("Desktop/Docs/b.txt");
        pc.file("Desktop/free.txt");
        let around = Around { running: vec![busy], targets: vec![target], keep: vec![pc.at("Desktop\\Docs")] };
        let p = scan(&pc.at("Desktop"), &around).unwrap();
        assert_eq!(p.items.len(), 1);
        assert_eq!(kind_of(&p, "free.txt"), Some(Kind::Docs));
        assert!(why(&p, "Busy").contains("running"));
        assert!(why(&p, "notes.txt").contains("shortcut"));
    }

    #[test]
    fn hidden_files_are_not_touched_or_mentioned() {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
        let pc = Pc::new();
        let f = pc.file("Desktop/desktop.ini");
        let w: Vec<u16> = f.as_os_str().encode_wide().chain([0]).collect();
        unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_ATTRIBUTE_HIDDEN).unwrap() };
        let p = pc.scan();
        assert!(p.items.is_empty() && p.stays.is_empty());
    }

    #[test]
    fn saved_web_pages_stay_together() {
        let pc = Pc::new();
        pc.file("Desktop/Page.html");
        pc.file("Desktop/Page_files/style.css");
        let p = pc.scan();
        assert_eq!(kind_of(&p, "Page_files"), Some(Kind::Docs));
        pc.tidy(&p, &|_| true);
        assert!(pc.at("Workspace/02 Docs/Page_files/style.css").is_file());
    }

    #[test]
    fn undo_restores_exactly() {
        let pc = Pc::new();
        for f in ["a.txt", "b.png", "zażółć gęślą 日本語 🌊.pdf", "no extension", ".config", "c.tar.gz"] {
            pc.file(&format!("Desktop/{f}"));
        }
        pc.file("Desktop/Trip/Day 1/photo.jpg");
        let before = pc.tree("Desktop");
        let r = pc.tidy(&pc.scan(), &|_| true);
        assert_eq!((r.moved, r.left.len()), (7, 0));
        assert!(pc.tree("Desktop").is_empty());
        let r = pc.undo();
        assert_eq!((r.moved, r.left.len()), (7, 0));
        assert_eq!(pc.tree("Desktop"), before);
        assert!(pc.tree("Workspace").is_empty(), "folders it made are gone again");
        assert!(open_records(&pc.at("records")).is_empty());
    }

    #[test]
    fn never_overwrites() {
        let pc = Pc::new();
        pc.file("Workspace/02 Docs/a.txt");
        fs::write(pc.at("Workspace/02 Docs/a.txt"), "old").unwrap();
        pc.file("Desktop/a.txt");
        pc.tidy(&pc.scan(), &|_| true);
        assert_eq!(fs::read_to_string(pc.at("Workspace/02 Docs/a.txt")).unwrap(), "old");
        assert_eq!(fs::read_to_string(pc.at("Workspace/02 Docs/a (2).txt")).unwrap(), "Desktop/a.txt");
        // a new file has taken the old place on the desktop
        fs::write(pc.at("Desktop/a.txt"), "new").unwrap();
        pc.undo();
        assert_eq!(fs::read_to_string(pc.at("Desktop/a.txt")).unwrap(), "new");
        assert_eq!(fs::read_to_string(pc.at("Desktop/a (2).txt")).unwrap(), "Desktop/a.txt");
        assert_eq!(fs::read_to_string(pc.at("Workspace/02 Docs/a.txt")).unwrap(), "old");
    }

    #[test]
    fn open_files_are_left_and_can_be_undone_later() {
        use std::os::windows::fs::OpenOptionsExt;
        let pc = Pc::new();
        pc.file("Desktop/free.txt");
        let locked = pc.file("Desktop/locked.txt");
        let hold = File::options().read(true).share_mode(1).open(locked).unwrap();
        let r = pc.tidy(&pc.scan(), &|_| true);
        assert_eq!((r.moved, r.left.len()), (1, 1));
        assert!(r.left[0].why.contains("open in another program"), "{}", r.left[0].why);
        drop(hold);
        // the other way round: open while undoing, so it stays in the record for the next try
        let hold = File::options().read(true).share_mode(1).open(pc.at("Workspace/02 Docs/free.txt")).unwrap();
        assert_eq!(pc.undo().left.len(), 1);
        drop(hold);
        assert_eq!(open_records(&pc.at("records")).len(), 1);
        assert_eq!(pc.undo().moved, 1);
        assert!(pc.at("Desktop/free.txt").is_file());
    }

    #[test]
    fn only_chosen_kinds_move() {
        let pc = Pc::new();
        pc.file("Desktop/a.txt");
        pc.file("Desktop/App.lnk");
        pc.tidy(&pc.scan(), &Kind::on_by_default);
        assert_eq!(pc.tree("Desktop"), ["App.lnk=Desktop/App.lnk"]);
    }

    #[test]
    fn undo_survives_a_power_cut_and_missing_files() {
        let pc = Pc::new();
        pc.file("Desktop/a.txt");
        pc.file("Desktop/b.txt");
        pc.tidy(&pc.scan(), &|_| true);
        fs::remove_file(pc.at("Workspace/02 Docs/b.txt")).unwrap(); // its owner deleted it
        let rec = open_records(&pc.at("records")).remove(0);
        let mut f = File::options().append(true).open(rec).unwrap();
        f.write_all(b"move\tnever.txt\tC:\\nowhere\\never.txt\r\nmove\tha").unwrap(); // the last write was cut short
        drop(f);
        assert_eq!(pc.undo().moved, 1);
        assert_eq!(pc.tree("Desktop"), ["a.txt=Desktop/a.txt"]);
    }

    #[test]
    fn a_tampered_record_cannot_write_outside_the_desktop() {
        let pc = Pc::new();
        let precious = pc.file("Elsewhere/x.txt");
        fs::create_dir_all(pc.at("records")).unwrap();
        let line = format!("{HEADER}\r\nmove\t..\\..\\evil.txt\t{}\r\n", precious.display());
        fs::write(pc.at("records/1.tidy"), line).unwrap();
        assert_eq!(pc.undo().moved, 0);
        assert!(precious.is_file());
    }

    #[test]
    fn long_paths_work() {
        let pc = Pc::new();
        let long = "x".repeat(200);
        pc.file(&format!("Desktop/{long}.txt"));
        let ws = pc.at(&"w".repeat(100));
        let plan = pc.scan();
        let r = run(&plan, &|_| true, &pc.at("Desktop"), &ws, &pc.at("records"), &mut |_, _| {}).unwrap();
        assert_eq!(r.moved, 1, "{:?}", r.left);
    }

    #[test]
    fn somebody_elses_workspace_is_left_alone() {
        let pc = Pc::new();
        let desk = pc.at("Desktop");
        assert_eq!(choose_workspace(&desk, Path::new("")), pc.at("Workspace"));
        pc.file("Workspace/.metadata/eclipse.log");
        assert_eq!(choose_workspace(&desk, Path::new("")), pc.at("Deskslab Workspace"));
        make_workspace(&pc.at("Deskslab Workspace")).unwrap();
        assert_eq!(choose_workspace(&desk, Path::new("")), pc.at("Deskslab Workspace"));
    }

    #[test]
    fn links_stay() {
        let pc = Pc::new();
        fs::create_dir(pc.at("Real")).unwrap();
        // a junction needs no special rights
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(pc.at("Desktop").join("Link"))
            .arg(pc.at("Real"))
            .output()
            .unwrap();
        assert!(made.status.success());
        let p = pc.scan();
        assert!(why(&p, "Link").contains("link"));
        fs::remove_dir(pc.at("Desktop").join("Link")).unwrap();
    }
}
