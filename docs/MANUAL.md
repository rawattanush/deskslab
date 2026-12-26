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
4. **Hide desktop icons** leaves nothing but the wallpaper on the desktop. Nothing is moved or deleted by it: everything is
   still there, under **Desktop** in the side bar. Untick it if you'd rather see the icons.
5. Press **Set up**. It takes a few seconds.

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
| `01 Projects` | code files, and folders that hold a code project |
| `02 Docs` | PDF, Word, Excel, slides, notes, web pages |
| `03 Images` | photos, screenshots, drawings |
| `04 Media` | music and videos |
| `05 Folders` | folders that were on the desktop |
| `06 Installers` | setup files, zips and other archives |
| `07 Other` | everything else |
| `Shortcuts` | app shortcuts |

Rename or add folders as you like. The side bar shows whatever is there; a number at the start of a name sets its place.

## The side bar

![The side bar](desktop.jpg)

| To | Do this |
|---|---|
| open it | push the mouse against the left edge of the main screen, or press `Ctrl+Alt+K` |
| see what is in a folder | click its name; click again to close it |
| open a file | click it |
| open a folder in Explorer | right-click it, or click the small arrow that appears on it |
| show a file in Explorer | right-click it |
| copy the path of a folder | click the icon with two sheets beside it; the one at the top is for the Workspace |
| open **This PC** or the **Recycle Bin** | click it, below your folders |
| see what is new | look for the dot beside a folder; it goes once you have opened that folder here |
| put something in a folder | drag it to the left edge of the screen, wait for the bar, and drop it on the folder |
| tidy the desktop at once | click **Tidy the desktop**; **Undo** appears next to it for 20 seconds |
| see what stayed on the desktop, and why | click the line that appears there after tidying |
| see how busy the PC is | look at the numbers under the date: processor, graphics chip, memory, battery |
| see which programs use most | click a number; click it again to close the list |
| open Task Manager | right-click the numbers |
| search | click the magnifier and type; `↑` `↓` choose, `Enter` opens, `Esc` clears |
| keep it on screen | right-click the top and choose **Keep the bar visible** |
| show or hide the desktop icons | right-click the top and choose **Show desktop icons** |
| open settings | right-click the top and choose **Settings** |
| close it until you sign in again | right-click the top and choose **Close until next sign-in** |

**With the keyboard:** `Ctrl+Alt+K` opens the bar with the cursor in the search field, and closes it again.

| Key | What it does |
|---|---|
| letters | search, wherever you are on the bar |
| `↑` `↓` `Page Up` `Page Down` `Home` `End` | go from line to line |
| `→` `←` | open and close a folder, or go to what is beside it |
| `Tab` `Shift+Tab` | go to the next part: the numbers, search, your folders, the system folders, wallpapers |
| `Enter` | open what is lit |
| `Ctrl+C` | copy the path of the folder or file |
| the menu key or `Shift+F10` | what a right-click does |
| `Esc` | clear the search, then close; you can go on typing where you were |

To use other keys or none, right-click the top and choose **Shortcut**. If another program already has the shortcut, it says
so there. Deskslab learns from Windows only that this shortcut was pressed; it does not see what you type elsewhere. In
games and presentations the shortcut does nothing.

What you drop is moved, not copied, and only within one drive: use Explorer for a USB stick or another disk. With `Ctrl` held
down, or from a program that only gives out copies, nothing happens.

**With the desktop icons hidden** you can still make a new folder or save a file on the desktop. It gets a dot and is under
**Desktop** in the side bar; right-click **Desktop** there to work with it in Explorer. The icons come back by themselves
while the side bar is switched off, or closed until you sign in again.

**The numbers** are new every second and turn to the bar's colour from 90 %, the battery from 20 % down. A battery or
graphics chip that the PC does not have is left out. Several processes of one program count together. Task Manager can
show slightly different numbers, because it looks at other moments. While the bar is away, nothing is measured except a
glance at processor, memory and battery every three seconds, so that the first number is right.

