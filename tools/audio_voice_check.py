"""Match a grid-app recording's energy to the voices it logged; prints a verdict per recording."""
# Reads DIR/drig-audio.wav and DIR/drig-audio-geometry.tsv written by grid-app with
# GRID_AUDIO_RECORD=DIR (docs/AUDIO_RESEARCH.md §41, §49). Each voice writes a `voice` row for
# every half second it sounds: id, label, owning car (0 the player, -1 none), distance (-1
# unknown), maximum distance, energy in dB (mean square summed over its channels, after its
# filters), peak and removed DC; `voice_start` and `voice_stop` bracket it.
#
# Per window (default 0.5 s) the tool compares the recording's energy (mean square summed over
# the output channels) with the voices that reach the output directly: every voice in a speaker
# layout; in the headphone (binaural) layout the renderer's `binaural` voice, which carries all
# 3D voices, plus the 2D voices and the reverb return. Each voice counts with its row nearest
# to the window (within ROW_SECONDS: the audio thread stamps rows with some jitter). Voices can
# add in phase (identical idling engines on the grid), so the most they can explain is the
# coherent sum (sum of RMS amplitudes) squared; the tool reports windows above the plain energy
# sum by UNEXPLAINED_DB as `coherent` (information, not a failure). The check FAILS when
#   - a window is louder than UNEXPLAINED_DB above the coherent sum of its voices and above
#     QUIET_DB (sound that no logged voice accounts for), or
#   - a voice sounds above FAR_DB while it is farther than its maximum distance (the original
#     silences a voice beyond its preset's max distance, A23B70) for a whole row (the row
#     before it was beyond the maximum too). DISTANCE is the emitter the level culls on.
# Windows after the last voice row (teardown) are counted as `tail` and not checked.
# The master stage writes a `master` row per half second (the deepest limiter gain in dB and
# the highest input peak); the tool reports the deepest reduction, where it happens and how
# many rows reduce at all (information: the limiter keeps the output under -1 dBTP).
# It also writes an `audio_load` row per half second: the share of it the audio thread spent
# making frames, the slowest frame in microseconds and the headphone renderer's virtual
# speakers still rendered. The check FAILS when a half second's load reaches LOAD_FAIL: the
# device then runs dry and stutters or hisses, which the recording itself does not show
# (owner listen test 3, row 177).
# It also lists the loudest voices of the range (--start/--end) and, with --top, each window's
# loudest voices, so a burst can be traced to its source. Standard library only.
#   py -I tools/audio_voice_check.py [--start T0] [--end T1] [--window W] [--top N] DIR...
import argparse
import math
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from audio_health_check import read  # noqa: E402

UNEXPLAINED_DB = 3.0
QUIET_DB = -50.0
FAR_DB = -80.0
ROW_SECONDS = 0.5
LOAD_FAIL = 80.0
# Voices whose rows measure virtual-speaker energy in the headphone layout (the binaural
# renderer's voice carries them to the ears).
SPATIAL = {"engine_sound", "tyre_sound", "ambience", "crowd", "collision", "collision_main"}


def db(e):
    return 10 * math.log10(e) if e > 0 else -200.0


def load_master(path, rate):
    out = []
    for line in Path(path).read_text(encoding="utf-8", errors="replace").splitlines():
        f = line.split("	")
        if len(f) >= 4 and f[1] == "master":
            out.append((int(f[0]) / rate - ROW_SECONDS / 2, float(f[2]), float(f[3])))
    return out


def load_audio_load(path, rate):
    out = []
    for line in Path(path).read_text(encoding="utf-8", errors="replace").splitlines():
        f = line.split("\t")
        if len(f) >= 5 and f[1] == "audio_load":
            out.append((int(f[0]) / rate - ROW_SECONDS / 2, float(f[2]), float(f[3]), int(f[4])))
    return out


def load_rows(path, rate):
    rows, binaural = [], False
    for line in Path(path).read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith("#"):
            binaural = binaural or "binaural" in line or "headphones" in line
            continue
        f = line.split("\t")
        if len(f) < 10 or f[1] != "voice":
            continue
        frame = int(f[0])
        rows.append({
            "t": frame / rate - ROW_SECONDS / 2,
            "id": int(f[2]),
            "label": f[3],
            "car": int(f[4]),
            "distance": float(f[5]),
            "max": float(f[6]),
            "energy": float(f[7]),
            "peak": float(f[8]),
        })
    return rows, binaural


