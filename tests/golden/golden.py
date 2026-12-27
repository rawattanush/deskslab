#!/usr/bin/env python
"""The golden tests of Deskslab. One command, one answer.

    python tests/golden/golden.py                 everything: before every release
    python tests/golden/golden.py quick           the short round while working on something
    python tests/golden/golden.py locks attacks   only these (see GROUPS below)
    python tests/golden/golden.py prove           put mistakes in on purpose: every test has to notice its own (or: prove order leak)
    python tests/golden/golden.py --exe FILE      test this finished program (a published one, for example) instead of a fresh one
    python tests/golden/golden.py clean           delete what was built, to save space

Nothing of it appears on the screen, and nothing touches the real desktop: every group has a made-up PC and a screen of
its own that nobody sees. The source is only read. The answer is also in target/golden/last report.txt.
"""
import ctypes as C, hashlib, importlib.util, json, msvcrt, os, re, shutil, subprocess, sys, threading, time, urllib.request
from ctypes import wintypes as W

sys.stdout.reconfigure(encoding='utf8', errors='replace', line_buffering=True)
sys.dont_write_bytecode = True  # no folder of Python's between the sources
import kit
from kit import BUILD, HERE, LAST, PROJECT, PUBLISHED, QUIET, WORK, k, u, read

EXES, TARGET, OUT = os.path.join(BUILD, 'exe'), os.path.join(BUILD, 'target'), os.path.join(BUILD, 'out')
exe = lambda n: os.path.join(EXES, n + '.exe')
PY = sys.executable

# name: (lane, seconds it may take, command). One lane after the other within itself, all lanes at the same time.
# "real" has the locks of the real program, so only one of its groups may run; the test copy ("made") has its own.
GROUPS = {
    'repo': ('text', 60, [PY, 'tests/repo.py']),
    'weak': ('text', 90, [PY, 'tests/weak.py']),
    'unit': ('text2', 180, ['{unit}', '--test-threads', '8']),
    'exe': ('text2', 120, [PY, 'tests/exe.py', '{final}']),
    'e2e': ('real', 240, ['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', PROJECT + r'\tests\end-to-end.ps1', '-Exe', '{final}']),
    'clicks': ('real', 240, [PY, 'tests/clicks.py', '{final}']),
    'locks': ('real', 500, [PY, 'tests/locks.py', '{final}']),
    'updates': ('real', 240, [PY, 'tests/updates.py', '{final}']),
    'net': ('real', 120, [PY, 'tests/net.py', '{final}']),
    'attacks': ('attacks', 420, [PY, 'tests/attacks.py', '{made}']),
    'icons': ('made', 150, [PY, 'tests/icons.py', '{made}']),
    'clicks-made': ('made', 260, [PY, 'tests/clicks.py', '{made}']),
    'locks-made': ('made', 500, [PY, 'tests/locks.py', '{made}']),
    'kills-1': ('kill1', 260, [PY, 'tests/kills.py', '{made}', 'tidy', '{seconds}']),
    'kills-2': ('kill2', 260, [PY, 'tests/kills.py', '{made}', 'setup', '{seconds}']),
    'walls': ('walls', 400, [PY, 'tests/walls.py', '{final}', '{made}']),
    'fetch-way': ('kill1', 200, [PY, 'tests/fetch.py', '{made}', '{later}', 'way']),
    'fetch-lies': ('fetch', 300, [PY, 'tests/fetch.py', '{made}', '{later}', 'lies']),
    'fetch-stops': ('kill2', 200, [PY, 'tests/fetch.py', '{made}', '{later}', 'stops']),
    'fetch-place': ('kill2', 200, [PY, 'tests/fetch.py', '{made}', '{later}', 'place']),
    'fetch-breaks': ('fetch', 300, [PY, 'tests/fetch.py', '{made}', '{later}', 'breaks']),
    'fetch-power': ('kill1', 300, [PY, 'tests/fetch.py', '{made}', '{later}', 'power']),
    'keys': ('made', 120, [PY, 'tests/keys.py', '{made}']),
    'notice': ('made', 120, [PY, 'tests/notice.py', '{made}']),
    'held': ('made', 90, [PY, 'tests/held.py', '{made}']),
    'keys-copy': ('made', 120, [PY, 'tests/copy_path.py', '{made}']),
    # alone, one after the other, when everything else is done
    'storm': ('storm', 400, [PY, 'tests/storm.py', '{madeunit}', '100']),
    'order': ('after', 60, [PY, 'tests/order.py', os.path.join(OUT, 'locks')]),
    'speed': ('after', 400, [PY, 'tests/speed.py', '{final}', '{madeunit}']),
}
LATER = '99.0.0'  # what the made-up GitHub offers
QUICK = ['repo', 'weak', 'unit', 'exe', 'e2e', 'icons', 'kills-1', 'clicks']
# fault: (which group has to notice it, with which program, what the mistake is, which checks exactly have to go red)
PROOFS = {
    'lose': ('kills-1', 'made', 'a file is deleted while it is put back', ['files are lost|not everything came back']),
    'icons': ('icons', 'made', 'removing Deskslab leaves the icons hidden', ['removal says so']),
    'wait': ('locks', 'made', 'somebody waits for a lock for ever', ['give up in time']),
    'stuck': ('clicks', 'made', 'the side bar does not answer for eight seconds', ['a busy desktop|always answers']),
    'order': ('order', 'made', 'two locks are taken in opposite orders', ['in opposite orders.*Icons > Settings > Icons|in opposite orders.*Settings > Icons > Settings']),
    'escape': ('attacks', 'made', 'an altered record may write outside the desktop', ['record with']),
    'again': ('updates', 'made', 'an update tidies the desktop again', ['desktop and Workspace as they were']),
    'unsigned': ('fetch-lies', 'made', 'every signature counts as right', ['signed by a stranger: refused']),
    'older': ('fetch-lies', 'made', 'an old version may be passed off as new', ['an old version passed off as new: refused']),
    'changed': ('fetch-lies', 'made', 'nobody looks whether the program is the signed one', ['one letter of the program is different: refused']),
    'redirect': ('fetch-lies', 'made', 'GitHub may be left for anywhere', ['sent on to a stranger: refused']),
    'gap': ('fetch-place', 'made', 'the old program goes before the new one is there', ['at no moment is there no program']),
    'greedy': ('keys', 'made', 'a shortcut is never given back', ['the old one is free again']),
    'paste': ('keys-copy', 'made', 'the copy icon waits ten seconds for the clipboard', ['gives up soon']),
    'blind': ('notice', 'made', 'a setting changed while the side bar looks is missed', ['is not missed']),
    'impatient': ('held', 'made', 'a setting is lost when another program is reading the file', ['although another program is reading']),
    'net': ('net', 'made', 'it connects to somebody it should not', ['no connection to anybody']),
    'still': ('walls', 'made', 'the wallpapers do not move', ['nothing moves']),
    'leak': ('storm', 'madeunit', 'memory is never given back', ['memory stays where it belongs']),
    'slow': ('speed', 'made', 'the side bar works too hard', ['costs nearly nothing|% of one core']),
    'weakened': ('exe', 'weakened', 'a protection is off and a strange address is in the program', ['random addresses', r'the only page.*updates\.example\.net']),
    'careless': ('repo', None, 'private things, a leftover, a wait without end and a dead link in the project',
                 ['does not belong.*notes\\.bak', 'no private folders', 'no mail addresses', 'no keys', 'waits for ever', 'without a time limit', 'unwrap', 'its own page', 'pinned', 'every link']),
}

