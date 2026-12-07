"""Matching-rate trial helpers for the objdiff track: seeded sample draw and a one-unit diff loop.

The trial of docs/re/OBJDIFF_PILOT.md ("Matching rate") measures how fast hand-written C++ reaches
byte-exact matches against MSVC 8.0 SP1 inside the report's scope. Subcommands:

  sample   draw the trial sample from the scope of a units file: every function of the master
           function table inside `scope.ranges`, minus the units already in the file, split into
           size bins (small < 100 B, medium 100-399 B, large 400-1500 B) and report categories;
           `random.Random(SEED).sample` of each sorted (bin, category) population, so the draw is
           reproducible and not chosen by hand. Writes local/match-trial/sample.tsv
  one      extract the reference object of one unit, compile its source alone with the main
           compiler and print objdiff's instruction diff and match per function (output and the
           diff JSON stay under local/match-trial/, they hold original instructions)
  clock    append a start/stop line for a function to local/match-trial/clock.tsv (wall-clock
           minutes per function for the rate)

  py -I tools/re/match_trial.py sample docs/re/objdiff_pilot/units.json --seed 20261207
  py -I tools/re/match_trial.py one docs/re/objdiff_pilot/units.json n01_example
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import random
import subprocess
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import objdiff_pilot as op  # noqa: E402
import re_common as rc  # noqa: E402

LOCAL = Path(__file__).resolve().parents[2] / "local" / "match-trial"
BINS = (("small", 1, 99), ("medium", 100, 399), ("large", 400, 1500))


def load(units: Path) -> dict:
    cfg = json.loads(units.read_text(encoding="utf-8"))
    cfg["_src"] = units.resolve().parent
    return cfg


def cmd_sample(cfg: dict, a) -> int:
    sizes = op.function_table()
    regions = op.load_regions()
    taken = {rc.parse_addr(f["address"]) for u in cfg["units"] for f in u["functions"]}
    quota = dict(zip([c["id"] for c in cfg["scope"]["categories"]], a.quota))
    rng = random.Random(a.seed)
    rows = []
    for bin_name, lo, hi in BINS:
        for cat, n in quota.items():
            pop = sorted(x for x, s in sizes.items() if op.in_scope(cfg, x) and x not in taken
                         and lo <= s <= hi and op.category_of(cfg, regions, x) == cat)
            for addr in rng.sample(pop, n):
                rows.append((bin_name, cat, addr, sizes[addr], len(pop)))
    LOCAL.mkdir(parents=True, exist_ok=True)
    out = LOCAL / "sample.tsv"
    out.write_text("bin\tcategory\taddress\tbytes\tpopulation\n" + "".join(
        f"{b}\t{c}\t{rc.fmt(x)}\t{s}\t{p}\n" for b, c, x, s, p in rows))
    for b, c, x, s, p in rows:
        print(f"{b:6s} {c:8s} {rc.fmt(x)} {s:5d} B  (of {p})")
    print(f"sample: seed {a.seed}, quota {quota} per bin, {len(rows)} functions, "
          f"{sum(r[3] for r in rows)} bytes -> {out}")
    return 0


def instr_text(entry: dict, symbols: list) -> str:
    ins = entry.get("instruction")
    if not ins:
        return ""
    text = ins.get("formatted", "")
    rel = ins.get("relocation")
    if rel:
        t = rel.get("target_symbol")
        name = symbols[t].get("name", t) if isinstance(t, int) and t < len(symbols) else t
        text += f"  <{name}>"
    return text


def cmd_one(cfg: dict, a) -> int:
    unit = next((u for u in cfg["units"] if u["name"] == a.unit), None)
    if unit is None:
        raise SystemExit(f"no unit {a.unit}")
    pe = rc.PE()
    cap = rc.import_capstone()
    cs = cap.Cs(cap.CS_ARCH_X86, cap.CS_MODE_32)
    cs.detail = True
    sizes = op.function_table()
    namer = op.Namer(pe, cfg.get("symbols", {}))
    fixups = op.base_relocations(pe)
    funcs = []
    for f in unit["functions"]:
        addr = rc.parse_addr(f["address"])
        code, relocs = op.delink(pe, cs, fixups, namer, addr, sizes[addr])
        funcs.append((f["symbol"], code, relocs))
    work = LOCAL / "one"
    work.mkdir(parents=True, exist_ok=True)
    ref = work / f"{unit['name']}.ref.obj"
    op.write_coff(ref, funcs)
    _, comp = op.compiler(cfg, None)
    src = cfg["_src"] / unit["source"]
    cand = work / f"{unit['name']}.obj"
    lines = ["@echo off", f'set "PATH={";".join(map(op.expand, comp["path"]))};%PATH%"',
             f'set "INCLUDE={";".join(map(op.expand, comp["include"]))}"',
             f'{comp["cl"]} /nologo /c {" ".join(comp["flags"] + a.extra)} /Fo"{cand}" "{src}"']
    bat = work / "one.bat"
    bat.write_text("\r\n".join(lines) + "\r\n")
    res = subprocess.run(["cmd", "/c", str(bat)], capture_output=True, text=True, cwd=work)
    if res.returncode:
        print(res.stdout + res.stderr)
        return 1
    cli = op.expand(cfg["objdiff_cli"])
    for sym, code, _ in funcs:
        out = work / f"{unit['name']}.{re.sub(r'[^A-Za-z0-9_]+', '_', sym).strip('_')[:40]}.diff.json"
        r = subprocess.run([cli, "diff", "-1", str(ref), "-2", str(cand), "-o", str(out), sym],
                           capture_output=True, text=True)
        if r.returncode:
            print(f"diff FAIL {sym}: {r.stderr.strip()[:300]}")
            return 1
        d = json.loads(out.read_text())
        left = next((x for x in d["left"]["symbols"] if x.get("name") == sym), None)
        right = next((x for x in d["right"]["symbols"] if x.get("name") == sym), None)
        pct = (left or {}).get("match_percent", 0.0)
        if right is None:
            print(f"{sym}: candidate symbol missing; candidate has "
                  + ", ".join(x["name"] for x in d["right"]["symbols"] if x.get("kind") == "SYMBOL_FUNCTION"))
            continue
        li, ri = left.get("instructions", []), right.get("instructions", [])
        if not a.quiet:
            for x, y in zip(li, ri):
                k = x.get("diff_kind") or y.get("diff_kind") or ""
                mark = {"": " ", "DIFF_ARG_MISMATCH": "~", "DIFF_REPLACE": "|", "DIFF_DELETE": "<",
                        "DIFF_INSERT": ">", "DIFF_OP_MISMATCH": "!"}.get(k, "?")
                if a.diff_only and mark == " ":
                    continue
                print(f"{mark} {instr_text(x, d['left']['symbols'])[:58]:58s} | "
                      f"{instr_text(y, d['right']['symbols'])[:58]}")
        print(f"{unit['name']} {sym}: {len(code)} B ref, {right.get('size')} B cand, match {pct:.2f}%")
    return 0


def cmd_clock(_cfg: dict, a) -> int:
    LOCAL.mkdir(parents=True, exist_ok=True)
    path = LOCAL / "clock.tsv"
    if not path.exists():
        path.write_text("time\tunit\tevent\tnote\n")
    now = dt.datetime.now().isoformat(timespec="seconds")
    with path.open("a") as f:
        f.write(f"{now}\t{a.unit}\t{a.event}\t{' '.join(a.note)}\n")
    print(f"{now} {a.unit} {a.event}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("cmd", choices=["sample", "one", "clock"])
    ap.add_argument("units", type=Path)
    ap.add_argument("unit", nargs="?")
    ap.add_argument("event", nargs="?")
    ap.add_argument("note", nargs="*")
    ap.add_argument("--seed", type=int, default=20261207)
    ap.add_argument("--quota", type=int, nargs="+", default=[8, 2, 2],
                    help="functions per bin for each scope category, in units-file order")
    ap.add_argument("--extra", nargs="*", default=[], help="extra cl flags for `one` (experiments)")
    ap.add_argument("--diff-only", action="store_true")
    ap.add_argument("--quiet", action="store_true")
    a = ap.parse_args()
    cfg = load(a.units)
    return {"sample": cmd_sample, "one": cmd_one, "clock": cmd_clock}[a.cmd](cfg, a)


if __name__ == "__main__":
    sys.exit(main())
