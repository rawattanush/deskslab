# Another program has the settings open in the very moment a switch is pressed, as a virus scanner or a backup may. (Test copy.)
import glob, os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *

k.CreateFileW.restype = P
k.CreateFileW.argtypes = [C.c_wchar_p, W.DWORD, W.DWORD, P, W.DWORD, W.DWORD, P]
pc = PC(sys.argv[1], wallpaper=False)
check('setup', pc.run('--install', '--no-tidy') == 0, pc.log())
new = lambda: glob.glob(os.path.splitext(pc.ini)[0] + '.new*')
given_up = lambda: sum('not saved' in l for l in pc.log(99))
win, w = pc.window()
lost, tried = [], 0
for i in range(6):
    want, before = '1' if pc.setting('bar') == '0' else '0', given_up()
    h = k.CreateFileW(pc.ini, 0x80000000, 3, None, 3, 0, None)  # others may read and write it, but not replace it
    click(w, *BAR_SWITCH, wait=0)
    tried += until(lambda: new() or given_up() > before, 5)  # the new file is there, or it has given up already
    time.sleep(.1)
    k.CloseHandle(P(h))
    if not until(lambda: pc.setting('bar') == want, 3):
        lost.append((i + 1, pc.log(1)))
    until(lambda: False, .5)
check('the settings were open each time', tried == 6, tried)
check('a setting is saved although another program is reading the file', not lost, f'{len(lost)} of 6 lost: {lost[:2]}')
check('nothing is left lying about', not new(), new())
check('the window is fine', win.poll() is None and answers(w))
win.kill()
win.wait()
check('removing', pc.run('--uninstall') == 0, pc.log())
pc.close()
finish()
