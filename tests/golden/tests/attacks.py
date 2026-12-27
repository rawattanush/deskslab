# Somebody means harm, or a disk is dying: altered records and settings, folders that lead elsewhere, broken pictures, junk of all kinds.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *
import _winapi

R = dice()
FILES = ['a.pdf', 'b.jpg', 'c.txt']
pc = PC(sys.argv[1], wallpaper=False)


def plant():
    """Three files with something of their own in them, back where they were."""
    for q, _, fs in walk(pc.root):
        for f in fs:
            if read(os.path.join(q, f)).startswith('mine: '):
                os.remove(os.path.join(q, f))
    for f in FILES:
        write(pc.at('Desktop', f), 'mine: ' + f)


plant()
outside = os.path.join(WORK, f'treasure-{os.getpid()}')  # nothing in here may ever change
gone(outside)
os.makedirs(outside + '/deep')
for i in range(5):
    write(f'{outside}/{i}.txt', f'treasure {i}')
    write(f'{outside}/deep/{i}.png', f'deep {i}')
look = lambda: sorted((os.path.relpath(os.path.join(q, f), outside), read(os.path.join(q, f))) for q, _, fs in walk(outside) for f in fs)
treasure = look()
above = lambda: sorted(os.listdir(WORK))
safe = lambda: look() == treasure
mine = lambda: sorted(t for q, _, fs in walk(pc.root) for f in fs if (t := read(os.path.join(q, f))).startswith('mine: '))
ALL = sorted('mine: ' + f for f in FILES)  # wherever they are and whatever they are called: they must be there, once

def far_shortcut():
    """A shortcut to a program on a PC that never answers, byte by byte: Windows itself would ask that PC while making it."""
    from struct import pack
    share, rest = b'\\\\10.255.255.1\\share\0', b'x.exe\0'
    net = pack('<IIIII', 20 + len(share), 2, 20, 0, 0x20000) + share
    info = pack('<IIIIIII', 28 + len(net) + len(rest), 28, 2, 0, 0, 28, 28 + len(net)) + net + rest
    head = pack('<I', 76) + bytes.fromhex('0114020000000000c000000000000046') + pack('<II', 0x82, 0) + b'\0' * 24 + pack('<IIIHHII', 0, 0, 1, 0, 0, 0, 0)
    assert len(head) == 76
    return head + info + b'\0\0\0\0'


# ---- records of tidying that somebody has altered
check('setup with tidying', pc.run('--install') == 0 and pc.files('Workspace'), pc.log())
real = next(os.path.join(pc.data, 'tidy', f) for f in os.listdir(os.path.join(pc.data, 'tidy')))
text, around = read(real), above()
moved = [l.split('\t') for l in text.splitlines() if l.startswith('move\t')]
to = moved[0][2]
BAD = {
    'a way out of the desktop': f'move\t..\\..\\..\\out.txt\t{to}', 'a full path as a name': f'move\t{outside}\\new.txt\t{to}',
    'over the treasure': f'move\t{outside}\\1.txt\t{to}', 'a hidden stream': f'move\ta.txt:hidden\t{to}', 'a place in the network': 'move\tx.txt\t\\\\10.255.255.1\\s\\x.txt',
    'a device': 'move\tx.txt\t\\\\.\\PhysicalDrive0', 'dropped from elsewhere, with dots': f'from\t{outside}\\deep\\..\\1.txt\t{to}',
    'folders to delete': f'made\t{outside}\r\nmade\t{outside}\\deep\r\nmade\tC:\\Windows', 'a line of 5 MB': 'move\t' + 'x' * 5_000_000 + f'\t{to}', 'noise': os.urandom(200_000),
}
for what, line in BAD.items():
    write(real, line if isinstance(line, bytes) else text.splitlines()[0] + '\r\n' + line + '\r\n')
    r = pc.run('--undo', limit=60)
    check(f'record with {what}', not FAILED_BADLY(r) and safe() and above() == around and mine() == ALL and pc.took < 20, (r, pc.took, above(), pc.log(3)))
    # begin again, tidied like before
    plant()
    shutil.rmtree(os.path.dirname(real), ignore_errors=True)
    pc.run('--tidy')
    real = next(os.path.join(pc.data, 'tidy', f) for f in os.listdir(os.path.join(pc.data, 'tidy')))
    text = read(real)
    around = above()
check('the true record still works', pc.run('--undo') == 0 and len(pc.files('Desktop')) == 3 and mine() == ALL, pc.log())

