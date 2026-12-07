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
  project  write objdiff.json (target = reference object, base = that compiler's object);
           for the main (first) compiler of a units file outside local/ it goes next to
           the units file as the published project config, with paths into the output folder
  report   run objdiff-cli report generate on the scoped project and on the whole pilot,
           and print the per-function summary
  run      all four, then the summary
  publish  check the main compiler's scoped report (only names, sizes and match figures,
           no bytes) and write it as report.json next to the units file

The units file's `scope` names the address ranges the published report measures (for the
pilot: the Neon engine library, docs/re/OBJDIFF_PILOT.md "Scope"). Its total is every function
of the master function table inside them: the pilot units inside the scope, and the rest as
zero-filled `unmatched/GROUP` objects (one per code_regions.tsv group) that count as unmatched
code without copying an original byte. Pilot units outside the scope stay in the local pilot
project only, so they add nothing to the published figures.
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
`--compiler NAME` picks one (default: the first). A unit may carry `flags_remove` and
`flags_add` lists for a translation unit that the original built with other options (the /GS
units, docs/re/OBJDIFF_PILOT.md); units with the same resulting flags compile in one cl call. Label any compiler that is not the
game's own (MSVC 8.0) as a stand-in in its `name`: only the real one gives exact results.
Machine-local paths are `%VAR%` references (`DRIG_VC8SP1`, `DRIG_VC14_VCVARSALL`,
`DRIG_OBJDIFF_CLI`), expanded from the environment; an unset one stops the run.

  py -I tools/re/objdiff_pilot.py run docs/re/objdiff_pilot/units.json
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import struct
import subprocess
import sys
import zlib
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


def ref_size(sizes: dict[int, int], f: dict) -> int:
    """Bytes of a pilot function's reference. The function table ends a function at its last
    instruction in Ghidra's body, which leaves out what MSVC emits after it in the same COMDAT:
    a catch funclet (_Buynode) or a switch's jump table. A unit function names that end with
    "extent" (exclusive); it may not reach the next table entry."""
    addr = rc.parse_addr(f["address"])
    if "extent" not in f:
        return sizes[addr]
    end = rc.parse_addr(f["extent"])
    nxt = min((a for a in sizes if a > addr), default=end)
    if not addr + sizes[addr] < end <= nxt:
        raise SystemExit(f"{f['address']}: extent {f['extent']} must lie after the table end "
                         f"{rc.fmt(addr + sizes[addr])} and not past the next entry {rc.fmt(nxt)}")
    return end - addr


REGIONS = Path(__file__).resolve().parents[2] / "docs" / "re" / "code_regions.tsv"


def load_regions() -> list[tuple[int, int, str]]:
    """(start, end, group) of docs/re/code_regions.tsv (docs/PROGRESS.md 3.2)."""
    rows = [line.split("\t") for line in REGIONS.read_text(encoding="utf-8").splitlines()[1:]]
    return [(int(r[0], 16), int(r[1], 16), r[3]) for r in rows]


def region_group(regions: list[tuple[int, int, str]], addr: int) -> str:
    for start, end, group in regions:
        if start <= addr <= end:
            return group
    raise SystemExit(f"{rc.fmt(addr)} is in no code region of {REGIONS.name}")


def scope_ranges(cfg: dict) -> list[tuple[int, int]]:
    return [(rc.parse_addr(a), rc.parse_addr(b)) for a, b in cfg["scope"]["ranges"]]


def in_scope(cfg: dict, addr: int) -> bool:
    return any(a <= addr <= b for a, b in scope_ranges(cfg))


def categories(cfg: dict) -> dict[str, str]:
    """Report category id -> name; the scope's `categories` map code_regions groups to ids."""
    return {c["id"]: c["name"] for c in cfg["scope"]["categories"]}


def category_of(cfg: dict, regions: list, addr: int) -> str:
    group = region_group(regions, addr)
    for c in cfg["scope"]["categories"]:
        if group in c["groups"]:
            return c["id"]
    raise SystemExit(f"{rc.fmt(addr)}: code_regions group {group} has no category in the scope")


