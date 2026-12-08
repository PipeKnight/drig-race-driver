"""Check a recorded mix for overs, DC, clicks and dropouts; prints a verdict per file."""
# Reads 32-bit float or 16-bit PCM WAV files: grid-app's GRID_AUDIO_RECORD drig-audio.wav or a
# capture of the original (docs/AUDIO_RESEARCH.md §44, §49). For each file and each time window:
#   peak, overs   largest |sample| and the share of samples above 1.0 (the device clips them)
#   rms_dBFS      level after --scale (an original capture made at a lower volume is scaled up)
#   dc            largest 100 ms mean of any channel
#   clicks        samples whose second difference exceeds CLICK_RATIO times the window's
#                 RMS second difference and CLICK_MIN (a waveform discontinuity). Impacts make
#                 them too: the original's Donington captures give 0-25 per second, so this is
#                 a number to compare with the original, not a pass/fail criterion
#   dropouts      10 ms blocks below -80 dBFS between blocks above -40 dBFS (a torn sound)
# Prints one table per file and a final verdict line: PASS when no window has overs above
# 0.01 %, a DC above DC_LIMIT or dropouts; FAIL otherwise. The limits sit just above the
# original's six L23 captures (overs at most 0.001 %, DC at most 0.051 at scale 100). Standard
# library only.
#   py -I tools/audio_health_check.py [--scale S] [--start T0] [--end T1] [--window W] WAV...
import argparse
import array
import math
import struct
import sys
from pathlib import Path

CLICK_RATIO = 12.0
CLICK_MIN = 0.05
DC_LIMIT = 0.06
OVERS_LIMIT = 1e-4
QUIET = 10 ** (-80 / 20)
LOUD = 10 ** (-40 / 20)


def read(path):
    data = Path(path).read_bytes()
    if data[:4] != b"RIFF" or data[8:12] != b"WAVE":
        raise ValueError(f"{path}: not a WAV file")
    pos, fmt = 12, None
    while pos + 8 <= len(data):
        tag, size = data[pos:pos + 4], struct.unpack_from("<I", data, pos + 4)[0]
        if tag == b"fmt ":
            code, channels, rate = struct.unpack_from("<HHI", data, pos + 8)
            bits = struct.unpack_from("<H", data, pos + 22)[0]
            if code == 0xFFFE:
                code = struct.unpack_from("<H", data, pos + 32)[0]
            fmt = (code, channels, rate, bits)
        elif tag == b"data" and fmt:
            body = data[pos + 8:pos + 8 + size]
            code, channels, rate, bits = fmt
            if code == 3 and bits == 32:
                samples = array.array("f")
                samples.frombytes(body[:len(body) // 4 * 4])
            elif code == 1 and bits == 16:
                raw = array.array("h")
                raw.frombytes(body[:len(body) // 2 * 2])
                samples = array.array("f", (v / 32768.0 for v in raw))
            else:
                raise ValueError(f"{path}: format {code}/{bits} bit not supported")
            if sys.byteorder != "little":
                samples.byteswap()
            return rate, channels, samples
        pos += 8 + size + (size & 1)
    raise ValueError(f"{path}: no data chunk")


def window_stats(x, ch, rate, scale):
    """x: interleaved samples of one window (already scaled)."""
    n = len(x) // ch
    peak = max((abs(v) for v in x), default=0.0)
    overs = sum(1 for v in x if abs(v) > 1.0)
    rms = math.sqrt(sum(v * v for v in x) / max(1, len(x)))
    dc = 0.0
    block = max(1, rate // 10)
    for c in range(ch):
        lane = x[c::ch]
        for k in range(0, n, block):
            part = lane[k:k + block]
            if len(part) >= block // 2:
                dc = max(dc, abs(sum(part) / len(part)))
    clicks = 0
    for c in range(ch):
        lane = x[c::ch]
        d2 = [lane[i] - 2 * lane[i - 1] + lane[i - 2] for i in range(2, len(lane))]
        if not d2:
            continue
        ref = math.sqrt(sum(v * v for v in d2) / len(d2))
        limit = max(CLICK_MIN, CLICK_RATIO * ref)
        clicks += sum(1 for v in d2 if abs(v) > limit)
    # Dropouts: 10 ms blocks of the channel sum.
    small = max(1, rate // 100)
    levels = []
    for k in range(0, n, small):
        part = x[k * ch:(k + small) * ch]
        levels.append(math.sqrt(sum(v * v for v in part) / max(1, len(part))))
    dropouts = 0
    for i in range(1, len(levels) - 1):
        if levels[i] < QUIET and max(levels[:i][-5:], default=0) > LOUD and max(levels[i + 1:i + 6], default=0) > LOUD:
            dropouts += 1
    return peak, overs / max(1, len(x)), 20 * math.log10(rms + 1e-12), dc, clicks, dropouts


def check(path, args):
    rate, ch, a = read(path)
    n = len(a) // ch
    s0 = int((args.start or 0) * rate)
    s1 = min(n, int(args.end * rate)) if args.end else n
    w = int(args.window * rate)
    print(f"{path}: {n / rate:.1f} s, {ch} ch, {rate} Hz, scale {args.scale:g}")
    print("     t0   peak   overs%  rms_dBFS     dc  clicks  dropouts")
    bad = []
    totals = [0.0, 0.0, -200.0, 0.0, 0, 0]
    for s in range(s0, s1, w):
        e = min(s1, s + w)
        x = array.array("f", (v * args.scale for v in a[s * ch:e * ch])) if args.scale != 1 else a[s * ch:e * ch]
        peak, overs, rms, dc, clicks, drop = window_stats(x, ch, rate, args.scale)
        print(f"  {s / rate:5.0f}  {peak:5.2f}  {overs * 100:7.3f}  {rms:8.1f}  {dc:5.3f}  {clicks:6d}  {drop:8d}")
        totals = [max(totals[0], peak), max(totals[1], overs), max(totals[2], rms), max(totals[3], dc),
                  totals[4] + clicks, totals[5] + drop]
        if overs > OVERS_LIMIT or dc > DC_LIMIT or drop:
            bad.append(s / rate)
    verdict = "PASS" if not bad else "FAIL"
    print(f"verdict={verdict} file={Path(path).name} peak={totals[0]:.2f} overs_max={totals[1] * 100:.3f}% "
          f"rms_max={totals[2]:.1f}dBFS dc_max={totals[3]:.3f} clicks_per_s={totals[4] * rate / max(1, s1 - s0):.1f} "
          f"dropouts={totals[5]} "
          f"bad_windows={','.join(f'{t:.0f}' for t in bad) or '-'}")
    return not bad


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("wav", nargs="+")
    p.add_argument("--scale", type=float, default=1.0, help="gain applied before the checks")
    p.add_argument("--start", type=float, help="first second")
    p.add_argument("--end", type=float, help="last second")
    p.add_argument("--window", type=float, default=5.0, help="window length in seconds")
    args = p.parse_args()
    ok = all([check(path, args) for path in args.wav])
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
