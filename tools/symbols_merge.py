"""Resolve a rebase conflict in docs/re/symbols.tsv row by row, keyed by address.

    py -I tools/symbols_merge.py resolve [--path docs/re/symbols.tsv]

Works in a checkout whose rebase or cherry-pick stopped with the file unmerged; tools/push_main.ps1
runs it. "ours" is main, "theirs" the change. Every row of the three index stages is compared
column by column:
  - a row only one side added, changed or removed is taken from that side;
  - a column only one side changed is taken from that side;
  - `port`, `doc`, `entry` and `conflicts` are lists: both sides' additions are kept, and what one
    side removed goes (a real port replaces `not ported`);
  - an address new on both sides keeps main's name; the change's other name goes to `conflicts`,
    and two different comments are joined with " | ".
Anything else (both sides change the name, kind, confidence or comment of one row differently, or
one side removes a row the other changed) prints `symbols_merge: REFUSED: <reason>`, exits 1 and
leaves the file unmerged. Main's row order stays; a row main does not
have goes in front of the first higher address. The result is staged and checked out.
Python standard library and git only. Self-test: tools/symbols_merge_test.py.
"""

import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from backlog_merge import Refused, resolve_with  # noqa: E402

DEFAULT_PATH = "docs/re/symbols.tsv"
COLUMNS = ["address", "name", "kind", "port", "doc", "entry", "confidence", "conflicts", "comment"]
LISTS = {"port": " ; ", "doc": " ; ", "entry": " ", "conflicts": " "}
NOT_PORTED = "not ported"


def parse(side, text):
    lines = text.replace("\r\n", "\n").rstrip("\n").split("\n")
    if lines[0].split("\t") != COLUMNS:
        raise Refused(f"{side}: unexpected header")
    rows = {}
    for number, line in enumerate(lines[1:], 2):
        row = line.split("\t")
        if len(row) != len(COLUMNS):
            raise Refused(f"{side}: line {number} has {len(row)} columns instead of {len(COLUMNS)}")
        if row[0] in rows:
            raise Refused(f"{side}: {row[0]} is listed twice")
        rows[row[0]] = row
    return rows


def merge_list(base, ours, theirs, sep):
    base, ours, theirs = ([x for x in v.split(sep) if x] for v in (base, ours, theirs))
    out = [x for x in ours if x in theirs or x not in base]
    return out + [x for x in theirs if x not in base and x not in out]


def merge_row(address, base, ours, theirs):
    new = base is None
    base = base or [""] * len(COLUMNS)
    out, other_name = [], None
    for column, b, o, t in zip(COLUMNS, base, ours, theirs):
        if o == t or t == b:
            out.append(o)
        elif o == b:
            out.append(t)
        elif column in LISTS:
            items = merge_list(b, o, t, LISTS[column])
            if column == "port":
                items = [x for x in items if x != NOT_PORTED] or [NOT_PORTED]
            out.append(LISTS[column].join(items))
        elif new and column == "name":
            out.append(o)
            other_name = t
        elif new and column == "comment":
            out.append(f"{o} | {t}")
        else:
            raise Refused(f"both sides change the {column} of {address}")
    at = COLUMNS.index("conflicts")
    if other_name and other_name not in out[at].split():
        out[at] = f"{out[at]} {other_name}".strip()
    return out


def merge_texts(base, ours, theirs):
    """Returns (merged text, addresses that take something from the change, rows both sides touched)."""
    b, o, t = parse("base", base), parse("ours", ours), parse("theirs", theirs)
    out, both = {}, []
    for address in {*b, *o, *t}:
        rows = b.get(address), o.get(address), t.get(address)
        if rows[1] == rows[2] or rows[2] == rows[0]:
            row = rows[1]
        elif rows[1] == rows[0]:
            row = rows[2]
        elif rows[1] is None or rows[2] is None:
            raise Refused(f"one side removes {address} and the other changes it")
        else:
            row = merge_row(address, *rows)
            both.append(address)
        if row is not None:
            out[address] = row
    taken = [a for a in {*o, *out} if out.get(a) != o.get(a)]
    # Not a sort: the table has a few rows out of order, and moving them would touch foreign rows.
    order = [a for a in o if a in out]
    for address in sorted(set(out) - set(o)):
        order.insert(next((i for i, a in enumerate(order) if a > address), len(order)), address)
    text = "\n".join("\t".join(row) for row in [COLUMNS, *(out[a] for a in order)]) + "\n"
    return text, sorted(taken), sorted(both)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    res = sub.add_parser("resolve", help="resolve the unmerged symbol table in the current checkout")
    res.add_argument("--path", default=DEFAULT_PATH, help="repository-relative path (default %(default)s)")
    args = parser.parse_args()
    try:
        taken, both = resolve_with(args.path, merge_texts)
    except Refused as why:
        print(f"symbols_merge: REFUSED: {why}")
        return 1
    print(f"symbols_merge: resolved {args.path}: {len(taken)} row(s) from the change"
          f"{', columns combined in ' + ', '.join(both[:8]) + (' ...' if len(both) > 8 else '') if both else ''}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
