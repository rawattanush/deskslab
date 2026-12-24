//! What is new: things that have come to the desktop or the Workspace and that nobody has looked at yet. The side bar puts
//! a dot on their folders. While the desktop icons are hidden, this is how somebody finds a new file again.

use crate::auto;
use crate::paths::paths;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

/// More dots than this help nobody; the oldest go first.
const MANY: usize = 200;

pub fn file() -> PathBuf {
    paths().data.join("new.txt")
}

fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

/// Is `path` somewhere in `dir`? Both as `key` writes them.
fn below(path: &str, dir: &str) -> bool {
    !dir.is_empty() && path.strip_prefix(dir.trim_end_matches('\\')).is_some_and(|rest| rest.starts_with('\\'))
}

/// Note what has come. The side bar does this and the process that tidies by itself, so a line is only ever added.
/// Does not make the folder: when it is gone, Deskslab has just been removed.
pub fn arrived(things: &[PathBuf]) {
    let text: String = things.iter().filter_map(|t| t.to_str()).map(|t| format!("{t}\r\n")).collect();
    if text.is_empty() || !paths().is_installed() {
        return;
    }
    let add = || fs::OpenOptions::new().append(true).create(true).open(file())?.write_all(text.as_bytes());
    if let Err(e) = add() {
        crate::log::note(&format!("could not note what is new: {e}"));
    }
}

#[derive(Default)]
pub struct New(Vec<(PathBuf, String)>);

impl New {
    /// Only what is still there, and only on the desktop and in the Workspace. Whatever else the file says, it is not
    /// even looked for.
    pub fn load(workspace: &Path) -> Self {
        let p = paths();
        let mut text = String::new();
        match fs::File::open(file()).and_then(|f| f.take(1 << 20).read_to_string(&mut text)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Self::default(),
            Err(_) => drop(fs::remove_file(file())), // damaged
            Ok(_) => {}
        }
        let new = Self::parse(&text, &[&p.desktop, &p.public_desktop, workspace]);
        if new.0.len() != text.lines().count() {
            new.save();
        }
        new
    }

    fn parse(text: &str, places: &[&Path]) -> Self {
        let places: Vec<String> = places.iter().map(|p| key(p)).collect();
        let mut v: Vec<(PathBuf, String)> = vec![];
        for l in text.lines().rev() {
            let (path, k) = (Path::new(l), l.to_lowercase());
            let fine = places.iter().any(|d| below(&k, d)) && !path.components().any(|c| c == Component::ParentDir);
            if fine && v.iter().all(|x| x.1 != k) && fs::symlink_metadata(path).is_ok() {
                v.push((path.into(), k));
            }
            if v.len() == MANY {
                break;
            }
        }
        v.reverse();
        Self(v)
    }

    fn save(&self) {
        let new = file().with_extension(format!("new{}", std::process::id()));
        let text: String = self.0.iter().map(|x| format!("{}\r\n", x.0.display())).collect();
        if fs::write(&new, text).and_then(|_| fs::rename(&new, file())).is_err() {
            let _ = fs::remove_file(&new);
        }
    }

    pub fn is(&self, path: &Path) -> bool {
        !self.0.is_empty() && {
            let k = key(path);
            self.0.iter().any(|x| x.1 == k)
        }
    }

    pub fn is_in(&self, dir: &Path) -> bool {
        !self.0.is_empty() && {
            let d = key(dir);
            self.0.iter().any(|x| below(&x.1, &d))
        }
    }

    /// Somebody has seen what is in there.
    pub fn looked(&mut self, dir: &Path) {
        if self.is_in(dir) {
            let d = key(dir);
            self.0.retain(|x| !below(&x.1, &d));
            if paths().is_installed() {
                self.save();
            }
        }
    }

    #[cfg(test)]
    pub fn of(things: &[PathBuf]) -> Self {
        Self(things.iter().map(|t| (t.clone(), key(t))).collect())
    }
}

/// What is on the desktop, with the date each thing was made.
#[derive(Default)]
pub struct Desk(Option<HashMap<PathBuf, u64>>);

