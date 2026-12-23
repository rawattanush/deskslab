<p align="center"><img src="docs/icon.png" width="96" alt=""></p>
<h1 align="center">Deskslab</h1>
<p align="center">A side bar, live wallpapers and a tidy desktop for Windows. One file, no installer, nothing online.</p>
<p align="center">
  <a href="https://github.com/rawattanush/deskslab/releases/latest/download/Deskslab.exe"><b>Download for Windows</b></a>
  &nbsp;·&nbsp; <a href="docs/MANUAL.md">Manual</a>
  &nbsp;·&nbsp; <a href="https://github.com/rawattanush/deskslab/actions/workflows/ci.yml"><img src="https://github.com/rawattanush/deskslab/actions/workflows/ci.yml/badge.svg" alt="Checks" align="top"></a>
</p>

![The side bar, open over the Horizon wallpaper](docs/desktop.jpg)

## What it does

**Side bar.** Push the mouse against the left edge of the screen. Your folders, a search for apps and files, and the
wallpapers slide in; move away and they are gone.

**Live wallpapers.** Sixteen come with it, each with motion of its own, and you can add your own pictures. The side bar
takes on the colours of the one you choose. They draw only while you can see the desktop.

![Four of the wallpapers moving](docs/motion.webp)

**A tidy desktop.** Files on the desktop move into a `Workspace` folder, sorted into documents, images, projects and so on.
You see the whole list first. Nothing is deleted or overwritten, and one click puts everything back.

![The list of what will move](docs/tidy.jpg)

## Set it up

1. [Download `Deskslab.exe`](https://github.com/rawattanush/deskslab/releases/latest/download/Deskslab.exe) and open it.
2. If Windows says it "protected your PC", choose **More info**, then **Run anyway**. The file has no paid signature;
   [how to check that it is the real one](SECURITY.md#check-your-download).
3. Pick what you want and press **Set up**.

It needs Windows 10 (version 1809 or later) or Windows 11, 64-bit, and about 100 MB. No administrator rights.

| Where | What |
|---|---|
| `C:\Users\You\Workspace` | your tidied files, in ordinary folders |
| `%LOCALAPPDATA%\Deskslab` | settings, undo records, wallpapers you add |
| `%LOCALAPPDATA%\Programs\Deskslab` | the program |

To remove it, open Deskslab from the Start menu and choose **Remove Deskslab**, or use Installed apps in Windows. Your files
stay, or go back to the desktop first if you tick that.

## How light it is

Measured on a laptop with a Ryzen 7 8840HS and its built-in graphics, at 1920 × 1200:

| | Processor | Graphics | Memory in use |
|---|---|---|---|
| Desktop in view | 0 to 2 % of one core | 4 to 8 % | about 7 MB |
| Something maximised in front | 0 % | 0 % | about 7 MB |

It is written in Rust and draws with Windows' own Direct2D and Direct3D. There is no browser inside.

## The wallpapers

![All sixteen wallpapers](docs/wallpapers.jpg)

Horizon, Aurora, Night Rain and Swell are computed while they run; Horizon traces light around a black hole. The others are
pictures with hand-made motion, and those pictures [have their own terms](assets/scenes/README.md).

## Take part

[Report a problem or suggest something](https://github.com/rawattanush/deskslab/issues), or read
[how to contribute](CONTRIBUTING.md).

## Legal

Free and open source under the [MIT licence](LICENSE), except for the [picture scenes](assets/scenes/README.md). Provided
without warranty and used [at your own risk](DISCLAIMER.md). It [collects nothing](PRIVACY.md).
[Everything legal on one page](docs/LEGAL.md).
