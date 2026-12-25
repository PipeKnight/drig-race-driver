"""Score the original's features that work in DRIG from docs/progress/features.tsv, with dates.

features.tsv lists what a player of the original Race Driver: GRID meets, one item per line, taken from
the original's files, menus and tables. docs/PROGRESS.md section 4 defines the states and the score
(working 1, partial 0.5, missing 0, every item counts the same). The dates come from the log: the entry
named in partial_by / working_by must carry the date in partial_since / working_since, so the history
can be drawn from the project's first day.

  py -I tools/progress_features.py            # totals per group
  py -I tools/progress_features.py --check    # exit 1 on a line that breaks a rule (also a pre-push docs check)
  py -I tools/progress_features.py --review   # items to look at again: their backlog rows have closed
  py -I tools/progress_features.py --review --since 2026-12-01   # only rows touched by commits since then
"""
from __future__ import annotations

import argparse
import csv
import datetime as dt
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import fidelity_progress as fp  # noqa: E402

FEATURES = ROOT / "docs" / "progress" / "features.tsv"
BACKLOG = ROOT / "docs" / "FIDELITY_BACKLOG.md"
LOG = ROOT / "log"
COLUMNS = ["id", "group", "item", "source", "state", "partial_since", "partial_by", "working_since", "working_by",
           "rows", "note"]
STATES = {"working": 1.0, "partial": 0.5, "missing": 0.0}
GROUPS = {
    "tracks": "Tracks and routes",
    "cars": "Cars and liveries",
    "events": "Race formats and disciplines",
    "career": "Career (GRID World)",
    "menus": "Menus and screens",
    "hud": "Race HUD",
    "driving": "Driving, assists and controls",
    "ai": "Opponents and race rules",
    "damage": "Damage and debris",
    "look": "Look and effects",
    "sound": "Sound and voices",
    "replay": "Cameras, replay and Flashback",
    "multiplayer": "Multiplayer",
}
START = dt.date(2026, 10, 6)  # the project's first day, before any engine code
MONTHS = {m: i for i, m in enumerate(("january february march april may june july august september october "
                                      "november december").split(), 1)}


def read(path: Path = FEATURES) -> list[dict]:
    with path.open(encoding="utf-8", newline="") as f:
        return list(csv.DictReader((line for line in f if not line.startswith("#")), delimiter="\t",
                                   quoting=csv.QUOTE_NONE))


def index_dates() -> dict[str, str]:
    """Entry number to date, from the generated log index (entries whose first line has no date)."""
    out = {}
    for m in re.finditer(r"^\| \[([FG]\d+)\][^|]*\| (\d{4}-\d\d-\d\d) \|", (LOG / "INDEX.md").read_text(encoding="utf-8"), re.M):
        out[m.group(1)] = m.group(2)
    return out


def entry_date(ref: str, index: dict[str, str]) -> str | None:
    """ISO date of a log entry named F123, G45, Fnew-<slug> or a legacy number like 034."""
    if m := re.fullmatch(r"([FG])(\d+)", ref):
        path = LOG / f"{m.group(1)}{int(m.group(2)):04d}.md"
    elif re.fullmatch(r"Fnew-[a-z0-9-]+", ref):
        path = LOG / f"{ref[1:]}.md"
    elif re.fullmatch(r"\d{3}", ref):
        path = next(iter((LOG / "legacy").glob(f"{ref}-*.md")), LOG / "absent")
    else:
        return None
    if not path.exists():
        return None
    text = path.read_text(encoding="utf-8")
    head = text.split("\n", 1)[0]
    if m := re.search(r"\b(20\d\d-\d\d-\d\d)\b", head):
        return m.group(1)
    if m := re.search(r"\b(\d{1,2}) ([A-Z][a-z]+) ?(20\d\d)\b", head):
        if m.group(2).lower() in MONTHS:
            return dt.date(int(m.group(3)), MONTHS[m.group(2).lower()], int(m.group(1))).isoformat()
    if ref in index:
        return index[ref]
    # F139 to F279 (9 to 15 October) carry no date of their own: the newest capture or build stamp
    # in the text, else the next dated entry, which is never too early.
    if stamps := re.findall(r"20261[0-2][0-3]\d(?=T|\b)", text):
        s = max(stamps)
        return f"{s[:4]}-{s[4:6]}-{s[6:]}"
    if ref[1:].isdigit():
        for n in range(int(ref[1:]) + 1, int(ref[1:]) + 40):
            if (LOG / f"{ref[0]}{n:04d}.md").exists():
                return entry_date(f"{ref[0]}{n}", index)
    return None


def backlog_rows() -> dict[str, dict]:
    """Row number to {closed, impact, area}; the same closed rule as fidelity_progress.py."""
    out = {}
    for line in BACKLOG.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not re.match(r"\| (\d+|new-[a-z0-9-]+) \|", line):
            continue
        c = fp.cells(line)
        if len(c) != len(fp.COLUMNS):
            continue
        text = re.sub(r"^~~.*?~~\s*", "", c[2], count=1)
        out[c[0]] = {"closed": bool(fp.CLOSED.match(text) or fp.CLOSED.fullmatch(c[-1])), "impact": c[4], "area": c[1]}
    return out


def row_refs(item: dict) -> list[str]:
    return [r for r in re.split(r"[,\s]+", item["rows"] or "") if r]


