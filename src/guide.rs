//! What the window's guide says: where things are, how to use Deskslab, and the usual questions. The manual in
//! `docs` says the same at more length; keep the two in step.

use crate::paths::paths;
use crate::tidy::Kind;
use std::path::{Path, PathBuf};

pub const TABS: [&str; 4] = ["WHERE THINGS ARE", "HOW TO USE IT", "QUESTIONS", "LEGAL"];

pub struct Entry {
    pub title: String,
    pub text: String,
    /// A folder on this PC; a click opens it.
    pub place: Option<PathBuf>,
}

fn entry(title: &str, text: impl Into<String>, place: Option<&Path>) -> Entry {
    Entry { title: title.into(), text: text.into(), place: place.map(Path::to_path_buf) }
}

fn words(all: &[(&str, &str)]) -> Vec<Entry> {
    all.iter().map(|(title, text)| entry(title, *text, None)).collect()
}

pub fn tab(n: usize, workspace: &Path) -> Vec<Entry> {
    match n {
        0 => places(workspace),
        1 => words(&USE),
        2 => words(&QUESTIONS),
        _ => legal(),
    }
}

/// What goes into the folder for this kind.
fn about(k: Kind) -> &'static str {
    match k {
        Kind::Code | Kind::Projects => "code files, and folders that hold a code project",
        Kind::Docs => "PDF, Word, Excel, slides, notes, web pages",
        Kind::Images => "photos, screenshots, drawings",
        Kind::Media => "music and videos",
        Kind::Folders => "folders that were on the desktop",
        Kind::Installers => "setup files, zips and other archives",
        Kind::Other => "everything else",
        Kind::Shortcuts => "app shortcuts",
    }
}

fn places(workspace: &Path) -> Vec<Entry> {
    let p = paths();
    let mut inside: Vec<String> = Kind::ALL.iter().map(|k| format!("{}: {}", k.folder(), about(*k))).collect();
    inside.sort();
    inside.dedup();
    vec![
        entry(
            "YOUR WORKSPACE",
            "Everything tidied from the desktop is here. It is an ordinary folder: open it, add to it and back it up like any other.",
            Some(workspace),
        ),
        entry("WHAT IS IN IT", inside.join("\n"), None),
        entry("YOUR DESKTOP", "Anything Deskslab leaves alone stays here, and so do new files until you tidy again.", Some(&p.desktop)),
        entry("DOWNLOADS, DOCUMENTS, PICTURES", "Never moved or sorted. The side bar only shows them.", None),
        entry("WALLPAPERS YOU ADD", "Deskslab's own copies. Your original pictures are not touched.", Some(&p.data.join("pictures"))),
        entry("SETTINGS, UNDO RECORDS AND THE LOG", "Keep this folder: it is what lets Deskslab put files back.", Some(&p.data)),
        entry("THE PROGRAM", "One file. Remove it here or under Installed apps, not by hand.", Some(&p.install)),
    ]
}

const USE: [(&str, &str); 8] = [
    ("OPEN THE SIDE BAR", "Push the mouse against the left edge of the screen. The bar slides in, and away again when you leave it."),
    ("LOOK INSIDE A FOLDER", "Click its name to see what is in it, then click a file to open it. Right-click a folder to open it in Explorer, or a file to show it there."),
    ("SEARCH", "Click the magnifier and type. It finds your apps and everything in the Workspace; Enter opens the first match, Esc clears it."),
    ("CHANGE THE WALLPAPER", "Click one of the small pictures at the bottom of the side bar. The bar takes on its colours. The + adds a picture of your own."),
    ("TIDY THE DESKTOP AGAIN", "Right-click the top of the side bar and choose Tidy the desktop. You see every file and where it will go before anything moves."),
    ("PUT EVERYTHING BACK", "Put it back, on the first page of this window, undoes the latest tidy. Press it again for the one before."),
    ("UPDATE DESKSLAB", "Update available in the side bar opens the download page. Open the new file and press Update; your settings and files stay. Get it from that page only, never from a message or another site."),
    ("OPEN THIS WINDOW", "Find Deskslab in the Start menu, or right-click the top of the side bar and choose Settings."),
];

