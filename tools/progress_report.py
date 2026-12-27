"""Measure DRIG progress (original features, code, scenarios) and write docs/progress: JSON, badges, history, charts.

Code numbers need the private local/re-cache/functions.tsv (main checkout, Ghidra master analysis);
everything written is aggregated: totals per class, group, subsystem and status, never addresses of
single functions, names, strings or code. docs/PROGRESS.md defines every number.

  py -I tools/re/derive_code_regions.py        # first, when functions.tsv or the signatures changed
  py -I tools/progress_report.py --scenarios local/progress/scenarios-local.json
                                               # measure, rewrite docs/progress, append history
  py -I tools/progress_report.py --summary     # Markdown summary of the committed numbers (CI)
  py -I tools/progress_report.py --check       # badges, charts and figures match the committed JSON (CI)
  py -I tools/progress_report.py --releases    # first add newly published GitHub releases to releases.tsv (needs gh)
  py -I tools/progress_report.py --stale       # is the newest GitHub release measured yet? (push_main asks)

The original's features come from docs/progress/features.tsv (tools/progress_features.py). A measurement
stores their totals and their dated series in progress.json, so an edited line shows in the pictures and
figures from the next measurement on. The pictures are drawn by tools/progress_chart.py.

docs/progress/matching.tsv holds one row per objdiff push (docs/re/OBJDIFF_PILOT.md): exact code
bytes of the published Neon-library report and its scope. The chart draws it as a percentage; --check
also requires its last row to equal docs/re/objdiff_pilot/report.json. Add the row with each push.
Each measurement also adds a row dated that day with entry "measured" (one per day), so the series
reaches the date of the release measurement like the other lines.

Status of a function (highest that holds), from the symbols.tsv func/label rows inside it:
  verified    a row with a Rust port (not grid-probes) and confidence [V]
  ported      a row with a Rust port (not grid-probes)
  documented  a row citing a project doc
  unknown     no row
"""
from __future__ import annotations

import argparse
import bisect
import csv
import datetime as dt
import json
import re
import shutil
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools" / "re"))
sys.path.insert(0, str(ROOT / "tools"))
import progress_chart  # noqa: E402
import progress_features  # noqa: E402
import re_common as rc  # noqa: E402
import subsystems  # noqa: E402

OUT = ROOT / "docs" / "progress"
REGIONS = ROOT / "docs" / "re" / "code_regions.tsv"
MATCHING = OUT / "matching.tsv"
MATCH_REPORT = ROOT / "docs" / "re" / "objdiff_pilot" / "report.json"
MATCHING_COLUMNS = ["date", "entry", "matched_code", "total_code"]
PROGRESS_DOC = ROOT / "docs" / "PROGRESS.md"
README = ROOT / "README.md"  # its figures are written only when it has the progress:readme markers
RELEASES = OUT / "releases.tsv"
RELEASE_TAG = re.compile(r"v\d+\.\d+\.\d+")  # player releases, not previews or packaging updates
SCENARIO_RUNS = "https://github.com/PipeKnight/drig-race-driver/actions/workflows/scenario-progress.yml"
STATUSES = ("unknown", "documented", "ported", "verified")
HISTORY_COLUMNS = ["date", "revision", "game_bytes", "documented_pct", "ported_pct", "verified_pct",
                   "content_pct", "scenarios_passed", "scenarios_total", "source", "features_pct"]
CLASS_TITLES = {"game": "Game code", "replaced": "Replaced by the engine (Bevy, Rust readers)",
                "library": "Third-party and runtime libraries", "generated": "Compiler-generated initializers"}


# ----------------------------------------------------------------------------- measurement

def load_functions() -> list[tuple[int, int]]:
    """(entry, size), sorted; size capped at the next entry, as in derive_code_regions.py."""
    rows = []
    for line in (rc.cache_dir() / "functions.tsv").read_text(encoding="utf-8").splitlines()[1:]:
        e, end, _name, _src = line.split("\t")
        rows.append((int(e, 16), int(end, 16)))
    rows.sort()
    return [(e, max(1, min(end + 1, rows[i + 1][0] if i + 1 < len(rows) else end + 1) - e))
            for i, (e, end) in enumerate(rows)]


def load_regions() -> list[tuple[int, int, str]]:
    with REGIONS.open(encoding="utf-8", newline="") as f:
        return [(int(r["start"], 16), int(r["end"], 16), r["group"]) for r in csv.DictReader(f, delimiter="\t")]


def is_port(port: str) -> bool:
    return bool(port) and port != "not ported" and "grid-probes" not in port


def row_status(row: dict) -> str:
    if is_port(row["port"]):
        return "verified" if row["confidence"] == "[V]" else "ported"
    return "documented" if "docs/" in row["doc"] else "unknown"