# ---------------------------------------------------------------- starting things where nobody sees them


class Startup(C.Structure):
    _fields_ = [('cb', W.DWORD), ('r', C.c_wchar_p), ('desk', C.c_wchar_p), ('title', C.c_wchar_p)] + [(f'd{i}', W.DWORD) for i in range(7)] + [
        ('flags', W.DWORD), ('show', W.WORD), ('cr', W.WORD), ('p', C.c_void_p), ('i', C.c_void_p), ('o', C.c_void_p), ('e', C.c_void_p)]


class Process(C.Structure):
    _fields_ = [('h', C.c_void_p), ('t', C.c_void_p), ('pid', W.DWORD), ('tid', W.DWORD)]


class Limits(C.Structure):
    _fields_ = [('a', C.c_int64 * 2), ('flags', W.DWORD), ('b', C.c_size_t * 2), ('n', W.DWORD), ('c', C.c_size_t), ('d', W.DWORD * 2), ('io', C.c_uint64 * 6), ('m', C.c_size_t * 4)]


u.GetProcessWindowStation.restype = u.CreateWindowStationW.restype = C.c_void_p
u.CreateWindowStationW.argtypes = [C.c_wchar_p, W.DWORD, W.DWORD, C.c_void_p]
u.GetUserObjectInformationW.argtypes = [C.c_void_p, C.c_int, C.c_void_p, W.DWORD, C.c_void_p]
u.SetProcessWindowStation.argtypes = u.CloseWindowStation.argtypes = [C.c_void_p]
k.CreateJobObjectW.restype = C.c_void_p
k.CreateJobObjectW.argtypes = [C.c_void_p, C.c_wchar_p]
k.SetInformationJobObject.argtypes = [C.c_void_p, C.c_int, C.c_void_p, W.DWORD]
k.QueryInformationJobObject.argtypes = [C.c_void_p, C.c_int, C.c_void_p, W.DWORD, C.c_void_p]
k.AssignProcessToJobObject.argtypes = [C.c_void_p, C.c_void_p]
k.TerminateJobObject.argtypes = [C.c_void_p, W.UINT]
k.ResumeThread.argtypes = [C.c_void_p]
k.GetExitCodeProcess.argtypes = [C.c_void_p, C.c_void_p]
k.SetHandleInformation.argtypes = [C.c_void_p, W.DWORD, W.DWORD]
k.CreateProcessW.argtypes = [C.c_wchar_p, C.c_wchar_p, C.c_void_p, C.c_void_p, W.BOOL, W.DWORD, C.c_void_p, C.c_wchar_p, C.c_void_p, C.c_void_p]
starting = threading.Lock()