const QUESTIONS: [(&str, &str); 8] = [
    ("ARE MY FILES COPIED OR DELETED?", "Neither. They move to another folder on the same drive. Nothing is overwritten, and every move is written down first so it can be undone."),
    ("DOES IT SORT NEW FILES BY ITSELF?", "No. A new file stays on the desktop until you tidy again."),
    ("WHY DID SOMETHING STAY ON THE DESKTOP?", "Programs, files in use and things a shortcut points to could stop working if they moved. Some app shortcuts belong to all users of the PC, and Windows lets only an administrator move those. The list before tidying gives the reason for each."),
    ("DOES IT SLOW THE PC DOWN?", "No. The wallpaper draws only while you can see the desktop. Behind a maximised window, on battery saver or with the screen locked it stops completely."),
    ("WHY IS THE WALLPAPER NOT MOVING?", "Some motion is slow, or comes now and then, like a blink. It also rests on battery saver and over remote desktop. On a PC without a suitable graphics chip it is a still picture."),
    ("DOES IT GO ONLINE?", "Only for the update notice. Once a day it asks GitHub for the number of the latest version; nothing about you is sent, and nothing is downloaded. Switch it off on the first page and Deskslab never goes online."),
    ("WHAT HAPPENS IF I REMOVE IT?", "The program, its settings and the wallpaper go, and your old desktop picture comes back. The Workspace and your files stay, or return to the desktop first if you choose that."),
    ("CAN I CHANGE THE WORKSPACE?", "Add, rename and remove folders inside it as you like. To move the Workspace itself, follow the steps in the manual."),
];

/// Put next to the program at setup: the licences ask to be passed on with it.
pub const LEGAL_FILE: &str = "Licence and legal.txt";
pub const LEGAL_TEXT: &str = concat!(
    include_str!("../LICENSE"),
    "\n\n----------------------------------------\n\n",
    include_str!("../DISCLAIMER.md"),
    "\n\n----------------------------------------\n\n",
    include_str!("../PRIVACY.md"),
    "\n\n----------------------------------------\n\n",
    include_str!("../THIRD-PARTY-NOTICES.md"),
    "\n\n----------------------------------------\n\n",
    include_str!("../assets/scenes/README.md"),
);

fn legal() -> Vec<Entry> {
    let file = paths().install.join(LEGAL_FILE);
    let mut v = words(&LEGAL);
    v.insert(0, entry("THE FULL TEXTS", "Licence, disclaimer, privacy policy and notices, in one file.", Some(&file)));
    v
}

const LEGAL: [(&str, &str); 6] = [
    ("AT YOUR OWN RISK", "You use Deskslab at your own risk. As far as the law allows, its authors are not liable for any damage: to your PC or other property, to files, or to work or income. Keep backups of files that matter."),
    ("FREE TO USE, CHANGE AND SHARE", "Deskslab is open source under the MIT licence, at home and at work. It comes without any warranty. Pass the licence text on with it."),
    ("PRIVACY", "Nothing about you is collected or sent. Settings, undo records and the log stay on this PC, and removing Deskslab deletes them. The update notice asks GitHub for a version number, if you leave it on."),
    ("THE PICTURES", "Horizon, Aurora, Night Rain and Swell are part of Deskslab. The other pictures belong to their authors and are not under the MIT licence: enjoy them as wallpapers, and ask before publishing them elsewhere."),
    ("FLICKERING LIGHTS", "Some wallpapers have lights that flicker or pulse. If you are sensitive to that, choose a calm one or switch the live wallpaper off."),
    ("NAMES", "Windows is a trademark of Microsoft. Deskslab is an independent project that Microsoft neither made nor endorses."),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_file_is_explained() {
        let all = places(Path::new("C:\\Users\\You\\Workspace"));
        for k in Kind::ALL {
            assert!(all[1].text.contains(&format!("{}: {}", k.folder(), about(k))), "{k:?}");
        }
        assert!((0..TABS.len())
            .all(|n| tab(n, Path::new("C:\\W")).iter().all(|e| !e.title.is_empty() && !e.text.is_empty())));
    }
}