def per_function(funcs, symbols):
    """Status index and direct subsystem (or None) of each function."""
    entries = [e for e, _ in funcs]
    status = [0] * len(funcs)
    votes: list[Counter] = [Counter() for _ in funcs]
    for row in symbols:
        if row["kind"] not in ("func", "label"):
            continue
        try:
            a = rc.parse_addr(row["address"])
        except ValueError:
            continue
        i = bisect.bisect_right(entries, a) - 1
        if i < 0 or a >= entries[i] + funcs[i][1]:
            continue
        status[i] = max(status[i], STATUSES.index(row_status(row)))
        sub = subsystems.subsystem_of(row["doc"])
        if sub:
            votes[i][sub] += 1
    direct = [v.most_common(1)[0][0] if v else None for v in votes]
    return status, direct


def fill_subsystems(groups, direct):
    """Game functions without a direct subsystem take their nearest direct neighbour's inside the
    same game run (midpoint split, like the region fill); a run with none stays "other"."""
    out = list(direct)
    i, n = 0, len(groups)
    while i < n:
        j = i
        while j < n and groups[j] == groups[i]:
            j += 1
        if groups[i] == "game":
            known = [k for k in range(i, j) if direct[k]]
            for k in range(i, j):
                if out[k]:
                    continue
                p = bisect.bisect_left(known, k)
                cands = [known[q] for q in (p - 1, p) if 0 <= q < len(known)]
                out[k] = direct[min(cands, key=lambda c: abs(c - k))] if cands else "other"
        i = j
    return out


def measure_code(symbols: list[dict] | None = None) -> dict:
    """symbols: rows like symbols.tsv (default: the committed file); progress_backfill.py passes mined rows."""
    funcs = load_functions()
    regions = load_regions()
    starts = [s for s, _, _ in regions]
    groups = []
    for e, _ in funcs:
        r = bisect.bisect_right(starts, e) - 1
        groups.append(regions[r][2] if r >= 0 and e < regions[r][1] else "game")
    status, direct = per_function(funcs, rc.read_symbols() if symbols is None else symbols)
    subs = fill_subsystems(groups, direct)

    def blank():
        return {"functions": 0, "bytes": 0, **{s: {"functions": 0, "bytes": 0} for s in STATUSES}}

    classes, grps, subsys = defaultdict(blank), defaultdict(blank), defaultdict(blank)
    direct_sub = Counter()
    for (e, size), g, st, sub, d in zip(funcs, groups, status, subs, direct):
        cls = g.split("/")[0]
        buckets = [classes[cls], grps[g]] + ([subsys[sub]] if cls == "game" else [])
        for b in buckets:
            b["functions"] += 1
            b["bytes"] += size
            b[STATUSES[st]]["functions"] += 1
            b[STATUSES[st]]["bytes"] += size
        if cls == "game" and d:
            direct_sub["functions"] += 1
            direct_sub["bytes"] += size
    total = sum(s for _, s in funcs)
    game = classes["game"]
    return {
        "functions": len(funcs),
        "bytes": total,
        "classes": dict(sorted(classes.items())),
        "groups": dict(sorted(grps.items())),
        "subsystems": {k: {"title": subsystems.SUBSYSTEMS[k], **subsys[k]}
                       for k in subsystems.SUBSYSTEMS if k in subsys},
        "subsystem_direct_share_bytes": round(100 * direct_sub["bytes"] / game["bytes"], 1),
        "game": headline(game),
    }


def headline(bucket: dict) -> dict:
    """Cumulative percentages by bytes and by count: documented includes ported and verified."""
    out = {}
    for unit in ("bytes", "functions"):
        for k, s in enumerate(STATUSES[1:], 1):
            n = sum(bucket[x][unit] for x in STATUSES[k:])
            out[f"{s}_pct_{unit}"] = round(100 * n / bucket[unit], 2)
    return out


def measure_features() -> dict:
    items = progress_features.read()
    bad = progress_features.errors(items)
    if bad:
        raise SystemExit("features.tsv: " + "; ".join(bad[:5]))
    today = dt.date.today().isoformat()
    return {**progress_features.measure(items), "series": [[d, v] for d, v in progress_features.series(items) if d <= today]}


CODE_LINES = OUT / "code-lines.tsv"
RUST_GROUPS = {
    "app": "The app: graphics, menus, HUD, controls, sound playback",
    "sim": "The simulation: cars, opponents, damage, rules, career, sound logic",
    "formats": "Readers for the original's files",
    "tests": "Automated tests",
    "programs": "Research and diagnostic programs",
}
TEST_FILE = re.compile(r"/tests?/|(^|[/_])tests?\.rs$")


def rust_group(path: str) -> str:
    """The group of a file under crates/; test modules inside a file are taken out by rust_lines."""
    if path.startswith("crates/grid-probes/") or "/src/bin/" in path or "/examples/" in path or path == "crates/grid-tools/src/main.rs":
        return "programs"
    if TEST_FILE.search(path):
        return "tests"
    return {"crates/grid-app": "app", "crates/grid-formats": "formats"}.get("/".join(path.split("/")[:2]), "sim")


