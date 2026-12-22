"""Self-test of tools/symbols_merge.py: rows and columns of both sides are combined, real clashes refused.

    py -I tools/symbols_merge_test.py        # prints one PASS/FAIL line

Merges small tables in memory (additions on both sides, one address added twice, different columns
of one row, list columns, removals, clashes), checks that the real docs/re/symbols.tsv passes
through unchanged, and resolves one real rebase conflict in a throwaway repository through the
command line. Python standard library and git only; a few seconds.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from symbols_merge import COLUMNS, DEFAULT_PATH, Refused, merge_texts  # noqa: E402


def table(*rows):
    return "\n".join("\t".join(r) for r in [COLUMNS, *rows]) + "\n"


def sym(address, name="", port="not ported", doc="", entry="", confidence="", conflicts="", comment=""):
    return [address, name, "func", port, doc, entry, confidence, conflicts, comment]


A, B, C, D = "0x00401000", "0x00402000", "0x00403000", "0x00404000"
BASE = [sym(A, "alpha", doc="docs/A.md:1"), sym(C, "gamma", doc="docs/C.md:1 ; docs/C.md:2")]
a, c = BASE
# name: (base rows, main rows, change rows, expected rows or the refusal text)
CASES = {
    "adds": (BASE, [a, sym(B, "beta"), c], [a, c, sym(D, "delta")], [a, sym(B, "beta"), c, sym(D, "delta")]),
    "same address": (BASE, [a, sym(B, "beta", doc="docs/X.md", comment="one"), c],
                     [a, sym(B, "bravo", port="x.rs", doc="docs/Y.md", comment="two"), c],
                     [a, sym(B, "beta", port="x.rs", doc="docs/X.md ; docs/Y.md", conflicts="bravo",
                             comment="one | two"), c]),
    "columns": (BASE, [sym(A, "alpha", doc="docs/A.md:1", confidence="[V]"), c],
                [sym(A, "alpha2", doc="docs/A.md:1", entry="F1"), c],
                [sym(A, "alpha2", doc="docs/A.md:1", entry="F1", confidence="[V]"), c]),
    "lists": (BASE, [a, sym(C, "gamma", doc="docs/C.md:1 ; docs/C.md:9")],
              [a, sym(C, "gamma", doc="docs/C.md:1 ; docs/C.md:2 ; docs/D.md:3")],
              [a, sym(C, "gamma", doc="docs/C.md:1 ; docs/C.md:9 ; docs/D.md:3")]),
    "removal": (BASE, [a], [a, c, sym(D, "delta")], [a, sym(D, "delta")]),
    "name clash": (BASE, [sym(A, "one", doc="docs/A.md:1"), c], [sym(A, "two", doc="docs/A.md:1"), c],
                   f"both sides change the name of {A}"),
    "removed and changed": (BASE, [a], [a, sym(C, "gamma3")], f"one side removes {C}"),
    "bad row": (BASE, [a, c], [a, c, [B, "short"]], "columns instead of 9"),
}


def git(cwd, *args, check=True):
    r = subprocess.run(["git", "-c", "user.name=test", "-c", "user.email=test@example.invalid",
                        "-c", "core.editor=true", *args], cwd=cwd, capture_output=True, text=True)
    if check and r.returncode:
        raise RuntimeError(f"git {' '.join(args)}: {r.stdout}{r.stderr}")
    return r


def rebase_case(tmp):
    base, main, change, want = (table(*rows) for rows in CASES["same address"])
    repo = Path(tmp) / "repo"
    (repo / "docs/re").mkdir(parents=True)
    git(repo, "init", "-q", "-b", "main")
    git(repo, "config", "core.autocrlf", "true")
    git(repo, "config", "core.hooksPath", str(Path(tmp) / "none"))
    for branch, text in (("main", base), ("topic", change), ("main", main)):
        if branch == "topic":
            git(repo, "checkout", "-q", "-b", "topic")
        elif text == main:
            git(repo, "checkout", "-q", "main")
        (repo / DEFAULT_PATH).write_bytes(text.replace("\n", "\r\n").encode())
        git(repo, "add", "-A")
        git(repo, "commit", "-q", "-m", branch)
    git(repo, "checkout", "-q", "topic")
    if git(repo, "rebase", "main", check=False).returncode == 0:
        return "the rebase did not stop"
    r = subprocess.run([sys.executable, "-I", str(HERE / "symbols_merge.py"), "resolve"],
                       cwd=repo, capture_output=True, text=True)
    if r.returncode or "1 row(s) from the change, columns combined in " + B not in r.stdout:
        return f"exit {r.returncode}: {r.stdout}{r.stderr}"
    git(repo, "rebase", "--continue")
    if git(repo, "show", f"HEAD:{DEFAULT_PATH}").stdout != want:
        return "committed text differs"
    return "checkout not clean" if git(repo, "status", "--porcelain").stdout.strip() else None


def main():
    failures = []
    for name, (base, ours, theirs, want) in CASES.items():
        try:
            got = merge_texts(table(*base), table(*ours), table(*theirs))[0]
        except Refused as why:
            got = str(why)
        ok = want in got if isinstance(want, str) else got == table(*want)
        if not ok:
            failures.append(f"{name}: got {got!r}")
    real = (HERE.parent / DEFAULT_PATH).read_bytes().decode("utf-8").replace("\r\n", "\n")
    if merge_texts(real, real, real)[0] != real:
        failures.append("the real table does not pass through unchanged")
    with tempfile.TemporaryDirectory(prefix="symbols-merge-test-") as tmp:
        why = rebase_case(tmp)
        if why:
            failures.append(f"rebase: {why}")
    if failures:
        print("symbols_merge_test: FAIL: " + " | ".join(failures))
        return 1
    print(f"symbols_merge_test: PASS {len(CASES) + 2} cases")
    return 0


if __name__ == "__main__":
    sys.exit(main())
