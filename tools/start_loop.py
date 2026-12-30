"""Starts the game again and again and reports starts that hang before the first picture (backlog rows 526, 789, 887).

Every start opens a race in the one-window front end (`--settings`, Loading and Race built at the same time), with the
sound off and a data folder of its own, and is ended as soon as it is past the point:
  window  the first picture is shown (`event=window_shown`) and the race's graphics device works (default, 3-5 s)
  race    the race is on screen (`event=attach screen=Race`, 10-20 s)
Odd starts have an empty pipeline cache, even ones keep it (--cache cold|warm|both). A start without the point after
--limit seconds counts as hung: its last lines are printed and its thread stacks saved (hang-N.dmp on Windows for
tools/dump_stacks.py, hang-N.txt from /proc and gdb, if there is one, on Linux). Before each start on Linux the X display
must answer (xdpyinfo), or the loop ends: a dead display looks like a hung game. The games are asked to close and killed
only when they do not within 15 s; only processes this script started are ended.
With --probe both|turns no game starts, only its graphics setup (GRID_START_PROBE, crates/grid-app/src/start_watch.rs):
two threads list the adapters and make a device at once, or by turns as the game does now; several a second, no window.
The loop itself ends after --starts or --minutes, whichever comes first, or after --stop-after hangs.

usage: py -I tools/start_loop.py --exe target/release/grid-app.exe --game-root GRID --out local/starts [--minutes 10]
"""
import argparse, os, re, shutil, signal, statistics, subprocess, sys, threading, time

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument('--exe', required=True)
p.add_argument('--game-root', default=os.environ.get('GRID_GAME_ROOT', r'C:\Program Files (x86)\Steam\steamapps\common\Grid'))
p.add_argument('--out', required=True)
p.add_argument('--settings', default='settings/race.ini')
p.add_argument('--starts', type=int, default=10000)
p.add_argument('--minutes', type=float, default=10)
p.add_argument('--limit', type=float, default=60, help='seconds without the point before a start counts as hung')
p.add_argument('--until', choices=('window', 'race'), default='window')
p.add_argument('--cache', choices=('both', 'cold', 'warm'), default='both')
p.add_argument('--stop-after', type=int, default=3, help='end the loop after this many hangs')
p.add_argument('--probe', choices=('both', 'turns'))
p.add_argument('--pause', type=float, default=1, help='seconds between two starts')
p.add_argument('--arg', action='append', default=[], help='one more word for the game')
a = p.parse_args()
exe = os.path.abspath(a.exe)
out = os.path.abspath(a.out)
os.makedirs(out, exist_ok=True)
data = os.path.join(out, 'data')
env = dict(os.environ, GRID_AUDIO='off', GRID_AUTOPILOT='1')
ansi = re.compile(r'\x1b\[[0-9;]*m')


def dump(pid, n):
    """The thread stacks of a hung start of ours."""
    if os.name == 'nt':
        import ctypes as C, msvcrt
        path = os.path.join(out, f'hang-{n}.dmp')
        k = C.WinDLL('kernel32', use_last_error=True)
        k.OpenProcess.restype = C.c_void_p
        h = k.OpenProcess(0x0410 | 0x0040, False, pid)  # query, read memory, duplicate handles
        with open(path, 'wb') as f:
            ok = C.WinDLL('dbghelp').MiniDumpWriteDump(C.c_void_p(h), pid, C.c_void_p(msvcrt.get_osfhandle(f.fileno())), 0x1000, None, None, None)
        k.CloseHandle(C.c_void_p(h))
        return path if ok else 'no dump'
    path = os.path.join(out, f'hang-{n}.txt')
    with open(path, 'w') as f:
        for t in sorted(os.listdir(f'/proc/{pid}/task'), key=int):
            read = lambda name: open(f'/proc/{pid}/task/{t}/{name}').read().strip()
            try:
                f.write(f'{t} {read("comm")} {read("wchan")}\n')
            except OSError:
                pass
        f.flush()
        if shutil.which('gdb'):
            try:
                subprocess.run(['gdb', '-p', str(pid), '-batch', '-ex', 'thread apply all bt 30'], stdout=f, stderr=subprocess.STDOUT, timeout=90)
            except subprocess.TimeoutExpired:
                f.write('gdb: time limit\n')
    return path


