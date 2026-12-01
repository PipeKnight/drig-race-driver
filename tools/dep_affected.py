"""Workspace crates a dependency change can affect (F994 item 2), for tools/prepush.ps1.

Maps vendored crates under third_party/, Cargo.lock changes and member manifests to the
workspace members that depend on them, through the reverse dependency graph of Cargo.lock:

    py -I tools/dep_affected.py --base <merge-base> PATH...      # prints one JSON object
    py -I tools/dep_affected.py --self-test

PATH is a repository path that changed since --base:
  third_party/<dir>/...          the package named in third_party/<dir>/Cargo.toml
                                 (third_party/README.md is not a package: ignored)
  Cargo.lock                     every [[package]] block (name, version, source) that is new
                                 or whose checksum or dependency list differs from --base;
                                 a removed block needs no seed (its dependents' lists change)
  crates/<member>/Cargo.toml|build.rs   that member
Anything else is reported in "unmapped" and the caller treats the change as unknown.

The graph is Cargo.lock's, i.e. every platform and every optional dependency that the lock
lists: a superset of what any one build compiles, so the answer errs towards more crates.
`cargo metadata --offline` cannot resolve this workspace (platform-only crates such as cmake
are never downloaded), and the lock needs no cargo. Output:

    {"members": [...], "seeds": [...], "unmapped": [...], "reasons": {"<member>": "<path>"}}

members: workspace members (from the root Cargo.toml) reachable from a seed through reverse
dependencies, seeds included. Python standard library only (3.11+ for tomllib).
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile
import tomllib

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def load_toml(text):
    return tomllib.loads(text)


def git_show(repo, rev, path):
    r = subprocess.run(["git", "-C", repo, "show", f"{rev}:{path}"], capture_output=True)
    if r.returncode != 0:
        return None
    return r.stdout.decode("utf-8")


def read(repo, path):
    try:
        with open(os.path.join(repo, path), encoding="utf-8") as f:
            return f.read()
    except OSError:
        return None


def lock_packages(text):
    """{(name, version, source): package dict} of a Cargo.lock text."""
    if not text:
        return {}
    out = {}
    for p in load_toml(text).get("package", []):
        out[(p["name"], p["version"], p.get("source", ""))] = p
    return out


def resolve_dep(spec, by_name):
    """A lock dependency entry ("name", "name version" or "name version (source)") -> keys."""
    parts = spec.split(" ", 2)
    cands = by_name.get(parts[0], [])
    if len(parts) >= 2:
        cands = [k for k in cands if k[1] == parts[1]]
    if len(parts) == 3:
        src = parts[2].strip("()")
        cands = [k for k in cands if k[2] == src] or cands
    return cands


def workspace_members(repo):
    """{package name: member directory} from the root manifest's [workspace] members."""
    root = load_toml(read(repo, "Cargo.toml") or "")
    out = {}
    for m in root.get("workspace", {}).get("members", []):
        text = read(repo, f"{m}/Cargo.toml")
        if text:
            out[load_toml(text)["package"]["name"]] = m.replace("\\", "/")
    return out


def affected(repo, base, paths, base_lock_text=None):
    members = workspace_members(repo)
    member_by_dir = {d: n for n, d in members.items()}
    new_text = read(repo, "Cargo.lock")
    new = lock_packages(new_text)
    by_name = {}
    for k in new:
        by_name.setdefault(k[0], []).append(k)
    seeds, unmapped, why = set(), [], {}

    def seed(key, path):
        seeds.add(key)
        why.setdefault(key, path)

    for p in paths:
        p = p.replace("\\", "/")
        if p == "third_party/README.md":
            continue
        if p.startswith("third_party/"):
            d = p.split("/")[1]
            text = read(repo, f"third_party/{d}/Cargo.toml")
            name = load_toml(text)["package"]["name"] if text else d
            keys = [k for k in by_name.get(name, []) if k[2] == ""]
            if not keys:
                unmapped.append(p)
            for k in keys:
                seed(k, p)
        elif p == "Cargo.lock":
            old_text = base_lock_text if base_lock_text is not None else git_show(repo, base, "Cargo.lock")
            if old_text is None:
                unmapped.append(p)
                continue
            old = lock_packages(old_text)
            changed = [k for k, v in new.items()
                       if k not in old or old[k].get("checksum") != v.get("checksum")
                       or sorted(old[k].get("dependencies", [])) != sorted(v.get("dependencies", []))]
            if not changed and old.keys() == new.keys():
                unmapped.append(p)  # header or format change only: no package to name
            for k in changed:
                seed(k, p)
        else:
            parts = p.split("/")
            d = "/".join(parts[:2])
            if len(parts) == 3 and parts[0] == "crates" and parts[2] in ("Cargo.toml", "build.rs") and d in member_by_dir:
                for k in by_name.get(member_by_dir[d], []):
                    if k[2] == "":
                        seed(k, p)
            else:
                unmapped.append(p)

    # Reverse closure over the lock graph.
    rdeps = {}
    for k, v in new.items():
        for spec in v.get("dependencies", []):
            for dk in resolve_dep(spec, by_name):
                rdeps.setdefault(dk, set()).add(k)
    reached, stack, origin = set(seeds), list(seeds), {k: why[k] for k in seeds}
    while stack:
        k = stack.pop()
        for r in rdeps.get(k, ()):
            if r not in reached:
                reached.add(r)
                origin[r] = origin[k]
                stack.append(r)
    hit = sorted({k[0] for k in reached if k[2] == "" and k[0] in members})
    return {
        "members": hit,
        "seeds": sorted(f"{k[0]}@{k[1]}" for k in seeds),
        "unmapped": unmapped,
        "reasons": {k[0]: origin[k] for k in reached if k[2] == "" and k[0] in members},
    }


