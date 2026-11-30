"""Derive docs/re/code_regions.tsv: which address ranges of .text are game code, replaced engine layers or libraries.

Needs the private unpacked executable and local/re-cache/functions.tsv (main checkout); writes only
aggregated ranges (start, end, class, group, function and byte counts, evidence counts), never code
or strings. docs/PROGRESS.md explains the method; in short:

  1. Every function gets at most one evidence tag, in priority order:
       Ghidra Function ID match (functions.tsv source ANALYSIS)           -> library/crt
       strings it references, matched against library signatures below   -> library/* or replaced/*
       a symbols.tsv row inside it citing a non-render subsystem doc      -> game
     (strings outrank docs because docs also study library code; tools/re/subsystems.py maps docs)
  2. Untagged functions take the tag of their neighbours: the same tag when both sides agree,
     otherwise the gap is split at its midpoint (MSVC links each object file and library
     contiguously, so code from one library forms one address range).
  3. The evidence of the weakest run with less than MIN_EVIDENCE is dropped and step 2 repeats,
     until every run has enough (inlined library templates in game code, docs citing a CRT helper,
     a single stray string). A string or Function ID tag counts 1, a doc tag DOC_WEIGHT.
  4. The static-initializer tail after the last library evidence (dynamic initializers, atexit
     thunks, class registrations) is its own group.

  py -I tools/re/derive_code_regions.py            # rewrite docs/re/code_regions.tsv
  py -I tools/re/derive_code_regions.py --check    # report differences only, exit 1 if any
  py -I tools/re/derive_code_regions.py --probe A B   # list signature hits and top strings in [A,B)
"""
from __future__ import annotations

import argparse
import bisect
import re
import struct
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import re_common as rc  # noqa: E402
import subsystems  # noqa: E402

OUT = rc.REPO / "docs" / "re" / "code_regions.tsv"
MIN_EVIDENCE = 3
DOC_WEIGHT = 0.5  # docs also cite the library helpers game code calls (CRT maths, containers)

# (group, regex over the referenced string). Order is priority when one function references several.
SIGNATURES: list[tuple[str, re.Pattern[bytes]]] = [(g, re.compile(p)) for g, p in [
    ("library/crt", rb"^R60\d\d|Microsoft Visual C\+\+ Runtime|runtime error |^_?_CRT|CorExitProcess|"
                    rb"^(GetLocaleInfoA|LCMapStringW|GetStringTypeW|InitializeCriticalSectionAndSpinCount)$|"
                    rb"^(\(null\)|1#QNAN|1#INF|1#IND|1#SNAN)$"),
    ("library/zlib", rb"oversubscribed|incomplete (dynamic |literal/length |distance )*(bit lengths )?tree|"
                     rb"^invalid (block type|stored block lengths|distance code|literal/length code|code lengths set|"
                     rb"bit length repeat|distance too far back|literal/lengths set|distances set)$|"
                     rb"^incorrect (header|data|length) check$|^unknown compression method$|[ID]nflate \d\.\d|"
                     rb"^too many length or distance symbols$|^invalid window size$"),
    ("library/freetype", rb"FONTBOUNDINGBOX|CHARSET_REGISTRY|CHARSET_ENCODING|^%!PS-|StartFontMetrics|"
                         rb"StartCharMetrics|CharStrings|[Ff]ree[Tt]ype|^STARTFONT|FontMatrix|CIDFontName|"
                         rb"FontBBox|^/?Subrs$|^\.notdef$|^FONT_ASCENT$|^RESOLUTION_[XY]$|^PIXEL_SIZE$"),
    ("library/demonware", rb"^bd[A-Z][A-Za-z]+(::|$| )|bd[A-Za-z]+\.(cpp|inl|h)\b|[Dd]emon[Ww]are|"
                          rb"^bd(Lobby|Matchmaking|Auth|Remote|Socket|Stats|Storage|Messaging|Friends|Title)"),
    ("library/ad_sdk", rb"radial\.(idb|cdb)|dayparts|cellid|D3DKMT"),
    ("replaced/renderer", rb"PSSG|^PError|COLLADA|DxShader_|PAnimation|ThreadPoolJobs|PClonedObjectRecord|PLinkRequests|"
                          rb"^simple(TimeController|TimeIntervalController|AnimationController|AnimationTargetBlenderController|"
                          rb"AnimationNetworkInstance|Light|Camera)$|sphereSegmentSet|DyanmicallyCreateTexture|"
                          rb"^(dynamicBlock|dynamicStream|instancedInstance|multiInstance|indexSource|%sInstance|ScreenVertex)$|"
                          rb"glyphTex|Texture dimensions must be power of 2"),
    ("replaced/platform", rb"ne_memory|NeMemory|NeMultiThreadedAllocator|^Ne[A-Z]\w+ ?::|neUTF|Bound checked mem|"
                          rb"free memory node|used memory tag|Not enough free memory to allocate|Address not found in any pool|"
                          rb"Memory not found in pool|Invalid address for this (pool|heap)|Not Supported by the allocator|"
                          rb"Waitable list is full|overlapped event|Abandoned wait|Maximum job limit reached|"
                          rb"(Keyboard|Mouse|Controller) no longer accessible|DirectInput|Dx8InputInterface|TrackIR|NaturalPoint|"
                          rb"Direct3DCreate9|^\[DX\]|^\[SYSTEM\]|^Neon Error$|videoplayer_|^No video open$|YPlane_|"
                          rb"fade out a video|^VideoPlayer$|WaitForMultipleObjects"),
    ("replaced/data_io", rb"^Failed to (open|read from|seek to correct position in|close the search for|search for|"
                         rb"find files to match) |too many open files|file reader|volume splitter|No disc content|"
                         rb"file error handler|downloaded content matching|The storage operation|^IO error %d from|"
                         rb"^No file has been opened$|^Transfer of data from|^File read error$|^File not found$|ToC|AES key|"
                         rb"decryption key|multiple of 128 bytes|input stream is not readable|output stream is not writable|"
                         rb"between different databases|table serialise|in table %s|for table %s|static item into table|"
                         rb"^DB %d: "),
]]

