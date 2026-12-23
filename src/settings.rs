//! The few choices Deskslab remembers: a plain `name=value` file that can be read and edited by hand.

use crate::paths::paths;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub bar: bool,
    pub wallpaper: bool,
    pub autostart: bool,
    /// Keep the side bar on screen instead of sliding away.
    pub pinned: bool,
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
                "scene" if is_key(v) => s.scene = v.into(),
                "workspace" if Path::new(v).is_absolute() => s.workspace = v.into(),
                _ => {}
            }
        }
        s
    }

    fn text(&self) -> String {
        let f = |b: bool| b as u8;
        format!(
            "bar={}\r\nwallpaper={}\r\nautostart={}\r\npinned={}\r\nscene={}\r\nworkspace={}\r\n",
            f(self.bar),
            f(self.wallpaper),
            f(self.autostart),
            f(self.pinned),
            self.scene,
            self.workspace.display()
        )
    }

    /// Written beside the old file and swapped in, so a power cut can't leave half a file.
    pub fn save(&self) -> std::io::Result<()> {
        let file = Self::file();
        std::fs::create_dir_all(&paths().data)?;
        let new = file.with_extension(format!("new{}", std::process::id()));
        std::fs::write(&new, self.text())?;
        std::fs::rename(&new, &file)
    }

    /// Change one thing without losing what another Deskslab process saved meanwhile.
    pub fn update(f: impl FnOnce(&mut Self)) -> Self {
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
            scene: "aurora".into(),
            workspace: "C:\\Users\\Zoë\\Workspace".into(),
        };
        assert_eq!(Settings::parse(&s.text()), s);
    }

    #[test]
    fn damaged_files_fall_back_to_safe_values() {
        let s = Settings::parse("scene=..\\..\\evil\nworkspace=relative\\path\nnonsense\n=\nbar");
        assert_eq!(s, Settings::default());
    }
}
