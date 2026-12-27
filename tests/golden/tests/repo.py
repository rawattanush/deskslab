# The project as everybody can see it: nothing private in it, nothing that does not belong, rules of the source, links, pictures, versions.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *
import re

git = lambda *a: subprocess.run(['git', '-C', PROJECT, *a], capture_output=True, text=True, encoding='utf8', errors='replace', creationflags=QUIET).stdout
files = [f for f in git('ls-files').splitlines() if os.path.exists(os.path.join(PROJECT, f))] + git('ls-files', '--others', '--exclude-standard').splitlines()
TEXT = ('.rs', '.md', '.toml', '.yml', '.hlsl', '.ps1', '.lock', '.manifest', 'LICENSE', '.gitignore', '.gitattributes', '.py', '.json')
text = {f: read(os.path.join(PROJECT, f)) for f in files if f.endswith(TEXT)}
code = {f: t.split('#[cfg(test)]')[0] for f, t in text.items() if f.startswith('src/') and f.endswith('.rs') and not f.endswith('tests.rs')}  # without the tests


def hits(pattern, where=text, but=()):
    return [f'{f}:{t[:m.start()].count(chr(10)) + 1} {m.group(0)[:80]}' for f, t in where.items() for m in re.finditer(pattern, t) if m.group(0) not in but]


# ---- nothing private, nothing left lying about
odd = [f for f in files if re.search(r'(?i)\.(exe|dll|pdb|log|bak|tmp|old|orig|zip|db|env|pem|key|pfx)$|~$|(^|/)(target|backup|scratch|node_modules)/|before', f)]
check(f'{len(files)} files, and none that does not belong there', not odd, odd)
check('no private folders or names', not (h := hits(r'(?i)C:\\+Users\\+(?!R&|(You|Public|Name|Me|A|Zoë)(?!\w))\w+|/c/Users/\w+')), h)
if own := os.environ.get('GOLDEN_WORDS'):  # a file with patterns that only you know, one in a line: names, folders, whatever must never get in here
    check('nothing from your own list', not (h := [x.split(' ')[0] for p in read(own).splitlines() if p.strip() for x in hits(p.strip())]), h)
check('no mail addresses', not (h := hits(r'[\w.+-]+@(?!users\.noreply)[\w-]+\.(com|org|net|io|in)\b', but=('noreply@anthropic.com', 'evil@github.com'))), h)
check('no keys or passwords', not (h := hits(r'gh[pousr]_\w{20,}|AKIA\w{16}|-----BEGIN [A-Z ]*PRIVATE|sk-\w{20,}|xox[bp]-|(?<!publicKey)(?i:password|secret|token)\s*[:=]\s*["\'][^"\']{8,}')), h)
from PIL import Image
told = []
for f in files:
    if f.endswith(('.jpg', '.png', '.webp')):
        with Image.open(os.path.join(PROJECT, f)) as i:
            told += [f'{f}: {x}' for x in i.info if x in ('exif', 'xmp', 'XML:com.adobe.xmp', 'comment', 'Software', 'Author', 'Description', 'parameters', 'photoshop')]
check('pictures say nothing about where they were made', not told, told[:6])

# ---- rules of the source that no compiler knows
WAIT = {'src/wall/mod.rs': 1}  # the wallpaper waits for its next picture or a message: that may take for ever
n = {f: sum(1 for l in t.splitlines() if re.search(r'\bINFINITE\b', l) and not l.strip().startswith(('use ', '//', 'INFINITE, W'))) for f, t in code.items()}
check('nobody waits for ever, but the wallpaper for its next picture', {f: x for f, x in n.items() if x} == WAIT, n)
check('no message to another window without a time limit', not (h := hits(r'\bSendMessageW\(|\bBroadcastSystemMessage|\bSendNotifyMessage', code)), h)
check('nobody waits for a thread or an answer without a limit', not (h := hits(r'\.recv\(\)|\bJoinHandle\b|\.join\(\)', code)), h)
check('nothing stops the program with unwrap or expect', not (h := hits(r'\.unwrap\(\)|\.expect\("|\bpanic!|\bunreachable!|\btodo!|\bdbg!', code)), h)
check('programs are started with their full path', not (h := hits(r'Command::new\("(?![A-Z]:)', code)), h)
check('the only place in the internet is its own page', not (h := [x for x in hits(r'https?://[\w./-]+', code) if not re.search(r' https://github\.com/rawattanush/deskslab/releases/(latest|tag/v)$| http://schemas\.microsoft\.com/windows/', x)]), h)
left = hits(r'\b(TOD[O]|FIXM[E]|XX[X]|HAC[K])\b')
check('nothing marked as unfinished', not left, left)

# ---- what GitHub runs
flows = {f: t for f, t in text.items() if f.startswith('.github/workflows')}
check('helpers of GitHub are pinned to one exact state', flows and not (h := hits(r'uses: (?!\./)[^@\n]+@(?![0-9a-f]{40}\b)\S+', flows)), flows and h)
check('and may only read, unless a job says so', all(re.search(r'^permissions:\s*(\n  contents: read|\{\}|read-all)', t, re.M) for t in flows.values()))

# ---- versions, links, numbers
version = re.search(r'^version = "([\d.]+)"', text['Cargo.toml'], re.M).group(1)
check(f'{version} is in the list of changes and in the lock file', f'## {version}' in text['CHANGELOG.md'] and re.search(rf'name = "deskslab"\nversion = "{re.escape(version)}"', text['Cargo.lock'].replace('\r', '')))
lost = []
for f, t in text.items():
    if f.endswith('.md'):
        for a in re.findall(r'\]\(([^)\s]+)\)|(?:src|href|srcset)="([^"]+)"', t):
            a = (a[0] or a[1]).split('#')[0]
            if a and not re.match(r'https?:|mailto:|\.\./\.\./', a) and not os.path.exists(os.path.normpath(os.path.join(PROJECT, os.path.dirname(f), a))):
                lost.append(f'{f}: {a}')
check('every link in the texts leads somewhere', not lost, lost)
scenes = len(re.findall(r'\b(?:made|drawn)!\(\s*"', text['src/wall/scenes.rs']))
said = re.search(r'BUILT_IN: \[BuiltIn; (\d+)\]', text['src/wall/scenes.rs']).group(1)
check(f'{scenes} wallpapers', int(said) == scenes, said)
finish()
