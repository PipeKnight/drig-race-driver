"""Why a change of Rust code must be checked on Windows: the push gate's rule for its helper machine.

    py -I tools/windows_reason.py --repo . --base <merge base>     # one JSON object: {"reason": null | "..."}

tools/prepush.ps1 (Get-WindowsReason) runs the cargo steps of a push on a Linux machine unless
the change needs Windows. This tool finds the changed lines of `crates/**/*.rs` (grid-probes left
out), in the old and in the new text, and looks at what stands around each:

  - the outermost function (or struct, constant, macro ...) that holds the line, with its attributes:
    any Windows-only code in it counts, wherever in it the line is;
  - every `mod`, `impl` and `trait` block around that: its own attributes count, its other members
    do not. A Windows-only test does not make its whole `mod tests` Windows-only;
  - the file: an inner attribute (`#![cfg(windows)]`), or a `mod name;` that is Windows-only, for the
    file or a folder above it.

Windows-only code is a `cfg`, `cfg_attr` or `cfg!` that names `windows` or `msvc` or that differs
between Windows and Linux (`not(unix)`), a `windows::` or `windows_sys::` path, and a look at
`consts::OS`. Blank and comment lines between an attribute and its item do not separate them. Lines
that are blank or a `//` comment do not count as changed. When a file cannot be read as Rust, any
such code anywhere in it counts: the rule may send a push to the PC for nothing, but it must not
miss Windows code. Exit code 1 (the gate then stays on the PC) when git fails.
Self-test: tools/windows_reason_test.py. Python standard library and git only.
"""

import argparse
import functools
import itertools
import json
import re
import subprocess
import sys
from pathlib import Path

LINUX = {"unix": True, "windows": False, 'target_os="linux"': True, 'target_family="unix"': True, 'target_env="gnu"': True}
WINDOWS = {"unix": False, "windows": True, 'target_os="windows"': True, 'target_family="windows"': True, 'target_env="msvc"': True}
KNOWN = ("target_os=", "target_family=", "target_env=")
PATHS = re.compile(r"\bwindows(_sys)?\s*::|\bconsts\s*::\s*(OS|FAMILY)\b")
CONTAINER = re.compile(r"^\s*(?:#\s*!?\[[^{}]*?\]\s*)*(?:pub\s*(?:\([^)]*\)\s*)?)?(?:default\s+|unsafe\s+)*(?:mod\s+\w+\s*$|impl\b|(?:auto\s+)?trait\b|extern\s*$)")
VALUE = re.compile(r"^\s*(?:#\s*\[[^{}]*?\]\s*)*(?:pub\s*(?:\([^)]*\)\s*)?)?(?:static\b|type\b|const\s+(?!(?:async|unsafe|extern|fn)\b))")
MOD_FILE = re.compile(r"((?:#\s*\[[^\n]*\]\s*|//[^\n]*\n\s*)+)(?:pub\s*(?:\([^)]*\)\s*)?)?mod\s+(\w+)\s*;")


class Unreadable(Exception):
    pass


def blank(text):
    """(code, uncommented): the text with comments and strings blanked, and with comments only; same offsets."""
    code, kept = list(text), list(text)

    def wipe(target, start, end):
        for i in range(start, end):
            if target[i] != "\n":
                target[i] = " "

    i, n = 0, len(text)
    raw = re.compile(r'(?:b|c)?r(#*)"')
    while i < n:
        c = text[i]
        if text.startswith("//", i):
            end = text.find("\n", i)
            end = n if end < 0 else end
            wipe(code, i, end)
            wipe(kept, i, end)
            i = end
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            if depth:
                raise Unreadable("open comment")
            wipe(code, i, j)
            wipe(kept, i, j)
            i = j
        elif c in "rbc" and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")) and (m := raw.match(text, i)):
            end = text.find('"' + m.group(1), m.end())
            if end < 0:
                raise Unreadable("open raw string")
            end += 1 + len(m.group(1))
            wipe(code, i, end)
            i = end
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            if j >= n:
                raise Unreadable("open string")
            wipe(code, i, j + 1)
            i = j + 1
        elif c == "'":
            if text.startswith("\\", i + 1):
                end = text.find("'", i + 3)
                if end < 0:
                    raise Unreadable("open character")
                wipe(code, i, end + 1)
                i = end + 1
            elif i + 2 < n and text[i + 2] == "'":
                wipe(code, i, i + 3)
                i += 3
            else:
                i += 1  # a lifetime
        else:
            i += 1
    return "".join(code), "".join(kept)


