# Contributing

Bug reports, fixes, wallpapers and translations are welcome. For anything larger than a fix, open an issue first, so
nobody works for nothing.

## Build it

You need Windows 10 (1809 or later) or 11, [Rust](https://rustup.rs) 1.85 or later, and the "Desktop development with
C++" part of the Visual Studio Build Tools.

```powershell
cargo build --release      # target\release\Deskslab.exe
cargo test                 # quick checks; nothing outside the temp folder is touched
cargo fmt
cargo clippy --all-targets -- -D warnings
```

## Try it without touching your own desktop

With `DESKSLAB_SANDBOX` set, every folder is inside the one you name, nothing starts with Windows and your desktop picture
stays as it is:

```powershell
$env:DESKSLAB_SANDBOX = "$env:TEMP\deskslab-play"
mkdir "$env:DESKSLAB_SANDBOX\Desktop"
.\target\release\Deskslab.exe
```

`tests\end-to-end.ps1 -Exe target\release\Deskslab.exe` sets up, tidies, undoes, updates and removes it that way and checks
every step. With `-Real` it does so on the actual PC; only use that on a virtual machine. GitHub runs both for every pull
request.

The big test suite is in [`tests/golden`](tests/golden/README.md): deadlocks, attacks, faked updates, programs ended
half-way, speed. Run `python tests\golden\golden.py quick` while you work, and without `quick` before a release. It runs
on made-up PCs and hidden screens, so your own desktop stays as it is.

## Where things are

| | |
|---|---|
| `src/main.rs` | the command line |
| `src/window.rs`, `src/guide.rs` | the window, and the text of its guide |
| `src/bar.rs` | the side bar |
| `src/tidy.rs` | sorting the desktop, and undoing it |
| `src/auto.rs` | keeping it tidy: which new things move by themselves, and when |
| `src/drop.rs` | dragging things onto the side bar |
| `src/arrivals.rs` | what is new and gets a dot |
| `src/usage.rs` | how busy the PC is |
| `src/setup.rs` | installing, starting and removing |
| `src/update.rs`, `src/update/fetch.rs` | the update notice and the update, the only part that goes online |
| `src/wall/` | the live wallpaper; its scenes are in `scenes.rs`, `shaders/` and `assets/scenes/` |
| `src/style.rs`, `src/gfx.rs` | the look, and drawing with Direct2D |
| `tests/golden/` | the test suite, and how it works |

## House rules

- **Files come first.** Deskslab never deletes, overwrites or copies someone's files. A change to `tidy.rs` needs a test.
- **No administrator rights, no new dependencies** without a very good reason.
- **No network** except for updates in `src/update.rs`. Addresses stay constants, nothing is downloaded before somebody
  presses Update, and nothing is started unless its signature is right. A change there needs a test with a server that
  misbehaves.
- **Light on the PC.** Nothing may run while the desktop is out of sight.
- A wallpaper must be your own work or carry a licence that allows sharing it. Say in the pull request who made it.

## The legal part

You keep the copyright to what you contribute. By opening a pull request you confirm that it is yours to give, and that it
may be used under the project's [MIT licence](LICENSE). There is nothing else to sign. If you want to put that on record,
sign your commits off with `git commit -s` (the [Developer Certificate of Origin](https://developercertificate.org)).

Please also read the [code of conduct](CODE_OF_CONDUCT.md).