def rust_lines(text: str) -> tuple[int, int]:
    """(code, test) lines of one file: no blank lines, no comment lines, `#[cfg(test)] mod name { }` counted as test."""
    code = test = 0
    marked, end = False, None  # end: the line that closes the test module we are in
    for line in text.splitlines():
        s = line.strip()
        counts = bool(s) and not s.startswith("//")
        if end is not None:
            test += counts
            if line.rstrip() == end:
                end = None
            continue
        if not counts:
            continue
        if marked and re.match(r"(pub(\([a-z]+\))? )?mod \w+ \{$", s):
            test += 2  # this line and its #[cfg(test)]
            code -= 1
            marked, end = False, line[: len(line) - len(line.lstrip())] + "}"
            continue
        code += 1
        if s == "#[cfg(test)]":
            marked = True
        elif not s.startswith("#["):
            marked = False
    return code, test


_COUNTED: dict[str, tuple[int, int]] = {}  # blob id -> rust_lines; most files stay the same from day to day


def count_rust(rev: str) -> dict | None:
    """Lines per group of the Rust source under crates/ at a commit or tag; None when this clone does not have it."""
    tree = subprocess.run(["git", "ls-tree", "-r", "-z", rev, "--", "crates"], cwd=ROOT, capture_output=True)
    if tree.returncode:
        return None
    entries = [e.split("\t", 1) for e in tree.stdout.decode("utf-8").split("\0") if e.endswith(".rs")]
    files = [(path, meta.split()[2]) for meta, path in entries]
    new = sorted({sha for _, sha in files} - _COUNTED.keys())
    blob = subprocess.run(["git", "cat-file", "--batch"], cwd=ROOT, capture_output=True, check=True,
                          input="".join(sha + "\n" for sha in new).encode()).stdout if new else b""
    at = 0
    for sha in new:
        head_end = blob.index(b"\n", at)
        size = int(blob[at:head_end].split()[-1])
        _COUNTED[sha] = rust_lines(blob[head_end + 1: head_end + 1 + size].decode("utf-8", "replace"))
        at = head_end + size + 2
    out = {"files": len(files), "lines": 0, "groups": dict.fromkeys(RUST_GROUPS, 0)}
    for path, sha in files:
        code, test = _COUNTED[sha]
        group = rust_group(path)
        out["groups"][group] += code
        out["groups"]["programs" if group == "programs" else "tests"] += test
        out["lines"] += code + test
    return out


def read_code_lines() -> list[dict]:
    if not CODE_LINES.exists():
        return []
    with CODE_LINES.open(encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f, delimiter="\t"))


def update_code_lines(rev: str, date: str) -> None:
    """One row per day with commits, from the first Rust file on: the last commit of the day on the main line.

    Only days that are missing are counted, plus the last recorded one, which may have grown since."""
    rows = {r["date"]: r for r in read_code_lines()[:-1] if r["date"] < date}
    log = subprocess.run(["git", "log", "--first-parent", "--format=%cs %H", rev], cwd=ROOT, capture_output=True,
                         text=True, check=True).stdout.split("\n")
    days = {}
    for line in filter(None, log):
        d, sha = line.split()
        days.setdefault(d, sha)  # newest first
    days[date] = rev
    for d in sorted(days):
        if d <= date and d not in rows:
            n = count_rust(days[d])
            if n and n["lines"]:
                rows[d] = {"date": d, **{k: str(v) for k, v in n["groups"].items()}}
    CODE_LINES.write_text("\t".join(["date", *RUST_GROUPS]) + "\n" + "".join(
        "\t".join(rows[d][c] for c in ["date", *RUST_GROUPS]) + "\n" for d in sorted(rows)), encoding="utf-8", newline="\n")


def measure_rust(rev: str, date: str) -> dict:
    """DRIG's own Rust code at `rev`, and the same count at the release before the newest one."""
    out = count_rust(rev)
    if out is None:
        raise SystemExit(f"{rev}: no such commit")
    before = release_before(date)
    then = count_rust(before[0]) if before else None
    if then:
        out["since"] = {"tag": before[0], "lines": then["lines"], "groups": then["groups"]}
    return out


def measure_scenarios(local_json: Path | None, previous: dict | None) -> dict:
    import scenario_progress as sp
    ci = [s for s in sp.SCENARIOS if not s.requires_game_data]
    out = {"suite_version": sp.SUITE_VERSION, "total": len(sp.SCENARIOS),
           "ci_runnable": sum(s.test is not None for s in ci),
           "needs_game_data": len(sp.SCENARIOS) - len(ci),
           "no_automated_check": sum(s.test is None and s.command is None for s in sp.SCENARIOS)}
    if local_json:
        rep = json.loads(local_json.read_text(encoding="utf-8"))
        if rep.get("suite_version") != sp.SUITE_VERSION:
            raise SystemExit(f"{local_json}: suite version {rep.get('suite_version')} != {sp.SUITE_VERSION}")
        out["local"] = {"passed": rep["passed"], "failed": rep["failed"], "not_run": rep["not_run"],
                        "revision": rep["revision"][:12],
                        "scenarios": {c["id"]: c["status"] for c in rep["scenarios"]},
                        "date": dt.date.fromtimestamp(local_json.stat().st_mtime).isoformat()}
    elif previous and "local" in previous:
        out["local"] = previous["local"]
    return out


