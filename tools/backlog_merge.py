"""Number new rows of docs/FIDELITY_BACKLOG.md at push time and resolve its rebase conflicts.

    py -I tools/backlog_merge.py new "Short title"
    py -I tools/backlog_merge.py number [--base origin/main] [--path docs/FIDELITY_BACKLOG.md]
    py -I tools/backlog_merge.py resolve [--path docs/FIDELITY_BACKLOG.md]

`new` prints a placeholder such as `new-door-gap-3f2a`. Write it into the first cell of the new
row and mention the row elsewhere as "row new-<slug>"; nobody picks a number by hand.

`number` (tools/push_main.ps1 runs it after the rebase) gives every placeholder row the next free
number, moves it to the end of the numbered table and rewrites the placeholder in every tracked
file changed since --base. A number that the change and --base both added (the table then holds it
twice) is replaced the same way: the row of the change gets the next free number, and its mentions
("row 507", "rows 507 and 508") are rewritten in the lines the change added, nowhere else. Each
result is printed as `backlog_merge: numbered row <old> -> <number>`.

`resolve` works in a checkout whose rebase or cherry-pick stopped with the file unmerged (backlog
rows 351 and 352). It reads the three index stages (base, ours, theirs), merges them again with
`git merge-file --diff3` and accepts each conflict hunk only when:
  - the hunk lies in the numbered table (the one headed `| # | area | discrepancy | ... |`),
    not in another table or in prose;
  - every line of the hunk, on all three sides, is a numbered or placeholder row of that table,
    each once per side;
  - each side keeps every base row of the hunk (no removal); a base row edited by one side
    and kept unchanged by the other is taken edited (row 352), while different edits of the
    same row on both sides are refused (identical edits count once);
  - new rows carry numbers the base table does not hold. A row added identically on both sides
    counts once. When both sides added different rows under one number, "ours" (main) keeps it
    and the other row becomes the placeholder `new-taken-<number>-<hex>`, which `number` then
    replaces; this is refused when the change mentions the number inside a range ("rows 505-509").
The resolved hunk holds the base rows (with the one-sided edits) and both sides' new rows,
ordered by row number, placeholders last; the whole numbered table must then hold every number
once. The result is staged (`git update-index`) and checked out, line endings by the checkout's
own settings. Anything else prints `backlog_merge: REFUSED: <reason>`, exits 1 and leaves the file
unmerged, so push_main aborts the rebase and stops. Python standard library and git only.
Self-test: tools/backlog_merge_test.py.
"""

import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

DEFAULT_PATH = "docs/FIDELITY_BACKLOG.md"
COLUMNS = ("#", "area", "discrepancy", "evidence", "impact", "needs", "size", "owner")
CELL_SEPARATOR = re.compile(r"(?<!\\)\|")
ROW = re.compile(r"^\|\s*([1-9][0-9]*)\s*\|")
TOKEN = r"new-[a-z0-9]+(?:-[a-z0-9]+)*"
PLACEHOLDER = re.compile(rf"^\|\s*({TOKEN})\s*\|")
TAKEN = re.compile(r"new-taken-([1-9][0-9]*)-[0-9a-f]+")
# "row 507", "rows 505, 507 and 509", "rows 505-509"; not "row 507.5".
ITEM = r"\d+(?:\s*[\u2013-]\s*\d+)?(?!\d|\.\d|\s+rows?\b)"
MENTION = re.compile(rf"\b([Rr]ows?\s+)({ITEM}(?:(?:\s*[,/&]\s*(?:and\s+)?|\s+and\s+){ITEM})*)")
# Numbers up to 549 were handed out by hand to running sessions before rows were numbered here.
FIRST_FREE = 550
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


def row_key(line):
    """The number of a numbered row, the token of a placeholder row, else None."""
    m = PLACEHOLDER.match(bare(line))
    return m.group(1) if m else row_number(line)


