#!/usr/bin/env python3
"""Status page of a Linux development server: CPU, GPU, memory, disk and, if wanted, its jobs and queues.

Read only, standard library only, any CPU and NVIDIA, AMD or Intel graphics (docs/DEV_DASHBOARD.md).
The page listens on 127.0.0.1 alone; reach it through an ssh tunnel:

    python3 dev_dashboard.py [--config ~/.config/dev-dashboard.json] [--port 8765]
    ssh -N -L 8765:127.0.0.1:8765 my-server        # then open http://127.0.0.1:8765

`--once` prints the state as JSON after two samples and ends.
"""
import argparse, collections, datetime, glob, json, os, re, shutil, subprocess, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
RANGES = [('3h', 3), ('6h', 6), ('12h', 12), ('24h', 24), ('2d', 48), ('4d', 96), ('8d', 192), ('16d', 384), ('max', 0)]
SAMPLE = 10             # seconds between two points
RAW_HOURS = 96          # every point is kept this long, the means below for ever
BUCKET = 600            # seconds of one mean in the long history
POINTS = 360            # points of a chart
ROWS = 1000             # most finished jobs in one answer
DEFAULTS = {
    'title': 'Dev server',
    'port': 8765,
    'state_dir': '~/.local/share/dev-dashboard',
    'sysroot': '',               # tests read a made-up /proc and /sys from here
    'gpu': 'auto',               # auto, nvidia, amd, intel or none
    'reconnect_hint': 'If this stays for a minute, open the ssh tunnel again.',
    'cost': None,                # {"since": "2026-01-31 12:00", "per_hour": 0.5, "currency": "$"}
    'core_notes': {},            # {"performance": "text", "efficiency": "text"} beside the charts
    'background': None,          # {"cgroup": "/sys/fs/cgroup/idle.slice", "cores": "all"}
    'jobs_dir': '',              # one job per ID: ID.sh, ID.pid, ID.log, ID.rc (docs/DEV_DASHBOARD.md)
    'locks_dir': '',             # queue slots: NAME.by and wait.*
    'topics': [],                # [["prefix of the job's ID", "name"], ...]
    'projects': [],              # [{"dir": "~/projects", "prefix": "Port: "}]: folder names that are topics
    'purposes': [[r'cargo (t|td|test|nextest)\b|\bpytest\b|\bctest\b|\bgo test\b|npm (run )?test', 'tests'],
                 [r'clippy|\blint\b', 'lint'], [r'cargo build|\bmake\b|\bninja\b|cmake|go build|npm run build', 'build']],
    'lock_purposes': [],         # as purposes, for a slot that belongs to no job
    'hide_locks': '',            # such slots whose command matches are left out
    'job_kinds': [],             # [["regex on the command", "kind"]] for a running job without a slot
    'kinds': {'build': 'build slot', 'gpu': 'GPU', 'exclusive': 'whole machine', 'none': 'no queue'},
    'unpaused_kinds': ['exclusive'],
    'results': {'0': ['ok', 'ok'], '124': ['bad', 'timed out'], '143': ['dim', 'stopped']},
    'more_queues': [],           # other queues on the same machine, only listed (docs/DEV_DASHBOARD.md)
    'soak': None,                # {"title", "log", "text", "pass": regex, "fail": regex with (what)(why), "ignore": [why]}
}
UNKNOWN = 'session script'
C = dict(DEFAULTS)


def home(path): return os.path.expanduser(path.replace('$HOME', '~', 1)) if path else ''


def read(path, size=None):
    try:
        with open(path, encoding='utf-8', errors='replace') as f: return f.read(size) if size else f.read()
    except OSError: return ''


def tail(path, size=6000):
    try:
        with open(path, 'rb') as f:
            f.seek(0, 2); end = f.tell(); f.seek(max(0, end - size))
            return f.read().decode('utf-8', 'replace').replace('\r', '\n')
    except OSError: return ''


