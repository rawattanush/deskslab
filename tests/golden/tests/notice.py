# Somebody changes a setting in the very moment the side bar looks for changes. It must not be missed. (Test copy: it says when it looks, and takes its time.)
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *

pc = PC(sys.argv[1], wallpaper=False)
away, looks = pc.at('Data', 'away'), pc.at('Data', 'looks')
pc.env['GOLDEN_LOOKS'] = looks
check('setup hides the icons', pc.run('--install', '--no-tidy') == 0 and pc.setting('icons') == 'hidden', pc.log())
bar, h = pc.bar()
missed = []
for i in range(4):
    pc.put('icons', 'untouched')
    if os.path.exists(away):
        os.remove(away)
    for _ in range(2):  # it has seen that, and is done with it
        until(lambda: os.path.exists(looks), 10)
        until(lambda: not os.path.exists(looks), 10)
    if not until(lambda: os.path.exists(looks), 10):
        check('the test copy says when it looks', False)
    pc.put('icons', 'resting')
    in_time = os.path.exists(looks)
    if not until(lambda: pc.setting('icons') == 'hidden' and os.path.exists(away), 8):
        missed.append((i + 1, in_time, pc.setting('icons')))
check('a setting changed while the side bar looks for changes is not missed', not missed, f'{len(missed)} of 4 missed: {missed}')
check('the bar is fine', bar.poll() is None and answers(h))
bar.kill()
bar.wait()
check('removing', pc.run('--uninstall') == 0 and not os.path.exists(away), pc.log())
pc.close()
finish()
