# The program is ended at random moments, on one made-up PC after another. No file may be lost, and the icons must come back. (Test copy.)
# kills.py EXE tidy|setup SECONDS
import os, sys; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); from kit import *

R, mode, seconds = dice(), sys.argv[2], float(sys.argv[3])
pc = PC(sys.argv[1], wallpaper=False)
away = pc.at('Data', 'away')
NAMES = ['a & b', 'ünï 中', '%TEMP%', 'résumé (1)', 'x' * 120, '.hidden', 'no ext', 'two  spaces', "it's", 'semi;colon', 'CON1', '#hash', '🙂 cat']
ENDS = ['.pdf', '.jpg', '.docx', '.mp4', '.py', '.zip', '.txt', '.exe', '.lnk', '.url', '', '.JPG', '.tar.gz', '.crdownload', '.rs']
pcs = kills = moved = hidden = wrong = 0


def lost(what, more=''):
    global wrong
    wrong += 1
    check(f'PC {pcs}: {what}', False, more)


def step(limit, *a):
    global kills
    p = subprocess.Popen([pc.exe, *a, '--quiet'], env=pc.env, creationflags=QUIET)
    if R.random() < .6:
        time.sleep(R.random() * limit)
        if p.poll() is None:
            p.kill()
            kills += 1
    try:
        return p.wait(90)
    except subprocess.TimeoutExpired:
        p.kill()
        lost(f'{a[0]} hangs')


end = time.time() + seconds
enough = lambda: pcs > 5 and kills >= pcs // 2 and moved > 0 and hidden > 0  # on a busy PC that takes longer
while (time.time() < end or not enough() and time.time() < end + 2 * seconds) and wrong < 5:
    pcs += 1
    pc.clean()
    for i in range(R.randint(3, 30)):
        f = pc.at('Desktop', f'{R.choice(NAMES)} {i}')
        if R.random() < .35:
            os.makedirs(f + '/inner')
            for j in range(R.randint(0, 4)):
                write(f + '/' + R.choice(['package.json', 'a.txt', 'inner/b.jpg', 'main.py', 'x.exe']), f'{i}{j}{R.random()}')
        else:
            write(f + R.choice(ENDS), f'{i} {R.random()}')
    first = pc.files('Desktop')
    for _ in range(R.randint(1, 2)):
        step(1.2 if mode == 'setup' else 1, '--install')
    if mode == 'tidy':
        if pc.run('--install', '--no-tidy') != 0:
            lost('setup after a kill failed', pc.log())
        for _ in range(R.randint(1, 4)):
            step(.5, R.choice(['--tidy', '--undo']))
    away_now = pc.files('Workspace')
    moved += len(away_now)
    if sorted(pc.files('Desktop') + away_now) != first:
        lost('files are lost', set(first) ^ set(pc.files('Desktop') + away_now))
    pc.run('--install', '--no-tidy')
    for _ in range(12):
        if pc.run('--undo') != 0:
            break
    if pc.files('Desktop') != first:
        lost('not everything came back', [x[0] for x in set(first) ^ set(pc.files('Desktop'))][:5])
    hidden += os.path.exists(away)
    step(.6, '--uninstall')
    r = pc.run('--uninstall')
    if os.path.exists(away):
        lost('the icons stay hidden', r)
    if pc.files('Desktop') != first:
        lost('removing it lost something')
check(f'{mode}: {pcs} PCs, ended {kills} times half-way, {moved} files seen in the Workspace, icons hidden {hidden} times: nothing lost', wrong == 0)
check('it was ended often enough to mean something, and files did move', enough(), (pcs, kills, moved, hidden))
pc.close()
finish()