It stays away during games and presentations. When a video or another window fills the screen, hold the mouse at the edge a
moment longer.

## Wallpapers

Nineteen come with Deskslab. Click a small picture at the bottom of the side bar, or in Deskslab's window. The side bar
changes its colours to match.

**Your own pictures:** click **+** and choose one. Deskslab keeps a copy cropped to your screen. The picture itself is never
changed; if it has small lights in a dark scene, they glow gently, and otherwise it is still. Right-click its tile to take
it out again.

The wallpaper stops completely when something covers the desktop, when the screen is locked or off, on battery saver and
over remote desktop. On a PC without a suitable graphics chip it is a still picture.

## Tidying the desktop

Click **Tidy the desktop** in the side bar to do it at once. To see the whole list first, open Deskslab and choose **Tidy the
desktop** there, or right-click the top of the side bar. New files stay on the desktop until you tidy again, unless you
switch on **Keep it tidy**.

**Keep it tidy:** while it is on, new things on the desktop move into the Workspace by themselves, by the same rules.

- They wait until you have left them alone for ten minutes, and as long as they are open in a window.
- A new folder waits until it has a name and something in it. `New folder` stays where it is.
- What is on the desktop when you switch it on stays there. So does anything you put back, or bring back from the Workspace.
- It pauses during games and presentations, and needs the side bar to be on.

- Where it has put something, the side bar shows a dot.

**What stays, always:** programs and what belongs to them, files a program is using, unfinished downloads, things a shortcut
or the system points to, keys and password files, virtual disks and databases, links, and hidden files. They could stop
working in a new place.

**How it knows a code project:** by what is in the folder, never by its name. Program files such as `main.py`, a `venv`,
`.git` or `package.json`, or parts like `frontend` and `backend` make it a project. A folder of mostly documents or photos
with a stray script in it stays an ordinary folder. To leave projects or shortcuts where they are, click their chip. Deskslab
remembers that for the next time.

**After a project has moved:** open it from its new place in your editor. A Python environment (`venv`) remembers its old
place, so `activate` and `pip` can stop working; delete the `venv` folder and create it again, or use **Put it back**.

**Shortcuts of all users:** many installers put their shortcut on a desktop that every user of the PC shares. Deskslab
moves these too if you are the only user and Windows allows it. Otherwise they stay, and the list says why.

**Undo:** **Put it back** undoes the last thing Deskslab moved: a tidy, a drop on the side bar, or what **Keep it tidy** has
moved in a day. Press it again for the one before. What you dropped goes back to the folder it came from. A file you have
since moved, renamed or deleted yourself is left as it is. If the desktop has a new file with the same name, the old
one comes back as `name (2)`.

Files are moved, not copied, and each move is written down before it happens. A power cut in the middle loses nothing.

## Updating and removing

**Update:** press **Update now** in the side bar, or at the top of Deskslab's window. That is all: Deskslab downloads the
latest version from this project's releases on GitHub, checks that it is genuine, installs it and starts again. It does not
matter how many versions you have skipped. Your settings, your Workspace as you have arranged it, and everything on your
desktop stay as they are. What the old version leaves behind, the program and the wallpapers it drew, is deleted.

At the end, **What's new** shows what has changed since the version you had, also when you have skipped some. You can read it
again at any time: it is on the first page of Deskslab's window.

You can close the window while it is downloading; then nothing changes. If an update can't be finished, the window says
why, and the version you have goes on as before.

