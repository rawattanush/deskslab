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
        entry("YOUR DESKTOP", "Anything Deskslab leaves alone stays here. New things do too until you tidy again, or for a while if Keep it tidy is on.", Some(&p.desktop)),
        entry("DOWNLOADS, DOCUMENTS, PICTURES", "Never sorted. The side bar shows them, and takes what you drop on them.", None),
        entry("WALLPAPERS YOU ADD", "Deskslab's own copies. Your original pictures are not touched.", Some(&p.data.join("pictures"))),
        entry("SETTINGS, UNDO RECORDS AND THE LOG", "Keep this folder: it is what lets Deskslab put files back.", Some(&p.data)),
        entry("THE PROGRAM", "One file. Remove it here or under Installed apps, not by hand.", Some(&p.install)),
    ]
}

const USE: [(&str, &str); 13] = [
    ("OPEN THE SIDE BAR", "Push the mouse against the left edge of the screen. The bar slides in, and away again when you leave it."),
    ("USE THE KEYBOARD", "Ctrl+Alt+K opens and closes the side bar, wherever you are. Type to search, or go through it with the arrow keys and Tab; Enter opens, Ctrl+C copies the path, the menu key does what a right-click does, Esc closes. Right-click the top of the side bar and choose Shortcut for other keys, or for none."),
    ("LOOK INSIDE A FOLDER", "Click its name to see what is in it, then click a file to open it. Right-click a folder to open it in Explorer, or a file to show it there. This PC and the Recycle Bin are below the folders."),
    ("COPY WHERE A FOLDER IS", "Click the small icon with two sheets beside a folder, or beside Workspace at the top. Its path is copied: paste it into Explorer, a program or a message."),
    ("FIND WHAT IS NEW", "A dot beside a folder means that something has arrived there. Open the folder in the side bar and it goes. With the desktop icons hidden, that is where a new folder or file on the desktop shows up: under Desktop."),
    ("PUT SOMETHING IN A FOLDER", "Drag it to the left edge of the screen, wait for the side bar, and drop it on the folder. It is moved, not copied."),
    ("SEE HOW BUSY THE PC IS", "Processor, graphics chip, memory and battery are under the date. Click a number to see which programs use most of it; right-click for Task Manager."),
    ("SEARCH", "Click the magnifier and type. It finds your apps and everything in the Workspace; Enter opens the first match, Esc clears it."),
    ("CHANGE THE WALLPAPER", "Click one of the small pictures at the bottom of the side bar. The bar takes on its colours. The + adds a picture of your own."),
    ("TIDY THE DESKTOP AGAIN", "Click Tidy the desktop in the side bar; Undo next to it takes that back. To see every file and where it will go first, right-click the top of the side bar and choose it there."),
    ("PUT EVERYTHING BACK", "Put it back, on the first page of this window, undoes the last thing Deskslab moved: a tidy, a drop on the side bar, or a day of keeping it tidy. Press it again for the one before."),
    ("UPDATE DESKSLAB", "Press Update now in the side bar or on the first page of this window. Deskslab gets the latest version from its page on GitHub, checks that it is genuine, installs it and starts again; your settings and files stay. Check for updates now looks for one right away."),
    ("OPEN THIS WINDOW", "Find Deskslab in the Start menu, or right-click the top of the side bar and choose Settings."),
];

const QUESTIONS: [(&str, &str); 10] = [
    ("ARE MY FILES COPIED OR DELETED?", "Neither. They move to another folder on the same drive. Nothing is overwritten, and every move is written down first so it can be undone."),
    ("WHERE ARE MY DESKTOP ICONS?", "Hidden, not gone: they are under Desktop in the side bar. To have them back, right-click the top of the side bar and choose Show desktop icons. Deskslab does not hide them again after that."),
    ("WHY DO THIS PC AND THE RECYCLE BIN STAY?", "They are part of Windows, not files, so they can't be moved. The side bar has both, and Hide desktop icons takes them out of sight."),
    ("DOES IT SORT NEW FILES BY ITSELF?", "Only if you switch on Keep it tidy. Then new things move once you have left them alone for 10 minutes; a new folder also waits for a name and something in it. What was there before stays, and so does what you put back."),
    ("WHY DID SOMETHING STAY ON THE DESKTOP?", "Programs, files in use and things a shortcut points to could stop working if they moved. Some app shortcuts belong to all users of the PC, and Windows lets only an administrator move those. After tidying, click the line in the side bar to see the reason for each. If something in a folder is open, close it and tidy again."),
    ("DOES IT SLOW THE PC DOWN?", "No. The wallpaper draws only while you can see the desktop. Behind a maximised window, on battery saver or with the screen locked it stops completely."),
    ("WHY IS THE WALLPAPER NOT MOVING?", "Some motion is slow, or comes now and then, like a blink. It also rests on battery saver and over remote desktop. On a PC without a suitable graphics chip it is a still picture."),
    ("DOES IT GO ONLINE?", "Only for its updates. At each start, twice a day and when you click, it asks GitHub for the number of the latest version; nothing about you is sent. A new version is downloaded only when you press Update now. Switch the update notice off on the first page and Deskslab never goes online."),
    ("WHAT HAPPENS IF I REMOVE IT?", "The program, its settings and the wallpaper go, and your old desktop picture and icons come back. The Workspace and your files stay, or return to the desktop first if you choose that."),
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
    ("PRIVACY", "Nothing about you is collected or sent. Settings, undo records and the log stay on this PC, and removing Deskslab deletes them. The update notice asks GitHub for a version number, if you leave it on, and a new version is downloaded when you press Update now."),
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
