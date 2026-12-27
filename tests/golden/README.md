# The golden tests

One command tests everything Deskslab promises: that no file is ever lost, that nothing hangs, that an update cannot be
faked, that it stays light. It ends with **ALL GOOD** or **NOT GOOD**, and says what exactly is wrong.

People who only use Deskslab never need this. It is for everybody who changes something.

```powershell
python -m pip install psutil numpy pillow cryptography
python tests\golden\golden.py quick
```

You need Windows 11 or 10, Python 3.12 or later, Git, and what [CONTRIBUTING](../../CONTRIBUTING.md) asks for to build
Deskslab. The first run builds five programs, which takes some minutes and about 2 GB in `target\golden`.

| Behind `golden.py` | What it does |
|---|---|
| `quick` | the short round, a few minutes: while you work on something |
| nothing | everything, about ten minutes: before every release |
| `locks attacks` | only these groups |
| `prove` | puts 22 mistakes in on purpose; every test has to notice its own (`prove order leak`: only these) |
| `--exe FILE` | tests a finished program, for example the one GitHub built for a release |
| `clean` | deletes what was built |

The last answer, with all numbers, is in `target\golden\last report.txt`.

## Is it safe to run on my own PC?

Yes, that is what it was made for. Every group gets a made-up PC in the Temp folder and a screen of its own that nobody
sees, so nothing pops up and your desktop, files, settings and clipboard are left alone. Your source is only read. At the
end the suite checks that your PC has not noticed anything: no window left open, no file missing, the same desktop
picture, nothing left in the registry.

- **Switch your own Deskslab off first**, in its window. Only one side bar can run at a time; the suite tells you if you forget.
- **Do not lock the PC meanwhile.** Windows then refuses the test of the copy icon its clipboard, and it says NOT CHECKED.
- It goes online for three things: the published versions it compares with (each has to match its checksum in
  [published.json](published.json)), the list of known weaknesses at osv.dev, and one real question to GitHub for a new version.

## What is tested

| Group | What it makes sure of |
|---|---|
| `style` | tidy source, no compiler warnings |
| `repo` | nothing private in the project, no leftovers, no waiting without a limit, links and versions right |
| `weak` | no known weakness in the parts Deskslab is built from |
| `exe` | virus scan, protections of Windows switched on, no new libraries or addresses, size |
| `unit` | the project's own rule tests, none left out |
| `e2e` | setting up, tidying, undoing, updating, removing; fake libraries beside the download |
| `clicks` | real clicks, thousands of files, broken lists; it always answers |
| `icons` | desktop icons switched by the program, by hand, by both, and with an Explorer that hangs |
| `locks` | deadlocks: every lock held by a frozen program, by one that dies, by several at once |
| `order` | nobody takes two locks in opposite orders, found from what the test copy wrote down |
| `updates` | from every published version to this one and back again, damaged settings |
| `kills` | ended at random moments while it tidies or sets up; no file may be lost |
| `attacks` | altered records, folders that lead elsewhere, broken pictures, senseless commands |
| `net` | it talks to GitHub and nobody else, and only when it may |
| `fetch` | the update with one press, with a made-up GitHub: a good one, lying, slow and broken ones, a full disk, everything ended half-way |
| `keys` | the shortcut of the side bar and the icon that copies a path |
| `notice` | a setting is changed in the very moment the side bar looks for changes |
| `held` | a switch is pressed while another program is reading the settings |
| `storm` | all rule tests side by side, long senseless input; memory and handles stay flat |
| `walls` | every wallpaper draws, moves, does not jump, fits all screens; what changed since the last version |
| `speed` | against the last published version, in turns: time, memory, processor, graphics chip |

## When something is red

1. Read the line behind FAIL. In brackets is what was seen instead.
2. Run that group again on its own: `golden.py icons`. With chance in it, the first line says how to get the same again
   (`GOLDEN_SEED`).
3. "Somebody else ran a Deskslab" means that another one was started at the same time. They get in each other's way.
4. A few limits are plain numbers, measured on one laptop: memory in `storm`, 4 ms for a picture in `speed`. If only such
   a number is red, run the version from before your change, and say so in the pull request.

NOT CHECKED is not a fault, but something the suite could not look at. For a release everything has to be looked at.

## How it works

| File | |
|---|---|
| `golden.py` | builds, starts the groups on hidden screens, judges, looks after your real PC |
| `kit.py` | what all tests share: a made-up PC, clicks, frozen programs, one way to say ok or FAIL |
| `made.py` | makes the **test copy**: your source with a few eyes and ears and the mistakes of `prove` built in |
| `where.py` | shows where the threads of a hanging program wait |
| `published.json` | the versions people may have, with the checksum of each |
| `tests/` | one file for each group, or for a few that belong together |

The program people get contains nothing of this. Whatever has to look inside runs on the test copy, and `exe` checks that
nothing of the tests is in the real one.

**"made.py has to be brought up to date"** means that you changed a line the test copy replaces. Look for it in `made.py`
and write the new line there.

**A new test** is a file in `tests/` that calls `check(what, ok, more)` and ends with `finish()`, and a line in `GROUPS`.
Give it a mistake as well: a `golden::fault("name")` in `made.py` and a line in `PROOFS`. A test that has never been red
proves nothing.

**After a release** add the version and the checksum of its `Deskslab.exe` to `published.json`. The next one is compared
with it.