def sysread(path): return read(C['sysroot'] + path).strip()
def sysglob(path): return sorted(p[len(C['sysroot']):].replace('\\', '/') for p in glob.glob(C['sysroot'] + path))


def number(text):
    try: return float(text)
    except (TypeError, ValueError): return None


# ---- processor, memory ----

def cpu_list(text): return {c for a, b in re.findall(r'(\d+)(?:-(\d+))?', text) for c in range(int(a), int(b or a) + 1)}


def core_groups():
    """(performance cores, efficiency cores); the second set is empty when all cores are alike."""
    fast, slow = cpu_list(sysread('/sys/devices/cpu_core/cpus')), cpu_list(sysread('/sys/devices/cpu_atom/cpus'))
    if fast and slow: return fast, slow                                    # Intel hybrid
    power = {}
    for p in sysglob('/sys/devices/system/cpu/cpu[0-9]*/cpu_capacity'):    # ARM big.LITTLE
        power[int(re.search(r'cpu(\d+)/', p)[1])] = number(sysread(p)) or 0
    if len(set(power.values())) > 1:
        top = max(power.values()); return {c for c, v in power.items() if v == top}, {c for c, v in power.items() if v < top}
    return {int(c) for c in re.findall(r'^cpu(\d+) ', sysread('/proc/stat'), re.M)}, set()


def cpu_ticks(fast):
    """[all, idle] ticks of the whole CPU, the performance cores and the efficiency cores."""
    r = [[0, 0], [0, 0], [0, 0]]
    for l in sysread('/proc/stat').splitlines():
        m = re.match(r'cpu(\d*) +(.*)', l)
        if not m: break
        a = [int(x) for x in m[2].split()[:8]]; g = r[0] if not m[1] else r[1] if int(m[1]) in fast else r[2]
        g[0] += sum(a); g[1] += a[3] + a[4]
    return r


def cpu_temp():
    """[temperature, critical temperature or None] of the hottest CPU package, or None."""
    found = []
    for h in sysglob('/sys/class/hwmon/hwmon*'):
        name = sysread(h + '/name')
        if name not in ('coretemp', 'k10temp', 'zenpower', 'cpu_thermal', 'soc_thermal'): continue
        inputs = {p: sysread(p[:-5] + 'label') for p in sysglob(h + '/temp*_input')}
        best = [p for p, l in inputs.items() if l.startswith(('Package', 'Tdie'))] or [p for p, l in inputs.items() if l == 'Tctl'] or list(inputs)[:1]
        for p in best:
            t, crit = number(sysread(p)), number(sysread(p[:-5] + 'crit'))
            if t: found.append([t / 1000, crit / 1000 if crit else None])
    for z in [] if found else sysglob('/sys/class/thermal/thermal_zone*'):
        t = number(sysread(z + '/temp'))
        if t and re.match(r'x86_pkg_temp|cpu', sysread(z + '/type')): found.append([t / 1000, None])
    return max(found, key=lambda x: x[0]) if found else None


def memory():
    """(used, total) in GiB."""
    m = {k: int(v) for k, v in re.findall(r'(\w+):\s+(\d+)', sysread('/proc/meminfo'))}; total = m.get('MemTotal', 0)
    return (total - m.get('MemAvailable', total)) / 1048576, total / 1048576


# ---- graphics ----

cards = {}   # name: dict(t, util, power, temp, mem, total); a missing value is None


def cards_of(vendor):
    return [c for c in sysglob('/sys/class/drm/card*') if re.fullmatch(r'card\d+', os.path.basename(c)) and sysread(c + '/device/vendor') == vendor]


def gpu_kind():
    if C['gpu'] != 'auto': return C['gpu']
    if not C['sysroot'] and shutil.which('nvidia-smi'): return 'nvidia'
    return 'amd' if cards_of('0x1002') else 'intel' if cards_of('0x8086') else 'none'