def scoped_units(cfg: dict) -> list[dict]:
    return [u for u in cfg["units"] if in_scope(cfg, rc.parse_addr(u["functions"][0]["address"]))]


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
        if v == "@string":
            return msvc_string_name(self.pe.read(addr, 4096).split(b"\0", 1)[0] + b"\0")
        if v:
            return v
        return f"{'sub' if code else 'ref'}_{addr:08X}"


def msvc_number(n: int) -> str:
    """MSVC's mangled unsigned number: 1-10 as one digit, else hex in A-P ended by @."""
    if 1 <= n <= 10:
        return str(n - 1)
    out = ""
    while n:
        out = "ABCDEFGHIJKLMNOP"[n & 15] + out
        n >>= 4
    return (out or "A") + "@"


def msvc_string_name(data: bytes) -> str:
    """MSVC 8.0's symbol for a narrow string literal (data with its terminating NUL): length,
    CRC-32 without the final inversion, and the first 32 bytes, so a candidate's literal pairs
    with the original's (`@string` in a units file's symbols)."""
    special = {ord(c): f"?{i}" for i, c in enumerate(",/\\:. \n\t'-")}
    chars = ""
    for b in data[:32]:
        ch = chr(b)
        if ch.isascii() and (ch.isalnum() or ch in "_$"):
            chars += ch
        elif b in special:
            chars += special[b]
        elif 0xE1 <= b <= 0xFA or 0xC1 <= b <= 0xDA:
            chars += "?" + chr(b - 0x80)
        else:
            chars += "?$" + "ABCDEFGHIJKLMNOP"[b >> 4] + "ABCDEFGHIJKLMNOP"[b & 15]
    crc = zlib.crc32(data) ^ 0xFFFFFFFF
    return f"??_C@_0{msvc_number(len(data))}{msvc_number(crc)}{chars}@"


SELF = "$self"  # relocation target: the function's own section, the offset kept as the addend


def delink(pe: rc.PE, cs, fixups: set[int], namer: Namer, start: int, size: int):
    """Bytes of one function plus its relocations [(offset, type, target name)]."""
    code = bytearray(pe.read(start, size))
    relocs = []
    for off in range(size - 3):
        if start + off in fixups:
            value = struct.unpack_from("<I", code, off)[0]
            if start <= value < start + size:  # jump table entry or table address: own section
                relocs.append((off, REL_I386_DIR32, SELF))
                struct.pack_into("<I", code, off, value - start)
                continue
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
            if target != SELF and target not in sym_index and target not in undefined:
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
            sym = sym_index[fname] - 2 if target == SELF else sym_index.get(target, undefined.get(target))
            body += struct.pack("<IIH", off, sym, typ)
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
            code, relocs = delink(pe, cs, fixups, namer, addr, ref_size(sizes, f))
            funcs.append((f["symbol"], code, relocs))
            unmapped = [t for _, _, t in relocs if t.startswith(("ref_", "sub_"))]
            lines.append(f"{unit['name']}\t{rc.fmt(addr)}\t{len(code)}\t{len(relocs)}\t{','.join(unmapped)}")
        write_coff(root / "ref" / f"{unit['name']}.obj", funcs)
    (root / "ref" / "extract.tsv").write_text("unit\taddress\tbytes\trelocs\tunmapped\n" + "\n".join(lines) + "\n")
    ext = [ref_size(sizes, f) - sizes[rc.parse_addr(f["address"])] for u in cfg["units"]
           for f in u["functions"] if "extent" in f]
    print(f"extract: {len(lines)} functions in {len(cfg['units'])} units -> {root / 'ref'}; "
          f"{len(ext)} extended past the table end (extent) by {sum(ext)} B")
    return write_unmatched(cfg, root, sizes)


