"""Runs events with the phone preset on a Linux PC and prints what each needs: files read, memory, frame cost.

Usage:
  python3 -I tools/phone_track_survey.py EXE GAME_ROOT OUT_DIR [--files | --phone] [--ticks N] [--only TEXT] [--shot TICK] [--events FILE]

Each event goes the phone's way (docs/ANDROID_TRACKS.md): the import's settings.ini, the menu's Continue, autopilot,
`GRID_MOBILE_PRESET=1` (or the caller's value), 1200 x 540 pixels, a fixed field. `--files` runs under strace and writes the game files that
were opened to OUT_DIR/<name>.files (its times are not usable). `--phone` gives each event a game folder with only
the files that a phone has after importing that choice (hard links), so a missing file fails here as it does there. Without it OUT_DIR/results.tsv gets one row per event:
the process's own memory, its memory on the graphics card, and the medians of the race's frame_stats lines.
An events file has `name<TAB>type<TAB>route<TAB>car` lines; the default is one event for each track.
"""
import argparse, os, re, shutil, signal, statistics, subprocess, sys, time
import xml.etree.ElementTree as ET

# Jarama's route 0 runs the other way round and is no choice of the plain race.
RACES = [(t, f'tracks/{r}/{t}/route_{int(t == "jarama")}') for r, t in (
    ('europe', 'donington'), ('europe', 'nurburgring'), ('europe', 'istanbul_park'), ('usa', 'long_beach'),
    ('europe', 'jarama'), ('japan', 'yokohama_docks'), ('europe', 'spa_francorchamps'), ('europe', 'milan'),
    ('japan', 'shibuya'), ('usa', 'san_fran'), ('europe', 'le_mans'))]
EVENTS = [(n, 'race', r, 'lac') for n, r in RACES] + [
    ('washington', 'race_viper', 'tracks/usa/washington/route_0', 'vip'),
    ('detroit', 'touring', 'tracks/usa/detroit/route_0', 'lac'),
    ('okutama', 'touring', 'tracks/japan/okutama/route_0', 'lac'),
    ('haruna', 'illegal_touge', 'tracks/japan/haruna/route_1', 'lac'),
    ('derby', 'Demolition_D', 'tracks/usa/detroit/route_8', 'stk'),
]
FIELDS = ('fps main_ms fixed_ms render_ms gpu_ms g_shadow g_opaque g_transp g_post d_opaque d_alpha d_shadow d_transp '
          't_draws t_items vis casters ws_mb priv_mb').split()


def settings(root, video):
    here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    with open(os.path.join(here, 'android/app/src/main/assets/grid-import/settings.ini'), encoding='utf-8') as f:
        text = f.read().replace('\r\n', '\n').rstrip()
    return text + f'\n[game]\nroot = {root}\nextra_content = off\n[video]\nwindow = windowed\nresolution = 1200x540\nrender_height = 540\nrender_height_version = 2\n{video}[osd]\nfps = on\n'


def phone_folder(event, root, target):
    """Hard links to the base list's files and those of the event's choice."""
    lists = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'android/app/src/main/assets/grid-import')
    name, kind, route, car = event
    items = {'track:' + '/'.join(route.split('/')[1:3]), 'event:' + kind}
    with open(os.path.join(lists, 'import.txt'), encoding='utf-8') as f:
        files = {r[2] for r in (l.rstrip('\n').split('\t') for l in f) if len(r) == 3}
    with open(os.path.join(lists, 'content.txt'), encoding='utf-8') as f:
        rows = [l.rstrip('\n').split('\t') for l in f]
    for r in rows:
        if r[0] == 'event' and r[1] == kind and r[3] == 'all':
            items |= {'car:' + c for c in r[4].split(',')}
    files |= {r[2] for r in rows if len(r) == 4 and items & set(r[3].split(','))}
    shutil.rmtree(target, ignore_errors=True)
    # The list spells names as Windows found them; a Linux copy may differ in case.
    own = {}
    for folder, _, names in os.walk(root):
        for n in names:
            path = os.path.relpath(os.path.join(folder, n), root)
            own[path.lower()] = path
    for path in files:
        path = own[path.lower()]
        os.makedirs(os.path.dirname(os.path.join(target, path)), exist_ok=True)
        os.link(os.path.join(root, path), os.path.join(target, path))
    return target


def memory(pid):
    """Own and shared memory of a process in MB: (Pss now, peak resident)."""
    out = {}
    for name in ('smaps_rollup', 'status'):
        try:
            with open(f'/proc/{pid}/{name}') as f:
                for line in f:
                    m = re.match(r'(Pss|VmHWM):\s+(\d+) kB', line)
                    if m:
                        out[m[1]] = int(m[2]) / 1024
        except OSError:
            pass
    return out.get('Pss', 0), out.get('VmHWM', 0)


def card(pid):
    try:
        tree = ET.fromstring(subprocess.run(['nvidia-smi', '-q', '-x'], capture_output=True, text=True, timeout=20).stdout)
    except (OSError, ET.ParseError, subprocess.TimeoutExpired):
        return 0, 0
    clock = (tree.findtext('gpu/clocks/graphics_clock') or '0').split()[0]
    return sum(float(p.findtext('used_memory').split()[0]) for p in tree.iter('process_info')
               if p.findtext('pid') == str(pid) and p.findtext('used_memory')[:1].isdigit()), float(clock)


def game_pid(parent):
    """The game itself below strace."""
    try:
        with open(f'/proc/{parent}/task/{parent}/children') as f:
            kids = f.read().split()
        return int(kids[0]) if kids else parent
    except OSError:
        return parent


