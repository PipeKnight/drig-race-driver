"""Resolve a rebase conflict in docs/FIDELITY_BACKLOG.md where the sides appended rows or edited different rows.

    py -I tools/backlog_merge.py resolve [--path docs/FIDELITY_BACKLOG.md]

Run in a checkout whose rebase or cherry-pick stopped with the file unmerged; tools/push_main.ps1
calls it next to `log_entry.py check --fix` (docs/TOOLCHAIN.md "Pushing to main", backlog rows
351 and 352). It reads the three index stages (base, ours, theirs), merges them again with
`git merge-file --diff3` and accepts each conflict hunk only when:
  - the hunk lies in the numbered table (the one headed `| # | area | discrepancy | ... |`),
    not in another table or in prose;
  - every line of the hunk, on all three sides, is a numbered row of that table, each number
    once per side;
  - each side keeps every base row of the hunk (no removal); a base row edited by one side
    and kept unchanged by the other is taken edited (row 352), while different edits of the
    same row on both sides are refused (identical edits count once);
  - new rows carry numbers the base table does not hold, and the two sides add no number
    twice (a row added identically on both sides counts once).
The resolved hunk holds the base rows (with the one-sided edits) and both sides' new rows,
ordered by row number; the whole numbered table must then hold every number once. The result
is staged (`git update-index`) and checked out, line endings by the checkout's own settings.
Anything else prints `backlog_merge: REFUSED: <reason>`, exits 1 and leaves the file unmerged, so
push_main aborts the rebase and stops as before. Python standard library and git only.
Self-test: tools/backlog_merge_test.py.
"""

import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

DEFAULT_PATH = "docs/FIDELITY_BACKLOG.md"
COLUMNS = ("#", "area", "discrepancy", "evidence", "impact", "needs", "size", "owner")
CELL_SEPARATOR = re.compile(r"(?<!\\)\|")
ROW = re.compile(r"^\|\s*([1-9][0-9]*)\s*\|")
MARKER = 31
OURS, BASE, SEP, THEIRS = "<" * MARKER, "|" * MARKER, "=" * MARKER, ">" * MARKER


class Refused(Exception):
    pass


def bare(line):
    return line.rstrip("\r\n")


def cells(line):
    line = bare(line).strip()
    return tuple(part.strip() for part in CELL_SEPARATOR.split(line[1:-1]))


def row_number(line):
    m = ROW.match(bare(line))
    return int(m.group(1)) if m else None


def is_header(line):
    line = bare(line).strip()
    return line.startswith("|") and line.endswith("|") and cells(line) == COLUMNS


def table_numbers(lines):
    """Row numbers of the numbered table, in file order (duplicates kept)."""
    out, inside = [], False
    for line in lines:
        if not inside:
            inside = is_header(line)
            continue
        if not bare(line).strip().startswith("|"):
            break
        n = row_number(line)
        if n is not None:
            out.append(n)
    return out


def in_numbered_table(done):
    """True when the lines already written end inside the numbered table."""
    for line in reversed(done):
        if not bare(line).strip().startswith("|"):
            return False
        if is_header(line):
            return True
    return False


def merge_hunk(base, ours, theirs, base_numbers):
    """The resolved lines of one conflict hunk with its added and edited numbers, or Refused.

    Rows are keyed by number: a base row that one side edits and the other keeps is taken
    edited (row 352); edits of one row on both sides (unless identical), removals, duplicate
    additions and lines that are no numbered row are refused."""
    sides = {}
    for side, lines in (("base", base), ("ours", ours), ("theirs", theirs)):
        rows = {}
        for line in lines:
            n = row_number(line)
            if n is None:
                raise Refused(f"the conflict holds a line that is no numbered row ({side}: {bare(line)[:60]!r})")
            if n in rows:
                raise Refused(f"{side} holds row {n} twice in one conflict")
            rows[n] = line
        sides[side] = rows
    b, o, t = sides["base"], sides["ours"], sides["theirs"]
    out, added, edited = {}, [], []
    for n, line in b.items():
        for side, rows in (("ours", o), ("theirs", t)):
            if n not in rows:
                raise Refused(f"{side} removes existing row {n}")
        o_new, t_new = bare(o[n]) != bare(line), bare(t[n]) != bare(line)
        if o_new and t_new and bare(o[n]) != bare(t[n]):
            raise Refused(f"both sides edit existing row {n}")
        out[n] = o[n] if o_new else t[n] if t_new else line
        if o_new or t_new:
            edited.append(n)
    for side, rows in (("ours", o), ("theirs", t)):
        for n, line in rows.items():
            if n in b:
                continue
            if n in base_numbers:
                raise Refused(f"{side} adds row {n}, which the base table already holds elsewhere")
            if n in out:
                if bare(out[n]) == bare(line):
                    continue
                raise Refused(f"row {n} is added twice (ours and theirs)")
            out[n] = line
            added.append(n)
    return [out[n] for n in sorted(out)], sorted(added), sorted(edited)