def write_unmatched(cfg: dict, root: Path, sizes: dict[int, int]) -> int:
    """The scope's functions outside the pilot as one target object per report category, so the
    report's totals cover the whole scope. The sections are zero-filled: only their sizes and the
    symbols count, and no original byte is copied."""
    regions = load_regions()
    pilot = {rc.parse_addr(f["address"]) for u in scoped_units(cfg) for f in u["functions"]}
    by_cat: dict[str, list] = {c: [] for c in categories(cfg)}
    for addr in sorted(sizes):
        if in_scope(cfg, addr) and addr not in pilot:
            by_cat[category_of(cfg, regions, addr)].append((f"sub_{addr:08X}", bytes(sizes[addr]), []))
    for cat, funcs in by_cat.items():
        write_coff(root / "ref" / f"unmatched-{cat}.obj", funcs)
    n = sum(1 for a in sizes if in_scope(cfg, a))
    b = sum(v for a, v in sizes.items() if in_scope(cfg, a))
    print(f"extract: scope {cfg['scope']['name']}: {n} functions, {b} bytes, {len(pilot)} of them in "
          f"pilot units; unmatched objects " + ", ".join(f"{c} {len(f)}" for c, f in by_cat.items()))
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


def unit_flags(comp: dict, unit: dict) -> list[str]:
    """The compiler's flags without the unit's `flags_remove`, plus its `flags_add`."""
    drop = set(unit.get("flags_remove", []))
    return [f for f in comp["flags"] if f not in drop] + list(unit.get("flags_add", []))


def cmd_build(cfg: dict, root: Path, comp_name: str | None) -> int:
    key, comp = compiler(cfg, comp_name)
    out = root / f"cand-{key}"
    out.mkdir(exist_ok=True)
    groups: dict[tuple[str, ...], list[str]] = {}
    for u in cfg["units"]:
        groups.setdefault(tuple(unit_flags(comp, u)), []).append(f'"{cfg["_src"] / u["source"]}"')
    # /Fo"dir\\" (no colon): MSVC 8.0 does not accept the later /Fo: spelling.
    # At most 40 sources per cl call: cmd refuses a line over 8,191 characters with "cannot
    # execute the specified program" and an exit code of 0.
    cls = [f'{comp["cl"]} /nologo /c {" ".join(flags)} /Fo"{out}\\\\" {" ".join(srcs[i:i + 40])} || set FAIL=1'
           for flags, srcs in groups.items() for i in range(0, len(srcs), 40)]
    # A failing source must not skip the other batches: every batch runs, the exit code says one failed.
    cls = ["set FAIL=0"] + cls + ["exit /b %FAIL%"]
    lines = ["@echo off"]
    if comp.get("vcvars"):
        lines.append(f'call "{expand(comp["vcvars"])}" {comp.get("vcvars_arch", "")} >nul || exit /b 1')
    if comp.get("path"):
        lines.append(f'set "PATH={";".join(map(expand, comp["path"]))};%PATH%"')
    if comp.get("include") is not None:
        lines.append(f'set "INCLUDE={";".join(map(expand, comp["include"]))}"')
    lines += cls
    # A batch file keeps cmd's quoting intact (subprocess would escape the inner quotes).
    bat = out / "build.bat"
    bat.write_text("\r\n".join(lines) + "\r\n")
    for old in out.glob("*.obj"):  # a stale object would hide a unit the build skipped
        old.unlink()
    res = subprocess.run(["cmd", "/c", str(bat)], capture_output=True, text=True, cwd=root)
    (out / "build.log").write_text(res.stdout + res.stderr)
    missing = [u["name"] for u in cfg["units"] if not (out / f'{Path(u["source"]).stem}.obj').exists()]
    rc = res.returncode or (1 if missing else 0)
    if missing:
        with open(out / "build.log", "a") as log:
            log.write(f"missing objects: {missing}\n")
    status = "pass" if rc == 0 else f"FAIL ({len(missing)} objects missing)" if missing else "FAIL"
    print(f"build {status}: {comp['name']}; log {out / 'build.log'}")
    return rc