def predicate(text):
    """The parsed first argument of a cfg: ("all" | "any" | "not", parts) or an atom's name."""
    tokens = re.findall(r'"[^"]*"|\w+|[(),=]', text)
    at = 0

    def one():
        nonlocal at
        name = tokens[at]
        at += 1
        if at < len(tokens) and tokens[at] == "(":
            at += 1
            parts = []
            while tokens[at] != ")":
                parts.append(one())
                if tokens[at] == ",":
                    at += 1
            at += 1
            return (name, parts)
        if at < len(tokens) and tokens[at] == "=":
            at += 2
            return f"{name}={tokens[at - 1]}"
        return name

    return one()


def atoms(tree):
    return {tree} if isinstance(tree, str) else set().union(set(), *(atoms(p) for p in tree[1]))


def holds(tree, facts):
    if isinstance(tree, str):
        return facts[tree]
    name, parts = tree
    values = [holds(p, facts) for p in parts]
    return all(values) if name == "all" else any(values) if name == "any" else not values[0]


def cfgs(code, kept, start, end):
    """Every cfg in a range: (names Windows, can be on for Windows, differs from Linux)."""
    for m in re.compile(r"\bcfg(?:_attr)?\s*!?\s*\(").finditer(code, start, end):
        depth, j = 1, m.end()
        while j < len(code) and depth:
            depth += {"(": 1, ")": -1}.get(code[j], 0)
            j += 1
        text = kept[m.end():j - 1]
        named = bool(re.search(r"\bwindows\b|\bmsvc\b", text))
        try:
            tree = predicate(text)
            names = atoms(tree)
            free = [a for a in names if a not in ("unix", "windows") and not a.startswith(KNOWN)]
            if len(free) > 8:
                raise ValueError
            on, differs = False, False
            for values in itertools.product((False, True), repeat=len(free)):
                extra = dict(zip(free, values))
                here, there = ({a: extra.get(a, facts.get(a, False)) for a in names} for facts in (WINDOWS, LINUX))
                on |= holds(tree, here)
                differs |= holds(tree, here) != holds(tree, there)
        except (IndexError, KeyError, ValueError):
            on = differs = True
        yield named, on, differs


def attributes(code, kept, start, end):
    """Whether attributes in a range put their item on Windows, or on Windows differently."""
    return any(named or (on and differs) for named, on, differs in cfgs(code, kept, start, end))


def absent(code, kept, start, end):
    """Whether an item's own `#[cfg(...)]` leaves it out on Windows without naming Windows (`unix`)."""
    head = re.compile(r"(?:\s*#\s*\[[^\]]*\])*").match(code, start, end)
    return any(not named and not on
               for m in re.compile(r"#\s*\[\s*cfg\s*\([^\]]*\]").finditer(code, start, head.end())
               for named, on, _ in cfgs(code, kept, m.start(), m.end()))


@functools.lru_cache(maxsize=None)
def anywhere(code, kept, start, end):
    """Whether a range holds any code that Windows and Linux compile or run differently."""
    return any(named or differs for named, _, differs in cfgs(code, kept, start, end)) or bool(PATHS.search(code, start, end))


@functools.lru_cache(maxsize=None)
def items(code, lo, hi):
    """The items between two offsets: (start, end, body) with the body's braces, or None without one."""
    found, start, depth, body = [], lo, 0, None
    for mark in re.compile(r"[()\[\]{};]").finditer(code, lo, hi):
        i, c = mark.start(), mark.group()
        if c in "([{":
            if c == "{" and depth == 0:
                opened = i
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth < 0:
                raise Unreadable("closing bracket too many")
            if c == "}" and depth == 0:
                body = (opened, i)
                rest = re.compile(r"\s*(?:([>,)\].?;=+*/&|-])|(else|as|for|where)\b)").match(code, i + 1, hi)
                if not rest and not VALUE.match(code[start:opened]):
                    found.append((start, i + 1, body))
                    start, body = i + 1, None
        elif c == ";" and depth == 0:
            found.append((start, i + 1, body))
            start, body = i + 1, None
    if depth:
        raise Unreadable("open bracket")
    if code[start:hi].strip():
        found.append((start, hi, body))
    return found


def around(code, kept, lo, hi, first, last):
    """Whether the changed offsets first..last touch Windows-only code between lo and hi."""
    for start, end, body in items(code, lo, hi):
        # From the item's first character: the space before it belongs to no item.
        start += len(code[start:end]) - len(code[start:end].lstrip())
        if end <= first or start > last:
            continue
        if body and CONTAINER.match(code[start:body[0]]) and first > body[0]:
            if attributes(code, kept, start, body[0]):
                return True
            if first < body[1] and around(code, kept, body[0] + 1, body[1], first, min(last, body[1] - 1)):
                return True
        elif anywhere(code, kept, start, end) and not absent(code, kept, start, end):
            return True
    return False


