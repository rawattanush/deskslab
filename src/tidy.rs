//! Tidying the desktop, and putting it back.
//!
//! The rules that keep this safe:
//! * nothing is ever deleted, overwritten or copied: things are renamed into the Workspace on the same drive,
//!   which Windows does in one step or not at all;
//! * every move is written to a record on disk *before* it happens, so it can be undone even after a power cut;
//! * anything that might stop working if it moved stays put: programs, things a program is using, things a
//!   shortcut points at, keys, virtual disks, links, hidden and system files.

use crate::paths::{self, within};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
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

    /// Its name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Docs => "docs",
            Kind::Images => "images",
            Kind::Media => "media",
            Kind::Code => "code",
            Kind::Installers => "installers",
            Kind::Folders => "folders",
            Kind::Other => "other",
            Kind::Projects => "projects",
            Kind::Shortcuts => "shortcuts",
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
}

/// The folders a new Workspace starts with.
pub const FOLDERS: [&str; 6] = ["01 Projects", "02 Docs", "03 Images", "04 Media", "05 Folders", "06 Installers"];

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub kind: Kind,
    /// It is on the desktop that all users of the PC share, not in this user's own Desktop folder.
    pub shared: bool,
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
    /// The desktop all users of the PC share. Many installers put their shortcut there.
    pub shared: PathBuf,
    /// Nobody else has an account here, so a shared shortcut is not missed by anyone.
    pub alone: bool,
}

impl Around {
    /// Look at this PC. Takes a moment: it reads every Start menu shortcut.
    pub fn here(workspace: &Path) -> Self {
        let p = paths::paths();
        let mut targets = vec![];
        for dir in [&p.desktop, &p.public_desktop] {
            crate::shell::shortcut_targets(dir, 0, &mut targets);
        }
        // the ones an earlier tidy has put away still have to work
        let tidied = workspace.join(Kind::Shortcuts.folder());
        for dir in [&p.start_menu, &p.common_start_menu, &p.pinned, &tidied] {
            crate::shell::shortcut_targets(dir, 4, &mut targets);
        }
        if let Some(path) = std::env::var_os("PATH") {
            targets.extend(std::env::split_paths(&path));
        }
        targets.retain(|t| within(t, &p.desktop) && !paths::same(t, &p.desktop));
        let mut keep = vec![p.documents.clone(), p.downloads.clone(), p.pictures.clone()];
        keep.extend([p.install.clone(), p.data.clone(), workspace.to_path_buf()]);
        keep.extend(p.personal.clone());
        keep.extend(std::env::current_exe());
        let alone = p.sandbox || crate::shell::only_user();
        Self { running: crate::shell::running_programs(), targets, keep, shared: p.public_desktop.clone(), alone }
    }
}

pub const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;

/// Decide what would happen to everything on the desktop. Changes nothing.
pub fn scan(desktop: &Path, around: &Around) -> io::Result<Plan> {
    scan_some(desktop, around, &|_| true)
}

/// The same for the things with certain names only, which saves looking into all other folders.
pub fn scan_some(desktop: &Path, around: &Around, wanted: &dyn Fn(&str) -> bool) -> io::Result<Plan> {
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
        if name.ends_with(['.', ' ']) {
            // most of Windows drops these at the end of a name, and would then find another file or none
            plan.stays.push(Stay { name, why: "its name ends in a dot or a space".into() });
            continue;
        }
        let Ok(md) = fs::symlink_metadata(e.path()) else { continue };
        if md.file_attributes() & HIDDEN_OR_SYSTEM == 0 {
            entries.push((name, e.path(), md));
        }
    }
    entries.sort_by_key(|e| e.0.to_lowercase());
    let names: Vec<String> = entries.iter().map(|e| e.0.to_lowercase()).collect();
    let programs: Vec<String> =
        names.iter().filter(|n| ext(n) == "exe" && !is_installer(n)).map(|n| stem(n).to_string()).collect();

    for (name, path, md) in entries.into_iter().filter(|e| wanted(&e.0)) {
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
            Ok(kind) => plan.items.push(Item { name, kind, shared: false }),
            Err(why) => plan.stays.push(Stay { name, why: why.into() }),
        }
    }
    scan_shared(around, wanted, &mut plan);
    Ok(plan)
}

/// Shortcuts on the shared desktop look like any other, so they are either moved too or listed with the reason.
fn scan_shared(around: &Around, wanted: &dyn Fn(&str) -> bool, plan: &mut Plan) {
    let mut names: Vec<String> = fs::read_dir(&around.shared)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| m.is_file() && m.file_attributes() & HIDDEN_OR_SYSTEM == 0))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_shortcut(n) && wanted(n))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    // moving it back later needs the right to add files there
    let open_to_us = may(&around.shared, FILE_ADD_FILE);
    for name in names {
        if !around.alone {
            plan.stays.push(Stay { name, why: "other users of this PC share it".into() });
        } else if !open_to_us || !may(&around.shared.join(&name), DELETE) {
            plan.stays.push(Stay { name, why: "shared shortcut: only an administrator can move it".into() });
        } else {
            plan.items.push(Item { name, kind: Kind::Shortcuts, shared: true });
        }
    }
}

const FILE_ADD_FILE: u32 = 0x2;
const DELETE: u32 = 0x1_0000;

/// Would Windows let us do this? Asks for the right and gives it straight back; nothing is changed.
fn may(path: &Path, right: u32) -> bool {
    open_for(path, right).is_ok()
}