def hidden(name, command, limit, env):
    """Run a command on a screen of its own; whatever it leaves behind is ended with it. -> code, seconds, what was left"""
    desk = f'Golden-{name}-{os.getpid()}'
    station = None
    with starting:
        if any('copy_path' in c for c in command):  # a window station has a clipboard of its own: nothing the person has copied is touched
            mine, station = u.GetProcessWindowStation(), u.CreateWindowStationW(None, 0, 0x10000000, None)
            if not station or not u.SetProcessWindowStation(station):
                raise SystemExit(f'{name} got no clipboard of its own: {C.WinError(C.get_last_error())}')
            its_name = C.create_unicode_buffer(200)  # Windows chooses it
            u.GetUserObjectInformationW(station, 2, its_name, 400, None)
        screen = u.CreateDesktopW(desk, None, None, 0, 0x10000000, None)
        if station:
            u.SetProcessWindowStation(mine)
    if not screen:
        raise SystemExit(f'{name} got no screen: {C.WinError(C.get_last_error())}')
    job = k.CreateJobObjectW(None, None)
    lim = Limits(flags=0x2000)  # closing the job ends everybody in it
    k.SetInformationJobObject(job, 9, C.byref(lim), C.sizeof(lim))
    temp = os.path.join(WORK, name)
    shutil.rmtree(temp, ignore_errors=True)
    os.makedirs(temp)
    env = dict(os.environ, TEMP=temp, TMP=temp, GOLDEN_WORK=temp, PYTHONIOENCODING='utf8', PYTHONDONTWRITEBYTECODE='1', **env)
    block = C.create_unicode_buffer(''.join(f'{a}={b}\0' for a, b in env.items()) + '\0')
    t = time.time()
    with open(os.path.join(OUT, name + '.txt'), 'wb') as out, open(os.devnull, 'rb') as nothing:
        s, p = Startup(desk=f'{its_name.value}\\{desk}' if station else desk, flags=0x100), Process()
        s.cb, s.o, s.i = C.sizeof(s), msvcrt.get_osfhandle(out.fileno()), msvcrt.get_osfhandle(nothing.fileno())
        s.e = s.o
        with starting:
            for h in (s.o, s.i):
                k.SetHandleInformation(h, 1, 1)
            ok = k.CreateProcessW(None, subprocess.list2cmdline(command), None, None, True, 0x4 | 0x400 | QUIET, block, HERE, C.byref(s), C.byref(p))
            for h in (s.o, s.i):
                k.SetHandleInformation(h, 1, 0)
        if not ok:
            raise SystemExit(f'{name} could not be started: {C.WinError(C.get_last_error())}')
        k.AssignProcessToJobObject(job, p.h)
        k.ResumeThread(p.t)
        code = W.DWORD()
        if k.WaitForSingleObject(p.h, int(limit * 1000)) != 0:
            k.TerminateJobObject(job, 1)
            code = 'took too long'
        else:
            k.GetExitCodeProcess(p.h, C.byref(code))
            code = code.value
        took = time.time() - t

        def left():
            ids = (C.c_size_t * 200)()
            k.QueryInformationJobObject(job, 3, C.byref(ids), C.sizeof(ids), None)
            n = ids[0] >> 32
            v = []
            for i in ids[1:1 + n]:
                try:
                    v.append(__import__('psutil').Process(i).name())
                except Exception:
                    pass
            return [x for x in v if x.lower() not in ('conhost.exe', 'powershell.exe')]
        end = time.time() + 6
        rest = left()
        while rest and code != 'took too long' and time.time() < end:
            time.sleep(.2)
            rest = left()
        k.TerminateJobObject(job, 1)
    for h in (job, p.h, p.t):
        k.CloseHandle(h)
    u.CloseDesktop(screen)
    if station:
        u.CloseWindowStation(station)
    for _ in range(10):
        if not os.path.exists(temp):
            break
        shutil.rmtree('\\\\?\\' + temp, ignore_errors=True)
        time.sleep(.1)
    return code, took, rest


