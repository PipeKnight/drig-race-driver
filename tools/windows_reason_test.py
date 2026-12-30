"""Self-test of tools/windows_reason.py: which changes of Rust code the push gate must check on Windows.

    py -I tools/windows_reason_test.py        # prints one PASS/FAIL line

Each case is a small Rust file with the changed lines marked by `//~`. PC cases must be found
(missing one would let unchecked Windows code reach main), HELPER cases must not. Then a throwaway
repository checks what only git shows: removed lines, new files, files of Windows-only modules, a
base that does not exist. Python standard library and git only; about two seconds.
"""

import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import windows_reason  # noqa: E402

TOOL = Path(__file__).resolve().with_name("windows_reason.py")

PC = {
    "attribute above": "#[cfg(windows)]\nfn a() {\n    one(); //~\n}\n",
    "doc comment between": "#[cfg(windows)]\n/// What it does.\n// More.\nfn a() {\n    one(); //~\n}\n",
    "blank line between": "#[cfg(windows)]\n\nfn a() {\n    one(); //~\n}\n",
    "block comment and attribute between": "#[cfg(windows)]\n/* { */\n#[inline]\n\npub(crate) unsafe fn a() {\n    one(); //~\n}\n",
    "attribute over lines": "#[cfg(all(\n    test,\n    windows,\n))]\nfn a() {\n    one(); //~\n}\n",
    "the attribute itself": "#[cfg(windows)] //~\nfn a() {}\n",
    "inside a function with a Windows block": "fn a() {\n    one(); //~\n    #[cfg(windows)]\n    two();\n}\n",
    "cfg! far below": "fn a() {\n    one(); //~\n" + "    x();\n" * 60 + "    if cfg!(windows) { two(); }\n}\n",
    "a path": "fn a() {\n    one(); //~\n    windows::Win32::beep();\n}\n",
    "a closure and a function inside": "fn a() {\n    fn b() { windows_sys::c(); }\n    let c = || {\n        one(); //~\n    };\n}\n",
    "the signature": "fn a(\n    x: u32, //~\n) {\n    if cfg!(windows) { two(); }\n}\n",
    "a method": "impl A {\n    fn a(&self) {}\n    #[cfg(windows)]\n    fn b(&self) {\n        one(); //~\n    }\n}\n",
    "the test itself": "mod tests {\n    #[cfg(windows)]\n    #[test]\n    fn a() {\n        one(); //~\n    }\n}\n",
    "the module around": "#[cfg(windows)]\n\nmod os {\n    fn a() {}\n    impl A {\n        fn b() {\n            one(); //~\n        }\n    }\n}\n",
    "the impl around": "#[cfg(target_os = \"windows\")]\nimpl A {\n    fn a() {\n        one(); //~\n    }\n}\n",
    "an impl with a const argument": "#[cfg(windows)]\nimpl A<{ N }> for B<{ M }> {\n    fn a() {\n        one(); //~\n    }\n}\n",
    "the file": "#![cfg(windows)]\nfn a() {\n    one(); //~\n}\n",
    "a field": "struct A {\n    #[cfg(windows)]\n    handle: u32,\n    size: u32, //~\n}\n",
    "a constant after braces": "#[cfg(windows)]\nconst A: [B; 2] = [B { x: 1 }, B { x: 2 }];\n#[cfg(windows)]\nstatic C: B = if D { B { x: 1 } } else {\n    B { x: 2 } //~\n};\n",
    "a macro": "macro_rules! a {\n    () => {\n        one() //~\n    };\n    (w) => { windows::b() };\n}\n",
    "not unix": "#[cfg(not(unix))]\nfn a() {\n    one(); //~\n}\n",
    "neither Linux nor Android": "#[cfg(not(any(target_os = \"linux\", target_os = \"android\")))]\nfn a() {\n    one(); //~\n}\n",
    "the other branch of a Linux check": "fn a() {\n    if cfg!(target_os = \"linux\") { one(); } else {\n        two(); //~\n    }\n}\n",
    "Unix by a feature": "#[cfg(any(unix, feature = \"x\"))]\nfn a() {\n    one(); //~\n}\n",
    "a feature with Windows": "#[cfg(any(feature = \"x\", target_env = \"msvc\"))]\nfn a() {\n    one(); //~\n}\n",
    "the system at run time": "fn a() {\n    one(); //~\n    if std::env::consts::OS == \"windows\" { two(); }\n}\n",
    "strings and characters with braces": "const A: &str = \"}}{\\\"\";\nconst B: char = '{';\nconst C: &str = r#\"}\"}\"#;\n#[cfg(windows)]\nfn a<'x>(b: &'x str) {\n    one('\\'', '}'); //~\n}\n",
    "no Rust after all": "#[cfg(windows)]\nfn a() {\n    one(); //~\n}}\n",
    "a use inside the function": "fn a() {\n    use std::fs; //~\n    if cfg!(windows) { two(); }\n}\n",
    "a Windows-only module line": "#[cfg(windows)]\nmod os; //~\n",
}
HELPER = {
    "a neighbour in the tests": "mod tests {\n    #[test]\n    fn a() {\n        one(); //~\n    }\n\n    #[cfg(windows)]\n    #[test]\n    fn b() {}\n}\n",
    "after the neighbour": "mod tests {\n    #[cfg(windows)]\n    #[test]\n    fn b() { two(); }\n\n    /// A.\n    #[test] //~\n    fn a() { //~\n        one(); //~\n    } //~\n}\n",
    "a neighbour in the impl": "impl A {\n    #[cfg(windows)]\n    fn b(&self) {}\n    fn a(&self) {\n        one(); //~\n    }\n}\n",
    "a neighbour module": "#[cfg(windows)]\nmod os {\n    fn b() {}\n}\nmod other {\n    fn a() {\n        one(); //~\n    }\n}\n",
    "a neighbour module line": "#[cfg(windows)]\nmod os;\nmod other; //~\nuse a::{b, c}; //~\n",
    "a comment in it": "#[cfg(windows)]\nfn a() {\n    // One. //~\n    one();\n}\n",
    "words in a comment or a string": "fn a() {\n    one(); //~\n    // cfg(windows)\n    say(\"cfg(windows) windows::x\");\n}\n",
    "slices": "fn a() {\n    one(b.windows(2)); //~\n}\n#[cfg(windows)]\nfn c() {}\n",
    "Android": "#[cfg(not(target_os = \"android\"))]\nfn a() {\n    one(); //~\n}\n#[cfg(windows)]\nfn b() {}\n",
    "Unix only": "#[cfg(unix)]\nfn a() {\n    one(); //~\n}\n#[cfg(windows)]\nfn b() {}\n",
    "a Unix-only test and a Windows branch": "#[cfg(unix)]\nfn a() {\n    if cfg!(windows) { two(); }\n    one(); //~\n}\n",
    "inside a string": "const A: &str = \"\n  x //~\n\";\n#[cfg(windows)]\nfn b() {}\n",
}


