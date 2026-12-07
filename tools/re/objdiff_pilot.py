"""Delink original grid.exe functions into x86 COFF objects and run an objdiff report on them.

The machine-code matching track of docs/PROGRESS.md ("Measuring machine-code matches
separately"). A units file (JSON) lists the functions, the C++ source and symbol each one is
compared with and the names of the addresses they reference; the pilot's units file and
sources are docs/re/objdiff_pilot/. Subcommands:

  extract  write one relocatable COFF object per unit from the unpacked executable: the
           function bytes from the master function table, a DIR32 relocation for every
           `.reloc` HIGHLOW fixup inside them and a REL32 relocation for every call/jmp/jcc
           rel32 that leaves the function (capstone); relocated fields hold only the addend
  build    compile the candidate sources with one compiler of the units file into cand-NAME/
  project  write objdiff.json (target = reference object, base = that compiler's object)
  report   run objdiff-cli report generate and print the per-function summary
  run      all four, then the summary
  summary  summarise an existing report.json

A referenced address is named by the units file's `symbols` map; `@real4`/`@real8` name a
constant the way MSVC does (`__real@3f800000`). Unmapped addresses become `ref_XXXXXXXX`
(data) or `sub_XXXXXXXX` (code), which never match a candidate symbol, so a missing mapping
shows up as a relocation difference instead of a silent match. Sources are relative to the
units file. Every output (reference objects, cand-NAME/, objdiff.json, report-NAME.json) goes
to `--out` under ignored local/ (default local/objdiff-pilot, or the units file's folder when
that is already under local/).

The units file's `compilers` map names each compiler: `cl`, `flags`, and either `vcvars`
(+ `vcvars_arch`) or `path`/`include` lists for an extracted toolchain without vcvars;
`--compiler NAME` picks one (default: the first). Label any compiler that is not the
game's own (MSVC 8.0) as a stand-in in its `name`: only the real one gives exact results.
Machine-local paths are `%VAR%` references (`DRIG_VC8SP1`, `DRIG_VC14_VCVARSALL`,
`DRIG_OBJDIFF_CLI`), expanded from the environment; an unset one stops the run.

  py -I tools/re/objdiff_pilot.py run docs/re/objdiff_pilot/units.json
"""
from __future__ import annotations

import argparse
import json
import os
import re
import struct
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import re_common as rc  # noqa: E402

IMAGE_FILE_MACHINE_I386 = 0x14C
REL_I386_DIR32 = 0x0006
REL_I386_REL32 = 0x0014
TEXT_FLAGS = 0x60500020  # CODE | ALIGN_16BYTES | EXECUTE | READ


# ---- reference side ---------------------------------------------------------------------

def function_table() -> dict[int, int]:
    """Entry -> size, size = min(end + 1, next entry) - entry (docs/PROGRESS.md 3.1)."""
    rows = []
    for line in (rc.cache_dir() / "functions.tsv").read_text(encoding="utf-8").splitlines()[1:]:
        p = line.split("\t")
        rows.append((int(p[0], 16), int(p[1], 16)))
    rows.sort()
    sizes = {}
    for i, (a, e) in enumerate(rows):
        nxt = rows[i + 1][0] if i + 1 < len(rows) else e + 1
        sizes[a] = min(e + 1, nxt) - a
    return sizes


def base_relocations(pe: rc.PE) -> set[int]:
    """Absolute addresses of every IMAGE_REL_BASED_HIGHLOW fixup in the `.reloc` table."""
    e_lfanew = struct.unpack_from("<I", pe.data, 0x3C)[0]
    rva, size = struct.unpack_from("<II", pe.data, e_lfanew + 24 + 96 + 5 * 8)
    blob = pe.read(pe.base + rva, size)
    out, pos = set(), 0
    while pos + 8 <= len(blob):
        page, block = struct.unpack_from("<II", blob, pos)
        if block < 8:
            break
        for (entry,) in struct.iter_unpack("<H", blob[pos + 8: pos + block]):
            if entry >> 12 == 3:
                out.add(pe.base + page + (entry & 0xFFF))
        pos += block
    return out


