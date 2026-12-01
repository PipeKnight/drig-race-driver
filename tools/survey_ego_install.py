"""Read-only inventory of an EGO-engine install: file magics and the PSSG node/attribute schema.

Compares another EGO game (backlog row 156, docs/DIRT3_STUDY.md) with GRID's own install:
classifies every file by its leading bytes, walks each raw PSSG file's framing (the same
framing `grid_formats::pssg` reads) and records node and attribute names, shader group and
program names, and failures. Reports stay under ignored local/; the console gets a summary.

    py -I tools/survey_ego_install.py "<install>" --output local/dirt3/inventory.json
"""
import argparse
import collections
import json
import struct
import sys
from pathlib import Path

MAGICS = [
    (b'PSSG', 'pssg'),
    (b'\x1a\x22\x52\x72', 'binxml-le'),
    (b'\x72\x52\x22\x1a', 'binxml-be'),
    (b'JPAK', 'jpk'),
    (b'\x1f\x8b', 'gzip'),
    (b'DDS ', 'dds'),
    (b'<?xm', 'xml-text'),
    (b'\xef\xbb\xbf<', 'xml-text'),
    (b'MZ', 'pe'),
    (b'BIKi', 'bink'),
    (b'OggS', 'ogg'),
    (b'RIFF', 'riff'),
]
LEAF = {'DATABLOCKDATA', 'INDEXSOURCEDATA', 'TEXTUREIMAGEBLOCKDATA', 'SHADERPROGRAMCODEBLOCK',
        'SHADERINPUT', 'TRANSFORM', 'BOUNDINGBOX', 'INVERSEBINDMATRIX', 'DATABLOCKBUFFERED',
        'RENDERINTERFACEBOUNDBUFFERED', 'TEMPLATETRANSFORM', 'SHADERPROGRAMBINARYCODEBLOCK',
        'MODIFIERNETWORKINSTANCEUNIQUEMODIFIERINPUT'}
NAMED = {'SHADERGROUP', 'SHADERPROGRAM', 'TEXTURE', 'SHADERINSTANCE'}


def classify(head):
    for magic, kind in MAGICS:
        if head.startswith(magic):
            return kind
    s = head.lstrip()
    if s.startswith(b'<'):
        return 'xml-text'
    return 'other:' + head[:4].hex()


def walk_pssg(b):
    """Return (node counts, attribute names per node, named ids) or raise ValueError."""
    def u(p):
        return struct.unpack_from('>I', b, p)[0]
    if b[:4] != b'PSSG' or u(4) != len(b) - 8:
        raise ValueError('framing')
    p, schema, anames = 16, {}, {}
    for _ in range(u(12)):
        key, n = u(p), u(p + 4)
        name = b[p + 8:p + 8 + n].decode('ascii')
        p += 8 + n
        count = u(p)
        p += 4
        for _ in range(count):
            aid, n = u(p), u(p + 4)
            anames[aid] = b[p + 8:p + 8 + n].decode('ascii')
            p += 8 + n
        schema[key] = name
    def children_fit(q, end):
        # A node not known as data is a container only if its payload splits exactly into
        # child headers with known names (unknown data nodes otherwise misparse).
        while q < end:
            if q + 12 > end or u(q) not in schema:
                return False
            nxt = q + 8 + u(q + 4)
            if nxt > end or q + 12 + u(q + 8) > nxt:
                return False
            q = nxt
        return True

    counts, attrs, named = collections.Counter(), collections.defaultdict(set), []
    stack = [(p, len(b), None)]
    while stack:
        p, limit, parent = stack.pop()
        while p < limit:
            if p + 12 > limit:
                raise ValueError(f'header at 0x{p:x}')
            name = schema[u(p)]
            end = p + 8 + u(p + 4)
            q = p + 12
            aend = q + u(p + 8)
            if end > limit or aend > end:
                raise ValueError(f'{name} bounds at 0x{p:x}')
            counts[name] += 1
            ident = None
            while q < aend:
                aid, n = u(q), u(q + 4)
                an = anames.get(aid, f'#{aid}')
                attrs[name].add(an)
                if an == 'id' and n >= 4 and u(q + 8) == n - 4:
                    ident = b[q + 12:q + 8 + n].decode('ascii', 'backslashreplace')
                q += 8 + n
            if name in NAMED and ident is not None:
                named.append((name, ident))
            leaf = (name in LEAF or (name == 'DATA' and parent == 'PNSTRING')
                    or not children_fit(q, end))
            if not leaf and q < end:
                stack.append((end, limit, parent))
                p, limit, parent = q, end, name
                continue
            p = end
    return counts, attrs, named


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('install', type=Path)
    ap.add_argument('--output', type=Path, required=True)
    ap.add_argument('--max-mib', type=int, default=200, help='skip larger PSSG files')
    args = ap.parse_args()
    private = (Path(__file__).resolve().parent.parent / 'local').resolve()
    if not args.output.resolve().is_relative_to(private):
        ap.error('inventory must stay under ignored local/')
    kinds = collections.Counter()
    ext_kind = collections.Counter()
    nodes = collections.Counter()
    node_files = collections.Counter()
    attrs = collections.defaultdict(set)
    named = collections.defaultdict(set)
    failures, skipped, pssg_ok = [], [], 0
    for f in sorted(args.install.rglob('*')):
        if not f.is_file():
            continue
        rel = f.relative_to(args.install).as_posix()
        with f.open('rb') as h:
            head = h.read(16)
        kind = classify(head)
        kinds[kind] += 1
        ext_kind[(f.suffix.lower(), kind)] += 1
        if kind != 'pssg':
            continue
        if f.stat().st_size > args.max_mib << 20:
            skipped.append(rel)
            continue
        try:
            c, a, nm = walk_pssg(f.read_bytes())
        except (ValueError, KeyError, struct.error, UnicodeDecodeError) as exc:
            failures.append((rel, str(exc)))
            continue
        pssg_ok += 1
        nodes.update(c)
        node_files.update(c.keys())
        for k, v in a.items():
            attrs[k] |= v
        top = rel.split('/')[0]
        for k, ident in nm:
            if k in ('SHADERGROUP', 'SHADERPROGRAM'):
                named[k].add(ident)
            elif k == 'SHADERINSTANCE':
                pass
            else:
                named[f'{k}@{top}'].add(ident) if len(named[f'{k}@{top}']) < 4000 else None
    report = dict(
        install=str(args.install), kinds=dict(kinds),
        ext_kind={f'{e}|{k}': n for (e, k), n in sorted(ext_kind.items())},
        pssg_ok=pssg_ok, pssg_failures=failures, pssg_skipped=skipped,
        node_counts=dict(nodes), node_files=dict(node_files),
        attributes={k: sorted(v) for k, v in sorted(attrs.items())},
        named={k: sorted(v) for k, v in sorted(named.items())},
    )
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=1), encoding='utf-8')
    print(f'files={sum(kinds.values())} kinds={dict(kinds.most_common(12))}')
    print(f'pssg ok={pssg_ok} failed={len(failures)} skipped={len(skipped)} '
          f'node types={len(nodes)} shader groups={len(named["SHADERGROUP"])} '
          f'programs={len(named["SHADERPROGRAM"])}')
    for rel, exc in failures[:5]:
        print(f'  fail {rel}: {exc}')
    print(f'report: {args.output}')
    return 0 if not failures else 1


if __name__ == '__main__':
    sys.exit(main())