# ---------------------------------------------------------------- building

def fingerprint(folder, *more):
    h = hashlib.sha256()
    for q, ds, fs in os.walk(folder):
        ds[:] = sorted(d for d in ds if d not in ('.git', 'target', 'docs', '.github', 'dist', 'sandbox', 'tests'))
        for f in sorted(fs):
            with open(os.path.join(q, f), 'rb') as x:
                h.update(f.encode() + x.read())
    for f in more:
        h.update(read(f).encode())
    return h.hexdigest()


def cargo(folder, *a):
    env = dict(os.environ, CARGO_TARGET_DIR=TARGET, CARGO_INCREMENTAL='0', CARGO_PROFILE_DEV_DEBUG='0', CARGO_TERM_COLOR='never', CARGO_BUILD_JOBS=str(min(6, os.cpu_count() or 4)))
    return subprocess.run(['cargo', *a], cwd=folder, env=env, capture_output=True, text=True, encoding='utf8', errors='replace', creationflags=QUIET)


def program(r):
    return next(json.loads(l)['executable'] for l in r.stdout.splitlines() if l.startswith('{') and '"executable":"' in l)


def build(results):
    """Style, warnings, and the five programs the tests need. What has not changed is not built again."""
    import made
    now = fingerprint(PROJECT, made.__file__)
    try:
        stamp = json.loads(read(os.path.join(EXES, 'stamp.json')))
    except ValueError:
        stamp = {}
    if stamp.get('of') == now and all(os.path.exists(exe(n)) for n in ('final', 'unit', 'made', 'madeunit', 'later')):
        print('  the source is the same as last time: using the programs from then')
        results.append(('style', True, 0, stamp['style'], []))
        return
    t, os_, lines, wrong = time.time(), os.makedirs(EXES, exist_ok=True), [], []
    made.make()

    def step(what, folder, *a, to=None):
        t = time.time()
        r = cargo(folder, *a, *(['--message-format=json-render-diagnostics'] if to else []))
        ok = r.returncode == 0
        (lines if ok else wrong).append(f'  {"ok  " if ok else "FAIL"}  {what} ({time.time() - t:.0f} s)' + ('' if ok else '\n' + (r.stderr + r.stdout)[-3000:]))
        if ok and to:
            shutil.copyfile(program(r), exe(to))
        return ok

    lock = ('--locked', '--offline')
    # which parts of it the project asks for: with others it has to be compiled afresh
    parts = hashlib.sha256(read(os.path.join(PROJECT, 'Cargo.toml')).split('[dependencies', 1)[1].split('[profile', 1)[0].encode()).hexdigest()
    ready = read(os.path.join(TARGET, 'parts.txt')) == parts
    if not ready:
        print('  building for the first time: that takes some minutes and about 2 GB')
        step('the parts it is built from (cargo fetch)', PROJECT, 'fetch', '--locked')
    step('the source is tidy (cargo fmt)', PROJECT, 'fmt', '--check')
    # the big library of Windows is never compiled twice at the same time: that would need 6 GB of memory
    release = lambda: step('the program', PROJECT, 'build', '--release', *lock, to='final')
    rest = lambda: (step('no warnings (cargo clippy)', PROJECT, 'clippy', '--all-targets', *lock, '--', '-D', 'warnings'),
                    step('the rule tests', PROJECT, 'test', '--no-run', *lock, to='unit'),
                    step('the test copy', made.COPY, 'build', *lock, to='made'), step('its rule tests', made.COPY, 'test', '--no-run', *lock, to='madeunit'),
                    made.later(LATER), step('the test copy as a later version', made.COPY, 'build', *lock, to='later'))
    if ready:
        a = threading.Thread(target=release)
        a.start()
        rest()
        a.join()
    else:
        release()
        rest()
    if not wrong:
        with open(os.path.join(TARGET, 'parts.txt'), 'w') as f:
            f.write(parts)
    results.append(('style', not wrong, time.time() - t, len(lines), wrong))
    if wrong:
        print('\n'.join(wrong))
        raise SystemExit('Not built, so nothing was tested.')
    with open(os.path.join(EXES, 'stamp.json'), 'w') as f:
        json.dump({'of': now, 'style': len(lines)}, f)


# ---------------------------------------------------------------- the real PC must not notice anything

