"""Check a GRID_AUDIO_RECORD capture: placement of opponents and impacts, and choppiness."""
# Reads DIR/drig-audio.wav (32-bit float or 16-bit PCM, any channel count) and
# DIR/drig-audio-geometry.tsv written by grid-app's recorder (crates/grid-app/src/voice_out.rs,
# docs/AUDIO_RESEARCH.md §41). Geometry lines: `frame<TAB>kind<TAB>values...`, the frame on the
# recording's clock. Kinds:
#   opponent  right ahead distance   an opponent car in listener space (m, +right, +ahead)
#   impact    right ahead strength   a collision voice started (listener space, m)
# Prints a verdict: the left/right energy balance against the nearest opponent's side
# (correlation and sign agreement), front/back on layouts with rear speakers, the side of each
# impact, and the step of the short-window level (choppiness). Sides are judged on the
# pre-emphasised mix (see pre_emphasis), the level step on the broadband one. Standard library only.
import argparse
import json
import math
import struct
import sys
from pathlib import Path

WINDOW = 1024
# Impacts decided for the side check (see analyse).
IMPACT_MIN_AZIMUTH = 20.0
IMPACT_MIN_STRENGTH = 0.05
# Channel order WAVEFORMATEXTENSIBLE: FL FR FC LFE BL BR SL SR.
LAYOUTS = {
    "stereo": {"left": [0], "right": [1], "front": [0, 1], "rear": []},
    "quad": {"left": [0, 2], "right": [1, 3], "front": [0, 1], "rear": [2, 3]},
    "5.1": {"left": [0, 4], "right": [1, 5], "front": [0, 1, 2], "rear": [4, 5]},
    "7.1": {"left": [0, 4, 6], "right": [1, 5, 7], "front": [0, 1, 2], "rear": [4, 5]},
}
BY_CHANNELS = {2: "stereo", 4: "quad", 6: "5.1", 8: "7.1"}


def read_wav(path):
    """Returns (rate, channels, frames as a list of tuples). Tolerates a stale RIFF size."""
    data = path.read_bytes()
    if data[:4] != b"RIFF" or data[8:12] != b"WAVE":
        raise ValueError(f"{path}: not a WAV file")
    pos, fmt, body = 12, None, None
    while pos + 8 <= len(data):
        tag, size = data[pos:pos + 4], struct.unpack_from("<I", data, pos + 4)[0]
        if tag == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", data, pos + 8)
        elif tag == b"data":
            body = data[pos + 8:]  # to the end: the recorder may stop before rewriting sizes
            break
        pos += 8 + size + (size & 1)
    if fmt is None or body is None:
        raise ValueError(f"{path}: no fmt or data chunk")
    kind, channels, rate, _, _, bits = fmt
    if kind == 0xFFFE:  # extensible: the subformat's first two bytes give the kind
        kind = struct.unpack_from("<H", data, data.find(b"fmt ") + 8 + 24)[0]
    if kind == 3 and bits == 32:
        code, scale, width = "f", 1.0, 4
    elif kind == 1 and bits == 16:
        code, scale, width = "h", 1 / 32768, 2
    else:
        raise ValueError(f"{path}: unsupported format {kind}/{bits} bit")
    count = len(body) // (width * channels)
    values = struct.unpack_from(f"<{count * channels}{code}", body)
    return rate, channels, values, scale


def read_geometry(path):
    notes, layout = [], None
    if not path.exists():
        return notes, layout
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("#"):
            if "layout " in line:
                layout = line.rsplit("layout ", 1)[1].strip(" )")
            continue
        parts = line.split("\t")
        if len(parts) < 2:
            continue
        try:
            values = [float(v) for v in parts[2:]]
        except ValueError:
            # Text rows (the voice log's `voice` rows, `master`) belong to audio_voice_check.py.
            continue
        notes.append((int(parts[0]), parts[1], values))
    return notes, layout


