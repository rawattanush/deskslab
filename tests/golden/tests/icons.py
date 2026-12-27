# The icons of the desktop: switched by the program, by hand, by both, and with an Explorer that hangs. (Test copy.)
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *

pc = PC(sys.argv[1], wallpaper=False)
away, stuck = pc.at('Data', 'away'), pc.at('Data', 'stuck')
show = lambda: 'hidden' if os.path.exists(away) else 'shown'
now = lambda: (show(), pc.setting('icons'))

check('setup hides them', pc.run('--install', '--no-tidy') == 0 and now() == ('hidden', 'hidden'), now())
win, w = pc.window()
os.remove(away)  # somebody uses the menu of the desktop
click(w, *BAR_SWITCH)
check('shown by hand, side bar off: shown for good', until(lambda: now() == ('shown', 'untouched'), 10), (now(), pc.setting('bar'), pc.log(3)))
click(w, *BAR_SWITCH, wait=1)
check('side bar on: still shown', now() == ('shown', 'untouched'), now())
click(w, *ICONS_SWITCH)
check('hidden with the switch', until(lambda: now() == ('hidden', 'hidden'), 10), now())
write(stuck)
click(w, *ICONS_SWITCH)
check('Explorer hangs: nothing is lost', now() == ('hidden', 'hidden'), now())
r = pc.run('--uninstall')
check('removal says so', r == 1 and show() == 'hidden', (r, show()))
os.remove(stuck)
os.remove(away)
until(lambda: win.poll() is not None, 6)
write(away)
check('already hidden by somebody: not ours', pc.run('--install', '--no-tidy') == 0 and now() == ('hidden', 'untouched'), now())
check('so removal leaves them hidden', pc.run('--uninstall') == 0 and show() == 'hidden', show())
os.remove(away)
pc.run('--install', '--no-tidy')
check('removal brings ours back', pc.run('--uninstall') == 0 and show() == 'shown', show())
pc.run('--install', '--no-tidy')
if os.path.exists(away):
    os.remove(away)
check('removal after showing them by hand', pc.run('--uninstall') == 0 and show() == 'shown', show())
write(stuck)
r = pc.run('--install', '--no-tidy')
check('setup with a hanging Explorer goes on and says so', r == 1 and show() == 'shown' and os.path.exists(pc.ini), (r, show()))
os.remove(stuck)
pc.run('--uninstall')
if win.poll() is None:
    win.kill()
time.sleep(.3)

# switched off while the bar itself is still there: it must not hide them again
pc.run('--install', '--no-tidy')
bar, h = pc.bar()
win, w = pc.window()
all3 = lambda: (*now(), pc.setting('bar'))
for i in range(2):
    click(w, *BAR_SWITCH)
    off = ('shown', 'resting', '0')
    until(lambda: all3() == off, 10)
    seen, end = set(), time.time() + 4.5
    while time.time() < end:
        seen.add(all3())
        time.sleep(.02)
    check(f'side bar off while it runs: icons shown and stay so ({i + 1})', seen == {off} and bar.poll() is None, (all3(), seen))
    click(w, *BAR_SWITCH)
    check('on again: hidden again', until(lambda: all3() == ('hidden', 'hidden', '1'), 8), all3())
for p in (win, bar):
    p.kill()
    p.wait()
time.sleep(.3)
check('removal at the end', pc.run('--uninstall') == 0 and show() == 'shown')
pc.close()
finish()
