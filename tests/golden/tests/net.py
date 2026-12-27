# Who does it talk to? Nobody, as long as the update notice is off. With it on: GitHub, and nobody else.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *
import ipaddress, json, psutil, urllib.request

exe = sys.argv[1]
pc = PC(exe, ['a.txt'], wallpaper=False)
if FAULT == 'net':  # the mistake calls this one
    import socket
    s = socket.create_server(('127.0.0.1', 0))
    pc.env['GOLDEN_PORT'] = str(s.getsockname()[1])
pc.run('--install', '--no-tidy')
seen, on = {}, True


def listen():
    """All connections of processes started here, looked at all the time."""
    me = psutil.Process()
    while on:
        for p in me.children(recursive=True):
            try:
                for c in p.net_connections('inet'):
                    seen[(p.name(), c.raddr.ip if c.raddr else 'listens', c.raddr.port if c.raddr else c.laddr.port)] = 1
            except psutil.Error:
                pass
        time.sleep(.01)


def quietly(f):
    global on
    seen.clear()
    on = True
    t = threading.Thread(target=listen)
    t.start()
    f()
    on = False
    t.join()
    return list(seen)


def everything():
    bar, h = pc.bar()
    win, w = pc.window()
    pc.run('--auto', quiet=False), pc.run('--check', 'now', quiet=False), pc.run('--tidy')
    time.sleep(8)
    for p in (win, bar):
        p.kill()
        p.wait()


check('the update notice is off to begin with', pc.setting('updates') in (None, ''), pc.setting('updates'))
s = quietly(everything)
check('bar, window, tidying: no connection to anybody', not s, s)
write(pc.ini, read(pc.ini).rstrip('\r\n') + '\r\nupdates=1\r\n')
code = None


def ask():
    global code
    for i in range(3):  # the line may be slow for a moment
        code = pc.run('--check', 'now', quiet=False)
        if code == 0:
            break
        note(f'GitHub did not answer after {pc.took:.1f} s')
        time.sleep(5)


s = quietly(ask)
if code == 0:
    try:
        with urllib.request.urlopen('https://api.github.com/meta', timeout=20) as r:  # GitHub tells which addresses are its own
            ranges = json.load(r)
    except OSError as e:
        ranges = {}
        note(f'GitHub did not tell its addresses: {e}')
    nets = [ipaddress.ip_network(n) for k_ in ('api', 'web') for n in ranges.get(k_, [])]
    theirs = lambda ip: any(ipaddress.ip_address(ip) in n for n in nets)
    check('switched on, it asks GitHub', any(theirs(ip) for _, ip, _ in s), s)
    check('and nobody else, always encrypted', nets and all(theirs(ip) and port == 443 for _, ip, port in s), s)
    check('it understood the answer', 'latest=' in read(os.path.join(pc.data, 'update.ini')))
else:
    note('NOT CHECKED: GitHub did not answer')
pc.run('--uninstall')
pc.close()
finish()