def pre_emphasis(values, channels):
    """The first difference per channel (+6 dB per octave, 0 dB at about 7.6 kHz at 48 kHz).

    Placement is judged on it: below about 1 kHz a head's level difference is a few dB, so on
    the binaural layout the broadband balance mostly hears the engines' bass (r 0.24-0.47 on
    runs whose high band gives 0.60-0.80, docs/AUDIO_RESEARCH.md section 49)."""
    out = [0.0] * len(values)
    for i in range(channels, len(values)):
        out[i] = values[i] - values[i - channels]
    return out


def window_energies(values, channels, scale):
    """Per window of WINDOW frames: the mean square of every channel."""
    frames = len(values) // channels
    out = []
    for start in range(0, frames - WINDOW + 1, WINDOW):
        sums = [0.0] * channels
        base = start * channels
        for i in range(WINDOW * channels):
            v = values[base + i] * scale
            sums[i % channels] += v * v
        out.append([s / WINDOW for s in sums])
    return out


def pearson(xs, ys):
    n = len(xs)
    if n < 3:
        return None
    mx, my = sum(xs) / n, sum(ys) / n
    sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    sxx = sum((x - mx) ** 2 for x in xs)
    syy = sum((y - my) ** 2 for y in ys)
    return sxy / math.sqrt(sxx * syy) if sxx > 0 and syy > 0 else None


def percentile(values, p):
    if not values:
        return None
    s = sorted(values)
    return s[min(len(s) - 1, int(p / 100 * len(s)))]


def balance(energy, side_a, side_b):
    a = sum(energy[k] for k in side_a)
    b = sum(energy[k] for k in side_b)
    return (b - a) / (a + b) if a + b > 1e-12 else 0.0