def real():
    import psutil, winreg
    home = os.environ['USERPROFILE']
    v = {'terminals': set(), 'own': set(), 'left': set(), 'files': set()}
    for p in psutil.process_iter(['name', 'pid', 'exe']):
        n = (p.info['name'] or '').lower()
        if n in ('openconsole.exe', 'windowsterminal.exe'):
            v['terminals'].add(p.info['pid'])
        path = p.info['exe'] or n
        if path.startswith((WORK, BUILD)):
            v['left'].add(path)
        elif n == 'deskslab.exe':
            v['own'].add(path)
    # what lies on the desktops and in the folders of the Workspace; not what is inside projects, where people are at work
    for top, deep in ((home + r'\Desktop', 0), (os.environ['PUBLIC'] + r'\Desktop', 0), (home + r'\Workspace', 1)):
        for q, ds, fs in kit.walk(top):
            v['files'].update(os.path.join(q, x) for x in os.listdir(q))  # a folder moved to another drive leaves a link behind, and that counts as there
            ds[:] = [d for d in ds if q == top and deep and re.match(r'\d\d ', d)]  # the folders Deskslab makes, "01 Projects" and so on

    def key(path):
        try:
            winreg.CloseKey(winreg.OpenKey(winreg.HKEY_CURRENT_USER, path))
            return True
        except OSError:
            return False
    v['keys'] = {x: key(x) for x in (r'Software\Deskslab-Sandbox', r'Software\Deskslab-Golden', r'Software\Microsoft\Windows\CurrentVersion\Uninstall\Deskslab')}
    v['places'] = {x: os.path.exists(x) for x in (os.environ['LOCALAPPDATA'] + r'\Deskslab', os.environ['LOCALAPPDATA'] + r'\Programs\Deskslab')}
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r'Control Panel\Desktop') as h:
        v['picture'] = winreg.QueryValueEx(h, 'WallPaper')[0]
    v['temp'] = {f for f in os.listdir(os.environ['TEMP']) if f.lower().startswith('deskslab') and f != os.path.basename(WORK)}
    return v


class Others(threading.Thread):
    """Somebody else may be testing a Deskslab at the same time. Its locks and its place in the registry are the same as those
    of the real program here, so that can turn something red without a fault. It is said then, and nothing is excused."""

    def __init__(self, own):
        super().__init__(daemon=True)
        self.own, self.seen, self.known = own, {}, set()
        self.start()

    def run(self):
        import psutil
        while True:
            for p in psutil.process_iter(['name']):
                n = (p.info['name'] or '').lower()
                if 'deskslab' not in n and 'end-to-end' not in n or (p.pid, n) in self.known:
                    continue
                try:
                    path = p.exe()
                except psutil.Error:
                    continue
                self.known.add((p.pid, n))
                if path not in self.own and not path.startswith((WORK, BUILD)):
                    now = time.strftime('%H:%M:%S')
                    self.seen[path] = (self.seen.get(path, (now,))[0], now)
            time.sleep(1)

    def say(self):
        return [f'  --    somebody else ran a Deskslab between {a} and {b}, which can turn something red without a fault: {p}' for p, (a, b) in self.seen.items()]


def aftermath(was):
    time.sleep(1)
    now, bad = real(), []
    if new := now['temp'] - was['temp']:  # not a mistake: every test has a Temp folder of its own
        print(f'  --    new in Temp, from something else that runs here: {sorted(new)[:5]}')
    for ok, what in [
        (not now['terminals'] - was['terminals'], 'a terminal window is open that was not there'),
        (was['own'] <= now['own'], f'your own side bar or wallpaper is not running any more: {was["own"] - now["own"]}'),
        (not now['left'], f'a program of the tests is still running: {now["left"]}'),
        (not was['files'] - now['files'], f'gone from your Desktop or Workspace (by the tests, by you or by another program?): {sorted(was["files"] - now["files"])[:5]}'),
        (not [x for x in now['keys'] if now['keys'][x] and not was['keys'][x]], f'left in the registry: {[x for x, there in now["keys"].items() if there]}'), (now['places'] == was['places'], f'folders of the real program: {now["places"]}'),
        (now['picture'] == was['picture'], 'your desktop picture is another one'),
        (not os.path.isdir(WORK) or not os.listdir(WORK), 'made-up PCs are left in Temp'),
    ]:
        if not ok:
            bad.append('  FAIL  ' + what)
    return bad


# ---------------------------------------------------------------- running

