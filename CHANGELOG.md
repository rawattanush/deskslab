# Changelog

Versions follow [semantic versioning](https://semver.org).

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
