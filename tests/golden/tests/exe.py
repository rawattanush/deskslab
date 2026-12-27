# The finished program itself: virus scan, protections of Windows switched on, what it loads, which addresses are in it, its size.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *
import glob, re, struct

exe = os.path.abspath(sys.argv[1])
scanner = (glob.glob(r'C:\ProgramData\Microsoft\Windows Defender\Platform\*\MpCmdRun.exe') or [r'C:\Program Files\Windows Defender\MpCmdRun.exe'])[-1]
if os.path.exists(scanner):
    r = subprocess.run([scanner, '-Scan', '-ScanType', '3', '-File', exe, '-DisableRemediation'], capture_output=True, text=True, errors='replace', creationflags=QUIET)
    check('Windows Defender finds nothing', r.returncode == 0, r.stdout[-300:])
else:
    note('NOT CHECKED: Windows Defender is not on this PC')


def look(path):
    with open(path, 'rb') as f:
        b = f.read()
    pe = struct.unpack_from('<I', b, 0x3c)[0]
    n, opt = struct.unpack_from('<H', b, pe + 6)[0], struct.unpack_from('<H', b, pe + 20)[0]
    flags = struct.unpack_from('<H', b, pe + 24 + 70)[0]
    parts = []
    for i in range(n):
        o = pe + 24 + opt + 40 * i
        size, at, raw, rawat = struct.unpack_from('<IIII', b, o + 8)
        parts.append((b[o:o + 8].rstrip(b'\0').decode(), at, max(size, raw), rawat, struct.unpack_from('<I', b, o + 36)[0]))
    where = lambda rva: next((rva - a + w for _, a, s, w, _ in parts if a <= rva < a + s), None)
    dirs = [struct.unpack_from('<II', b, pe + 24 + 112 + 8 * i) for i in range(16)]
    libs = []
    for d, step, name in ((1, 20, 12), (13, 32, 4)):
        o = where(dirs[d][0]) if dirs[d][0] else None
        while o and struct.unpack_from('<I', b, o + name)[0]:
            s = where(struct.unpack_from('<I', b, o + name)[0])
            libs.append(b[s:b.index(b'\0', s)].decode().lower())
            o += step
    shadow = False
    o = where(dirs[6][0]) if dirs[6][0] else None
    for i in range(dirs[6][1] // 28):
        kind, size, _, at = struct.unpack_from('<IIII', b, o + 28 * i + 12)
        shadow |= kind == 20 and struct.unpack_from('<I', b, at)[0] & 1 == 1
    return b, flags, parts, set(libs), shadow


b, flags, parts, libs, shadow = look(exe)
for bit, what in ((0x40, 'random addresses'), (0x20, 'far apart ones'), (0x100, 'no code in data'), (0x4000, 'guarded jumps')):
    check(f'protection: {what}', flags & bit)
check('protection: shadow stack', shadow)
check('nothing in it can be written and run', not [p[0] for p in parts if p[4] & 0x20000000 and p[4] & 0x80000000])
old = look(published(LAST))
ON_PURPOSE = set()  # libraries that a new version needs, with the reason
check(f'it loads no library that {LAST} did not', libs - ON_PURPOSE <= old[3], libs - old[3])
note(f'{len(b) / 1048576:.1f} MB, {LAST} had {len(old[0]) / 1048576:.1f}; {len(libs)} libraries of Windows')
check('it has not grown by a quarter', len(b) < len(old[0]) * 1.25, len(b))
wide = b.decode('utf-16-le', 'ignore') + b[1:].decode('utf-16-le', 'ignore')
found = {m.decode() for m in re.findall(rb'https?://[\w./%-]{4,}', b)} | {m for m in re.findall(r'(?:https?://|\b)[\w-]+(?:\.[\w-]+)*\.(?:com|net|org|io|dev|xyz|ru|cn|top)\b[\w./-]*', wide) if m.isascii()}
allowed = (r'^(https?://)?((api\.|www\.)?github\.com(/(repos/)?rawattanush.*)?|schemas\.microsoft\.com.*|(www\.)?w3\.org.*|www\.apache\.org.*'
           # links in the legal texts
           r'|docs\.github\.com/en/site-policy/privacy-policies/github-general-privacy-statement|github\.com/(microsoft/windows-rs|rust-lang/rust(/blob/master/COPYRIGHT)?))$')
strange = sorted(x for x in found if not re.match(allowed, x))
check('the only page in it is its own on GitHub', not strange and any('github' in x for x in found), strange[:12])
private = [m.decode('latin1') for m in re.findall(rb'(?i)[ -~]{0,20}golden_[ -~]{0,30}', b)]
check('nothing of the tests is left in it', not private, private[:5])
finish()