def judge(name, code, rest):
    text = read(os.path.join(OUT, name + '.txt')) or open(os.path.join(OUT, name + '.txt'), encoding='utf8', errors='replace').read()
    lines = text.splitlines()
    if name == 'unit':
        r = next((l for l in lines if l.startswith('test result:')), '')
        n = int(r.split(' passed')[0].split()[-1]) if ' passed' in r else 0
        bad = [l for l in lines if l.endswith('FAILED') or 'panicked at' in l]
        if n < 99 or '; 0 ignored' not in r:
            bad.append(f'  FAIL  99 rule tests or more, none left out: {r}')
        return n, bad, []
    n = sum(l.startswith('  ok ') for l in lines)
    bad = [l for l in lines if l.lstrip().startswith('FAIL ')]
    if code != 0 and not bad:
        bad.append(f'  FAIL  it ended with {code}: ' + ' | '.join(lines[-6:]))
    if rest:
        bad.append(f'  FAIL  still running afterwards: {rest}')
    if not n and not bad:
        bad.append('  FAIL  it checked nothing')
    return n, bad, [l for l in lines if l.startswith('  --  ')]


def run(names, env, seconds, results, notes, programs=None):
    fill = {n: exe(n) for n in ('final', 'unit', 'made', 'madeunit', 'later')} | {'seconds': str(seconds)} | (programs or {})
    lanes = {}
    for n in names:
        lanes.setdefault(GROUPS[n][0], []).append(n)

    def lane(mine):
        for n in mine:
            _, limit, command = GROUPS[n]
            code, took, rest = hidden(n, [c.format(**fill) if c.startswith('{') else c for c in command], limit, env)
            count, bad, more = judge(n, code, rest)
            results.append((n, not bad, took, count, bad))
            notes.extend((n, m) for m in more)
            print(f'  {"ok  " if not bad else "FAIL"}  {n:12} {count:3} checks  {took:4.0f} s' + ''.join('\n      ' + b[:600] for b in bad[:40]))
    alone = lanes.pop('after', [])
    jobs = [threading.Thread(target=lane, args=(v,)) for v in lanes.values()]
    for j in jobs:
        j.start()
    for j in jobs:
        j.join()
    lane(alone)


def prove(only):
    """A test that cannot fail is worth nothing: switch a mistake on, and the right test has to go red."""
    good = 0
    weak = exe('weakened')
    with open(exe('final'), 'rb') as f:
        b = bytearray(f.read())
    pe = int.from_bytes(b[0x3c:0x40], 'little')
    b[pe + 24 + 70] &= ~0x40 & 0xFF  # random addresses off
    with open(weak, 'wb') as f:
        f.write(bytes(b) + b' https://updates.example.net/get ')
    copy = os.path.join(BUILD, 'careless')
    remove(copy)
    subprocess.run(['git', 'clone', '-q', PROJECT, copy], creationflags=QUIET, capture_output=True)

    def spoil(file, text, old=None):
        path = os.path.join(copy, *file.split('/'))
        t = read(path)
        assert old is None or old in t, file
        with open(path, 'w', encoding='utf8') as f:
            f.write(text + t if old is None else t.replace(old, text, 1))
    spoil('src/log.rs', '// C:\\Users' + '\\Somename\\notes, ask some.body' + '@example.com\nconst KEY: &str = "ghp_' + 'a1B2' * 9 + '";\nconst PAGE: &str = "https://updates.example.net";\n'
          'fn never() { unsafe { WaitForSingleObject(h, INFINITE); SendMessageW(h, 0, None, None) }; Some(1).unwrap(); }\n')
    spoil('notes.bak', 'old')
    spoil('README.md', '[a page](docs/not-there.md)\n')
    spoil('.github/workflows/ci.yml', 'uses: actions/checkout@v7 #', 'uses: actions/checkout@')
    done = []

    def one(fault, where, which, what, which_checks):
        nonlocal good
        env = {'GOLDEN_FAULT': fault, 'GOLDEN_OLD': exe('made')} if fault == 'slow' else {'GOLDEN_FAULT': fault}
        name = f'proof-{fault}'
        if fault == 'careless':
            env['GOLDEN_PROJECT'] = copy
        trace = os.path.join(OUT, 'proof-locks')
        fill = {n: exe(which) for n in ('final', 'made', 'madeunit')} | {'later': exe('later')} if which else {}
        command = [c.format(**{'seconds': '45', 'final': '', 'made': '', 'madeunit': '', 'later': '', **fill}) if c.startswith('{') else c for c in GROUPS[where][2]]
        if where == 'order':  # first something that takes locks, then the look at what it wrote down
            shutil.rmtree(trace, ignore_errors=True)
            os.makedirs(trace)
            hidden(name + '-first', [PY, 'tests/updates.py', exe('made')], 90, {'GOLDEN_TRACE': trace, 'GOLDEN_FAULT': fault})
            command = [PY, 'tests/order.py', trace]
        elif where == 'speed':
            command = command[:3]
        code, took, _ = hidden(name, command, GROUPS[where][1], env)
        lines = [l.strip() for l in read(os.path.join(OUT, name + '.txt')).splitlines() if 'FAIL ' in l]
        seen = code != 0 and all(any(re.search(c, l) for l in lines) for c in which_checks)
        good += seen
        done.append(seen)
        print(f'  {"ok  " if seen else "FAIL"}  {where:10} notices: {what}' + (''.join(f'\n          by: {next(l for l in lines if re.search(c, l))[6:150]}' for c in which_checks) if seen else f'   IT DID NOT, or for another reason ({code}): {[c for c in which_checks if not any(re.search(c, l) for l in lines)]}, but {[l[6:500] for l in lines]}'))

    # those that measure time or have the windows of the real program run alone
    todo = [(f, *p) for f, p in PROOFS.items() if not only or f in only]
    for batch in ([x for x in todo if x[1] in ('kills-1', 'icons', 'fetch-lies', 'fetch-place', 'notice', 'held', 'keys', 'keys-copy', 'exe', 'repo', 'attacks', 'walls', 'order')], [x for x in todo if x[1] in ('locks', 'clicks', 'updates', 'net')], [x for x in todo if x[1] == 'storm'], [x for x in todo if x[1] == 'speed']):
        jobs = [threading.Thread(target=one, args=x) for x in batch]
        for j in jobs:
            j.start()
        for j in jobs:
            j.join()
    remove(copy)
    tidy_registry()  # tests that stop at their first red leave their key behind
    os.remove(weak)
    print(f'{good} of {len(todo)} mistakes were noticed, each by the check that is there for it.')
    return good == len(todo) > 0