/// Open a file, a folder, or a link itself, in a way that keeps nobody else from using it.
pub fn open_for(path: &Path, right: u32) -> io::Result<File> {
    const SHARE_ALL: u32 = 7;
    const FOLDERS_TOO: u32 = 0x0200_0000; // FILE_FLAG_BACKUP_SEMANTICS
    const LINKS_THEMSELVES: u32 = 0x0020_0000; // FILE_FLAG_OPEN_REPARSE_POINT
    File::options().access_mode(right).share_mode(SHARE_ALL).custom_flags(FOLDERS_TOO | LINKS_THEMSELVES).open(path)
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
        | "css" | "scss" | "sass" | "less" | "sh" | "ps1" | "lua" | "dart" | "vue" | "svelte" | "astro" | "cxx"
        | "hxx" | "cu" | "kts" | "scala" | "clj" | "groovy" | "fs" | "vb" | "pl" | "hs" | "ex" | "exs" | "erl"
        | "jl" | "zig" | "nim" | "f90" | "asm" | "ino" | "pde" | "m" | "sce" | "sci" | "sol" | "prisma" | "graphql" => {
            Kind::Code
        }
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
    match look_inside(path) {
        Ok(Inside::Project) => Ok(Kind::Projects),
        Ok(Inside::Program) => Err("there is a program inside"),
        Ok(Inside::Plain) => Ok(Kind::Folders),
        Err(_) => Err("Windows does not let Deskslab look inside"),
    }
}

#[derive(PartialEq, Debug)]
enum Inside {
    Plain,
    Project,
    Program,
}

/// How far down to look, and at how many names at most. The upper levels come first.
const LEVELS: usize = 4;
const NAMES: usize = 5000;

/// Files and folders that only a software project has.
fn marks_project(name: &str) -> bool {
    const NAMES: [&str; 51] = [
        ".git",
        ".hg",
        ".svn",
        ".gitignore",
        ".idea",
        ".venv",
        "venv",
        "pyvenv.cfg",
        "__pycache__",
        ".ipynb_checkpoints",
        "node_modules",
        "package.json",
        "tsconfig.json",
        "deno.json",
        "angular.json",
        "cargo.toml",
        "pyproject.toml",
        "requirements.txt",
        "setup.py",
        "manage.py",
        "pipfile",
        "poetry.lock",
        "uv.lock",
        "environment.yml",
        "cmakelists.txt",
        "makefile",
        "meson.build",
        "go.mod",
        "pom.xml",
        "build.xml",
        "nbproject",
        "build.gradle",
        "build.gradle.kts",
        "settings.gradle",
        "settings.gradle.kts",
        "build.sbt",
        "pubspec.yaml",
        "composer.json",
        "gemfile",
        "mix.exs",
        "package.swift",
        "platformio.ini",
        "project.godot",
        "dockerfile",
        "docker-compose.yml",
        "docker-compose.yaml",
        "compose.yml",
        "compose.yaml",
        "vite.config.js",
        "vite.config.ts",
        "next.config.js",
    ];
    NAMES.contains(&name)
        || matches!(
            ext(name).as_str(),
            "sln" | "slnx" | "csproj" | "vbproj" | "fsproj" | "vcxproj" | "uproject" | "xcodeproj" | "iml"
        )
}

/// The file a small project usually starts from, such as `main.py` or `index.html`.
fn starts_project(name: &str) -> bool {
    matches!(stem(name), "main" | "app" | "index" | "server" | "train" | "run")
        && (is_source(name) || ext(name) == "html")
}

/// A file with program text in it. Settings and data have endings of their own that prove nothing.
fn is_source(name: &str) -> bool {
    file_kind(name, &[]) == Ok(Kind::Code)
        && !matches!(ext(name).as_str(), "json" | "xml" | "yml" | "yaml" | "toml" | "sql" | "ps1")
}

/// Documents, pictures, music: what an ordinary folder is made of. A readme says nothing either way.
fn is_personal(name: &str) -> bool {
    ext(name) != "md" && matches!(file_kind(name, &[]), Ok(Kind::Docs | Kind::Images | Kind::Media))
}

/// Folders that people who write a program put its code in. Finished programs keep their scripts elsewhere.
fn is_workshop(name: &str) -> bool {
    matches!(name, "src" | "source" | "backend" | "frontend" | "server" | "client" | "cmd" | "internal" | "tests")
}

/// Python with its packages, under whatever name: made by `venv` or by Conda. Conda itself is a program.
fn is_environment(dir: &Path) -> bool {
    dir.join("pyvenv.cfg").is_file() || dir.join("conda-meta").is_dir() && !dir.join("condabin").is_dir()
}

