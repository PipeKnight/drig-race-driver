"""Mean brightness of every frame of a video, and its short dips: for a phone's screen recording (adb screenrecord).

Usage: python -I tools/video_brightness.py VIDEO [--out FRAMES.csv] [--crop X0,Y0,X1,Y1] [--dip PERCENT]
Needs PyAV and NumPy (docs/ANDROID.md names the tested versions).

The luma plane is averaged over the frame, or over --crop (shares of width and height), without
colour conversion. A dip is a run of frames at least --dip percent (default 2) darker than the median
of the frames within half a second around it, lasting at most 1.5 s, with the light back afterwards.
Prints the dips with time, depth and length, the spacing between them, the longest gaps between
frames, and a verdict. The recording stays under local/.
"""
import argparse
from pathlib import Path

import av
import numpy as np

HALF_WINDOW, LONGEST = 0.75, 1.5


def series(path, crop):
    times, means = [], []
    with av.open(str(path)) as box:
        stream = box.streams.video[0]
        stream.thread_type = "AUTO"
        for frame in box.decode(stream):
            plane = frame.planes[0]
            luma = np.frombuffer(plane, np.uint8).reshape(-1, plane.line_size)[: frame.height, : frame.width]
            x0, y0, x1, y1 = crop
            h, w = luma.shape
            times.append(float(frame.time))
            means.append(float(luma[int(y0 * h):int(y1 * h), int(x0 * w):int(x1 * w)].mean()))
    return np.array(times), np.array(means)


def dips(times, means, percent):
    """Runs below the median of their surroundings; each as (start, seconds, depth in percent)."""
    around = np.array([np.median(means[(times >= t - HALF_WINDOW) & (times <= t + HALF_WINDOW)]) for t in times])
    low = means < around * (1 - percent / 100)
    found, start = [], None
    for i, dark in enumerate([*low, False]):
        if dark and start is None:
            start = i
        elif not dark and start is not None:
            if 0 < start and i < len(times) and times[i] - times[start] <= LONGEST:
                depth = (1 - means[start:i] / around[start:i]).max() * 100
                found.append((times[start], times[i] - times[start], depth))
            start = None
    return found


def main():
    args = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    args.add_argument("video", type=Path)
    args.add_argument("--out", type=Path)
    args.add_argument("--crop", default="0,0,1,1")
    args.add_argument("--dip", type=float, default=2.0)
    args = args.parse_args()
    times, means = series(args.video, [float(v) for v in args.crop.split(",")])
    if len(times) < 10:
        raise SystemExit(f"FAIL: only {len(times)} frames")
    if args.out:
        args.out.write_text("seconds,mean_luma\n" + "".join(f"{t:.4f},{m:.3f}\n" for t, m in zip(times, means)))
    steps = np.diff(times)
    print(f"{len(times)} frames, {times[-1] - times[0]:.1f} s, mean luma {means.mean():.1f}, "
          f"frame gaps median {np.median(steps) * 1000:.0f} ms, over 100 ms {int((steps > 0.1).sum())}, longest {steps.max() * 1000:.0f} ms")
    found = dips(times, means, args.dip)
    for t, seconds, depth in found[:40]:
        print(f"  dip at {t:7.2f} s: {depth:4.1f} % darker for {seconds * 1000:4.0f} ms")
    if len(found) > 1:
        gaps = np.diff([t for t, _, _ in found])
        print(f"  spacing: median {np.median(gaps):.1f} s, {gaps.min():.1f} to {gaps.max():.1f} s")
    print(f"VERDICT {len(found)} dips of at least {args.dip:g} %")


if __name__ == "__main__":
    main()
