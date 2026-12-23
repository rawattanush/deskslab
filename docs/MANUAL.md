# Deskslab manual

- [Set it up](#set-it-up)
- [Where your things are](#where-your-things-are)
- [The side bar](#the-side-bar)
- [Wallpapers](#wallpapers)
- [Tidying the desktop](#tidying-the-desktop)
- [Updating and removing](#updating-and-removing)
- [Questions](#questions)
- [When something is wrong](#when-something-is-wrong)
- [For administrators and scripts](#for-administrators-and-scripts)

## Set it up

1. Download [`Deskslab.exe`](https://github.com/rawattanush/deskslab/releases/latest/download/Deskslab.exe) and open it.
2. Choose the parts you want. All of them can be switched on and off later.
3. Under **Tidy my desktop**, the light chips are the kinds of files that will move. Click one to leave it out.
   **See every file** shows the complete list, with the reason for everything that stays.
4. Press **Set up**. It takes a few seconds.

![The setup page](setup.jpg)

You can delete the downloaded file afterwards; Deskslab keeps its own copy and is in the Start menu from now on.

### Windows protected your PC

Windows shows this blue notice for programs without a paid signing certificate that it hasn't seen often. Deskslab is one of
them. Choose **More info**, then **Run anyway**. If you'd like to be sure first,
[check the file](../SECURITY.md#check-your-download). If **Run anyway** is missing, whoever manages the PC has switched it
off; ask them.

## Where your things are

Open Deskslab and choose **How it works** to see these places for your PC. Click one there to open it.

| Place | What is in it |
|---|---|
| `C:\Users\You\Workspace` | Everything tidied from the desktop. An ordinary folder: open it, add to it, back it up. If your desktop is in OneDrive, the Workspace is next to it, in OneDrive. If you already had a folder called Workspace, yours is left alone and this one is called `Deskslab Workspace`. |
| `C:\Users\You\Desktop` | What Deskslab left alone, and anything new. |
| `%LOCALAPPDATA%\Deskslab` | Settings, undo records, wallpapers you added, the log. Don't delete it: without the undo records, files can't be put back with a click. |
| `%LOCALAPPDATA%\Programs\Deskslab` | The program, one file, and the legal texts. |

`%LOCALAPPDATA%` is `C:\Users\You\AppData\Local`. You can paste either form into the address bar of Explorer.

Inside the Workspace:

| Folder | What goes there |
|---|---|
| `01 Projects` | code files, and code projects if you pick them |
| `02 Docs` | PDF, Word, Excel, slides, notes, web pages |
| `03 Images` | photos, screenshots, drawings |
| `04 Media` | music and videos |
| `05 Folders` | folders that were on the desktop |
| `06 Installers` | setup files, zips and other archives |
| `07 Other` | everything else |
| `Shortcuts` | app shortcuts, if you pick them |

Rename or add folders as you like. The side bar shows whatever is there; a number at the start of a name sets its place.

## The side bar

![The side bar](desktop.jpg)

| To | Do this |
|---|---|
| open it | push the mouse against the left edge of the main screen |
| see what is in a folder | click its name; click again to close it |
| open a file | click it |
| open a folder in Explorer | right-click it, or click the small arrow that appears on it |
| show a file in Explorer | right-click it |
| search | click the magnifier and type; `↑` `↓` choose, `Enter` opens, `Esc` clears |
| keep it on screen | right-click the top and choose **Keep the bar visible** |
| open settings | right-click the top and choose **Settings** |
| close it until you sign in again | right-click the top and choose **Close until next sign-in** |

It stays away during games and presentations. When a video or another window fills the screen, hold the mouse at the edge a
moment longer.

## Wallpapers

Click a small picture at the bottom of the side bar, or in Deskslab's window. The side bar changes its colours to match.

**Your own pictures:** click **+** and choose one. Deskslab keeps a copy cropped to your screen. The picture itself is never
changed; if it has small lights in a dark scene, they glow gently, and otherwise it is still. Right-click its tile to take
it out again.

The wallpaper stops completely when something covers the desktop, when the screen is locked or off, on battery saver and
over remote desktop. On a PC without a suitable graphics chip it is a still picture.

## Tidying the desktop

New files stay on the desktop until you tidy again: open Deskslab and choose **Tidy the desktop**, or right-click the top of
the side bar.

**What stays, always:** programs and what belongs to them, files a program is using, unfinished downloads, things a shortcut
or the system points to, keys and password files, virtual disks and databases, links, and hidden files. They could stop
working in a new place.

**What moves only if you pick it:** app shortcuts and code projects.

**Undo:** **Put it back** returns the files of the latest tidy to the desktop. Press it again for the one before. A file you
have since moved, renamed or deleted yourself is left as it is. If the desktop has a new file with the same name, the old
one comes back as `name (2)`.

Files are moved, not copied, and each move is written down before it happens. A power cut in the middle loses nothing.

## Updating and removing

**Update:** download the new version and open it. Your settings and files stay. Deskslab never looks for updates itself; to
hear about them, choose **Watch → Custom → Releases** on the project page.

**Remove:** open Deskslab and choose **Remove Deskslab**, or use Installed apps in Windows. Tick **Put my files back first**
if you want the desktop as it was. Otherwise the Workspace simply stays, with your files in it. Your old desktop picture
comes back, unless you have chosen another one since.

One file, `deskslab-old-….tmp`, can remain in your Temp folder, because a program can't delete itself while it runs.
Windows cleans it up in time, or you can delete it.

## Questions

**Are my files copied or deleted?**
Neither. They move to another folder on the same drive.

**Does it sort new files by itself?**
No. It moves things only when you tell it to.

**Does it slow my PC down, or drain the battery?**
Hardly. While the desktop is in view it uses 0 to 2 % of one processor core and a few per cent of the graphics chip. As soon
as a window covers the desktop, nothing. On battery saver the wallpaper stands still.

**Does it go online?**
Never. [Privacy policy](../PRIVACY.md).

**Can I use it on two screens?**
Yes. The side bar and the live wallpaper are on the main screen; the others show a still picture.

**Can I move the Workspace?**
Yes, on the same drive as the desktop. Choose **Put it back** first if you still want to undo something, because undo looks
for files where it left them. Then move the folder, open `settings.ini` in `%LOCALAPPDATA%\Deskslab` with Notepad and change
the line `workspace=` to the new place. The side bar notices by itself.

**Can I use it at work? Do I have to pay, or sign anything?**
It is free everywhere, and there is nothing to sign. At work, ask whoever runs the PCs.
[The legal side on one page](LEGAL.md).

**What if it breaks something?**
You use it [at your own risk](../DISCLAIMER.md), like most free software. Keep a backup of files that matter.

## When something is wrong

| What you see | What to do |
|---|---|
| The side bar does not come | Open Deskslab from the Start menu and switch **Side bar** off and on. In a full-screen game it stays away on purpose. |
| The wallpaper does not move | Some motion is slow, or comes now and then. Look at the desktop with no window maximised, and check that battery saver is off. The log says if the graphics chip is too slow. |
| It does not start with Windows | Switch **Start with Windows** off and on. Some company PCs forbid it. |
| A file did not move | It was probably open. Close the program and tidy again. The page says which file and why. |
| Something in OneDrive did not move | Wait until OneDrive has finished syncing, then try again. |
| An antivirus complains | [Check the file](../SECURITY.md#check-your-download). If it is genuine, please [report it](https://github.com/rawattanush/deskslab/issues) with the name of the antivirus. |
| Anything else | [Report it](https://github.com/rawattanush/deskslab/issues) and attach `deskslab.log` from `%LOCALAPPDATA%\Deskslab`. It can contain file names, so look through it first. |

## For administrators and scripts

| Command | What it does |
|---|---|
| `Deskslab.exe --install --quiet` | sets up for the current user, and tidies the desktop |
| `Deskslab.exe --install --quiet --no-tidy` | sets up and leaves the desktop alone |
| `Deskslab.exe --tidy --quiet` | tidies |
| `Deskslab.exe --undo --quiet` | puts the latest tidied files back |
| `Deskslab.exe --uninstall --quiet` | removes it; add `--files-back` to undo tidying first |

The exit code is 0 when all went well and 1 when not; the log has the details. The rest of the command line is described at
the top of [`src/main.rs`](../src/main.rs).

**What it changes on a PC, in full:** the two folders under `%LOCALAPPDATA%`, the Workspace, a Start menu shortcut, a sign-in
task called `Deskslab` (or an entry in the user's `Run` key where tasks are not allowed), an entry under Installed apps, and
the desktop picture. All for one user; nothing needs administrator rights.
