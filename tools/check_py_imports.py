"""Parse Python tool scripts and check that sibling imports work under `py -I`.

`py -I` (the project's rule for running tools) leaves the script's own folder
off sys.path, so `from survey_pssg_payloads import survey` in a tool fails with
ModuleNotFoundError unless the script first puts its folder on sys.path
(L01 of docs/LEFTOVER_AUDIT_2026-12-02.md; about 250 tools had this defect).

For each file: parse it; find imports of modules that exist next to it
(`name.py` or a package folder); require a `sys.path.insert(...)` or
`sys.path.append(...)` call on an earlier line. prepush runs it on the .py
files a change touches; `--all` checks every tools/ script.

    py -I tools/check_py_imports.py tools/a.py tools/re/b.py
    py -I tools/check_py_imports.py --all

Prints one line per problem and a verdict; exit 1 on any problem.
"""
import argparse
import ast
import sys
from pathlib import Path


def siblings(folder):
    names = {p.stem for p in folder.glob("*.py")}
    names |= {p.name for p in folder.iterdir() if (p / "__init__.py").is_file()}
    return names


def is_path_call(node):
    f = getattr(node, "func", None)
    return (
        isinstance(node, ast.Call)
        and isinstance(f, ast.Attribute)
        and f.attr in ("insert", "append")
        and isinstance(f.value, ast.Attribute)
        and f.value.attr == "path"
        and isinstance(f.value.value, ast.Name)
        and f.value.value.id == "sys"
    )


def check(path):
    try:
        tree = ast.parse(path.read_bytes(), str(path))
    except SyntaxError as e:
        return [f"{path}: {e.msg} (line {e.lineno})"]
    local = siblings(path.resolve().parent) - {path.stem}
    first = None
    path_line = None
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            mods = [a.name.split(".")[0] for a in node.names]
        elif isinstance(node, ast.ImportFrom) and node.level == 0 and node.module:
            mods = [node.module.split(".")[0]]
        else:
            if is_path_call(node) and (path_line is None or node.lineno < path_line):
                path_line = node.lineno
            continue
        hit = [m for m in mods if m in local]
        if hit and (first is None or node.lineno < first[0]):
            first = (node.lineno, hit[0])
    if first and (path_line is None or path_line > first[0]):
        return [f"{path}:{first[0]}: imports sibling '{first[1]}' without putting the script folder on sys.path first (fails under py -I)"]
    return []


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("files", nargs="*", type=Path)
    ap.add_argument("--all", action="store_true", help="check every .py under tools/")
    args = ap.parse_args()
    files = list(args.files)
    if args.all:
        files += sorted((Path(__file__).resolve().parent).rglob("*.py"))
    problems = [p for f in files for p in check(f)]
    for p in problems:
        print(p)
    print(f"check_py_imports: {'FAIL' if problems else 'pass'}, {len(files)} files, {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