/// Tell what a folder is by what is in it, never by what it is called. Only names are read, not contents.
fn look_inside(top: &Path) -> io::Result<Inside> {
    // per level: project marks, source files, personal files
    let (mut marks, mut code, mut own) = ([0usize; LEVELS], [0usize; LEVELS], [0usize; LEVELS]);
    let (mut starts, mut workshop, mut sources, mut programs) = (false, false, vec![], vec![]);
    let mut seen = 0;
    let mut queue = VecDeque::from([(top.to_path_buf(), 0usize, false)]);
    while let Some((dir, level, in_project)) = queue.pop_front() {
        let list = match fs::read_dir(&dir) {
            Ok(l) => l,
            Err(e) if level == 0 => return Err(e),
            Err(_) => continue,
        };
        let inside = |n: &str| dir.file_name().is_some_and(|d| d.eq_ignore_ascii_case(n));
        let assets = ["assets", "public", "static", "data", "dataset", "datasets"].iter().any(|n| inside(n));
        let (mut below, mut marks_here, mut own_here) = (vec![], 0, 0);
        let (mut code_here, mut compiled, mut programs_here) = (0, false, vec![]);
        for e in list.flatten() {
            if seen == NAMES {
                break;
            }
            seen += 1;
            let name = e.file_name().to_string_lossy().to_lowercase();
            if marks_project(&name) {
                marks_here += 1;
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                // what tools put there is not the owner's work, and holds programs of its own
                let made_by_tools = name.starts_with('.')
                    || name.ends_with("_files")
                    || matches!(name.as_str(), "node_modules" | "venv" | "__pycache__" | "site-packages");
                if level + 1 < LEVELS && !made_by_tools {
                    if is_environment(&e.path()) {
                        marks_here += 1;
                    } else {
                        below.push(e.path());
                    }
                }
            } else if is_source(&name) {
                code_here += 1;
                sources.push(stem(&name).to_string());
                starts |= level == 0 && starts_project(&name);
                compiled |=
                    matches!(ext(&name).as_str(), "c" | "cpp" | "cc" | "cxx" | "cs" | "go" | "rs" | "f90" | "asm");
            } else if (ext(&name) == "exe" && !is_installer(&name)) || ext(&name) == "dll" {
                programs_here.push(name);
            } else {
                starts |= level == 0 && starts_project(&name);
                own_here += usize::from(is_personal(&name) && !(assets && level > 0));
            }
        }
        marks[level] += marks_here;
        code[level] += code_here;
        workshop |= level == 1
            && code_here > 0
            && dir.file_name().is_some_and(|d| is_workshop(&d.to_string_lossy().to_lowercase()));
        // main.exe or output.exe next to main.cpp, and what is inside a project further down, was built there and is not a
        // program somebody installed
        programs_here.retain(|p| !(compiled && ext(p) == "exe"));
        if !in_project && !(level > 0 && marks_here > 0 && code_here > 0) {
            programs.extend(programs_here.into_iter().map(|p| (level, p)));
        }
        // a project's own data and papers, however many, don't speak against it
        let in_project = in_project || (level > 0 && marks_here > 0);
        if !in_project {
            own[level] += own_here;
        }
        queue.extend(below.into_iter().map(|d| (d, level + 1, in_project)));
    }
    programs.retain(|(_, p): &(usize, String)| !sources.iter().any(|s| s == stem(p))); // built from a source elsewhere

    let program_on_top = programs.iter().any(|p| p.0 == 0);
    if marks[0] > 0 && (!program_on_top || code[0] > 0) {
        return Ok(Inside::Project);
    }
    // "tool.exe" next to "src", or "main.py" and a tool in a folder of its own; a finished program brings libraries along
    let few_tools = programs.len() < 4 && programs.iter().all(|p| ext(&p.1) == "exe");
    if few_tools && (workshop || starts && code[0] > 0 && !program_on_top) {
        return Ok(Inside::Project);
    }
    if programs.iter().any(|p| p.0 < 2) {
        return Ok(Inside::Program);
    }
    if starts || code[0] > 0 && code[0] * 3 >= own[0] {
        return Ok(Inside::Project);
    }
    // further down, as in "Game\Binaries\Win64" or an unpacked compiler; one stray tool among many papers is not enough
    if programs.len() * 10 > own.iter().sum() {
        return Ok(Inside::Program);
    }
    // the code is further down, as in "frontend" and "backend": a project, unless it is mostly somebody's papers
    let deep = code.iter().sum::<usize>() + 5 * marks.iter().sum::<usize>();
    Ok(if deep > 0 && deep >= own.iter().sum() { Inside::Project } else { Inside::Plain })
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

/// Create the Workspace and its folders; returns the ones that are new. In a Workspace that has anything in it no folder
/// is made: its owner may have renamed or removed some on purpose. `run` makes the ones it needs.
pub fn make_workspace(workspace: &Path) -> io::Result<Vec<PathBuf>> {
    let mut made = vec![];
    if fs::read_dir(workspace).is_ok_and(|mut d| d.next().is_some()) {
        return Ok(made);
    }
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
    /// Where the moved things are now.
    pub places: Vec<PathBuf>,
    /// The record that takes these moves back.
    pub record: Option<PathBuf>,
}

impl Report {
    fn note(&mut self, name: &str, result: Result<PathBuf, String>) {
        match result {
            Ok(to) => {
                self.moved += 1;
                self.places.push(to);
            }
            Err(why) => self.left.push(Stay { name: name.into(), why }),
        }
    }

    /// Nothing moved: nothing to take back either.
    fn close(mut self, record: Record) -> Self {
        if self.moved == 0 {
            record.discard();
        } else {
            self.record = Some(record.path);
        }
        self
    }
}

const HEADER: &str = "deskslab tidy record 1";
const OPEN: &str = "tidy";
const DONE: &str = "undone";
/// The first word of a line in the record: moved from the user's own desktop, or from the shared one.
const MOVE: &str = "move";
const SHARED: &str = "shared";
/// Dropped on a folder of the side bar; with the full old path, because it can come from anywhere.
const FROM: &str = "from";
/// The second line of a record that Deskslab goes on writing for a day, as it tidies by itself.
const AUTO: &str = "auto";

/// Move the chosen kinds into the Workspace. `auto`: nobody asked for it just now.
pub fn run(
    plan: &Plan,
    chosen: &dyn Fn(Kind) -> bool,
    (desktop, shared): (&Path, &Path),
    workspace: &Path,
    records: &Path,
    auto: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> io::Result<Report> {
    let items: Vec<&Item> = plan.items.iter().filter(|i| chosen(i.kind)).collect();
    let mut report = Report::default();
    if items.is_empty() {
        return Ok(report);
    }
    if !workspace.is_absolute() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "there is no Workspace"));
    }
    fs::create_dir_all(workspace)?;
    let mut record = if auto { Record::of_today(records)? } else { Record::create(records)? }; // no record, no moves
    for (n, item) in items.iter().enumerate() {
        progress(n, items.len());
        let dir = workspace.join(item.kind.folder());
        if !dir.is_dir() {
            fs::create_dir(&dir)?;
            record.line(&["made", &dir.to_string_lossy()])?;
        }
        let (from, word) = if item.shared { (shared, SHARED) } else { (desktop, MOVE) };
        let result = move_free(&from.join(&item.name), &dir, &item.name, &mut |to| {
            record.line(&[word, &item.name, &to.to_string_lossy()])
        })?;
        report.note(&item.name, result);
    }
    progress(items.len(), items.len());
    Ok(report.close(record))
}

/// The letter of the drive a path begins with. `None` for a place in the network, which is not even looked at: asking
/// for a file there would sign this user in to somebody else's PC.
pub fn drive(path: &Path) -> Option<u8> {
    use std::path::Prefix::{Disk, VerbatimDisk};
    match path.components().next()? {
        Component::Prefix(p) => match p.kind() {
            Disk(d) | VerbatimDisk(d) if path.has_root() => Some(d.to_ascii_uppercase()),
            _ => None,
        },
        _ => None,
    }
}