# ---- settings
pc.run('--install', '--no-tidy')
good = read(pc.ini)
for w_ in ['\\\\10.255.255.1\\share\\Workspace', '\\\\.\\PhysicalDrive0', 'NUL', 'relative\\path', pc.at('Desktop'), pc.at('Desktop', 'inside'), pc.at('Desktop', 'a.pdf'),
           'C:' + '\\x' * 4000, pc.at('Workspace') + '\\..\\..', '?*<>|', '']:
    write(pc.ini, '\r\n'.join(f'workspace={w_}' if l.startswith('workspace=') else l for l in good.splitlines()))
    r = pc.run('--tidy', limit=60)
    check(f'Workspace is {w_[:40]!r}', not FAILED_BADLY(r) and safe() and mine() == ALL and pc.took < 30, (r, pc.took, mine(), pc.log(3)))
    pc.run('--undo')
for extra in ['scene=..\\..\\..\\evil\r\n', 'scene=' + 'a' * 100_000 + '\r\n', 'leave=' + ',' * 100_000 + '\r\n', '=\r\n=\r\n===\r\n', '\ufeff\u202e\0']:
    write(pc.ini, good + extra)
    r = pc.run('--tidy')
    check(f'settings with {extra[:18]!r}', not FAILED_BADLY(r) and safe() and mine() == ALL, (r, pc.log(3)))
    pc.run('--undo')
for f in ('stays.txt', 'folders.txt', 'update.ini', 'new.txt'):
    for data in (os.urandom(100_000), (outside + '\r\n') * 3, '\0' * 100_000, '9' * 100_000):
        write(pc.ini, good)
        write(os.path.join(pc.data, f), data)
        codes = [pc.run('--auto', quiet=False), pc.run('--check', quiet=False), pc.run('--tidy'), pc.run('--undo')]
        if any(map(FAILED_BADLY, codes)) or not safe() or mine() != ALL:
            check(f'{f} is junk', False, (codes, mine(), pc.log(3)))
check('junk in the other files of its data', safe())

# ---- folders that lead elsewhere: removing Deskslab must not empty what is behind them
write(pc.ini, good)
for d in ('pictures', 'stills', 'cache', 'before', 'tidy'):
    p = os.path.join(pc.data, d)
    shutil.rmtree(p, ignore_errors=True)
    _winapi.CreateJunction(outside, p)
_winapi.CreateJunction(outside, pc.at('Desktop', 'Treasure'))
os.makedirs(pc.at('Workspace'), exist_ok=True)
r = [pc.run('--tidy'), pc.run('--install', '--no-tidy')]
check('its folders lead elsewhere: it goes on', not any(map(FAILED_BADLY, r)), r)
check('  a link on the desktop is not followed', all(os.path.exists(f'{outside}/{i}.txt') for i in range(5)))
extra = [f for f, _ in look() if (f, read(os.path.join(outside, f))) not in treasure]
r = pc.run('--uninstall')
check('  and removing it leaves everything behind them', all(t in look() for t in treasure) and not FAILED_BADLY(r), (r, set(treasure) - set(look())))
for f in extra:
    if os.path.exists(os.path.join(outside, f)):
        os.remove(os.path.join(outside, f))
if os.path.lexists(pc.data):
    gone(pc.data)
_winapi.CreateJunction(outside, pc.data)
r = pc.run('--uninstall')
check('its data folder itself leads elsewhere', all(t in look() for t in treasure), (r, set(treasure) - set(look())))
os.rmdir(pc.data)
gone(outside)
os.makedirs(outside + '/deep')

# ---- things on the desktop that nobody wants to meet
pc.clean()
for n in ['ends with a dot.', 'ends with a space ', 'nul.txt', 'com1', 'x' * 250 + '.txt', '\u202egnp.exe', 'a\u0301', '\ud83d']:
    try:
        write(long(pc.at('Desktop')) + '\\' + n, n)
    except (OSError, UnicodeEncodeError):
        pass
os.makedirs(long(pc.at('Desktop')) + '\\deep' + '\\d' * 400)
_winapi.CreateJunction(pc.at('Desktop'), pc.at('Desktop', 'round and round'))
locked = open(pc.at('Desktop', 'open.docx'), 'wb')
write(pc.at('Desktop', 'far.lnk'), far_shortcut())
count = lambda d: sum(len(fs) for _, _, fs in walk(long(pc.at(d))))
before = count('Desktop')
r = [pc.run('--install')]
t1 = pc.took
note(f'setting up with all that took {t1:.1f} s')
check('odd names, endless folders, a shortcut into the network', not any(map(FAILED_BADLY, r)) and t1 < 30 and count('Desktop') + count('Workspace') == before, (r, t1, before, count('Desktop'), count('Workspace'), pc.log()))
locked.close()
pc.run('--undo')
check('and all of it comes back', count('Desktop') == before, (before, count('Desktop'), pc.log()))
pc.run('--uninstall')

