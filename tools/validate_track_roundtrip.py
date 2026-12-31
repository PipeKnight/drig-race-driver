"""Independent comparison of an original and a rewritten track.jpk, with negative controls."""
import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import validate_vcqtc  # noqa: E402


def table(data):
    return [struct.unpack_from('<8I', data, 32 + 32*i) for i in range(struct.unpack_from('<I', data, 8)[0])]


def decode(data):
    """Per chunk: header, position bits, triangles with material codes, node words and leaf lists."""
    out = {}
    for words, (name, positions, triangles, nodes, refs) in zip(table(data), validate_vcqtc.chunks(data), strict=True):
        d = data[words[2]:words[2]+words[3]]
        materials = d[52:struct.unpack_from('<I', d, 36)[0]]
        out[name] = dict(header=d[:52], materials=materials,
                         vertices=[tuple(map(validate_vcqtc.bits, p)) for p in positions],
                         triangles=[t[0] for t in triangles],
                         triangle_materials=[(t[1], t[3]) for t in triangles],
                         nodes=nodes, leaves=refs)
    return out


def differences(a, b):
    if list(a) != list(b):
        return ['names']
    return sorted({field for name in a for field in a[name] if a[name][field] != b[name][field]})


def controls(data, expected):
    """Damage one value of each kind; the comparison must name exactly that kind."""
    words = next(w for w in table(data) if struct.unpack_from('<i', data, w[2]+32)[0] <= -2)
    base = words[2]
    vertex, _, triangle, reference = struct.unpack_from('<4I', data, base+36)
    leaf = base + reference
    first = int.from_bytes(data[leaf:leaf+2], 'big')
    count = -struct.unpack_from('<i', data, base+24)[0]
    single = data[leaf+2] == 255
    edits = {
        'vertices': (base+vertex+4, data[base+vertex+4] ^ 1),
        'triangle_materials': (base+triangle+1, data[base+triangle+1] ^ 1),
        # The low bit of the first leaf's first triangle index, which shifts the whole list.
        'leaves': (leaf+1, data[leaf+1] ^ 1),
    }
    assert data[base+triangle+1] & 15 < 2
    assert single or first ^ 1 < count
    results = {}
    for field, (offset, value) in edits.items():
        bad = bytearray(data)
        bad[offset] = value
        results[field] = differences(expected, decode(bytes(bad)))
    return results


if __name__ == '__main__':
    a = argparse.ArgumentParser()
    a.add_argument('original', type=Path)
    a.add_argument('rewritten', type=Path)
    a.add_argument('--output', required=True, type=Path)
    args = a.parse_args()
    private = (Path(__file__).resolve().parent.parent/'local').resolve()
    if not args.output.resolve().is_relative_to(private):
        raise SystemExit('Evidence must remain private')
    original, rewritten = args.original.read_bytes(), args.rewritten.read_bytes()
    expected = decode(original)
    found = differences(expected, decode(rewritten))
    checked = controls(rewritten, expected)
    report = dict(
        contents_equal=not found, differing_fields=found, bytes_equal=original == rewritten,
        counts={k: sum(len(c[k]) for c in expected.values()) for k in ('vertices', 'triangles', 'nodes', 'leaves')},
        chunks=len(expected), controls=checked,
        original_sha256=hashlib.sha256(original).hexdigest(), rewritten_sha256=hashlib.sha256(rewritten).hexdigest())
    with args.output.open('x', encoding='utf-8') as f:
        json.dump(report, f, indent=2)
    print(json.dumps(report))
    if found or any(v != [k] for k, v in checked.items()):
        raise SystemExit('Round trip differs or a control was not caught')
