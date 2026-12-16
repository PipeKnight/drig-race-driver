"""Measure how smoothly cars are drawn: jumps of shown poses against their simulated path (row 290).

Usage: py -I tools/present_jerk.py STDOUT.log [--near 40] [--from-frame 0] [--from-tick 500] [--ahead] [--top 12]

Reads the `present_path` lines that `[diagnostics] present_trace = on` (`GRID_PRESENT_TRACE=1`,
car_batch.rs `trace_path`) prints once per frame of a window run: the frame, the latest tick, `alpha`,
the frame time, the viewer camera, and per car (0 the player) the shown position and the position at
the latest tick. Measures in metres:

- tick: the simulated path itself, |P(t+1) - 2 P(t) + P(t-1)| over consecutive ticks seen. A smooth
  path stays near acceleration * dt^2 (millimetres); a correction of the simulation shows here.
- sim: the shown position against the simulated path at the frame's simulation time
  (tick - 1 + alpha, linear between the two ticks). Any error of the presentation mapping
  (interpolation, catch-up, stale previous poses) shows here.
- eye: what the viewer sees. The shown position relative to the camera, against the straight line
  through the frames before and after at their simulation times (tick - 1 + alpha). A car that steps
  half a metre for one frame shows here even when both other measures are clean (camera or timing).
  Simulation time, not real time: a frame that stalls a second while the simulation advances a few
  ticks (GRID_MEM_REPORT snapshots) is a freeze, not a jump, and a real-time line counted the
  relative motion of a passing car across it as metres of error.

- delivery: the same camera-relative path against present_done timestamps. These are swap-chain
  hand-offs, not panel scan-out times. A freeze or uneven frame delivery can score high even if
  the simulation path is smooth. Only consecutive, fully timestamped triples count. The new
  present= field links the two clocks; for older logs pass --present-offset 1 only after checking
  that present_frame IDs are one ahead of present_path on the same ticks.
  Use --ahead in a chase view to limit the drawn-path checks to opponents in a forward cone
  beyond the player. It is a proxy for visibility and does not check occlusion.

With raw_alpha, also compare the clock error before and after the presentation adjustment on
the very same hand-offs. This is the time error (ms) of the middle frame against the other two,
not a new rendering of the unadjusted poses. Report triples containing a 64 ms stall separately.

The tick check uses every car. Drawn-path checks use --near metres from the camera; frames at the last tick
(drawn after the simulation stopped) are dropped. The verdict line counts
frames over 0.1 / 0.25 / 0.5 m for each measure and names the worst; the next lines list the worst
events with their frame time and alpha.
"""
import argparse
import math
import sys


def vec(text):
    return tuple(float(x) for x in text.split(','))


def sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def norm(a):
    return math.sqrt(sum(x * x for x in a))