def project_dir(cfg: dict, root: Path, key: str) -> Path:
    """The published project sits next to a units file outside local/, for the main compiler."""
    main_key = next(iter(cfg.get("compilers") or {"default": 0}))
    return cfg["_src"] if key == main_key and not cfg["_src"].is_relative_to(cfg["_local"]) else root


def write_project(pdir: Path, root: Path, key: str, cfg: dict, units: list[dict], cats: dict) -> int:
    def rel(path: Path) -> str:
        return Path(os.path.relpath(path, pdir)).as_posix()

    regions = load_regions()
    out = []
    for u in units:
        meta = {"complete": False, "source_path": rel(cfg["_src"] / u["source"])}
        if cats:
            meta["progress_categories"] = [category_of(cfg, regions, rc.parse_addr(u["functions"][0]["address"]))]
        out.append({"name": u["name"], "target_path": rel(root / "ref" / f"{u['name']}.obj"),
                    "base_path": rel(root / f"cand-{key}" / f"{Path(u['source']).stem}.obj"), "metadata": meta})
    out += [{"name": f"unmatched/{c}", "target_path": rel(root / "ref" / f"unmatched-{c}.obj"),
             "metadata": {"complete": False, "auto_generated": True, "progress_categories": [c]}}
            for c in cats]
    proj = {"$schema": "https://raw.githubusercontent.com/encounter/objdiff/main/config.schema.json",
            "build_target": False, "build_base": False}
    if cats:
        proj["progress_categories"] = [{"id": c, "name": n} for c, n in cats.items()]
    proj["units"] = out
    pdir.mkdir(parents=True, exist_ok=True)
    (pdir / "objdiff.json").write_text(json.dumps(proj, indent=2) + "\n", newline="\n")
    return len(out)


def cmd_project(cfg: dict, root: Path, comp_name: str | None) -> int:
    """The scoped project (published for the main compiler) and the whole pilot (local only)."""
    key, _ = compiler(cfg, comp_name)
    pdir = project_dir(cfg, root, key)
    n = write_project(pdir, root, key, cfg, scoped_units(cfg), categories(cfg))
    m = write_project(root / f"pilot-{key}", root, key, cfg, cfg["units"], {})
    print(f"project: scope {n} units -> {pdir / 'objdiff.json'}; whole pilot {m} units -> "
          f"{root / f'pilot-{key}' / 'objdiff.json'}")
    return 0


def cmd_report(cfg: dict, root: Path, comp_name: str | None) -> int:
    key, comp = compiler(cfg, comp_name)
    exe = expand(cfg.get("objdiff_cli", "objdiff-cli"))
    for pdir, out in ((project_dir(cfg, root, key), root / f"report-{key}.json"),
                      (root / f"pilot-{key}", root / f"pilot-report-{key}.json")):
        res = subprocess.run([exe, "report", "generate", "-p", str(pdir), "-o", str(out), "-f", "json"],
                             capture_output=True, text=True)
        log = out.with_suffix(".log")
        log.write_text(res.stdout + res.stderr)
        if res.returncode:
            print(f"report FAIL ({res.returncode}); log {log}")
            return res.returncode
    print(f"compiler: {comp['name']}")
    return summary(root / f"pilot-report-{key}.json", cfg, root / f"report-{key}.json")


REPORT_KEYS = {  # every field objdiff-cli 3.8.3 writes for these units; none holds code or data bytes
    "version", "units.name", "units.metadata.complete", "units.metadata.source_path",
    "units.sections.name", "units.sections.size", "units.sections.fuzzy_match_percent",
    "units.functions.name", "units.functions.size", "units.functions.fuzzy_match_percent",
    "units.functions.metadata.demangled_name", "units.functions.address",
    "units.metadata.progress_categories", "units.metadata.auto_generated",
    "categories.id", "categories.name",
} | {f"{s}measures.{m}" for s in ("", "units.", "categories.") for m in (
    "fuzzy_match_percent", "total_code", "matched_code", "matched_code_percent", "total_data",
    "matched_data", "matched_data_percent", "total_functions", "matched_functions",
    "matched_functions_percent", "complete_code", "complete_code_percent", "complete_data",
    "complete_data_percent", "total_units", "complete_units")}