**Update by hand:** [download the new version](https://github.com/rawattanush/deskslab/releases/latest/download/Deskslab.exe),
open it and press **Update**. **Tidy my desktop** is off then unless you switch it on. Versions before 1.3.0 can only be
updated this way.

**Update notice:** while it is on, Deskslab asks GitHub at each start, and every twelve hours while it is running,
whether there is a new version. To know right away, open Deskslab and click **Check for updates now** at the top. If
there is one, the side bar and the window show **Update now**. It only looks at finished releases, and downloads nothing
before you press that. If the switch says **No answer from GitHub
lately**, something on the network is in the way, such as a proxy; then choose **Watch → Custom → Releases** on the
project page to hear about new versions.

Get new versions [from the project page](https://github.com/rawattanush/deskslab/releases/latest) only, never from a
message, an advert or another site.

**Remove:** open Deskslab and choose **Remove Deskslab**, or use Installed apps in Windows. Tick **Put my files back first**
if you want the desktop as it was. Otherwise the Workspace simply stays, with your files in it. Your old desktop picture
comes back, unless you have chosen another one since, and so do the desktop icons if Deskslab has hidden them.

One file, `deskslab-old-….tmp`, can remain in your Temp folder, because a program can't delete itself while it runs.
Windows cleans it up in time, or you can delete it.

## Questions

**Are my files copied or deleted?**
Neither. They move to another folder on the same drive.

**Does it sort new files by itself?**
Only if you switch on [Keep it tidy](#tidying-the-desktop). It is off to begin with.

**Where are my desktop icons?**
Hidden, not gone. They are under **Desktop** in the side bar, and in Explorer. To have them back on the desktop, right-click
the top of the side bar and choose **Show desktop icons**, or right-click the desktop itself and choose **View → Show desktop
icons**. Deskslab doesn't hide them again after that.

**Why are This PC and the Recycle Bin still on the desktop after tidying?**
They are not files but part of Windows, so they can't be moved. The side bar has both; **Hide desktop icons** takes them out
of sight.

**Does it slow my PC down, or drain the battery?**
Hardly. While the desktop is in view it uses 0 to 2 % of one processor core and a few per cent of the graphics chip. As soon
as a window covers the desktop, nothing. On battery saver the wallpaper stands still. While the side
bar is open, its numbers take 1 to 3 % of one core.

**Does it go online?**
Only for the update notice: at each start, twice a day and when you click **Check for updates now**, it asks GitHub for
the latest version number and sends nothing about you. Switch it off and Deskslab never goes online. [Privacy
policy](../PRIVACY.md).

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
| A file or folder did not move | After tidying, click the line in the side bar: it says why. If something in it is open, close editors and terminals, or restart the PC, and tidy again. |
| Something in OneDrive did not move | Wait until OneDrive has finished syncing, then try again. |
| An antivirus complains | [Check the file](../SECURITY.md#check-your-download). If it is genuine, please [report it](https://github.com/rawattanush/deskslab/issues) with the name of the antivirus. |
| Anything else | [Report it](https://github.com/rawattanush/deskslab/issues) and attach `deskslab.log` from `%LOCALAPPDATA%\Deskslab`. It can contain file names, so look through it first. |

## For administrators and scripts

| Command | What it does |
|---|---|
| `Deskslab.exe --install --quiet` | sets up for the current user and tidies the desktop; an update leaves the desktop alone |
| `Deskslab.exe --install --quiet --no-tidy` | sets up and leaves the files on the desktop |
| `Deskslab.exe --install --quiet --keep-icons` | sets up and leaves the desktop icons in sight |
| `Deskslab.exe --tidy --quiet` | tidies |
| `Deskslab.exe --undo --quiet` | puts the latest tidied files back |
| `Deskslab.exe --uninstall --quiet` | removes it; add `--files-back` to undo tidying first |

Setup without a window leaves the update notice and **Keep it tidy** off. To switch them on, put the lines `updates=1` and
`auto=1` into `settings.ini` in `%LOCALAPPDATA%\Deskslab`.

The exit code is 0 when all went well and 1 when not; the log has the details. The rest of the command line is described at
the top of [`src/main.rs`](../src/main.rs).

**What it changes on a PC, in full:** the two folders under `%LOCALAPPDATA%`, the Workspace, a Start menu shortcut, a sign-in
task called `Deskslab` (or an entry in the user's `Run` key where tasks are not allowed), an entry under Installed apps, and
the desktop picture, and whether the desktop icons are shown. All for one user; nothing needs administrator rights.
