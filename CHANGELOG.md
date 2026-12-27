# Changelog

Versions follow [semantic versioning](https://semver.org).

## Unreleased

- A setting is saved also when another program, a virus scanner for example, is reading the settings file in that moment.
  Until now the change was forgotten

## 1.3.0 - 2026-12-26

One press to update, keyboard control for the side bar, and wallpapers that no longer jump.

### Updates

- Update now does it: one press, and Deskslab downloads the new version, checks it, installs it and starts again. Until
  now it only opened the download page. It never starts without that press, and always goes to the latest version, however
  many you have skipped
- Only a genuine version is installed: each release carries a signature made with a key that is not on GitHub, and a file
  that doesn't match it is deleted
- When an update can't be finished, the version you have stays and keeps running
- From 1.1.0 or 1.2.0, get this version from the download page once more; from then on, Update does the rest
- What's new, a new page, shows after an update what has changed since the version you had. It is on the first page of the
  window, too

### Side bar

- Keyboard control: `Ctrl+Alt+K` opens the side bar, ready to search. Arrow keys, Tab, Enter and Esc do the rest, and
  `Ctrl+C` copies a path. The shortcut can be changed or switched off with a right-click on the top of the bar
- An icon beside every folder copies its path with one click
- A setting that is changed at the very moment the side bar looks for changes is no longer missed

### Wallpapers

- Wallpapers no longer jump when they have been running for two hours. This affected 14 of the 19, and the small lights in
  pictures you added

## 1.2.0 - 2026-12-24

A desktop with nothing on it but the wallpaper, a side bar that does more, and three new wallpapers.

### Wallpapers

- Three new ones: Jungle, where leaves sway in the breeze under passing clouds; Countryside, with wind in the rice fields
  and water in the canal; and Dreamy Boat, a night sky whose brush strokes flow
- Low Tide is made anew: waves break, run up the beach and drain back into the sea
- The pictures to choose from are smaller in the window, so that there is room for more of your own

### A clear desktop

- Hide desktop icons, a new switch, for a desktop with nothing but the wallpaper. Everything stays where it is and is under
  Desktop in the side bar. On for a new installation, where you can untick it; an update changes nothing. The icons come
  back when you switch it off, close the side bar or remove Deskslab
- Keep it tidy, a new switch: new things on the desktop move into the Workspace by themselves once you have left them alone
  for ten minutes. A new folder also waits for a name and something in it. What is there when you switch it on stays, and
  so does what you put back. It is off until you choose it
- A dot in the side bar shows where something new has arrived, until you have looked: on the desktop while its icons are
  hidden, and where Keep it tidy has put things

### Side bar

- How busy the PC is: processor, graphics chip, memory and battery. A click on a number lists the programs that use most of
  it, and a right-click opens Task Manager. It measures only while the bar is on the screen
- Drag files and folders onto a folder to move them there
- This PC and the Recycle Bin, one click away
- Tidy the desktop does it at once, with Undo next to it. When something stays on the desktop it says so, and a click tells
  what and why. A folder that something in it keeps open says that, too
- Desktop also lists the shortcuts that all users of the PC share
- The rows move closer together on a small screen, so that everything still fits

### Tidying

- Code projects with a Conda environment, or with a program next to a folder such as `src`, are recognised
- Kinds of things you leave out are remembered

### Setup and updates

- Deskslab looks for a new version at each start and twice a day, not only once a day, and tries again sooner when the PC
  was offline. Check for updates now, in the window, does it at once
- Setup tries again when a virus scanner holds the new program for a moment
- Removing Deskslab with "put my files back first" goes on when one file can't be put back

## 1.1.0 - 2026-12-24

- Security: a fake Windows library placed next to `Deskslab.exe`, for example in the Downloads folder, could be loaded
  through another library. All libraries now come from Windows' own folder. Updating is recommended
- Update notice: the side bar and the window say when there is a new version, and a click opens the download page. Nothing
  is downloaded by itself, nothing about you is sent, and a switch turns it off
- Updating clears out what the old version leaves behind, keeps the folders of your Workspace the way you arranged them,
  and leaves the desktop alone also when it is done from the command line
- App shortcuts and code projects now move with everything else; a click on their chip still leaves them out
- Code projects are recognised by what is in the folder, whatever it is called
- Shortcuts on the desktop shared by all users move too where Windows allows it, and are listed with the reason where not
- The side bar draws faster: about a quarter less work per frame while it opens, half as much while it is narrow
- A click on a search result always opens what it shows, also when the files are read again at that moment
- Undo also brings back files with two dots in a row in their name, such as `report..final.pdf`
- Folders that a tidied shortcut points to stay when you tidy again, and folders with a program deep inside stay too

## 1.0.0 - 2026-12-24

The first release.

- Side bar with folders, search and a wallpaper picker
- Sixteen live wallpapers, and your own pictures
- Desktop tidy-up with a preview and full undo
- Setup, guide and removal in one window; no administrator rights needed
