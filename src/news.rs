//! What is new: shown once an update is done, and at any time from the first page. The window covers every version that
//! somebody has skipped, so each release gets an entry here (a test insists on it): a picture and a few words for what is
//! new, a line for what is fixed. The full list is in CHANGELOG.md.

use crate::update::Version;

pub struct Feature {
    pub title: &'static str,
    pub text: &'static str,
    /// A name for the picture, and the picture: 480 x 300.
    pub picture: (&'static str, &'static [u8]),
}

pub struct Release {
    pub version: Version,
    pub features: &'static [Feature],
    pub fixes: &'static [&'static str],
}

macro_rules! new {
    ($title:literal, $picture:literal, $text:literal) => {
        Feature {
            title: $title,
            text: $text,
            picture: (concat!("news ", $picture), include_bytes!(concat!("../assets/news/", $picture, ".jpg"))),
        }
    };
}

/// The latest first.
pub const RELEASES: &[Release] = &[
    Release {
        version: Version::new(1, 3, 0),
        features: &[
            new!(
                "UPDATE IN ONE PRESS",
                "update",
                "Press Update now, and Deskslab gets the latest version, checks that it is genuine, installs it and starts again. It never does so without that press."
            ),
            new!(
                "KEYBOARD CONTROL",
                "keys",
                "Ctrl+Alt+K opens the side bar, ready to search. Arrow keys and Tab go through it, Enter opens, Esc closes. Other keys: right-click its top."
            ),
            new!(
                "COPY WHERE A FOLDER IS",
                "copy",
                "The small icon beside every folder copies its path with one click, to paste into Explorer, a program or a message."
            ),
            new!(
                "WHAT'S NEW",
                "whats-new",
                "After an update, this page shows what has changed since the version you had. It is on the first page of Deskslab, too."
            ),
        ],
        fixes: &[
            "Wallpapers now run on smoothly. Until now, most of them jumped once every two hours.",
            "When an update can't be finished, the version you have stays and keeps running.",
        ],
    },
    Release {
        version: Version::new(1, 2, 0),
        features: &[
            new!(
                "A CLEAR DESKTOP",
                "icons",
                "Hide desktop icons leaves nothing but the wallpaper. Everything stays where it is, and is under Desktop in the side bar."
            ),
            new!(
                "KEEP IT TIDY",
                "tidy",
                "New things on the desktop move into the Workspace once you have left them alone for ten minutes. Off until you switch it on."
            ),
            new!(
                "HOW BUSY IS THE PC?",
                "usage",
                "Processor, graphics, memory and battery at a glance. Click a number to see which programs use most of it."
            ),
            new!(
                "NEW WALLPAPERS",
                "wallpapers",
                "Jungle, Countryside and Dreamy Boat, and Low Tide made anew. They are in the side bar and on the first page."
            ),
        ],
        fixes: &[
            "Drag files onto a folder in the side bar to move them there.",
            "This PC and the Recycle Bin are in the side bar.",
            "Setup tries again when a virus scanner holds the new program for a moment.",
        ],
    },
    Release {
        version: Version::new(1, 1, 0),
        features: &[],
        fixes: &[
            "Security: a fake Windows library next to the download is no longer loaded.",
            "Code projects are recognised by what is in the folder, whatever it is called.",
            "An update leaves your desktop and Workspace the way you arranged them.",
        ],
    },
];

/// Everything since a version; without one, everything there is to tell.
pub fn since(version: Option<Version>) -> impl Iterator<Item = &'static Release> {
    RELEASES.iter().filter(move |r| version.is_none_or(|v| r.version > v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_release_says_what_is_new() {
        assert_eq!(RELEASES[0].version.to_string(), env!("CARGO_PKG_VERSION"), "say what is new in this version");
        assert!(RELEASES.windows(2).all(|w| w[0].version > w[1].version), "the latest first");
        let log = include_str!("../CHANGELOG.md");
        for r in RELEASES {
            assert!(log.contains(&format!("\n## {} - ", r.version)), "{} is not in the changelog", r.version);
            assert!(!r.features.is_empty() || !r.fixes.is_empty(), "{} says nothing", r.version);
        }
        // all of the changelog but the first version, which had nothing before it, and what is not released yet
        let version = |l: &&str| l.strip_prefix("## ").is_some_and(|v| v != "Unreleased");
        let told = log.lines().filter(version).count();
        assert_eq!(told, RELEASES.len() + log.contains("\n## 1.0.0") as usize);
    }

    #[test]
    fn skipped_versions_are_told_too() {
        let from = |a, b, c| since(Some(Version::new(a, b, c))).map(|r| r.version.to_string()).collect::<Vec<_>>();
        assert_eq!(from(1, 1, 0).last().map(String::as_str), Some("1.2.0"));
        assert_eq!(from(1, 0, 0).last().map(String::as_str), Some("1.1.0"));
        assert_eq!(from(1, 0, 0).len(), RELEASES.len());
        assert_eq!(from(1, 1, 9), from(1, 1, 0));
        assert!(from(9999, 0, 0).is_empty() && since(None).count() == RELEASES.len());
    }

    #[test]
    fn pictures_are_right_and_texts_are_short() {
        for f in RELEASES.iter().flat_map(|r| r.features) {
            let img = crate::shell::com(|| crate::wall::image::read_bytes(f.picture.1, None)).unwrap();
            assert_eq!((img.w, img.h), (480, 300), "{}", f.title);
            assert!(f.picture.1.len() < 80_000, "{}: {} bytes", f.title, f.picture.1.len());
            assert!(f.title.len() <= 26 && f.text.len() <= 170, "{}", f.title);
        }
        assert!(RELEASES.iter().flat_map(|r| r.fixes).all(|f| f.len() <= 130));
    }
}