# ----------------------------------------------------------------------------- outputs

def color(pct: float) -> str:
    return next(c for lim, c in ((75, "brightgreen"), (50, "green"), (25, "yellow"), (10, "orange"), (-1, "red"))
                if pct >= lim)


def badges(p: dict) -> dict[str, dict]:
    g = p["code"]["game"]
    sc = p["scenarios"]
    loc = sc.get("local")
    sc_msg = f"{loc['passed']}/{sc['total']} locally, CI {sc['ci_runnable']}/{sc['total']} max" if loc \
        else f"CI {sc['ci_runnable']}/{sc['total']} max"
    return {
        "badge-code.json": {"schemaVersion": 1, "label": "game code ported",
                            "message": f"{g['ported_pct_bytes']:.1f}%",
                            "color": color(g["ported_pct_bytes"])},
        "badge-documented.json": {"schemaVersion": 1, "label": "game code documented",
                                  "message": f"{g['documented_pct_bytes']:.1f}%",
                                  "color": color(g["documented_pct_bytes"])},
        "badge-features.json": {"schemaVersion": 1, "label": "original features",
                                "message": f"{p['features']['pct']:.0f}% working", "color": color(p["features"]["pct"])},
    }


def history_row(p: dict) -> dict:
    g = p["code"]["game"]
    loc = p["scenarios"].get("local", {})
    return {"date": p["date"], "revision": p["revision"], "game_bytes": str(p["code"]["classes"]["game"]["bytes"]),
            "documented_pct": f"{g['documented_pct_bytes']:.2f}", "ported_pct": f"{g['ported_pct_bytes']:.2f}",
            "verified_pct": f"{g['verified_pct_bytes']:.2f}", "content_pct": "",
            "scenarios_passed": str(loc.get("passed", "")), "scenarios_total": str(p["scenarios"]["total"]),
            "source": "measured", "features_pct": f"{p['features']['pct']:.1f}"}


def read_history() -> list[dict]:
    path = OUT / "history.tsv"
    if not path.exists():
        return []
    with path.open(encoding="utf-8", newline="") as f:
        rows = list(csv.DictReader(f, delimiter="\t"))
    for r in rows:  # rows written before the source column were measured
        r["source"] = r.get("source") or "measured"
    return rows


def write_history(rows: list[dict]) -> None:
    text = "\t".join(HISTORY_COLUMNS) + "\n" + "".join("\t".join(r.get(c) or "" for c in HISTORY_COLUMNS) + "\n" for r in rows)
    (OUT / "history.tsv").write_text(text, encoding="utf-8", newline="\n")


def read_matching() -> list[dict]:
    if not MATCHING.exists():
        return []
    with MATCHING.open(encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f, delimiter="	"))


def update_matching(date: str) -> None:
    """Add today's row from the published report, replacing an earlier measured row of the same day."""
    if not MATCH_REPORT.exists():
        return
    m = json.loads(MATCH_REPORT.read_text(encoding="utf-8"))["measures"]
    rows = [r for r in read_matching() if not (r["date"] == date and r["entry"] == "measured")]
    rows.append({"date": date, "entry": "measured", "matched_code": str(int(m.get("matched_code", 0))),
                 "total_code": str(int(m["total_code"]))})
    text = "\t".join(MATCHING_COLUMNS) + "\n" + "".join("\t".join(r[c] for c in MATCHING_COLUMNS) + "\n" for r in rows)
    MATCHING.write_text(text, encoding="utf-8", newline="\n")


def matching_check(rows: list[dict]) -> str | None:
    """The last matching row must be the published objdiff report, so the chart shows what main holds."""
    if not rows or not MATCH_REPORT.exists():
        return None
    m = json.loads(MATCH_REPORT.read_text(encoding="utf-8"))["measures"]
    last = rows[-1]
    if (int(last["matched_code"]), int(last["total_code"])) != (int(m.get("matched_code", 0)), int(m["total_code"])):
        return (f"{MATCHING.name} last row {last['matched_code']}/{last['total_code']} differs from "
                f"{MATCH_REPORT.name} {m.get('matched_code', 0)}/{m['total_code']}")
    return None


def read_releases() -> list[tuple[str, str]]:
    if not RELEASES.exists():
        return []
    with RELEASES.open(encoding="utf-8", newline="") as f:
        return [(r["tag"], r["date"]) for r in csv.DictReader(f, delimiter="\t")]