def close(game):
    """Asks the game to end as a player would; True when it had to be killed."""
    if os.name == 'nt':
        subprocess.run(['taskkill', '/PID', str(game.pid)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    else:
        game.send_signal(signal.SIGINT)
    try:
        game.wait(15)
        return False
    except subprocess.TimeoutExpired:
        game.kill()
        return True


def probe(n):
    """One graphics setup without a game: (seconds or None, exit code, dump)."""
    began = time.monotonic()
    game = subprocess.Popen([exe], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=dict(env, GRID_START_PROBE=a.probe))
    try:
        said = game.communicate(timeout=a.limit)[0].decode('utf-8', 'replace').strip().splitlines()
    except subprocess.TimeoutExpired:
        saved = dump(game.pid, n)
        game.kill()
        game.wait()
        return None, None, [], saved
    return (time.monotonic() - began if game.returncode == 0 and 'devices=2' in ''.join(said[-1:]) else None), game.returncode, said[-4:], None


def display_answers():
    if os.name == 'nt' or not shutil.which('xdpyinfo'):
        return True
    try:
        return subprocess.run(['xdpyinfo'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10).returncode == 0
    except subprocess.TimeoutExpired:
        return False


def start(n):
    """One start: (seconds to the point or None, last lines, dump)."""
    cold = a.cache == 'cold' or (a.cache == 'both' and n % 2 == 1)
    if cold:
        shutil.rmtree(os.path.join(data, 'pipeline-cache'), ignore_errors=True)
    os.makedirs(data, exist_ok=True)
    began = time.monotonic()
    game = subprocess.Popen([exe, '--game-root', a.game_root, '--settings', a.settings, '--data-dir', data, *a.arg],
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env)
    lines, seen, point = [], {'shown': False, 'devices': 0, 'after': None}, threading.Event()

    def read():
        for raw in game.stdout:
            line = ansi.sub('', raw.decode('utf-8', 'replace')).rstrip()
            lines.append(line)
            seen['shown'] |= 'event=window_shown' in line
            if 'AdapterInfo {' in line:
                seen['devices'] += 1
            # Lines of the race's own start, which come only after its device was made.
            elif seen['devices'] >= 2 and seen['after'] is None and 'front_end' not in line and 'loading_' not in line:
                seen['after'] = time.monotonic()
            if a.until == 'race' and 'event=attach screen=Race' in line:
                point.set()
            if a.until == 'window' and seen['shown'] and seen['after'] and time.monotonic() - seen['after'] > 0.5:
                point.set()
        lines.append('<end of output>')

    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    end = began + a.limit
    while time.monotonic() < end and game.poll() is None and not point.wait(0.1):
        pass
    took, saved = time.monotonic() - began, None
    code = game.poll()
    if not point.is_set() and code is None:
        saved = dump(game.pid, n)
        game.kill()
    elif code is None:
        global killed
        killed += close(game)
    game.wait()
    reader.join(5)
    if not point.is_set():
        with open(os.path.join(out, f'hang-{n}.log'), 'w', encoding='utf-8') as f:
            f.write('\n'.join(lines))
    return (took if point.is_set() else None), cold, code, lines[-4:], saved


begun, times, hangs, ended, n, killed = time.monotonic(), {True: [], False: []}, 0, 0, 0, 0
if a.probe and a.limit > 20:
    a.limit = 20
while n < a.starts and time.monotonic() - begun < a.minutes * 60 and hangs < a.stop_after and ended < 5:
    if not a.probe and not display_answers():
        print(f'start_loop: the display does not answer before start {n + 1}; stopped')
        ended += 1
        break
    n += 1
    if a.probe:
        (took, code, last, saved), cold = probe(n), False
    else:
        time.sleep(a.pause)
        took, cold, code, last, saved = start(n)
    if took is not None:
        times[cold].append(took)
        continue
    hangs += code is None
    ended += code is not None
    print(f'start {n} ({a.probe or ("empty cache" if cold else "kept cache")}): ' + (f'HUNG, {saved}' if code is None else f'ended by itself with {code}'))
    for line in last:
        print('   ', line[:200])
    sys.stdout.flush()
for cold, name in ((True, 'empty cache'), (False, a.probe or 'kept cache')):
    if times[cold]:
        print(f'{name}: {len(times[cold])} starts to the {"device" if a.probe else a.until}, median {statistics.median(times[cold]):.2f} s, longest {max(times[cold]):.2f} s')
print(f'start_loop starts={n} hung={hangs} ended_early={ended} closed_by_force={killed} minutes={(time.monotonic() - begun) / 60:.1f}')
shutil.rmtree(data, ignore_errors=True)
sys.exit(1 if hangs or ended else 0)
