#!/usr/bin/env python3
"""AI loss matrix: headless races over routes x cars x seeds in parallel, with every loss, stall and Recovery episode (rows 30, 31, 41).

Runs target/release/grid-opponent-race as the game races: breakable props, deformation parameters,
driver characteristics and the race manager with the last car as the reference. A solo car is its own
reference: it gets the race-start and off-line grips of every AI car, but no catch-up or events.

    py -I tools/ai_loss_matrix.py                              solo survey of every shipped route
    py -I tools/ai_loss_matrix.py --cars 12 --seeds 0-5 --ticks 1875 --routes "europe/jarama/*"
    py -I tools/ai_loss_matrix.py --each --models lac,dbr,911 --routes "europe/le_mans/*"
    py -I tools/ai_loss_matrix.py --before OLD.tsv ...         also prints the change against OLD.tsv

A car is lost when it retired, was disqualified, or stalled (above 10 m/s, then below 3 m/s) before
its flag. The totals also give the cars out of the race: retired, disqualified or, in a field, below
half the median distance ("behind", the rule of the F1419-F1492 matrices). A stall alone can be a
bump the car drives away from. The reference car counts too.

The reference stands in for the player. Without --player-gap it races inside the field, and the race
manager's scripted mistakes happen close to other cars and more often; --player-gap 160 keeps it that
many metres behind the last rival, as in the recordings of the original (docs/AI_LIVE_ROWS_2026_12.md
section 7). Do not compare tables made with different gaps.
One TSV row per run goes to --out (under local/); traces are deleted unless --keep.
Runs longer than a minute take the gpu lock: tools/build_lock.ps1 -Gpu -HoldMinutes N py -I ...
"""
import argparse, concurrent.futures as cf, fnmatch, os, re, statistics, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TICK = 0.016
DETAIL = re.compile(r"^(\w+)/o([-\d.]+)/e([-\d.]+)/lt([-\d.]+)/.*?/arc([-\d.]+)/")


def private_dir():
    for d in (ROOT / "local",
              Path(subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--path-format=absolute", "--git-common-dir"],
                                  capture_output=True, text=True).stdout.strip()).parent / "local"):
        if (d / "body-contact-directions.bin").exists():
            return d
    sys.exit("no private parameter files (local/body-contact-directions.bin)")


def numbers(spec):
    out = []
    for part in spec.split(","):
        a, _, b = part.partition("-")
        out += range(int(a), int(b or a) + 1)
    return out


def analyse(path, cars, flag):
    """Per car: first stall (tick, arc) and Recovery episodes (tick, ticks, arc, line error)."""
    stalls, episodes = {}, {i: [] for i in range(cars)}
    fast, slow, last = [None] * cars, [0] * cars, [None] * cars
    with open(path) as f:
        next(f)
        for line in f:
            c = line.rstrip("\n").split("\t")
            tick = int(c[0])
            for i in range(cars):
                k = 1 + 8 * i
                v, m = float(c[k + 3]), DETAIL.match(c[k + 7])
                if v > 10:
                    fast[i] = tick
                if v < 3 and fast[i] is not None and i not in stalls and tick < flag.get(i, 1 << 30):
                    stalls[i] = (tick, float(m[5]) if m else -1.0)
                b = m[1] if m else c[k + 7]
                if b.startswith("Recover") and tick < flag.get(i, 1 << 30):
                    if last[i] == b:
                        episodes[i][-1][1] += 1
                    else:
                        episodes[i].append([tick, 1, float(m[5]) if m else -1.0, float(m[3]) if m else 0.0, b])
                last[i] = b
    return stalls, episodes


