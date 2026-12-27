# Pressing Update, all the way, with a made-up GitHub on this PC: a good one, a lying one, a slow one, and none at all.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *
import hashlib, http.server, socketserver, stat
import psutil
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.asymmetric import ec, utils

now, later = map(os.path.abspath, sys.argv[1:3])  # the test copy, and the same with a much later version number
NEW = '99.0.0'
THIS = os.environ['GOLDEN_VERSION']
OURS = '/rawattanush/deskslab/releases/'
with open(later, 'rb') as f:
    program = f.read()
key, stranger = ec.generate_private_key(ec.SECP256R1()), ec.generate_private_key(ec.SECP256R1())


def seal(data, version=NEW, by=None):
    text = f'deskslab-update 1\nversion={version}\nsize={len(data)}\nsha256={hashlib.sha256(data).hexdigest()}\n'
    r, s = utils.decode_dss_signature((by or key).sign(text.encode(), ec.ECDSA(hashes.SHA256())))
    return f'{text}signature={(r.to_bytes(32, "big") + s.to_bytes(32, "big")).hex()}\n'.encode()


class Site(http.server.BaseHTTPRequestHandler):
    latest, exe, sig, pause, stop, trick, asked = NEW, program, seal(program), 0, None, '', []

    def log_message(self, *_):
        pass

    def do_HEAD(self):
        Site.asked.append(self.path)
        self.send_response(302)
        self.send_header('Location', f'https://github.com{OURS}tag/v{Site.latest}')
        self.end_headers()

    def do_GET(self):
        Site.asked.append(self.path)
        body = {f'{OURS}download/v{Site.latest}/Deskslab.exe': Site.exe, f'{OURS}download/v{Site.latest}/Deskslab.exe.sig': Site.sig}.get(self.path)
        if body is None:
            return self.send_error(404)
        if isinstance(body, str):  # sent on to another place
            self.send_response(302)
            self.send_header('Location', body)
            return self.end_headers()
        if Site.trick and self.path.endswith('.exe'):
            return self.play(body)
        self.send_response(200)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        try:
            for i in range(0, len(body), 1 << 18):
                if Site.stop is not None and i > Site.stop:
                    return self.connection.close()
                self.wfile.write(body[i:i + (1 << 18)])
                time.sleep(Site.pause)
        except OSError:
            pass

    def play(self, body):
        """Servers that mean harm, or are broken."""
        try:
            if Site.trick == 'endless':  # does not say how long it is, and never ends
                self.wfile.write(b'HTTP/1.0 200 OK\r\n\r\n' + body)
                for _ in range(4000):
                    self.wfile.write(b'x' * (1 << 18))
            elif Site.trick == 'two lengths':
                self.wfile.write(b'HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Length: %d\r\n\r\n' % len(body) + body)
            elif Site.trick == 'noise':
                self.wfile.write(os.urandom(1 << 20))
            elif Site.trick == 'a million lines':
                self.wfile.write(b'HTTP/1.1 200 OK\r\n' + b''.join(b'X-%d: y\r\n' % i for i in range(1000000)) + b'\r\n')
            elif Site.trick == 'one letter':  # now and then, for the first line already
                for c in b'HTTP/1.1 200 OK\r\nX-Slow: ' + b'z' * 100000:
                    self.wfile.write(bytes([c]))
                    time.sleep(.3)
            elif Site.trick == 'part of it':
                self.send_response(206)
                self.send_header('Content-Length', str(len(body) // 2))
                self.end_headers()
                self.wfile.write(body[:len(body) // 2])
            elif Site.trick == 'packed':
                import gzip
                small = gzip.compress(body, 1)
                self.wfile.write(b'HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: %d\r\n\r\n' % len(small) + small)
            elif Site.trick == 'round and round':
                self.send_response(302)
                self.send_header('Location', 'https://github.com' + self.path)
                self.end_headers()
        except OSError:
            pass


class Server(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True


site = Server(('127.0.0.1', 0), Site)
threading.Thread(target=site.serve_forever, daemon=True).start()
n = key.public_key().public_numbers()
pc = PC(now, ['a.pdf', 'b.jpg'])
pc.env.update(GOLDEN_SITE=str(site.server_port), GOLDEN_KEY=(n.x.to_bytes(32, 'big') + n.y.to_bytes(32, 'big')).hex())


def github(**k):
    for a, b in {**dict(latest=NEW, exe=program, sig=seal(program), pause=0, stop=None, trick=''), **k}.items():
        setattr(Site, a, b)
    Site.asked = []


def content(path):
    try:
        with open(path, 'rb') as f:
            return f.read()
    except OSError:
        return None


ours = content(now)
updates = os.path.join(pc.data, 'update')
said = lambda: next((l.split('did not update: ')[1] for l in reversed(pc.log(20)) if 'did not update' in l), '')


def close(p):
    w = u.FindWindowW(WINDOW, None)
    if w:
        u.PostMessageW(w, 0x10, 0, 0)
    try:
        p.wait(10)
    except subprocess.TimeoutExpired:
        check('the window closes', False)


def prepare(updates_on=True):
    pc.clean()
    write(pc.at('Desktop', 'a.pdf'), 'a')
    write(pc.at('Desktop', 'b.jpg'), 'b')
    pc.run('--install')
    write(pc.ini, read(pc.ini).rstrip('\r\n') + f'\r\nupdates={int(updates_on)}\r\n')
    pc.put('scene', 'stillwater')
    pc.put('pinned', '1')
    write(pc.at('Desktop', 'mine.txt'), 'mine')


def whole_way(what, press, first=lambda: None):
    """From a press to the new version, and everything else as it was."""
    before, settings = pc.files(), read(pc.ini)
    p = press()
    ok = until(lambda: content(pc.installed) == program, 60)
    if not ok:
        note(stage(p))
        ok = until(lambda: content(pc.installed) == program, 90)
    check(f'{what}: the new version is in place', ok, (pc.log(), Site.asked))
    check('  the old window is gone, that of the new version says that it is done', until(lambda: p.poll() is not None and 'setup finished' in ''.join(pc.log(20)).split('getting version')[-1], 90), pc.log())
    first()
    after = pc.files()
    check('  files, desktop and Workspace as they were', after == before, (len(after), len(before), [x for x in before if x not in after][:5]))
    lines = lambda s: sorted(s.split('\r\n'))  # this test has added one at the end; the program writes them in its own order
    check('  settings as they were', lines(read(pc.ini)) == lines(settings), (settings, read(pc.ini)))
    check('  it said which version', any(NEW in l for l in pc.log(20)), pc.log(20))
    w = u.FindWindowW(WINDOW, None)
    check('  its window answers', answers(w))
    u.PostMessageW(w, 0x10, 0, 0)
    check('  and closes', until(lambda: not u.FindWindowW(WINDOW, None)))
    # the download goes with the next look for a version
    pc.run('--check', 'start', quiet=False)
    q = pc.start('--guide')
    check('  the download is cleared away', until(lambda: not os.path.exists(updates) or pc.run('--install') == 0 and not os.path.exists(updates), 20), os.listdir(updates) if os.path.exists(updates) else '')
    close(q)


def stage(p):
    """Where it is when it takes too long."""
    f = os.path.join(updates, NEW, 'Deskslab.exe')
    try:
        q = psutil.Process(p.pid)
        busy = (q.cpu_times()[:2], q.io_counters()[2:4], q.num_threads())
    except psutil.Error:
        busy = 'it has ended'
    return f'asked {len(Site.asked)}, file {os.path.getsize(f) if os.path.exists(f) else "none"} of {len(Site.exe or b"")}, {busy}, the PC is {psutil.cpu_percent(1):.0f} % busy, others: {sorted((x.info["name"], round(x.info["cpu_percent"])) for x in psutil.process_iter(["name", "cpu_percent"]) if (x.info["cpu_percent"] or 0) > 60 and x.pid)[:8]}'


def refused(what, words, seconds=20, **k):
    """Nothing may have changed, people are told, and it can be closed."""
    github(**k)
    p = pc.start('--update')
    pc_log = lambda: said()
    ok = until(lambda: pc_log() != '', seconds)
    if not ok:
        note(stage(p))
        ok = until(lambda: pc_log() != '', 70)  # how long it takes on a busy PC is not what this is about
    check(f'{what}: refused', ok and any(w in said() for w in words), said() or pc.log())
    check('  the version that was there stays, nothing is left', content(pc.installed) == ours and not os.path.exists(updates), pc.log())
    check('  the window answers', answers(u.FindWindowW(WINDOW, None)))
    close(p)
    os.remove(os.path.join(pc.data, 'deskslab.log'))


part = sys.argv[3]
if part == 'way':
    prepare()
    github()
    whole_way(f'from this version straight to {NEW}', lambda: pc.start('--update'))
    check('  it asked for nothing else', set(Site.asked) <= {OURS + 'latest', f'{OURS}download/v{NEW}/Deskslab.exe', f'{OURS}download/v{NEW}/Deskslab.exe.sig'}, Site.asked)

    prepare()
    github()
    pc.run('--check', 'now', quiet=False)
    bar, h = pc.bar()

    def press():
        p, w = pc.window()
        click(w, 860, 34, 0)  # "Update now" on the first page
        return p
    whole_way('pressed in the window, with the side bar running', press)
    check('  the old side bar made room', until(lambda: bar.poll() is not None))

    prepare()
    github(latest=THIS)
    p, w = pc.window('--update')
    check('there is nothing newer: nothing happens', until(lambda: OURS + 'latest' in Site.asked) and answers(w) and content(pc.installed) == ours and len(Site.asked) == 1, Site.asked)
    close(p)
    prepare(updates_on=False)
    github()
    p, w = pc.window('--update')
    time.sleep(1)
    check('switched off, it does not go online even then', not Site.asked and content(pc.installed) == ours, Site.asked)
    close(p)
    pc.run('--uninstall')
    check('removing takes the downloads along', not os.path.exists(pc.data))

if part == 'lies':
    prepare()
    changed = program[:-1] + bytes([program[-1] ^ 1])
    small = b'not a program'
    with open(os.path.join(os.environ['SystemRoot'], 'System32', 'whoami.exe'), 'rb') as f:
        other = f.read()
    refused('signed by a stranger', ['not a genuine'], sig=seal(program, by=stranger))
    refused('one letter of the program is different', ['not a genuine'], exe=changed)
    refused('an old version passed off as new', ['not a genuine'], sig=seal(program, '1.2.0'))
    refused('a longer file', ['not a genuine'], exe=program + b'x' * 5000000)
    refused('no signature', ["can't be installed"], sig=None)
    refused('no program', ["can't be installed"], exe=None)
    refused('it breaks off', ['stopped before the end', 'failed'], stop=2 << 20)
    refused('sent on to a stranger', ["not GitHub's"], exe='https://evil.example/Deskslab.exe')
    refused('sent on without HTTPS', ["not GitHub's"], sig=f'http://127.0.0.1:{site.server_port}/x')
    refused('signed, but not a program', ['did not start'], exe=small, sig=seal(small))
    refused('signed, but it ends at once', ['ended at once'], exe=other, sig=seal(other))
    for host in ('objects.githubusercontent.com.evil.example', 'evil.example/.githubusercontent.com', 'a@evil.example', '.githubusercontent.com', 'x.y.githubusercontent.com:444', 'githubusercontent.com', '127.0.0.1'):
        refused(f'sent on to {host}', ["not GitHub's"], exe=f'https://{host}/x')
    for trick, words in {'endless': ['not a genuine'], 'two lengths': ['not a genuine', 'before the end', 'failed'], 'noise': ['failed'], 'a million lines': ['failed'], 'part of it': ['answer 206'],
                         'packed': ['not a genuine', 'before the end'], 'round and round': ["not GitHub's"]}.items():
        refused(f'the server plays a trick: {trick}', words, trick=trick)
    good = seal(program)
    line = good.split(b'\n')
    for what, sig in {'nothing in it': b'', 'a million letters': good + b'x' * 1000000, 'Windows line ends': good.replace(b'\n', b'\r\n'), 'an empty line more': good + b'\n', 'two versions': line[0] + b'\nversion=1.0.0\n' + b'\n'.join(line[1:]),
                      'a signature of zeros': b'\n'.join(line[:4]) + b'\nsignature=' + b'0' * 128 + b'\n', 'capital letters': good.upper(), 'a size of nothing': seal(b''), 'not text': os.urandom(400)}.items():
        refused(f'a seal with {what}', ['not a genuine'], sig=sig)
    real, pc.env['GOLDEN_SITE'] = pc.env['GOLDEN_SITE'], '1'
    refused('GitHub is not there', ['Is this PC online'])
    pc.env['GOLDEN_SITE'] = real

if part == 'stops':
    prepare()
    github(pause=.05)
    p, w = pc.window('--update')
    check('while it downloads, the window answers', until(lambda: len(Site.asked) == 3) and answers(w))
    q = pc.start('--update')
    check('a second press does not start a second one', q.wait(10) == 0 and len(Site.asked) == 3, Site.asked)
    t = time.time()
    u.PostMessageW(w, 0x10, 0, 0)
    check('closing the window stops it at once', until(lambda: p.poll() is not None, 5), time.time() - t)
    check('  nothing has changed', content(pc.installed) == ours, pc.log())
    d = dice()
    for i in range(6):
        github(pause=.02)
        p = pc.start('--update')
        time.sleep(d.uniform(.1, 3))
        for x in [p]:
            x.kill()
            x.wait()
        until(lambda: not u.FindWindowW(WINDOW, None), 3)
        check(f'ended by force, {i + 1}: the old version is whole', content(pc.installed) == ours, pc.log())
    github()
    whole_way('and then once more, to the end', lambda: pc.start('--update'))
    # a server that sends one letter now and then: nobody has to wait for that
    github(trick='one letter')
    p, w = pc.window('--update')
    until(lambda: len(Site.asked) >= 3)
    time.sleep(3)
    check('one letter now and then: the window answers', answers(w))
    t = time.time()
    u.PostMessageW(w, 0x10, 0, 0)
    check('  and closes at once', until(lambda: p.poll() is not None, 5), time.time() - t)

if part == 'breaks':
    prepare()
    for where, what in (('begin', 'before the download'), ('end', 'at its end')):
        pc.env['GOLDEN_FULL'] = where
        refused(f'the disk is full {what}', ['could not be saved'])
    del pc.env['GOLDEN_FULL']
    write(updates, 'somebody has put a file there')
    github()
    p = pc.start('--update')
    check('a file in place of the download folder: refused', until(lambda: 'could not be saved' in said(), 20), pc.log())
    check('  it is left alone, and so is the version that was there', content(updates) and content(pc.installed) == ours)
    close(p)
    os.remove(updates)

    # somebody holds the program: the new version can't replace it
    prepare()
    github()
    k.CreateFileW.argtypes, k.CreateFileW.restype = [W.LPCWSTR, W.DWORD, W.DWORD, C.c_void_p, W.DWORD, W.DWORD, W.HANDLE], W.HANDLE
    k.CloseHandle.argtypes = [W.HANDLE]
    h = k.CreateFileW(pc.installed, 0x80000000, 1, None, 3, 0, None)  # may be read, not moved
    p = pc.start('--update')
    check('the program is held by somebody: the new version says so', until(lambda: 'Could not copy the program' in ''.join(pc.log(20)), 40), pc.log())
    folder = os.path.dirname(pc.installed)
    check('  the old one is whole, with no half one beside it', content(pc.installed) == ours and not [f for f in os.listdir(folder) if f.endswith(('.new', '.tmp'))], os.listdir(folder))
    w = u.FindWindowW(WINDOW, None)
    check('  the window answers and closes', answers(w) and u.PostMessageW(w, 0x10, 0, 0) and until(lambda: not u.FindWindowW(WINDOW, None)))
    k.CloseHandle(h)
    whole_way('let go, and pressed once more', lambda: pc.start('--update'))

    prepare()
    os.chmod(pc.installed, stat.S_IREAD)
    github()
    whole_way('the program is write-protected', lambda: pc.start('--update'))

    prepare()
    for i in range(1200):
        write(pc.at('Desktop', f'File {i}.txt'), str(i))
    github()
    both = []

    def press():
        t = pc.start('--tidy', '--quiet')
        p = pc.start('--update')
        until(lambda: len(Site.asked) == 3, 20)
        both.extend((t.poll() is None, t))
        return p
    whole_way('while 1200 files are being tidied', press, lambda: check('  tidying came to its end', both[1].wait(60) == 0, pc.log()))
    note('the files were ' + ('still' if both[0] else 'no longer') + ' being moved when the download began')

if part == 'power':
    d, seen = dice(), []
    for i in range(6):
        prepare()
        github()
        before = pc.files()
        p = pc.start('--update')
        me = psutil.Process(p.pid)
        until(lambda: p.poll() is not None or me.children(), 20)
        family = [me, *me.children()] if p.poll() is None else [me]
        time.sleep(d.uniform(0, 2.5))
        quiet = 0
        while quiet < 4:  # one of them may just be starting another: only when nobody was found four times in a row
            quiet += 1
            time.sleep(.1)
            for x in [y for y in family if y.is_running()] + [y for y in psutil.process_iter(['exe']) if (y.info['exe'] or '').startswith(pc.root)]:
                try:
                    x.kill()
                    quiet = 0
                    x.wait(5)
                except psutil.Error:
                    pass
        until(lambda: not u.FindWindowW(WINDOW, None), 5)
        there = content(pc.installed)
        seen.append('new' if there == program else 'old')
        check(f'everything ends while the new version sets itself up, {i + 1}: one of the two is there, and whole', there in (ours, program), pc.log())
        check('  it starts, and no file is lost', pc.run('--check', 'start', quiet=False, exe=pc.installed) == 0 and pc.files() == before, pc.log())
    note('there was: ' + ', '.join(seen))
    github()
    if content(pc.installed) != program:
        whole_way('and then once more, to the end', lambda: pc.start('--update'))

if part == 'place':
    # ---- the new program takes the place of the old one
    prepare()
    gaps, longest, running = [], 0.0, True
    k.GetFileAttributesW.argtypes = [C.c_wchar_p]

    def look():
        global longest
        while running:
            if k.GetFileAttributesW(pc.installed) == -1:
                t = time.perf_counter()
                while running and k.GetFileAttributesW(pc.installed) == -1:
                    pass
                gaps.append(time.perf_counter() - t)
    eyes = threading.Thread(target=look)
    eyes.start()
    results = [pc.run('--install', '--no-tidy', exe=(later, now)[i % 2]) for i in range(16)]
    running = False
    eyes.join()
    check('sixteen updates to and fro', results == [0] * 16, results)
    check('at no moment is there no program at all', not gaps, f'{len(gaps)} gaps, up to {max(gaps, default=0) * 1000:.2f} ms: losing power there leaves nobody a Deskslab')

    # ---- somebody holds the old program: a virus scanner, a backup
    hold = subprocess.Popen([sys.executable, '-c', 'import ctypes,sys\nk=ctypes.WinDLL("kernel32"); k.CreateFileW.restype=ctypes.c_void_p\nh=k.CreateFileW(ctypes.c_wchar_p(sys.argv[1]),0x80000000,1,None,3,0,None); print(h not in (None,2**64-1),flush=True); sys.stdin.read()', pc.installed],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, creationflags=QUIET)
    check('somebody holds the program', hold.stdout.readline().strip() == 'True')
    r = pc.run('--install', '--no-tidy', exe=later)
    check('  the update says so', r == 1 and any('Could not copy' in l for l in pc.log()), (r, pc.log()))
    hold.kill()
    hold.wait()
    check('  and the old one is still there', content(pc.installed) == ours)
    check('  later it works', pc.run('--install', '--no-tidy', exe=later) == 0 and content(pc.installed) == program, pc.log())
    pc.run('--install', '--no-tidy', exe=now)

    # ---- no right to write
    place, me = os.path.dirname(pc.installed), os.environ['USERNAME']
    rights = lambda *a: subprocess.run(['icacls', place, *a], capture_output=True, creationflags=QUIET).returncode == 0
    check('nobody may write there', rights('/deny', f'{me}:(WD,AD,DC)'))
    r = pc.run('--install', '--no-tidy', exe=later)
    check('  the update says so', r == 1 and any('Could not copy' in l for l in pc.log()), (r, pc.log()))
    rights('/remove:d', me)
    check('  and the old one is still there', content(pc.installed) == ours)

    # ---- the folder for downloads is not what it should be
    treasure = pc.at('Documents', 'treasure')

    def bury():
        os.makedirs(os.path.join(treasure, NEW), exist_ok=True)
        write(os.path.join(treasure, NEW, 'Deskslab.exe'), 'mine')
        write(os.path.join(treasure, 'mine.txt'), 'mine')
    whole = lambda: (read(os.path.join(treasure, NEW, 'Deskslab.exe')), read(os.path.join(treasure, 'mine.txt'))) == ('mine', 'mine') and len(os.listdir(treasure)) == 2
    link = lambda a, b: subprocess.run(['cmd', '/c', 'mklink', '/J', a, b], capture_output=True, creationflags=QUIET)

    def blocked(what):
        github()
        p = pc.start('--update')
        check(f'{what}: refused', until(lambda: said() != '', 20) and 'could not be saved' in said(), said() or pc.log())
        check('  the version that was there stays, what lies elsewhere is untouched', content(pc.installed) == ours and whole(), os.listdir(treasure))
        close(p)
        os.remove(os.path.join(pc.data, 'deskslab.log'))
    bury()
    link(updates, treasure)
    blocked('the folder for downloads leads elsewhere')
    check('  and the link is still there', os.path.lexists(updates))
    bury()
    os.path.lexists(updates) or link(updates, treasure)
    q = pc.start('--guide')  # clears old downloads away
    time.sleep(2)
    close(q)
    check('  clearing old downloads away does not go there either', whole(), os.listdir(treasure))
    os.rmdir(updates)
    os.mkdir(updates)
    bury()
    link(os.path.join(updates, NEW), os.path.join(treasure, NEW))
    blocked('the folder of the version leads elsewhere')
    if os.path.lexists(os.path.join(updates, NEW)):
        os.rmdir(os.path.join(updates, NEW))
    os.rmdir(updates)
    write(updates, 'x')
    blocked('a file is in its place')
    os.remove(updates)
    os.makedirs(os.path.join(updates, NEW, 'Deskslab.exe', 'full'))
    blocked('a folder is where the program should go')
    shutil.rmtree(updates)

    # ---- while files are being moved, and by somebody who is frozen
    github()
    hold = Holder(pc.lock('Files'))
    freeze(hold.p)
    p = pc.start('--update')
    done = until(lambda: content(pc.installed) == program or 'finished' in ''.join(pc.log(3)), 60)
    check('somebody moves files and is frozen: the update goes on or says why', done, pc.log())
    w = u.FindWindowW(WINDOW, None)
    check('  its window answers', answers(w))
    hold.die()
    u.PostMessageW(w, 0x10, 0, 0)
    until(lambda: not u.FindWindowW(WINDOW, None), 40)
    check('  a whole program is there', content(pc.installed) in (ours, program))
    check('  no file is lost', os.path.exists(pc.at('Desktop', 'mine.txt')))
if part != 'way':  # there it has been done
    until(lambda: not u.FindWindowW(WINDOW, None), 10)
    check('removing takes everything along', pc.run('--uninstall') == 0 and not os.path.exists(pc.data), (pc.log(), os.path.exists(pc.data) and os.listdir(pc.data)))
pc.close()
finish()