class Namer:
    def __init__(self, pe: rc.PE, symbols: dict[str, str]):
        self.pe = pe
        self.map = {rc.parse_addr(k): v for k, v in symbols.items()}

    def name(self, addr: int, code: bool) -> str:
        v = self.map.get(addr)
        if v == "@real4":
            return f"__real@{struct.unpack('<I', self.pe.read(addr, 4))[0]:08x}"
        if v == "@real8":
            return f"__real@{struct.unpack('<Q', self.pe.read(addr, 8))[0]:016x}"
        if v:
            return v
        return f"{'sub' if code else 'ref'}_{addr:08X}"


def delink(pe: rc.PE, cs, fixups: set[int], namer: Namer, start: int, size: int):
    """Bytes of one function plus its relocations [(offset, type, target name)]."""
    code = bytearray(pe.read(start, size))
    relocs = []
    for off in range(size - 3):
        if start + off in fixups:
            value = struct.unpack_from("<I", code, off)[0]
            relocs.append((off, REL_I386_DIR32, namer.name(value, False)))
            struct.pack_into("<I", code, off, 0)  # MSVC objects carry a zero addend
    for ins in cs.disasm(bytes(pe.read(start, size)), start):
        if ins.size < 5 or not ins.operands or ins.operands[0].type != 2:  # imm operand
            continue
        if ins.mnemonic != "call" and not ins.mnemonic.startswith("j"):
            continue
        target = ins.operands[0].imm
        if start <= target < start + size:
            continue
        off = ins.address - start + ins.size - 4
        relocs.append((off, REL_I386_REL32, namer.name(target, True)))
        struct.pack_into("<I", code, off, 0)
    return bytes(code), sorted(relocs)


def write_coff(path: Path, functions: list[tuple[str, bytes, list]]) -> None:
    """A COFF object with one .text section per function and external symbols."""
    names: list[str] = []
    undefined: dict[str, int] = {}
    nsec = len(functions)
    # symbol table: per section [section symbol + 1 aux, function symbol], then undefineds
    sym_index = {}
    idx = 0
    for i, (fname, _, _) in enumerate(functions):
        idx += 2
        sym_index[fname] = idx
        idx += 1
    for _, _, relocs in functions:
        for _, _, target in relocs:
            if target not in sym_index and target not in undefined:
                undefined[target] = idx
                idx += 1
    nsyms = idx
    header_size = 20 + 40 * nsec
    body = bytearray()
    sections = []
    for fname, code, relocs in functions:
        raw_off = header_size + len(body)
        body += code
        rel_off = header_size + len(body)
        for off, typ, target in relocs:
            body += struct.pack("<IIH", off, sym_index.get(target, undefined.get(target)), typ)
        sections.append((len(code), raw_off, rel_off if relocs else 0, len(relocs)))
    symtab_off = header_size + len(body)
    strtab = bytearray(b"\0\0\0\0")

    def short(name: str) -> bytes:
        raw = name.encode("latin1")
        if len(raw) <= 8:
            return raw.ljust(8, b"\0")
        off = len(strtab)
        strtab.extend(raw + b"\0")
        return struct.pack("<II", 0, off)

    syms = bytearray()
    for i, (fname, code, relocs) in enumerate(functions):
        syms += struct.pack("<8sIhHBB", b".text\0\0\0", 0, i + 1, 0, 3, 1)  # static section
        syms += struct.pack("<IHHIHB3s", len(code), len(relocs), 0, 0, 0, 0, b"")
        syms += struct.pack("<8sIhHBB", short(fname), 0, i + 1, 0x20, 2, 0)
    for name in undefined:
        syms += struct.pack("<8sIhHBB", short(name), 0, 0, 0x20, 2, 0)
    struct.pack_into("<I", strtab, 0, len(strtab))
    out = bytearray(struct.pack("<HHIIIHH", IMAGE_FILE_MACHINE_I386, nsec, 0, symtab_off, nsyms, 0, 0))
    for i, (size, raw_off, rel_off, nrel) in enumerate(sections):
        out += struct.pack("<8sIIIIIIHHI", b".text\0\0\0", 0, 0, size, raw_off, rel_off, 0,
                           nrel, 0, TEXT_FLAGS)
    out += body + syms + strtab
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(bytes(out))