def errors(items: list[dict]) -> list[str]:
    out, seen = [], set()
    rows, index = backlog_rows(), index_dates()
    for it in items:
        who = it.get("id") or "?"
        if None in it or any(it.get(c) is None for c in COLUMNS):
            out.append(f"{who}: wrong number of columns")
            continue
        if who in seen or not re.fullmatch(r"[a-z0-9-]+", who):
            out.append(f"{who}: duplicate or malformed id")
        seen.add(who)
        if it["group"] not in GROUPS:
            out.append(f"{who}: unknown group {it['group']}")
        if it["state"] not in STATES:
            out.append(f"{who}: unknown state {it['state']}")
            continue
        if not it["source"]:
            out.append(f"{who}: no original source")
        for kind in ("partial", "working"):
            since, by = it[f"{kind}_since"], it[f"{kind}_by"]
            if bool(since) != bool(by):
                out.append(f"{who}: {kind}_since and {kind}_by go together")
            elif since:
                date = entry_date(by, index)
                if date is None:
                    out.append(f"{who}: {kind}_by {by} is no dated log entry")
                elif date != since:
                    out.append(f"{who}: {kind}_since {since}, but {by} is dated {date}")
        want = {"working": it["working_since"], "partial": it["partial_since"] and not it["working_since"],
                "missing": not it["partial_since"] and not it["working_since"]}[it["state"]]
        if not want:
            out.append(f"{who}: the dates do not fit the state {it['state']}")
        if it["partial_since"] and it["working_since"] and it["partial_since"] > it["working_since"]:
            out.append(f"{who}: partial after working")
        for r in row_refs(it):
            if r not in rows:
                out.append(f"{who}: backlog row {r} does not exist")
        if it["state"] != "working" and not row_refs(it):
            out.append(f"{who}: {it['state']} without a backlog row")
    return out


def review(items: list[dict], since: str | None = None) -> list[str]:
    """Items whose state may be out of date: every backlog row they cite has closed (with `since`: at
    least one of them in a commit from that day on), or a working item cites an open row of impact H."""
    rows = backlog_rows()
    recent = None
    if since:
        diff = subprocess.run(["git", "log", f"--since={since} 00:00", "--format=", "-p", "--unified=0", "--",
                               BACKLOG.relative_to(ROOT).as_posix()], cwd=ROOT, capture_output=True, text=True,
                              encoding="utf-8", errors="replace").stdout
        recent = set(re.findall(r"^\+\| (\d+) \|", diff, re.M))
    out = []
    for it in items:
        refs = [r for r in row_refs(it) if r in rows]
        if it["state"] != "working" and refs and all(rows[r]["closed"] for r in refs):
            if recent is None or recent & set(refs):
                out.append(f"{it['id']} ({it['state']}): backlog rows {', '.join(refs)} are closed; raise the state or name the open gap")
        if it["state"] == "working":
            bad = [r for r in refs if not rows[r]["closed"] and rows[r]["impact"].startswith("H")]
            if bad:
                out.append(f"{it['id']} (working): backlog row {', '.join(bad)} is open with impact H")
    return out


def value_on(item: dict, day: str) -> float:
    if item["working_since"] and item["working_since"] <= day:
        return STATES["working"]
    if item["partial_since"] and item["partial_since"] <= day:
        return STATES["partial"]
    return 0.0


def score_on(items: list[dict], day: str) -> float:
    return round(100 * sum(value_on(it, day) for it in items) / len(items), 1)


def measure(items: list[dict] | None = None) -> dict:
    items = read() if items is None else items
    groups = {}
    for key, title in GROUPS.items():
        mine = [it for it in items if it["group"] == key]
        if mine:
            groups[key] = {"title": title, **tally(mine)}
    return {**tally(items), "groups": groups}


def tally(items: list[dict]) -> dict:
    n = {s: sum(it["state"] == s for it in items) for s in STATES}
    return {"items": len(items), **n, "pct": round(100 * sum(STATES[s] * n[s] for s in STATES) / len(items), 1)}


def series(items: list[dict] | None = None) -> list[tuple[str, float]]:
    """(day, score) from the first day of the project, one point per day on which an item changed."""
    items = read() if items is None else items
    days = {START.isoformat()} | {it[k] for it in items for k in ("partial_since", "working_since") if it[k]}
    return [(d, score_on(items, d)) for d in sorted(days)]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--file", type=Path, default=FEATURES)
    ap.add_argument("--check", action="store_true", help="exit 1 when a line breaks a rule")
    ap.add_argument("--review", action="store_true", help="list items whose backlog rows have closed")
    ap.add_argument("--since", help="with --review: only rows changed in commits since this day")
    args = ap.parse_args()
    items = read(args.file)
    if args.check:
        bad = errors(items)
        print("\n".join(bad) if bad else f"OK: {len(items)} items")
        return 1 if bad else 0
    if args.review:
        todo = review(items, args.since)
        print("\n".join(todo + [f"features review: {len(todo)} item(s) to look at again"]))
        return 0
    m = measure(items)
    for g in m["groups"].values():
        print(f"{g['title']:32} {g['items']:4} items  {g['working']:3} working {g['partial']:3} partial {g['missing']:3} missing  {g['pct']:5.1f}%")
    print(f"{'All':32} {m['items']:4} items  {m['working']:3} working {m['partial']:3} partial {m['missing']:3} missing  {m['pct']:5.1f}%")
    return 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