def nvidia_line(line):
    v = [number(x.strip()) for x in line.split(',')]
    if len(v) == 6 and v[0] is not None:
        gib = lambda x: x / 1024 if x is not None else None
        cards[f'nvidia{v[0]:.0f}'] = dict(t=time.time(), util=v[1], power=v[2], temp=v[3], mem=gib(v[4]), total=gib(v[5]))


def scaled(path, by):
    x = number(sysread(path)); return None if x is None else x / by


def amd_sample():
    for c in cards_of('0x1002'):
        d = c + '/device'; h = (sysglob(d + '/hwmon/hwmon*') or [''])[0]; power = scaled(h + '/power1_average', 1e6)
        cards[c] = dict(t=time.time(), util=number(sysread(d + '/gpu_busy_percent')), power=scaled(h + '/power1_input', 1e6) if power is None else power,
                        temp=scaled(h + '/temp1_input', 1e3), mem=scaled(d + '/mem_info_vram_used', 2 ** 30), total=scaled(d + '/mem_info_vram_total', 2 ** 30))


intel_last = {}


def intel_sample(now=None):
    """Intel's drivers publish how long the GPU slept. The rest is the time it was awake, an upper bound of the load."""
    now = now or time.time()
    for c in cards_of('0x8086'):
        files = sysglob(c + '/gt/gt*/rc6_residency_ms') or sysglob(c + '/device/tile*/gt*/gtidle/idle_residency_ms') or sysglob(c + '/power/rc6_residency_ms')
        slept = [x for x in (number(sysread(p)) for p in files) if x is not None]; h = (sysglob(c + '/device/hwmon/hwmon*') or [''])[0]
        energy, old = scaled(h + '/energy1_input', 1e6), intel_last.get(c); intel_last[c] = (now, slept, energy)
        if not old or now <= old[0] or len(old[1]) != len(slept): continue
        span = now - old[0]; awake = [100 - (b - a) / span / 10 for a, b in zip(old[1], slept)]
        cards[c] = dict(t=now, util=min(100, max(0, max(awake))) if awake else None, power=(energy - old[2]) / span if energy is not None and old[2] is not None else None,
                        temp=scaled(h + '/temp2_input', 1e3) or scaled(h + '/temp1_input', 1e3), mem=None, total=None)


def gpu_loop():
    kind = gpu_kind()
    while kind == 'nvidia':
        p = subprocess.Popen(['nvidia-smi', '--query-gpu=index,utilization.gpu,power.draw,temperature.gpu,memory.used,memory.total', '--format=csv,noheader,nounits', '-l', '5'], stdout=subprocess.PIPE, text=True)
        for line in p.stdout: nvidia_line(line)
        time.sleep(10)
    while kind in ('amd', 'intel'):
        amd_sample() if kind == 'amd' else intel_sample(); time.sleep(5)


def gpu_now():
    """All cards as one: mean load, summed power and memory, highest temperature. None without a card."""
    live = [g for g in list(cards.values()) if time.time() - g['t'] < 40]
    if not live: return None
    of = lambda key: [g[key] for g in live if g[key] is not None]
    return dict(count=len(live), util=sum(of('util')) / len(of('util')) if of('util') else None, power=sum(of('power')) if of('power') else None,
                temp=max(of('temp'), default=None), mem=sum(of('mem')) if of('mem') else None, total=sum(of('total')) if of('total') else None)


# ---- history ----
# A point: time, CPU, CPU without background work, GPU, performance cores, those without background work,
# efficiency cores, memory (all but the time in percent, None where unknown).