def analyse(directory, near):
    rate, channels, values, scale = read_wav(directory / "drig-audio.wav")
    notes, layout = read_geometry(directory / "drig-audio-geometry.tsv")
    layout = layout or BY_CHANNELS.get(channels, "stereo")
    sides = LAYOUTS.get(layout, LAYOUTS["stereo"])
    energies = window_energies(values, channels, scale)
    high = window_energies(pre_emphasis(values, channels), channels, scale)
    summary = {"rate": rate, "channels": channels, "layout": layout, "windows": len(energies),
               "seconds": round(len(energies) * WINDOW / rate, 2) if rate else 0}
    summary["channel_rms_db"] = [
        round(10 * math.log10(max(sum(e[k] for e in energies) / max(len(energies), 1), 1e-12)), 1)
        for k in range(channels)]

    # Nearest opponent per window.
    nearest = {}
    for frame, kind, v in notes:
        if kind != "opponent" or len(v) < 3 or v[2] > near:
            continue
        w = frame // WINDOW
        if w not in nearest or v[2] < nearest[w][2]:
            nearest[w] = v
    xs, ys, agree, decided, fb_agree, fb_decided, right_side = [], [], 0, 0, 0, 0, 0
    for w, (right, ahead, distance) in nearest.items():
        if w >= len(high) or sum(high[w]) < 1e-12:
            continue
        lateral = right / max(distance, 1e-3)
        lr = balance(high[w], sides["left"], sides["right"])
        xs.append(lateral)
        ys.append(lr)
        if abs(lateral) > 0.3 and abs(lr) > 0.05:
            decided += 1
            right_side += lateral > 0
            agree += (lateral > 0) == (lr > 0)
        if sides["rear"] and abs(ahead) / max(distance, 1e-3) > 0.5:
            fb = balance(high[w], sides["rear"], sides["front"])  # + = front louder
            if abs(fb) > 0.05:
                fb_decided += 1
                fb_agree += (ahead > 0) == (fb > 0)
    r = pearson(xs, ys)
    # With (nearly) every decided window on one side, as on a grid slot at the edge, the
    # correlation has no range to measure; the verdict then uses the side agreement alone.
    one_sided = decided > 0 and min(right_side, decided - right_side) < 0.05 * decided
    summary["opponents"] = {"windows": len(xs), "lr_correlation": None if r is None else round(r, 3),
                            "one_sided": one_sided,
                            "sign_agree": agree, "sign_decided": decided,
                            "front_back_agree": fb_agree, "front_back_decided": fb_decided}

    # Impacts: balance change over the 4 windows after the start against the window before. The
    # measure is the whole mix, so only impacts that stand out are decided: at least
    # IMPACT_MIN_AZIMUTH off centre (a chase listener behind the car hears its own impacts within
    # about 10 degrees) and IMPACT_MIN_STRENGTH strong; impacts starting in one window count once.
    impacts, started = [], set()
    for frame, kind, v in notes:
        if kind != "impact" or len(v) < 3:
            continue
        w = frame // WINDOW
        if w < 1 or w + 4 > len(energies) or w in started:
            continue
        started.add(w)
        azimuth = math.degrees(math.atan2(v[0], v[1]))
        before = high[w - 1]
        after = [sum(high[w + i][k] for i in range(4)) / 4 - before[k] for k in range(channels)]
        after = [max(a, 0.0) for a in after]
        lr = balance(after, sides["left"], sides["right"])
        weak = abs(v[0]) < 0.3 or abs(azimuth) < IMPACT_MIN_AZIMUTH or v[2] < IMPACT_MIN_STRENGTH
        impacts.append({"frame": frame, "right": round(v[0], 2), "azimuth": round(azimuth),
                        "strength": round(v[2], 2), "lr": round(lr, 3),
                        "agree": None if weak or abs(lr) < 0.05 else (v[0] > 0) == (lr > 0)})
    decided_impacts = [i for i in impacts if i["agree"] is not None]
    summary["impacts"] = {"count": len(impacts), "decided": len(decided_impacts),
                          "agree": sum(1 for i in decided_impacts if i["agree"]), "list": impacts[:40]}

    # Choppiness: the step of the total level between windows that are not silent.
    levels = [10 * math.log10(max(sum(e), 1e-12)) for e in energies]
    steps = [abs(b - a) for a, b in zip(levels, levels[1:]) if a > -60 and b > -60]
    summary["level_step_db"] = {"p50": percentile(steps, 50), "p95": percentile(steps, 95),
                                "max": max(steps) if steps else None}
    for key, value in summary["level_step_db"].items():
        if value is not None:
            summary["level_step_db"][key] = round(value, 2)
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="the GRID_AUDIO_RECORD directory")
    parser.add_argument("--near", type=float, default=30.0, help="opponents within this distance (m)")
    parser.add_argument("--json", type=Path, help="write the full summary here")
    args = parser.parse_args()
    summary = analyse(args.directory, args.near)
    if args.json:
        args.json.write_text(json.dumps(summary, indent=1), encoding="utf-8")
    o, i, s = summary["opponents"], summary["impacts"], summary["level_step_db"]
    sign_ok = o["sign_agree"] >= 0.8 * max(o["sign_decided"], 1)
    lr_ok = sign_ok and (o["one_sided"] or (o["lr_correlation"] is not None and o["lr_correlation"] > 0.5))
    imp_ok = i["decided"] == 0 or i["agree"] >= 0.8 * i["decided"]
    verdict = "pass" if (lr_ok or o["windows"] == 0) and imp_ok else "fail"
    print(f"audio_spatial_check verdict={verdict} layout={summary['layout']} channels={summary['channels']} "
          f"seconds={summary['seconds']} channel_rms_db={summary['channel_rms_db']}")
    print(f"  opponents windows={o['windows']} lr_r={o['lr_correlation']}{' (one-sided)' if o['one_sided'] else ''} sign={o['sign_agree']}/{o['sign_decided']} "
          f"front_back={o['front_back_agree']}/{o['front_back_decided']}")
    print(f"  impacts count={i['count']} side={i['agree']}/{i['decided']}")
    print(f"  level_step_db p50={s['p50']} p95={s['p95']} max={s['max']}")
    return 0 if verdict == "pass" else 1


if __name__ == "__main__":
    sys.exit(main())
