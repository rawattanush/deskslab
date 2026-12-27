# Everything at once and for a long time: all rule tests four times side by side, and minutes of senseless input with an eye on memory.
# storm.py TESTPROGRAM SECONDS (test copy)
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *
import re, statistics

test, seconds = os.path.abspath(sys.argv[1]), int(sys.argv[2])
R = dice()


def unit(i, out):
    env = dict(os.environ, SEED=str(R.randrange(1 << 31)), GOLDEN_TAG=f'Storm{os.getpid()}x{i}')
    p = subprocess.run([test, '--test-threads', str((4, 16, 1, 8)[i])], env=env, capture_output=True, text=True, encoding='utf8', errors='replace', creationflags=QUIET, timeout=240)
    out[i] = p.stdout


def storm(i, out):
    env = dict(os.environ, SEED=str(seed := R.randrange(1 << 31)), STORM=str(seconds), GOLDEN_TAG=f'Storm{os.getpid()}y{i}')
    log = os.path.join(WORK, f'storm-{os.getpid()}-{i}.txt')
    with open(log, 'w') as f:
        p = subprocess.Popen([test, 'any_input', '--nocapture'], env=env, stdout=f, stderr=subprocess.STDOUT, creationflags=QUIET)
        v, t = [], time.time()
        while p.poll() is None and time.time() - t < seconds + 60:
            v.append((time.time() - t, *measure(p)))
            time.sleep(.25)
        if p.poll() is None:
            p.kill()
    out[i] = (seed, p.wait(), [x for x in v if 5 < x[0] < seconds])
    os.remove(log)


units, storms = {}, {}
jobs = [threading.Thread(target=storm, args=(i, storms)) for i in range(2)] + [threading.Thread(target=unit, args=(i, units)) for i in range(4 if not FAULT else 0)]
for j in jobs:
    j.start()
for j in jobs:
    j.join()
for i, o in sorted(units.items()):
    r = re.search(r'test result: (\w+)\. (\d+) passed; (\d+) failed', o)
    check(f'all rule tests, {("four", "sixteen", "one", "eight")[i]} at a time', r and r.group(1) == 'ok' and int(r.group(2)) >= 90, (r and r.group(0), re.findall(r'^    (\S+)$', o, re.M), re.findall(r"panicked at .*\n.*", o)[:4]))
for i, (seed, code, v) in sorted(storms.items()):
    start, end = [x for x in v if seconds * .4 < x[0] < seconds * .6], [x for x in v if x[0] > seconds * .8]
    if start and end:
        mid = lambda a, c: statistics.median(x[c] for x in a)
        note(f'memory {mid(start, 2):.1f} -> {mid(end, 2):.1f} MB, handles {mid(start, 3):.0f} -> {mid(end, 3):.0f}, drawing objects {mid(start, 4):.0f} -> {mid(end, 4):.0f}')
        # it fills its small stores in the first half minute; measured 2026-12-25: 27 to 33 MB from then on, and 43 to 48 with a leak
        check('  memory stays where it belongs', mid(end, 2) < 38 and mid(end, 2) < mid(start, 2) + 7, (mid(start, 2), mid(end, 2)))
        check('  handles and drawing objects do not grow', mid(end, 3) < mid(start, 3) + 20 and mid(end, 4) < mid(start, 4) + 8, (mid(start, 3), mid(end, 3), mid(start, 4), mid(end, 4)))
finish()