def check_report(rep: dict, cfg: dict) -> list[str]:
    """Problems that keep a report from publication: a field outside REPORT_KEYS, or a string
    that is not a known unit, symbol or section name, a demangled name, a source path or a number."""
    cats = categories(cfg)
    units = {u["name"] for u in scoped_units(cfg)} | {f"unmatched/{c}" for c in cats}
    symbols = {f["symbol"] for u in scoped_units(cfg) for f in u["functions"]}
    sources = {Path(u["source"]).name for u in scoped_units(cfg)}
    bad: list[str] = []

    def walk(o, path: str) -> None:
        if isinstance(o, dict):
            for k, v in o.items():
                walk(v, f"{path}.{k}" if path else k)
        elif isinstance(o, list):
            for v in o:
                walk(v, path)
        elif path not in REPORT_KEYS:
            bad.append(f"unknown field {path}")
        elif isinstance(o, str):
            ok = {"units.name": o in units, "units.functions.name": o in symbols,
                  "units.sections.name": o == ".text",
                  "units.metadata.progress_categories": o in cats,
                  "categories.id": o in cats, "categories.name": o in cats.values(),
                  "units.metadata.source_path": Path(o).name in sources,
                  "units.functions.metadata.demangled_name": len(o) < 4096 and "(" in o and o.isprintable() and o.isascii(),  # STL map names pass 1,100
                  }.get(path, o.replace(".", "", 1).isdigit())
            if not ok:
                bad.append(f"unexpected string in {path}: {o[:40]!r}")
    walk(rep, "")
    return bad


def cmd_publish(cfg: dict, root: Path, comp_name: str | None) -> int:
    key, comp = compiler(cfg, comp_name)
    if project_dir(cfg, root, key) == root:
        raise SystemExit("publish: only for the main compiler of a units file outside local/")
    rep = json.loads((root / f"report-{key}.json").read_text())
    for unit in rep["units"]:  # thousands of zero-filled sub_ entries: the unit measures keep them
        if unit["name"].startswith("unmatched/"):
            unit.pop("functions", None)
            unit.pop("sections", None)
    bad = check_report(rep, cfg)
    if bad:
        print("publish FAIL: " + "; ".join(bad[:5]))
        return 1
    out = cfg["_src"] / "report.json"
    out.write_text(json.dumps(rep, indent=2) + "\n", newline="\n")
    write_info(cfg, comp, rep)
    m = rep["measures"]
    print(f"publish pass: {m['total_functions']} functions, {m['matched_functions']} exact, "
          f"{m['matched_code']}/{m['total_code']} code bytes matched "
          f"({m.get('matched_code_percent', 0):.4f}%), fuzzy {m.get('fuzzy_match_percent', 0):.4f}% "
          f"(size-weighted, scope {cfg['scope']['name']}); {comp['name']}; only names, sizes and match "
          f"figures -> {out}")
    for c in rep.get("categories", []):
        cm = c["measures"]
        print(f"  category {c['id']:9s} {cm.get('matched_code', 0):>6}/{cm['total_code']:>8} code bytes "
              f"({cm.get('matched_code_percent', 0):.4f}%), fuzzy {cm.get('fuzzy_match_percent', 0):.4f}%, "
              f"{cm.get('matched_functions', 0)}/{cm['total_functions']} functions")
    return 0


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write_info(cfg: dict, comp: dict, rep: dict) -> None:
    """report-info.json: what the published report was generated from, so it can be reproduced
    against the same original (the unpacked executable's hash is checked, not just copied)."""
    orig = cfg["original"]
    if sha256(rc.exe_path()) != orig["unpacked_exe_sha256"]:
        raise SystemExit(f"publish: {rc.exe_path()} is not the executable named in units.json")
    cli = expand(cfg.get("objdiff_cli", "objdiff-cli"))
    ver = subprocess.run([cli, "--version"], capture_output=True, text=True).stdout.split()[-1]
    src = cfg["_src"]
    sources = sorted({u["source"] for u in cfg["units"]} | {"pilot.h", "units.json"})
    info = {"original": orig,
            "function_table_sha256": sha256(rc.cache_dir() / "functions.tsv"),
            "scope": {"name": cfg["scope"]["name"], "ranges": cfg["scope"]["ranges"],
                      "functions": rep["measures"]["total_functions"],
                      "code_bytes": int(rep["measures"]["total_code"]),
                      "pilot_units_in_scope": len(scoped_units(cfg)), "pilot_units": len(cfg["units"])},
            "code_regions_sha256": sha256(REGIONS),
            "compiler": comp["name"], "flags": comp.get("flags", []),
            "unit_flags": {u["name"]: {k: u[k] for k in ("flags_remove", "flags_add") if k in u}
                           for u in cfg["units"] if "flags_remove" in u or "flags_add" in u},
            "objdiff_cli": ver, "report_version": rep.get("version"),
            "sources_sha256": {s: sha256(src / s) for s in sources},
            "regenerate": "py -I tools/re/objdiff_pilot.py run docs/re/objdiff_pilot/units.json, "
                          "then publish (docs/re/OBJDIFF_PILOT.md, Reproduce)"}
    (src / "report-info.json").write_text(json.dumps(info, indent=2) + "\n", newline="\n")