def tidy_registry():
    for x in ('Deskslab-Sandbox', 'Deskslab-Golden'):  # only tests make these; a run that was stopped may leave one
        subprocess.run(['reg', 'delete', 'HKCU\\Software\\' + x, '/f'], creationflags=QUIET, capture_output=True)


def remove(folder):
    """git makes its files read-only, and then Python alone can't delete them."""
    assert folder.startswith(BUILD + os.sep)
    if os.path.isdir(folder):
        subprocess.run(['cmd', '/c', 'rd', '/s', '/q', folder], creationflags=QUIET, capture_output=True)


PAGE = 'https://github.com/rawattanush/deskslab/releases/download/v{}/Deskslab.exe'


def fetch_published(names):
    """The programs people may still have, from the project's own releases. What is not exactly the one that was published is never kept or started."""
    def right(path, version):
        try:
            with open(path, 'rb') as f:
                return hashlib.sha256(f.read()).hexdigest() == PUBLISHED[version]
        except OSError:
            return False
    for v in PUBLISHED if {'updates', 'order'} & set(names) else [LAST] if {'exe', 'walls', 'speed'} & set(names) else []:
        to = kit.published(v)
        if right(to, v):
            continue
        print(f'  getting the published {v} from GitHub')
        os.makedirs(os.path.dirname(to), exist_ok=True)
        try:
            with urllib.request.urlopen(PAGE.format(v), timeout=60) as r, open(to + '.new', 'wb') as f:
                f.write(r.read(200 << 20))
        except OSError as e:
            raise SystemExit(f'The published {v} could not be had: {e}. The tests compare with it.')
        if not right(to + '.new', v):
            os.remove(to + '.new')
            raise SystemExit(f'What came as {v} is not what was published: its checksum is wrong. It was deleted.')
        os.replace(to + '.new', to)


def ready():
    """What the tests need, said before anything is built."""
    if sys.version_info < (3, 12):
        raise SystemExit('The golden tests need Python 3.12 or later.')
    if missing := [p for m, p in (('psutil', 'psutil'), ('numpy', 'numpy'), ('PIL', 'pillow'), ('cryptography', 'cryptography')) if not importlib.util.find_spec(m)]:
        raise SystemExit(f'Something is missing. Get it with: python -m pip install {" ".join(missing)}')
    if missing := [p for p in ('cargo', 'git') if not shutil.which(p)]:
        raise SystemExit(f'Not found: {", ".join(missing)}. See CONTRIBUTING.md.')
    k.OpenMutexW.restype, k.OpenMutexW.argtypes = C.c_void_p, [W.DWORD, W.BOOL, C.c_wchar_p]
    for name, what in (('SideBar', 'side bar'), ('Wallpaper', 'wallpaper')):
        if h := k.OpenMutexW(0x100000, False, 'Local\\Deskslab.' + name):
            k.CloseHandle(h)
            raise SystemExit(f'The {what} of Deskslab is running on this PC. Only one can run at a time, so the tests could not start theirs.\n'
                             'Switch the side bar and the wallpaper off in the window of Deskslab, and on again afterwards.')


