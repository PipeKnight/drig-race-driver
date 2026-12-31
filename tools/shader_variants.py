"""Collect the shader variants of real pipelines for the shader compile test (docs/TOOLCHAIN.md "Shader checks").

Run the developer build with GRID_SHADER_VARIANTS=1, keep its output, then:

    py -I tools/shader_variants.py LOG [LOG ...]      add the logs' variants to the recorded ones
    py -I tools/shader_variants.py --fresh LOG ...    forget the recorded ones first
    py -I tools/shader_variants.py --self-test

Writes crates/grid-app/src/shader_errors/variants.tsv: library (day or night, by the change of Bevy's
lighting modules), shader, defines. Thousands of pipelines differ only in combinations of Bevy's
defines, so a shader keeps every combination of the defines that our code sets, and of Bevy's
defines just enough variants that each one is there once set and once not.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TABLE = ROOT / "crates/grid-app/src/shader_errors/variants.tsv"
HEADER = "# library\tshader\tdefines; written by tools/shader_variants.py from runs with GRID_SHADER_VARIANTS=1\n"
LINE = re.compile(r"shader_variant path=(\S+) defs=(.*)$")


def read_log(text):
    """(library, shader, defines) of each printed variant. One process can hold several scenes."""
    rows = []
    for scene in re.split(r"^prototype_build ", text, flags=re.M):
        library = "night" if "night_lights shader=patched" in scene else "day"
        for line in scene.splitlines():
            if m := LINE.search(line):
                rows.append((library, m[1].removeprefix("embedded://"), tuple(sorted(m[2].split()))))
    return rows


def our_words():
    """The defines that our Rust code sets and no Bevy shader asks for."""
    words, bevy = set(), set()
    for path in (ROOT / "crates/grid-app/src").rglob("*.rs"):
        words.update(re.findall(r'"([A-Z][A-Z0-9_]+)"\.into\(\)', path.read_text(encoding="utf-8")))
    for path in (ROOT / "third_party").glob("bevy_*/**/*.wgsl"):
        bevy.update(re.findall(r"^\s*#.*?\b([A-Z][A-Z0-9_]{2,})", path.read_text(encoding="utf-8"), re.M))
    return words - bevy


def ours(define, words):
    name = define.split("=")[0]
    return name.startswith(("GRID_", "DRIG_")) or name in words


def select(rows, words):
    """The rows to keep, in a fixed order; a row that is already first wins over later ones."""
    shaders = {}
    for library, shader, defines in dict.fromkeys(rows):
        shaders.setdefault((library, shader), []).append(defines)
    kept = []
    for key, variants in shaders.items():
        everything = {d for v in variants for d in v}
        seen, combinations = set(), set()
        # Large variants first: they need the fewest others beside them.
        for v in sorted(variants, key=lambda v: (-len(v), v)):
            own = frozenset(d for d in v if ours(d, words))
            facts = {(d, d in v) for d in everything}
            if own not in combinations or facts - seen:
                combinations.add(own)
                seen |= facts
                kept.append((*key, v))
    return sorted(kept)


def self_test():
    log = """prototype_build revision=x
shader_variant path=embedded://bevy_pbr/render/pbr.wgsl defs=B A
shader_variant path=grid_a.wgsl defs=
prototype_build revision=x
night_lights shader=patched
shader_variant path=grid_a.wgsl defs=GRID_X LIGHTS=2u
"""
    rows = read_log(log)
    assert rows == [("day", "bevy_pbr/render/pbr.wgsl", ("A", "B")), ("day", "grid_a.wgsl", ()), ("night", "grid_a.wgsl", ("GRID_X", "LIGHTS=2u"))], rows
    # Four combinations of two Bevy defines: two of them show each set and not set.
    many = [("day", "s", v) for v in [("A", "B"), ("A",), ("B",), ()]]
    assert len(select(many, set())) < 4
    # Every combination of our own stays.
    mine = [("day", "s", v) for v in [("GRID_A", "GRID_B"), ("GRID_A",), ("GRID_B",), ()]]
    assert len(select(mine, set())) == 4
    assert len(select([("day", "s", v) for v in [("A", "B"), ("A",), ("B",), ()]], {"A", "B"})) == 4
    print("shader_variants: self-test passed")


def main():
    arguments = sys.argv[1:]
    if arguments == ["--self-test"]:
        return self_test()
    fresh = "--fresh" in arguments
    logs = [a for a in arguments if a != "--fresh"]
    if not logs:
        sys.exit(__doc__)
    rows = []
    if TABLE.exists() and not fresh:
        for line in TABLE.read_text(encoding="utf-8").splitlines():
            if line and not line.startswith("#"):
                library, shader, defines = (line + "\t").split("\t")[:3]
                rows.append((library, shader, tuple(defines.split())))
    before = len(rows)
    for log in logs:
        found = read_log(Path(log).read_text(encoding="utf-8", errors="replace"))
        print(f"{log}: {len(found)} variants")
        rows += found
    kept = select(rows, our_words())
    TABLE.parent.mkdir(exist_ok=True)
    TABLE.write_text(HEADER + "".join(f"{a}\t{b}\t{' '.join(c)}".rstrip() + "\n" for a, b, c in kept), encoding="utf-8", newline="\n")
    print(f"{TABLE.relative_to(ROOT)}: {before} -> {len(kept)} variants of {len({r[1] for r in kept})} shaders ({len(set(rows))} seen)")


main()