def order(keys):
    """Numbers in ascending order, then placeholders in order of appearance."""
    keys = list(keys)
    return sorted(k for k in keys if isinstance(k, int)) + [k for k in keys if not isinstance(k, int)]


def is_header(line):
    line = bare(line).strip()
    return line.startswith("|") and line.endswith("|") and cells(line) == COLUMNS


def table_numbers(lines):
    """Row numbers of the numbered table, in file order (duplicates kept)."""
    return [n for _, n in table_rows(lines) if isinstance(n, int)]


def table_rows(lines):
    """(line index, key) of every numbered or placeholder row of the numbered table."""
    out, inside = [], False
    for i, line in enumerate(lines):
        if not inside:
            inside = is_header(line)
            continue
        if not bare(line).strip().startswith("|"):
            break
        key = row_key(line)
        if key is not None:
            out.append((i, key))
    return out


def free_taken(lines, upstream):
    """Turn the change's row under a number that upstream also holds into a placeholder, in place.

    Returns the numbers. Of two rows with one number, the one upstream does not hold is the change's."""
    rows, held = table_rows(lines), {bare(line) for line in upstream}
    taken = []
    for n in sorted({k for _, k in rows if isinstance(k, int)}):
        at = [i for i, k in rows if k == n]
        if len(at) == 1:
            continue
        mine = [i for i in at if bare(lines[i]) not in held]
        if len(at) != 2 or len(mine) != 1:
            raise Refused(f"the table holds row number {n} {len(at)} times and it is unclear which row is new")
        lines[mine[0]] = ROW.sub(lambda m: f"| new-taken-{n}-{os.urandom(2).hex()} |", lines[mine[0]], count=1)
        taken.append(n)
    return taken


def rewrite_mentions(text, number, new):
    """`text` with "row <number>" mentions changed to `new`; also the count and any range that holds it."""
    count, ranges = 0, []

    def item(m):
        nonlocal count
        ends = [int(x) for x in re.findall(r"\d+", m.group(0))]
        if len(ends) == 2:
            if ends[0] <= number <= ends[1]:
                ranges.append(m.group(0))
            return m.group(0)
        if ends[0] != number:
            return m.group(0)
        count += 1
        return str(new)

    out = MENTION.sub(lambda m: m.group(1) + re.sub(ITEM, item, m.group(2)), text)
    return out, count, ranges


