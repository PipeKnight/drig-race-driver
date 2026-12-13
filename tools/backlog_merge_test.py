"""Self-test of tools/backlog_merge.py: added rows and one-sided row edits are merged, the rest refused.

    py -I tools/backlog_merge_test.py        # prints one PASS/FAIL line

Each case builds a throwaway repository (core.autocrlf true, as on the project's Windows
checkouts) holding a small FIDELITY_BACKLOG.md with a second numbered table above the main one,
commits one change on main and another on a topic branch, rebases the topic onto main and runs
`backlog_merge.py resolve` in the stopped rebase:
  add-only   main appends rows 4 and 6, the topic row 5: resolved, rows 1-6 in order, the
             rebase continues and the checkout is clean (CRLF in the working file);
  edit       main appends row 4, the topic edits row 3 (the last row, as when a session marks
             it closed): resolved with the edit and row 4 (row 352);
  edit-main  the same with the sides swapped (main edits row 3, the topic appends row 4);
  duplicate  both sides append a different row 4: refused, the file stays unmerged;
  both-edit  both sides edit row 3 differently (main also appends row 4): refused;
  remove     main appends row 4, the topic removes row 3: refused;
  other      both sides append a row to the other numbered table: refused.
Python standard library and git only; a few seconds.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

TOOL = Path(__file__).resolve().with_name("backlog_merge.py")
DOC = "docs/FIDELITY_BACKLOG.md"

BASE = """# Fidelity backlog

## Intentional differences

| # | name |
|---|---|
| 1 | first |
| 2 | second |

## Table

| # | area | discrepancy | evidence | impact | needs | size | owner |
|---|---|---|---|---|---|---|---|
| 1 | a | one | F1 | L | S | S | x |
| 2 | b | two | F2 | L | S | S | x |
| 3 | c | three | F3 | L | S | S | x |

## Closed in this sweep

- nothing
"""


def row(n, text):
    return f"| {n} | t | {text} | F{n} | L | S | S | x |\n"


def add_after(doc, anchor, new):
    assert anchor in doc, anchor
    return doc.replace(anchor, anchor + new, 1)


def run(cwd, *args, check=True):
    r = subprocess.run(args, cwd=cwd, capture_output=True, text=True)
    if check and r.returncode != 0:
        raise RuntimeError(f"{' '.join(args)} failed: {r.stdout}{r.stderr}")
    return r


def git(cwd, *args, check=True):
    return run(cwd, "git", "-c", "user.name=test", "-c", "user.email=test@example.invalid",
               "-c", "core.editor=true", *args, check=check)


def scenario(tmp, name, main_doc, topic_doc):
    repo = Path(tmp) / name
    repo.mkdir()
    hooks = Path(tmp) / "no-hooks"
    hooks.mkdir(exist_ok=True)
    git(repo, "init", "-q", "-b", "main")
    git(repo, "config", "core.autocrlf", "true")
    git(repo, "config", "core.hooksPath", str(hooks))
    path = repo / DOC
    path.parent.mkdir(parents=True)

    def commit(text, msg):
        path.write_bytes(text.replace("\n", "\r\n").encode("utf-8"))
        git(repo, "add", DOC)
        git(repo, "commit", "-q", "-m", msg)

    commit(BASE, "base")
    git(repo, "checkout", "-q", "-b", "topic")
    commit(topic_doc, "topic")
    git(repo, "checkout", "-q", "main")
    commit(main_doc, "main")
    git(repo, "checkout", "-q", "topic")
    stopped = git(repo, "rebase", "main", check=False).returncode != 0
    res = run(repo, sys.executable, "-I", str(TOOL), "resolve", check=False)
    return repo, stopped, res


def main():
    failures, done = [], []
    last3 = row(3, "three").replace("| t | three |", "| c | three |")
    last_other = "| 2 | second |\n"
    edited = BASE.replace("| c | three |", "| c | **closed** three |")
    four = add_after(BASE, last3, row(4, "main four"))
    with_four = add_after(edited, last3.replace("| c | three |", "| c | **closed** three |"), row(4, "main four"))
    # name: (main text, topic text, expected merged text or None for a refusal, report part)
    cases = {
        "add-only": (add_after(BASE, last3, row(4, "main four") + row(6, "main six")),
                     add_after(BASE, last3, row(5, "topic five")),
                     add_after(BASE, last3, row(4, "main four") + row(5, "topic five") + row(6, "main six")),
                     "added rows 4, 5, 6"),
        "edit": (four, edited, with_four, "one-sided edit of row(s) 3"),
        "edit-main": (edited, four, with_four, "one-sided edit of row(s) 3"),
        "duplicate": (four, add_after(BASE, last3, row(4, "topic four")), None, "row 4 is added twice"),
        "both-edit": (add_after(BASE.replace("| c | three |", "| c | three, main |"),
                                last3.replace("| c | three |", "| c | three, main |"), row(4, "main four")),
                      edited, None, "both sides edit existing row 3"),
        "remove": (four, BASE.replace(last3, ""), None, "removes existing row 3"),
        "other": (add_after(BASE, last_other, "| 3 | main third |\n"),
                  add_after(BASE, last_other, "| 3 | topic third |\n"), None, "outside the numbered table"),
    }
    with tempfile.TemporaryDirectory(prefix="backlog-merge-test-") as tmp:
        for name, (main_doc, topic_doc, want, report) in cases.items():
            try:
                repo, stopped, res = scenario(tmp, name, main_doc, topic_doc)
                out = res.stdout.strip()
                if not stopped:
                    failures.append(f"{name}: the rebase did not stop on a conflict")
                    continue
                if report not in out:
                    failures.append(f"{name}: report lacks {report!r}: {out!r}")
                if want is not None:
                    if res.returncode != 0:
                        failures.append(f"{name}: expected resolved, got exit {res.returncode}: {out}")
                        continue
                    cont = git(repo, "rebase", "--continue", check=False)
                    if cont.returncode != 0:
                        failures.append(f"{name}: rebase --continue failed: {cont.stdout}{cont.stderr}")
                        continue
                    blob = git(repo, "show", f"HEAD:{DOC}").stdout
                    if blob != want:
                        failures.append(f"{name}: merged text differs from the expected one")
                    work = (repo / DOC).read_bytes()
                    if b"\r\n" not in work or b"<<<<" in work:
                        failures.append(f"{name}: working file lacks CRLF or holds conflict markers")
                    if git(repo, "status", "--porcelain").stdout.strip():
                        failures.append(f"{name}: checkout not clean after the rebase")
                else:
                    if res.returncode != 1 or "REFUSED" not in out:
                        failures.append(f"{name}: expected REFUSED exit 1, got exit {res.returncode}: {out}")
                        continue
                    unmerged = git(repo, "diff", "--name-only", "--diff-filter=U").stdout.split()
                    if unmerged != [DOC]:
                        failures.append(f"{name}: the file should stay unmerged, got {unmerged}")
                    git(repo, "rebase", "--abort")
                done.append(f"{name} ({out.removeprefix('backlog_merge: ')[:70]})")
            except Exception as error:  # report every case
                failures.append(f"{name}: {error}")
    if failures:
        print("backlog_merge_test: FAIL: " + " | ".join(failures))
        return 1
    print(f"backlog_merge_test: PASS {len(done)} cases: " + "; ".join(done))
    return 0


if __name__ == "__main__":
    sys.exit(main())