COLS = 8
raw = collections.deque(maxlen=RAW_HOURS * 3600 // SAMPLE)
old = []            # means of BUCKET seconds since the first day


def hist_file(name): return os.path.join(home(C['state_dir']), name)


def parse(line):
    a = line.split(); a += ['None'] * (COLS - len(a)); return (int(a[0]), *[None if x == 'None' else float(x) for x in a[1:COLS]])


def rows(path):
    out = []
    for l in read(path).splitlines():
        try: out.append(parse(l))
        except (ValueError, IndexError): pass
    return out


def line(point): return ' '.join(map(str, point)) + '\n'


def mean(v):
    v = [x for x in v if x is not None]; return round(sum(v) / len(v), 1) if v else None


def means(points, step):
    """Points averaged over `step` seconds, stamped with the middle of the step; an empty step stays a gap."""
    groups = {}
    for x in points: groups.setdefault(int(x[0] // step), []).append(x)
    return [(round(k * step + step / 2), *[mean([y[i] for y in v]) for i in range(1, COLS)]) for k, v in sorted(groups.items())]


def store_means(points, now):
    """Adds the finished buckets that the long history does not hold yet."""
    last = old[-1][0] if old else 0
    new = [m for m in means([p for p in points if p[0] > last + BUCKET / 2], BUCKET) if m[0] + BUCKET / 2 <= now]
    if new:
        old.extend(new)
        with open(hist_file('history-means'), 'a') as f: f.writelines(map(line, new))


def trim():
    with open(hist_file('history.new'), 'w') as f: f.writelines(map(line, list(raw)))
    os.replace(hist_file('history.new'), hist_file('history'))


def load_history(now=None):
    os.makedirs(home(C['state_dir']), exist_ok=True)
    old[:] = rows(hist_file('history-means')); points = rows(hist_file('history'))
    store_means(points, now or time.time())       # before the oldest points are dropped
    raw.clear(); raw.extend(points); trim()


def first_time(): return min([x[0][0] for x in (old, raw) if x], default=time.time())


def window(hours, now=None):
    """The last hours as at most POINTS means."""
    now = now or time.time(); points = list(raw)
    if hours > RAW_HOURS: points = old + [p for p in points if not old or p[0] > old[-1][0] + BUCKET / 2]
    return means([p for p in points if p[0] >= now - hours * 3600], max(SAMPLE, hours * 3600 / POINTS))


def background_time():
    m = re.search(r'usage_usec (\d+)', sysread(C['background']['cgroup'] + '/cpu.stat')) if C['background'] else None
    return int(m[1]) if m else 0


def sampler():
    fast, slow = core_groups(); count = max(1, len(fast) + len(slow))
    share = len(fast) if (C['background'] or {}).get('cores') == 'performance' else count
    c0, b0, t0, written = cpu_ticks(fast), background_time(), time.time(), 0
    while True:
        time.sleep(SAMPLE); c, b, t = cpu_ticks(fast), background_time(), time.time()
        total, p, e = [100 * (1 - (y[1] - x[1]) / max(1, y[0] - x[0])) for x, y in zip(c0, c)]
        back = (b - b0) / 1e6 / (t - t0) * 100; used, size = memory(); g = gpu_now()
        point = (round(t), total, max(0, total - back / count), g and g['util'], p, max(0, p - back / share), e if slow else None, 100 * used / size if size else None)
        raw.append((point[0], *[None if x is None else round(x, 1) for x in point[1:]])); store_means(list(raw)[-2 * BUCKET // SAMPLE:], t)
        with open(hist_file('history'), 'a') as f: f.write(line(raw[-1]))
        c0, b0, t0, written = c, b, t, written + 1
        if written % 8640 == 0: trim()


# ---- jobs and queues ----

ended, labels = {}, {}


def topic(name):
    for p in C['projects']:
        if name and os.path.isdir(os.path.join(home(p['dir']), name)): return p.get('prefix', '') + name
    return next((t for k, t in C['topics'] if name.startswith(k)), name)


def purpose(cmd, table='purposes'): return next((t for pat, t in C[table] if re.search(pat, cmd, re.I)), UNKNOWN)


def job_label(job, cmd):
    """The job's purpose; for a bare `bash some/script.sh` also from that script and those it calls."""
    t = purpose(cmd); d = re.search(r'^cd "([^"]+)"', read(job + '.run'), re.M); d = home(d[1]) if d else ''
    seen, todo = set(), re.findall(r'[\w./~$-]+\.(?:sh|py)\b', cmd)
    while t == UNKNOWN and todo and len(seen) < 6:
        f = os.path.join(d, home(todo.pop(0)))
        if f in seen: continue
        seen.add(f); body = '\n'.join(l for l in read(f, 20000).splitlines() if not l.lstrip().startswith('#'))
        if body: t = purpose(body); todo += re.findall(r'(?:bash|python3|py) (?:-I )?([\w./~$-]+\.(?:sh|py))\b', body)
    return t


def alive(pid):
    try: os.kill(int(pid), 0); return read(f'/proc/{int(pid)}/stat').split(')')[-1].split()[0] != 'Z'
    except (OSError, ValueError, IndexError): return False


def slot(path):
    """A slot file: `PID kind since HH:MM:SS limit 60m folder :: command`."""
    m = re.match(r'(\d+) (\w+) since (\d\d):(\d\d):(\d\d) limit ([\d.]+)m (\S+) :: (.*)', read(path, 600).strip())
    if not m or not alive(m[1]): return None
    n = time.localtime(); t = time.mktime((n.tm_year, n.tm_mon, n.tm_mday, int(m[3]), int(m[4]), int(m[5]), 0, 0, -1))
    return dict(pid=m[1], kind=m[2], start=t if t <= time.time() + 5 else t - 86400, limit=float(m[6]), dir=m[7], cmd=m[8])


def last_line(path):
    for l in reversed(tail(path, 3000).splitlines()):
        l = re.sub(r'\x1b\[[0-9;]*m', '', l).strip()
        if l: return l[:220]
    return ''


def minutes(text):
    m = re.search(r'\btimeout (?:-\S+ (?:\d\S* )?)*([\d.]+)([smh]?) ', text)
    return float(m[1]) * {'s': 1 / 60, '': 1 / 60, 'm': 1, 'h': 60}[m[2]] if m else None


def jobs():
    """(running, waiting, whether a job has the whole machine). Finished jobs go to `ended`."""
    folder, locks = home(C['jobs_dir']), home(C['locks_dir']); held, waits, run, wait, seen = {}, {}, [], [], set()
    if locks:
        for path in sorted(glob.glob(locks + '/*.by')) + glob.glob(locks + '/wait.*'):
            x = slot(path)
            if x: (waits if os.path.basename(path).startswith('wait.') else held).setdefault(x['pid'], x)
    for path in glob.glob(folder + '/*.pid') if folder else []:
        name = os.path.basename(path)[:-4]; job = path[:-4]
        if name in ended: continue
        try: began = os.path.getmtime(job + '.sh' if os.path.exists(job + '.sh') else path)
        except OSError: continue
        cmd = read(job + '.sh', 3000).strip()
        if name not in labels: labels[name] = job_label(job, cmd)
        e = dict(id=name, topic=topic(name), what=labels[name], cmd=cmd[-400:], t=began)
        if os.path.exists(job + '.rc'): ended[name] = dict(e, end=os.path.getmtime(job + '.rc'), rc=read(job + '.rc').strip())
        elif alive(read(path).strip()):
            h = next((x for x in held.values() if name in x['cmd']), None); w = next((x for x in waits.values() if name in x['cmd']), None)
            if w and not h: seen.add(w['pid']); wait.append(dict(e, kind=w['kind'], start=w['start'])); continue
            if h: seen.add(h['pid'])
            kind = h['kind'] if h else next((k for pat, k in C['job_kinds'] if re.search(pat, cmd)), 'none')
            run.append(dict(e, kind=kind, start=h['start'] if h else began, limit=h['limit'] if h else minutes(read(job + '.run')), last=last_line(job + '.log')))
    for group, out in ((held, run), (waits, wait)):      # a slot taken inside a job or by hand
        for x in group.values():
            if x['pid'] in seen or (folder and folder + '/' in x['cmd']) or (C['hide_locks'] and re.search(C['hide_locks'], x['cmd'])): continue
            t = purpose(x['cmd'], 'lock_purposes')
            out.append(dict(id='', topic=topic(x['dir']), what=t if t != UNKNOWN else purpose(x['cmd']) + ' (step of a job)', cmd=x['cmd'][-400:], kind=x['kind'], start=x['start'], limit=x['limit'], last=''))
    by = lambda x: x['start']; return sorted(run, key=by), sorted(wait, key=by), any(x['kind'] == 'exclusive' for x in held.values())


def more_queue(q):
    """Another queue's jobs: ID.pid without ID.rc, whose log says at its start for what the job waits or what it holds."""
    folder, run, wait = home(q['jobs_dir']), [], []
    try: names = set(os.listdir(folder))
    except OSError: names = set()
    for name in sorted(n[:-4] for n in names if n.endswith('.pid') and n[:-4] + '.rc' not in names):
        path = os.path.join(folder, name)
        if not alive(read(path + '.pid').strip()): continue
        text = read(path + '.log', 6000); w, r = [list(re.finditer(q[k], text, re.M)) for k in ('waiting', 'running')]
        m = max(w[-1:] + r[-1:], key=lambda x: x.start(), default=None)
        if not m: continue
        try: start = datetime.datetime.fromisoformat(m[2]).timestamp()
        except ValueError: continue
        what = next((t for k, t in q.get('topics', []) if name.startswith(k)), '')
        (run if r and m is r[-1] else wait).append(dict(job=name, topic=what, kind=m[1], start=start))
    by = lambda x: x['start']; return dict(title=q['title'], run=sorted(run, key=by), wait=sorted(wait, key=by))


def finished(since, everything, limit):
    """The rows of the table and its counts. Without `everything`, short jobs and those without a clear purpose are only counted."""
    late = sorted((x for x in list(ended.values()) if x['end'] >= since), key=lambda x: -x['end'])
    show = late if everything else [x for x in late if x['what'] != UNKNOWN and x['end'] - x['t'] >= 60]; bad = collections.Counter()
    for x in show:
        word = C['results'].get(x['rc'], ['bad', 'failed'])[1]
        if x['rc'] != '0' and word in ('failed', 'timed out', 'stopped'): bad[word] += 1
    return dict(rows=show[:limit], count=len(show), hidden=len(late) - len(show), bad=bad)


def soak():
    s = C['soak']
    if not s: return None
    log = read(home(s['log'])); fails = [f for f in re.findall(s['fail'], log, re.M) if f[1] not in s.get('ignore', [])]
    return dict(title=s.get('title', 'Soak test'), text=s.get('text', ''), ok=len(re.findall(s['pass'], log, re.M)), bad=len(fails), fails=[f'{a}: {b}' for a, b in fails[-8:]])


def cost(now):
    if not C['cost']: return None
    since = time.mktime(time.strptime(C['cost']['since'], '%Y-%m-%d %H:%M')); rate = C['cost']['per_hour']
    return dict(sum=(now - since) / 3600 * rate, rate=rate, currency=C['cost'].get('currency', '$'))


def state(name='6h', everything=False, limit=25):
    now, first = time.time(), first_time(); hours = dict(RANGES).get(name, 6); whole = not hours; hours = hours or max(1, (now - first) / 3600)
    disk = shutil.disk_usage('/'); run, wait, exclusive = jobs(); last = raw[-1] if raw else None
    return dict(now=now, range=name, hours=hours, first=first, up=number((sysread('/proc/uptime').split() or ['0'])[0]), age=now - last[0] if last else 0,
                cpu=last and dict(all=last[1], fast=last[4], slow=last[6]), temp=cpu_temp(), gpu=gpu_now(), mem=memory(), disk=[disk.used / 1e9, disk.total / 1e9],
                cost=cost(now), hist=window(hours, now), exclusive=exclusive, run=run, wait=wait, done=finished(0 if whole else now - hours * 3600, everything, limit), more=[more_queue(q) for q in C['more_queues']], soak=soak())


# ---- web ----

def page():
    ui = dict(title=C['title'], ranges=[r for r, _ in RANGES], hint=C['reconnect_hint'], kinds=C['kinds'], unpaused=C['unpaused_kinds'], results=C['results'],
              notes=C['core_notes'], hybrid=bool(core_groups()[1]), background=bool(C['background']), gpu=gpu_kind(), jobs=bool(C['jobs_dir'] or C['locks_dir'] or C['more_queues']))
    return read(os.path.join(HERE, 'dev_dashboard.html')).replace('/*UI*/null', json.dumps(ui, ensure_ascii=False).replace('<', '\\u003c'))


cache, cache_lock = {}, threading.Lock()


class Web(BaseHTTPRequestHandler):
    def send(self, body, kind, code=200):
        self.send_response(code); self.send_header('Content-Type', kind + '; charset=utf-8'); self.send_header('Cache-Control', 'no-store')
        self.send_header('Content-Length', str(len(body))); self.end_headers(); self.wfile.write(body)

    def do_GET(self):
        if self.headers.get('Host', '').split(':')[0] not in ('127.0.0.1', 'localhost'): return self.send(b'no', 'text/plain', 403)
        path, _, q = self.path.partition('?')
        if path == '/': return self.send(page().encode(), 'text/html')
        m = re.fullmatch(r'r=(\w+)&all=([01])&n=(\d+)', q)
        if path == '/state' and m:
            key = (m[1] if m[1] in dict(RANGES) else '6h', m[2] == '1', min(ROWS, int(m[3])))
            with cache_lock:
                if time.time() - cache.get(key, (0,))[0] > 2:
                    if len(cache) > 50: cache.clear()
                    cache[key] = (time.time(), json.dumps(state(*key), ensure_ascii=False).encode())
                body = cache[key][1]
            return self.send(body, 'application/json')
        if path == '/output' and C['jobs_dir'] and re.fullmatch(r'id=[A-Za-z0-9_-][A-Za-z0-9._-]*', q):
            return self.send(re.sub(r'\x1b\[[0-9;]*m', '', tail(os.path.join(home(C['jobs_dir']), q[3:] + '.log'), 16000)).encode(), 'text/plain')
        self.send(b'not found', 'text/plain', 404)

    def log_message(self, *a): pass


def keep(f):
    while True:
        try: f(); return
        except Exception as e: print(f'{f.__name__}: {e!r}', flush=True); time.sleep(5)


def main():
    a = argparse.ArgumentParser(description=__doc__.splitlines()[0]); a.add_argument('--config', default='~/.config/dev-dashboard.json')
    a.add_argument('--port', type=int); a.add_argument('--once', action='store_true', help='print the state as JSON and end'); a = a.parse_args()
    if not sys.platform.startswith('linux'): sys.exit('dev_dashboard: reads /proc and /sys, so it runs on Linux only')
    text = read(home(a.config)); own = json.loads(text) if text else {}; unknown = set(own) - set(DEFAULTS)
    if unknown: sys.exit(f'dev_dashboard: unknown settings in {a.config}: {", ".join(sorted(unknown))}')
    C.update(own); load_history()
    for f in (sampler, gpu_loop): threading.Thread(target=keep, args=(f,), daemon=True).start()
    if a.once: time.sleep(2 * SAMPLE + 2); print(json.dumps(state(), ensure_ascii=False, indent=1)); return
    ThreadingHTTPServer(('127.0.0.1', a.port or C['port']), Web).serve_forever()


if __name__ == '__main__': main()