def main():
    a = sys.argv[1:]
    if a == ['clean']:
        shutil.rmtree(BUILD, ignore_errors=True)
        return print('Deleted what was built.')
    own = os.path.abspath(a.pop(i + 1)) if '--exe' in a and (i := a.index('--exe')) >= 0 and len(a) > i + 1 else None
    a = [x for x in a if x != '--exe']
    only, a = (a[1:], ['prove']) if a[:1] == ['prove'] else ([], a)
    if wrong := [x for x in only if x not in PROOFS]:
        raise SystemExit(f'There is no mistake {wrong}. There are: {", ".join(PROOFS)}')
    names = QUICK if a == ['quick'] else list(GROUPS) if not a or a == ['prove'] else [n for n in GROUPS if n in a or n.split('-')[0] in a]
    if a and a[0] not in ('quick', 'prove') and (wrong := [x for x in a if x not in {n for g in GROUPS for n in (g, g.split('-')[0])}]):
        raise SystemExit(f'There is no group {wrong}. There are: {", ".join(GROUPS)}')
    seconds = 25 if a == ['quick'] else 45
    ready()
    turn = k.CreateMutexW(None, False, 'Local\\Golden tests of Deskslab')  # two runs would delete each other's PCs
    if k.WaitForSingleObject(turn, 0) not in (0, 128):
        raise SystemExit('The golden tests are already running. One at a time, please.')
    for d in (OUT, os.path.join(OUT, 'locks'), WORK):
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d, exist_ok=True)
    tidy_registry()
    t, results, notes, was = time.time(), [], [], real()
    others = Others(was['own'])
    git = lambda *x: subprocess.run(['git', '-C', PROJECT, *x], capture_output=True, text=True, creationflags=QUIET).stdout.strip()
    fetch_published([PROOFS[f][0] for f in only or PROOFS] if a == ['prove'] else names)
    build(results)
    if own:
        shutil.copyfile(own, exe('given'))
    tested = exe('given' if own else 'final')
    with open(tested, 'rb') as f:
        sha = hashlib.sha256(f.read()).hexdigest()
    os.environ['GOLDEN_VERSION'] = version = read(os.path.join(PROJECT, 'Cargo.toml')).split('version = "')[1].split('"')[0]
    state = f'Deskslab {version}, commit {git("rev-parse", "--short", "HEAD")}{" with changes" if git("status", "--short") else ""}, program {sha[:12]}{" (" + own + ")" if own else ""}'
    print(f'{state}\n')
    if a == ['prove']:
        ok = prove(only)
    else:
        run(names, {'GOLDEN_TRACE': os.path.join(OUT, 'locks')}, seconds, results, notes, {'final': tested})
        missing = set(names) - {r[0] for r in results}  # a mistake in this file must never look like a success
        results += [(n, False, 0, 0, ['  FAIL  it never ran to its end']) for n in missing]
        for n in missing:
            print(f'  FAIL  {n} never ran to its end')
        ok = all(r[1] for r in results)
    left = aftermath(was)
    for line in others.say():
        print(line)
    print('  ok    the real PC has not noticed anything' if not left else '\n'.join(left))
    ok = ok and not left
    shutil.rmtree(WORK, ignore_errors=True)
    unchecked = [f'  --    {n}: {m.strip().removeprefix("--").strip()}' for n, m in notes if 'NOT CHECKED' in m]
    print(*unchecked, sep='\n', end='\n' if unchecked else '')
    total = sum(r[3] for r in results)
    answer = f'{"ALL GOOD" if ok else "NOT GOOD"}: ' + (f'{total} checks in {len(results)} groups, ' if a != ['prove'] else '') + f'{time.time() - t:.0f} s'
    if unchecked:
        answer += f'. {len(unchecked)} of the groups could not check everything, see above: not enough for a release'
    print('\n' + answer)
    if a != ['prove']:
        with open(os.path.join(BUILD, 'last report.txt'), 'w', encoding='utf8') as f:
            f.write(f'{time.strftime("%Y-%m-%d %H:%M")}  {" ".join(sys.argv[1:]) or "everything"}\n{state}\n{answer}\n\n')
            f.writelines(f'{"ok  " if r[1] else "FAIL"}  {r[0]:12} {r[3]:3} checks  {r[2]:4.0f} s\n' + ''.join(b + '\n' for b in r[4]) for r in results)
            f.write('\n'.join(others.say() + left) + '\nWhat was seen\n' + ''.join(f'  {n:12} {m.replace("  --    ", "")}\n' for n, m in notes))
    sys.exit(0 if ok else 1)


if __name__ == '__main__':
    main()
