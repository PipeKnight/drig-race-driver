"""End-to-end check of saved replays: drives a race with the autopilot, saves it, plays the file in a new process and compares its pictures with the live replay's at the same times (docs/REPLAY.md "Saved replays").

Usage: py -I tools/saved_replay_check.py EXE OUT_DIR SETTINGS [SETTINGS ...] [--ticks 1500] [--at 4,12] [--fps 30]
       [--arg=X ...] [--timeout S] [--limit 0.5] [--baseline] [--clip 3,14]

For each settings file, per time: one run ends its scripted drive, saves the race and renders the
whole-race replay after AT seconds; a second process plays the saved file (`--saved-replay`) and
renders the same moment. Both stop at exactly that time, offscreen and silent. The verdict per picture is
the mean absolute difference of the 8-bit colours and the share of pixels that differ by more than 24
in a channel. PASS when every mean is below LIMIT and every run ended by itself.
Every run draws --fps frames per second of race time, however long a frame takes: the cameras on a car,
flags and smoke depend on the frame length, and on a loaded machine the runs differed by 14 pixels.
--baseline measures how far two live runs still differ and allows 1.5 times that.
--clip A,B saves that part of the live replay as a clip and plays it instead, then cuts the same part
out of the whole saved race and plays that one too; both, and the whole race's file, show the race
time AT (A <= AT < B).
Needs Pillow and numpy; pictures, logs, the saved files and result.txt stay in OUT_DIR.
"""
import argparse
import os
import re
import subprocess
import sys
import time
from pathlib import Path

import numpy as np
from PIL import Image


def run(exe, args, env, log, timeout):
    started = time.time()
    with open(log, 'w') as out:
        try:
            code = subprocess.run([exe, *map(str, args)], stdout=out, stderr=subprocess.STDOUT,
                                  env={**os.environ, 'GRID_AUDIO': 'off', **env}, timeout=timeout).returncode
        except subprocess.TimeoutExpired:
            code = 'timeout'
    return code, time.time() - started, Path(log).read_text(errors='replace')


