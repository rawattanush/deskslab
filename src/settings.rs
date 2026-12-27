//! The few choices Deskslab remembers: a plain `name=value` file that can be read and edited by hand.

use crate::keys;
use crate::paths::{self, paths};
use crate::setup::Turn;
use crate::tidy::Kind;
use std::path::{Path, PathBuf};
use windows::core::w;

/// What Deskslab has done to the icons on the desktop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Icons {
    /// Nothing, or they are back: shown or hidden, that was somebody's own choice.
    #[default]
    Untouched,
    Hidden,
    /// Shown while the side bar is away; it hides them again when it is back.
    Resting,
}

impl Icons {
    const ALL: [(Self, &'static str); 3] =
        [(Self::Untouched, "untouched"), (Self::Hidden, "hidden"), (Self::Resting, "resting")];
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub bar: bool,
    pub wallpaper: bool,
    pub autostart: bool,
    /// Keep the side bar on screen instead of sliding away.
    pub pinned: bool,
    /// Ask GitHub for the latest version now and then. `None`: nobody has chosen yet, which counts as no.
    pub updates: Option<bool>,
    /// New things on the desktop move into the Workspace by themselves.
    pub auto: bool,
    pub icons: Icons,
    /// The shortcut that opens the side bar, one of `keys::KEYS`. `None`: switched off.
    pub keys: Option<usize>,
    /// Kinds of things that tidying leaves on the desktop.
    pub leave: Vec<Kind>,
    pub scene: String,
    pub workspace: PathBuf,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            bar: true,
            wallpaper: true,
            autostart: true,
            pinned: false,
            updates: None,
            auto: false,
            icons: Icons::Untouched,
            keys: Some(0),
            leave: vec![],
            scene: "horizon".into(),
            workspace: PathBuf::new(),
        }
    }
}

impl Settings {
    fn file() -> PathBuf {
        paths().data.join("settings.ini")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::file()).map(|t| Self::parse(&t)).unwrap_or_default()
    }

    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let (k, v) = (k.trim(), v.trim());
            let on = v == "1";
            match k {
                "bar" => s.bar = on,
                "wallpaper" => s.wallpaper = on,
                "autostart" => s.autostart = on,
                "pinned" => s.pinned = on,
                "updates" => s.updates = Some(on),
                "auto" => s.auto = on,
                "icons" => s.icons = Icons::ALL.iter().find(|i| i.1 == v).map(|i| i.0).unwrap_or_default(),
                "keys" => s.keys = keys::by_name(v),
                "leave" => {
                    s.leave = v.split(',').filter_map(|n| Kind::ALL.into_iter().find(|k| k.key() == n)).collect()
                }
                "scene" if is_key(v) => s.scene = v.into(),
                "workspace" if Path::new(v).is_absolute() => s.workspace = v.into(),
                _ => {}
            }
        }
        s
    }

    fn text(&self) -> String {
        let f = |b: bool| b as u8;
        let updates = self.updates.map(|on| format!("updates={}\r\n", f(on))).unwrap_or_default();
        let icons = Icons::ALL.iter().find(|i| i.0 == self.icons).map_or("", |i| i.1);
        let leave = self.leave.iter().map(|k| k.key()).collect::<Vec<_>>().join(",");
        format!(
            "bar={}\r\nwallpaper={}\r\nautostart={}\r\npinned={}\r\n{updates}auto={}\r\nicons={icons}\r\nkeys={}\r\nleave={leave}\r\nscene={}\r\nworkspace={}\r\n",
            f(self.bar),
            f(self.wallpaper),
            f(self.autostart),
            f(self.pinned),
            f(self.auto),
            keys::name(self.keys),
            self.scene,
            self.workspace.display()
        )
    }

    /// Only a clear yes lets Deskslab go online.
    pub fn wants_updates(&self) -> bool {
        self.updates == Some(true)
    }

    /// The kinds of things that tidying moves.
    pub fn kinds(&self) -> Vec<Kind> {
        Kind::ALL.into_iter().filter(|k| !self.leave.contains(k)).collect()
    }

    /// Written beside the old file and swapped in, so a power cut can't leave half a file.
    pub fn save(&self) -> std::io::Result<()> {
        let file = Self::file();
        std::fs::create_dir_all(&paths().data)?;
        let new = file.with_extension(format!("new{}", std::process::id()));
        std::fs::write(&new, self.text())?;
        paths::replace(&new, &file).inspect_err(|_| {
            let _ = std::fs::remove_file(&new);
        })
    }

    /// Change one thing without losing what another Deskslab process saved meanwhile.
    pub fn update(f: impl FnOnce(&mut Self)) -> Self {
        // the window and the side bar may both change something in the same moment
        let _turn = Turn::at(w!("Local\\Deskslab.Settings"), 2000);
        let mut s = Self::load();
        f(&mut s);
        if let Err(e) = s.save() {
            crate::log::note(&format!("settings not saved: {e}"));
        }
        s
    }
}

/// Scene names become file names, so only letters and digits are allowed.
pub fn is_key(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let s = Settings {
            bar: false,
            wallpaper: true,
            autostart: false,
            pinned: true,
            updates: Some(false),
            auto: true,
            icons: Icons::Resting,
            keys: Some(2),
            leave: vec![Kind::Projects, Kind::Shortcuts],
            scene: "aurora".into(),
            workspace: "C:\\Users\\Zoë\\Workspace".into(),
        };
        assert_eq!(Settings::parse(&s.text()), s);
        let off = Settings { keys: None, ..s.clone() };
        assert_eq!(Settings::parse(&off.text()), off);
        assert_eq!(s.kinds().len(), Kind::ALL.len() - 2);
    }

    #[test]
    fn going_online_needs_a_clear_yes() {
        let wants = |t: &str| Settings::parse(t).wants_updates();
        assert!(wants("updates=1"));
        for t in
            ["", "bar=1", "updates=", "updates=0", "updates=2", "updates=11", "updates=yes", "Updates=1", "updates"]
        {
            assert!(!wants(t), "{t}");
        }
        // settings written by 1.0.0 stay without an answer until somebody gives one
        let old = Settings::parse("bar=1\r\npinned=0\r\n");
        assert_eq!(old.updates, None);
        assert!(!old.text().contains("updates"));
    }

    #[test]
    fn damaged_files_fall_back_to_safe_values() {
        let s = Settings::parse(
            "scene=..\\..\\evil\nworkspace=relative\\path\nnonsense\n=\nbar\nauto=yes\nicons=gone\nkeys=Alt+F4\nleave=everything,,",
        );
        assert_eq!(s, Settings::default());
    }
}
