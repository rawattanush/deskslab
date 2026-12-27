//! Where everything lives, on any PC.
//!
//! Folders come from Windows itself (known folders), never from guesses like `C:\Users\NAME\Desktop`: OneDrive,
//! company policies and people move them.
//!
//! With `DESKSLAB_SANDBOX=DIR` set, every folder is inside DIR and registry entries go to a test key, so setup,
//! tidying and removal can be tried without touching the real desktop.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::core::{GUID, PWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::Win32::UI::Shell::*;

pub const EXE: &str = "Deskslab.exe";

pub struct Paths {
    pub desktop: PathBuf,
    /// Shortcuts every user of the PC sees. Only read: changing it needs administrator rights.
    pub public_desktop: PathBuf,
    pub documents: PathBuf,
    pub downloads: PathBuf,
    pub pictures: PathBuf,
    /// Other personal folders (Music, Videos, the profile itself); the tidy-up never moves any of these.
    pub personal: Vec<PathBuf>,
    pub start_menu: PathBuf,
    pub common_start_menu: PathBuf,
    /// Pinned taskbar and Start shortcuts.
    pub pinned: PathBuf,
    /// The installed program: `%LOCALAPPDATA%\Programs\Deskslab`.
    pub install: PathBuf,
    /// Settings, undo records and drawn wallpapers: `%LOCALAPPDATA%\Deskslab`.
    pub data: PathBuf,
    pub sandbox: bool,
}

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p: PWSTR = SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, HANDLE::default()).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty()).map(PathBuf::from)
    }
}

impl Paths {
    fn real() -> Self {
        let home = known(&FOLDERID_Profile)
            .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public"));
        let get = |id: &GUID, sub: &str| known(id).unwrap_or_else(|| home.join(sub));
        let local = get(&FOLDERID_LocalAppData, "AppData\\Local");
        let roaming = get(&FOLDERID_RoamingAppData, "AppData\\Roaming");
        Self {
            desktop: get(&FOLDERID_Desktop, "Desktop"),
            public_desktop: known(&FOLDERID_PublicDesktop).unwrap_or_default(),
            documents: get(&FOLDERID_Documents, "Documents"),
            downloads: get(&FOLDERID_Downloads, "Downloads"),
            pictures: get(&FOLDERID_Pictures, "Pictures"),
            personal: vec![get(&FOLDERID_Music, "Music"), get(&FOLDERID_Videos, "Videos"), home.clone()],
            start_menu: get(&FOLDERID_Programs, "AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs"),
            common_start_menu: known(&FOLDERID_CommonPrograms).unwrap_or_default(),
            pinned: roaming.join("Microsoft\\Internet Explorer\\Quick Launch"),
            install: local.join("Programs\\Deskslab"),
            data: local.join("Deskslab"),
            sandbox: false,
        }
    }

    pub fn sandboxed(root: &Path) -> Self {
        let at = |s: &str| root.join(s);
        Self {
            desktop: at("Desktop"),
            public_desktop: at("Public Desktop"),
            documents: at("Documents"),
            downloads: at("Downloads"),
            pictures: at("Pictures"),
            personal: vec![at("Music"), at("Videos"), root.to_path_buf()],
            start_menu: at("Start Menu"),
            common_start_menu: at("Common Start Menu"),
            pinned: at("Quick Launch"),
            install: at("Programs\\Deskslab"),
            data: at("Data\\Deskslab"),
            sandbox: true,
        }
    }

    pub fn installed_exe(&self) -> PathBuf {
        self.install.join(EXE)
    }

    pub fn is_installed(&self) -> bool {
        self.installed_exe().is_file() && self.data.join("settings.ini").is_file()
    }

    /// The registry branch that holds `Microsoft\Windows\CurrentVersion\...` for this user.
    pub fn registry(&self) -> &'static str {
        if self.sandbox {
            "Software\\Deskslab-Sandbox"
        } else {
            "Software"
        }
    }
}

/// For people to read: `Name\Workspace` rather than `C:\Users\Name\Workspace`.
pub fn short(p: &Path) -> String {
    let users = paths().personal.last().and_then(|home| home.parent());
    users.and_then(|u| p.strip_prefix(u).ok()).unwrap_or(p).display().to_string()
}

pub fn paths() -> &'static Paths {
    static PATHS: OnceLock<Paths> = OnceLock::new();
    PATHS.get_or_init(|| match std::env::var_os("DESKSLAB_SANDBOX").filter(|v| !v.is_empty()) {
        Some(root) => Paths::sandboxed(Path::new(&root)),
        None => Paths::real(),
    })
}

