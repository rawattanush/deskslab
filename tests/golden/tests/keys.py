# The shortcut that opens the side bar: another program has it, it is pressed a hundred times, it is switched off, the bar ends.
# Ctrl+Alt+Home is used here, not the usual one, which your own side bar has.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *

HOTKEY, CHANGED, CTRL_ALT = 0x0312, 0x8001, 3
free = lambda key: bool(u.RegisterHotKey(None, 77, CTRL_ALT, key)) and bool(u.UnregisterHotKey(None, 77))
HOME, B = 0x24, 0x42
b_free = free(B)
pc = PC(os.path.abspath(sys.argv[1]), ['a.pdf'], wallpaper=False)
rows = pc.env['GOLDEN_ROWS'] = os.path.join(pc.root, 'rows.txt')
pc.env['GOLDEN_POINTER'] = '800,400'  # away from the edge
state = lambda: dict(l.split('\t')[:2] for l in read(rows).splitlines() if l.split('\t')[0] in ('show', 'wide', 'typing'))
pc.run('--install', '--no-tidy')
check('a new one has the usual shortcut', pc.setting('keys') in (None, 'Ctrl+Alt+K'), read(pc.ini))
write(pc.ini, ''.join(l + '\r\n' for l in read(pc.ini).splitlines() if not l.startswith('keys=')) + 'keys=Ctrl+Alt+Home\r\n')
if not check('nobody has the one that is used here', free(HOME)):
    finish()

# ---- another program was first
u.RegisterHotKey(None, 78, CTRL_ALT, HOME)
bar, h = pc.bar()
watch = Watch(h)
time.sleep(1)
check('another program has it: the bar is there and answers', bar.poll() is None and answers(h))
u.UnregisterHotKey(None, 78)
u.PostMessageW(h, CHANGED, 0, 0)
check('  that one lets it go: now the bar has it', until(lambda: not free(HOME), 10))

# ---- pressed often. On this hidden screen Windows never gives the bar the keyboard, so it has to close again each time
for i in range(100):
    u.PostMessageW(h, HOTKEY, 1, 0)
check('pressed a hundred times: it answers', answers(h) and bar.poll() is None)
time.sleep(1)
for i in range(100):
    u.PostMessageW(h, HOTKEY, 1, 0)
    time.sleep(.01)
check('  and a hundred times more slowly', answers(h) and bar.poll() is None)
u.PostMessageW(h, HOTKEY, 7, 0)
check('  without the keyboard it does not stay open for ever', until(lambda: state().get('typing') == 'false' and float(state().get('show', 1)) < .01, 12), state())

# ---- senseless keys, as if they were typed into it
R = dice()
for i in range(3000):
    u.PostMessageW(h, R.choice([0x100, 0x101, 0x102, 0x104]), R.choice([9, 27, 32, 33, 34, 35, 36, 37, 38, 39, 40, 0x43, 0x41, 0xFFFF]), R.randrange(1 << 31))
    if i % 300 == 0:
        time.sleep(.05)
check('three thousand senseless keys: it answers', until(lambda: answers(h), 10) and bar.poll() is None)

# ---- another one, none, nonsense
pc.put('keys', 'Ctrl+Alt+B')
u.PostMessageW(h, CHANGED, 0, 0)
check('another shortcut: the old one is free again', until(lambda: free(HOME), 5))
pc.put('keys', 'off')
u.PostMessageW(h, CHANGED, 0, 0)
time.sleep(1)
check('switched off: both are free', until(lambda: free(HOME) and (free(B) or not b_free), 5))
pc.put('keys', 'Ctrl+Alt+Home')
u.PostMessageW(h, CHANGED, 0, 0)
check('and back', until(lambda: not free(HOME), 5))
watch.done('the side bar in all this')
u.PostMessageW(h, 0x10, 0, 0)
if not until(lambda: bar.poll() is not None, 6):
    bar.kill()
    bar.wait()
check('when it is gone, so is its shortcut', until(lambda: free(HOME), 5))
bar, h = pc.bar()
until(lambda: not free(HOME), 5)
bar.kill()
bar.wait()
check('  also when it was ended by force', until(lambda: free(HOME), 5))
check('removing', pc.run('--uninstall') == 0 and not os.path.exists(pc.data), pc.log())
pc.close()
finish()