impl Desk {
    /// What has come since the last look; the first one only notes what is there. Another name for the same thing is not
    /// news, unless it was new before: a download, or a new folder, that has just got its real name.
    pub fn look(&mut self, desktops: &[&Path], new: &New) -> Vec<PathBuf> {
        if !desktops.first().is_some_and(|d| d.is_dir()) {
            return vec![]; // on a drive that is away for the moment
        }
        let now: HashMap<PathBuf, u64> = auto::entries(desktops).into_iter().map(|e| (e.path, e.made)).collect();
        let come = self.0.as_ref().map(|before| {
            let by_date = |some: &HashMap<PathBuf, u64>, but: &HashMap<PathBuf, u64>| {
                let mut v: HashMap<u64, Vec<PathBuf>> = HashMap::new();
                some.iter()
                    .filter(|x| !but.contains_key(x.0))
                    .for_each(|(p, d)| v.entry(*d).or_default().push(p.clone()));
                v
            };
            let gone = by_date(before, &now);
            // things that were unpacked together have the same date: if more came than went, they are not all renamed
            let renamed = |(date, come): &(u64, Vec<PathBuf>)| {
                gone.get(date).is_some_and(|old| come.len() <= old.len() && !old.iter().any(|p| new.is(p)))
            };
            by_date(&now, before).into_iter().filter(|x| !renamed(x)).flat_map(|x| x.1).collect()
        });
        self.0 = Some(now);
        come.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("deskslab-new-{name}-{}", std::process::id()));
            ["Desktop", "Shared", "Workspace\\02 Docs"].iter().for_each(|x| fs::create_dir_all(d.join(x)).unwrap());
            Self(d)
        }
        fn at(&self, s: &str) -> PathBuf {
            self.0.join(s)
        }
        fn file(&self, s: &str) -> PathBuf {
            fs::write(self.at(s), "x").unwrap();
            self.at(s)
        }
        /// A file that was made so many days ago.
        fn aged(&self, s: &str, days: u64) -> PathBuf {
            use std::os::windows::fs::FileTimesExt;
            let made = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 - days * 86_400);
            let f = fs::File::create(self.at(s)).unwrap();
            f.set_times(fs::FileTimes::new().set_created(made)).unwrap();
            self.at(s)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_what_is_there_and_ours_is_new() {
        let d = Dir::new("list");
        let (a, b) = (d.file("Desktop\\ünï 中.txt"), d.file("Workspace\\02 Docs\\b.txt"));
        d.file("elsewhere.txt");
        let root = d.0.display();
        let text = format!(
            "{0}\r\n{0}\r\n{1}\r\n{2}\r\n{root}\\Desktop\\gone.txt\r\n{root}\\elsewhere.txt\r\n\
             {root}\\Desktop\\..\\elsewhere.txt\r\n\\\\server\\share\\x.txt\r\n\r\nDesktop\r\n{root}\\Desktop\r\n\0\r\n",
            a.display(),
            a.display().to_string().to_uppercase().replace('Ü', "ü"),
            b.display(),
        );
        let (desk, shared, ws) = (d.at("Desktop"), PathBuf::new(), d.at("Workspace"));
        let mut new = New::parse(&text, &[&desk, &shared, &ws]);
        assert_eq!(new.0.len(), 2, "{:?}", new.0);
        assert!(
            new.is(&a) && new.is(&b) && new.is_in(&desk) && new.is_in(&ws) && new.is_in(&d.at("Workspace\\02 Docs"))
        );
        assert!(!new.is_in(&d.at("Desk")) && !new.is_in(&a) && !new.is_in(Path::new("")));
        new.looked(&desk);
        assert!(!new.is_in(&desk) && new.is(&b));
    }

    #[test]
    fn a_long_list_keeps_the_latest() {
        let d = Dir::new("many");
        let all: Vec<PathBuf> = (0..MANY + 40).map(|i| d.file(&format!("Desktop\\{i}.txt"))).collect();
        let text: String = all.iter().map(|p| format!("{}\r\n", p.display())).collect();
        let new = New::parse(&text, &[&d.at("Desktop")]);
        assert!(new.0.len() == MANY && !new.is(&all[39]) && new.is(&all[40]) && new.is(&all[MANY + 39]));
    }

    #[test]
    fn what_comes_to_the_desktop_is_noticed() {
        let d = Dir::new("desk");
        let (one, shared) = (d.at("Desktop"), d.at("Shared"));
        let both: [&Path; 2] = [&one, &shared];
        d.aged("Desktop\\old.txt", 1);
        let (mut desk, none) = (Desk::default(), New::default());
        assert!(desk.look(&both, &none).is_empty(), "the first look");
        // a new folder, something for all users, and an old thing with another name
        fs::create_dir(d.at("Desktop\\New folder")).unwrap();
        let app = d.file("Shared\\App.lnk");
        fs::rename(d.at("Desktop\\old.txt"), d.at("Desktop\\older.txt")).unwrap();
        let mut come = desk.look(&both, &none);
        come.sort();
        assert_eq!(come, [d.at("Desktop\\New folder"), app]);
        assert!(desk.look(&both, &none).is_empty());
        // the new folder gets its name: it is still new
        fs::rename(d.at("Desktop\\New folder"), d.at("Desktop\\Maths")).unwrap();
        let new = New::of(&come);
        assert_eq!(desk.look(&both, &new), [d.at("Desktop\\Maths")]);
        // the drive goes and comes back
        fs::rename(&one, d.at("away")).unwrap();
        assert!(desk.look(&both, &new).is_empty());
        fs::rename(d.at("away"), &one).unwrap();
        assert!(desk.look(&both, &new).is_empty());
    }

    #[test]
    fn things_with_the_same_date_are_told_apart() {
        let d = Dir::new("same");
        let one = d.at("Desktop");
        let (mut desk, none) = (Desk::default(), New::default());
        let (a, b) = (d.aged("Desktop\\a.jpg", 5), d.aged("Desktop\\b.jpg", 5));
        let mut look = || {
            let mut v = desk.look(&[&one], &none);
            v.sort();
            v
        };
        assert!(look().is_empty());
        // both get another name
        fs::rename(&a, d.at("Desktop\\c.jpg")).unwrap();
        fs::rename(&b, d.at("Desktop\\d.jpg")).unwrap();
        assert!(look().is_empty());
        // one goes, two come: one of them could be the old one, but better a dot too many than none
        fs::remove_file(d.at("Desktop\\c.jpg")).unwrap();
        let two = [d.aged("Desktop\\e.jpg", 5), d.aged("Desktop\\f.jpg", 5)];
        assert_eq!(look(), two);
        let g = d.aged("Desktop\\g.jpg", 5); // nothing goes, one comes
        assert_eq!(look(), [g]);
    }
}
