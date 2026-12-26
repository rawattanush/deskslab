//! Deskslab: a side bar, live wallpapers and a desktop tidy-up for Windows, in one small program.
//!
//! The same exe does everything; the first word on the command line says what:
//!
//! | command line          | what it does                                                     |
//! |-----------------------|------------------------------------------------------------------|
//! | (nothing)             | the window: set up, or the home page once installed              |
//! | `--tidy`              | the window, at the tidy page                                     |
//! | `--uninstall`         | the window, at the remove page                                   |
//! | `--guide`             | the window, at the guide                                         |
//! | `--install --quiet`   | set up without a window; add `--no-tidy` to leave the files on the desktop, and `--keep-icons` to leave its icons |
//! | `--uninstall --quiet` | remove without a window; add `--files-back` to undo tidying first |
//! | `--tidy --quiet`      | tidy without a window                                            |
//! | `--undo --quiet`      | put the last tidied files back                                   |
//! | `--start`             | used at sign-in: start what is switched on                       |
//! | `--bar`, `--wallpaper`| one part (started by Deskslab itself)                            |
//! | `--update`            | the window; it gets the latest version, checks it and starts it (a press on Update in the side bar) |
//! | `--renew`             | the window; sets this version up over the installed one without asking (started by `--update`) |
//! | `--check`             | ask GitHub for the latest version, if switched on and it is time; `start` or `now` behind it means sooner |
//! | `--auto`              | move new things into the Workspace, if switched on (started by the side bar) |
//! | `--draw`, `--shot`    | pictures of the wallpapers and pages, for the documentation      |
//!
//! Quiet commands end with exit code 0 when all went well, 1 when not; the log file has the details.

#![windows_subsystem = "windows"]

mod arrivals;
mod auto;
mod bar;
mod drop;
mod gfx;
mod guide;
mod keys;
mod log;
mod news;
mod paths;
mod settings;
mod setup;
mod shell;
mod style;
mod tidy;
mod update;
mod usage;
mod wall;
mod window;

use settings::Settings;
use std::path::Path;
use tidy::Kind;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};

type Outcome = Result<(), String>;

fn main() {
    // Look for system libraries in System32 only: a file planted next to a downloaded exe must never be loaded. This
    // has to come first; build.rs makes sure that no library but the core of Windows is loaded before.
    if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_err() {
        std::process::exit(1);
    }
    std::panic::set_hook(Box::new(|p| log::note(&format!("stopped by an error in the program: {p}"))));
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };

    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    let r = match args.first().map(String::as_str) {
        Some("--start") => setup::start_all().map_err(|e| e.message()),
        Some("--bar") => bar::main().map_err(|e| e.message()),
        Some("--wallpaper") => wall::main(&args).map_err(|e| e.message()),
        Some("--check") => update::main(args.get(1).map_or("", String::as_str)),
        Some("--auto") => auto::main(),
        Some("--install") if has("--quiet") => install(!has("--no-tidy"), !has("--keep-icons")),
        Some("--uninstall") if has("--quiet") => problems(setup::uninstall(has("--files-back"), &mut |_| {})),
        Some("--tidy") if has("--quiet") => tidy(),
        Some("--undo") if has("--quiet") => undo(),
        Some("--draw") => draw(&args[1..]),
        Some("--shot") => shot(&args[1..]),
        page => window::main(page).map_err(|e| e.message()),
    };
    if let Err(e) = r {
        log::note(&e);
        std::process::exit(1);
    }
}

fn problems(v: Vec<String>) -> Outcome {
    if v.is_empty() {
        Ok(())
    } else {
        Err(v.join("; "))
    }
}

fn scan(workspace: &Path) -> Result<tidy::Plan, String> {
    tidy::scan(&paths::paths().desktop, &tidy::Around::here(workspace)).map_err(|e| e.to_string())
}

fn install(with_tidy: bool, hide_icons: bool) -> Outcome {
    let settings = Settings::load();
    let first = !paths::paths().is_installed(); // an update leaves the desktop as it is
    let (with_tidy, hide_icons) = (with_tidy && first, (hide_icons && first).then_some(true));
    let workspace = tidy::choose_workspace(&paths::paths().desktop, &settings.workspace);
    let tidy = if with_tidy { Some((scan(&workspace)?, Kind::ALL.to_vec())) } else { None };
    let out = setup::install(&setup::Choices { settings, tidy, hide_icons }, &mut |_, _| {})?;
    problems(out.notes)
}

fn tidy() -> Outcome {
    if !paths::paths().is_installed() {
        return Err("Deskslab is not set up yet".into());
    }
    let w = Settings::load().workspace;
    let plan = scan(&w)?;
    tidy::make_workspace(&w).map_err(|e| e.to_string())?;
    setup::tidy_now(&plan, &Settings::load().kinds(), &w, &mut |_, _| {}).map(|_| ()).map_err(|e| e.to_string())
}

fn undo() -> Outcome {
    match setup::put_back(&mut |_, _| {}) {
        None => Err("there is nothing to put back".into()),
        Some(Err(e)) => Err(e.to_string()),
        Some(Ok(r)) => problems(r.left.into_iter().map(|s| format!("{} stayed: {}", s.name, s.why)).collect()),
    }
}

/// The number at `i`, or the usual one. "nan" and "inf" can be read as numbers, too, but no limit holds the first.
fn number(a: &[String], i: usize, usual: f64) -> f64 {
    a.get(i).and_then(|v| v.parse().ok()).filter(|n: &f64| n.is_finite()).unwrap_or(usual)
}

/// `--draw SCENE FILE [WIDTH HEIGHT SECONDS FRAMES STEP]`
fn draw(a: &[String]) -> Outcome {
    let n = |i, usual| number(a, i, usual);
    let [scene, file, ..] = a else { return Err("--draw SCENE FILE [WIDTH HEIGHT SECONDS FRAMES STEP]".into()) };
    let (w, h) = (n(2, 1920.0).clamp(16.0, 8192.0) as u32, n(3, 1200.0).clamp(16.0, 8192.0) as u32);
    let frames = n(5, 1.0).clamp(1.0, 10_000.0) as usize;
    wall::draw_files(scene, Path::new(file), w, h, n(4, 0.0), frames, n(6, 1.0 / 24.0)).map_err(|e| e.message())
}

/// `--shot PAGE FILE [SCALE]`, or `--shot bar FILE [FOLDER, or cpu, gpu, ram, battery] [SEARCH]`
fn shot(a: &[String]) -> Outcome {
    let [page, file, ..] = a else { return Err("--shot PAGE FILE [SCALE]".into()) };
    let img = if page == "bar" {
        bar::shot(a.get(2).map_or("", String::as_str), a.get(3).map_or("", String::as_str))
    } else {
        window::shot(page, number(a, 2, 1.0).clamp(0.5, 4.0) as f32)
    };
    img.and_then(|i| wall::image::write(Path::new(file), &i)).map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_no_number_is_the_usual_one() {
        let a = ["12.5", "nan", "NaN", "-inf", "infinity", "1e999", "", "aurora"].map(String::from);
        assert_eq!(number(&a, 0, 7.0), 12.5);
        assert!((1..9).all(|i| number(&a, i, 7.0) == 7.0));
    }
}
