"""Compare the traces of the two programs of one race (grid-net-race trace=): how far each copy was from its owner's car in the same tick.

usage: py -I tools/net_race_compare.py A.tsv B.tsv

Its `jerk` lines say how evenly a car moves on the screen: the change of its movement from one tick to the
next, in cm, 99 % / 99.9 % / largest, and how often a minute it reaches 2, 5 and 10 cm. `own` is the car in
its owner's game, `copy` the same car in the other one; `alone` counts the copy's moments of 2 cm that its
owner's car does not have within 0.3 s.
"""
import csv
import math
import sys


def load(path):
    rows = {}
    with open(path, encoding="utf-8") as f:
        for r in csv.DictReader(f, delimiter="\t"):
            # The last line of a game that was ended is cut off.
            if None in r.values():
                continue
            v = [float(r[k]) for k in ("x", "y", "z", "fx", "fy", "fz", "vx", "vy", "vz")]
            rows[int(r["tick"]), int(r["car"])] = (r["owned"] == "1", v, r["touched"] == "1")
    return rows


def spread(values):
    if not values:
        return "-"
    values = sorted(values)
    return "/".join(f"{values[round((len(values) - 1) * s)]:.3f}" for s in (0.5, 0.95, 1))


DELTA = 0.016
REMOTE_LIMIT = 8.0


def jerks(rows, car, ticks):
    """Second differences of the drawn place, tick -> cm (grid-app `driving_state::Correction`)."""
    out, offset, rate, drawn = {}, [0.0] * 3, [0.0] * 3, []
    decay, last = math.exp(-12 * DELTA), None
    for t in ticks:
        v = rows[t, car][1]
        if last is None or t != last[0] + 1:
            offset, rate, drawn = [0.0] * 3, [0.0] * 3, []
        elif v[:3] != last[1][:3]:
            lead = [r + 12 * o for r, o in zip(rate, offset)]
            offset = [(o + l * DELTA) * decay for o, l in zip(offset, lead)]
            rate = [(r - 12 * l * DELTA) * decay for r, l in zip(rate, lead)]
            rest = [v[k] - last[1][k] - v[6 + k] * DELTA for k in range(3)]
            far = math.hypot(*rest)
            if far > REMOTE_LIMIT:
                offset, rate = [0.0] * 3, [0.0] * 3
            elif far >= 0.01:
                offset = [o - r for o, r in zip(offset, rest)]
        drawn = [*drawn[-2:], [v[k] + offset[k] for k in range(3)]]
        if len(drawn) == 3:
            out[t] = 100 * math.hypot(*(a - 2 * b + c for a, b, c in zip(*drawn)))
        last = (t, v)
    return out


def moments(found, limit):
    """Ticks that begin a moment: what comes within a quarter of a second is one."""
    begins, last = [], -999
    for t in sorted(t for t, j in found.items() if j >= limit):
        if t - last > 15:
            begins.append(t)
        last = t
    return begins


def report_jerks(sides, ticks):
    # The first seconds put the cars on the grid.
    ticks = ticks[125:]
    minutes = max(len(ticks) * DELTA / 60, 1e-9)
    for car in (0, 1):
        owner, other = sorted(sides, key=lambda s: not s[ticks[0], car][0])
        own, copy = jerks(owner, car, ticks), jerks(other, car, ticks)
        for name, found in (("own", own), ("copy", copy)):
            v = sorted(found.values())
            at = "/".join(f"{v[round((len(v) - 1) * s)]:.2f}" for s in (0.99, 0.999, 1))
            often = "/".join(f"{len(moments(found, limit)) / minutes:.1f}" for limit in (2, 5, 10))
            alone = ""
            if name == "copy":
                felt = [t for t, j in own.items() if j >= 2]
                only = [t for t in moments(copy, 2) if not any(abs(t - f) <= 19 for f in felt)]
                alone = f" alone_per_min={len(only) / minutes:.1f}"
            print(f"jerk {name} car{car} cm={at} per_min_2_5_10_cm={often}{alone}")


def main():
    sides = [load(p) for p in sys.argv[1:3]]
    both = set(sides[0]) & set(sides[1])
    ticks = sorted({t for t, car in both if car == 0} & {t for t, car in both if car == 1})
    touched = [t for t in ticks if any(s[t, 0][2] for s in sides)]
    # Ticks within 3 s after a contact in either world.
    near, last, contacts = set(), -9999, 0
    marks = set(touched)
    for t in ticks:
        if t in marks:
            contacts += t - last > 19
            last = t
        if t - last < 188:
            near.add(t)
    print(f"common ticks {len(ticks)}, contacts {contacts}, touched ticks here/there "
          + "/".join(str(sum(s[t, 0][2] for t in ticks)) for s in sides))
    for name, chosen in (("all", ticks), ("apart", [t for t in ticks if t not in near]), ("contact", sorted(near))):
        for car in (0, 1):
            miss, turn, speed = [], [], []
            for t in chosen:
                a, b = (s[t, car] for s in sides)
                assert a[0] != b[0], "both sides own the same car"
                miss.append(math.dist(a[1][:3], b[1][:3]))
                turn.append(math.degrees(math.acos(max(-1, min(1, sum(p * q for p, q in zip(a[1][3:6], b[1][3:6])))))))
                speed.append(math.dist(a[1][6:], b[1][6:]))
            print(f"{name:8}car{car} n={len(miss)} position_m={spread(miss)} heading_deg={spread(turn)} speed_ms={spread(speed)}")
    if len(ticks) > 200:
        report_jerks(sides, ticks)


if __name__ == "__main__":
    main()
