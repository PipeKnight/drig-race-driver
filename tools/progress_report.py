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
CONTENT = OUT / "content.tsv"
MATCHING = OUT / "matching.tsv"
MATCH_REPORT = ROOT / "docs" / "re" / "objdiff_pilot" / "report.json"
MATCHING_COLUMNS = ["date", "entry", "matched_code", "total_code"]
MATCHING_LABEL = "Engine code matched"
SCENARIOS_LABEL = "Gameplay scenarios passed"
PROGRESS_DOC = ROOT / "docs" / "PROGRESS.md"
README = ROOT / "README.md"  # its figures are written only when it has the progress:readme markers
RELEASES = OUT / "releases.tsv"
RELEASE_TAG = re.compile(r"v\d+\.\d+\.\d+")  # player releases, not previews or packaging updates
SCENARIO_RUNS = "https://github.com/PipeKnight/drig-race-driver/actions/workflows/scenario-progress.yml"
STATUSES = ("unknown", "documented", "ported", "verified")
CONTENT_SCORE = {"working": 1.0, "partial": 0.5, "missing": 0.0}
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


def measure_content() -> dict:
    cats: dict[str, dict] = {}
    with CONTENT.open(encoding="utf-8", newline="") as f:
        for r in csv.DictReader((line for line in f if not line.startswith("#")), delimiter="\t"):
            c = cats.setdefault(r["category"], {"items": 0, "working": 0, "partial": 0, "missing": 0})
            n = int(r["count"])
            c["items"] += n
            c[r["status"]] += n
    for c in cats.values():
        c["pct"] = round(100 * sum(CONTENT_SCORE[s] * c[s] for s in CONTENT_SCORE) / c["items"], 1)
    return {"categories": cats, "pct": round(sum(c["pct"] for c in cats.values()) / len(cats), 1)}


def measure_features() -> dict:
    items = progress_features.read()
    bad = progress_features.errors(items)
    if bad:
        raise SystemExit("features.tsv: " + "; ".join(bad[:5]))
    today = dt.date.today().isoformat()
    return {**progress_features.measure(items), "series": [[d, v] for d, v in progress_features.series(items) if d <= today]}


def measure_rust() -> dict:
    """Non-blank lines of DRIG's Rust source under crates/, the research probes counted apart."""
    out = {"files": 0, "lines": 0, "probe_files": 0, "probe_lines": 0}
    for f in (ROOT / "crates").rglob("*.rs"):
        rel = f.relative_to(ROOT).as_posix()
        if "/target/" in rel:
            continue
        n = sum(1 for line in f.read_text(encoding="utf-8", errors="replace").splitlines() if line.strip())
        pre = "probe_" if rel.startswith("crates/grid-probes/") else ""
        out[pre + "files"] += 1
        out[pre + "lines"] += n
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
        "badge-content.json": {"schemaVersion": 1, "label": "content",
                               "message": f"{p['content']['pct']:.0f}% working", "color": color(p["content"]["pct"])},
        "badge-scenarios.json": {"schemaVersion": 1, "label": "scenarios", "message": sc_msg,
                                 "color": color(100 * (loc["passed"] if loc else sc["ci_runnable"]) / sc["total"])},
    }