/// Why something can't be dropped on the folder `dir`, as far as the two paths tell.
pub fn misfit(thing: &Path, dir: &Path) -> Option<&'static str> {
    if drive(thing).is_none() || drive(thing) != drive(dir) {
        return Some("it is on another drive");
    }
    let Some(name) = thing.file_name() else { return Some("a whole drive can't move") };
    let plain = name.to_str().is_some_and(|n| is_plain(n) && !n.ends_with(['.', ' ']));
    if !plain || thing.to_str().is_none() || thing.components().any(|c| c == Component::ParentDir) {
        return Some("its name can't be written down safely");
    }
    if thing.parent().is_some_and(|p| paths::same(p, dir)) {
        return Some("it is already there");
    }
    within(dir, thing).then_some("a folder can't go into itself")
}

/// Why something may not be dropped on the folder `dir`. `keep`: places that must not move, and what is around them.
fn refuse(thing: &Path, dir: &Path, keep: &[PathBuf]) -> Option<&'static str> {
    if let Some(why) = misfit(thing, dir) {
        return Some(why);
    }
    let Ok(md) = fs::symlink_metadata(thing) else { return Some("it is no longer there") };
    // both: what Windows calls a protected system file
    if md.file_attributes() & HIDDEN_OR_SYSTEM == HIDDEN_OR_SYSTEM {
        return Some("it belongs to Windows");
    }
    // a path can also be written in short, like C:\Users\Me\DESKTO~1; where a link leads to is not looked at
    let full = if md.file_type().is_symlink() { None } else { fs::canonicalize(thing).ok() };
    let kept = |p: &Path| keep.iter().any(|k| within(k, p));
    (kept(thing) || full.is_some_and(|f| kept(&f))).then_some("Windows or Deskslab uses this place")
}

/// Move what somebody has dropped on a folder of the side bar. The person chose the things and the place, so only
/// what can't work or can't be undone is refused.
pub fn drop_into(dir: &Path, things: &[PathBuf], keep: &[PathBuf], records: &Path) -> io::Result<Report> {
    let mut report = Report::default();
    let mut record = Record::create(records)?;
    for thing in things {
        let name = thing.file_name().unwrap_or(thing.as_os_str()).to_string_lossy();
        let result = match refuse(thing, dir, keep) {
            Some(why) => Err(why.into()),
            None => move_free(thing, dir, &name, &mut |to| {
                record.line(&[FROM, &thing.to_string_lossy(), &to.to_string_lossy()])
            })?,
        };
        report.note(&name, result);
    }
    Ok(report.close(record))
}

/// Put back everything from one record. What can't go back now stays in the record, to try again later.
/// `anywhere`: what was dropped on the side bar may go back to the folder it came from, and not only to the desktop.
pub fn undo(
    record: &Path,
    (desktop, shared): (&Path, &Path),
    anywhere: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> io::Result<Report> {
    let text = fs::read_to_string(record)?;
    if text.lines().next() != Some(HEADER) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a tidy record"));
    }
    // the line, where the thing came from, its name, where it went
    let mut moves: Vec<(&str, &Path, &str, &str)> = vec![];
    let mut made: Vec<PathBuf> = vec![];
    // no altered line sends us into the network, unless the desktop itself is there
    let near = |p: &str| drive(Path::new(p)).is_some() || drive(desktop).is_none();
    for l in text.lines().skip(1).filter(|l| l.rsplit('\t').next().is_some_and(near)) {
        match l.split('\t').collect::<Vec<_>>()[..] {
            // a damaged record must not send anything outside the desktop
            [MOVE, name, to] if is_plain(name) => moves.push((l, desktop, name, to)),
            [SHARED, name, to] if is_plain(name) => moves.push((l, shared, name, to)),
            // or, for what was dropped on the side bar, anywhere but to a folder there is on the same drive
            [FROM, from, to] => {
                let from = Path::new(from);
                let Some(name) = from.file_name().and_then(|n| n.to_str()).filter(|n| is_plain(n)) else { continue };
                let dots = from.components().any(|c| c == Component::ParentDir);
                let home = from.parent().filter(|h| !dots && drive(h).is_some() && drive(h) == drive(Path::new(to)));
                moves.push((l, home.filter(|_| anywhere).unwrap_or(desktop), name, to));
            }
            ["made", dir] => made.push(dir.into()),
            _ => {}
        }
    }
    let mut report = Report::default();
    let mut kept = vec![];
    let total = moves.len();
    for (n, (line, home, name, to)) in moves.into_iter().rev().enumerate() {
        progress(n, total);
        // a line without a file behind it is a move that failed, or something its owner has since moved or deleted
        if fs::symlink_metadata(to).is_err() {
            continue;
        }
        // asked only now: the folder may itself have come back a moment ago
        let home = if home.is_dir() { home } else { desktop };
        let result = move_free(Path::new(to), home, name, &mut |_| Ok(()))?;
        if result.is_err() {
            kept.push(line.to_string());
        }
        report.note(name, result);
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

/// Is this the name of something in a folder, and not a way out of the folder? "notes..txt" is only a name.
fn is_plain(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(n)), None) if n == name) && !name.contains(':')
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
    /// How long it was before, if it is not new.
    before: Option<u64>,
}

