# Security

## Report a problem

Please don't open a public issue for a security hole. Use
[Report a vulnerability](https://github.com/rawattanush/deskslab/security/advisories/new) instead: only the maintainers
see it. Say what you did, what happened, and which version and Windows build you use. You will get an answer as soon as
possible, normally within a week, and credit in the release notes if you like.

Only the latest release gets fixes. Research in good faith on your own PC is welcome; nobody will take legal steps against
you for it.

## What Deskslab can and can't do

- It runs with your normal rights, never as administrator, and installs no driver or service.
- It never downloads or installs anything. Its only network connection is the [update notice](PRIVACY.md#the-update-notice):
  one question, at each start, twice a day and when you click, to a fixed address on github.com over HTTPS, in a separate
  process that ends right after. All it takes from the answer is a version number, and only if it is a release of this
  project. A click on the notice opens this project's download page, an address that is built into the program. With the
  switch off, it never goes online.
- It never deletes your files. Undo records are checked: an altered one can't overwrite anything, or move it to another
  drive or into the network. Run as administrator, Deskslab puts things back on the desktop only.
- Things dropped on the side bar move only within one drive. A path in the network is refused before anything asks for it,
  because asking could already give away your sign-in.
- Windows loads its libraries from `System32` only, so a planted DLL next to the download is ignored. In 1.0.0 this did
  not cover libraries that other libraries ask for; since 1.1.0 it does, and every build is tested with a fake of each.
- The program is built with control flow guard, shadow stacks and overflow checks, and has one dependency: Microsoft's
  bindings to the Windows API.

## Get it from here only

The one place to download Deskslab is [this project's releases page](https://github.com/rawattanush/deskslab/releases). It
is not in any store or on any download site, and nobody will ever send it to you. Deskslab itself never shows a pop-up that
asks you to install something; the update notice is a line in its side bar and window, and it leads to that page.

## Check your download

Releases are built by [GitHub Actions](.github/workflows/release.yml) from the tagged source, never on somebody's own PC.
Each release lists a SHA-256 checksum:

```powershell
Get-FileHash .\Deskslab.exe
```

With the [GitHub CLI](https://cli.github.com) you can also have GitHub prove where the file came from:

```powershell
gh attestation verify .\Deskslab.exe --repo rawattanush/deskslab
```

Deskslab.exe is not signed with a paid certificate, so Windows may warn about an unknown publisher. The
[manual](docs/MANUAL.md#windows-protected-your-pc) explains what to do.
