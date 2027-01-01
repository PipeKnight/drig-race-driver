"""Hash headless races on this system and compare the hashes of two systems.

    py -I tools/race_hashes.py run OUT.tsv [--jobs N] [--only TEXT] [--no-soak]
    py -I tools/race_hashes.py compare WINDOWS.tsv LINUX.tsv

`run` needs release builds of grid-opponent-race and grid-soak. It runs the four races of
tools/identity.tsv, a table of other tracks, fields and seeds (every private parameter file set) and
`grid-soak quick`, and writes one line per race: its name, the sha256 of the output with the hash of
all bodies (grid-soak: the digest of the final state) and the seconds. The same source has to give the same file on every
system (docs/TOOLCHAIN.md "The same race on every system"). `compare` lists the races that differ and
exits 1 if there are any. Python standard library only.

Inputs as in tools/prepush.ps1: GRID_GAME_ROOT, GRID_CONTACT_DIRECTIONS, GRID_BODY_EVENT_PARAMETERS,
GRID_DEFORMATION_PARAMETERS and GRID_AI_CHARACTERISTICS.
"""

import argparse
import concurrent.futures
import hashlib
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OPTIONAL = ("GRID_DEFORMATION_PARAMETERS", "GRID_AI_CHARACTERISTICS")
NEEDED = ("GRID_GAME_ROOT", "GRID_CONTACT_DIRECTIONS", "GRID_BODY_EVENT_PARAMETERS") + OPTIONAL
# Tracks of every kind (club, street, oval, point to point) with other fields than the identity races.
TRACKS = [
    ("spa", "tracks/europe/spa_francorchamps/route_0", "", 12, 6000),
    ("lemans", "tracks/europe/le_mans/route_0", "", 12, 6000),
    ("nurburgring", "tracks/europe/nurburgring/route_0", "--cars bmw,lac", 12, 6000),
    ("sanfrancisco", "tracks/usa/san_fran/route_0", "--cars stk", 10, 6000),
    ("washington", "tracks/usa/washington/route_0", "", 12, 6000),
    ("okutama", "tracks/japan/okutama/route_0", "--cars bmw", 8, 6000),
]
SEEDS = (0, 1, 2)


def program(name, target):
    path = target / (name + (".exe" if os.name == "nt" else ""))
    if not path.is_file():
        sys.exit(f"race_hashes: {path} is missing: build it in the release profile first")
    return str(path)


def scenarios():
    """(name, arguments after the three input files, set the optional files, extra environment)"""
    for line in (ROOT / "tools/identity.tsv").read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#") and not line.startswith("name\t"):
            name, arguments, env, _ = line.split("\t")
            yield name, arguments.split(), env != "-", {}
    for name, route, options, cars, ticks in TRACKS:
        for seed in SEEDS:
            arguments = ["--route", route, *options.split(), str(cars), str(ticks), "ai"]
            extra = {"GRID_AI_SEED_OFFSET": str(seed), "GRID_DYNAMIC_PROPS": "1", "GRID_BODY_HASH": "1"}
            yield f"{name}-seed{seed}", arguments, True, extra


def race(binary, scenario):
    name, arguments, optional, extra = scenario
    env = {k: v for k, v in os.environ.items() if not k.startswith("GRID_")}
    env.update(extra)
    if optional:
        env.update({k: os.environ[k] for k in OPTIONAL})
    files = [os.environ[k] for k in NEEDED[:3]]
    start = time.time()
    done = subprocess.run([binary, *files, *arguments], env=env, capture_output=True)
    if done.returncode:
        tail = done.stderr.decode("utf-8", "replace").strip().splitlines()[-1:]
        return name, f"failed: exit {done.returncode} {' '.join(tail)[:200]}", time.time() - start
    # The hash of every body's state in every tick goes to standard error (GRID_BODY_HASH).
    bodies = [line for line in done.stderr.splitlines() if line.startswith(b"body_hash")]
    return name, hashlib.sha256(b"\n".join([done.stdout, *bodies])).hexdigest(), time.time() - start


def soak(binary, folder):
    done = subprocess.run([binary, "quick", "--out", str(folder)], cwd=ROOT, capture_output=True)
    rows = []
    for table in sorted(folder.glob("*.tsv")):
        lines = table.read_text(encoding="utf-8").splitlines()
        head = lines[0].split("\t") if lines else []
        if "digest" in head and "seed" in head:
            for line in lines[1:]:
                row = dict(zip(head, line.split("\t")))
                rows.append((f"soak-{int(row['seed']):03}", f"{row['status']} {row['digest']}", float(row["seconds"])))
    if not rows:
        tail = done.stdout.decode("utf-8", "replace").splitlines()[-3:]
        rows.append(("soak", f"failed: exit {done.returncode} {' '.join(tail)[:200]}", 0.0))
    return rows


def run(args):
    missing = [k for k in NEEDED if not os.environ.get(k)]
    if missing:
        sys.exit(f"race_hashes: set {', '.join(missing)}")
    target = Path(args.target)
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    binary = program("grid-opponent-race", target)
    chosen = [s for s in scenarios() if not args.only or args.only in s[0]]
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        rows = list(pool.map(lambda s: race(binary, s), chosen))
    if not args.no_soak and not args.only:
        rows += soak(program("grid-soak", target), out.with_suffix(".soak").resolve())
    out.write_text("".join(f"{n}\t{h}\t{s:.1f}\n" for n, h, s in rows), encoding="utf-8", newline="\n")
    failed = [r for r in rows if r[1].startswith("failed")]
    for name, why, _ in failed:
        print(f"{name}: {why}")
    print(f"race_hashes: {len(rows)} races, {len(failed)} failed, {out}")
    return bool(failed)


def compare(args):
    tables = []
    for path in (args.first, args.second):
        lines = Path(path).read_text(encoding="utf-8").splitlines()
        tables.append({row[0]: row[1] for row in (line.split("\t") for line in lines) if len(row) >= 2})
    first, second = tables
    names = list(dict.fromkeys([*first, *second]))
    different = [n for n in names if first.get(n) != second.get(n) or first[n].startswith("failed")]
    for name in different:
        print(f"{name}: {first.get(name, 'missing')[:40]} / {second.get(name, 'missing')[:40]}")
    print(f"race_hashes: {len(names) - len(different)} of {len(names)} races are equal")
    return bool(different) or not names


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    r = commands.add_parser("run")
    r.add_argument("out")
    r.add_argument("--jobs", type=int, default=4)
    r.add_argument("--only", help="only the races whose name contains this text, without grid-soak")
    r.add_argument("--no-soak", action="store_true")
    r.add_argument("--target", default=str(ROOT / "target/release"), help="folder of the two programs")
    c = commands.add_parser("compare")
    c.add_argument("first")
    c.add_argument("second")
    args = parser.parse_args()
    sys.exit(run(args) if args.command == "run" else compare(args))


if __name__ == "__main__":
    main()