def run(job, a, private):
    route, sub, cars, seed, models = job
    name = "%s-%d-%dc-s%d" % (route.replace("tracks/", "").replace("/", "_"), sub, cars, seed)
    if a.each:
        name += "-" + models
    trace = "%s/%s.tsv" % (a.work, name)
    env = dict(os.environ, GRID_DYNAMIC_PROPS="1", GRID_FIELD_TRACE=trace, GRID_FIELD_DETAIL="1",
               GRID_AI_SEED_OFFSET=str(seed), GRID_RACE_LAPS=str(a.laps),
               GRID_DEFORMATION_PARAMETERS=str(private / "deformation-parameters.bin"),
               GRID_AI_CHARACTERISTICS=str(private / "ai-driver-characteristics.tsv"))
    if not a.no_manager:
        env["GRID_REFERENCE_CAR"] = str(cars - 1)
        if a.player_gap:
            env["GRID_REFERENCE_GAP"] = str(a.player_gap)
    cmd = [a.exe, "--route", route, "--subroute", str(sub)]
    if models:
        cmd += ["--cars", models]
    cmd += [a.root, str(private / "body-contact-directions.bin"), str(private / "body-impact-parameters.bin"),
            str(cars), str(a.ticks), "ai"]
    t = time.time()
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, env=env, cwd=ROOT, timeout=a.timeout)
        out, code = p.stdout + p.stderr, p.returncode
    except subprocess.TimeoutExpired:
        out, code = "timeout", 124
    if a.keep:
        (ROOT / a.work / (name + ".txt")).write_text(out)
    r = dict(name=name, route=route.replace("tracks/", ""), sub=sub, cars=cars, seed=seed, seconds=time.time() - t,
             lost={}, laps="", error="", recovery={}, contacts=0)
    if code:
        r["error"] = (out.strip().splitlines() or ["exit %d" % code])[-1][:120]
    flag = {int(i): int(t) for t, i in re.findall(r"^finish tick=(\d+) car(\d+)", out, re.M)}
    chequered = re.search(r"^flag chequered_flag tick=(\d+)", out, re.M)
    if cars == 1 and chequered:
        flag[0] = int(chequered[1])
    if not code:
        stalls, r["recovery"] = analyse(ROOT / trace, cars, flag)
        for i, (tick, arc) in stalls.items():
            r["lost"][i] = "stall@%d/arc%.0f" % (tick, arc)
        for tick, i, why in re.findall(r"^retire tick=(\d+) car(\d+) reason=(\S+)", out, re.M):
            r["lost"][int(i)] = "%s@%s" % (why, tick) + ("(%s)" % r["lost"][int(i)] if int(i) in r["lost"] else "")
        for i in re.findall(r"^disqualified tick=\d+ car(\d+)", out, re.M):
            r["lost"].setdefault(int(i), "disqualified")
        cov = {int(i): float(v) for i, v in re.findall(r"^car(\d+) valid_laps=.*? laps_covered=(\S+)", out, re.M)}
        half = statistics.median(cov.values()) / 2 if len(cov) > 1 else 0
        for i, v in cov.items():
            if v < half and (r["lost"].get(i, "stall@").startswith("stall@")):
                r["lost"][i] = "behind(%s)" % r["lost"].get(i, "")
        laps = re.search(r"^car0 valid_laps=(\d+).*?lap_times=\[(.*?)\]", out, re.M)
        if laps:
            r["laps"] = "%s laps %s" % (laps[1], "/".join("%.2f" % float(x) for x in laps[2].split(",") if x.strip()))
        c = re.search(r"car_contacts=(\d+)", out)
        r["contacts"] = int(c[1]) if c else 0
    if not a.keep and (ROOT / trace).exists():
        (ROOT / trace).unlink()
    return r


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--exe", default=str(ROOT / "target/release/grid-opponent-race.exe"))
    p.add_argument("--root", default=os.environ.get("GRID_GAME_ROOT", "C:/Program Files (x86)/Steam/steamapps/common/Grid"))
    p.add_argument("--routes", default="*/*/route_*", help="comma-separated globs under tracks/")
    p.add_argument("--subroutes", default="0")
    p.add_argument("--cars", default="1")
    p.add_argument("--seeds", default="0")
    p.add_argument("--models", default="", help="STEM[,STEM...] for the grid slots")
    p.add_argument("--each", action="store_true", help="one run per --models car, not one field of them")
    p.add_argument("--no-manager", action="store_true", help="leave the race manager out (no off-line grip)")
    p.add_argument("--player-gap", type=float, default=0, help="keep the reference car M metres behind the last rival")
    p.add_argument("--laps", type=int, default=2)
    p.add_argument("--ticks", type=int, default=16000)
    p.add_argument("--jobs", type=int, default=8)
    p.add_argument("--timeout", type=int, default=600)
    p.add_argument("--work", default="local/ai-matrix")
    p.add_argument("--out", default="")
    p.add_argument("--before", default="")
    p.add_argument("--keep", action="store_true")
    p.add_argument("--all", action="store_true", help="print clean runs too")
    a = p.parse_args()
    a.exe = str((ROOT / a.exe).resolve())
    private = private_dir()
    (ROOT / a.work).mkdir(parents=True, exist_ok=True)
    routes = sorted(d.relative_to(a.root).as_posix() for d in Path(a.root, "tracks").glob("*/*/route_*") if d.is_dir())
    routes = [r for r in routes if not r.startswith("tracks/frontend/")
              and any(fnmatch.fnmatch(r[7:], g) for g in a.routes.split(","))]
    if not routes:
        sys.exit("no route under tracks/ matches --routes " + a.routes)
    fields = a.models.split(",") if a.each else [a.models]
    jobs = [(r, s, c, k, m) for r in routes for s in numbers(a.subroutes) for c in numbers(a.cars) for k in numbers(a.seeds) for m in fields]
    t = time.time()
    with cf.ThreadPoolExecutor(a.jobs) as pool:
        rows = list(pool.map(lambda j: run(j, a, private), jobs))
    out = Path(ROOT / (a.out or a.work + "/matrix.tsv"))
    with open(out, "w") as f:
        f.write("name\tlost\tcontacts\tlaps\trecovery_ticks\tdetail\terror\n")
        for r in rows:
            f.write("%s\t%d\t%d\t%s\t%d\t%s\t%s\n" % (
                r["name"], len(r["lost"]), r["contacts"], r["laps"],
                sum(e[1] for x in r["recovery"].values() for e in x),
                " ".join("car%d:%s" % kv for kv in sorted(r["lost"].items())), r["error"]))
    before = {}
    if a.before:
        before = {l.split("\t")[0]: int(l.split("\t")[1]) for l in Path(a.before).read_text().splitlines()[1:]}
    for r in rows:
        rec = ["car%d %s@%d x%d arc%.0f e%.1f" % (i, e[4], e[0], e[1], e[2], e[3]) for i, x in r["recovery"].items() for e in x if e[1] >= 30]
        if r["lost"] or r["error"] or (rec and r["cars"] == 1) or a.all:
            was = " (was %d)" % before[r["name"]] if r["name"] in before else ""
            print("%-34s lost %d%s %s %s %s %s" % (r["name"], len(r["lost"]), was, r["laps"] if r["cars"] == 1 else "",
                  " ".join("car%d:%s" % kv for kv in sorted(r["lost"].items())), "; ".join(rec[:4]) if r["cars"] == 1 else "", r["error"]))
    lost, bad = sum(len(r["lost"]) for r in rows), sum(bool(r["error"]) for r in rows)
    gone = sum(not v.startswith("stall@") for r in rows for v in r["lost"].values())
    others = sum(not v.startswith("stall@") and i != r["cars"] - 1 for r in rows for i, v in r["lost"].items())
    print("total: %d runs, %d cars lost (%d out of the race, %d without the reference car) in %d runs, %d errors, %d contacts, %.0f s; %s" % (
        len(rows), lost, gone, others, sum(bool(r["lost"]) for r in rows), bad, sum(r["contacts"] for r in rows), time.time() - t, out))
    if before:
        print("before: %d cars lost in the same runs" % sum(before.get(r["name"], 0) for r in rows))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
