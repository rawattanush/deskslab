# Deadlocks and hangs. Somebody has a lock and freezes, dies while holding it, or forty want it at once; windows freeze; Explorer hangs.
# Whatever happens: everything ends within its time, says so honestly, loses no file, and the windows go on answering.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *

R = dice()
# first: does the detector see a real deadlock? Two threads, two locks, opposite orders
p = subprocess.Popen([sys.executable, '-c', '''import ctypes, threading, time
k = ctypes.WinDLL("kernel32"); k.CreateMutexW.restype = ctypes.c_void_p; k.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_uint]
a, b = (k.CreateMutexW(None, False, None) for _ in "ab")
def f(x, y): k.WaitForSingleObject(x, 0xffffffff); time.sleep(.5); k.WaitForSingleObject(y, 0xffffffff)
[threading.Thread(target=f, args=q).start() for q in ((a, b), (b, a))]'''], creationflags=QUIET)
check('a deadlock made on purpose is seen', until(lambda: len(circles(p.pid)) == 2, 15))
p.kill()
p.wait()

FILES = ['a.pdf', 'b.jpg', 'c.txt', 'd.mp4', 'e.zip']
pc = PC(sys.argv[1], FILES, wallpaper=False)
check('setup', pc.run('--install', '--no-tidy') == 0, pc.log())
first = pc.files()


def at_once(*commands, limit=60, end=0):
    """Start all together, and end a few of them in the middle. -> {command: (exit code or 'hangs', seconds)}"""
    t, running, out = time.time(), {}, {}
    for i, c in enumerate(commands):
        running[f'{" ".join(c)} #{i}'] = subprocess.Popen([pc.exe, *c, *([] if c[0] in ('--auto', '--check') else ['--quiet'])], env=pc.env, creationflags=QUIET)
    for n in R.sample(sorted(running), end):
        time.sleep(R.random() / 3)
        running[n].kill()
    while running and time.time() - t < limit:
        for n, p in list(running.items()):
            if p.poll() is not None:
                out[n] = (p.returncode, round(time.time() - t, 1))
                del running[n]
        time.sleep(.02)
    for n, p in running.items():
        p.kill()
        p.wait()
        out[n] = ('hangs', limit)
    return out


# ---- 1. another process has the lock on moving files, and is frozen
bar, h = pc.bar()
win, w = pc.window()
watch = Watch(h, w)
hold = Holder(pc.lock('Files'))
check('the lock on files is taken by somebody who is frozen', all(hold.got))
freeze(hold.p)
out = at_once(('--tidy',), ('--undo',), ('--auto',))
worst = max(s for _, s in out.values())
check('tidy and undo give up in time and say so', [out[n][0] for n in out if '--auto' not in n] == [1, 1] and worst < 30, out)
check('tidying by itself does not wait at all', out['--auto #2'][0] == 0 and out['--auto #2'][1] < 5, out)
check('and nothing has moved', pc.files('Desktop') == first)
watch.done('bar and window meanwhile')
note(f'they gave up after {worst} s')

# ---- 2. it dies while holding the lock: the next one gets in at once
hold.die()
r = pc.run('--tidy')
check('the holder is ended: the next one gets in at once', r == 0 and pc.took < 10 and pc.files('Workspace') == first, (r, pc.took))
check('undo', pc.run('--undo') == 0 and pc.files('Desktop') == first)

# ---- 3. the lock on settings
hold = Holder(pc.lock('Settings'))
freeze(hold.p)
watch = Watch(h, w, limit=5)
click(w, *ICONS_SWITCH, wait=0)
check('settings are held: a click still counts, after a moment', until(lambda: pc.setting('icons') == 'untouched', 12), pc.setting('icons'))
watch.done('bar and window with frozen settings')
hold.die()
click(w, *ICONS_SWITCH)
check('afterwards a click counts at once', until(lambda: pc.setting('icons') == 'hidden', 4), pc.setting('icons'))

# ---- 4. the lock on icons
hold = Holder(pc.lock('Icons'))
freeze(hold.p)
watch = Watch(h, w, limit=5)
click(w, *ICONS_SWITCH, wait=0)
until(lambda: pc.setting('icons') == 'untouched', 15)
watch.done('bar and window with frozen icons')
u.PostMessageW(w, 0x10, 0, 0)
until(lambda: win.poll() is not None, 25)
check('the window closes all the same', win.poll() == 0, win.poll())
r = pc.run('--uninstall', limit=60)
check('removing ends in time', r in (0, 1) and pc.took < 45 and not FAILED_BADLY(r), (r, pc.took))
note(f'removing took {pc.took:.1f} s with frozen icons')
hold.die()
pc.run('--uninstall')

# ---- 5. everybody at once, again and again; some are ended in the middle
check('set up again', pc.run('--install', '--no-tidy') == 0, pc.log())
bar, h = pc.bar()
watch = Watch(h, limit=5)
slowest = 0
for turn in range(3):
    crowd = [R.choice([('--tidy',), ('--undo',), ('--auto',), ('--tidy',), ('--undo',), ('--check',)]) for _ in range(16)]
    out = at_once(*crowd, limit=90, end=4 * (turn == 2))
    slowest = max(slowest, *(s for _, s in out.values()))
    check(f'16 at once, round {turn + 1}{", four of them ended in the middle" if turn == 2 else ""}: all end', not any(c == 'hangs' for c, _ in out.values()), out)
    check('  no file is lost or doubled', pc.files() == first, set(pc.files()) ^ set(first))
