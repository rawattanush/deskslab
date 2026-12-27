# Everything the test copy wrote down about its locks: does anybody take A while holding B, and somebody else B while holding A?
# That is a deadlock waiting to happen, even if it never did while testing. order.py FOLDER
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *

edges, took, long_, named = {}, set(), {}, set()
for f in os.listdir(sys.argv[1]):
    for l in read(os.path.join(sys.argv[1], f)).splitlines():
        kind, *a = l.split('\t')
        named |= {x.split('.', 1)[1] for x in a if x.startswith('Local\\Deskslab.')}
        a = [x.replace('Local\\Deskslab.', '').replace('made::', '').replace('alloc::vec::', '').replace('deskslab::', '') for x in a]
        if kind == 'took' and a:
            took.add(a[0])
        elif kind == 'while' and len(a) == 2:
            edges.setdefault(a[0], set()).add(a[1])
        elif kind == 'long' and len(a) == 2 and a[1].isdigit():
            long_[a[0]] = max(long_.get(a[0], 0), int(a[1]))
# the same thread may take a lock with a name twice; the others would hang for ever


def way(a, b, seen):
    """Is there a way from a to b?"""
    if a == b:
        return [a]
    for c in edges.get(a, ()):
        if c not in seen and (r := way(c, b, seen | {c})):
            return [a] + r


print('  --    locks seen:', ', '.join(sorted(took)))
for a in sorted(edges):
    note(f'holds {a} and takes {", ".join(sorted(edges[a]))}')
check('the main locks were all used in the tests', {'Files', 'Icons', 'Settings'} <= took and len(took) >= 6, took)
rings = [[a] + r for a in edges for b in edges[a] if (a != b or a not in named) and (r := way(b, a, {b}))]
check('nobody takes two locks in opposite orders', not rings, [' > '.join(r) for r in rings])
for n, ms in sorted(long_.items()):
    note(f'{n} was held for up to {ms / 1000:.1f} s')
inside = {n: ms for n, ms in long_.items() if n not in named}
check('no lock a window waits for is held for long', all(ms < 1000 for ms in inside.values()), inside)
finish()
