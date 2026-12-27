# Every wallpaper: it draws, it moves, softly, without a jump when its hour is over, on screens of all shapes; and what changed since the last version.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *
import re
from concurrent.futures import ThreadPoolExecutor
import numpy as np
from PIL import Image

exe, old = os.path.abspath(sys.argv[1]), before()
made = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 and os.path.exists(sys.argv[2]) else None
pc = PC(exe)
KEYS = re.findall(r'\b(?:made|drawn)!\(\s*"(\w+)"', read(os.path.join(PROJECT, 'src', 'wall', 'scenes.rs')))
SHAPES = [(1080, 1920), (3440, 1440), (800, 600), (3840, 2160)]


def draw(key, w, h, t, n=1, step=1 / 24, program=exe, tag=''):
    f = pc.at(f'{key}{w}x{h}t{t}{tag}.png')
    if pc.run('--draw', key, f, str(w), str(h), str(t), str(n), repr(step), exe=program, quiet=False, limit=120) != 0:
        return None
    names = [f] if n == 1 else [f'{f[:-4]}-{i:03}.png' for i in range(n)]
    out = []
    for x in names:
        with Image.open(x) as i:
            out.append(np.asarray(i.convert('RGB')).astype(np.int16))
        os.remove(x)
    return out


# a picture that somebody adds: a dark town with small lights, which breathe
OWN, folder = 'p00000000000000aa', os.path.join(pc.data, 'pictures')
rng, town = np.random.default_rng(5), np.full((800, 1280, 3), 14.0)
yy, xx = np.mgrid[:800, :1280]
for _ in range(70):
    x, y, r = rng.integers(20, 1260), rng.integers(20, 780), rng.uniform(2, 6)
    town += np.exp(-((xx - x) ** 2 + (yy - y) ** 2) / (2 * r * r))[..., None] * np.array([230, 170, 90])
os.makedirs(folder, exist_ok=True)
Image.fromarray(town.clip(0, 255).astype('uint8')).save(os.path.join(folder, OWN + '.png'))
write(os.path.join(folder, OWN + '.txt'), 'A TOWN\n' + ' '.join(['40'] * 15) + '\n')


def most(a, b):
    """How much the busiest little square of 16 x 16 points changes. The average of the whole picture hides a jump of one lamp."""
    return float(np.abs(a - b).mean(-1).reshape(50, 16, 80, 16).mean((1, 3)).max())


def one(key):
    bad_, d = [], lambda a, b: float(np.abs(a - b).mean())
    slow = draw(key, 1280, 800, 5, 4, 2.0)
    fast = draw(key, 1280, 800, 40, 3)
    if not slow or not fast:
        return key, ['does not draw'], ''
    light = float(slow[0].mean())
    if not 2 < light < 235 or slow[0].std() < 4:
        bad_.append(f'nearly empty (light {light:.0f})')
    moves = max(d(slow[0], f) for f in slow[1:])
    if moves < (.02 if key != OWN else .002):  # only a few small lights
        bad_.append('nothing moves')
    normal = max(d(fast[0], fast[1]), d(fast[1], fast[2]))
    if normal > 12:
        bad_.append(f'flickers ({normal:.1f} from one picture to the next)')
    if made and key != 'horizon':  # that one has a clock of its own
        # the picture when the clock starts again, and the one that would be there if it did not. A blink in between can't hide a jump then
        on, again = draw(key, 1280, 800, 1e9 + 7200, program=made, tag='on'), draw(key, 1280, 800, 7200, program=made, tag='again')
        if not on or not again:
            bad_.append('does not draw at 7200 s')
        elif (jump := most(on[0], again[0])) > 4:
            bad_.append(f'jumps after 7200 s (all of it {d(on[0], again[0]):.1f}, one place {jump:.0f})')
        real = draw(key, 1280, 800, 7200)  # what was measured with the test copy has to count for the program people get
        if again and (not real or most(real[0], again[0]) > 1):
            bad_.append('the program draws something else than the test copy')
    for hour in () if made and key != 'horizon' else (3600, 7200):
        s = draw(key, 1280, 800, hour - 4.5 / 24, 10)
        if not s:
            bad_.append(f'does not draw at {hour} s')
            continue
        steps, places = [d(a, b) for a, b in zip(s, s[1:])], [most(a, b) for a, b in zip(s, s[1:])]
        (all_, all_n), (part, part_n) = [(v[4], max(v[:4] + v[5:])) for v in (steps, places)]  # step 4 is the one across
        if all_ > max(all_n, normal) * 3 + .4 or part > part_n * 1.5 + 6:
            bad_.append(f'jumps after {hour} s (all of it {all_:.1f}, normally {all_n:.1f}; one place {part:.0f}, normally {part_n:.0f})')
    for w, h in SHAPES:
        s = draw(key, w, h, 12)
        if key == OWN and s:
            continue  # that it fits every shape is in the unit tests
        if not s or s[0].shape != (h, w, 3) or s[0].std() < 4 or not 2 < s[0].mean() < 235:
            bad_.append(f'wrong on {w} x {h}')
    a, b = draw(key, 1920, 1200, 47.3), draw(key, 1920, 1200, 47.3, program=old, tag='old')
    change = 'new' if not b else '' if a and (a[0] == b[0]).all() else f'{float((a[0] != b[0]).any(-1).mean()):.1%} of its points differ'
    return key, bad_, change


# the first drawing of HORIZON on a screen size takes a while and is kept
with ThreadPoolExecutor(5) as pool:
    done = list(pool.map(one, [*KEYS, OWN]))
for key, wrong, _ in done:
    check(f'{key if key != OWN else "a picture of your own"}: draws, moves, no jump, {len(SHAPES)} other screens', not wrong, wrong)
changed = [f'{k_ if k_ != OWN else "your own picture"} ({c})' for k_, _, c in done if c]
note(f'compared with {LAST}: ' + (', '.join(changed) if changed else f'all {len(done)} are the same, point for point'))
check('a made-up name draws no rubbish', not FAILED_BADLY(pc.run('--draw', 'nosuchscene', pc.at('x.png'), quiet=False)))
finish_later = [draw(k_, 1280, 800, 1e7, 2) for k_ in KEYS[:3]]
check('after four months without a restart', all(s and s[0].std() > 4 for s in finish_later))
pc.close()
finish()
