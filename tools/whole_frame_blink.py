"""Whole-frame blink check for consecutive window frames: the whole picture jumps in brightness for one to three frames and returns (row 113).

Usage: py -I tools/whole_frame_blink.py FRAMES.rgb OUT_DIR [LIFT_FRAME]

tools/blink_detect.py skips frames where more than a quarter of its tiles change, so it cannot see a
blink of the whole frame. This script reads the same FRAMES.rgb (`[diagnostics] window_frames`),
takes the mean luminance of 4 x 3 regions per frame and reports an event where at least 6 of the 12
regions jump the same way by more than 10 (of 255) from frame f-1 for 1 to 3 frames and frame f+n is
back within 5. Per event it writes previous | during | next thumbnails to OUT_DIR. With LIFT_FRAME
(the window frame of `screen_transition event=fade_to_clear`, the race start's cover lift) it also
prints the mean luminance of the frames around the lift and its largest one-frame step.
Prints a PASS/FAIL verdict; exit 1 when events are found.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from blink_detect import frames, tiles, write_png  # noqa: E402

T, REGIONS, MIN_REGIONS = 10.0, (4, 3), 6


def events(reg):
    found = []
    n_reg = REGIONS[0] * REGIONS[1]
    for f in range(1, len(reg) - 1):
        for n in (1, 2, 3):
            if f + n >= len(reg):
                break
            ups = downs = 0
            for k in range(n_reg):
                d = [reg[f + i][k] - reg[f - 1][k] for i in range(n)]
                back = abs(reg[f + n][k] - reg[f - 1][k]) < T / 2
                ups += back and all(x > T for x in d)
                downs += back and all(x < -T for x in d)
            if max(ups, downs) >= MIN_REGIONS:
                found.append((f, n, ups, downs))
                break
    return found


def thumb(shots, fs, path):
    w, h, _ = shots[fs[0]]
    rows = []
    for y in range(h):
        r = bytearray()
        for f in fs:
            r += shots[f][2][y * w * 3:(y + 1) * w * 3] + bytes([255, 0, 255]) * 2
        rows.append(r)
    write_png(path, len(rows[0]) // 3, h, rows)


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    src, out = sys.argv[1], Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    shots, meta, reg = [], [], []
    for frame, t, w, h, rgb in frames(src):
        meta.append((frame, t))
        shots.append((w, h, rgb))
        reg.append(tiles(w, h, rgb, *REGIONS))
    mean = [sum(r) / len(r) for r in reg]
    found = events(reg)
    for f, n, u, d in found:
        p = out / f'whole-frame{meta[f][0]}.png'
        thumb(shots, [f - 1, f, f + n], p)
        print(f'  frame {meta[f][0]} t={meta[f][1]:.3f}s len={n} regions up={u} down={d} '
              f'mean {mean[f - 1]:.1f}->{mean[f]:.1f}->{mean[f + n]:.1f} -> {p}')
    if len(sys.argv) > 3:
        lift = int(sys.argv[3])
        idx = [i for i, (fr, _) in enumerate(meta) if lift - 5 <= fr <= lift + 80 and i > 0]
        if idx:
            print('  mean luma from the lift - 5:', ' '.join(f'{mean[i]:.0f}' for i in idx))
            step, at = max((abs(mean[i] - mean[i - 1]), meta[i][0]) for i in idx)
            print(f'  largest one-frame mean step after the lift: {step:.1f} at frame {at}')
    print(f'{"FAIL" if found else "PASS"}: {len(found)} whole-frame blink events in {len(meta)} frames ({src})')
    sys.exit(1 if found else 0)


if __name__ == '__main__':
    main()