GENERATED = "generated/initializers"


def load_functions() -> list[tuple[int, int, str]]:
    """(entry, size, source) sorted; size capped at the next entry (a few Ghidra ends are bogus)."""
    rows = []
    for line in (rc.cache_dir() / "functions.tsv").read_text(encoding="utf-8").splitlines()[1:]:
        e, end, _name, src = line.split("\t")
        rows.append((int(e, 16), int(end, 16), src))
    rows.sort()
    out = []
    for i, (e, end, src) in enumerate(rows):
        nxt = rows[i + 1][0] if i + 1 < len(rows) else end + 1
        out.append((e, max(1, min(end + 1, nxt) - e), src))
    return out


def pe_sections(data: bytes) -> list[tuple[bytes, int, int, int]]:
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    count = struct.unpack_from("<H", data, pe + 6)[0]
    opt = struct.unpack_from("<H", data, pe + 20)[0]
    secs = []
    for i in range(count):
        o = pe + 24 + opt + 40 * i
        _vs, va, rs, ra = struct.unpack_from("<IIII", data, o + 8)
        secs.append((data[o:o + 8].rstrip(b"\0"), rc.IMAGE_BASE + va, ra, rs))
    return secs


def string_refs(data: bytes) -> tuple[bytes, int, dict[int, list[bytes]]]:
    """Return (.text bytes, .text VA, {offset in .text: [referenced strings]})."""
    secs = pe_sections(data)
    text = next(s for s in secs if s[0] == b".text")
    strings: dict[int, bytes] = {}
    for name, va, ra, rs in secs:
        if name not in (b".rdata", b".data"):
            continue
        blob = data[ra:ra + rs]
        for m in re.finditer(rb"(?<=\0)[\x20-\x7e]{5,200}(?=\0)", blob):
            strings[va + m.start()] = m.group()
    tb = data[text[2]:text[2] + text[3]]
    refs: dict[int, list[bytes]] = {}
    for k in range(4):
        n = (len(tb) - k) // 4
        for j, (v,) in enumerate(struct.iter_unpack("<I", tb[k:k + 4 * n])):
            s = strings.get(v)
            if s is not None:
                refs.setdefault(k + 4 * j, []).append(s)
    return tb, text[1], refs


def doc_tagged(funcs: list[tuple[int, int, str]]) -> set[int]:
    """Indices of functions holding a symbols.tsv func/label row that cites a non-render subsystem doc.

    Render docs are neutral: they study the PSSG middleware that Bevy replaces as much as the game's
    own render logic, so their citations say nothing about who wrote the code."""
    entries = [f[0] for f in funcs]
    out = set()
    for row in rc.read_symbols():
        if row["kind"] not in ("func", "label"):
            continue
        sub = subsystems.subsystem_of(row["doc"])
        if sub is None or sub == "render":
            continue
        a = rc.parse_addr(row["address"])
        i = bisect.bisect_right(entries, a) - 1
        if i >= 0 and a < funcs[i][0] + funcs[i][1]:
            out.add(i)
    return out