def cmd_extract(cfg: dict, root: Path, _comp: str | None = None) -> int:
    pe = rc.PE()
    cap = rc.import_capstone()
    cs = cap.Cs(cap.CS_ARCH_X86, cap.CS_MODE_32)
    cs.detail = True
    sizes = function_table()
    fixups = base_relocations(pe)
    namer = Namer(pe, cfg.get("symbols", {}))
    lines = []
    for unit in cfg["units"]:
        funcs = []
        for f in unit["functions"]:
            addr = rc.parse_addr(f["address"])
            if addr not in sizes:
                print(f"FAIL {unit['name']}: {rc.fmt(addr)} is not a function entry")
                return 1
            code, relocs = delink(pe, cs, fixups, namer, addr, sizes[addr])
            funcs.append((f["symbol"], code, relocs))
            unmapped = [t for _, _, t in relocs if t.startswith(("ref_", "sub_"))]
            lines.append(f"{unit['name']}\t{rc.fmt(addr)}\t{len(code)}\t{len(relocs)}\t{','.join(unmapped)}")
        write_coff(root / "ref" / f"{unit['name']}.obj", funcs)
    (root / "ref" / "extract.tsv").write_text("unit\taddress\tbytes\trelocs\tunmapped\n" + "\n".join(lines) + "\n")
    print(f"extract: {len(lines)} functions in {len(cfg['units'])} units -> {root / 'ref'}")
    return 0


# ---- candidate side, project and report --------------------------------------------------

def expand(value: str) -> str:
    """Expand %VAR% from the environment; an unset variable is an error, not a literal path."""
    def one(m: re.Match) -> str:
        if m.group(1) not in os.environ:
            raise SystemExit(f"set {m.group(1)} (machine-local path, docs/re/objdiff_pilot/README.md)")
        return os.environ[m.group(1)]
    return re.sub(r"%([A-Za-z_][A-Za-z0-9_]*)%", one, value)


def compiler(cfg: dict, name: str | None) -> tuple[str, dict]:
    comps = cfg.get("compilers") or {"default": cfg["compiler"]}
    key = name or next(iter(comps))
    if key not in comps:
        raise SystemExit(f"unknown compiler {key!r}; units file has {', '.join(comps)}")
    return key, comps[key]


def cmd_build(cfg: dict, root: Path, comp_name: str | None) -> int:
    key, comp = compiler(cfg, comp_name)
    out = root / f"cand-{key}"
    out.mkdir(exist_ok=True)
    sources = " ".join(f'"{cfg["_src"] / u["source"]}"' for u in cfg["units"])
    # /Fo"dir\\" (no colon): MSVC 8.0 does not accept the later /Fo: spelling.
    cl = f'{comp["cl"]} /nologo /c {" ".join(comp["flags"])} /Fo"{out}\\\\" {sources}'
    lines = ["@echo off"]
    if comp.get("vcvars"):
        lines.append(f'call "{expand(comp["vcvars"])}" {comp.get("vcvars_arch", "")} >nul || exit /b 1')
    if comp.get("path"):
        lines.append(f'set "PATH={";".join(map(expand, comp["path"]))};%PATH%"')
    if comp.get("include") is not None:
        lines.append(f'set "INCLUDE={";".join(map(expand, comp["include"]))}"')
    lines.append(cl)
    # A batch file keeps cmd's quoting intact (subprocess would escape the inner quotes).
    bat = out / "build.bat"
    bat.write_text("\r\n".join(lines) + "\r\n")
    res = subprocess.run(["cmd", "/c", str(bat)], capture_output=True, text=True, cwd=root)
    (out / "build.log").write_text(res.stdout + res.stderr)
    status = "pass" if res.returncode == 0 else "FAIL"
    print(f"build {status}: {comp['name']}; log {out / 'build.log'}")
    return res.returncode


