# Known weaknesses in what Deskslab is built from. Only the names and versions of public packages are asked for.
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *
import json, urllib.request

lock = read(os.path.join(PROJECT, 'Cargo.lock')).replace('\r', '')
pack = [(b.split('name = "')[1].split('"')[0], b.split('version = "')[1].split('"')[0], 'checksum' in b, b) for b in lock.split('[[package]]')[1:]]
deps = [(n, v) for n, v, _, _ in pack if n != 'deskslab']
check(f'{len(deps)} packages, all from crates.io with a checksum', all(c and 'registry+https://github.com/rust-lang/crates.io-index' in b for n, _, c, b in pack if n != 'deskslab'))
try:
    ask = urllib.request.Request('https://api.osv.dev/v1/querybatch', json.dumps({'queries': [{'package': {'name': n, 'ecosystem': 'crates.io'}, 'version': v} for n, v in deps]}).encode(), {'Content-Type': 'application/json'})
    with urllib.request.urlopen(ask, timeout=20) as r:
        found = json.load(r)['results']
    known = [(d, [x['id'] for x in f['vulns']]) for d, f in zip(deps, found) if f.get('vulns')]
    check('no known weakness in any of them (osv.dev)', len(found) == len(deps) and not known, known)
    ask.data = json.dumps({'queries': [{'package': {'name': 'smallvec', 'ecosystem': 'crates.io'}, 'version': '0.6.13'}]}).encode()
    with urllib.request.urlopen(ask, timeout=20) as r:
        check('the same question about an old package with a known hole finds it', json.load(r)['results'][0].get('vulns'))
except OSError as e:
    note(f'NOT CHECKED, osv.dev does not answer: {e}')
meta = json.loads(subprocess.run(['cargo', 'metadata', '--format-version', '1', '--offline', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc'], cwd=PROJECT, capture_output=True, text=True, encoding='utf8', creationflags=QUIET).stdout)
odd = {p['name']: p['license'] for p in meta['packages'] if not any(l in (p['license'] or '') for l in ('MIT', 'Apache-2.0', 'Unicode-3.0'))}
check('all licences are allowed', not odd, odd)
finish()
