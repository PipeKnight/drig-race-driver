"""Print the owner's open queue: docs/OWNER_QUEUE.md items plus open owner rows of the fidelity backlog.

The coordinator runs it at session start, whenever a child slot frees up and before reporting
a plan as finished, so approved or deferred work cannot stay only in memory (F1042).
Python standard library only; run with `py -I` from the repository:

    py -I tools/owner_queue.py            # grouped list, one line per item
    py -I tools/owner_queue.py --check    # validate the queue table (prepush runs this)

--check fails on a malformed queue table, a duplicate or badly numbered id, an unknown status,
a link to a backlog row that does not exist, or an open item whose linked backlog rows are all
closed (close or update the queue item in the same commit).
"""

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from fidelity_progress import CLOSED, COLUMNS, cells  # noqa: E402

QUEUE = ROOT / "docs" / "OWNER_QUEUE.md"
BACKLOG = ROOT / "docs" / "FIDELITY_BACKLOG.md"
QUEUE_COLUMNS = ("id", "since", "item", "when", "status", "where")
STATUS = re.compile(r"^(open|in progress \(.+\)|waiting \(.+\)|done \(.+\)|dropped \(.+\))$")
ROW_LINK = re.compile(r"\brows? (\d+)")
OWNER_ROW = re.compile(
    r"owner (request|report|priority|playtest|question|screenshot|retest|check pending)|owner's look|"
    r"owner's (wheel|mac|headphone)",
    re.IGNORECASE)
WAITING = re.compile(
    r"owner check pending|owner's look|owner retest|owner's retest|retest|waiting on the owner|"
    r"owner's (wheel|headphone) test|not yet heard", re.IGNORECASE)
DEFERRED = re.compile(r"\blater\b|\bfuture\b|not now|Позже|low priority|after the [a-z ]+ restoration",
                      re.IGNORECASE)


def table(markdown, columns):
    """Rows of the first Markdown table whose header equals `columns`."""
    rows, inside = [], False
    for number, line in enumerate(markdown.splitlines(), 1):
        line = line.strip()
        if not inside:
            inside = line.startswith("|") and line.endswith("|") and cells(line) == columns
            continue
        if not line.startswith("|"):
            break
        row = cells(line)
        if len(row) != len(columns) or not line.endswith("|"):
            raise ValueError(f"line {number}: expected {len(columns)} table columns")
        if all(re.fullmatch(r":?-+:?", c) for c in row):
            continue
        rows.append((number, row))
    return rows


def backlog_rows():
    out = {}
    for _, row in table(BACKLOG.read_text(encoding="utf-8"), COLUMNS):
        if row[0].startswith("new-"):  # numbered at push time (tools/backlog_merge.py)
            continue
        discrepancy = re.sub(r"^~~.*?~~\s*", "", row[2], count=1)
        closed = bool(CLOSED.match(discrepancy) or CLOSED.fullmatch(row[-1]))
        out[int(row[0])] = (closed, row)
    return out


def plain(text, width=110):
    text = re.sub(r"\*\*|`", "", text)
    return text if len(text) <= width else text[: width - 1] + "…"


def queue_rows():
    return table(QUEUE.read_text(encoding="utf-8"), QUEUE_COLUMNS)


def check(backlog):
    problems, seen = [], set()
    rows = queue_rows()
    if not rows:
        problems.append("docs/OWNER_QUEUE.md: no queue table found")
    for line, (qid, since, item, when, status, where) in rows:
        where_rows = [int(n) for n in ROW_LINK.findall(where)]
        if not re.fullmatch(r"Q[1-9][0-9]*", qid) or qid in seen:
            problems.append(f"line {line}: id {qid!r} is not a new Q<number>")
        seen.add(qid)
        if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", since):
            problems.append(f"line {line}: since {since!r} is not a date")
        if not item or not when:
            problems.append(f"line {line}: empty item or when")
        if not STATUS.match(status):
            problems.append(f"line {line}: unknown status {status!r}")
        missing = [n for n in where_rows if n not in backlog]
        if missing:
            problems.append(f"line {line}: {qid} links missing backlog rows {missing}")
        is_open = status.startswith(("open", "in progress", "waiting"))
        if is_open and where_rows and not missing and all(backlog[n][0] for n in where_rows):
            problems.append(f"line {line}: {qid} is {status!r} but its rows {where_rows} are closed")
    return problems


def report(backlog):
    groups = {"startable now": [], "in progress": [], "waiting on the owner or an event": [],
              "deferred by the owner": [], "other open owner rows": []}
    linked = set()
    for _, (qid, since, item, when, status, where) in queue_rows():
        if status.startswith(("done", "dropped")):
            continue
        linked.update(int(n) for n in ROW_LINK.findall(where))
        line = f"{qid} [{when}] {plain(item, 90)} -> {where}"
        if status.startswith("in progress"):
            groups["in progress"].append(line + f" ({status})")
        elif status.startswith("waiting"):
            groups["waiting on the owner or an event"].append(line)
        elif when.startswith(("now", "next free slot")) or "next free slot" in when:
            groups["startable now"].append(line)
        elif when.startswith("later"):
            groups["deferred by the owner"].append(line)
        else:
            groups["waiting on the owner or an event"].append(line)
    for number, (closed, row) in sorted(backlog.items()):
        text = row[2]
        if closed or number in linked or not OWNER_ROW.search(text):
            continue
        line = f"row {number} ({row[1]}): {plain(text)}"
        if WAITING.search(text):
            groups["waiting on the owner or an event"].append(line)
        elif DEFERRED.search(text):
            groups["deferred by the owner"].append(line)
        else:
            groups["other open owner rows"].append(line)
    for name, lines in groups.items():
        print(f"== {name}: {len(lines)}")
        for line in lines:
            print("  " + line)
    total = sum(len(v) for v in groups.values())
    print(f"VERDICT: {total} open owner items, {len(groups['startable now'])} startable now "
          f"(docs/OWNER_QUEUE.md, docs/FIDELITY_BACKLOG.md)")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="validate docs/OWNER_QUEUE.md")
    args = parser.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    try:
        backlog = backlog_rows()
        if args.check:
            problems = check(backlog)
            for p in problems:
                print("FAIL: " + p)
            print(f"VERDICT: owner queue {'fails' if problems else 'passes'} "
                  f"({len(queue_rows())} items, {len(problems)} problems)")
            return 1 if problems else 0
        report(backlog)
        return 0
    except ValueError as error:
        print(f"FAIL: {error}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
