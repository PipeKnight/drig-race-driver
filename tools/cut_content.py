"""Read-only dumps and reference checks for the inventory of cut and unused content (docs/CUT_CONTENT.md).

Usage: py -I tools/cut_content.py dump GAME_ROOT OUT [--exe UNPACKED_EXE]
       py -I tools/cut_content.py check OUT

`dump` writes private text copies (OUT must lie beneath a local/ directory): the database as one TSV
per table, the language tables, every binary or text XML, the sound bank index, archive entry names,
the file list, and the strings of the executable. `check` prints the reference checks: which rows,
files, texts and lines nothing names. A name that is missing from the checks can still be built at
run time; docs/CUT_CONTENT.md says how each verdict was reached.
"""
import argparse
import collections
import re
import struct
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from validate_binxml import decode, entries  # noqa: E402

BINXML = bytes.fromhex('1a225272')


def database(schema, data):
    """The tables of an NDBS file: {name: (columns, rows)}, the same framing as grid_formats::database."""
    tables, at = {}, 4
    assert data[:4] == b'SBDN'
    for index, table in enumerate(decode(schema)[1]):
        kinds = [(f.get('name'), f.get('type'), int(f.get('size') or 0)) for f in table]
        assert data[at:at+4] == bytes([index]) + b'LBT', (table.get('name'), at)
        count = struct.unpack_from('<I', data, at+4)[0]
        at += 8
        rows = []
        for _ in range(count):
            assert data[at:at+4] == b'ITM' + bytes([index])
            at += 4
            row = []
            for _, kind, size in kinds:
                if kind == 'string':
                    width = (size+5)//4*4
                    row.append(data[at:at+width].split(b'\0')[0].decode('utf-8'))
                else:
                    width = 4
                    row.append(struct.unpack_from('<f' if kind == 'float' else '<i', data, at)[0])
                at += width
            rows.append(row)
        tables[table.get('name')] = ([k[0] for k in kinds], rows)
    assert at == len(data)
    return tables


def language(data):
    """(id, text) pairs of an LNGT file, in file order."""
    at, chunks = 8, {}
    while at < len(data):
        tag, size = data[at:at+4], struct.unpack_from('>I', data, at+4)[0]
        at += 8
        if tag == b'SIDA':  # the size word leaves out the count
            size += 4
        chunks[tag] = data[at:at+size]
        at += size

    def text(blob, start):
        return blob[start:blob.index(0, start)].decode('utf-8', 'replace')
    return [(text(chunks[b'SIDB'], a), text(chunks[b'LNGB'], b))
            for a, b in struct.iter_unpack('>II', chunks[b'SIDA'][4:])]


def dictionary(data):
    """(bank, extension, sample, rate, flags, bytes) of a DIC1 sound index."""
    out = []
    for i in range(struct.unpack_from('<I', data, 12)[0]):
        table, n = struct.unpack_from('<II', data, 16+i*24)
        bank = data[24+i*24:40+i*24].split(b'\0')[0].decode()
        ext = data[table+n*24+4:table+n*24+8].split(b'\0')[0].decode()
        for j in range(n):
            start, form = struct.unpack_from('<II', data, table+j*24)
            end = struct.unpack_from('<I', data, table+j*24+24)[0]
            name = data[table+j*24+8:table+j*24+24].split(b'\0')[0].decode()
            out.append((bank, ext, name, form & 0xffff, form >> 16, end-start))
    return out


def strings(data, least=4):
    """(offset, text) of printable ASCII and UTF-16LE runs."""
    out = [(m.start(), m.group().decode()) for m in re.finditer(rb'[\x20-\x7e]{%d,}' % least, data)]
    out += [(m.start(), m.group().decode('utf-16le'))
            for m in re.finditer(rb'(?:[\x20-\x7e]\x00){%d,}' % least, data)]
    return sorted(out)


def write(path, rows):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(''.join('\t'.join(str(v).replace('\n', '\\n').replace('\r', '').replace('\t', ' ')
                                      for v in r)+'\n' for r in rows), encoding='utf-8')


