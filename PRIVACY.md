# Privacy policy

Applies to Deskslab 1.3.0 and later (up to 1.2.0 it never downloads anything, and 1.0.0 never goes online). Last changed:
25 December 2026.

**Deskslab collects nothing about you.** It has no account, no analytics, no advertising and no crash reports. It goes
online for one thing only, its own updates, and you can switch that off.

## The update notice

While **Update notice** is on, Deskslab asks github.com for the number of its latest version: at each start, every
twelve hours while it is running, and when you click **Check for updates now**. If there was no answer, it tries again
an hour later, or after ten minutes if the PC was offline. Nothing about you, your PC, your files or the version you use
is sent. As with every website, GitHub sees the internet address the question comes from, and so can tell roughly when
Deskslab is started there, under [GitHub's privacy statement][gh]. Whoever runs your network can see that github.com was
contacted.

When you press **Update now**, and only then, it also downloads the latest version from this project's releases. GitHub
sends that from a server of its own (a name ending in `githubusercontent.com`), which sees the same: your internet address
and which file was asked for.

You choose during setup, and can change it at any time in Deskslab's window. While it is off, Deskslab opens no network
connection at all, and **Check for updates now** is not shown. If you had version 1.0.0, it stays off until you have seen
the switch.

## What it reads on your PC

- The names, types and folders of things on your desktop and in your Workspace, to sort, list and search them. It does not
  read what is inside your documents.
- The names of files in the first four levels of folders on the desktop, to tell a code project or a program from an
  ordinary folder.
- The keyboard: Windows tells Deskslab when its own shortcut is pressed. It sees no other key, except what you type into
  the side bar itself. It puts a path on the clipboard when you ask for it, and never reads what is there.
- Shortcuts, and which programs are running, so that nothing in use is moved; and whether the PC has other
  users, who may need the shortcuts you share.
- How busy the processor, graphics chip, memory and battery are, and, when you click one of these numbers in the side
  bar, the names of the running programs that use most of it. They are shown there and never saved or sent.
- With **Keep it tidy** on, also the titles of open windows, to leave a file or folder alone while you have it open. They
  are compared with the names on your desktop and forgotten at once.
- The names and places of files you drop on the side bar.
- Pictures you add as wallpapers, and your present desktop picture, so it can be put back.

## What it keeps on your PC

In `%LOCALAPPDATA%\Deskslab`: your settings, the number of the latest version and when it was asked for, a record of
moved files (needed to undo), a list of what stays on the desktop (while **Keep it tidy** is on), a list of what is new
and has a dot, copies of the pictures you add, a copy of your old desktop picture, drawn wallpapers, a new version while
it is being installed, and a small log that can contain file names. The log is deleted and started again when it passes
128 KB.

All of it stays on your PC. Removing Deskslab deletes the whole folder.

## When something does go online

- **Help links**, **All the details** and **Download page** open this project's pages in your browser. From there,
  [GitHub's privacy statement][gh] applies.
- **Downloading** Deskslab and **reporting a problem** also happen on GitHub, under the same statement. Reports are
  public: take names and paths you want to keep private out of the log before you attach it.
- If Windows keeps your Desktop in **OneDrive**, your Workspace is next to it and OneDrive syncs both, as it did before.

## Questions and changes

Ask in the [issues](https://github.com/rawattanush/deskslab/issues). Changes to this policy are made in this file, so its
history shows every one of them.

[gh]: https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement
