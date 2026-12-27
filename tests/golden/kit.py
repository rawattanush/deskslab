# What all golden tests share: a made-up PC, a screen nobody sees, clicks, and one way to say "ok" or "FAIL".
import ctypes as C, json, os, random, shutil, subprocess, sys, threading, time
from ctypes import wintypes as W

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))  # the project this lies in
PROJECT = os.environ.get('GOLDEN_PROJECT') or ROOT  # another copy of it, if you like
BUILD = os.path.join(ROOT, 'target', 'golden')  # git ignores it
WORK = os.environ.get('GOLDEN_WORK') or os.path.join(os.environ['TEMP'], 'deskslab-golden')  # everything made up lives here, and goes at the end
QUIET = 0x08000000  # CREATE_NO_WINDOW: no terminal, ever
with open(os.path.join(HERE, 'published.json'), encoding='utf8') as f:
    PUBLISHED = json.load(f)  # version: SHA-256 of its Deskslab.exe
LAST = list(PUBLISHED)[-1]  # the version people have now: what a new one is compared with
FAULT = os.environ.get('GOLDEN_FAULT', '')  # a mistake put in on purpose, to see that a test notices it

u = C.WinDLL('user32', use_last_error=True)
k = C.WinDLL('kernel32', use_last_error=True)
ps = C.WinDLL('psapi', use_last_error=True)
P = C.c_void_p
for f, res, args in [
    (u.FindWindowW, P, [C.c_wchar_p, C.c_wchar_p]), (u.IsWindow, W.BOOL, [P]), (u.IsWindowVisible, W.BOOL, [P]),
    (u.PostMessageW, W.BOOL, [P, W.UINT, C.c_size_t, C.c_ssize_t]), (u.GetClientRect, W.BOOL, [P, P]),
    (u.SendMessageTimeoutW, P, [P, W.UINT, C.c_size_t, C.c_ssize_t, W.UINT, W.UINT, P]),
    (u.GetWindowThreadProcessId, W.DWORD, [P, P]), (u.GetGuiResources, W.DWORD, [P, W.DWORD]),
    (u.CreateDesktopW, P, [C.c_wchar_p, P, P, W.DWORD, W.DWORD, P]), (u.CloseDesktop, W.BOOL, [P]),
    (k.CreateMutexW, P, [P, W.BOOL, C.c_wchar_p]), (k.ReleaseMutex, W.BOOL, [P]), (k.CloseHandle, W.BOOL, [P]),
    (k.WaitForSingleObject, W.DWORD, [P, W.DWORD]), (k.GetProcessHandleCount, W.BOOL, [P, P]),
    (k.GetProcessTimes, W.BOOL, [P, P, P, P, P]), (ps.GetProcessMemoryInfo, W.BOOL, [P, P, W.DWORD]),
]:
    f.restype, f.argtypes = res, args

BAR, WALL, WINDOW = 'DeskslabSideBar', 'DeskslabWallpaperControl', 'DeskslabWindow'
bad = []
last = time.time()


def check(what, ok, more=''):
    """One line per check; golden.py counts them. A check that took long says so."""
    global last
    took, last = time.time() - last, time.time()
    slow = f'   [{took:.0f} s]' if took > 5 else ''
    print(f'  ok    {what}{slow}' if ok else f'  FAIL  {what}{slow}   {str(more)[:900]}', flush=True)
    if not ok:
        bad.append(what)
        if FAULT not in ('', 'careless', 'weakened', 'order'):  # one is enough to see that it was noticed; golden.py ends the rest
            os._exit(1)
    return bool(ok)


def note(text):
    print(f'  --    {text}', flush=True)


def until(f, seconds=10):
    end = time.time() + seconds
    while time.time() < end:
        if f():
            return True
        time.sleep(.05)
    return bool(f())


def walk(top):
    """Like os.walk, but a folder that leads elsewhere (or back to itself) is not entered."""
    for q, ds, fs in os.walk(top):
        ds[:] = [d for d in ds if not os.path.isjunction(os.path.join(q, d))]
        yield q, ds, fs


def read(path):
    try:
        with open(path, encoding='utf8', newline='') as f:
            return f.read()
    except (OSError, UnicodeDecodeError):
        return ''


def write(path, data=''):
    with open(path, 'wb') as f:
        f.write(data if isinstance(data, bytes) else data.encode('utf8', 'surrogatepass'))


class Memory(C.Structure):
    _fields_ = [('cb', W.DWORD), ('faults', W.DWORD)] + [(n, C.c_size_t) for n in (
        'peak', 'working', 'a', 'b', 'c', 'd', 'pagefile', 'peakfile', 'private')]


def published(version):
    """Where golden.py puts a program from the releases, after a look at its checksum."""
    return os.path.join(BUILD, 'old', version, 'Deskslab.exe')


def before():
    """The program that people have now."""
    return os.environ.get('GOLDEN_OLD') or published(LAST)


def cycles(p):
    """Work done so far, counted by the processor itself: Windows' own seconds come in steps of 1/64."""
    n = C.c_ulonglong()
    k.QueryProcessCycleTime(P(int(p._handle)), C.byref(n))
    return n.value


def share(p, seconds):
    """How much of one core it needs from now on, in %."""
    a, i, t = cycles(p), C.c_ulonglong(), time.perf_counter()
    here = C.c_ulonglong()
    busy = time.perf_counter() + .05  # how many cycles a second has, on a core that works
    k.QueryThreadCycleTime(P(-2), C.byref(here))
    while time.perf_counter() < busy:
        pass
    k.QueryThreadCycleTime(P(-2), C.byref(i))
    speed = (i.value - here.value) / .05
    time.sleep(seconds)
    return (cycles(p) - a) / (time.perf_counter() - t) / speed * 100


def measure(p):
    """-> seconds of processor time, MB of its own, handles, drawing objects"""
    h = int(p._handle)
    t = [C.c_uint64() for _ in range(4)]
    k.GetProcessTimes(h, *map(C.byref, t))
    m = Memory()
    m.cb = C.sizeof(m)
    ps.GetProcessMemoryInfo(h, C.byref(m), m.cb)
    n = W.DWORD()
    k.GetProcessHandleCount(h, C.byref(n))
    return (t[2].value + t[3].value) / 1e7, m.private / 1e6, n.value, u.GetGuiResources(h, 0)