def cmd_project(cfg: dict, root: Path, comp_name: str | None) -> int:
    key, _ = compiler(cfg, comp_name)
    units = [{"name": u["name"], "target_path": f"ref/{u['name']}.obj",
              "base_path": f"cand-{key}/{Path(u['source']).stem}.obj",
              "metadata": {"complete": False}} for u in cfg["units"]]
    proj = {"build_target": False, "build_base": False, "units": units}
    (root / "objdiff.json").write_text(json.dumps(proj, indent=2) + "\n")
    print(f"project: {len(units)} units ({key}) -> {root / 'objdiff.json'}")
    return 0


def cmd_report(cfg: dict, root: Path, comp_name: str | None) -> int:
    key, comp = compiler(cfg, comp_name)
    exe = expand(cfg.get("objdiff_cli", "objdiff-cli"))
    out = root / f"report-{key}.json"
    res = subprocess.run([exe, "report", "generate", "-p", str(root), "-o", str(out),
                          "-f", "json"], capture_output=True, text=True)
    (root / f"report-{key}.log").write_text(res.stdout + res.stderr)
    if res.returncode:
        print(f"report FAIL ({res.returncode}); log {root / f'report-{key}.log'}")
        return res.returncode
    print(f"compiler: {comp['name']}")
    return summary(out, cfg)


def summary(path: Path, cfg: dict | None = None) -> int:
    rep = json.loads(path.read_text())
    wanted = {f["symbol"] for u in (cfg or {}).get("units", []) for f in u["functions"]} or None
    rows = []
    for unit in rep.get("units", []):
        for fn in unit.get("functions", []):
            if wanted is not None and fn.get("name") not in wanted:
                continue
            pct = float(fn.get("fuzzy_match_percent", 0.0))
            rows.append((unit["name"], fn.get("name"), int(fn.get("size", 0)), pct))
    exact = sum(1 for r in rows if r[3] >= 100.0)
    for unit, name, size, pct in rows:
        print(f"  {unit:32s} {size:5d} B {pct:7.2f}%  {name}")
    mean = sum(r[3] for r in rows) / len(rows) if rows else 0.0
    print(f"summary: compared {len(rows)} functions, exact {exact}, mean fuzzy {mean:.2f}%; report {path}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("cmd", choices=["extract", "build", "project", "report", "run", "summary"])
    ap.add_argument("units", type=Path, help="units JSON, or report.json for summary")
    ap.add_argument("--out", type=Path, help="output folder under local/ (default: see above)")
    ap.add_argument("--compiler", help="key of the units file's compilers map (default: first)")
    a = ap.parse_args()
    if a.cmd == "summary":
        return summary(a.units)
    cfg = json.loads(a.units.read_text(encoding="utf-8"))
    cfg["_src"] = a.units.resolve().parent
    local = (Path(__file__).resolve().parents[2] / "local").resolve()
    root = (a.out or (cfg["_src"] if cfg["_src"].is_relative_to(local) else local / "objdiff-pilot")).resolve()
    if not root.is_relative_to(local):
        raise SystemExit(f"--out must be under {local} (outputs hold original bytes)")
    root.mkdir(parents=True, exist_ok=True)
    steps = {"extract": [cmd_extract], "build": [cmd_build], "project": [cmd_project],
             "report": [cmd_report], "run": [cmd_extract, cmd_build, cmd_project, cmd_report]}[a.cmd]
    for step in steps:
        rc_ = step(cfg, root, a.compiler)
        if rc_:
            return rc_
    return 0


if __name__ == "__main__":
    sys.exit(main())