def published_releases() -> list[tuple[str, str]] | None:
    """(tag, UTC day) of the published player releases on GitHub, oldest first; None without gh or a network."""
    gh = shutil.which("gh")
    if not gh:
        return None
    run = subprocess.run([gh, "release", "list", "--limit", "100", "--json", "tagName,publishedAt,isDraft,isPrerelease"],
                         cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    if run.returncode:
        return None
    return sorted(((r["tagName"], r["publishedAt"][:10]) for r in json.loads(run.stdout)
                   if not r["isDraft"] and not r["isPrerelease"] and RELEASE_TAG.fullmatch(r["tagName"])),
                  key=lambda r: (r[1], [int(n) for n in r[0][1:].split(".")]))


def sync_releases() -> None:
    found = published_releases()
    if not found:
        raise SystemExit("--releases: gh release list gave nothing (gh, a login and a network are needed)")
    RELEASES.write_text("tag\tdate\n" + "".join(f"{t}\t{d}\n" for t, d in found), encoding="utf-8", newline="\n")


def stale() -> int:
    """0 when the newest published release is in releases.tsv, which only a measurement after it writes; 3 when not."""
    found = published_releases()
    if not found:
        print("progress: newest release unknown (no answer from gh)")
        return 0
    known = {t for t, _ in read_releases()}
    missing = [f"{t} ({d})" for t, d in found if t not in known]
    if missing:
        print(f"progress: NOT REFRESHED SINCE {', '.join(missing)}: the README figures and pictures are older than the release; "
              "run tools\\progress_update.ps1 -Scenarios (docs/TOOLCHAIN.md \"Release\")")
        return 3
    print(f"progress: measured since the newest release {found[-1][0]}")
    return 0


def value_at(points: list, day: str) -> float | None:
    """The value of a dated series on `day`: its last point up to then."""
    return next((v for d, v in reversed(points) if d <= day), None)


def code_points(history: list[dict], key: str, upto: str) -> list[tuple[str, float]]:
    return [(r["date"], float(r[key])) for r in history if r.get(key) and r["date"] <= upto]


def matching_points(matching: list[dict], start: str, upto: str) -> list[tuple[str, float]]:
    pts = [(r["date"], round(100 * int(r["matched_code"]) / int(r["total_code"]), 4)) for r in matching if r["date"] <= upto]
    return [(start, 0.0), (pts[0][0], 0.0)] + pts if pts else []  # nothing was matched before the first row


def feature_points(p: dict) -> list[tuple[str, float]]:
    """The features score on every day: it stays level between two changes instead of sloping."""
    s = p["features"]["series"]
    days = range(dt.date.fromisoformat(s[0][0]).toordinal(), dt.date.fromisoformat(p["date"]).toordinal() + 1)
    return [(d, value_at(s, d)) for d in (dt.date.fromordinal(n).isoformat() for n in days)]


def pictures(p: dict, history: list[dict], matching: list[dict]) -> dict[str, str]:
    g, f, upto = p["code"]["game"], p["features"], p["date"]
    start = f["series"][0][0]
    rows = [
        {"title": "Original features working", "value": f["pct"], "color": "blue", "points": feature_points(p),
         "note": [f"of {f['items']} things a player of the original meets", f"{f['working']} work, {f['partial']} partly (counted half)"]},
        {"title": "Original game code studied", "value": g["documented_pct_bytes"], "color": "orange",
         "points": code_points(history, "documented_pct", upto), "note": ["its behaviour is written down in the docs"]},
        {"title": "Original game code rewritten in Rust", "value": g["ported_pct_bytes"], "color": "orange",
         "points": code_points(history, "ported_pct", upto),
         "second": {"label": "checked", "points": code_points(history, "verified_pct", upto)},
         "note": [f"dotted: {g['verified_pct_bytes']:.1f}% also checked against the original"]},
    ]
    if matching:
        pts = matching_points(matching, start, upto)
        rows.append({"title": "Engine library rebuilt byte for byte", "value": pts[-1][1], "color": "aqua", "points": pts,
                     "note": ["a side study of the original's Neon library;", "DRIG itself does not use this code"]})
    groups = list(f["groups"].values())
    days = [r for r in read_code_lines() if r["date"] <= upto]
    bands = [{"title": title, "color": color, "points": [(r["date"], sum(int(r[k]) for k in keys)) for r in days]}
             for title, color, keys in (("DRIG itself", "blue", ("app", "sim", "formats")), ("automated tests", "half", ("tests",)),
                                        ("research and diagnostic programs", "orange", ("programs",)))]
    out = {}
    for theme in progress_chart.THEMES:
        out[f"progress-{theme}.svg"] = progress_chart.progress(rows, read_releases(), upto, theme)
        out[f"features-{theme}.svg"] = progress_chart.features(groups, f, theme)
        out[f"code-{theme}.svg"] = progress_chart.code(bands, read_releases(), upto, theme)
    return out


def features_table(p: dict) -> list[str]:
    out = ["| Group | Original items | Working | Partial | Missing | Score |", "|---|---:|---:|---:|---:|---:|"]
    for b in sorted(p["features"]["groups"].values(), key=lambda b: (-b["pct"], b["title"])):
        out.append(f"| {b['title']} | {b['items']} | {b['working']} | {b['partial']} | {b['missing']} | {b['pct']:.0f}% |")
    f = p["features"]
    return out + [f"| **All** | {f['items']} | {f['working']} | {f['partial']} | {f['missing']} | **{f['pct']}%** |"]


def release_before(date: str) -> tuple[str, str] | None:
    """The release before the newest one that was out on that day."""
    releases = [r for r in read_releases() if r[1] <= date]
    return releases[-2] if len(releases) > 1 else None


def rust_block(p: dict) -> str:
    """The table of DRIG's own Rust code, for docs/PROGRESS.md."""
    r, since = p["rust"], p["rust"].get("since")

    def row(title, now, then, bold=""):
        change = "–" if then is None else "0" if now == then else f"{now - then:+,}"
        return f"| {bold}{title}{bold} | {bold}{now:,}{bold} | {change} |"

    out = [f"| DRIG's own Rust code | Lines | {'Since ' + since['tag'] if since else 'Change'} |", "|---|---:|---:|"]
    out += [row(t, r["groups"][k], since and since["groups"].get(k, 0)) for k, t in RUST_GROUPS.items()]
    return "\n".join(out + [row("Together", r["lines"], since and since["lines"], "**")])


def readme_block(p: dict, history: list[dict], matching: list[dict]) -> str:
    """The figures of the README's Progress section, with the change since the release before the newest one."""
    f, g, upto = p["features"], p["code"]["game"], p["date"]
    before = release_before(upto)

    def change(points, now, at_release_day=False):
        if not before:
            return "–"
        # code is measured after a release, so its state then is the first row from that day on
        then = value_at(points, before[1]) if at_release_day else next((v for d, v in points if d >= before[1]), None)
        if then is None:
            return "–"
        return "0" if abs(now - then) < 0.05 else f"{now - then:+.1f}"

    head = f"Since {before[0]}, in points" if before else "Change"
    out = [f"| Measured on {p['date']} | Now | {head} |", "|---|---:|---:|",
           f"| **Original features working**: {f['working']} of {f['items']} work, {f['partial']} partly | **{f['pct']:.1f}%** | {change(f['series'], f['pct'], True)} |"]
    for key, title in (("documented", "Original game code studied"), ("ported", "Original game code rewritten in Rust"),
                       ("verified", "of which checked against the original")):
        now = g[f"{key}_pct_bytes"]
        out.append(f"| {title} | {now:.1f}% | {change(code_points(history, key + '_pct', upto), now)} |")
    if matching:
        pts = matching_points(matching, f["series"][0][0], upto)
        out.append(f"| Engine library rebuilt byte for byte | {pts[-1][1]:.1f}% | {change(pts, pts[-1][1], True)} |")
    return "\n".join(out)


def summary(p: dict) -> str:
    c, g = p["code"], p["code"]["game"]
    lines = [f"## DRIG progress ({p['date']}, measured on `{p['revision']}`)", "",
             "Details and definitions: [docs/PROGRESS.md](https://github.com/PipeKnight/drig-race-driver/blob/main/docs/PROGRESS.md).", "",
             "### Original code by class", "",
             "| Class | Functions | Bytes | Share of bytes |", "| --- | ---: | ---: | ---: |"]
    for k in sorted(c["classes"], key=lambda k: list(CLASS_TITLES).index(k)):
        b = c["classes"][k]
        lines.append(f"| {CLASS_TITLES.get(k, k)} | {b['functions']:,} | {b['bytes']:,} | "
                     f"{100 * b['bytes'] / c['bytes']:.1f}% |")
    lines += ["", "### Game code status (cumulative: ported includes verified)", "",
              "| Status | By bytes | By functions |", "| --- | ---: | ---: |"]
    for s in STATUSES[1:]:
        lines.append(f"| {s} | {g[f'{s}_pct_bytes']:.2f}% | {g[f'{s}_pct_functions']:.2f}% |")
    lines += ["", "### Game code by subsystem (bytes; "
              f"{c['subsystem_direct_share_bytes']}% assigned directly, the rest by neighbour)", "",
              "| Subsystem | Bytes | Documented | Ported | Verified |", "| --- | ---: | ---: | ---: | ---: |"]
    for b in c["subsystems"].values():
        h = headline(b)
        lines.append(f"| {b['title']} | {b['bytes']:,} | {h['documented_pct_bytes']:.1f}% | "
                     f"{h['ported_pct_bytes']:.1f}% | {h['verified_pct_bytes']:.1f}% |")
    lines += ["", "### Original features", "", *features_table(p)]
    sc = p["scenarios"]
    lines += ["", "### Gameplay scenarios", "",
              f"Suite v{sc['suite_version']}: {sc['total']} scenarios. CI has no game data, so it can pass at most "
              f"{sc['ci_runnable']} ({sc['needs_game_data']} need game data{unchecked(sc)})."]
    if "local" in sc:
        lo = sc["local"]
        lines.append(f"Last local run with game data ({lo['date']}, `{lo['revision']}`): {lo['passed']} passed, "
                     f"{lo['failed']} failed, {lo['not_run']} not run.")
    return "\n".join(lines) + "\n"


CLASS_NOTES = {
    "replaced": "the PSSG renderer, the Neon platform layer, file and archive I/O, and the database runtime",
    "library": "CRT, DemonWare, FreeType, zlib and the advertising SDK",
    "generated": "dynamic initializers and `atexit` thunks",
}


def count_of(n: int, d: int) -> str:
    return f"{n:,} of {d:,} ({100 * n / d:.2f}%)"


def cumulative(bucket: dict, status: str, unit: str) -> int:
    return sum(bucket[s][unit] for s in STATUSES[STATUSES.index(status):])


def unchecked(sc: dict, sep: str = ", ") -> str:
    """The count of scenarios without an automated check, or nothing when every one has one."""
    n = sc.get("no_automated_check", 0)
    return f"{sep}{n} of all have no automated check yet" if n else ""


def doc_blocks(p: dict) -> dict[str, str]:
    """The generated parts of docs/PROGRESS.md, between <!-- progress:NAME --> and <!-- /progress:NAME -->."""
    import scenario_progress as sp
    c, game = p["code"], p["code"]["classes"]["game"]
    sc = p["scenarios"]
    loc = sc.get("local")

    code = [f"Measured {p['date']} on `{p['revision']}`.", "",
            "| Original game code | By bytes | By functions |", "|---|---:|---:|"]
    for s, title in (("ported", "**Ported**"), ("verified", "of which **verified**"), ("documented", "**Documented**")):
        code.append(f"| {title} | {count_of(cumulative(game, s, 'bytes'), game['bytes'])} | "
                    f"{count_of(cumulative(game, s, 'functions'), game['functions'])} |")
    f = p["features"]
    code += ["", f"- **Original features working**: **{f['pct']}%** of {f['items']} ({f['working']} working, {f['partial']} partial, "
             f"{f['missing']} missing; section 4)."]
    if loc:
        scen = (f"**{loc['passed']} of {sc['total']}** passed in the last local run with game data "
                f"({loc['date']}, `{loc['revision']}`)")
    else:
        scen = "no local run with game data recorded"
    code.append(f"- Gameplay **scenarios**: {scen}{unchecked(sc, '; ')}, "
                f"and CI can pass at most {sc['ci_runnable']} of {sc['total']} (section 5).")
    code += ["", f"The game code is {100 * game['bytes'] / c['bytes']:.1f}% of the {c['bytes']:,} bytes in the "
             f"executable's {c['functions']:,} functions, which is {game['bytes']:,} bytes in {game['functions']:,} "
             "functions. The rest is not counted:", ""]
    for k in ("replaced", "library", "generated"):
        if k in c["classes"]:
            b = c["classes"][k]
            code.append(f"- {100 * b['bytes'] / c['bytes']:.1f}% ({b['functions']:,} functions) is "
                        f"{CLASS_TITLES[k][0].lower() + CLASS_TITLES[k][1:]}: {CLASS_NOTES[k]}.")
    code += ["", "| Subsystem (game code) | Bytes | Documented | Ported | Verified |", "|---|---:|---:|---:|---:|"]
    for b in c["subsystems"].values():
        h = headline(b)
        code.append(f"| {b['title']} | {b['bytes']:,} | {h['documented_pct_bytes']:.1f}% | "
                    f"{h['ported_pct_bytes']:.1f}% | {h['verified_pct_bytes']:.1f}% |")
    code += ["", f"Only {c['subsystem_direct_share_bytes']}% of the game bytes have a subsystem from their own "
             "symbols.tsv rows. The rest take it from a neighbour (section 3.4)."]

    feat = [f"Measured {p['date']}:", "", *features_table(p)]

    local_status = (loc or {}).get("scenarios", {})
    head = f"Local run with game data ({loc['date']}, `{loc['revision']}`)" if loc else "Local run with game data"
    scen_rows = [f"| Scenario | Check | {head} | CI |", "|---|---|---|---|"]
    for s in sp.SCENARIOS:
        if s.test is None and s.command is None:
            ci, local = "no automated check", "no automated check"
        else:
            ci = "needs game data, not run" if s.requires_game_data else "runs on every push"
            local = local_status.get(s.id, "not recorded").replace("_", " ")
        scen_rows.append(f"| `{s.id}` | {s.description} | {local} | {ci} |")
    scen_rows += ["", f"CI results: [scenario-progress workflow runs]({SCENARIO_RUNS})."]
    return {"code": "\n".join(code), "features": "\n".join(feat), "scenarios": "\n".join(scen_rows), "rust": rust_block(p)}


def apply_blocks(text: str, blocks: dict[str, str], where: str = PROGRESS_DOC.name) -> str:
    for name, body in blocks.items():
        start, end = f"<!-- progress:{name} -->", f"<!-- /progress:{name} -->"
        i, j = text.find(start), text.find(end)
        if i < 0 or j < i:
            raise SystemExit(f"{where}: markers {start} ... {end} are missing")
        text = text[:i + len(start)] + "\n" + body + "\n" + text[j:]
    return text


def derived_files(p: dict, history: list[dict]) -> dict[str, str]:
    files = {name: json.dumps(b, indent=2) + "\n" for name, b in badges(p).items()}
    matching = read_matching()
    files.update(pictures(p, history, matching))
    return files


def readme_text(p: dict, history: list[dict]) -> str | None:
    """README.md with fresh figures, or None when it has no generated block."""
    text = README.read_text(encoding="utf-8")
    if "<!-- progress:readme -->" not in text:
        return None
    return apply_blocks(text, {"readme": readme_block(p, history, read_matching())}, README.name)


def revision() -> str:
    return subprocess.check_output(["git", "rev-parse", "--short=12", "HEAD"], cwd=ROOT, text=True).strip()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--scenarios", type=Path, help="scenario_progress.py --json output of a local run with game data")
    ap.add_argument("--summary", action="store_true", help="print the Markdown summary of docs/progress/progress.json")
    ap.add_argument("--check", action="store_true", help="exit 1 if badges, charts or figures differ from progress.json")
    ap.add_argument("--releases", action="store_true", help="refresh releases.tsv from GitHub before measuring")
    ap.add_argument("--stale", action="store_true", help="exit 3 when a published release has not been measured yet")
    args = ap.parse_args()
    if args.stale:
        return stale()
    pj = OUT / "progress.json"
    previous = json.loads(pj.read_text(encoding="utf-8")) if pj.exists() else None
    if args.summary or args.check:
        if previous is None:
            print(f"{pj.relative_to(ROOT)} is missing")
            return 1
        if args.summary:
            print(summary(previous), end="")
        if args.check:
            bad = [n for n, text in derived_files(previous, read_history()).items()
                   if not (OUT / n).exists() or (OUT / n).read_text(encoding="utf-8") != text]
            doc = PROGRESS_DOC.read_text(encoding="utf-8")
            if apply_blocks(doc, doc_blocks(previous)) != doc:
                bad.append(PROGRESS_DOC.name)
            readme = readme_text(previous, read_history())
            if readme is not None and readme != README.read_text(encoding="utf-8"):
                bad.append(README.name)
            bad += [f"features.tsv: {e}" for e in progress_features.errors(progress_features.read())]
            unmatched = matching_check(read_matching())
            if unmatched:
                bad.append(unmatched)
            print(("DIFFERS: " + ", ".join(bad)) if bad else "OK: badges, charts and figures match progress.json")
            return 1 if bad else 0
        return 0

    if args.releases:
        sync_releases()
    p = {"date": dt.date.today().isoformat(), "revision": revision(), "code": measure_code(),
         "features": measure_features(), "rust": measure_rust("HEAD", dt.date.today().isoformat()), "scenarios": measure_scenarios(args.scenarios, previous and previous.get("scenarios"))}
    OUT.mkdir(parents=True, exist_ok=True)
    pj.write_text(json.dumps(p, indent=2) + "\n", encoding="utf-8", newline="\n")
    history = [r for r in read_history() if r["date"] != p["date"]] + [history_row(p)]
    write_history(history)
    update_matching(p["date"])
    update_code_lines("HEAD", p["date"])
    for name, text in derived_files(p, history).items():
        (OUT / name).write_text(text, encoding="utf-8", newline="\n")
    doc = PROGRESS_DOC.read_text(encoding="utf-8")
    PROGRESS_DOC.write_text(apply_blocks(doc, doc_blocks(p)), encoding="utf-8", newline="\n")
    readme = readme_text(p, history)
    if readme is not None:
        README.write_text(readme, encoding="utf-8", newline="\n")
    g, cls = p["code"]["game"], p["code"]["classes"]
    print(f"progress: game code {100 * cls['game']['bytes'] / p['code']['bytes']:.1f}% of bytes; "
          f"documented {g['documented_pct_bytes']:.2f}%, ported {g['ported_pct_bytes']:.2f}%, "
          f"verified {g['verified_pct_bytes']:.2f}% (bytes); features {p['features']['pct']}% of {p['features']['items']}; "
          f"wrote {OUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
