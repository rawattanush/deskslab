# From every version people may still have to the new one, on a made-up PC. Also back again, and with damaged settings.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *

new, version = os.path.abspath(sys.argv[1]), os.environ.get('GOLDEN_VERSION', 'new')
FILES = ['a.pdf', 'b.jpg']
for old in PUBLISHED:
    exe = published(old)
    v = tuple(map(int, old.split('.')))
    icons = v >= (1, 2)  # versions before did not know about icons
    pc = PC(exe, FILES)

    def fresh():
        pc.clean()
        for f in FILES:
            write(pc.at('Desktop', f), f)
        os.makedirs(pc.at('Desktop', 'Trip'))
        write(pc.at('Desktop', 'Trip', 'c.jpg'), 'c')
        return pc.places()

    before = fresh()
    check(f'{old} sets itself up', pc.run('--install') == 0 and pc.places() != before, pc.log())
    write(pc.at('Desktop', 'mine.txt'))
    if pc.setting('pinned') is not None:
        pc.put('pinned', '1')
    after = pc.places()
    check(f'{old} -> {version}', pc.run('--install', exe=new) == 0, pc.log())
    check('  desktop and Workspace as they were', pc.places() == after, pc.places())
    check('  icons as they were, settings kept', pc.setting('icons') == ('hidden' if icons else 'untouched') and pc.setting('pinned') in ('1', None), read(pc.ini))
    with open(new, 'rb') as a, open(pc.installed, 'rb') as b:
        check('  the new program is in place', a.read() == b.read())
    os.remove(pc.at('Desktop', 'mine.txt'))
    check(f'  undo of what {old} moved', pc.run('--undo', exe=new) == 0 and pc.places() == before, pc.places())
    check('  removing', pc.run('--uninstall', exe=new) == 0 and not os.path.exists(pc.data), pc.log())
    before = fresh()
    pc.run('--install', exe=new)
    check(f'  back to {old}', pc.run('--install') == 0, pc.log())
    check('  and forward again', pc.run('--install', exe=new) == 0, pc.log())
    pc.run('--uninstall', '--files-back', exe=new)
    check('  everything is back', pc.places() == before, pc.places())
    pc.close()

pc = PC(new, FILES)
check('a new one hides the icons', pc.run('--install') == 0 and pc.setting('icons') == 'hidden')
check('installing it again changes nothing', pc.run('--install') == 0 and pc.setting('icons') == 'hidden')
pc.run('--uninstall')
check('--keep-icons', pc.run('--install', '--keep-icons') == 0 and pc.setting('icons') == 'untouched')
for text in ['icons=hidden\r\nicons=\r\n', 'icons=HIDDEN\r\n', 'icons=hidden \r\n' * 3, '\0' * 4000, 'icons=' + 'x' * 100000]:
    write(pc.ini, text)
    r = pc.run('--install')
    check(f'damaged settings: {text[:14]!r}', r == 0 and pc.setting('icons') in ('untouched', 'hidden'), (r, pc.setting('icons')))
pc.run('--uninstall')
pc.close()
finish()
