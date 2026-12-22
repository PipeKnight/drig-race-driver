"""Self-test of tools/backlog_merge.py: row conflicts are merged or refused, new rows get their numbers.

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
  new-rows   main appends row 4, the topic two placeholder rows: resolved, placeholders last;
  range      both sides append a different row 4 and the topic mentions "rows 3-5": refused;
  both-edit  both sides edit row 3 differently (main also appends row 4): refused;
  remove     main appends row 4, the topic removes row 3: refused;
  other      both sides append a row to the other numbered table: refused.
Then `number` runs in rebased checkouts with a log file and a file the topic did not touch:
  taken      both sides append a different row 4: main keeps 4, the topic's row gets 550, and
             only the topic's own mentions of row 4 follow it;
  apart      the same with the two rows far apart, so that git merges them without a conflict;
  numbered   placeholder rows (one in the middle of the table) get 550 and 551 at the end of the
             table, their mentions follow, `new-<slug>.md` and unknown placeholders stay.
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


def scenario(tmp, name, main_doc, topic_doc, main_log=None, topic_log=None, resolve=True):
    repo = Path(tmp) / name
    repo.mkdir()
    hooks = Path(tmp) / "no-hooks"
    hooks.mkdir(exist_ok=True)
    git(repo, "init", "-q", "-b", "main")
    git(repo, "config", "core.autocrlf", "true")
    git(repo, "config", "core.hooksPath", str(hooks))
    path = repo / DOC
    path.parent.mkdir(parents=True)

    def commit(text, msg, log=None):
        path.write_bytes(text.replace("\n", "\r\n").encode("utf-8"))
        if log is not None:
            (repo / f"{msg}.md").write_bytes(log.replace("\n", "\r\n").encode("utf-8"))
        git(repo, "add", "-A")
        git(repo, "commit", "-q", "-m", msg)

    commit(BASE, "base")
    git(repo, "checkout", "-q", "-b", "topic")
    commit(topic_doc, "topic", topic_log)
    git(repo, "checkout", "-q", "main")
    commit(main_doc, "main", main_log)
    git(repo, "checkout", "-q", "topic")
    stopped = git(repo, "rebase", "main", check=False).returncode != 0
    res = run(repo, sys.executable, "-I", str(TOOL), "resolve", check=False) if resolve else None
    return repo, stopped, res


def numbering(tmp):
    """The `number` cases; returns the failures and the names that passed."""
    failures, done = [], []
    last3 = row(3, "three").replace("| t | three |", "| c | three |")
    first1 = "|---|---|---|---|---|---|---|---|\n"
    log = "- See row 4, rows 3, 4 and 7, row 41, 4 rows and row 4.5.\n"
    log_550 = "- See row 550, rows 3, 550 and 7, row 41, 4 rows and row 4.5.\n"
    plain = add_after(BASE, last3, row(4, "main four"))
    a, b = "new-door-gap-3f2a", "new-taken-door-00ff"
    placed = add_after(add_after(BASE, first1, row(a, f"gap, see row {b}")), last3, row(b, "door"))
    named = "- Rows {0} and {1}: [x](new-door-gap-3f2a.md), Fnew-door-gap-3f2a.\n- row new-lost-row-1234\n"
    cases = {
        "taken": (plain, add_after(BASE, last3, row(4, "topic four")), log,
                  plain.replace(row(4, "main four"), row(4, "main four") + row(4, "topic four").replace("| 4 |", "| 550 |")),
                  log_550, True, "numbered row 4 -> 550"),
        "apart": (plain, add_after(BASE, first1, row(4, "topic four")), log,
                  plain.replace(row(4, "main four"), row(4, "main four") + row(4, "topic four").replace("| 4 |", "| 550 |")),
                  log_550, False, "numbered row 4 -> 550"),
        "numbered": (BASE, placed, named.format(a, b),
                     add_after(BASE, last3, row(550, "gap, see row 551").replace("F550", f"F{a}")
                               + row(551, "door").replace("F551", f"F{b}")),
                     named.format(550, 551), False, f"numbered row {b} -> 551"),
    }
    for name, (main_doc, topic_doc, topic_log, want, want_log, stops, report) in cases.items():
        try:
            repo, stopped, res = scenario(tmp, name, main_doc, topic_doc, log, topic_log, resolve=stops)
            if stopped != stops:
                failures.append(f"{name}: rebase stopped: {stopped}, expected {stops}")
                continue
            if stops:
                git(repo, "rebase", "--continue")
            res = run(repo, sys.executable, "-I", str(TOOL), "number", "--base", "main", check=False)
            if res.returncode or report not in res.stdout:
                failures.append(f"{name}: exit {res.returncode}, {res.stdout.strip()!r} lacks {report!r}")
                continue
            for file, text in ((DOC, want), ("topic.md", want_log), ("main.md", log)):
                got = (repo / file).read_bytes().decode("utf-8")
                if got != text.replace("\n", "\r\n"):
                    failures.append(f"{name}: {file} differs: {got[-420:]!r}")
            if (name == "numbered") != ("mentions row new-lost-row-1234" in res.stdout):
                failures.append(f"{name}: wrong note about unknown placeholders: {res.stdout.strip()!r}")
            again = run(repo, sys.executable, "-I", str(TOOL), "number", "--base", "main", check=False)
            if again.returncode or "numbered" in again.stdout:
                failures.append(f"{name}: a second run is no no-op: {again.stdout.strip()!r}")
            done.append(name)
        except Exception as error:
            failures.append(f"{name}: {error}")
    return failures, done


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
        "new-rows": (four, add_after(BASE, last3, row("new-b-22ff", "b") + row("new-a-11ee", "a")),
                     add_after(BASE, last3, row(4, "main four") + row("new-b-22ff", "b") + row("new-a-11ee", "a")),
                     "added rows 4, new-b-22ff, new-a-11ee"),
        "range": (four, add_after(BASE, last3, row(4, "topic four, with rows 3-5")), None, 'inside the range "3-5"'),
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
        more, passed = numbering(tmp)
    failures.extend(more)
    done.extend(passed)
    if failures:
        print("backlog_merge_test: FAIL: " + " | ".join(failures))
        return 1
    print(f"backlog_merge_test: PASS {len(done)} cases: " + "; ".join(done))
    return 0


if __name__ == "__main__":
    sys.exit(main())