def history_row(p: dict) -> dict:
    g = p["code"]["game"]
    loc = p["scenarios"].get("local", {})
    return {"date": p["date"], "revision": p["revision"], "game_bytes": str(p["code"]["classes"]["game"]["bytes"]),
            "documented_pct": f"{g['documented_pct_bytes']:.2f}", "ported_pct": f"{g['ported_pct_bytes']:.2f}",
            "verified_pct": f"{g['verified_pct_bytes']:.2f}", "content_pct": f"{p['content']['pct']:.1f}",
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


def chart(rows: list[dict], matching: list[dict] | None = None) -> str:
    """A small dependency-free SVG line chart of the history; light and dark friendly."""
    w, h, l, r, t, b = 640, 260, 44, 180, 16, 34
    series = [("documented_pct", "Game code documented", "#3b82f6"), ("ported_pct", "Game code ported", "#16a34a"),
              ("verified_pct", "Game code verified", "#a855f7"), ("content_pct", "Content working", "#f59e0b"),
              ("scenarios_pct", SCENARIOS_LABEL, "#0891b2")]
    rows = [{**x, "scenarios_pct": (f"{100 * int(x['scenarios_passed']) / int(x['scenarios_total']):.2f}"
                                    if x.get("scenarios_total") else "")} for x in rows]  # passed / total
    points = {key: [(dt.date.fromisoformat(x["date"]).toordinal(), float(x[key])) for x in rows if x[key] != ""]
              for key, _, _ in series}
    if matching:  # several pushes on one day share its x position; the line climbs straight up there
        series.append(("matched_pct", MATCHING_LABEL, "#e11d48"))
        points["matched_pct"] = [(dt.date.fromisoformat(x["date"]).toordinal(),
                                  100 * int(x["matched_code"]) / int(x["total_code"])) for x in matching]
    days = [d for pts in points.values() for d, _ in pts] or [0]
    d0, d1 = min(days), max(days)
    span = max(1, d1 - d0)
    ymax = max([25.0] + [v for pts in points.values() for _, v in pts])
    ymax = min(100.0, 25.0 * -(-ymax // 25))

    def px(day):
        return l + (w - l - r) * ((day - d0) / span if d1 > d0 else 0.5)

    def py_(v):
        return t + (h - t - b) * (1 - v / ymax)

    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" '
           f'font-family="system-ui,Segoe UI,Helvetica,Arial,sans-serif" font-size="11">',
           '<style>text{fill:#57606a}.g{stroke:#d0d7de;stroke-width:1}'
           '@media (prefers-color-scheme:dark){text{fill:#8b949e}.g{stroke:#30363d}}</style>']
    for k in range(5):
        v = ymax * k / 4
        y = py_(v)
        out.append(f'<line class="g" x1="{l}" x2="{w - r}" y1="{y:.1f}" y2="{y:.1f}"/>'
                   f'<text x="{l - 6}" y="{y + 4:.1f}" text-anchor="end">{v:.0f}%</text>')
    if rows:
        first, last = dt.date.fromordinal(d0), dt.date.fromordinal(d1)
        ticks = [first] + [dt.date(y, m, 1) for y in range(first.year, last.year + 1) for m in range(1, 13)
                           if first < dt.date(y, m, 1) <= last and (dt.date(y, m, 1) - first).days >= 10]
        if d1 > d0 and (last - ticks[-1]).days >= 10:
            ticks.append(last)
        for n, day in enumerate(ticks):
            x = px(day.toordinal())
            anchor = "start" if n == 0 and len(ticks) > 1 else "end" if n and day == last else "middle"
            out.append(f'<line class="g" x1="{x:.1f}" x2="{x:.1f}" y1="{h - b}" y2="{h - b + 4}"/>'
                       f'<text x="{x:.1f}" y="{h - 12}" text-anchor="{anchor}">{day.isoformat()}</text>')
    ly = t + 14
    for key, label, col in series:
        # one solid line through all measurements of a series, however far apart (owner, 2026-12-16)
        runs = [points[key]] if points[key] else []
        for run in runs:
            if len(run) > 1:
                out.append(f'<polyline fill="none" stroke="{col}" stroke-width="2" points="'
                           + " ".join(f"{px(d):.1f},{py_(v):.1f}" for d, v in run) + '"/>')
                out += [f'<circle cx="{px(d):.1f}" cy="{py_(v):.1f}" r="3" fill="{col}"/>' for d, v in run[-1:]]
            else:  # a lone measurement: a larger dot with its value, so it does not read as a broken line
                (d, v), = run
                out.append(f'<circle cx="{px(d):.1f}" cy="{py_(v):.1f}" r="4" fill="{col}"/>'
                           f'<text x="{px(d) - 7:.1f}" y="{py_(v) + 4:.1f}" text-anchor="end" '
                           f'style="fill:{col};font-weight:600">{v:g}%</text>')
        lines = [""]  # a label wider than the legend column wraps at words; the rest is set smaller
        for word in label.split():
            if lines[-1] and len(lines[-1]) + 1 + len(word) > (26 if len(lines) == 1 else 28):
                lines.append(word)
            else:
                lines[-1] = f"{lines[-1]} {word}".strip()
        out.append(f'<rect x="{w - r + 12}" y="{ly - 8}" width="10" height="10" fill="{col}"/>'
                   f'<text x="{w - r + 27}" y="{ly + 1}">{lines[0]}</text>')
        for extra in lines[1:]:
            ly += 13
            out.append(f'<text x="{w - r + 27}" y="{ly + 1}" font-size="10">{extra}</text>')
        ly += 18
    out.append("</svg>")
    return "\n".join(out) + "\n"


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
    out = {}
    for theme in progress_chart.THEMES:
        out[f"progress-{theme}.svg"] = progress_chart.progress(rows, read_releases(), upto, theme)
        out[f"features-{theme}.svg"] = progress_chart.features(groups, f, theme)
    return out


def features_table(p: dict) -> list[str]:
    out = ["| Group | Original items | Working | Partial | Missing | Score |", "|---|---:|---:|---:|---:|---:|"]
    for b in sorted(p["features"]["groups"].values(), key=lambda b: (-b["pct"], b["title"])):
        out.append(f"| {b['title']} | {b['items']} | {b['working']} | {b['partial']} | {b['missing']} | {b['pct']:.0f}% |")
    f = p["features"]
    return out + [f"| **All** | {f['items']} | {f['working']} | {f['partial']} | {f['missing']} | **{f['pct']}%** |"]


def readme_block(p: dict, history: list[dict], matching: list[dict]) -> str:
    """The figures of the README's Progress section, with the change since the release before the newest one."""
    f, g, upto = p["features"], p["code"]["game"], p["date"]
    releases = [r for r in read_releases() if r[1] <= upto]
    before = releases[-2] if len(releases) > 1 else None

    def change(points, now, at_release_day=False):
        if not before:
            return "–"
        # code is measured after a release, so its state then is the first row from that day on
        then = value_at(points, before[1]) if at_release_day else next((v for d, v in points if d >= before[1]), None)
        return "–" if then is None else f"{now - then:+.1f}"

    head = f"Change since {before[0]}" if before else "Change"
    out = [f"| Measured {p['date']} | Now | {head} |", "|---|---:|---:|",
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
    lines += ["", "### Content", "", "| Category | Items | Working | Partial | Missing | Score |",
              "| --- | ---: | ---: | ---: | ---: | ---: |"]
    for k, b in p["content"]["categories"].items():
        lines.append(f"| {k} | {b['items']} | {b['working']} | {b['partial']} | {b['missing']} | {b['pct']}% |")
    lines.append(f"| **Mean of categories** | | | | | **{p['content']['pct']}%** |")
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
    if "rust" in p:
        r = p["rust"]
        code.append(f"- DRIG's **Rust code**: {r['lines']:,} non-blank lines in {r['files']:,} files under `crates/` without the probes, "
                    f"plus {r['probe_lines']:,} lines of one-off research probes in `crates/grid-probes`.")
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
    return {"code": "\n".join(code), "features": "\n".join(feat), "scenarios": "\n".join(scen_rows)}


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
    files["history.svg"] = chart(history, matching)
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
         "features": measure_features(), "content": measure_content(), "rust": measure_rust(), "scenarios": measure_scenarios(args.scenarios, previous and previous.get("scenarios"))}
    OUT.mkdir(parents=True, exist_ok=True)
    pj.write_text(json.dumps(p, indent=2) + "\n", encoding="utf-8", newline="\n")
    history = [r for r in read_history() if r["date"] != p["date"]] + [history_row(p)]
    write_history(history)
    update_matching(p["date"])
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