def difference(a, b):
    a, b = (np.asarray(Image.open(p).convert('RGB'), dtype=np.int16) for p in (a, b))
    d = np.abs(a - b)
    # The player's panel at the bottom left names different keys.
    h, w = d.shape[:2]
    d[int(h * .84):, :int(w * .8)] = 0
    return float(d.mean()), float((d.max(axis=2) > 24).mean())


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('exe')
    ap.add_argument('out')
    ap.add_argument('settings', nargs='+')
    ap.add_argument('--ticks', type=int, default=1500)
    ap.add_argument('--at', default='4,12')
    ap.add_argument('--arg', action='append', default=[])
    ap.add_argument('--timeout', type=float, default=400.)
    ap.add_argument('--limit', type=float, default=.5)
    ap.add_argument('--fps', type=int, default=30)
    ap.add_argument('--baseline', action='store_true',
                    help='a second live run: flags and smoke differ between any two runs, and the saved replay '
                         'may differ from the first by 1.5 times as much')
    ap.add_argument('--clip', help='A,B: compare clips of these seconds')
    args = ap.parse_args()
    part = [float(x) for x in args.clip.split(',')] if args.clip else None
    exe, out = str(Path(args.exe).resolve()), Path(args.out).resolve()
    lines, good = [], True
    for settings in args.settings:
        name = Path(settings).stem
        data = out / name
        data.mkdir(parents=True, exist_ok=True)
        base = ['--data-dir', data, '--render-fps', args.fps, *args.arg]
        for at in args.at.split(','):
            shots = [data / f'{kind}-{at}.png' for kind in ('live', 'saved')]
            for old in [*shots, *(data / 'replays').glob('*.drigreplay')]:
                old.unlink(missing_ok=True)
            env = {'GRID_AUTOPILOT': '1', 'GRID_REPLAY_CAPTURE': at, 'GRID_REPLAY_FULL': '1'}
            code, live_s, text = run(exe, [*base, '--settings', Path(settings).resolve(), '--drive-ticks', args.ticks, '--render', shots[0]],
                                     {**env, 'GRID_REPLAY_SAVE': '1', **({'GRID_REPLAY_CLIP': args.clip} if part else {})}, data / f'live-{at}.log', args.timeout)
            written = re.search(r'replay_save version=1 event=written .*bytes=(\d+) recording=(\d+) ms=(\d+)', text)
            clips = sorted((data / 'replays').glob('*_clip*.drigreplay'))
            files = sorted(set((data / 'replays').glob('*.drigreplay')) - set(clips))
            if code != 0 or not written or len(files) != 1 or len(clips) != bool(part):
                good = False
                lines.append(f'{name} at {at} s: FAIL live run: code {code}, files {len(files)}, clips {len(clips)}')
                continue
            size, raw, ms = map(int, written.groups())
            limit, twice = args.limit, ''
            if args.baseline:
                again = data / f'again-{at}.png'
                again.unlink(missing_ok=True)
                code, _, _ = run(exe, [*base, '--settings', Path(settings).resolve(), '--drive-ticks', args.ticks, '--render', again],
                                 env, data / f'again-{at}.log', args.timeout)
                if code == 0 and again.exists():
                    other = difference(shots[0], again)[0]
                    limit, twice = max(limit, 1.5 * other), f' two live runs {other:.3f}'
            if part:
                live = text
                # The same part once more, out of the file of the whole race.
                (data / f'whole-{at}.png').unlink(missing_ok=True)
                code, _, text = run(exe, [*base, '--saved-replay', files[0], '--render', data / f'whole-{at}.png'],
                                    {'GRID_REPLAY_CAPTURE': at, 'GRID_REPLAY_FULL': '1', 'GRID_REPLAY_CLIP': args.clip},
                                    data / f'whole-{at}.log', args.timeout)
                whole = data / f'whole-{at}.png'
                mean, far = difference(shots[0], whole) if code == 0 and whole.exists() else (999., 1.)
                ok = mean < limit and 'panicked' not in text and '\nshader_error ' not in text
                good &= ok
                lines.append(f'{name} at {at} s, whole race: {"ok" if ok else "FAIL"} mean {mean:.3f} far {100 * far:.2f}%{twice}')
                # The live replay begins with its first frame, not at 0; the clip begins with its part.
                began = float(re.search(r'event=start .* start=([\d.]+)', live).group(1))
                begins = float(re.search(r'event=clip from=([\d.]+)', live).group(1))
                clips += sorted(set((data / 'replays').glob('*_clip*.drigreplay')) - set(clips))
                for clip, kind in zip(clips, ('race', 'file')):
                    shot = data / f'clip-{kind}-{at}.png'
                    shot.unlink(missing_ok=True)
                    code, _, text = run(exe, [*base, '--saved-replay', clip, '--render', shot],
                                        {'GRID_REPLAY_CAPTURE': f'{began + float(at) - begins:.3f}', 'GRID_REPLAY_FULL': '1'},
                                        data / f'clip-{kind}-{at}.log', args.timeout)
                    mean, far = difference(shots[0], shot) if code == 0 and shot.exists() else (999., 1.)
                    ok = mean < limit and 'panicked' not in text and '\nshader_error ' not in text
                    good &= ok
                    lines.append(f'{name} at {at} s, clip of the {kind}: {"ok" if ok else "FAIL"} mean {mean:.3f} '
                                 f'far {100 * far:.2f}% file {clip.stat().st_size / 1e6:.2f} MB code {code}')
                if len(clips) != 2:
                    good = False
                    lines.append(f'{name} at {at} s: FAIL clips {len(clips)}')
                continue
            code, saved_s, text = run(exe, [*base, '--saved-replay', files[0], '--render', shots[1]],
                                      {'GRID_REPLAY_CAPTURE': at, 'GRID_REPLAY_FULL': '1'}, data / f'saved-{at}.log', args.timeout)
            if code != 0 or not shots[1].exists():
                good = False
                lines.append(f'{name} at {at} s: FAIL saved run: code {code}')
                continue
            mean, far = difference(*shots)
            ok = mean < limit and 'panicked' not in text and '\nshader_error ' not in text
            good &= ok
            lines.append(f'{name} at {at} s: {"ok" if ok else "FAIL"} mean {mean:.3f} far {100 * far:.2f}%{twice} '
                         f'file {size / 1e6:.2f} MB of {raw / 1e6:.2f} MB in {ms} ms, runs {live_s:.0f}+{saved_s:.0f} s')
    lines.append('PASS' if good else 'FAIL')
    (out / 'result.txt').write_text('\n'.join(lines) + '\n')
    print('\n'.join(lines))
    return 0 if good else 1


if __name__ == '__main__':
    sys.exit(main())