impl Record {
    fn create(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let stamp = crate::log::now().replace([':', ' '], "-");
        for n in 0..100 {
            let path = dir.join(format!("{stamp}-{n:02}.{OPEN}"));
            match File::options().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    let mut r = Self { path, file, before: None };
                    r.line(&[HEADER])?;
                    return Ok(r);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// What Deskslab tidies by itself comes in small portions. They share a record, so that one click puts a day of them
    /// back; but not when somebody has tidied, or dropped something, since: the last thing done is the first undone.
    fn of_today(dir: &Path) -> io::Result<Self> {
        let today = &crate::log::now()[..10];
        if let Some(path) = open_records(dir).into_iter().next() {
            let text = fs::read_to_string(&path).unwrap_or_default();
            let named = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with(today));
            if named && text.lines().take(2).eq([HEADER, AUTO]) {
                let mut file = File::options().append(true).open(&path)?;
                if !text.ends_with('\n') {
                    file.write_all(b"\r\n")?; // a power cut in the middle of a line
                }
                let before = Some(file.metadata()?.len());
                return Ok(Self { path, file, before });
            }
        }
        let mut r = Self::create(dir)?;
        r.line(&[AUTO])?;
        Ok(r)
    }

    /// Append a line and wait until it is really on the disk.
    fn line(&mut self, parts: &[&str]) -> io::Result<()> {
        self.file.write_all((parts.join("\t") + "\r\n").as_bytes())?;
        self.file.sync_data()
    }

    fn discard(self) {
        if let Some(n) = self.before {
            // the file was opened for adding only, which does not include shortening it
            let _ = File::options().write(true).open(&self.path).and_then(|f| f.set_len(n));
            return;
        }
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
            Err(code) => return Ok(Err(reason(code, from))),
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

fn reason(code: u32, from: &Path) -> String {
    // for a folder Windows gives the same answer when it may not move and when something in it is open
    let allowed = || open_for(from, DELETE).err().and_then(|e| e.raw_os_error()) != Some(5);
    match code {
        5 | 32 | 33 if from.is_dir() && allowed() => {
            "something in it is open in another program, such as an editor or a terminal".into()
        }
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
            let (desk, shared) = (self.at("Desktop"), self.at("Shared"));
            let (workspace, records) = (self.at("Workspace"), self.at("records"));
            run(plan, chosen, (&desk, &shared), &workspace, &records, false, &mut |_, _| {}).unwrap()
        }
        fn undo(&self) -> Report {
            let r = open_records(&self.at("records"));
            undo(&r[0], (&self.at("Desktop"), &self.at("Shared")), true, &mut |_, _| {}).unwrap()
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
        let around = Around {
            running: vec![busy],
            targets: vec![target],
            keep: vec![pc.at("Desktop\\Docs")],
            ..Default::default()
        };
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
    fn a_workspace_in_use_keeps_the_arrangement_of_its_owner() {
        let pc = Pc::new();
        let w = pc.at("Workspace");
        assert_eq!(make_workspace(&w).unwrap().len(), 1 + FOLDERS.len());
        fs::rename(w.join("04 Media"), w.join("Films")).unwrap();
        fs::remove_dir(w.join("06 Installers")).unwrap();
        assert!(make_workspace(&w).unwrap().is_empty());
        assert!(!w.join("04 Media").exists() && !w.join("06 Installers").exists());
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
    fn a_folder_in_use_says_so() {
        use std::os::windows::process::CommandExt;
        let pc = Pc::new();
        let open = pc.file("Desktop/GraphRAG/src/main.py");
        pc.file("Desktop/guardsql/pyproject.toml");
        let hold = File::open(open).unwrap();
        // a program that was started in the folder, as a terminal is
        let find = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32\\PING.EXE");
        let mut terminal = std::process::Command::new(find)
            .args(["-n", "60", "127.0.0.1"])
            .current_dir(pc.at("Desktop/guardsql"))
            .creation_flags(0x0800_0000) // no window
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // it opens its folder only once it runs, so wait for its first word
        std::io::Read::read_exact(terminal.stdout.as_mut().unwrap(), &mut [0]).unwrap();
        let plan = pc.scan();
        let r = pc.tidy(&plan, &|_| true);
        let _ = terminal.kill();
        let _ = terminal.wait();
        assert_eq!((plan.count(Kind::Projects), r.moved, r.left.len()), (2, 0, 2));
        assert!(r.left.iter().all(|s| s.why.contains("something in it is open")), "{:?}", r.left);
        drop(hold);
        assert_eq!(pc.tidy(&pc.scan(), &|_| true).moved, 2);
    }

    #[test]
    fn only_chosen_kinds_move() {
        let pc = Pc::new();
        pc.file("Desktop/a.txt");
        pc.file("Desktop/App.lnk");
        pc.tidy(&pc.scan(), &|k| k != Kind::Shortcuts);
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
    fn only_plain_names_are_put_back() {
        for name in ["a.txt", "report..final.pdf", "wait...what", ".config", "..hidden", "a b", "\u{1F30A}"] {
            assert!(is_plain(name), "{name}");
        }
        for name in ["", ".", "..", "..\\a", "a\\b", "a/b", "a/", "a\\.", "\\a", "C:", "C:a", "C:\\a", "a:b"] {
            assert!(!is_plain(name), "{name}");
        }
    }

    #[test]
    fn odd_names_come_back_too() {
        let pc = Pc::new();
        for f in ["report..final.pdf", "wait...what.txt", "..rc", "50%.txt", "my..trip/a.jpg", "- x.txt", "a;b & c.txt"]
        {
            pc.file(&format!("Desktop/{f}"));
        }
        let before = pc.tree("Desktop");
        assert_eq!(pc.tidy(&pc.scan(), &|_| true).moved, 7);
        assert_eq!(pc.undo().moved, 7);
        assert_eq!(pc.tree("Desktop"), before);
    }

    #[test]
    fn names_windows_shortens_stay() {
        let pc = Pc::new();
        pc.file("Desktop/a.txt");
        for n in ["a.txt.", "b "] {
            fs::write(PathBuf::from(format!("\\\\?\\{}\\{n}", pc.at("Desktop").display())), n).unwrap();
        }
        let p = pc.scan();
        assert_eq!((p.items.len(), p.stays.len()), (1, 2));
        for n in ["a.txt.", "b "] {
            fs::remove_file(PathBuf::from(format!("\\\\?\\{}\\{n}", pc.at("Desktop").display()))).unwrap();
        }
    }

    #[test]
    fn long_paths_work() {
        let pc = Pc::new();
        let long = "x".repeat(200);
        pc.file(&format!("Desktop/{long}.txt"));
        let ws = pc.at(&"w".repeat(100));
        let plan = pc.scan();
        let r =
            run(&plan, &|_| true, (&pc.at("Desktop"), &pc.at("Shared")), &ws, &pc.at("records"), false, &mut |_, _| {})
                .unwrap();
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
    fn projects_are_known_by_what_is_in_them() {
        let pc = Pc::new();
        let folders: [(&str, &[&str], Inside); 43] = [
            // names that say nothing, contents that do
            ("Constitutional", &["constitution.pdf", "ask.py", "embed.py"], Inside::Project),
            ("papers and code", &["a.pdf", "b.pdf", "c.pdf", "d.pdf", "e.pdf", "main.py"], Inside::Project),
            ("odd env", &["my-env/pyvenv.cfg", "my-env/Scripts/python.exe", "notes.txt"], Inside::Project),
            ("dot env", &[".venv/Scripts/python.exe", "a.pdf"], Inside::Project),
            ("notebook", &["Untitled.ipynb", "data.csv"], Inside::Project),
            ("site", &["index.html", "logo.png", "me.jpg"], Inside::Project),
            ("java", &["src/com/me/Main.java"], Inside::Project),
            ("two halves", &["frontend/package.json", "backend/app/server.go", "report.pdf"], Inside::Project),
            ("homework", &["sort.c", "sort.exe", "a.exe", "output_c.exe"], Inside::Project),
            ("build folder", &["src/sort.c", "output/sort.exe"], Inside::Project),
            ("vs", &["Thing.sln", "Thing/bin/Debug/Thing.dll", "Thing/Program.cs"], Inside::Project),
            (
                "much data",
                &["sheet.xlsx", "ingest/pyproject.toml", "ingest/a.py", "ingest/raw/1.txt", "ingest/raw/2.txt"]
                    .iter()
                    .chain(&["ingest/raw/3.txt", "ingest/raw/4.txt", "ingest/raw/5.txt", "ingest/raw/6.txt"])
                    .chain(&["ingest/raw/7.txt", "ingest/raw/8.txt", "ingest/raw/9.txt"])
                    .copied()
                    .collect::<Vec<_>>(),
                Inside::Project,
            ),
            ("dataset", &["train.py", "data/1.jpg", "data/2.jpg", "data/3.jpg", "data/4.jpg"], Inside::Project),
            ("conda", &["notes.txt", "env/python.exe", "env/python312.dll", "env/conda-meta/history"], Inside::Project),
            ("conda 2", &["src/graph.py", "graph-env/python.exe", "graph-env/conda-meta/history"], Inside::Project),
            ("guard", &["guard.exe", "README.md", "src/parser.py", "src/rules.py"], Inside::Project),
            ("guard 2", &["guard.exe", "Cargo.toml", "src/lib.rs", "tests/a.rs"], Inside::Project),
            ("with a tool", &["main.py", "bin/pandoc.exe"], Inside::Project),
            // Conda itself, and finished programs that bring some source along
            ("conda-env", &["python.exe", "python312.dll", "conda-meta/history", "Lib/os.py"], Inside::Program),
            (
                "my tools",
                &["conda/python.exe", "conda/conda-meta/history", "conda/condabin/conda.bat"],
                Inside::Program,
            ),
            ("Portable 2", &["main.py", "python/python.exe", "python/python312.dll"], Inside::Program),
            ("App 3", &["App.exe", "core.dll", "src/plugin.js"], Inside::Program),
            ("Tools 2", &["a.exe", "b.exe", "c.exe", "d.exe", "src/x.c"], Inside::Program),
            ("Portable", &["run.bat", "python/python.exe", "python/python312.dll", "app/main.py"], Inside::Program),
            // not projects
            ("my python project", &["plan.docx"], Inside::Plain),
            ("college", &["a.pdf", "b.pdf", "c.pdf", "d.pdf", "e.pdf", "lab/x.py"], Inside::Plain),
            ("one script", &["a.jpg", "b.jpg", "c.jpg", "d.jpg", "resize.py"], Inside::Plain),
            ("saved", &["Page.html", "Page_files/a.js", "Page_files/b.css"], Inside::Plain),
            ("exports", &["a.json", "b.xml"], Inside::Plain),
            ("empty-ish", &["x.qqq"], Inside::Plain),
            // programs stay, also when there are scripts inside
            ("Game", &["game.exe", "scripts/ai.lua", "scripts/ui.lua"], Inside::Program),
            ("Game 2", &["bin/game.exe", "mods/a.py"], Inside::Program),
            ("App", &["App.exe", "resources/app/package.json", "resources/app/main.js"], Inside::Program),
            ("App 2", &["App.exe", "package.json"], Inside::Program),
            ("Game 3", &["Game/Binaries/Win64/Game.exe", "Game/Content/a.pak"], Inside::Program),
            ("jdk", &["jdk-21/bin/java.exe", "jdk-21/include/jni.h", "jdk-21/lib/src.zip"], Inside::Program),
            ("gcc", &["gcc/mingw64/bin/gcc.exe", "gcc/mingw64/include/stdio.h"], Inside::Program),
            ("tools", &["nodejs/node.exe", "nodejs/node_modules/npm/index.js"], Inside::Program),
            // but not what a project further down has built
            ("shop", &["backend/go.mod", "backend/main.go", "backend/server.exe", "web/index.html"], Inside::Project),
            ("term", &["sem 3/lab 1/a.c", "sem 3/lab 1/output.exe", "sem 3/lab 2/b.c"], Inside::Project),
            ("tool", &["main.py", "dist/Tool/Tool.exe", "dist/Tool/lib/python311.dll"], Inside::Project),
            ("solution", &["work/Thing/Thing.csproj", "work/Thing/bin/Debug/Other.exe"], Inside::Project),
            (
                "papers",
                &["1.pdf", "2.pdf", "3.pdf", "4.pdf", "5.pdf", "6.pdf", "7.pdf", "8.pdf", "9.pdf", "10.pdf"]
                    .iter()
                    .chain(&["old/lab/putty.exe"])
                    .copied()
                    .collect::<Vec<_>>(),
                Inside::Plain,
            ),
        ];
        for (name, files, expected) in folders {
            for f in files {
                pc.file(&format!("Desktop/{name}/{f}"));
            }
            assert_eq!(look_inside(&pc.at("Desktop").join(name)).unwrap(), expected, "{name}");
        }
    }

    #[test]
    fn dropped_things_move_and_go_back_to_where_they_were() {
        let pc = Pc::new();
        for f in ["Downloads/a.pdf", "Downloads/Set/b.txt", "Desktop/c.txt", "Workspace/02 Docs/a.pdf"] {
            pc.file(f);
        }
        let before = ["Downloads", "Desktop", "Workspace"].map(|d| pc.tree(d));
        let (docs, records) = (pc.at("Workspace/02 Docs"), pc.at("records"));
        let things = ["Downloads/a.pdf", "Downloads/Set", "Desktop/c.txt"].map(|f| pc.at(f));
        let r = drop_into(&docs, &things, &[], &records).unwrap();
        assert_eq!((r.moved, r.left.len()), (3, 0));
        assert_eq!(fs::read_to_string(docs.join("a.pdf")).unwrap(), "Workspace/02 Docs/a.pdf", "nothing is replaced");
        assert!(docs.join("a (2).pdf").is_file() && docs.join("Set/b.txt").is_file());
        assert_eq!(r.places.len(), 3);
        assert_eq!(pc.undo().moved, 3);
        assert_eq!(["Downloads", "Desktop", "Workspace"].map(|d| pc.tree(d)), before);

        // with administrator rights a record, which any program can write, is not trusted with other folders
        drop_into(&docs, &[pc.at("Downloads/a.pdf")], &[], &records).unwrap();
        let desks = (&*pc.at("Desktop"), &*pc.at("Shared"));
        undo(&open_records(&records)[0], desks, false, &mut |_, _| {}).unwrap();
        assert!(pc.at("Desktop/a.pdf").is_file() && !pc.at("Downloads/a.pdf").exists());

        // the folder it came from has been deleted since
        drop_into(&docs, &[pc.at("Downloads/Set/b.txt")], &[], &records).unwrap();
        fs::remove_dir_all(pc.at("Downloads")).unwrap();
        assert_eq!(pc.undo().moved, 1);
        assert!(pc.at("Desktop/b.txt").is_file());
    }

    #[test]
    fn a_folder_and_something_from_inside_it_go_back_together() {
        for inner_first in [true, false] {
            let pc = Pc::new();
            let (set, a, deep) =
                (pc.file("Somewhere/Set/b.txt"), pc.file("Somewhere/Set/a.txt"), pc.file("Somewhere/Set/x/c.txt"));
            let set = set.parent().unwrap().to_path_buf();
            fs::create_dir_all(pc.at("Workspace")).unwrap();
            let mut things = vec![deep.clone(), a.clone(), set.clone()];
            if !inner_first {
                things.reverse();
            }
            let moved = drop_into(&pc.at("Workspace"), &things, &[], &pc.at("records")).unwrap().moved;
            assert_eq!(moved, if inner_first { 3 } else { 1 }); // with the folder, what is in it has already moved
            pc.undo();
            assert!(a.is_file() && deep.is_file() && set.join("b.txt").is_file(), "inner first: {inner_first}");
            assert!(!pc.at("Desktop/a.txt").exists() && !pc.at("Desktop/c.txt").exists());
        }
    }

    #[test]
    fn drops_that_make_no_sense_are_refused() {
        let pc = Pc::new();
        pc.file("Workspace/02 Docs/a.pdf");
        pc.file("Desktop/b.pdf");
        let (docs, keep) = (pc.at("Workspace/02 Docs"), [pc.at("Desktop"), pc.at("Workspace")]);
        let c = docs.components().next().unwrap().as_os_str().to_string_lossy().into_owned();
        let other = if c.starts_with(['Q', 'q']) { "R:" } else { "Q:" };
        for (thing, why) in [
            (docs.join("a.pdf"), "already there"),
            (docs.clone(), "into itself"),
            (pc.at("Workspace"), "into itself"),
            (pc.at("Desktop"), "uses this place"),
            (pc.at("nothing.txt"), "no longer there"),
            (pc.at("Desktop/../Desktop/b.pdf"), "written down"),
            (pc.at("Desktop/b.pdf."), "written down"),
            (format!("{c}\\").into(), "a whole drive"),
            (format!("{other}\\x.txt").into(), "another drive"),
            ("\\\\server\\share\\x.txt".into(), "another drive"),
            ("\\\\?\\UNC\\server\\share\\x.txt".into(), "another drive"),
            ("\\\\.\\PhysicalDrive0".into(), "another drive"),
            ("b.pdf".into(), "another drive"),
            ("".into(), "another drive"),
        ] {
            let r = drop_into(&docs, std::slice::from_ref(&thing), &keep, &pc.at("records")).unwrap();
            assert_eq!(r.moved, 0, "{thing:?}");
            assert!(r.left[0].why.contains(why), "{thing:?}: {:?}", r.left);
        }
        assert!(open_records(&pc.at("records")).is_empty());
        assert!(pc.at("Desktop/b.pdf").is_file());
    }

    #[test]
    fn a_short_name_does_not_hide_a_folder_that_must_stay() {
        use windows::Win32::Storage::FileSystem::GetShortPathNameW;
        let pc = Pc::new();
        pc.file("My own documents/a.txt");
        fs::create_dir_all(pc.at("Workspace")).unwrap();
        let long = fs::canonicalize(pc.at("My own documents")).unwrap();
        let mut buf = [0u16; 512];
        let n = unsafe { GetShortPathNameW(PCWSTR(wide(&long).as_ptr()), Some(&mut buf)) } as usize;
        let short = PathBuf::from(String::from_utf16_lossy(&buf[..n]).trim_start_matches("\\\\?\\"));
        let r = drop_into(&pc.at("Workspace"), &[short], &[long], &pc.at("records")).unwrap();
        assert!(r.moved == 0 && r.left[0].why.contains("uses this place"), "{r:?}");
    }

    #[test]
    fn a_damaged_record_of_drops_harms_nothing() {
        let pc = Pc::new();
        let to = pc.file("Workspace/a.txt").display().to_string();
        fs::create_dir_all(pc.at("records")).unwrap();
        let far = pc.at("Desktop/../../far.txt").display().to_string();
        for from in ["\\\\server\\share\\a.txt", "a.txt", "..\\a.txt", "", "C:", &far, "Q:\\a.txt"] {
            fs::write(pc.at("records/1.tidy"), format!("{HEADER}\r\nfrom\t{from}\t{to}\r\n")).unwrap();
            pc.undo();
            // at worst it is on the desktop
            let there = [pc.at("Workspace/a.txt"), pc.at("Desktop/a.txt"), pc.at("Desktop/far.txt")];
            let at = there.iter().find(|p| p.is_file()).unwrap_or_else(|| panic!("{from}"));
            fs::rename(at, pc.at("Workspace/a.txt")).unwrap();
        }
        // places in the network are not even asked for: that would take seconds, and sign this user in there
        let start = std::time::Instant::now();
        let far = "\\\\192.0.2.1\\share\\a.txt";
        let lines = format!("{HEADER}\r\nmove\ta.txt\t{far}\r\nfrom\t{to}\t{far}\r\nmade\t{far}\r\n");
        fs::write(pc.at("records/1.tidy"), lines).unwrap();
        assert_eq!(pc.undo().moved, 0);
        assert!(start.elapsed().as_secs() < 2);
    }

    #[test]
    fn a_day_of_tidying_by_itself_is_one_record() {
        let pc = Pc::new();
        let by_itself = || {
            let (desk, shared) = (pc.at("Desktop"), pc.at("Shared"));
            let (ws, records) = (pc.at("Workspace"), pc.at("records"));
            run(&pc.scan(), &|_| true, (&desk, &shared), &ws, &records, true, &mut |_, _| {}).unwrap()
        };
        let records = || open_records(&pc.at("records"));
        pc.file("Desktop/a.txt");
        by_itself();
        pc.file("Desktop/b.txt");
        // the power went out in the middle of a line
        File::options().append(true).open(&records()[0]).unwrap().write_all(b"move\tb.t").unwrap();
        by_itself();
        assert_eq!(records().len(), 1);
        // nothing can move: the record is as it was
        let text = fs::read_to_string(&records()[0]).unwrap();
        let open = File::options().read(true).share_mode(1).open(pc.file("Desktop/c.txt")).unwrap();
        assert_eq!(by_itself().moved, 0);
        assert_eq!(fs::read_to_string(&records()[0]).unwrap(), text);
        drop(open);
        // what somebody does in between has a record of its own, and is undone first
        std::thread::sleep(std::time::Duration::from_millis(1100));
        pc.tidy(&pc.scan(), &|_| true);
        assert_eq!(records().len(), 2);
        assert_eq!(pc.undo().moved, 1);
        assert_eq!(pc.undo().moved, 2);
        assert_eq!(pc.tree("Desktop"), ["a.txt=Desktop/a.txt", "b.txt=Desktop/b.txt", "c.txt=Desktop/c.txt"]);
        assert!(records().is_empty());
    }

    #[test]
    fn a_moved_project_comes_back_whole() {
        let pc = Pc::new();
        for f in [".git/HEAD", "venv/Scripts/python.exe", "src/deep/er/still/main.py", "law.pdf"] {
            pc.file(&format!("Desktop/Constitutional/{f}"));
        }
        let before = pc.tree("Desktop");
        pc.tidy(&pc.scan(), &|_| true);
        assert!(pc.at("Workspace/01 Projects/Constitutional/.git/HEAD").is_file());
        pc.undo();
        assert_eq!(pc.tree("Desktop"), before);
    }

    #[test]
    fn shared_shortcuts_move_and_go_back_to_the_shared_desktop() {
        let pc = Pc::new();
        pc.file("Desktop/App.lnk");
        pc.file("Shared/App.lnk");
        pc.file("Shared/VLC.lnk");
        pc.file("Shared/readme.txt"); // not a shortcut: not ours to touch
        let (before, before_shared) = (pc.tree("Desktop"), pc.tree("Shared"));
        let around = |alone| Around { shared: pc.at("Shared"), alone, ..Default::default() };
        let p = scan(&pc.at("Desktop"), &around(false)).unwrap();
        assert_eq!((p.items.len(), p.stays.len()), (1, 2));
        assert!(why(&p, "VLC.lnk").contains("other users"));
        let p = scan(&pc.at("Desktop"), &around(true)).unwrap();
        assert_eq!((p.items.len(), p.stays.len()), (3, 0));
        assert_eq!(pc.tidy(&p, &|_| true).moved, 3);
        assert_eq!(pc.tree("Shared"), ["readme.txt=Shared/readme.txt"]);
        assert!(pc.at("Workspace/Shortcuts/App (2).lnk").is_file());
        pc.undo();
        assert_eq!((pc.tree("Desktop"), pc.tree("Shared")), (before, before_shared));
    }

    #[test]
    fn shared_shortcuts_windows_protects_are_explained() {
        let pc = Pc::new();
        let f = pc.file("Shared/VLC.lnk");
        // a file somebody holds without sharing it can't be opened for moving, like one without the right to
        let _hold = File::options().read(true).share_mode(1).open(f).unwrap();
        let around = Around { shared: pc.at("Shared"), alone: true, ..Default::default() };
        let p = scan(&pc.at("Desktop"), &around).unwrap();
        assert!(p.items.is_empty() && why(&p, "VLC.lnk").contains("administrator"));
    }

    #[test]
    fn links_stay() {
        let pc = Pc::new();
        fs::create_dir(pc.at("Real")).unwrap();
        // a junction needs no special rights
        use std::os::windows::process::CommandExt;
        let made = std::process::Command::new("cmd")
            .creation_flags(0x0800_0000) // no window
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