note(f'the slowest of them needed {slowest} s')
watch.done('the bar in the crowd')
out = at_once(*[('--install', '--no-tidy'), ('--uninstall',)] * 3, limit=90)
check('three setups and three removals at once: all end', not any(c == 'hangs' for c, _ in out.values()), out)
check('  no file is lost', pc.files() == first)
r = pc.run('--install', '--no-tidy')
check('  and it can be set up afterwards', r == 0, pc.log())

# ---- 6. a part of it is frozen: nobody may wait for it for ever
for part, args, name in ((BAR, ('--bar',), 'side bar'), (WALL, ('--wallpaper', '--always'), 'wallpaper'), (WINDOW, (), 'window')):
    p = pc.start(*args)
    if not check(f'the {name} is there', until(lambda: u.FindWindowW(part, None), 20)):
        continue
    time.sleep(1)
    freeze(p)
    r = pc.run('--install', '--no-tidy', limit=60)
    check(f'an update goes on although the {name} is frozen', r in (0, 1) and pc.took < 40, (r, pc.took, pc.log()))
    note(f'that took {pc.took:.1f} s')
    if p.poll() is None:
        p.kill()
        p.wait()

# ---- 7. Explorer hangs while the wallpaper wants to get behind its icons
hung = subprocess.Popen([sys.executable, '-c', '''
import ctypes as C, time
from ctypes import wintypes as W
u = C.WinDLL('user32'); k = C.WinDLL('kernel32')
F = C.WINFUNCTYPE(C.c_ssize_t, C.c_void_p, W.UINT, C.c_size_t, C.c_ssize_t)
u.DefWindowProcW.argtypes = [C.c_void_p, W.UINT, C.c_size_t, C.c_ssize_t]; u.DefWindowProcW.restype = C.c_ssize_t
class WC(C.Structure): _fields_ = [('style', W.UINT), ('proc', F), ('a', C.c_int), ('b', C.c_int), ('inst', C.c_void_p), ('icon', C.c_void_p), ('cur', C.c_void_p), ('bg', C.c_void_p), ('menu', C.c_wchar_p), ('name', C.c_wchar_p)]
proc = F(lambda *a: u.DefWindowProcW(*a))
u.CreateWindowExW.restype = C.c_void_p; u.CreateWindowExW.argtypes = [W.DWORD, C.c_wchar_p, C.c_wchar_p, W.DWORD, C.c_int, C.c_int, C.c_int, C.c_int, C.c_void_p, C.c_void_p, C.c_void_p, C.c_void_p]
for n in ('Progman', 'SHELLDLL_DefView', 'WorkerW'):
    c = WC(proc=proc, name=n); u.RegisterClassW(C.byref(c))
p = u.CreateWindowExW(0, 'Progman', 'Program Manager', 0x90000000, 0, 0, 800, 600, None, None, None, None)
v = u.CreateWindowExW(0, 'SHELLDLL_DefView', '', 0x50000000, 0, 0, 800, 600, p, None, None, None)
w = u.CreateWindowExW(0, 'WorkerW', '', 0x50000000, 0, 0, 800, 600, p, None, None, None)
print(bool(p and v and w), flush=True)
time.sleep(600)
'''], stdout=subprocess.PIPE, text=True, creationflags=QUIET)
check('a made-up Explorer that hangs', hung.stdout.readline().strip() == 'True' and u.FindWindowW('Progman', None))
p = pc.start('--wallpaper', '--always')
c = None
if check('the wallpaper starts next to it', until(lambda: u.FindWindowW(WALL, None), 20)):
    c = u.FindWindowW(WALL, None)
    watch = Watch(c)
    time.sleep(12)
    watch.done('the wallpaper beside a hanging Explorer')
    u.PostMessageW(c, 0x10, 0, 0)  # Windows makes it wait for Explorer now: its window lies inside one of Explorer's
    time.sleep(1)
    r = pc.run('--install', '--no-tidy', limit=60)
    check('closing it waits for Explorer, but an update does not wait for ever', r in (0, 1) and pc.took < 40 and p.poll() is not None, (r, pc.took, where(p)))
    p = pc.start('--wallpaper', '--always')
    until(lambda: u.FindWindowW(WALL, None), 20)
    time.sleep(3)
    u.PostMessageW(u.FindWindowW(WALL, None), 0x10, 0, 0)
bar, h = pc.bar()
watch = Watch(h)
time.sleep(4)
watch.done('the bar beside a hanging Explorer')
hung.kill()
hung.wait()
check('Explorer is back: the wallpaper that waited for it ends at once', until(lambda: p.poll() is not None, 5), where(p))
r = pc.run('--uninstall', limit=60)
check('removing at the end', r == 0 and pc.files() == first, (r, pc.log()))
pc.close()
finish()