# ---- broken pictures as wallpapers
pc.clean()
pc.run('--install', '--no-tidy')
from PIL import Image
import io
img = Image.effect_noise((300, 200), 80).convert('RGB')
buf = io.BytesIO()
img.save(buf, 'PNG')
png = buf.getvalue()
buf = io.BytesIO()
img.save(buf, 'JPEG')
folder = os.path.join(pc.data, 'pictures')
os.makedirs(folder, exist_ok=True)
huge = bytearray(png)
huge[16:24] = b'\x7f\xff\xff\xff' * 2  # says it is two thousand million pixels wide
shapes = {'half a file': png[:len(png) // 2], 'nothing': b'', 'a JPEG with the wrong name': buf.getvalue(), 'an impossible size': bytes(huge), 'zeros': b'\0' * 50_000}
for i in range(20):
    b = bytearray(png)
    for _ in range(R.randint(1, 60)):
        b[R.randrange(8, len(b))] = R.randrange(256)
    shapes[f'random damage {i}'] = bytes(b)
crashed = []
for what, data in shapes.items():
    write(os.path.join(folder, 'pbroken.png'), data)
    write(os.path.join(folder, 'pbroken.txt'), 'BROKEN\n1 2 3 4 5 6 7 8 9 10 11 12 13 14 15\n')
    r = pc.run('--draw', 'pbroken', pc.at('out.png'), '640', '400', quiet=False, limit=40)
    if FAILED_BADLY(r):
        crashed.append((what, r))
check(f'{len(shapes)} broken pictures', not crashed, crashed)

# ---- senseless commands
crashed = []
for _ in range(40):
    a = [R.choice(['--draw', '--shot', '--auto', '--check', '--tidy', '--undo']), *(R.choice(['', '-1', '1e308', 'nan', 'inf', '../..', 'horizon', 'aurora', 'bar', 'x' * 3000, '%s%n', '🙂', '--quiet']) for _ in range(R.randint(0, 6)))]
    if a[0] in ('--tidy', '--undo'):
        a.append('--quiet')
    if a[0] in ('--draw', '--shot') and len(a) > 2:
        a[2] = pc.at('out.png')  # never a file outside
    if a[0] == '--draw' and len(a) > 6:
        a[6] = '2'  # frames
    r = pc.run(*a, quiet=False, limit=60)
    if FAILED_BADLY(r):
        crashed.append((a, r))
check('40 senseless commands', not crashed, crashed)
crashed, tried = [], 0
for i in range(5):  # width, height, seconds, frames, step: each with everything that can be read as a number and is none
    for v in ('nan', '-nan', 'inf', '-inf', '-1', '1e308'):
        if i == 3 and v == '1e308':
            continue  # as many pictures as are allowed: only slow
        for scene in ('horizon', 'aurora'):
            if (i, v, scene) == (0, '1e308', 'aurora'):
                continue  # as wide as is allowed, 8192: right, but half a minute of work
            size = ['64', '40', '1', '2' if i == 4 else '1', '.1']
            size[i] = v
            tried += 1
            r = pc.run('--draw', scene, pc.at('out.png'), *size, quiet=False, limit=60)
            if FAILED_BADLY(r):
                crashed.append((scene, size, r))
for v in ('nan', '-nan', 'inf', '-inf', '-1', '1e308'):  # and the scale of a picture of its own window
    for page in ('home', 'bar'):
        tried += 1
        r = pc.run('--shot', page, pc.at('out.png'), v, quiet=False, limit=60)
        if FAILED_BADLY(r):
            crashed.append((page, v, r))
check('no size, time or number of pictures brings it down', tried == 69 and not crashed, crashed)

# ---- messages from strangers. No clicks and no keys: those would open things on the real screen
bar, h = pc.bar()
win, w = pc.window()
KINDS = [0x200] * 6 + [0x20A, 0x2A3, 0x113, 0x7E, 0x0F, 0x18, 0x215, 0x2B1, 0x31A, 0x05, 0x03, 0x06, 0x07, 0x08, 0x1F]
for i in range(20000):
    m = R.choice(KINDS) if i % 3 else R.choice([R.randrange(0x8000, 0x8020), R.randrange(0xC000, 0x10000)])
    if m == 0x7E and i % 40:
        continue  # another screen size: slow, so not too often
    u.PostMessageW(R.choice((h, w)), m, R.randrange(20) if m == 0x113 else R.getrandbits(R.choice((1, 8, 32))), 0 if m == 0x113 else R.getrandbits(R.choice((1, 16, 31))))
    if i % 500 == 0:
        time.sleep(.02)
check('20000 messages from strangers', until(lambda: answers(h) and answers(w), 30) and bar.poll() is None and win.poll() is None, (bar.poll(), win.poll(), pc.log()))
for p in (win, bar):
    p.kill()
    p.wait()
time.sleep(.3)
check('the log knows of no crash', 'stopped by an error' not in read(os.path.join(pc.data, 'deskslab.log')), [l for l in pc.log(500) if 'stopped by' in l][:3])
pc.run('--uninstall')
pc.close()
gone(outside)
finish()