class PC:
    """A made-up PC in a folder. Programs started here never see the real desktop."""
    count = 0

    def __init__(self, exe, files=(), wallpaper=True):
        self.wallpaper = wallpaper  # without, setting up is much quicker
        PC.count += 1
        self.exe = os.path.abspath(exe)
        self.made = 'made' in os.path.basename(self.exe)  # the test copy: locks of its own, icons that are a file
        self.root = os.path.join(WORK, f'pc-{os.getpid()}-{PC.count}')
        self.data = os.path.join(self.root, 'Data', 'Deskslab')
        self.ini = os.path.join(self.data, 'settings.ini')
        self.news = os.path.join(self.data, 'new.txt')
        self.installed = os.path.join(self.root, 'Programs', 'Deskslab', 'Deskslab.exe')
        self.tag = f'Golden{os.getpid()}x{PC.count}'
        self.env = dict(os.environ, DESKSLAB_SANDBOX=self.root, GOLDEN_TAG=self.tag)
        self.started = []
        self.clean()
        for f in files:
            write(self.at('Desktop', f))

    def at(self, *a):
        return os.path.join(self.root, *a)

    def clean(self):
        gone(self.root)
        for d in ('Desktop', 'Public Desktop', 'Documents', 'Downloads', 'Pictures', 'Data'):
            os.makedirs(self.at(d))
        if not self.wallpaper:
            os.makedirs(self.data)
            write(self.ini, 'wallpaper=0\r\n')

    def lock(self, name):
        return f'Local\\{self.tag}.{name}' if self.made else f'Local\\Deskslab.{name}'

    def run(self, *a, exe=None, limit=120, quiet=True):
        """Run it to its end. -> exit code, or 'hangs'. The seconds are in self.took."""
        t = time.time()
        p = subprocess.Popen([exe or self.exe, *a, *(['--quiet'] if quiet else [])], env=self.env, creationflags=QUIET)
        try:
            return p.wait(limit)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
            return 'hangs'
        finally:
            self.took = time.time() - t

    def start(self, *a, exe=None):
        p = subprocess.Popen([exe or self.installed, *a], env=self.env, creationflags=QUIET)
        self.started.append(p)
        return p

    def bar(self):
        p = self.start('--bar')
        until(lambda: u.FindWindowW(BAR, None), 20)
        return p, u.FindWindowW(BAR, None)

    def window(self, *a):
        p = self.start(*a)
        # it exists before it is ready, on a busy PC for seconds: a click before it is shown gets lost, and nobody could make one
        if not until(lambda: u.IsWindowVisible(u.FindWindowW(WINDOW, None)), 60):
            note('the window was not there after a minute')
        w = u.FindWindowW(WINDOW, None)
        until(lambda: answers(w))
        time.sleep(1.2)  # it slides in
        return p, w

    def setting(self, key):
        return next((l.split('=', 1)[1] for l in read(self.ini).splitlines() if l.startswith(key + '=')), None)

    def put(self, key, value):
        lines = [f'{key}={value}' if l.startswith(key + '=') else l for l in read(self.ini).splitlines()]
        write(self.ini, '\r\n'.join(lines) + '\r\n')

    def new(self):
        return [os.path.relpath(l, self.root) for l in read(self.news).splitlines()]

    def log(self, n=6):
        return read(os.path.join(self.data, 'deskslab.log')).splitlines()[-n:]

    def files(self, *dirs):
        """Name and content of everything in these folders, wherever it is inside them."""
        v = []
        for d in dirs or ('Desktop', 'Public Desktop', 'Workspace'):
            for q, _, fs in walk(long(self.at(d))):
                for f in fs:
                    if f.lower() != 'desktop.ini':
                        with open(os.path.join(q, f), 'rb') as h:
                            v.append((f, hash(h.read())))
        return sorted(v)

    def places(self, *dirs):
        return sorted(os.path.relpath(os.path.join(q, f), long(self.root)) for d in dirs or ('Desktop', 'Public Desktop', 'Workspace')
                      for q, _, fs in walk(long(self.at(d))) for f in fs if f.lower() != 'desktop.ini')

    def close(self):
        for p in self.started:
            if p.poll() is None:
                p.kill()
                p.wait()
        self.started = []
        gone(self.root)


def long(path):
    return '\\\\?\\' + os.path.normpath(path)


def gone(path):
    """Delete a folder of ours. Junctions inside are removed, never followed."""
    assert os.path.normcase(os.path.abspath(path)).startswith(os.path.normcase(WORK) + os.sep), path
    for _ in range(20):
        if not os.path.lexists(path):
            return True
        shutil.rmtree(long(path), ignore_errors=True)
        time.sleep(.1)
    return not os.path.lexists(path)


def answers(h, ms=3000):
    # 0, not "give up when it looks hung": Windows also says that of a window that answers but lies inside a hanging one
    return bool(h and u.SendMessageTimeoutW(h, 0, 0, 0, 0, ms, C.byref(C.c_size_t())))


def click(w, x, y, wait=.5):
    """x, y as on the 960 wide drawing of the window"""
    r = W.RECT()
    u.GetClientRect(w, C.byref(r))
    s = r.right / 960
    for m, b in ((0x200, 0), (0x201, 1), (0x202, 0)):
        u.PostMessageW(w, m, b, int(y * s) << 16 | int(x * s))
    time.sleep(wait)


ICONS_SWITCH, BAR_SWITCH = (893, 170), (615, 124)  # on the home page
FAILED_BADLY = lambda code: code not in (0, 1)  # anything else is a crash or a hang


# ---------------------------------------------------------------- freezing and looking inside

class Holder:
    """Another process that has a lock and does not give it back."""

    def __init__(self, *names):
        code = ('import ctypes,sys\nk=ctypes.WinDLL("kernel32")\nk.CreateMutexW.restype=ctypes.c_void_p\n'
                'k.WaitForSingleObject.argtypes=[ctypes.c_void_p,ctypes.c_uint]\n'
                'for n in sys.argv[1:]:\n h=k.CreateMutexW(None,False,ctypes.c_wchar_p(n)); print(k.WaitForSingleObject(h,30000),flush=True)\n'
                'sys.stdin.read()')
        self.p = subprocess.Popen([sys.executable, '-c', code, *names], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, creationflags=QUIET)
        self.got = [self.p.stdout.readline().strip() in ('0', '128') for _ in names]

    def die(self):
        """End in the middle, without giving the lock back."""
        self.p.kill()
        self.p.wait()


