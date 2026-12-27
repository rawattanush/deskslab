# The real program on a screen nobody sees: dots, hostile lists, thousands of files, and somebody who clicks like mad.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *

pc = PC(sys.argv[1])
check('setup hides the icons', pc.run('--install', '--no-tidy') == 0 and pc.setting('icons') == 'hidden', pc.log())
write(pc.at('Desktop', 'old.txt'))
bar, h = pc.bar()
check('the bar runs', h)
watch = Watch(h)
time.sleep(1)

os.mkdir(pc.at('Desktop', 'New folder'))
check('a new folder gets a dot', until(lambda: pc.new() == ['Desktop\\New folder']), pc.new())
os.rename(pc.at('Desktop', 'New folder'), pc.at('Desktop', 'Maths'))
check('its new name keeps the dot', until(lambda: pc.new() == ['Desktop\\Maths']), pc.new())
os.rename(pc.at('Desktop', 'old.txt'), pc.at('Desktop', 'older.txt'))
write(pc.at('Public Desktop', 'App ünï 中.lnk'))
check('a renamed old file does not, a shared shortcut does', until(lambda: 'Public Desktop\\App ünï 中.lnk' in pc.new()) and 'Desktop\\older.txt' not in pc.new(), pc.new())
os.rmdir(pc.at('Desktop', 'Maths'))
check('what is deleted loses its dot', until(lambda: pc.new() == ['Public Desktop\\App ünï 中.lnk']), pc.new())
pc.put('icons', 'untouched')
if pc.made and os.path.exists(pc.at('Data', 'away')):
    os.remove(pc.at('Data', 'away'))  # in the test copy the icons are this file
time.sleep(3.5)
write(pc.at('Desktop', 'seen.txt'))
time.sleep(4)
check('no dot while the icons are shown', not any('seen' in x for x in pc.new()), pc.new())
pc.put('icons', 'resting')
check('back after a rest: hidden again', until(lambda: pc.setting('icons') == 'hidden'), pc.setting('icons'))

seen = pc.at('Desktop', 'seen.txt')
for what, data in {
    'other places': f'\\\\10.255.255.1\\share\\x\r\nC:\\Windows\\win.ini\r\n\\\\?\\C:\\Windows\r\n{pc.root}\\Desktop\\..\\..\\x\r\n',
    'noise': os.urandom(300_000), '5 MB': f'{seen}\r\n' * 80_000, 'only zeros': b'\0' * 2_000_000,
}.items():
    write(pc.news, data)
    ok = until(lambda: not os.path.exists(pc.news) or os.path.getsize(pc.news) < 100_000, 8)
    check(f'a list of new things with {what}', ok and bar.poll() is None and answers(h))
if os.path.exists(pc.news):
    os.remove(pc.news)
os.mkdir(pc.news)
write(pc.at('Desktop', 'x1.txt'))
time.sleep(4)
check('a folder instead of the list', bar.poll() is None and answers(h))
shutil.rmtree(pc.news, ignore_errors=True)

many = [pc.at('Desktop', f'many {i}.txt') for i in range(3000)]
for f in many:
    write(f)
check('3000 files at once: 200 dots, and it answers', until(lambda: len(pc.new()) == 200, 15) and bar.poll() is None and answers(h), len(pc.new()))
for f in many:
    os.remove(f)
check('and none when they are gone', until(lambda: not any('many' in x for x in pc.new()), 15), len(pc.new()))
end, n = time.time() + 6, 0
while time.time() < end:  # things come and go all the time, and the mouse is everywhere
    f = pc.at('Desktop', f'flicker {n % 7}')
    n += 1
    try:
        os.rmdir(f) if os.path.isdir(f) else os.mkdir(f)
    except OSError:
        pass
    u.PostMessageW(h, 0x200, 0, (n * 37 % 900) << 16 | (n * 13 % 330))
    time.sleep(.004)
check('a busy desktop', bar.poll() is None and watch.so_far() < 3, f'{watch.so_far():.1f} s')

win, w = pc.window()
check('the window opens', w)
click(w, *ICONS_SWITCH)
check('a click shows the icons', pc.setting('icons') == 'untouched', pc.setting('icons'))
click(w, *ICONS_SWITCH)
check('another hides them', pc.setting('icons') == 'hidden', pc.setting('icons'))
click(w, *BAR_SWITCH)
check('without the side bar they come back', (pc.setting('bar'), pc.setting('icons')) == ('0', 'resting'), (pc.setting('bar'), pc.setting('icons')))
click(w, *ICONS_SWITCH)
check('and can not be hidden then', pc.setting('icons') == 'resting', pc.setting('icons'))
click(w, *BAR_SWITCH)
check('with it they are hidden again', pc.setting('bar') == '1' and until(lambda: pc.setting('icons') == 'hidden'), (pc.setting('bar'), pc.setting('icons')))
for i in range(120):
    click(w, *ICONS_SWITCH, wait=.01)
time.sleep(1.5)
check('120 fast clicks', win.poll() is None and answers(w) and pc.setting('icons') in ('hidden', 'untouched') and pc.setting('bar') == '1', read(pc.ini))
u.PostMessageW(w, 0x10, 0, 0)
try:
    closed = win.wait(25) == 0
except subprocess.TimeoutExpired:
    closed = False
check('the window closes', closed)
pc.put('icons', 'hidden')  # fast clicks may end either way; the test copy has its icons in a file of their own
if pc.made:
    write(pc.at('Data', 'away'))
time.sleep(3.5)
watch.done('the side bar in all this')

# "Close until next sign-in" is the last line of the menu at the top of the bar
for y in range(10, u.GetSystemMetrics(1) // 2, 25):
    u.PostMessageW(h, 0x200, 0, y << 16 | 40)
    u.PostMessageW(h, 0x205, 0, y << 16 | 40)
    if until(lambda: u.FindWindowW('#32768', None), .5):
        break
check('the menu opens', u.FindWindowW('#32768', None))
u.PostMessageW(h, 0x100, 0x26, 0)
time.sleep(.3)
u.PostMessageW(h, 0x100, 0x0D, 0)
check('closed for now: the icons come back', until(lambda: bar.poll() is not None) and pc.setting('icons') == 'resting', (bar.poll(), pc.setting('icons')))
check('removing while they rest', pc.run('--uninstall') == 0 and not os.path.exists(pc.data))
pc.close()
finish()
