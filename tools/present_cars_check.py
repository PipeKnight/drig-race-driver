"""Check that every opponent is drawn where the presentation poses it: `present_cars` lines of an interactive window run (F1377).

Usage: py -I tools/present_cars_check.py STDOUT.log [--tolerance 0.05] [--max-frozen 2] [--from-frame 0]

`[diagnostics] present_trace = on` (`GRID_PRESENT_TRACE=1`, car_batch.rs `trace_drawn`) prints one
`present_cars` line per drawn frame: per opponent, where its shown level's first batch is drawn,
where `Driving::shown_pose` puts the car, whether its batches kept last frame's pose (frozen), its
LOD0 parts out of and in their batch, and the parts by the first placement test they fail.

Verdict: FAIL when a car that is not frozen is drawn more than --tolerance metres from its shown
pose, or a car stays frozen for more than --max-frozen consecutive frames (a frozen batch lags the
moving car by its travel). A frozen frame happens when a car's anchor part comes loose or hides;
the next part anchors on the next frame.

Run it on `tools/frame_split_smoke.ps1 -Extra "[diagnostics]`npresent_trace = on"` output; the
smoke starts the race under the warm-up cover when its pipelines compile slowly (the start hold's
limit), which is when frozen batches showed (opponents drawn up to 480 m behind on Le Mans 24).
"""
import argparse
import math
import sys


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('log')
    ap.add_argument('--tolerance', type=float, default=0.05)
    ap.add_argument('--max-frozen', type=int, default=2)
    ap.add_argument('--from-frame', type=int, default=0)
    a = ap.parse_args()
    frames = car_frames = frozen_frames = 0
    worst = []  # (deviation, frame, car, frozen, votes)
    runs = {}  # car -> current consecutive frozen frames
    longest = []  # (run, car, last frame)
    warmup = []
    for line in open(a.log, encoding='utf-8', errors='replace'):
        if line.startswith('pipeline_warmup ') or line.startswith('drive_start_hold '):
            warmup.append(line.split(' ', 1)[1].strip()[:80])
            continue
        if not line.startswith('present_cars '):
            continue
        words = line.split()
        head = dict(w.split('=', 1) for w in words[1:5])
        frame = int(head['frame'])
        if frame < a.from_frame:
            continue
        frames += 1
        for entry in words[5:]:
            car, drawn, shown, frozen, votes, *_ = entry.split(':')
            d = [float(x) for x in drawn.split(',')]
            s = [float(x) for x in shown.split(',')]
            dev = math.dist(d, s)
            car_frames += 1
            if frozen != '0':
                frozen_frames += 1
                runs[car] = runs.get(car, 0) + 1
                if runs[car] > a.max_frozen:
                    longest.append((runs[car], car, frame))
            else:
                runs[car] = 0
                if dev > a.tolerance:
                    worst.append((dev, frame, car, frozen, votes))
    if car_frames == 0:
        print(f'present_cars_check: FAIL no present_cars lines in {a.log} (present_trace off, or no opponents)')
        return 1
    worst.sort(reverse=True)
    longest.sort(reverse=True)
    ok = not worst and not longest
    print(f'present_cars_check: {"PASS" if ok else "FAIL"} frames={frames} car_frames={car_frames} '
          f'frozen_car_frames={frozen_frames} off_pose={len(worst)} (> {a.tolerance} m) '
          f'worst_off={worst[0][0] if worst else 0:.3f} m longest_frozen={longest[0][0] if longest else 0} '
          f'(max {a.max_frozen}) log={a.log}')
    for w in warmup:
        print(f'  {w}')
    for dev, frame, car, frozen, votes in worst[:8]:
        print(f'  off pose {dev:.2f} m frame={frame} car={car} out/placed={votes}')
    for run, car, frame in longest[:8]:
        print(f'  frozen {run} frames car={car} until frame={frame}')
    return 0 if ok else 1


if __name__ == '__main__':
    sys.exit(main())