def texts(failures, done):
    for want, cases in ((True, PC), (False, HELPER)):
        for name, text in cases.items():
            rows = text.split("\n")
            lines = [n for n, row in enumerate(rows, 1) if row.endswith("//~")]
            got = windows_reason.in_text("\n".join(r.removesuffix("//~").rstrip() for r in rows), lines)
            (done if lines and bool(got) == want else failures).append(f"{name}: {'PC' if got else 'helper'}")


def repository(failures, done):
    app = "crates/app/src"
    base = {
        f"{app}/main.rs": "#[cfg(windows)]\nmod win32;\nmod plain;\n#[cfg(windows)]\n#[path = \"other/name.rs\"]\nmod odd;\nfn main() {}\n",
        f"{app}/win32.rs": "fn a() {}\n", f"{app}/win32/deep.rs": "fn a() {}\n", f"{app}/other/name.rs": "fn a() {}\n",
        f"{app}/plain.rs": "fn a() {\n    if cfg!(windows) { one(); }\n    two();\n}\n\nfn b() {}\n",
        "crates/grid-probes/src/lib.rs": "#[cfg(windows)]\nfn a() {}\n",
    }
    plain = base[f"{app}/plain.rs"]
    cases = [
        ("a removed line", {f"{app}/plain.rs": plain.replace("    if cfg!(windows) { one(); }\n", "")}, True),
        ("a removed file", {f"{app}/plain.rs": None}, True),
        ("another function", {f"{app}/plain.rs": plain.replace("fn b() {}", "fn b() { three(); }")}, False),
        ("a new file with Windows code", {f"{app}/new.rs": plain}, True),
        ("a new file without", {f"{app}/new.rs": "fn a() {}\n"}, False),
        ("the file of a Windows-only module", {f"{app}/win32.rs": "fn a() { one(); }\n"}, True),
        ("a file below it", {f"{app}/win32/deep.rs": "fn a() { one(); }\n"}, True),
        ("a file it names by path", {f"{app}/other/name.rs": "fn a() { one(); }\n"}, True),
        ("a probe", {"crates/grid-probes/src/lib.rs": "#[cfg(windows)]\nfn a() { one(); }\n"}, False),
        ("nothing", {}, False),
    ]
    with tempfile.TemporaryDirectory(prefix="windows-reason-") as folder:
        repo = Path(folder)

        def git(*args):
            subprocess.run(["git", "-C", folder, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "core.autocrlf=true", *args],
                           check=True, capture_output=True)

        def write(files):
            for path, text in files.items():
                file = repo / path
                file.parent.mkdir(parents=True, exist_ok=True)
                if text is None:
                    file.unlink()
                else:
                    file.write_text(text, encoding="utf-8", newline="\n")

        git("init", "-q")
        write(base)
        git("add", "-A")
        git("commit", "-q", "-m", "base", "--no-verify")
        for name, files, want in cases:
            write(files)
            run = subprocess.run([sys.executable, "-I", str(TOOL), "--repo", folder, "--base", "HEAD"], capture_output=True, text=True)
            got = json.loads(run.stdout)
            ok = run.returncode == 0 and bool(got["reason"]) == want
            (done if ok else failures).append(f"{name}: {got}")
            git("clean", "-fdq")
            git("checkout", "-q", "HEAD", "--", ".")
        run = subprocess.run([sys.executable, "-I", str(TOOL), "--repo", folder, "--base", "nothing"], capture_output=True, text=True)
        (done if run.returncode == 1 else failures).append("an unknown base ends with code 1")


def main():
    failures, done = [], []
    texts(failures, done)
    repository(failures, done)
    if failures:
        print(f"windows_reason_test: FAIL {len(failures)} of {len(failures) + len(done)}: " + " | ".join(failures))
        return 1
    print(f"windows_reason_test: PASS {len(done)} cases ({len(PC)} texts for the PC, {len(HELPER)} for the helper, a repository)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
