# As light and as quick as before? New and old take turns under the same stopwatch, and nothing else runs meanwhile.
# speed.py EXE [TESTPROGRAM of the test copy]
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *
import json, statistics

new, old = os.path.abspath(sys.argv[1]), before()
got = {'new': {}, 'old': {}}
keep = lambda who, what, x: got[who].setdefault(what, []).append(x)
for turn in range(3):
    for who, exe in (('old', old), ('new', new)) if turn % 2 else (('new', new), ('old', old)):
        pc = PC(exe, [f'{i}{e}' for i in range(150) for e in ('.pdf', '.jpg')])
        pc.run('--install', '--no-tidy')
        keep(who, 'setting up, s', pc.took)
        pc.run('--tidy')
        keep(who, 'tidying 300 files, s', pc.took)
        pc.run('--undo')
        keep(who, 'undoing that, s', pc.took)
        t = time.time()
        bar, h = pc.bar()
        until(lambda: answers(h))
        keep(who, 'side bar there after, s', time.time() - t)
        time.sleep(2.5)
        keep(who, 'side bar, % of one core', share(bar, 15))
        b = measure(bar)
        keep(who, 'side bar, MB', b[1])
        keep(who, 'side bar, handles', b[2])
        t = time.time()
        win = pc.start()
        until(lambda: answers(u.FindWindowW(WINDOW, None)), 20)
        keep(who, 'window there after, s', time.time() - t)
        w = u.FindWindowW(WINDOW, None)
        time.sleep(1.2)
        a = measure(win)
        t = time.time()
        for i in range(60):
            click(w, *ICONS_SWITCH, wait=.01)
        until(lambda: answers(w, 20000))
        keep(who, '60 clicks, s of work', measure(win)[0] - a[0])
        for p in (win, bar):
            p.kill()
            p.wait()
        time.sleep(.3)
        pc.run('--uninstall')
        pc.close()
ROOM = {'s': .35, '%': .1, 'MB': 4, 'handles': 30}  # below this a difference is only noise
for what in got['new']:
    n, o = (min(got[x][what]) for x in ('new', 'old'))  # the best of three: everything else is somebody else's fault
    room = ROOM['%' if '%' in what else 'MB' if 'MB' in what else 'handles' if 'handles' in what else 's']
    check(f'{what}: {n:.2f}, before {o:.2f}', n <= o * 1.2 + room, got)
check('the side bar at rest costs nearly nothing', min(got['new']['side bar, % of one core']) < 1.5 and min(got['new']['side bar, MB']) < 60, got['new'])
if len(sys.argv) > 2:
    p = subprocess.run([sys.argv[2], 'golden_cost', '--ignored', '--nocapture'], capture_output=True, text=True, creationflags=QUIET, timeout=200)
    cost = {}
    for l in p.stdout.splitlines():
        if 'GOLDEN cost' in l:
            _, k_, ms = l.split('GOLDEN cost ')[1].split()
            cost[k_] = min(cost.get(k_, 99), float(ms))
    top = sorted(cost.items(), key=lambda x: -x[1])
    check(f'{len(cost)} wallpapers: one picture takes the graphics chip at most {top[0][1]:.1f} ms ({top[0][0]})' if top else 'the wallpapers were measured', top and len(cost) >= 18 and top[0][1] < 4, top)
    note('ms for a picture: ' + ', '.join(f'{a} {b:.1f}' for a, b in top))
finish()
