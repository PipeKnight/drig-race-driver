"""Refuse the platform's maths functions (sin, powf, atan2 ...) in the simulation's Rust files.

    py -I tools/check_sim_math.py              # the working tree; exit 1 and one line per call
    py -I tools/check_sim_math.py --self-test

Windows, Linux, macOS and Android round them differently, so one call makes the same race end
differently on each (docs/TOOLCHAIN.md "The same race on every system"). The simulation calls
grid_math::SimMath instead (`x.sim_sin()`). Every file under src/ of grid-world, grid-formats and
grid-tools is checked, unit tests included, unless PRESENTATION names it, so a new file is checked from the start.
tools/prepush.ps1 runs this in its sanity step. Python standard library only.
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CRATES = ("grid-math", "grid-world", "grid-formats", "grid-tools")
# Sound, smoke, flames, animation and pictures: nothing here goes back into a race.
PRESENTATION = {
    "crates/grid-formats/src/": "anim_packet bink/audio etc2 neanim track_lighting",
    "crates/grid-tools/src/": "ambience_audio audio_mix binaural collision_audio crowd_audio damage_audio "
    "engine_audio engine_audio_continuous engine_audio_control engine_audio_gain engine_audio_shift "
    "engine_audio_whine exhaust_flame extra_damage_audio garage_audio hud_audio mech_audio music replay_audio reverb "
    "speaker_pan speech tyre_audio tyre_smoke",
    # The wrapper itself: its test compares it with the platform's functions.
    "crates/grid-math/src/": "lib",
}
NAMES = (
    "sin cos tan asin acos atan atan2 sin_cos sinh cosh tanh asinh acosh atanh exp exp2 exp_m1 "
    "ln ln_1p log log2 log10 powf powi cbrt hypot gamma ln_gamma"
).split()
# x.sin(..), x.sin::<..>, f32::sin; `powi(2)` is one multiplication on every system.
CALL = re.compile(
    r"(?:\.\s*(?P<method>" + "|".join(NAMES) + r")\s*\((?P<rest>[^)]*\)?)"
    r"|\bf(?:32|64)\s*(?:>\s*)?::\s*(?P<path>" + "|".join(NAMES) + r")\b)"
)
# Comments and string literals, blanked so that line numbers stay.
SKIP = re.compile(r'//[^\n]*|/\*.*?\*/|r(#*)".*?"\1|"(?:\\.|[^"\\])*"' + r"|'(?:\\.|[^'\\\n])'", re.S)


def exempt():
    return {f"{folder}{name}.rs" for folder, names in PRESENTATION.items() for name in names.split()}


def calls(text):
    """(line, name) of every call of a platform function."""
    code = SKIP.sub(lambda m: re.sub(r"[^\n]", " ", m.group()), text)
    for m in CALL.finditer(code):
        name = m["method"] or m["path"]
        if name == "powi" and m["rest"] == "2)":
            continue
        yield code.count("\n", 0, m.start(m.lastgroup if m.lastgroup != "rest" else "method")) + 1, name


def check(root):
    skip = exempt()
    problems = [f"{p}: listed in PRESENTATION but missing" for p in sorted(skip) if not (root / p).is_file()]
    for crate in CRATES:
        for path in sorted((root / "crates" / crate / "src").rglob("*.rs")):
            name = path.relative_to(root).as_posix()
            if name in skip:
                continue
            for line, call in calls(path.read_text(encoding="utf-8")):
                problems.append(f"{name}:{line}: `{call}` differs between systems; use grid_math::SimMath")
    return problems


def self_test():
    bad = ["x.sin()", "x\n    .atan2(y)", "f32::sin(x)", "it.map(f64::exp)", "x.powi(3)", "x.powf(2.)", "<f32>::cos(x)", "a.log10()"]
    good = ["x.sim_sin()", "x.powi(2)", "x.sqrt()", "// x.sin()", '"x.sin()"', "/* a.cos(\n) */", "self.exp", "x.sinus()", "log(x)", "'\"'; y"]
    for text in bad:
        assert len(list(calls(text))) == 1, text
    for text in good:
        assert not list(calls(text)), text
    assert list(calls("a\n/* \n */ b\n  .hypot(c)")) == [(4, "hypot")]
    print("check_sim_math: self-test passed")


def main():
    if "--self-test" in sys.argv[1:]:
        return self_test()
    problems = check(ROOT)
    for line in problems:
        print(line)
    print(f"check_sim_math: {len(problems)} problem(s)")
    sys.exit(bool(problems))


if __name__ == "__main__":
    main()