def merge_texts(base, ours, theirs):
    """Three-way merge of the backlog text. Returns (merged text, added numbers, edited numbers, hunks)."""
    with tempfile.TemporaryDirectory(prefix="backlog-merge-") as tmp:
        paths = []
        for name, text in (("ours", ours), ("base", base), ("theirs", theirs)):
            p = Path(tmp) / name
            p.write_bytes(text.encode("utf-8"))
            paths.append(str(p))
        r = subprocess.run(
            ["git", "merge-file", "-p", "--diff3", f"--marker-size={MARKER}",
             "-L", "ours", "-L", "base", "-L", "theirs", *paths],
            capture_output=True)
    if r.returncode < 0 or r.returncode > 127:
        raise Refused(f"git merge-file failed ({r.returncode}): {r.stderr.decode(errors='replace').strip()}")
    merged = r.stdout.decode("utf-8")
    base_numbers = set(table_numbers(base.splitlines(keepends=True)))
    out, added_all, edited_all, hunks = [], [], [], 0
    state, parts = None, {}
    for line in merged.splitlines(keepends=True):
        b = bare(line)
        if state is None:
            if b.startswith(OURS + " ") or b == OURS:
                state, parts = "ours", {"ours": [], "base": [], "theirs": []}
                if not in_numbered_table(out):
                    raise Refused(f"a conflict outside the numbered table (after line {len(out)} of the merge)")
                continue
            out.append(line)
            continue
        if b.startswith(BASE + " ") or b == BASE:
            state = "base"
        elif b == SEP:
            state = "theirs"
        elif b.startswith(THEIRS + " ") or b == THEIRS:
            lines, added, edited = merge_hunk(parts["base"], parts["ours"], parts["theirs"], base_numbers)
            out.extend(lines)
            added_all.extend(added)
            edited_all.extend(edited)
            hunks += 1
            state = None
        else:
            parts[state].append(line)
    if state is not None:
        raise Refused("unterminated conflict in git merge-file output")
    if not hunks:
        raise Refused("git merge-file found no conflict to resolve")
    numbers = table_numbers(out)
    dups = sorted({n for n in numbers if numbers.count(n) > 1})
    if dups:
        raise Refused(f"the merged table holds row number(s) {', '.join(map(str, dups))} twice")
    # A hunk's last row must still end its line before the next one.
    for i, line in enumerate(out[:-1]):
        if not line.endswith("\n"):
            out[i] = line + "\n"
    return "".join(out), sorted(added_all), sorted(edited_all), hunks


def git(*args, data=None):
    r = subprocess.run(["git", *args], input=data, capture_output=True)
    if r.returncode != 0:
        raise Refused(f"git {' '.join(args)} failed: {r.stderr.decode(errors='replace').strip()}")
    return r.stdout


def resolve(path):
    stages = {}
    for entry in git("ls-files", "-u", "-z", "--", path).decode("utf-8").split("\0"):
        if not entry:
            continue
        meta, _, name = entry.partition("\t")
        mode, sha, stage = meta.split()
        if name == path:
            stages[int(stage)] = (mode, sha)
    if not stages:
        raise Refused(f"{path} is not unmerged")
    if set(stages) != {1, 2, 3}:
        raise Refused(f"{path} lacks a base, ours or theirs version (stages {sorted(stages)})")
    if len({stages[2][0], stages[3][0]}) != 1:
        raise Refused(f"{path}: the two sides differ in file mode")
    text = {k: git("cat-file", "blob", sha).decode("utf-8") for k, (_, sha) in stages.items()}
    merged, added, edited, hunks = merge_texts(text[1], text[2], text[3])
    sha = git("hash-object", "-w", "--no-filters", "--stdin", data=merged.encode("utf-8")).decode().strip()
    git("update-index", "--cacheinfo", f"{stages[2][0]},{sha},{path}")
    git("checkout", "--", path)
    return added, edited, hunks


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    res = sub.add_parser("resolve", help="resolve the unmerged backlog in the current checkout")
    res.add_argument("--path", default=DEFAULT_PATH, help="repository-relative path (default %(default)s)")
    args = parser.parse_args()
    try:
        added, edited, hunks = resolve(args.path)
    except Refused as why:
        print(f"backlog_merge: REFUSED: {why}")
        return 1
    print(f"backlog_merge: resolved {args.path}: {hunks} conflict(s), added rows "
          f"{', '.join(map(str, added)) or 'none'} kept from both sides"
          f"{', one-sided edit of row(s) ' + ', '.join(map(str, edited)) if edited else ''}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