def check(folder, args):
    folder = Path(folder)
    wav, tsv = folder / "drig-audio.wav", folder / "drig-audio-geometry.tsv"
    rate, ch, a = read(wav)
    rows, binaural = load_rows(tsv, rate)
    n = len(a) // ch
    if not rows:
        print(f"verdict=NO_DATA dir={folder} reason=no voice rows (recorded before the voice log)")
        return True
    if binaural and not any(r["label"] == "binaural" for r in rows):
        binaural = False
    w = int(args.window * rate)
    s0 = int((args.start or 0) * rate)
    s1 = min(n, int(args.end * rate)) if args.end else n
    by_voice = defaultdict(list)
    for r in rows:
        by_voice[r["id"]].append(r)
    unexplained, coherent = [], []
    # A row's energy covers the half second before it: it is far only when the voice's previous
    # row was beyond the maximum too, so a car crossing the limit within the row does not count.
    far = []
    for vrows in by_voice.values():
        for prev, r in zip(vrows, vrows[1:]):
            if (s0 <= r["t"] * rate < s1 and 0 <= r["max"] < r["distance"] and r["energy"] > FAR_DB
                    and 0 <= prev["max"] < prev["distance"]):
                far.append((r["t"], r))
    far.sort(key=lambda f: f[0])
    # Windows after the last voice row (the game closing the voices before the recording ends)
    # have nothing to match: they are counted as `tail`, not checked.
    log_end = max((r["t"] for r in rows), default=0.) + ROW_SECONDS * 0.75
    tail = 0
    totals = defaultdict(float)
    print(f"{folder}: {n / rate:.1f} s, {ch} ch, layout {'binaural' if binaural else 'speakers'}, "
          f"{len(rows)} voice rows")
    for s in range(s0, s1, w):
        e = min(s1, s + w)
        x = a[s * ch:e * ch]
        mix = sum(v * v for v in x) / max(1, (e - s))
        centre = (s + e) / 2 / rate
        voices = []
        for vrows in by_voice.values():
            near = min(vrows, key=lambda r: abs(r["t"] - centre))
            if abs(near["t"] - centre) <= ROW_SECONDS * 0.75:
                voices.append(near)
        direct = [r for r in voices if not (binaural and r["label"] in SPATIAL)]
        explained = sum(10 ** (r["energy"] / 10) for r in direct)
        bound = sum(10 ** (r["energy"] / 20) for r in direct) ** 2
        for r in voices:
            if s0 <= r["t"] * rate < s1:
                totals[(r["label"], r["id"], r["car"])] += 10 ** (r["energy"] / 10) * w / rate
        if centre > log_end:
            tail += 1
        elif db(mix) > QUIET_DB and db(mix) > db(bound) + UNEXPLAINED_DB:
            unexplained.append((s / rate, db(mix), db(bound)))
        elif db(mix) > QUIET_DB and db(mix) > db(explained) + UNEXPLAINED_DB:
            coherent.append((s / rate, db(mix), db(explained)))
        if args.top:
            top = sorted(voices, key=lambda r: -r["energy"])[:args.top]
            names = "  ".join(f"{r['label']}#{r['id']}/car{r['car']}@{r['distance']:.0f}m {r['energy']:.1f}" for r in top)
            print(f"  {s / rate:6.1f}  mix {db(mix):6.1f}  voices {db(explained):6.1f}  {names}")
    print("  loudest voices of the range (energy dB over the range, label#id/car):")
    span = max(1e-9, (s1 - s0) / rate)
    for (label, vid, car), e in sorted(totals.items(), key=lambda kv: -kv[1])[:8]:
        print(f"    {db(e / span):6.1f}  {label}#{vid}/car{car}")
    for t, r in far[:10]:
        print(f"  far: {t:.1f} s {r['label']}#{r['id']} car {r['car']} at {r['distance']:.0f} m > max {r['max']:.0f} m, "
              f"{r['energy']:.1f} dB")
    for t, m, x in unexplained[:10]:
        print(f"  unexplained: {t:.1f} s mix {m:.1f} dB, coherent sum of voices {x:.1f} dB")
    if coherent:
        t, m, x = max(coherent, key=lambda c: c[1] - c[2])
        print(f"  coherent: {len(coherent)} windows above the voices' energy sum, most at {t:.1f} s "
              f"(mix {m:.1f} dB, energy sum {x:.1f} dB)")
    master = [m for m in load_master(tsv, rate) if s0 <= m[0] * rate < s1]
    limiter = min((m[1] for m in master), default=0.)
    if master:
        t, g, pk = min(master, key=lambda m: m[1])
        reduced = [m for m in master if m[1] < -0.1]
        print(f"  master: deepest gain {g:.1f} dB at {t:.1f} s (input peak {pk:.2f}); {len(reduced)} of "
              f"{len(master)} half seconds reduce more than 0.1 dB"
              + (f", first {reduced[0][0]:.1f} s, last {reduced[-1][0]:.1f} s" if reduced else ""))
    loads = [m for m in load_audio_load(tsv, rate) if s0 <= m[0] * rate < s1]
    load_max = max((m[1] for m in loads), default=0.)
    if loads:
        t, peak, _, _ = max(loads, key=lambda m: m[1])
        worst = max(m[2] for m in loads)
        busy = len([m for m in loads if m[1] >= 50.])
        print(f"  audio thread: load mean {sum(m[1] for m in loads) / len(loads):.1f} %, max {peak:.1f} % at "
              f"{t:.1f} s, slowest frame {worst:.0f} us, {busy} of {len(loads)} half seconds at 50 % or more; "
              f"headphone speakers rendered max {max(m[3] for m in loads)}, last {loads[-1][3]}")
    ok = not unexplained and not far and load_max < LOAD_FAIL
    print(f"verdict={'PASS' if ok else 'FAIL'} dir={folder} windows={len(range(s0, s1, w))} "
          f"unexplained={len(unexplained)} far_voices={len(far)} coherent={len(coherent)} tail={tail} "
          f"limiter_db={limiter:.1f} audio_load_max={load_max:.1f}")
    return ok


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("dir", nargs="+", help="recording folder (GRID_AUDIO_RECORD)")
    p.add_argument("--start", type=float, help="first second")
    p.add_argument("--end", type=float, help="last second")
    p.add_argument("--window", type=float, default=ROW_SECONDS, help="window length in seconds")
    p.add_argument("--top", type=int, default=0, help="list each window's N loudest voices")
    args = p.parse_args()
    ok = all([check(d, args) for d in args.dir])
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