/// `C:\Windows\explorer.exe`, by its full path so nothing else with that name can be started.
pub fn explorer() -> PathBuf {
    let mut buf = [0u16; 260];
    let n = unsafe { GetWindowsDirectoryW(Some(&mut buf)) } as usize;
    let dir = if n > 0 && n < buf.len() { String::from_utf16_lossy(&buf[..n]) } else { "C:\\Windows".into() };
    PathBuf::from(dir).join("explorer.exe")
}

/// Compare paths the way Windows does: letter case does not matter.
pub fn same(a: &Path, b: &Path) -> bool {
    lower(a) == lower(b)
}

/// Is `path` the folder `dir`, or somewhere inside it?
pub fn within(path: &Path, dir: &Path) -> bool {
    let (p, d) = (lower(path), lower(dir));
    let d = d.trim_end_matches('\\');
    !d.is_empty() && p.strip_prefix(d).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
}

fn lower(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
    s.strip_prefix("\\\\?\\").unwrap_or(&s).trim_end_matches('\\').to_string()
}

/// Put a new file in the place of the old one. Another program may be opening that one in this very moment, a virus scanner
/// or a backup, and then Windows refuses: so try again for a moment before giving up.
pub fn replace(new: &Path, old: &Path) -> std::io::Result<()> {
    for _ in 0..20 {
        match std::fs::rename(new, old) {
            // 5: access denied, 32: in use
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32)) => {
                std::thread::sleep(std::time::Duration::from_millis(15))
            }
            r => return r,
        }
    }
    std::fs::rename(new, old)
}

/// An empty folder for a test. A test that was ended by force leaves its folder behind, and Windows gives the number of an
/// old process to a new one: so what is there goes first.
#[cfg(test)]
pub fn empty(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("deskslab-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    assert!(std::fs::read_dir(&d).unwrap().next().is_none(), "{} is not empty", d.display());
    d
}

/// Make a folder that leads elsewhere, for a test. That needs no special rights.
#[cfg(test)]
pub fn link(at: &Path, to: &Path) {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("cmd");
    let said = c.creation_flags(0x0800_0000).args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap(); // no window
    let there = std::fs::symlink_metadata(at).is_ok_and(|m| m.file_type().is_symlink());
    assert!(there, "no link at {}: {}", at.display(), String::from_utf8_lossy(&said.stderr));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_somebody_is_reading_is_replaced_a_moment_later() {
        use std::os::windows::fs::OpenOptionsExt;
        use std::time::{Duration, Instant};
        let d = empty("replace");
        let (new, old) = (d.join("a.new"), d.join("a.txt"));
        let text = |p: &Path| std::fs::read_to_string(p).unwrap();
        // as most programs open a file: others may read and write it, but not replace it
        let hold = || std::fs::OpenOptions::new().read(true).share_mode(3).open(&old).unwrap();
        std::fs::write(&old, "old").unwrap();
        std::fs::write(&new, "new").unwrap();
        let reader = hold();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            drop(reader);
        });
        replace(&new, &old).unwrap();
        t.join().unwrap();
        assert_eq!((text(&old).as_str(), new.exists()), ("new", false));
        // somebody who never lets go: an error, soon, and nothing is lost
        std::fs::write(&new, "newer").unwrap();
        let reader = hold();
        let start = Instant::now();
        assert!(replace(&new, &old).is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
        drop(reader);
        assert_eq!((text(&old).as_str(), text(&new).as_str()), ("new", "newer"));
        // something else is wrong: no waiting
        let start = Instant::now();
        assert!(replace(&d.join("nothing"), &old).is_err());
        assert!(start.elapsed() < Duration::from_millis(200));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn within_respects_folder_boundaries() {
        let dir = Path::new("C:\\Users\\A\\Desktop");
        assert!(within(Path::new("c:\\users\\a\\desktop\\x.txt"), dir));
        assert!(within(Path::new("C:\\Users\\A\\Desktop\\"), dir));
        assert!(!within(Path::new("C:\\Users\\A\\Desktop2\\x.txt"), dir));
        assert!(!within(Path::new("C:\\Users\\A"), dir));
        assert!(!within(Path::new("C:\\x"), Path::new("")));
    }

    #[test]
    fn verbatim_prefix_is_ignored() {
        assert!(same(Path::new("\\\\?\\C:\\Temp"), Path::new("c:/temp/")));
    }
}
