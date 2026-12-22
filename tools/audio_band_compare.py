"""Compare the tone of two recorded mixes band by band, segment by segment (row 217)."""
# Reads 32-bit float or 16-bit PCM WAV files: grid-app's GRID_AUDIO_RECORD drig-audio.wav or a
# process-loopback capture of the original (docs/GRID_AUDIO_CAPTURE.md). A segment names one
# matched moment and its seconds in each recording; both sides must show the same car, camera,
# driving and options, or the result is only a lead (docs/CAPTURE_BACKLOG.md row 44).
#   level   RMS of the mono mix in dB (full scale 1.0), per band
#   tone    each band minus the same recording's full band, so a master volume or the capture's
#           session volume cancels; "tone difference" is test minus reference
#   spread  standard deviation of the one-second levels in the reference: a difference inside
#           it says nothing
# Bands: full, 40-150 Hz (engine and rumble), 150 Hz-1 kHz, 1-6 kHz, above 6 kHz,
# 4th-order Butterworth edges. Standard library only.
#   py -I tools/audio_band_compare.py REFERENCE.wav TEST.wav --seg idle:3:9:12:18 --seg full:30:36:41:47
#       [--reference-gain DB] [--test-gain DB]      (segment: NAME:REF0:REF1:TEST0:TEST1)
#   py -I tools/audio_band_compare.py ONE.wav --seg idle:3:9     levels of one recording
#   py -I tools/audio_band_compare.py --self-test
import argparse
import array
import math
import struct
import sys
from pathlib import Path

BANDS = [("full", None, None), ("40-150", 40.0, 150.0), ("150-1k", 150.0, 1000.0), ("1k-6k", 1000.0, 6000.0), (">6k", 6000.0, None)]
FLOOR = 1e-12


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
            code, channels, rate, bits = fmt
            body = data[pos + 8:pos + 8 + size]
            frame = channels * bits // 8
            body = body[:len(body) // frame * frame]
            if (code, bits) == (3, 32):
                x = array.array("f", body)
            elif (code, bits) == (1, 16):
                x = [v / 32768.0 for v in array.array("h", body)]
            else:
                raise ValueError(f"{path}: format {code}/{bits} bit not supported")
            return rate, [sum(x[i:i + channels]) / channels for i in range(0, len(x), channels)]
        pos += 8 + size + (size & 1)
    raise ValueError(f"{path}: no data chunk")


def edge(x, rate, hz, high):
    """4th-order Butterworth high- or low-pass (two RBJ biquads)."""
    w = 2 * math.pi * hz / rate
    cos = math.cos(w)
    for q in (0.54119610, 1.30656296):
        alpha = math.sin(w) / (2 * q)
        a0 = 1 + alpha
        b0 = (1 + cos if high else 1 - cos) / 2 / a0
        b1 = -2 * b0 if high else 2 * b0
        a1, a2 = -2 * cos / a0, (1 - alpha) / a0
        s1 = s2 = 0.0
        out = []
        for v in x:
            y = b0 * v + s1
            s1 = b1 * v - a1 * y + s2
            s2 = b0 * v - a2 * y
            out.append(y)
        x = out
    return x


def db(power):
    return 10 * math.log10(max(power, FLOOR))


def levels(mix, t0, t1):
    """(level, spread) in dB per band between two times."""
    rate, x = mix
    a, b = round(t0 * rate), round(t1 * rate)
    if not 0 <= a < b <= len(x):
        raise ValueError(f"segment {t0}-{t1} s is outside the recording ({len(x) / rate:.1f} s)")
    lead = min(a, rate // 4)
    level, spread = [], []
    for _, lo, hi in BANDS:
        y = x[a - lead:b]
        if lo:
            y = edge(y, rate, lo, True)
        if hi:
            y = edge(y, rate, hi, False)
        square = [v * v for v in y[lead:]]
        level.append(db(sum(square) / len(square)))
        seconds = [db(sum(square[i:i + rate]) / rate) for i in range(0, len(square) - rate + 1, rate)]
        mean = sum(seconds) / max(len(seconds), 1)
        spread.append(math.sqrt(sum((s - mean) ** 2 for s in seconds) / max(len(seconds), 1)))
    return level, spread


def row(name, values):
    print(f"  {name:<16}" + "".join(f"{v:>9.1f}" for v in values))


def self_test():
    rate = 48000

    def mix(low, high):
        w = 2 * math.pi / rate
        return rate, [math.sqrt(2) * (low * math.sin(w * 80 * i) + high * math.sin(w * 2500 * i)) for i in range(rate * 3)]

    a, b = mix(0.1, 0.01), mix(0.2, 0.005)
    (la, spread), (lb, _) = levels(a, 1, 3), levels(b, 1, 3)
    assert abs(la[1] + 20) < 0.3 and abs(la[3] + 40) < 0.3 and la[4] < -55, la
    assert abs(lb[1] - la[1] - 6.02) < 0.05 and abs(lb[3] - la[3] + 6.02) < 0.05, (la, lb)
    assert spread[1] < 0.05, spread
    try:
        levels(a, 2, 5)
    except ValueError:
        print("self-test PASS")
        return 0
    raise AssertionError("a segment past the end was accepted")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("wav", nargs="*")
    p.add_argument("--seg", action="append", default=[], help="NAME:REF0:REF1[:TEST0:TEST1]")
    p.add_argument("--reference-gain", type=float, default=0.0, help="dB added to the first recording")
    p.add_argument("--test-gain", type=float, default=0.0, help="dB added to the second recording")
    p.add_argument("--self-test", action="store_true")
    args = p.parse_args()
    if args.self_test:
        return self_test()
    if len(args.wav) not in (1, 2) or not args.seg:
        p.error("one or two WAV files and at least one --seg are needed")
    mixes = [read(w) for w in args.wav]
    print("  " + " " * 16 + "".join(f"{b[0]:>9}" for b in BANDS))
    for seg in args.seg:
        name, *times = seg.split(":")
        times = [float(v) for v in times]
        if len(times) != 2 * len(mixes):
            p.error(f"{seg}: {len(mixes)} recordings need {2 * len(mixes)} times")
        ref, spread = levels(mixes[0], *times[:2])
        ref = [v + args.reference_gain for v in ref]
        print(name)
        row("reference", ref)
        row("spread", spread)
        if len(mixes) == 2:
            test = [v + args.test_gain for v in levels(mixes[1], *times[2:])[0]]
            row("test", test)
            row("level difference", [t - r for t, r in zip(test, ref)])
            row("tone difference", [(t - test[0]) - (r - ref[0]) for t, r in zip(test, ref)])
    return 0


if __name__ == "__main__":
    sys.exit(main())