def lerp(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def handoffs(before, frame, after, done):
    mid = frame['present']
    if mid is None or before['present'] != mid - 1 or after['present'] != mid + 1:
        return None
    d0, d1, d2 = (done.get(n) for n in (mid - 1, mid, mid + 1))
    if None in (d0, d1, d2) or not d0 < d1 < d2:
        return None
    return d1 - d0, d2 - d1


def p99(values):
    return sorted(values)[math.ceil(len(values) * 0.99) - 1]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('log')
    ap.add_argument('--near', type=float, default=40.)
    ap.add_argument('--from-frame', type=int, default=0)
    ap.add_argument('--from-tick', type=int, default=0)
    ap.add_argument('--ahead', action='store_true')
    ap.add_argument('--present-offset', type=int, help='legacy present_frame ID minus present_path ID')
    ap.add_argument('--top', type=int, default=12)
    a = ap.parse_args()
    frames = []
    done = {}
    with open(a.log, encoding='utf-8', errors='replace') as f:
        for line in f:
            if line.startswith('present_done '):
                item = dict(w.split('=', 1) for w in line.split()[1:] if '=' in w)
                done[int(item['frame'])] = float(item['t_ms'])
                continue
            if not line.startswith('present_path '):
                continue
            words = line.split()
            head = {}
            cars = {}
            for w in words[1:]:
                if '=' in w:
                    k, v = w.split('=', 1)
                    head[k] = v
                else:
                    car, shown, tick = w.split(':')
                    cars[int(car)] = (vec(shown), vec(tick))
            if 'cam' not in head or int(head['frame']) < a.from_frame:
                continue
            if int(head['tick']) < a.from_tick:
                continue
            present = int(head['present']) if 'present' in head else None
            if present is None and a.present_offset is not None:
                present = int(head['frame']) + a.present_offset
            frames.append({
                'present': present, 'raw': float(head['raw_alpha']) if 'raw_alpha' in head else None,
                'frame': int(head['frame']), 'tick': int(head['tick']), 'alpha': float(head['alpha']),
                'dt': float(head['dt_ms']), 'steps': int(head['steps']), 'cam': vec(head['cam']), 'cars': cars,
            })
    # The simulation stops at the run's last tick while frames keep drawing the latest tick still (the
    # first of them steps by the interpolation lag); those frames have no path.
    last = frames[-1]['tick'] if frames else 0
    while len(frames) > 1 and frames[-1]['tick'] == last:
        frames.pop()
    if len(frames) < 3:
        print(f'present_jerk: FAIL only {len(frames)} present_path frames in {a.log}')
        return 1
    # Simulated path per car: position at each tick seen.
    path = {}
    for fr in frames:
        for car, (_, tick) in fr['cars'].items():
            path.setdefault(car, {})[fr['tick']] = tick
    events = {'tick': [], 'sim': [], 'eye': [], 'delivery': []}
    for car, ticks in path.items():
        for t, p in ticks.items():
            if t - 1 in ticks and t + 1 in ticks:
                d = norm(sub(sub(ticks[t + 1], p), sub(p, ticks[t - 1])))
                events['tick'].append((d, t, car, None))
    times = [fr['tick'] - 1 + fr['alpha'] for fr in frames]
    jitter = {'regular': [], 'stall': []}
    for i, fr in enumerate(frames):
        intervals = None
        if 0 < i < len(frames) - 1:
            before, after = frames[i - 1], frames[i + 1]
            t0, t1, t2 = times[i - 1:i + 2]
            if t0 < t1 < t2:
                intervals = handoffs(before, fr, after, done)
            if intervals:
                fr['intervals'] = intervals
                ratio = intervals[0] / sum(intervals)
                if all(x['raw'] is not None for x in (before, fr, after)):
                    a0, a1, a2 = (x['tick'] - 1 + x['raw'] for x in (before, fr, after))
                    # The simulation ticks at 62.5 Hz. The default catch-up cap is four ticks.
                    if a0 < a1 < a2:
                        stall = max(*intervals, 16 * (a1 - a0), 16 * (a2 - a1)) >= 64 - 0.002
                        jitter['stall' if stall else 'regular'].append((
                            16 * abs(a1 - a0 - ratio * (a2 - a0)),
                            16 * abs(t1 - t0 - ratio * (t2 - t0)),
                        ))
        for car, (shown, _) in fr['cars'].items():
            near = norm(sub(shown, fr['cam'])) <= a.near
            if not near or fr['tick'] == 0:
                continue
            if a.ahead:
                if car == 0 or 0 not in fr['cars']:
                    continue
                forward = sub(fr['cars'][0][0], fr['cam'])
                delta = sub(shown, fr['cam'])
                projection = sum(x * y for x, y in zip(forward, delta))
                if projection <= max(norm(forward)**2, 0.85 * norm(forward) * norm(delta)):
                    continue
            ticks = path[car]
            s = fr['tick'] - 1 + fr['alpha']
            lo = math.floor(s)
            if lo in ticks and lo + 1 in ticks:
                expect = lerp(ticks[lo], ticks[lo + 1], s - lo)
                events['sim'].append((norm(sub(shown, expect)), fr['frame'], car, fr))
            elif s == lo and lo in ticks:
                events['sim'].append((norm(sub(shown, ticks[lo])), fr['frame'], car, fr))
            if 0 < i < len(frames) - 1:
                if car in before['cars'] and car in after['cars']:
                    rel = [sub(x['cars'][car][0], x['cam']) for x in (before, fr, after)]
                    if t2 > t0:
                        line = lerp(rel[0], rel[2], (t1 - t0) / (t2 - t0))
                        events['eye'].append((norm(sub(rel[1], line)), fr['frame'], car, fr))
                    if intervals:
                        line = lerp(rel[0], rel[2], ratio)
                        events['delivery'].append((norm(sub(rel[1], line)), fr['frame'], car, fr))
    verdict = []
    for name, ev in events.items():
        if not ev:
            verdict.append(f'{name}: none')
            continue
        over = [sum(1 for e in ev if e[0] > lim) for lim in (0.1, 0.25, 0.5)]
        worst = max(ev, key=lambda e: e[0])
        tail = p99([e[0] for e in ev])
        verdict.append(f'{name}: n={len(ev)} >0.1={over[0]} >0.25={over[1]} >0.5={over[2]} p99={tail:.3f} max={worst[0]:.3f}'
                       f' (car {worst[2]} at {"tick" if name == "tick" else "frame"} {worst[1]})')
    dts = sorted(fr['dt'] for fr in frames)
    print(f'present_jerk: frames={len(frames)} cars={len(path)} near={a.near:g}m dt_p50={dts[len(dts)//2]:.2f}'
          f' dt_max={dts[-1]:.1f} ms | ' + ' | '.join(verdict))
    for group, samples in jitter.items():
        if samples:
            raw, shown = zip(*samples)
            print(f'  clock {group} n={len(samples)} raw_p99_ms={p99(raw):.3f} shown_p99_ms={p99(shown):.3f}')
    for name in ('sim', 'eye', 'delivery', 'tick'):
        top = sorted(events[name], key=lambda e: -e[0])[:a.top]
        for d, at, car, fr in top:
            if d <= 0.05:
                break
            extra = '' if fr is None else (f' tick={fr["tick"]} alpha={fr["alpha"]:.3f} dt_ms={fr["dt"]:.2f}'
                                           f' steps={fr["steps"]}')
            if name == 'delivery':
                left, right = fr['intervals']
                extra += f' present_ms={left:.2f}/{right:.2f}'
            print(f'  {name} {d:.3f} m car={car} at={at}{extra}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
