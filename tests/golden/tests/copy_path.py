# The small icon that copies the path of a folder. This runs with a clipboard of its own (golden.py): yours is never touched.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *

u.GetClipboardData.restype = k.GlobalLock.restype = C.c_void_p
k.GlobalLock.argtypes = k.GlobalUnlock.argtypes = [C.c_void_p]
u.OpenClipboard.argtypes = [C.c_void_p]


name = C.create_unicode_buffer(200)
u.GetUserObjectInformationW.argtypes = [C.c_void_p, C.c_int, C.c_void_p, W.DWORD, C.c_void_p]
u.GetProcessWindowStation.restype = C.c_void_p
u.GetUserObjectInformationW(u.GetProcessWindowStation(), 2, name, 400, None)
if not check('this is not the clipboard of the person here', name.value and name.value != 'WinSta0', name.value):
    finish()
C.set_last_error(0)
real = bool(u.OpenClipboard(None)) and bool(u.EmptyClipboard()) and bool(u.CloseClipboard())  # something of the last run may be on it
if not real:
    import psutil
    locked = any(p.info['name'] == 'LogonUI.exe' for p in psutil.process_iter(['name']))
    note(f"NOT CHECKED: Windows allows no clipboard on this screen ({'the PC is locked: unlock it and run this again; ' if locked else ''}error {C.get_last_error()}, {name.value}), so the test copy wrote into a file instead of making Windows' own four calls")


def clipboard():
    if not real:
        return read(paper) or None
    if not until(lambda: u.OpenClipboard(None), 3):
        return 'held'
    d = u.GetClipboardData(13)
    s = C.c_wchar_p(k.GlobalLock(d)).value if d else None
    if d:
        k.GlobalUnlock(d)
    u.CloseClipboard()
    return s


pc = PC(os.path.abspath(sys.argv[1]), ['a.pdf'], wallpaper=False)
rows = pc.env['GOLDEN_ROWS'] = os.path.join(pc.root, 'rows.txt')
pc.env['GOLDEN_POINTER'] = '1,500'  # at the edge: the bar stays open
paper = os.path.join(pc.root, 'clipboard.txt')
if not real:
    pc.env['GOLDEN_CLIPBOARD'] = paper
check('there is nothing on it', clipboard() is None, clipboard())
pc.run('--install', '--no-tidy')
odd = pc.at('Workspace', '01 Projects', "Zoë's 100% & 🙂 плюс")
os.makedirs(odd)
pc.put('pinned', '1')
bar, h = pc.bar()
s = u.GetDpiForWindow(h) / 96


def layout():
    v = {}
    until(lambda: 'Folder(0)' in (s := read(rows)) and (v.update(all=s) or True), 5)  # it may be being replaced just now
    for l in v.pop('all', '').splitlines():
        a = l.split('\t')
        v[a[0]] = a[1:]
    return v


def spot(row, from_right):
    """The middle of something in this row, that far from the right edge of the panel."""
    l = layout()
    if row not in l:
        return None
    right = float(l['panel'][0].strip('[]').split(', ')[2])
    y, high = map(float, l[row][:2])
    return int(right - (14 + from_right) * s), int(y + high / 2)


def there(row, from_right):
    """The shortcut opens the bar, and because the pointer is said to be at the edge, it stays open."""
    if float(layout().get('wide', [0])[0]) < .99:
        u.PostMessageW(h, 0x0312, 1, 0)
    if until(lambda: float(layout().get('wide', [0])[0]) > .99 and spot(row, from_right), 5):
        time.sleep(.1)
        return spot(row, from_right)


def press(row, from_right):
    p = there(row, from_right)
    if not p:
        return False
    for m, w in ((0x201, 1), (0x202, 0)):  # not moved before: Windows would find the real pointer elsewhere, and the bar would close
        u.PostMessageW(h, m, w, p[1] << 16 | p[0])
    return answers(h)


until(lambda: 'Folder(0)' in layout(), 10)
check('the icon beside WORKSPACE', press('Head', 12) and until(lambda: clipboard() == pc.at('Workspace'), 3), (clipboard(), layout().get('wide')))
first = layout()['Folder(0)'][2]
check('the icon of a folder', press('Folder(0)', 60) and until(lambda: clipboard() == first, 3) and os.path.isdir(first), (clipboard(), first))
hold = subprocess.Popen([sys.executable, '-c', 'import ctypes,sys\nif len(sys.argv)<2: ok=bool(ctypes.WinDLL("user32").OpenClipboard(None))\nelse: k=ctypes.WinDLL("kernel32"); k.CreateFileW.restype=ctypes.c_void_p; ok=k.CreateFileW(ctypes.c_wchar_p(sys.argv[1]),0x80000000,0,None,3,0,None) not in (None,2**64-1)\nprint(ok,flush=True); sys.stdin.read()', *([] if real else [paper])], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, creationflags=QUIET)
check('another program holds the clipboard open', hold.stdout.readline().strip() == 'True')
until(lambda: layout()['copied'] == ['None'], 5)  # what was said about the last one is gone
there('Head', 12)
t = time.time()
press('Head', 12)
ok = until(lambda: layout()['copied'] == ['Some(false)'], 20)
took = time.time() - t
check('  the icon gives up soon, and says that it failed', ok and took < 1.5, f'{took:.2f} s, {layout()["copied"]}')
for _ in range(10):
    press('Head', 12)
check('  ten times more: it still answers', until(lambda: answers(h), 5) and bar.poll() is None)
# Clicks wait in a queue, and an answer overtakes them. Two more behind them, which open and close a folder, show when all ten are done:
# otherwise the clipboard is let go too early, and the last of them rightly works.
opened = lambda: any(r.startswith('Item(0') for r in layout())
done = press('Folder(0)', 200) and until(opened, 20) and press('Folder(0)', 200) and until(lambda: not opened(), 20)
check('  all ten are done', done)
hold.kill()
hold.wait()
check('  nothing was put there', clipboard() == first, clipboard())
time.sleep(2)
check('  and when it is free again, it works', press('Head', 12) and until(lambda: clipboard() == pc.at('Workspace'), 3), clipboard())
press('Folder(0)', 200)  # opens the folder in the bar
row = next((r for r in layout() if r.startswith('Item(0') and layout()[r][2:3] == [odd]), None) if until(lambda: any(r.startswith('Item(0') for r in layout()), 5) else None
check('a folder with an odd name', row and press(row, 12) and until(lambda: clipboard() == odd, 3), (row, clipboard(), read(rows).replace('\n', ' | ')[:1500]))
check('and the bar is as it was', bar.poll() is None and answers(h))
check('removing', pc.run('--uninstall') == 0 and not os.path.exists(pc.data), pc.log())
pc.close()
finish()