def in_text(text, lines):
    """The first changed line (from 1) that touches Windows-only code, or None. `lines` None: all of them."""
    rows = text.split("\n")
    changed = [n for n in (lines if lines is not None else range(1, len(rows) + 1))
               if n <= len(rows) and rows[n - 1].strip() and not rows[n - 1].lstrip().startswith("//")]
    if not changed:
        return None
    try:
        code, kept = blank(text)
        if not anywhere(code, kept, 0, len(code)):
            return None
        for m in re.finditer(r"#\s*!\s*\[", code):
            if attributes(code, kept, m.start(), code.find("]", m.end())):
                return changed[0]
        offsets = [0, *itertools.accumulate(len(r) + 1 for r in rows)]
        for n in changed:
            row = code[offsets[n - 1]:offsets[n] - 1]
            if not row.strip():  # inside a comment or a string: the line's place decides
                row = rows[n - 1]
            first = offsets[n - 1] + len(row) - len(row.lstrip())
            if around(code, kept, 0, len(code), first, offsets[n - 1] + len(row.rstrip()) - 1):
                return n
        return None
    except Unreadable:
        return changed[0] if re.search(r"windows|msvc|\bunix\b|linux|consts\s*::", text) else None


def windows_modules(sources):
    """Names of files and folders behind a Windows-only `mod name;`."""
    names = set()
    for text in sources:
        if not re.search(r"windows|msvc|\bunix\b|linux", text):
            continue
        for m in MOD_FILE.finditer(text):
            head = re.sub(r"//[^\n]*", "", m.group(1))
            code = re.sub(r'"[^"]*"', lambda s: " " * len(s.group()), head)
            if attributes(code, head, 0, len(head)):
                names.add(m.group(2))
                names.update(Path(p).stem for p in re.findall(r'path\s*=\s*"([^"]+)"', head))
    return names


def git(repo, *args):
    done = subprocess.run(["git", "-C", str(repo), "-c", "core.quotepath=off", *args], capture_output=True)
    if done.returncode:
        raise RuntimeError(done.stderr.decode("utf-8", "replace").strip() or "git failed")
    return done.stdout.decode("utf-8", "replace").replace("\r\n", "\n")


def changes(repo, base):
    """{path: (old lines, new lines)} of the changed Rust files; new lines None for an untracked file."""
    spec = ("--", "crates/*.rs", ":!crates/grid-probes")
    found, old = {}, None
    for line in git(repo, "diff", "--no-renames", "--no-ext-diff", "--no-color", "-U0", base, *spec).split("\n"):
        if line.startswith("diff --git "):
            old = None
        elif line.startswith("--- ") and old is None:
            old = line[4:].split("\t")[0]
        elif line.startswith("+++ ") and old is not None:
            new = line[4:].split("\t")[0]
            entry = found.setdefault((old if new == "/dev/null" else new)[2:], ([], []))
            old = ""
        elif m := re.match(r"@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@", line):
            for side, at, count in ((0, m[1], m[2]), (1, m[3], m[4])):
                entry[side].extend(range(int(at), int(at) + int(count if count is not None else 1)))
    for path in git(repo, "ls-files", "--others", "--exclude-standard", *spec).split("\n"):
        if path:
            found[path] = ([], None)
    return found


def reason(repo, base):
    found = changes(repo, base)
    modules = {}
    for path, (old, new) in sorted(found.items()):
        crate = "/".join(path.split("/")[:2])
        if crate not in modules:
            files = git(repo, "ls-files", "--cached", "--others", "--exclude-standard", "--", f"{crate}/*.rs").split("\n")
            texts = [(repo / f).read_text(encoding="utf-8", errors="replace") for f in files if f and (repo / f).is_file()]
            modules[crate] = windows_modules(texts)
        parts = [*path.split("/")[2:-1], Path(path).stem]
        if named := next((p for p in parts if p in modules[crate]), None):
            return f"{path} (its module {named} is Windows-only)"
        file = repo / path
        if (new is None or new) and file.is_file():
            if line := in_text(file.read_text(encoding="utf-8", errors="replace"), new):
                return f"{path}:{line} (Windows-only code in the changed function or around it)"
        if old and (line := in_text(git(repo, "show", f"{base}:{path}"), old)):
            return f"{path}:{line} before the change (Windows-only code in the changed function or around it)"
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--repo", type=Path, default=Path("."))
    parser.add_argument("--base", required=True, help="the commit the change starts from")
    args = parser.parse_args()
    try:
        print(json.dumps({"reason": reason(args.repo, args.base)}))
    except (RuntimeError, OSError) as error:
        print(json.dumps({"error": str(error)}))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