def dump(root, out, exe):
    if 'local' not in out.resolve().parts:
        raise SystemExit('OUT must stay beneath a local/ directory')
    schema = (root/'database/schema.bin').read_bytes()
    tables = database(schema, (root/'database/database.bin').read_bytes())
    for name, (columns, rows) in tables.items():
        write(out/'db'/f'{name}.tsv', [columns]+rows)
    for path in sorted((root/'language').glob('*.lng')):
        write(out/'lng'/f'{path.stem}.tsv', language(path.read_bytes()))
    write(out/'sound_banks.tsv', dictionary((root/'audio/CMSamples.dic').read_bytes()))
    files, xml, archives = [], 0, []
    for path in sorted(p for p in root.rglob('*') if p.is_file()):
        rel = path.relative_to(root)
        files.append((rel.as_posix(), path.stat().st_size))
        if path.suffix.lower() in ('.xml', '.bin', '.per', '.jpk'):
            data = path.read_bytes()
            if path.suffix.lower() == '.jpk':
                try:
                    inner = [(n, d) for n, d, stored in entries(data) if stored]
                    archives += [(rel.as_posix(), n, len(d)) for n, d, _ in entries(data)]
                except (AssertionError, struct.error, ValueError) as error:
                    archives.append((rel.as_posix(), f'unread: {error}', 0))
                    continue
            else:
                inner = [('', data)]
            for name, blob in inner:
                if not blob.startswith(BINXML):
                    if path.suffix.lower() == '.xml':
                        blob = blob.decode('utf-8-sig', 'replace').encode()
                    else:
                        continue
                else:
                    tree = decode(blob)[1]
                    ET.indent(tree)
                    blob = ET.tostring(tree, encoding='utf-8')
                inside = f"{rel.name}.d/{re.sub(r'[:*?]', '_', name)}.txt" if name else f'{rel.name}.txt'
                target = out/'xml'/rel.parent/inside
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(blob)
                xml += 1
    write(out/'files.tsv', files)
    write(out/'archives.tsv', archives)
    if exe:
        write(out/'exe_strings.tsv', [(f'0x{o:X}', s) for o, s in strings(exe.read_bytes())])
    print(f'{len(tables)} tables, {len(files)} files, {xml} XML documents, {len(archives)} archive entries')


def load(out, name):
    lines = (out/'db'/f'{name}.tsv').read_text(encoding='utf-8').splitlines()
    columns = lines[0].split('\t')
    return [dict(zip(columns, line.split('\t'))) for line in lines[1:]]


def check(out):
    names = sorted(p.stem for p in (out/'db').glob('*.tsv'))
    exe = {line.split('\t', 1)[1] for line in (out/'exe_strings.tsv').read_text(encoding='utf-8').splitlines()}
    print('tables whose name the executable does not hold:')
    for name in names:
        if name not in exe:
            print(f'  {name} ({len(load(out, name))} rows)')
    print('columns whose name the executable does not hold:')
    for name in names:
        head = (out/'db'/f'{name}.tsv').read_text(encoding='utf-8').split('\n', 1)[0].split('\t')
        gone = [c for c in head if c not in exe]
        if gone and name in exe:
            print(f'  {name}: {", ".join(gone)}')
    print('files by folder and suffix:')
    count = collections.Counter()
    for line in (out/'files.tsv').read_text(encoding='utf-8').splitlines():
        path = Path(line.split('\t')[0])
        count[path.parts[0] if len(path.parts) > 1 else '.', path.suffix.lower()] += 1
    for (folder, suffix), n in sorted(count.items()):
        print(f'  {folder} {suffix} {n}')


def main():
    sys.stdout.reconfigure(encoding='utf-8')
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    sub = parser.add_subparsers(dest='what', required=True)
    p = sub.add_parser('dump')
    p.add_argument('root', type=Path)
    p.add_argument('out', type=Path)
    p.add_argument('--exe', type=Path)
    p = sub.add_parser('check')
    p.add_argument('out', type=Path)
    args = parser.parse_args()
    if args.what == 'dump':
        dump(args.root, args.out, args.exe)
    else:
        check(args.out)


if __name__ == '__main__':
    main()