def summary(path: Path, cfg: dict | None = None, scoped: Path | None = None) -> int:
    """Per-function lines of a report; with `scoped`, also the scoped report's totals."""
    rep = json.loads(path.read_text())
    wanted = {f["symbol"] for u in (cfg or {}).get("units", []) for f in u["functions"]} or None
    rows = []
    for unit in rep.get("units", []):
        if unit["name"].startswith("unmatched/"):
            continue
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
    m = json.loads((scoped or path).read_text()).get("measures", {})
    print(f"  {'scope' if scoped else 'report'}: {m.get('matched_functions', 0)}/{m.get('total_functions', 0)} "
          f"functions, {m.get('matched_code', 0)}/{m.get('total_code', 0)} code bytes exact "
          f"({m.get('matched_code_percent', 0):.4f}%), fuzzy {m.get('fuzzy_match_percent', 0):.4f}%")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("cmd", choices=["extract", "build", "project", "report", "run", "publish", "summary"])
    ap.add_argument("units", type=Path, help="units JSON, or report.json for summary")
    ap.add_argument("--out", type=Path, help="output folder under local/ (default: see above)")
    ap.add_argument("--compiler", help="key of the units file's compilers map (default: first)")
    a = ap.parse_args()
    if a.cmd == "summary":
        return summary(a.units)
    cfg = json.loads(a.units.read_text(encoding="utf-8"))
    cfg["_src"] = a.units.resolve().parent
    local = cfg["_local"] = (Path(__file__).resolve().parents[2] / "local").resolve()
    root = (a.out or (cfg["_src"] if cfg["_src"].is_relative_to(local) else local / "objdiff-pilot")).resolve()
    if not root.is_relative_to(local):
        raise SystemExit(f"--out must be under {local} (outputs hold original bytes)")
    root.mkdir(parents=True, exist_ok=True)
    steps = {"extract": [cmd_extract], "build": [cmd_build], "project": [cmd_project],
             "report": [cmd_report], "run": [cmd_extract, cmd_build, cmd_project, cmd_report],
             "publish": [cmd_publish]}[a.cmd]
    for step in steps:
        rc_ = step(cfg, root, a.compiler)
        if rc_:
            return rc_
    return 0


if __name__ == "__main__":
    sys.exit(main())