def freeze(p):
    import psutil
    psutil.Process(p.pid).suspend()


def thaw(p):
    import psutil
    if p.poll() is None:
        psutil.Process(p.pid).resume()


class _Lock(C.Structure):
    _fields_ = [('name', C.c_wchar * 128), ('timeout', C.c_int64), ('alertable', W.BOOL)]


class _Thread(C.Structure):
    _fields_ = [('pid', W.DWORD), ('tid', W.DWORD), ('wait', W.DWORD), ('switches', W.DWORD)]


class _Any(C.Union):
    _fields_ = [('lock', _Lock), ('thread', _Thread)]


class Node(C.Structure):
    _fields_ = [('type', C.c_int), ('status', C.c_int), ('any', _Any)]


adv = C.WinDLL('advapi32', use_last_error=True)
adv.OpenThreadWaitChainSession.restype = P
adv.OpenThreadWaitChainSession.argtypes = [W.DWORD, P]
adv.GetThreadWaitChain.argtypes = [P, P, W.DWORD, W.DWORD, P, P, P]
adv.CloseThreadWaitChainSession.argtypes = [P]


def circles(pid):
    """Threads of a process that wait for each other in a circle: a real deadlock, as Windows itself sees it."""
    import psutil
    s = adv.OpenThreadWaitChainSession(0, None)
    v = []
    try:
        for t in psutil.Process(pid).threads():
            n, ring, nodes = W.DWORD(16), W.BOOL(), (Node * 16)()
            if adv.GetThreadWaitChain(s, None, 7, t.id, C.byref(n), nodes, C.byref(ring)) and ring.value:
                v.append(t.id)
    except psutil.Error:
        pass
    finally:
        adv.CloseThreadWaitChainSession(s)
    return v


class Watch(threading.Thread):
    """Looks at windows all the time while something else goes on: do they answer, is anything stuck in a circle?"""

    def __init__(self, *windows, limit=3.0):
        super().__init__(daemon=True)
        self.windows, self.limit, self.worst, self.rings, self.on, self.asked = windows, limit, 0.0, [], True, None
        self.start()

    def run(self):
        while self.on:
            for h in self.windows:
                if u.IsWindow(h):
                    self.asked = t = time.time()
                    ok = answers(h, 30000)
                    self.asked = None
                    if u.IsWindow(h):
                        self.worst = max(self.worst, time.time() - t if ok else 30.0)
                    pid = W.DWORD()
                    u.GetWindowThreadProcessId(h, C.byref(pid))
                    if pid.value:
                        self.rings += circles(pid.value)
            time.sleep(.05)

    def so_far(self):
        """The longest wait up to now, with the one that is still going on. One question alone can be lucky between two hangs."""
        asked = self.asked
        return max(self.worst, time.time() - asked if asked else 0)

    def done(self, what):
        self.on = False
        self.join()
        check(f'{what}: it always answers', self.worst < self.limit, f'{self.worst:.1f} s')
        check(f'{what}: no threads wait for each other in a circle', not self.rings, self.rings)
        return self.worst


# ---------------------------------------------------------------- chance, repeatable

def dice():
    seed = int(os.environ.get('GOLDEN_SEED') or (time.time() * 1000 + os.getpid() * 7919) % 1e9)
    note(f'chance begins at {seed} (the same again: GOLDEN_SEED={seed})')
    return random.Random(seed)


def where(p):
    """Where do the threads of a hanging process wait?"""
    r = subprocess.run([sys.executable, os.path.join(HERE, 'where.py'), str(p.pid)], capture_output=True, text=True, creationflags=QUIET)
    return r.stdout[:1500]


def finish():
    if bad:
        print(f'{len(bad)} failed')
    sys.exit(1 if bad else 0)
