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
- It goes online for its own updates only. The [update notice](PRIVACY.md#the-update-notice) is one question, at each start,
  twice a day and when you click, to a fixed address on github.com over HTTPS, in a separate process that ends right
  after. All it takes from the answer is a version number, and only if it is a release of this project. With the switch
  off, it never goes online.
- It downloads something only when you press **Update now**, and only this project's own releases. See
  [how an update is checked](#how-an-update-is-checked).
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
asks you to install something; the update notice is a line in its side bar and window, and nothing happens until you press
it.

## How an update is checked

That a file comes from this project's page is not enough, because somebody could get into the account. So each release has
a small file next to it, `Deskslab.exe.sig`, with the version, the size and the SHA-256 of the program, signed (ECDSA P-256)
with a key that is not on GitHub. The other half of that key is built into Deskslab. Before a new version is started:

- the signature has to be right, and for exactly the version that was asked for, which has to be newer than yours;
- the file on your disk has to match it to the last byte. It is held from that check until it has started, so nothing can be
  put in its place.

Anything else is deleted, and the version you have stays. The download goes to github.com and from there to GitHub's own
servers, over HTTPS; a redirect to any other place is refused. Updates never run with administrator rights. Because this
check takes its place, Windows does not show its notice about an unknown publisher for updates; your antivirus looks at the
file as usual.

## Check your download

Releases are built by [GitHub Actions](.github/workflows/release.yml) from the tagged source, never on somebody's own PC.
The maintainer checks that proof before signing one.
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