def self_test():
    """Synthetic workspace: app -> tools -> formats, app -> render (vendored) -> gpu (registry)."""
    lock_old = """version = 4
[[package]]
name = "formats"
version = "0.1.0"
[[package]]
name = "tools"
version = "0.1.0"
dependencies = ["formats", "serde"]
[[package]]
name = "app"
version = "0.1.0"
dependencies = ["tools", "render"]
[[package]]
name = "probes"
version = "0.1.0"
dependencies = ["tools"]
[[package]]
name = "render"
version = "0.19.1"
dependencies = ["gpu 1.0.0"]
[[package]]
name = "gpu"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "aa"
[[package]]
name = "serde"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "bb"
"""
    failures = []
    with tempfile.TemporaryDirectory() as root:
        def write(path, text):
            full = os.path.join(root, path)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            with open(full, "w", encoding="utf-8") as f:
                f.write(text)
        write("Cargo.toml", '[workspace]\nmembers = ["crates/formats", "crates/tools", "crates/app", "crates/probes"]\n')
        for m in ("formats", "tools", "app", "probes"):
            write(f"crates/{m}/Cargo.toml", f'[package]\nname = "{m}"\nversion = "0.1.0"\n')
        write("third_party/render_dir/Cargo.toml", '[package]\nname = "render"\nversion = "0.19.1"\n')

        def case(name, paths, lock_new, want_members, want_unmapped=()):
            write("Cargo.lock", lock_new)
            r = affected(root, "unused", paths, base_lock_text=lock_old)
            if r["members"] != sorted(want_members) or sorted(r["unmapped"]) != sorted(want_unmapped):
                failures.append(f"{name}: got {r['members']} unmapped {r['unmapped']}, want {sorted(want_members)} unmapped {sorted(want_unmapped)}")

        case("vendored render patch", ["third_party/render_dir/src/lib.rs"], lock_old, ["app"])
        case("third_party README", ["third_party/README.md"], lock_old, [])
        case("registry bump under render", ["Cargo.lock"], lock_old.replace('checksum = "aa"', 'checksum = "cc"'), ["app"])
        case("serde bump reaches the simulation", ["Cargo.lock"], lock_old.replace('checksum = "bb"', 'checksum = "dd"'), ["app", "probes", "tools"])
        added = lock_old.replace('dependencies = ["tools"]', 'dependencies = ["tools", "log"]') + '[[package]]\nname = "log"\nversion = "0.4.0"\nsource = "registry+x"\nchecksum = "ee"\n'
        case("new dependency of probes", ["Cargo.lock"], added, ["probes"])
        case("lock header only", ["Cargo.lock"], lock_old.replace("version = 4", "version = 3"), [], ["Cargo.lock"])
        case("member manifest", ["crates/app/Cargo.toml"], lock_old, ["app"])
        case("formats manifest", ["crates/formats/build.rs"], lock_old, ["app", "formats", "probes", "tools"])
        case("unknown path", ["rust-toolchain.toml"], lock_old, [], ["rust-toolchain.toml"])
        two = lock_old + '[[package]]\nname = "gpu"\nversion = "2.0.0"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\nchecksum = "ff"\n'
        two = two.replace('dependencies = ["formats", "serde"]', 'dependencies = ["formats", "serde", "gpu 2.0.0"]')
        case("two versions: only the dependents of the changed one", ["Cargo.lock"], two, ["app", "probes", "tools"])
    if failures:
        print("dep_affected self-test: FAIL " + "; ".join(failures))
        return 1
    print("dep_affected self-test: PASS 10/10")
    return 0


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--base", help="merge base revision (for Cargo.lock)")
    ap.add_argument("--repo", default=REPO)
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("paths", nargs="*")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    if not a.base:
        ap.error("--base is required")
    try:
        r = affected(a.repo, a.base, a.paths)
    except Exception as e:  # the caller falls back to the full tier
        print(json.dumps({"error": f"{type(e).__name__}: {e}"}))
        return 2
    print(json.dumps(r, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
