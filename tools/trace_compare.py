"""Compare frame-trace logs (frame_stats windows) side by side: FPS, frame-time percentiles, dips by cause, refresh pacing, dynamic resolution, countdown, loading stalls and frame_hitch lines. Usage: py -I tools/trace_compare.py LOG... (one verdict table, then per-log details)."""
import re, sys, statistics as st
from collections import Counter

NUM = re.compile(r'(\w+)=(-?[0-9.]+)(?=\s|$)')
RW = 'tot meshes views acq queue sort prep bind enc submit present clean'.split()
CAUSE = {'acq': 'drawable wait', 'prep': 'render prepare', 'enc': 'render encode', 'meshes': 'mesh extract',
         'submit': 'submit', 'present': 'present', 'queue': 'render queue', 'clean': 'cleanup'}


def pct(hist, p):
    """Lower bin edge of the p-quantile of an ft_hist list [(edge, count)]."""
    tot = sum(c for _, c in hist)
    acc = 0
    for b, c in sorted(hist):
        acc += c
        if acc >= p * tot:
            return b
    return float('nan')


def share(hist, ms):
    tot = sum(c for _, c in hist)
    return 100 * sum(c for b, c in hist if b >= ms) / max(1, tot)


def parse(path):
    wins, ev, phase = [], [], 'load'
    for i, l in enumerate(open(path, encoding='utf-8', errors='replace')):
        l = l.rstrip('\n')
        k = l.split(' ', 1)[0]
        if k == 'screen_transition' and 'reason=race_start' in l:
            phase = 'count'
        elif 'remaining=GO' in l:
            phase = 'race'
        elif k == 'drive_script_complete':
            phase = 'end'
        if k == 'frame_stats':
            d = {a: float(b) for a, b in NUM.findall(l)}
            m = re.search(r'ft_hist=(\S+)', l)
            d['hist'] = [(float(a), int(b)) for a, b in (x.split(':') for x in m.group(1).split(','))] if m else []
            m = re.search(r'rworst=(\S+)', l)
            d['rw'] = dict(zip(RW, (float(x) for x in m.group(1).split('/')))) if m else {}
            m = re.search(r'pace_hz=(\S+)', l)
            d['pace'] = m.group(1) if m else '-'
            m = re.search(r' render=\d+x(\d+)', l)
            d['rows'] = int(m.group(1)) if m else 0
            d['phase'], d['n'], d['line'] = phase, len(wins), i
            wins.append(d)
        elif k in ('refresh_pace', 'render_dynamic', 'pipeline_new', 'transform_burst', 'fixed_tick_slow', 'asset_churn', 'frame_hitch'):
            ev.append((i, phase, k, l))
    return wins, ev


def cause(w):
    """The stage that held the window's worst frame."""
    mx, rw = w.get('max_ms', 0), w['rw']
    if w.get('fixed_max_ms', 0) >= 0.5 * mx:
        return 'main fixed update'
    stage = max(CAUSE, key=lambda s: rw.get(s, 0)) if rw else None
    if not stage or rw.get('tot', 0) < 0.5 * mx or rw.get(stage, 0) < 0.4 * rw.get('tot', 1):
        return 'main/outside'
    return CAUSE[stage]