def tag_functions(funcs, text_va, refs, docs):
    offs = sorted(refs)
    tags: list[str | None] = [None] * len(funcs)
    hits: list[Counter] = [Counter() for _ in funcs]
    for i, (e, size, src) in enumerate(funcs):
        lo = bisect.bisect_left(offs, e - text_va)
        hi = bisect.bisect_left(offs, e - text_va + size)
        for o in offs[lo:hi]:
            for s in refs[o]:
                for g, rx in SIGNATURES:
                    if rx.search(s):
                        hits[i][g] += 1
                        break
        if src == "ANALYSIS":
            tags[i] = "library/crt"
        elif hits[i]:
            order = [g for g, _ in SIGNATURES]
            tags[i] = max(hits[i], key=lambda g: (hits[i][g], -order.index(g)))
        elif i in docs:
            tags[i] = "game"
    # Static initializers: MSVC emitted the dynamic initializer / atexit functions after all library
    # code, so the tail after the last library or replaced-layer evidence is its own group.
    last_lib = max(i for i, t in enumerate(tags) if t and t != "game")
    start = last_lib + 1
    for i in range(start, len(funcs)):
        tags[i] = GENERATED
    return tags, hits, start


def fill(tags: list[str | None]) -> list[str]:
    known = [i for i, t in enumerate(tags) if t is not None]
    out: list[str] = [""] * len(tags)
    for i in known:
        out[i] = tags[i]
    for a, b in zip([-1] + known, known + [len(tags)]):
        for i in range(a + 1, b):
            if a < 0:
                out[i] = tags[b]
            elif b >= len(tags) or tags[a] == tags[b]:
                out[i] = tags[a]
            else:
                out[i] = tags[a] if i - a <= b - i else tags[b]
    return out


def runs_of(labels: list[str]) -> list[list[int]]:
    runs: list[list[int]] = []
    for i, g in enumerate(labels):
        if runs and labels[runs[-1][0]] == g:
            runs[-1][1] = i + 1
        else:
            runs.append([i, i + 1])
    return runs


def weight(tag: str | None) -> float:
    return DOC_WEIGHT if tag == "game" else 1.0


def smooth(tags: list[str | None]) -> tuple[list[str], list[str | None]]:
    """Fill, then repeatedly drop the evidence of the weakest run below MIN_EVIDENCE and refill.

    Returns the final labels and the evidence that survived."""
    tags = list(tags)
    while True:
        labels = fill(tags)
        weakest, weakest_ev = None, float(MIN_EVIDENCE)
        for a, b in runs_of(labels):
            if labels[a] == GENERATED:
                continue
            ev = sum(weight(tags[i]) for i in range(a, b) if tags[i] == labels[a])
            if ev < weakest_ev:
                weakest, weakest_ev = (a, b), ev
        if weakest is None:
            return labels, tags
        a, b = weakest
        for i in range(a, b):
            if tags[i] == labels[a]:
                tags[i] = None


def region_rows(funcs, tags, labels) -> list[list[str]]:
    rows = []
    for a, b in runs_of(labels):
        g = labels[a]
        ev = Counter(tags[i] for i in range(a, b) if tags[i] is not None)
        nbytes = sum(funcs[i][1] for i in range(a, b))
        cls = g.split("/")[0]
        rows.append([rc.fmt(funcs[a][0]), rc.fmt(funcs[b - 1][0] + funcs[b - 1][1]), cls, g,
                     str(b - a), str(nbytes), str(ev.get(g, 0)),
                     " ".join(f"{k}={v}" for k, v in sorted(ev.items(), key=lambda kv: -kv[1]))])
    return rows


HEADER = ["start", "end", "class", "group", "functions", "bytes", "own_evidence", "evidence"]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--probe", nargs=2, metavar=("START", "END"))
    args = ap.parse_args()
    data = rc.exe_path().read_bytes()
    funcs = load_functions()
    tb, text_va, refs = string_refs(data)
    docs = doc_tagged(funcs)
    tags, hits, gen_start = tag_functions(funcs, text_va, refs, docs)
    if args.probe:
        lo, hi = (rc.parse_addr(x) for x in args.probe)
        top = Counter()
        for i, (e, size, _src) in enumerate(funcs):
            if lo <= e < hi:
                if hits[i]:
                    print(rc.fmt(e), tags[i], dict(hits[i]))
                for o in range(e - text_va, e - text_va + size):
                    for s in refs.get(o, ()):
                        top[s.decode()[:60]] += 1
        print("top strings:", " | ".join(s for s, _ in top.most_common(60)))
        return 0
    labels, _kept = smooth(tags)
    rows = region_rows(funcs, tags, labels)
    text = "\t".join(HEADER) + "\n" + "".join("\t".join(r) + "\n" for r in rows)
    tagged = sum(t is not None for t in tags)
    summary = (f"{len(rows)} regions, {len(funcs)} functions, {tagged} with direct evidence "
               f"({100 * tagged / len(funcs):.1f}%), generated tail from {rc.fmt(funcs[gen_start][0])}")
    if args.check:
        old = OUT.read_text(encoding="utf-8") if OUT.exists() else ""
        print(("OK " if old == text else "DIFFERS ") + summary)
        return 0 if old == text else 1
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {OUT.relative_to(rc.REPO)}: {summary}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
