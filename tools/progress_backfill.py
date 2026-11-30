"""Backfill docs/progress/history.tsv: game code documented/ported/verified at past main commits.

For each day from the project start (2026-10-06, before any engine code: every series is 0) to the
day before the newest measured row, the last first-parent commit of origin/main dated that day or
earlier is read (docs, log, PROJECT_LOG.md and crates, .md and .rs files only) and its address
mentions are mined with the current tools/re/mine_symbols.py rules, without the curated rows of a
committed symbols.tsv. The rows are measured like progress_report.py: the same private
local/re-cache/functions.tsv and docs/re/code_regions.tsv, so the denominator never changes.

Content and scenarios are not reconstructed (content.tsv is a hand inventory first made on
2026-11-30, the scenario suite is newer than most of the history): their cells stay empty, the start
day included, and the chart draws them from their first measurement. Rows measured by
progress_report.py are kept; the chart is regenerated.

  py -I tools/progress_backfill.py              # rewrite the backfilled rows and the chart
  py -I tools/progress_backfill.py --head       # also mine HEAD and compare with the measured method
"""
from __future__ import annotations

import argparse
import datetime as dt
import io
import subprocess
import sys
import tarfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools" / "re"))
sys.path.insert(0, str(ROOT / "tools"))
import mine_symbols as ms  # noqa: E402
import progress_report as pr  # noqa: E402

START = dt.date(2026, 10, 6)
PATHS = ("docs", "log", "PROJECT_LOG.md", "crates")
BACKFILL = "backfill"


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True,
                          encoding="utf-8").stdout


def day_commits(ref: str, until: dt.date) -> dict[dt.date, str]:
    """Day -> last first-parent commit of ref dated that day or earlier (committer date)."""
    log = [line.split() for line in git("log", "--first-parent", "--format=%H %cs", ref).splitlines()]
    out, d = {}, START
    by_day = sorted(((dt.date.fromisoformat(c), h) for h, c in log), key=lambda x: x[0])
    k, last = 0, None
    while d < until:
        while k < len(by_day) and by_day[k][0] <= d:
            last = by_day[k][1]
            k += 1
        if last:
            out[d] = last
        d += dt.timedelta(days=1)
    return out


class Blob:
    """A file of a past commit, read like a Path by mine_symbols.scan_*."""
    def __init__(self, data: bytes):
        self.data = data

    def read_text(self, encoding="utf-8", errors="strict") -> str:
        return self.data.decode(encoding, errors)


def blobs(sha: str) -> dict[str, Blob]:
    """The .md and .rs files under PATHS at sha, read from git archive without touching the disk."""
    present = set(git("ls-tree", "--name-only", sha).split())
    paths = [p for p in PATHS if p in present]
    data = subprocess.run(["git", "archive", "--format=tar", sha, *paths], cwd=ROOT, check=True,
                          capture_output=True).stdout
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        return {m.name: Blob(tar.extractfile(m).read()) for m in tar.getmembers()
                if m.isfile() and m.name.endswith((".md", ".rs"))}


def mine(sha: str, funcs) -> list[dict]:
    return list(ms.build_rows(ms.collect(funcs, blobs(sha), {}), funcs).values())


def row(day: dt.date, sha: str, code: dict | None) -> dict:
    r = {c: "" for c in pr.HISTORY_COLUMNS}
    r.update(date=day.isoformat(), revision=sha[:12], source=BACKFILL)
    if code is None:  # the start day: no engine code, nothing documented or ported; content was not measured
        r.update(game_bytes="", documented_pct="0.00", ported_pct="0.00", verified_pct="0.00")
    else:
        g = code["game"]
        r.update(game_bytes=str(code["classes"]["game"]["bytes"]), documented_pct=f"{g['documented_pct_bytes']:.2f}",
                 ported_pct=f"{g['ported_pct_bytes']:.2f}", verified_pct=f"{g['verified_pct_bytes']:.2f}")
    return r


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--ref", default="origin/main")
    ap.add_argument("--head", action="store_true", help="mine HEAD too and print it beside the measured row")
    a = ap.parse_args()
    funcs = ms.load_functions()
    if funcs is None:
        print("local/re-cache/functions.tsv is missing (main checkout)")
        return 1
    measured = [r for r in pr.read_history() if r.get("source", "") != BACKFILL]
    if not measured:
        print("no measured row in history.tsv; run progress_report.py first")
        return 1
    until = min(dt.date.fromisoformat(r["date"]) for r in measured)
    commits = day_commits(a.ref, until)
    rows = [row(START, "", None) if START not in commits else row(START, commits[START], None)]
    t0, last_sha, last_code = time.time(), None, None
    for day in sorted(commits):
        if day == START:
            continue
        sha = commits[day]
        if sha != last_sha:
            last_sha, last_code = sha, pr.measure_code(mine(sha, funcs))
        rows.append(row(day, sha, last_code))
    if a.head:
        code = pr.measure_code(mine(git("rev-parse", "HEAD").strip(), funcs))["game"]
        print("HEAD mined:   documented {documented_pct_bytes} ported {ported_pct_bytes} verified {verified_pct_bytes}".format(**code))
        print("HEAD measured (committed symbols.tsv): documented {documented_pct} ported {ported_pct} verified {verified_pct}".format(**measured[0]))
    history = rows + measured
    pr.write_history(history)
    (pr.OUT / "history.svg").write_text(pr.chart(history), encoding="utf-8", newline="\n")
    last = rows[-1]
    print(f"backfill: {len(rows)} days {rows[0]['date']}..{last['date']}, {len({r['revision'] for r in rows})} commits "
          f"mined in {time.time() - t0:.0f}s; last: documented {last['documented_pct']}% ported {last['ported_pct']}% "
          f"verified {last['verified_pct']}%; wrote {(pr.OUT / 'history.tsv').relative_to(ROOT)} and history.svg")
    return 0


if __name__ == "__main__":
    sys.exit(main())