def run(event, a):
    name, kind, route, car = event
    work = os.path.abspath(os.path.join(a.out, name))
    os.makedirs(work, exist_ok=True)
    for old in ('event-menu.ini', 'settings.ini'):
        if os.path.exists(os.path.join(work, old)):
            os.remove(os.path.join(work, old))
    with open(os.path.join(work, 'settings.ini'), 'w') as f:
        f.write(settings(phone_folder(event, a.root, os.path.join(work, 'Grid')) if a.phone else os.path.abspath(a.root), ''.join(v + '\n' for v in a.video)))
    with open(os.path.join(work, 'event.ini'), 'w') as f:
        f.write(f'[event]\ntype = {kind}\nroute = {route}\ncar = {car}\nlaps = 3\nopponents = 11\ndirection = downhill\n')
    env = dict({'GRID_MOBILE_PRESET': '1'} | os.environ, GRID_COMPUTE_THREADS='6', GRID_MENU_AUTO=str(a.ticks),
               GRID_AUTOPILOT='1', GRID_SERIES_SEED='1')
    if a.shot:
        env['GRID_WINDOW_SHOT_TICKS'] = str(a.shot)
    trace, log = os.path.join(work, 'strace.txt'), os.path.join(work, 'log.txt')
    cmd = [os.path.abspath(a.exe), '--menu', '--data-dir', work]
    if a.files:
        cmd = ['strace', '-f', '--seccomp-bpf', '-qq', '-s', '512', '-e', 'trace=open,openat', '-o', trace] + cmd
    begin = time.time()
    with open(log, 'w') as f:
        p = subprocess.Popen(cmd, stdout=f, stderr=subprocess.STDOUT, env=env, start_new_session=True)
    peak = vram = pss = 0
    clocks = []
    done = went = False
    limit = begin + a.ticks * .016 * 3 + (240 if a.files else 120)
    try:
        while p.poll() is None and time.time() < limit:
            time.sleep(2)
            pid = game_pid(p.pid) if a.files else p.pid
            now, high = memory(pid)
            used, clock = card(pid)
            pss, peak, vram = now or pss, max(peak, high), max(vram, used)
            clocks.append(clock)
            with open(log, errors='replace') as f:
                text = f.read()
            went = 'event=go' in text and f'route={route}' in text
            if 'drive_script_complete' in text:
                done = True
                break
    finally:
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        p.wait()
    rows = {k: [] for k in FIELDS}
    with open(log, errors='replace') as f:
        lines = [l for l in f if l.startswith('frame_stats') and not re.search(r'sim_ticks_per_s=0\.0', l)]
    for line in lines[3:]:
        for k, v in re.findall(r'(\w+)=([0-9.]+)', line):
            if k in rows:
                rows[k].append(float(v))
    mid = {k: statistics.median(v) if v else 0 for k, v in rows.items()}
    if a.files:
        root = os.path.realpath(a.root) + '/'
        read = set()
        with open(trace, errors='replace') as f:
            for line in f:
                # An "<unfinished ...>" call has its result on another line: whether the file exists decides below.
                m = re.search(r'open(?:at)?\([^"]*"([^"]+)"', line)
                if m and 'O_DIRECTORY' not in line and os.path.realpath(m[1]).startswith(root):
                    read.add(os.path.realpath(m[1])[len(root):])
        os.remove(trace)
        with open(os.path.join(a.out, name + '.files'), 'w') as f:
            f.writelines(sorted(x + '\n' for x in read if os.path.isfile(root + x)))
    with open(log, errors='replace') as f:
        lost = [l for l in f if re.search(r'No such file|os error 2\b', l)]
    if a.phone and lost:
        print(f'  {name}: {len(lost)} missing-file lines, first: {lost[0].strip()[:300]}')
    if a.phone:
        shutil.rmtree(os.path.join(work, 'Grid'), ignore_errors=True)
    verdict = 'FAILED' if not (done and went) else 'missing-files' if a.phone and lost else 'ok'
    return [name, verdict, f'{time.time() - begin:.0f}', f'{pss:.0f}', f'{peak:.0f}', f'{vram:.0f}', f'{max(clocks, default=0):.0f}', str(len(lines))] + [f'{mid[k]:.2f}' for k in FIELDS]


def main():
    p = argparse.ArgumentParser()
    p.add_argument('exe'), p.add_argument('root'), p.add_argument('out')
    p.add_argument('--files', action='store_true')
    p.add_argument('--phone', action='store_true')
    p.add_argument('--ticks', type=int, default=1500)
    p.add_argument('--only', default='')
    p.add_argument('--shot', type=int, help='race tick of a picture, OUT_DIR/<name>/window-shot-tick-N.png')
    p.add_argument('--events')
    p.add_argument('--video', action='append', default=[], help='a [video] line of settings.ini, such as "look = baseline"')
    a = p.parse_args()
    events = EVENTS
    if a.events:
        with open(a.events) as f:
            events = [tuple(l.rstrip('\n').split('\t')) for l in f if l.strip() and l[0] != '#']
    os.makedirs(a.out, exist_ok=True)
    head = ['name', 'verdict', 'seconds', 'pss_mb', 'peak_mb', 'card_mb', 'card_mhz', 'windows'] + FIELDS
    bad = 0
    with open(os.path.join(a.out, 'files-runs.tsv' if a.files else 'results.tsv'), 'a') as out:
        print('\t'.join(head), file=out)
        print(' '.join(head))
        for event in events:
            if a.only and not re.fullmatch(a.only, event[0]):
                continue
            row = run(event, a)
            bad += row[1] != 'ok'
            print('\t'.join(row), file=out, flush=True)
            print(' '.join(row), flush=True)
    sys.exit(bad > 0)


main()