def refuse_ranges(lines, taken):
    for n in taken:
        for line in lines:
            ranges = rewrite_mentions(line, n, n)[2]
            if ranges:
                raise Refused(f"row {n} is taken on main and the change mentions it inside the range "
                              f"\"{ranges[0]}\"; name the rows one by one or renumber by hand")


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
    edited (row 352); edits of one row on both sides (unless identical), removals and lines
    that are no numbered or placeholder row are refused. A number both sides added stays in the
    result twice, for free_taken."""
    sides = {}
    for side, lines in (("base", base), ("ours", ours), ("theirs", theirs)):
        rows = {}
        for line in lines:
            n = row_key(line)
            if n is None:
                raise Refused(f"the conflict holds a line that is no numbered row ({side}: {bare(line)[:60]!r})")
            if n in rows:
                raise Refused(f"{side} holds row {n} twice in one conflict")
            rows[n] = line
        sides[side] = rows
    b, o, t = sides["base"], sides["ours"], sides["theirs"]
    out, added, edited, second = {}, [], [], {}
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
                if not isinstance(n, int):
                    raise Refused(f"both sides add {n} with different text")
                second[n] = line
                continue
            out[n] = line
            added.append(n)
    lines = [line for n in order(out) for line in (out[n], second.get(n)) if line is not None]
    return lines, added, edited


def merge_texts(base, ours, theirs):
    """Three-way merge of the backlog text. Returns (text, added keys, edited keys, hunks, taken numbers)."""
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
    # A hunk's last row must still end its line before the next one.
    for i, line in enumerate(out[:-1]):
        if not line.endswith("\n"):
            out[i] = line + "\n"
    taken = free_taken(out, ours.splitlines(keepends=True))
    return "".join(out), order(added_all), order(edited_all), hunks, taken


def git(*args, data=None):
    r = subprocess.run(["git", *args], input=data, capture_output=True)
    if r.returncode != 0:
        raise Refused(f"git {' '.join(args)} failed: {r.stderr.decode(errors='replace').strip()}")
    return r.stdout


def resolve_with(path, merge):
    """Merge the three index stages of the unmerged `path` with merge(base, ours, theirs), then stage
    and check out the text it returns first. Returns the rest. Also used by tools/symbols_merge.py."""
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
    if stages[2][0] != stages[3][0]:
        raise Refused(f"{path}: the two sides differ in file mode")
    text = {k: git("cat-file", "blob", sha).decode("utf-8") for k, (_, sha) in stages.items()}
    merged, *rest = merge(text[1], text[2], text[3])
    sha = git("hash-object", "-w", "--no-filters", "--stdin", data=merged.encode("utf-8")).decode().strip()
    git("update-index", "--cacheinfo", f"{stages[2][0]},{sha},{path}")
    git("checkout", "--", path)
    return rest


def change_lines():
    """Message and added lines of the commit that the rebase or cherry-pick is applying."""
    for ref in ("REBASE_HEAD", "CHERRY_PICK_HEAD"):
        try:
            sha = git("rev-parse", "--verify", "--quiet", ref).decode().strip()
        except Refused:
            continue
        text = git("show", "-U0", "--format=%B", "--no-color", "--no-ext-diff", sha).decode("utf-8", "replace")
        message, _, diff = text.partition("\ndiff --git ")
        return message.split("\n") + [line[1:] for line in diff.split("\n") if line.startswith("+")]
    raise Refused("a row number is taken on main and no rebase or cherry-pick is running to check its mentions")


def resolve(path):
    def merge(base, ours, theirs):
        result = merge_texts(base, ours, theirs)
        if result[4]:
            refuse_ranges(change_lines(), result[4])
        return result
    return resolve_with(path, merge)


def slug(title):
    return re.sub(r"[^a-z0-9]+", "-", title.lower()).strip("-")[:32].rstrip("-")


def new_token(title):
    if not slug(title):
        raise Refused("the title needs latin letters or digits")
    return f"new-{slug(title)}-{os.urandom(2).hex()}"


def read_text(path):
    """The file as text with its own line ends and BOM, or None when it is no UTF-8 text."""
    try:
        return path.read_bytes().decode("utf-8")
    except (UnicodeDecodeError, OSError):
        return None


def added_line_numbers(base, name):
    """Zero-based numbers of the lines of `name` in the working tree that `base` does not hold."""
    out = set()
    diff = git("diff", "-U0", "--no-color", "--no-ext-diff", base, "--", name).decode("utf-8", "replace")
    for m in re.finditer(r"^@@ -\S+ \+(\d+)(?:,(\d+))? @@", diff, re.M):
        first, count = int(m.group(1)), int(m.group(2) or 1)
        out.update(range(first - 1, first - 1 + count))
    return out


def number(path, base):
    """Give placeholder rows and rows under a taken number the next free numbers. Returns (pairs, files, notes)."""
    root = Path(git("rev-parse", "--show-toplevel").decode("utf-8").strip())
    text = read_text(root / path)
    if text is None:
        return [], [], []
    lines = text.split("\n")
    try:
        upstream = git("show", f"{base}:{path}").decode("utf-8").split("\n")
    except Refused:
        git("rev-parse", "--verify", f"{base}^{{commit}}")  # a bad --base is an error, a missing file is not
        upstream = []
    found = free_taken(lines, upstream)
    rows = [(i, k) for i, k in table_rows(lines) if not isinstance(k, int)]
    if len({k for _, k in rows}) != len(rows):
        raise Refused("one placeholder is used by two rows")
    names = [n for n in git("diff", "--name-only", "-z", "--diff-filter=d", base).decode("utf-8").split("\0") if n]
    taken = {k: int(m.group(1)) for _, k in rows if (m := TAKEN.fullmatch(k))}
    texts = {n: t.split("\n") for n in names if n != path and (t := read_text(root / n)) is not None}
    texts[path] = lines
    mine = {}
    if taken:
        # Line numbers are read before anything moves; free_taken above changed cells, not lines.
        mine = {n: added_line_numbers(base, n) & set(range(len(t))) for n, t in texts.items()}
        for n, t in texts.items():
            refuse_ranges([t[i] for i in mine[n]], [*taken.values(), *found])
    free = max([FIRST_FREE - 1, *table_numbers(lines), *table_numbers(upstream)]) + 1
    new = {k: free + i for i, (_, k) in enumerate(rows)}
    before = {n: list(t) for n, t in texts.items()}
    if new:
        token = re.compile(rf"(?<![A-Za-z0-9-])(?:{'|'.join(map(re.escape, new))})(?![A-Za-z0-9-]|\.md)")
        for n, t in texts.items():
            for i in mine.get(n, ()):
                for k, old in taken.items():
                    t[i] = rewrite_mentions(t[i], old, new[k])[0]
            t[:] = [token.sub(lambda m: str(new[m.group(0)]), line) if "new-" in line else line for line in t]
        at = {i for i, _ in rows}
        end = max(i for i, _ in table_rows(lines)) + 1
        lines[:] = ([line for i, line in enumerate(lines[:end]) if i not in at]
                    + [lines[i] for i, _ in rows] + lines[end:])
    changed = [n for n, t in texts.items() if t != before[n]]
    for n in changed:
        (root / n).write_bytes("\n".join(texts[n]).encode("utf-8"))
    loose = re.compile(rf"\b[Rr]ows?\s+({TOKEN}-[0-9a-f]{{4}})(?![A-Za-z0-9-])")
    notes = sorted({f"{n} mentions row {m}, which is no row of the table"
                    for n, t in texts.items() for line in t if "new-" in line for m in loose.findall(line)})
    return [(taken.get(k, k), n) for k, n in new.items()], sorted(changed), notes


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    fresh = sub.add_parser("new", help="print a placeholder for the first cell of a new row")
    fresh.add_argument("title")
    num = sub.add_parser("number", help="replace placeholders and taken numbers with free numbers")
    num.add_argument("--base", default="origin/main", help="revision the change sits on (default %(default)s)")
    res = sub.add_parser("resolve", help="resolve the unmerged backlog in the current checkout")
    for p in (num, res):
        p.add_argument("--path", default=DEFAULT_PATH, help="repository-relative path (default %(default)s)")
    args = parser.parse_args()
    try:
        if args.command == "new":
            print(new_token(args.title))
            return 0
        if args.command == "number":
            pairs, files, notes = number(args.path, args.base)
            for old, new in pairs:
                print(f"backlog_merge: numbered row {old} -> {new}")
            if pairs:
                print(f"backlog_merge: rewrote {', '.join(files)}")
            for note in notes:
                print(f"backlog_merge: note: {note}")
            return 0
        added, edited, hunks, taken = resolve(args.path)
    except Refused as why:
        print(f"backlog_merge: REFUSED: {why}")
        return 1
    print(f"backlog_merge: resolved {args.path}: {hunks} conflict(s), added rows "
          f"{', '.join(map(str, added)) or 'none'} kept from both sides"
          f"{', one-sided edit of row(s) ' + ', '.join(map(str, edited)) if edited else ''}"
          f"{', row(s) ' + ', '.join(map(str, taken)) + ' already taken on main, renumbered next' if taken else ''}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