def summary(path):
    wins, ev = parse(path)
    name = re.sub(r'^drig-trace-|\.log$', '', path.replace('\\', '/').split('/')[-1])
    race = [w for w in wins if w['phase'] == 'race']
    after6 = [w for w in wins if w['n'] >= 6]
    hist_all = [x for w in after6 for x in w['hist']]
    hist_race = [x for w in race for x in w['hist']]
    s = {'name': name, 'windows': len(wins), 'race_windows': len(race)}
    if not race:
        return s
    s['med_fps_all'] = st.median(w['fps'] for w in wins)
    s['med_fps'] = st.median(w['fps'] for w in race)
    s['p10_fps'] = sorted(w['fps'] for w in race)[len(race) // 10]
    s['min_fps'] = min(w['fps'] for w in race)
    for p in (0.5, 0.9, 0.99, 0.999):
        s[f'p{p * 100:g}'] = pct(hist_race, p)
    s['ge20_all'] = share(hist_all, 20)
    s['ge20'], s['ge33'], s['ge50'] = share(hist_race, 20), share(hist_race, 33.3), share(hist_race, 50)
    s['max_after6'] = max(w.get('max_ms', 0) for w in after6 if w['phase'] in ('count', 'race'))
    s['gpu'] = st.median(w['gpu_ms'] for w in race if 'gpu_ms' in w) if any('gpu_ms' in w for w in race) else float('nan')
    for k in ('main_ms', 'render_ms', 'acquire'):
        s[k] = st.median(w.get(k, 0) for w in race)
    dips = [w for w in race if w['fps'] < 55 or w.get('max_ms', 0) >= 50]
    s['dips'] = len(dips)
    s['dip_causes'] = Counter(cause(w) for w in race if w.get('max_ms', 0) >= 33.3)
    s['pace'] = Counter(w['pace'] for w in race)
    s['drops'] = [(p, re.search(r'mean_ms=(\S+)', l).group(1), re.search(r'work_p90_ms=(\S+)', l).group(1))
                  for i, p, k, l in ev if k == 'refresh_pace' and 'pace_hz=vsync' in l and 'mean_ms' in l]
    s['anchors'] = sum(int(re.search(r'anchors=(\d+)', l).group(1)) for i, p, k, l in ev if k == 'refresh_pace' and 'anchors=' in l)
    moves = [(p, re.search(r'reason=(\S+)', l).group(1), int(re.search(r' rows=(\d+)', l).group(1)))
             for i, p, k, l in ev if k == 'render_dynamic' and ' rows=' in l and 'reason=' in l]
    s['moves'] = Counter((p, r) for p, r, _ in moves)
    rows = [w['rows'] for w in race if w['rows']]
    s['rows'] = (min(rows), st.median(rows), max(rows)) if rows else (0, 0, 0)
    s['at_ceiling'] = 100 * sum(r >= max(rows) for r in rows) / max(1, len(rows))
    count = [w for w in wins if w['phase'] == 'count']
    s['count'] = (len(count), st.median(w['fps'] for w in count) if count else 0,
                  st.median(w['avg_ms'] for w in count) if count else 0,
                  st.median(w.get('acquire', 0) for w in count) if count else 0,
                  sorted({w['rows'] for w in count}), sorted({w['pace'] for w in count}))
    load = [w for w in wins if w['phase'] == 'load']
    big = [w.get('max_ms', 0) for w in load if w.get('max_ms', 0) >= 1000]
    s['load'] = (sum(w.get('avg_ms', 0) * w.get('frames', 0) for w in load) / 1000, len(big), max(big) if big else 0)
    s['pipes'] = Counter(p for i, p, k, l in ev if k == 'pipeline_new')
    s['slow_ticks'] = sum(1 for i, p, k, l in ev if k == 'fixed_tick_slow' and p == 'race')
    s['bursts8'] = sum(1 for i, p, k, l in ev if k == 'transform_burst' and p == 'race' and float(re.search(r'ms=(\S+)', l).group(1)) >= 8)
    s['top'] = sorted(race, key=lambda w: -w.get('max_ms', 0))[:5]
    hitches = [(p, dict(NUM.findall(l))) for i, p, k, l in ev if k == 'frame_hitch']
    s['hitches'] = Counter(p for p, _ in hitches)
    s['hitch_top'] = sorted(hitches, key=lambda h: -float(h[1].get('ms', 0)))[:5]
    return s


def main():
    S = []
    for p in sys.argv[1:]:
        s = summary(p)
        if s['race_windows']:
            S.append(s)
        else:
            print(f"{s['name']}: no race windows ({s['windows']} windows in all), skipped")
    if not S:
        return
    rows = [('race windows', 'race_windows', '{:.0f}'), ('median FPS (race)', 'med_fps', '{:.1f}'),
            ('median FPS (all windows)', 'med_fps_all', '{:.1f}'), ('p10 / min window FPS', None, None),
            ('frame p50/p90/p99/p99.9 ms (bin)', None, None), ('frames >=20 ms % (race)', 'ge20', '{:.2f}'),
            ('frames >=20 ms % (after 6 s)', 'ge20_all', '{:.2f}'), ('frames >=33 / >=50 ms %', None, None),
            ('max frame after 6 s ms', 'max_after6', '{:.1f}'), ('dip windows (<55 FPS or >=50 ms)', 'dips', '{:.0f}'),
            ('median main / render / acquire / GPU ms', None, None)]
    w = max(len(s['name']) for s in S) + 2
    print('metric'.ljust(40) + ''.join(s['name'][:w - 2].ljust(w) for s in S))
    for label, key, fmt in rows:
        if key:
            vals = [fmt.format(s[key]) for s in S]
        elif label.startswith('p10'):
            vals = [f"{s['p10_fps']:.0f} / {s['min_fps']:.0f}" for s in S]
        elif label.startswith('frame p50'):
            vals = [f"{s['p50']:g}/{s['p90']:g}/{s['p99']:g}/{s['p99.9']:g}" for s in S]
        elif label.startswith('frames >=33'):
            vals = [f"{s['ge33']:.2f} / {s['ge50']:.2f}" for s in S]
        else:
            vals = [f"{s['main_ms']:.1f}/{s['render_ms']:.1f}/{s['acquire']:.2f}/{s['gpu']:.1f}" for s in S]
        print(label.ljust(40) + ''.join(v.ljust(w) for v in vals))
    for s in S:
        print(f"\n== {s['name']}")
        print(f"  pace (race windows): {dict(s['pace'])}; anchors {s['anchors']}; drops to vsync (phase, mean_ms, work_p90_ms): {s['drops']}")
        print(f"  dynres moves (phase, reason): {dict(s['moves'])}; race rows min/median/max {s['rows']}, at the race maximum {s['at_ceiling']:.0f} %")
        n, fps, avg, acq, crow, cpace = s['count']
        print(f"  countdown: {n} windows, median FPS {fps:.1f}, avg {avg:.2f} ms, acquire {acq:.2f} ms, rows {crow}, pace {cpace}")
        print(f"  loading: {s['load'][0]:.1f} s of frames before the countdown, frames >=1 s: {s['load'][1]}, longest {s['load'][2]:.0f} ms; pipelines built by phase {dict(s['pipes'])}")
        print(f"  spike causes (race windows with a frame >=33 ms): {dict(s['dip_causes'])}; fixed_tick_slow {s['slow_ticks']}, transform_burst >=8 ms {s['bursts8']}")
        if s['hitches']:
            print(f"  frame_hitch lines by phase: {dict(s['hitches'])}; slowest (CPU far below wall time = waited or descheduled):")
            for p, h in s['hitch_top']:
                print('   ' + p + ' ' + ' '.join(f'{k}={h[k]}' for k in ('ms', 'main', 'main_cpu', 'fixed', 'r_ms', 'r_cpu', 'cpu_load', 'faults', 'major', 'ivcsw', 'vcsw', 'img_kb') if k in h))
        for t in s['top']:
            rw = ' '.join(f'{a}={b:g}' for a, b in t['rw'].items() if b >= 2)
            print(f"   n={t['n']:3d} max={t['max_ms']:.0f} fps={t['fps']:.0f} pace={t['pace']} cause={cause(t)} fixed_max={t.get('fixed_max_ms', 0):.1f} img_kb_s={t.get('img_kb_s', 0):.0f} rworst[{rw}]")


main()
