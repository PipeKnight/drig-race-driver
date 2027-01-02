"""List GRID Autosport's tracks, or turn one of them into a DRIG mod with a track of its own."""
import argparse
import contextlib
import copy
import gzip
import io
import json
import math
import random
import re
import statistics
import struct
import subprocess
import tempfile
import xml.etree.ElementTree as ElementTree
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

# Autosport's surface code (its fourth character is a sheet mark) -> GRID's key of the nearest kind,
# by the MECHANICS names in both games' surface_materials.xml. Wet codes take their dry kind's key.
SURFACES = {code: key for key, codes in {
    'STDR': 'TSD TSW TLE TLW', 'RTDR': 'TRD TRW TRC TRO', 'CONC': 'CON CNW CNR CRW CLE CLW CPO CPR CPW CWP BRP',
    'COBL': 'COB CBF CBW', 'RMBL': 'RBL RRM RRL RSW RMW RLW', 'GRAS': 'GRS GSL GWT GWL AST ATW',
    'DIRT': 'DRT DTA DTW DBK DBW DLE DLW SIL', 'MUD': 'MUD MDW MDB MBW MDL MLW', 'ROCK': 'ROK RKW', 'LGDR': 'GLD GLW GLE GVW', 'MGDR': 'GMD GMW GBK GBW',
    'HGDR': 'GHD GHW GTP GTW', 'SAND': 'SND SDC SDT SDW SCW STW',
    'METL': 'MET MGL MMN MRD MRL MRW MST MTR MTS MTW WDB WBW WDS WSW WMB WMW',
}.items() for code in codes.split()}
# Files bound to a place of their own track: taken from GRID tracks where they are empty or nearly so.
NEUTRAL = {
    'land.pssg': 'europe/milan/land.pssg', 'grass.grs': 'japan/shibuya/grass.grs',
    'route/crowd_standing.bin': 'frontend/garage_01/route_1/crowd_standing.bin',  # only for a track without a crowd
    'route/reducedmechanics.jpk': 'japan/yokohama_docks/route_4/reducedmechanics.jpk',
    'route/track.vis': 'frontend/garage_03/route_1/track.vis',
}
# Source files that DRIG reads as they are.
TAKEN = ('tracksplit.pssg objects.pssg objectstextures.pssg patchup_ot.pssg trees.pssg '
         'treestextures.pssg ambience_triggers.xml mud.xml route/routesplit.pssg route/boundarylines.cqtc')
# Physics parameter names that GRID lacks: the first prefix that fits.
DEFAULT_PROPERTIES = (('sConcrete', 'sStone'), ('sPlastic', 'sPlastic'), ('s', 'sDefault'), ('rb', 'rbDefault'),
                      ('b', 'bDefault'), ('c', 'cDefault'))
# GRID classes without their own Autosport braking data take the first of these that the route has.
CLASSES = {'touring': ['touring']}


def f32(v):
    return struct.unpack('<f', struct.pack('<f', v))[0]


class Element:
    def __init__(self, name, attributes=(), value=None, children=()):
        self.name, self.attributes, self.value, self.children = name, list(attributes), value, list(children)

    def get(self, key):
        return next((v for k, v in self.attributes if k == key), None)

    def all(self, name):
        return [c for c in self.children if c.name == name]

    def one(self, name):
        found = self.all(name)
        if len(found) != 1:
            raise SystemExit(f'{self.name}: expected one {name}, found {len(found)}')
        return found[0]


def read_binary_xml(data):
    """GRID's sectioned binary XML (crates/grid-formats/src/binxml.rs)."""
    if data[:4] != b'\x1a"Rr':
        raise SystemExit('not binary XML')
    at, sections = 16, {}
    while at < len(data):
        tag, size = struct.unpack_from('<2I', data, at)
        sections[tag & 0xff] = data[at+8:at+8+size]
        at += 8 + size
    blob = sections[0x1d]
    strings = [blob[o:blob.index(0, o)].decode('utf-8') for (o,) in struct.iter_unpack('<I', sections[0x1e])]
    attributes = [(strings[a], strings[b]) for a, b in struct.iter_unpack('<2I', sections[0x1c])]
    records = list(struct.iter_unpack('<6I', sections[0x1b]))
    elements = [Element(strings[r[0]], attributes[r[3]:r[3]+r[2]], strings[r[1]] if r[1] else None) for r in records]
    for element, r in zip(elements, records):
        element.children = elements[r[5]:r[5]+r[4]]
    return elements[0]


def element(e):
    """An XML element of the standard library as one of ours."""
    return Element(e.tag, list(e.attrib.items()), (e.text or '').strip() or None, [element(c) for c in e])


def write_binary_xml(root):
    strings, index = [''], {'': 0}

    def text(s):
        if s not in index:
            index[s] = len(strings)
            strings.append(s)
        return index[s]
    order, attributes, records = [root], [], []
    # Breadth first: the children of one element are consecutive.
    for element in order:
        first = len(order)
        order.extend(element.children)
        records.append((text(element.name), text(element.value) if element.value else 0, len(element.attributes),
                        len(attributes) if element.attributes else 0, len(element.children),
                        first if element.children else 0))
        attributes += [(text(k), text(v)) for k, v in element.attributes]
    blob, offsets = b'', []
    for s in strings:
        offsets.append(len(blob))
        blob += s.encode('utf-8') + b'\0'
    blob += bytes(-len(blob) % 16)

    def section(tag, body):
        return struct.pack('<2I', 0x72522200 | tag, len(body)) + body
    group = section(0x1d, blob) + section(0x1e, struct.pack(f'<{len(offsets)}I', *offsets))
    body = section(0x17, group) + section(0x1b, b''.join(struct.pack('<6I', *r) for r in records)) \
        + section(0x1c, b''.join(struct.pack('<2I', *a) for a in attributes))
    return struct.pack('<2I', 0x7252221a, len(body)) + body


def vector(name, text):
    return Element(name, [('format', 'float3')], text)


def progress(source):
    """Exporter 3.0.0 to 2.0.0: the crossing points become the course's points."""
    root = read_binary_xml(source)
    track, gates, routes = root.one('track'), root.one('gates'), root.one('routes')
    out_gates, points = [], []
    for gate in gates.all('gate'):
        head = [('id', gate.get('id')), ('distance', gate.get('distance'))]
        out_gates.append(Element('gate', head, None, [vector(s, gate.one(s).value) for s in ('left', 'right')]))
        points.append(Element('point', head, None, [vector('position', gate.one('crossing').value)]))
    return write_binary_xml(Element('progress_track_data', [('exporter_version', '2.0.0')], None, [
        Element('track', [(k, track.get(k)) for k in ('type', 'total_distance')]),
        routes,
        Element('gates', gates.attributes, None, out_gates),
        Element('points', [('num_points', str(len(points)))], None, points)]))


def brake_data(source, hold=False):
    keep = [(k, source.get(k) or '0.00') for k in ('min_speed', 'max_speed', 'drift_speed', 'distance_modifier')]
    return Element('brake_data', keep + ([('hold_time', '1.50')] if hold else []))


def ai_track(source):
    """The racing line of the closed lap, and the original ids of its braking points.

    Autosport's file can also hold side roads that join the lap and gates of other layouts.
    """
    root = read_binary_xml(source)
    track = next(t for t in root.all('track') if t.get('name') == 'default')
    follows = {k.get('from_gate'): k.get('to_gate') for k in track.one('links').all('link')}
    lap = []
    for gate in follows:
        path = {}
        while gate in follows and gate not in path:
            path[gate] = len(path)
            gate = follows[gate]
        loop = list(path)[path[gate]:] if gate in path else []
        lap = max(lap, loop, key=len)
    if not lap:
        raise SystemExit('the racing line has no closed lap')
    number = {g: str(i) for i, g in enumerate(sorted(lap, key=int))}
    gates = []
    for gate in (g for g in track.one('gates').all('gate') if g.get('id') in number):
        x, _, z = map(float, gate.one('normal').value.split())
        length = math.hypot(x, z)
        points = [w for w in gate.one('waypoints').all('waypoint')
                  if all(r.get('type') == 'optimal' for r in w.all('racing_line'))]
        points = [Element('waypoint', [('id', str(i))] + [a for a in w.attributes if a[0] != 'id'], None, w.children)
                  for i, w in enumerate(points)]
        gates.append(Element('gate', [(k, number[v] if k == 'id' else v) for k, v in gate.attributes], None, [
            vector('position', gate.one('position').value),
            vector('normal', f'{x/length:.6f} 0.0 {z/length:.6f}'),
            Element('waypoints', [('num_waypoints', str(len(points)))], None, points)]))
    links = [Element('link', [('id', str(i)), ('from_gate', number[g]), ('to_gate', number[follows[g]])])
             for i, g in enumerate(k for k in follows if k in number)]
    brakes = [b for b in track.one('brake_lines').all('brake_line') if b.get('gate_id') in number]
    lines = [Element('brake_line', [('id', str(i)), ('gate_id', number[b.get('gate_id')])], None, [brake_data(b.one('brake_data'))])
             for i, b in enumerate(brakes)]
    print(f"racing line: {len(gates)} gates, {len(track.one('gates').all('gate')) - len(gates)} off the lap left out")
    return write_binary_xml(Element('ai_track_data', root.attributes, None, [Element('track', track.attributes, None, [
        Element('gates', [('num_gates', str(len(gates)))], None, gates),
        Element('links', [('num_links', str(len(links)))], None, links),
        Element('brake_lines', [('num_brake_lines', str(len(lines)))], None, lines)])])), [b.get('id') for b in brakes]


def track_strips(data):
    """The drivable road as strips between gates: two ends of the left limit and two of the right, as (x, z)."""
    sides = []
    for gate in read_binary_xml(data).all('track')[0].one('gates').all('gate'):
        x, _, z = map(float, gate.one('position').value.split())
        nx, _, nz = map(float, gate.one('normal').value.split())
        limits = {w.get('type'): float(w.get('length')) for w in gate.one('waypoints').all('waypoint')}
        # Lengths run from the left limit, at the gate's position, to the right of the driving direction.
        sides.append([(x - nz*limits[k], z + nx*limits[k]) for k in ('left_track_limit', 'right_track_limit')])
    return [(a[0], b[0], b[1], a[1]) for a, b in zip(sides, sides[1:] + sides[:1])]


def on_strip(x, z, strip):
    turns = [(b[0]-a[0])*(z-a[1]) - (b[1]-a[1])*(x-a[0]) for a, b in zip(strip, strip[1:] + strip[:1])]
    return min(turns) > 0 or max(turns) < 0


def ai_classes(source, original, line, brakes):
    """GRID's class list with Autosport's braking data of the matching class.

    Some layouts have no class file (`source` is None) or an empty one. Every class then gets the braking data of
    the racing line itself (`line`, a converted `ai_track.xml`), with the drift speed at its top speed,
    as in most lines of the class files that exist.
    """
    def types(data):
        root = read_binary_xml(data)
        track = next(t for t in root.all('vehicle_track') if t.get('name') == 'default')
        return root, {t.get('name'): t for kinds in track.all('vehicle_types') for t in kinds.all('vehicle_type')}
    grid, ours = types(original)
    root, theirs = types(source) if source else (grid, {})
    own = []
    for b in read_binary_xml(line).one('track').one('brake_lines').all('brake_line'):
        data = b.one('brake_data')
        data = Element('brake_data', [(k, data.get('max_speed') if k == 'drift_speed' else v) for k, v in data.attributes])
        own.append(Element('brake_line', [('id', b.get('id'))], None, [brake_data(data, True)]))
    out = []
    for name in ours:
        chosen = next((theirs[c] for c in [name, *CLASSES.get(name, []), 'touring', *theirs] if c in theirs), None)
        lines = own if chosen is None else [
            Element('brake_line', [('id', str(brakes.index(b.get('id'))))], None, [brake_data(b.one('brake_data'), True)])
            for b in chosen.one('brake_lines').all('brake_line') if b.get('id') in brakes]
        out.append(Element('vehicle_type', [('name', name)], None,
                           [Element('brake_lines', [('num_brake_lines', str(len(lines)))], None, lines)]))
    print('AI classes in the source:', ' '.join(theirs) or "none, the racing line's own braking data is used")
    return write_binary_xml(Element('vehicle_type_track_data', root.attributes, None, [
        Element('vehicle_track', [('name', 'default')], None, [Element('vehicle_types', [], None, out)])]))


def slot_places(data):
    """Where the cars start: the world position of every slot of a converted `grids.pssg`."""
    places = []

    def walk(node, parent):
        own = next((c[2] for c in node[2] if c[0] == 'TRANSFORM'), None)
        if own:
            own = struct.unpack('>16f', own)
            parent = [sum(own[4*i + k]*parent[4*k + j] for k in range(4)) for i in range(4) for j in range(4)]
        if node[1].get('id', b'')[4:].startswith(b'slot_'):
            places.append(parent[12:15])
        for child in node[2]:
            if isinstance(child[2], list):
                walk(child, parent)
    walk(Pssg(data).root, [float(i % 5 == 0) for i in range(16)])
    return places


def collision(data, slots):
    """The archive's triangles as OBJ: X10 index with three material bits, bounds per chunk.

    DRIG sets the cars on the grid from far above, so a bridge over one of the `slots` would catch
    them: what lies more than 3 m above a slot, beyond any car's reach, is left out there.
    """
    vertices, faces, codes = {}, {}, {}
    count = struct.unpack_from('<I', data, 8)[0]
    for i in range(count):
        w = struct.unpack_from('<8I', data, 32 + 32*i)
        name = data[w[0]:data.index(0, w[0])]
        if not name.endswith(b'.vcqtc'):
            continue
        d = data[w[2]:w[2]+w[3]]
        b = struct.unpack_from('<6f', d)
        nt, nv, nm = map(abs, struct.unpack_from('<3i', d, 24))
        vo, no, to, ro = struct.unpack_from('<4I', d, 36)
        if vo != 52 + 4*nm or no != vo + 8*nv or ro != to + 4*nt or nm != 8:
            raise SystemExit(f'{name.decode()}: unsupported collision layout')
        scale = [f32(f32(b[k+3] - b[k]) / (65536 if k == 1 else 16777216)) for k in range(3)]
        points = []
        for p in range(vo, no, 8):
            q = (int.from_bytes(d[p:p+3], 'big'), int.from_bytes(d[p+3:p+5], 'big'), int.from_bytes(d[p+5:p+8], 'big'))
            # Chunks have bounds of their own: millimetres join their borders.
            position = tuple(round(q[k]*scale[k] + b[k], 3) for k in range(3))
            points.append(vertices.setdefault(position, len(vertices) + 1))
        for p in range(to, ro, 4):
            first, material = d[p] << 2 | d[p+1] >> 6, d[p+1] & 7
            code = d[52+4*material:55+4*material].decode('ascii')
            codes[code] = codes.get(code, 0) + 1
            corners = (points[first], points[first + d[p+2]], points[first + d[p+3]])
            turn = corners.index(min(corners))
            if len(set(corners)) == 3:
                faces.setdefault(SURFACES.get(code, 'DEFA'), {})[corners[turn:] + corners[:turn]] = None
    places, above = list(vertices), 0
    for kind in faces.values():
        for face in list(kind):
            xs, ys, zs = zip(*(places[i - 1] for i in face))
            if any(min(ys) > y + 3 and min(xs) < x + 4 and max(xs) > x - 4 and min(zs) < z + 4 and max(zs) > z - 4
                   for x, y, z in slots):
                del kind[face]
                above += 1
    if above:
        print(f'collision: {above} triangles above the start slots left out')
    faces = {key: kind for key, kind in faces.items() if kind}
    lines = [f'v {x} {y} {z}' for x, y, z in vertices]
    for key in sorted(faces):
        lines.append(f'usemtl {key}')
        lines += [f'f {a} {b} {c}' for a, b, c in faces[key]]
    unknown = sorted(set(codes) - set(SURFACES))
    if unknown:
        print('surfaces without a GRID kind, now its default one:', unknown)
    print(f'collision: {len(vertices)} vertices, {sum(map(len, faces.values()))} triangles; codes', codes)
    return '\n'.join(lines) + '\n'


def pssg_schema(data):
    attributes, elements, p = {}, {}, 16
    for _ in range(struct.unpack_from('>I', data, 12)[0]):
        ident, n = struct.unpack_from('>2I', data, p)
        elements[ident] = data[p+8:p+8+n].decode()
        count = struct.unpack_from('>I', data, p + 8 + n)[0]
        p += 12 + n
        for _ in range(count):
            ident, n = struct.unpack_from('>2I', data, p)
            attributes[ident] = data[p+8:p+8+n].decode()
            p += 8 + n
    return elements, attributes, p


class Pssg:
    """A PSSG file as nested nodes `[element, {attribute: bytes}, children or data]`.

    Only the elements in `OPEN` are taken apart; every other node's content stays raw.
    """
    OPEN = {'PSSGDATABASE', 'LIBRARY', 'SHADERINSTANCE', 'TEXTURE', 'TEXTUREIMAGEBLOCK',
            'ROOTNODE', 'NODE', 'BUNDLENODE', 'RENDERNODE', 'LODVISIBLERENDERNODE',
            'LODRENDERINSTANCES', 'LODRENDERINSTANCELIST', 'SHADERGROUP', 'DATABLOCK', 'SEGMENTSET',
            'RENDERDATASOURCE', 'RENDERSTREAMINSTANCE', 'SKINNODE', 'JOINTNODE'}

    def __init__(self, data):
        self.head, (self.elements, self.attributes, at) = data, pssg_schema(data)
        self.head = data[:at]
        self.root = self.node(data, at)[0]

    def node(self, data, at):
        element, size, head = struct.unpack_from('>3I', data, at)
        q, attributes = at + 12, {}
        while q < at + 12 + head:
            a, n = struct.unpack_from('>2I', data, q)
            attributes[self.attributes[a]] = data[q+8:q+8+n]
            q += 8 + n
        end, name = at + 8 + size, self.elements[element]
        if name not in self.OPEN:
            return [name, attributes, data[q:end]], end
        children = []
        while q < end:
            child, q = self.node(data, q)
            children.append(child)
        return [name, attributes, children], end

    def write(self):
        elements = {v: k for k, v in self.elements.items()}
        attributes = {v: k for k, v in self.attributes.items()}

        def node(n):
            name, texts, body = n
            head = b''.join(struct.pack('>2I', attributes[k], len(v)) + v for k, v in texts.items())
            body = b''.join(map(node, body)) if isinstance(body, list) else body
            return struct.pack('>3I', elements[name], 4 + len(head) + len(body), len(head)) + head + body
        out = self.head + node(self.root)
        return out[:4] + struct.pack('>I', len(out) - 8) + out[8:]


NUMBERS = {'float': (1, 4), 'float2': (2, 4), 'float3': (3, 4), 'float4': (4, 4), 'half2': (2, 2), 'half4': (4, 2)}
ENDLESS = {4: re.compile(rb'[\x7f\xff](?=[\x80-\xff])'), 2: re.compile(rb'[\x7c-\x7f\xfc-\xff]')}


def finite(data, name):
    """A PSSG file whose vertices hold only real numbers: DRIG refuses a track with any other."""
    tree, count = Pssg(data), 0
    for block in (n for library in tree.root[2] for n in library[2] if n[0] == 'DATABLOCK'):
        body, changes = next(c for c in block[2] if c[0] == 'DATABLOCKDATA'), []
        for stream in (c for c in block[2] if c[0] == 'DATABLOCKSTREAM'):
            amount, size = NUMBERS.get(stream[1]['dataType'][4:].decode(), (0, 4))
            first, stride = (struct.unpack('>I', stream[1][k])[0] for k in ('offset', 'stride'))
            if amount:
                changes += [(m.start(), size) for m in re.finditer(ENDLESS[size], body[2])
                            if (m.start() - first) % stride in range(0, amount*size, size)]
        if changes:
            fixed = bytearray(body[2])
            for at, size in changes:
                fixed[at:at + size] = bytes(size)
            body[2] = bytes(fixed)
            count += len(changes)
    if not count:
        return data
    print(f'{name}: {count} vertex numbers without a value set to 0')
    return tree.write()


def draws(node):
    return node[0] == 'RENDERSTREAMINSTANCE' or isinstance(node[2], list) and any(map(draws, node[2]))


def pssg_text(value):
    return struct.pack('>I', len(value)) + value.encode()


def sponsors(objects, bank, folder):
    """Give the advertising boards pictures of their own.

    Autosport picks a sponsor file per race for `sponsor_pack_a` to `_e`; here each pack gets one
    of them for good, copied into the track's texture bank.
    """
    objects, bank = Pssg(objects), Pssg(bank)
    used = set()
    for library in objects.root[2]:
        for shader in library[2]:
            for item in shader[2] if shader[0] == 'SHADERINSTANCE' else []:
                name = item[1].get('texture', b'')[4:].decode()
                if '|' in name:
                    pack, picture = name.split('|')[0].removesuffix('.pssg'), name.split('#')[1]
                    used.add((pack, picture))
                    item[1]['texture'] = pssg_text(f'objectstextures.pssg#{pack}_{picture}')
    # DRIG asks a main picture of every object draw: light volumes and animated screens have none.
    items = [x for library in objects.root[2] for x in library[2]]
    pictured = {'#' + g[1]['id'][4:].decode(): [struct.pack('>I', i) for i, d in enumerate(
        d for d in g[2] if d[0] == 'SHADERINPUTDEFINITION') if d[1]['name'][4:] == b'TDiffuseAlphaMap']
        for g in items if g[0] == 'SHADERGROUP'}
    glows = {'#' + x[1]['id'][4:].decode() for x in items if x[0] == 'SHADERINSTANCE' and not any(
        i[1]['parameterID'] in pictured[x[1]['shaderGroup'][4:].decode()] and 'texture' in i[1] for i in x[2])}
    # Sun rays, fog cards and lamp glows add light in Autosport; DRIG would draw them as solid dark shapes.
    glows |= {'#' + x[1]['id'][4:].decode() for x in items if x[0] == 'SHADERINSTANCE'
              and re.search(b'Light_Shafts|billboard_glow', x[1]['shaderGroup'])}

    def without(node):
        if isinstance(node[2], list):
            node[2] = [c for c in node[2]
                       if c[0] != 'RENDERSTREAMINSTANCE' or c[1]['shader'][4:].decode() not in glows]
            for child in node[2]:
                without(child)
    without(objects.root)
    library = next(x for x in bank.root[2] if any(t[0] == 'TEXTURE' for t in x[2]))
    # DRIG reads block-compressed and ui8x4 pictures only.
    dropped = [t[1]['id'][4:].decode() for t in library[2]
               if t[1]['texelFormat'][4:] not in (b'dxt1', b'dxt3', b'dxt5', b'ui8x4')]
    library[2] = [t for t in library[2] if t[1]['id'][4:].decode() not in dropped]
    files = sorted(folder.glob('sponsor_*.pssg'), key=lambda f: (not f.name.startswith('sponsor_autosport'), f.name))
    for pack in sorted({p for p, _ in used}):
        wanted = {picture for p, picture in used if p == pack}
        for file in list(files):
            pictures = {t[1]['id'][4:].decode(): t for x in Pssg(unpacked(file)).root[2] for t in x[2] if t[0] == 'TEXTURE'}
            if wanted <= set(pictures):
                files.remove(file)
                break
        else:
            raise SystemExit(f'no sponsor file has {wanted}')
        for picture in sorted(wanted):
            texture = pictures[picture]
            texture[1]['id'] = pssg_text(f'{pack}_{picture}')
            library[2].append(texture)
        print(f'sponsors: {pack} shows {file.stem}')
    print('pictures in a format DRIG does not read, left out:', dropped)
    return objects.write(), bank.write()


GRID_MIRROR = 0.034


def mirror(texture):
    """How much of the sky a highlight picture reflects: DRIG takes its green above one half."""
    form, raw = texture[1]['texelFormat'][4:], texture[2][0][2][0][2]
    if form not in (b'dxt1', b'dxt3', b'dxt5'):
        return 0
    start, size = (0, 8) if form == b'dxt1' else (8, 16)
    blocks = struct.unpack('>I', texture[1]['width'])[0] * struct.unpack('>I', texture[1]['height'])[0] // 16
    ends = [struct.unpack_from('<2H', raw, i*size + start) for i in range(0, blocks, max(1, blocks // 400))]
    return statistics.fmean(max(0, ((a >> 5 & 63) + (b >> 5 & 63))/126 - .5) for a, b in ends)


def lit(data, like, bank):
    """`objects.pssg` with GRID's `object_simple.fx` in place of Autosport's object shaders.

    DRIG lights an object as GRID does only when it knows the shader by name; the others get a
    general material that is much brighter. Flags, light volumes and glows have shaders of their own.
    A baked shade map stays, on the second coordinate set as in GRID. Only Autosport's `Ref` shaders
    reflect the sky, though every material has a colour for it, and their windows are up to three
    times as shiny as those of GRID's cities (`GRID_MIRROR`), so their reflection is lowered.
    """
    tree, grid = Pssg(data), Pssg(like)

    def nodes(p, kind):
        return [n for library in p.root[2] for n in library[2] if n[0] == kind]

    def name(node, key='id'):
        return node[1][key][4:].decode()

    def inputs(group):
        return [name(d, 'name') for d in group[2] if d[0] == 'SHADERINPUTDEFINITION']
    plain = 'object_simple.fx'
    shader = next((g for g in nodes(grid, 'SHADERGROUP') if name(g) == plain), None)
    if shader is None:
        raise SystemExit(f'the filler track has no {plain} material to copy')
    example = next(i for i in nodes(grid, 'SHADERINSTANCE') if name(i, 'shaderGroup') == '#' + plain)
    groups, slots = {name(g): inputs(g) for g in nodes(tree, 'SHADERGROUP')}, inputs(shader)
    if plain not in groups:
        next(l for l in tree.root[2] if any(n[0] == 'SHADERGROUP' for n in l[2]))[2].append(shader)
    pictures, mirrors, count = {name(t): t for t in nodes(Pssg(bank), 'TEXTURE')}, {}, Counter()
    for instance in nodes(tree, 'SHADERINSTANCE'):
        group = name(instance, 'shaderGroup')[1:]
        if group == plain or not {'TDiffuseAlphaMap', 'TSpecularMap'} <= set(groups[group]):
            continue
        items, reflects = [], 0
        for item in instance[2]:
            if groups[group][struct.unpack('>I', item[1]['parameterID'])[0]] == 'TSpecularMap' and re.search('Ref(?!l)', group):
                picture = name(item, 'texture').split('#')[-1]
                if picture in pictures and picture not in mirrors:
                    mirrors[picture] = mirror(pictures[picture])
                reflects = min(1, GRID_MIRROR / (mirrors.get(picture) or GRID_MIRROR))
        for item in instance[2]:
            key = groups[group][struct.unpack('>I', item[1]['parameterID'])[0]]
            if key == 'EnvironmentColour':
                item[2] = struct.pack('>3f', *(c * reflects for c in struct.unpack('>3f', item[2])))
            shade = key in ('TDiffuseAlphaMap', 'TSpecularMap', 'TOcclusionMap')
            if key == 'EnvironmentColour' or shade and name(item, 'texture').split('#')[-1] in pictures:
                items.append([item[0], {**item[1], 'parameterID': struct.pack('>I', slots.index(key))}, item[2]])
        instance[1] = {**example[1], 'id': instance[1]['id'], 'parameterSavedCount': struct.pack('>I', len(items))}
        instance[2] = items
        count[group] += 1
    print(f'objects lit as in GRID: {sum(count.values())} materials of {len(count)} shaders')
    return tree.write()


def joined(paths):
    """The track's object library with the layout's own in one file, and the layout's new node names.

    GRID has one library. Names that both files use get a suffix in the second; shader groups are
    shared, because DRIG knows them by name.
    """
    trees = [t for t in (Pssg(unpacked(p)) for p in paths if p.is_file()) if t.root[2]]

    def walk(node):
        yield node
        for child in node[2] if isinstance(node[2], list) else []:
            yield from walk(child)
    base, renamed = trees[0], {}
    for extra in trees[1:]:
        used = {n[1]['id'][4:] for n in walk(base.root) if 'id' in n[1]}
        groups = {n[1]['id'][4:]: n for n in walk(base.root) if n[0] == 'SHADERGROUP'}
        for library in extra.root[2]:
            for node in list(library[2]) if library[1].get('type', b'')[4:] == b'SHADERGROUP' else []:
                same = groups.get(node[1]['id'][4:])
                if same:
                    if [d[1] for d in same[2]] != [d[1] for d in node[2]]:
                        raise SystemExit(f"two versions of the shader {node[1]['id'][4:].decode()}")
                    library[2].remove(node)
        renamed = {n[1]['id'][4:]: n[1]['id'][4:] + b'~route' for n in walk(extra.root) if n[1].get('id', b'')[4:] in used - groups.keys()}
        for node in walk(extra.root):
            for key, value in node[1].items():
                text = value[4:]
                if key == 'id' and text in renamed:
                    node[1][key] = pssg_text(renamed[text].decode())
                elif text[:1] == b'#' and text[1:] in renamed:
                    node[1][key] = pssg_text('#' + renamed[text[1:]].decode())
        for library in extra.root[2]:
            ours = next((x for x in base.root[2] if x[1].get('type') == library[1].get('type')), None)
            if ours:
                ours[2] += library[2]
            elif library[2]:
                base.root[2].append(library)
    for node in walk(base.root):
        if node[1].get('texture', b'')[4:].startswith(b'route_objectstextures.pssg#'):
            node[1]['texture'] = pssg_text(node[1]['texture'][10:].decode())
    return base.write(), {a.decode(): b.decode() for a, b in renamed.items()}


def grid_slots(data):
    """Rename the start slots to GRID's `slot_10`: Autosport has `slot_010`, and `slot_010_r02` in the cities."""
    tree, seen = Pssg(data), set()

    def rename(node):
        found = re.fullmatch(rb'slot_(\d+)(_r\d+)?', node[1].get('id', b'')[4:])
        if found:
            name = f'slot_{int(found[1]):02}'
            if name in seen:
                raise SystemExit(f'two start slots are called {name}')
            seen.add(name)
            node[1]['id'] = pssg_text(name)
        for child in node[2] if isinstance(node[2], list) else []:
            rename(child)
    rename(tree.root)
    print('start slots:', len(seen))
    return tree.write()


DRIFTERS, ROW = 8, 8.


def drift_slots(data, course):
    """`grids.pssg` of a drift circuit with a start slot for each of GRID's eight cars.

    Autosport starts two there. The others stand behind them in rows of two, `ROW` metres apart,
    each at its leader's distance from the middle of the track and turned with it.
    """
    tree, found = Pssg(data), {}

    def walk(node):
        for child in node[2] if isinstance(node[2], list) else []:
            slot = re.fullmatch(rb'slot_(\d\d)', child[1].get('id', b'')[4:])
            if slot:
                found[int(slot[1])] = node, child
            walk(child)
    walk(tree.root)
    first = sorted(found)
    if len(first) >= DRIFTERS:
        return data
    if first != list(range(len(first))) or not first:
        raise SystemExit(f'cannot add start slots to {first}')
    ends = list(zip(course, course[1:] + course[:1]))
    lengths = [math.dist(a[::2], b[::2]) for a, b in ends]

    def at(distance):
        """The middle of the track there, and the direction of the lap."""
        distance %= sum(lengths)
        for (a, b), length in zip(ends, lengths):
            if distance <= length and length:
                t = distance / length
                return [x + (y - x)*t for x, y in zip(a, b)], math.atan2(b[2] - a[2], b[0] - a[0])
            distance -= length
        raise SystemExit('the course has no length')

    def whereabouts(x, z):
        best, before = (math.inf, 0), 0
        for (a, b), length in zip(ends, lengths):
            if length:
                t = min(1, max(0, ((x - a[0])*(b[0] - a[0]) + (z - a[2])*(b[2] - a[2])) / length**2))
                best = min(best, (math.hypot(a[0] + (b[0] - a[0])*t - x, a[2] + (b[2] - a[2])*t - z), before + t*length))
            before += length
        return best[1]
    for number in range(len(first), DRIFTERS):
        parent, leader = found[number % len(first)]
        origin = struct.unpack('>16f', next(c for c in parent[2] if c[0] == 'TRANSFORM')[2])
        if any(abs(v - (i % 5 == 0)) > 1e-4 for i, v in enumerate(origin[:12])):
            raise SystemExit('the start grid is turned, which is not supported')
        copy_ = copy.deepcopy(leader)
        copy_[1]['id'] = pssg_text(f'slot_{number:02}')
        shape = next(c for c in copy_[2] if c[0] == 'TRANSFORM')
        m = list(struct.unpack('>16f', shape[2]))
        x, y, z = (m[12 + i] + origin[12 + i] for i in range(3))
        here = whereabouts(x, z)
        (ax, ay, az), old = at(here)
        (bx, by, bz), new = at(here - ROW*(number // len(first)))
        c, d = math.cos(new - old), math.sin(new - old)

        def turned(u, w):
            return u*c - w*d, u*d + w*c
        for row in (0, 4, 8):
            m[row], m[row + 2] = turned(m[row], m[row + 2])
        dx, dz = turned(x - ax, z - az)
        m[12:15] = bx + dx - origin[12], by + y - ay - origin[13], bz + dz - origin[14]
        shape[2] = struct.pack('>16f', *m)
        parent[2].append(copy_)
    print(f'start slots: {DRIFTERS - len(first)} added behind the {len(first)} of the drift circuit')
    return tree.write()


def drawn(library):
    """The names of every node of an object library with something to draw in it."""
    names = set()

    def walk(node):
        if isinstance(node[2], list) and draws(node):
            names.add(node[1].get('id', b'')[4:])
            for child in node[2]:
                walk(child)
    walk(Pssg(library).root)
    return names


def placements(data, trees, library, skip=()):
    """`ornaments.bin` or `trees.bin`: Autosport's single instance list to GRID's list per prototype.

    Layouts: EgoEngineModding/Ego-Engine-Modding, `ornaments.bt` and `trees.bt`. Night-only
    instances, and prototypes without a drawing in the object library, are left out.
    """
    library = drawn(library)
    def word(at):
        return struct.unpack_from('<I', data, at)[0]

    def text(at):
        return None if at in (0, 0xffffffff) else data[at:data.index(0, at)]
    base = word(4)
    if word(0) != 0 or word(8) != 1:
        raise SystemExit('unsupported placement layout')
    refs, size = word(base + 36), 40 if trees else 48
    count, instances, stored = word(base + 40), word(base + 44), word(base + 48)
    stride, tod = (80, 76) if trees else (120, 84)
    if instances != refs + size*count or instances + stride*stored > len(data):
        raise SystemExit('unsupported placement layout')
    placed = {word(refs + size*i + 4): [] for i in range(count)}
    night = 0
    for i in range(stored):
        at = instances + stride*i
        if text(word(at + tod)) == b'night;':
            night += 1
            continue
        placed[word(at)].append(data[at+8:at+60] + (b'' if trees else bytes(4)))
    names = {word(refs + size*i + 4): (text(word(refs + size*i)), data[refs+size*i+8:refs+size*i+32]) for i in range(count)}
    absent = [n.decode() for k, (n, _) in names.items() if placed[k] and n + b' Root' not in library]
    keep = [k for k, (n, _) in names.items() if placed[k] and n + b' Root' in library and n.decode() not in skip]
    header, record = (36, 48) if trees else (40, 52)
    at = header + record*len(keep)
    strings = at + sum(len(b) for k in keep for b in placed[k])
    heads, body, blob, first = b'', b'', b'', 0
    for k in keep:
        name, bounds = names[k]
        n = len(placed[k])
        heads += struct.pack('<I', strings + len(blob)) + bounds + struct.pack('<4I', n, first, at + len(body), n)
        heads += bytes(4) if trees else struct.pack('<2I', 0xffffffff, 0)
        body += b''.join(placed[k])
        blob += name + b'\0'
        first += n
    print(f"{'trees' if trees else 'ornaments'}: {len(keep)} kinds, {first} placed, {night} night-only left out, not in the library: {absent}")
    head = b'' if trees else bytes(4)
    return (head + data[base:base+24] + struct.pack('<3I', first, header, len(keep)) + heads + body + blob,
            [names[k][0].decode() for k in keep])


def shine(texture):
    """The mean alpha (0 to 255) of a DXT5 picture, which holds the strength of its highlight."""
    if texture[1]['texelFormat'][4:] != b'dxt5':
        return 0
    block = next(c for c in texture[2] if c[0] == 'TEXTUREIMAGEBLOCK')
    data = next(c for c in block[2] if c[0] == 'TEXTUREIMAGEBLOCKDATA')[2]
    blocks = max(1, struct.unpack('>I', texture[1]['width'])[0] // 4 * (struct.unpack('>I', texture[1]['height'])[0] // 4))
    ends = [data[16*i] + data[16*i+1] for i in range(0, blocks, max(1, blocks // 4000))]
    return sum(ends) / len(ends) / 2


GRID_SHINE = 20  # GRID's own road pictures: 16 to 27 on Donington and Washington


SEAT = 11.76/16  # a stand entry `gr_fin_16` is one picture of 16 seats, 11.76 m wide (anims/crowdDefs.xml)
FULLEST = 30000  # the largest crowd of a GRID route has 29,945 people


def crowd(data, share, strips):
    """`crowd_standing.bin` from Autosport's `crowd_standing2.bin`: the same grid, 8 bytes less per person.

    Autosport has more kinds of spectators than GRID, so they join GRID's men and women. An entry
    `gr_fin_N` of its grandstands is a picture of N seats in a row, which become N people of GRID's
    grandstand crowd; above `FULLEST` people some seats, picked at random, stay empty. Marshals, photographers and cameramen (`pre-race_`,
    `m_cameraman_`) are left out, and so is anyone
    on the road, given as `strips`. `share` (0 to 1) thins the rest evenly.
    """
    def words(at, n):
        return struct.unpack_from(f'<{n}I', data, at)
    types, cells = words(8, 1)[0], words(36, 1)[0]
    groups, total, heads, moving = words(types, 4)
    if words(0, 2) != (12, 36) or moving or types != 48 + 40*cells:
        raise SystemExit('unsupported crowd layout')
    west, south, wide, deep, columns = struct.unpack_from('<4fI', data, 12)
    near = {}
    for strip in strips:
        xs, zs = zip(*strip)
        for i in range(int(min(xs) // 16), int(max(xs) // 16) + 1):
            for j in range(int(min(zs) // 16), int(max(zs) // 16) + 1):
                near.setdefault((i, j), []).append(strip)
    slots = {words(48 + 40*cell + 4, 1)[0]: cell for cell in range(cells)}
    names = [(data[n:data.index(0, n)].decode(), count) for n, count in (words(heads + 16*i, 2) for i in range(groups))]
    seats = sum(int(n[7:])*count for n, count in names if n.startswith('gr_fin_'))
    others = sum(count for n, count in names if re.match('[mf]_(cr|anim|static)', n))
    filled = min(max((FULLEST - others)/max(seats, 1), 0), 1)
    chance = random.Random(0)  # the same people every time
    empty, boxes = 0, {}
    out, seen, on_road, on_edge, order, left_out = {}, Counter(), 0, 0, 0, Counter()
    for name_at, count, at, _ in (words(heads + 16*i, 4) for i in range(groups)):
        name = data[name_at:data.index(0, name_at)].decode()
        found = re.fullmatch(r'([mf])_(cr_le|cr|anim_static_\d+|static_var_\w+)', name)
        if name.startswith('gr_fin_'):
            kinds = 'm_gr', 'f_gr'
        elif found:
            kinds = (f"{found[1]}_{'cr_le' if found[2] == 'cr_le' else 'cr'}",)
        else:
            left_out[name] += count
            continue
        for person in (data[at + 36*i:at + 36*i + 28] for i in range(count)):
            along, side, x, y, z, _, cell = struct.unpack('<6fI', person)
            if any(on_strip(x, z, strip) for strip in near.get((x // 16, z // 16), ())):
                on_road += 1
                continue
            if name.startswith('gr_fin_'):
                for seat in range(int(name[7:])):
                    if chance.random() >= filled*share:
                        empty += 1
                        continue
                    step = (seat - (int(name[7:]) - 1)/2)*SEAT
                    px, pz = f32(x + along*step), f32(z + side*step)
                    home = slots.get(math.floor((pz-south)/deep)*columns + math.floor((px-west)/wide))
                    if home is None:
                        on_edge += 1
                        continue
                    turn = math.atan2(side, along) + chance.uniform(-.8, .8)  # GRID's people look about as much
                    out.setdefault(kinds[chance.random() < .5], []).append(struct.pack(
                        '<6fI', math.cos(turn), math.sin(turn), px, y, pz, chance.uniform(0, 10), home))
                    seen[home] += 1
                    low, high = boxes.setdefault(home, ([math.inf]*3, [-math.inf]*3))
                    low[:], high[:] = map(min, low, (px, y, pz)), map(max, high, (px, y, pz))
                continue
            order += 1
            if int(order * share) == int((order - 1) * share):
                continue
            if math.floor((z-south)/deep)*columns + math.floor((x-west)/wide) != words(48 + 40*cell + 4, 1)[0]:
                on_edge += 1  # rounded over the border of their grid cell, which DRIG refuses
                continue
            out.setdefault(kinds[order % len(kinds)], []).append(person)
            seen[cell] += 1
    kept = sum(map(len, out.values()))
    print(f'crowd: {kept} people, {seats} seats in the stands of which {empty} empty, {on_road} on the road and {on_edge} on a cell border left out, kinds left out: {dict(left_out)}')
    if not kept:
        return None
    result = bytearray(data[:types])
    for cell in range(cells):
        struct.pack_into('<2I', result, 48 + 40*cell + 8, seen[cell], 0)
        if cell in boxes:  # the cell's box must hold the new seats too
            at, (low, high) = 48 + 40*cell + 16, boxes[cell]
            box = struct.unpack_from('<6f', result, at)
            struct.pack_into('<6f', result, at, *map(min, box[:3], low), *map(max, box[3:], high))
    first = types + 24
    body = first + 16*len(out)
    strings, descriptors, names = body + 28*kept, b'', b''
    for name, people in out.items():
        descriptors += struct.pack('<4I', strings + len(names), len(people), body, len(people))
        names += name.encode() + b'\0'
        body += 28*len(people)
    result += struct.pack('<6I', len(out), kept, first, 0, first, len(out)) + descriptors
    return bytes(result) + b''.join(b''.join(people) for people in out.values()) + names


def shades(bank, source):
    """`tracksplit.pssg` with the layout's baked light (`terrain_lm_day.pssg`) as GRID's ground shade.

    Autosport's file holds a placeholder for each map. The colour of the real one is the light from
    the sky and the surroundings, which becomes the alpha GRID darkens the ground with: 1 in the
    open, less under bridges. Its own alpha, the shadow of Autosport's sun, is left out: DRIG's
    sun stands elsewhere and casts its own.
    """
    file = source/'terrain_lm_day.pssg'
    if not file.is_file():
        return bank
    maps = {}
    for library in Pssg(unpacked(file)).root[2]:
        for texture in library[2] if isinstance(library[2], list) else []:
            name, light = re.subn(r'_LM_r\d+_day', '_LM', texture[1]['id'][4:].decode())
            if texture[0] == 'TEXTURE' and light and texture[1]['texelFormat'][4:] == b'dxt5':
                maps[name] = texture
    if not maps:
        return bank

    def blocks(texture):
        return next(d for image in texture[2] if isinstance(image[2], list) for d in image[2] if d[0] == 'TEXTUREIMAGEBLOCKDATA')
    lit = Counter()
    for texture in maps.values():
        for a, b, one, _ in struct.iter_unpack('<BB6xH2xI', blocks(texture)[2]):
            if a > 250 and b > 250 or a == b == 255:
                lit[one >> 5 & 63] += 1
    seen, clear = 0, 63
    for value in sorted(lit):  # the light on open, sunlit ground
        seen += lit[value]
        if seen * 2 >= sum(lit.values()):
            clear = value
            break
    # Four colours of a block, one of them per pixel, to GRID's eight steps of alpha.
    steps = [[sum(step[four >> 2*k & 3] << 3*k for k in range(4)) for four in range(256)] for step in ((0, 1, 3, 6), (1, 0, 6, 3))]
    for texture in maps.values():
        out = bytearray()
        for one, two, pick in struct.iter_unpack('<8xHHI', blocks(texture)[2]):
            high, low = (min(255, (c >> 5 & 63) * 255 // clear) for c in (one, two))
            step = steps[high < low]
            alpha = 0 if high == low else sum(step[pick >> 8*k & 255] << 12*k for k in range(4))
            out += bytes((max(high, low), min(high, low))) + alpha.to_bytes(6, 'little') + b'\x10\x84\x10\x84\0\0\0\0'
        blocks(texture)[2] = bytes(out)
    tree, found = Pssg(bank), 0
    for library in tree.root[2]:
        for i, node in enumerate(library[2]):
            name = node[1].get('id', b'')[4:].decode() if node[0] == 'TEXTURE' else None
            if name in maps:
                maps[name][1]['id'] = node[1]['id']
                library[2][i] = maps[name]
                found += 1
    print(f'ground shade: {found} maps, open ground at {clear / 63:.2f}')
    return tree.write()


def ground(data, like, bank):
    """`tracksplit.pssg` or `routesplit.pssg` (its pictures are in `bank`) drawn with GRID's own ground shaders.

    Autosport's `terrain_*` materials blend up to three pictures: the infield ones tiled by world
    position (metres per tile in `MapNUVScaleAndOffset`), the road ones by the first coordinate set
    times that scale. The last set is the section's own map. GRID's `track_surface_simple` blends
    two pictures on one coordinate set, by vertex red, so the tiling goes into the vertices.
    Markings become GRID decals. The baked shade of a section comes from `shades`; its colour map,
    the third layer and blend masks are not carried over. Autosport's pictures hold two
    to four times GRID's highlight, so the strength is lowered by the same factor.
    """
    tree, grid = Pssg(data), Pssg(like)

    def nodes(p, kind):
        return [n for library in p.root[2] for n in library[2] if n[0] == kind]

    def name(node, key='id'):
        return node[1][key][4:].decode()
    groups = {name(g): [name(d, 'name') for d in g[2] if d[0] == 'SHADERINPUTDEFINITION'] for g in nodes(tree, 'SHADERGROUP')}
    models = {}
    for group in ('track_surface_simple.fx', 'decal.fx'):
        shader = next((g for g in nodes(grid, 'SHADERGROUP') if name(g) == group), None)
        if shader is None:
            raise SystemExit(f'the filler track has no {group} material to copy')
        next(l for l in tree.root[2] if any(n[0] == 'SHADERGROUP' for n in l[2]))[2].append(shader)
        example = next(i for i in nodes(grid, 'SHADERINSTANCE') if name(i, 'shaderGroup') == '#' + group)
        models[group] = example, [name(d, 'name') for d in shader[2] if d[0] == 'SHADERINPUTDEFINITION']
    # The far copies of each section: DRIG draws every level it finds.

    def nearest(node):
        if isinstance(node[2], list):
            node[2] = [c for c in node[2] if not (c[0] in ('NODE', 'RENDERNODE') and re.match('LOW(BATCH)?_', name(c)))]
            for child in node[2]:
                nearest(child)
    nearest(tree.root)
    textures = nodes(Pssg(bank), 'TEXTURE')
    shines = {name(t): shine(t) for t in textures}
    shaded = {name(t) for t in textures if struct.unpack('>I', t[1]['width'])[0] > 4}
    kinds = {}
    for shader in nodes(tree, 'SHADERINSTANCE'):
        group = name(shader, 'shaderGroup')[1:]
        inputs = {}
        for item in shader[2]:
            key = groups[group][struct.unpack('>I', item[1]['parameterID'])[0]]
            inputs[key] = name(item, 'texture') if 'texture' in item[1] else struct.unpack(f'>{len(item[2])//4}f', item[2])
        layers = [(inputs[f'TDiffuseSpecMap{n}'], inputs[f'Map{n}UVScaleAndOffset'][:2])
                  for n in (1, 2, 3) if f'TDiffuseSpecMap{n}' in inputs]
        if group.startswith('decal'):
            kind, pictures = 'marking', {'TDiffuseAlphaMap': inputs['TDiffuseAlphaMap']}
            pictures.update({k: inputs[k] for k in ('TSpecularMap', 'TNormalMap') if k in inputs})
        elif group.startswith('terrain_infield') and layers:
            # A feathered one lays its first picture over the last by vertex red; it is the only ground there.
            kind = 'feathered' if 'feather' in group else 'infield'
            low, high = (layers[-1], layers[0]) if kind == 'feathered' else (layers[0], layers[-1])
            pictures = {'TDiffuseAlphaMap': low[0], 'TDiffuseAlphaMap2': high[0]}
        elif group.startswith('terrain') and layers:
            # A second layer that is the skid marks, or tiled by the world, cannot share the coordinates.
            two = 'edge' not in group and len(layers) > 1 and 'TBlendMap2' not in inputs and layers[0][1] == layers[1][1]
            kind, pictures = 'road', {'TDiffuseAlphaMap': layers[0][0], 'TDiffuseAlphaMap2': layers[int(two)][0]}
        else:
            continue
        shade = inputs.get('TAmbientOcclusion', '')
        if kind != 'marking' and shade.split('#')[-1] in shaded:
            pictures['TMacroColour'] = shade
        kinds['#' + name(shader)] = kind, layers[0][1] if layers else (1, 1)
        example, definitions = models['decal.fx' if kind == 'marking' else 'track_surface_simple.fx']
        shader[1] = {**example[1], 'id': shader[1]['id']}
        items = [i for i in example[2] if 'texture' not in i[1]]
        strongest = max(shines.get(picture.split('#')[1], 0) for key, picture in pictures.items() if key.startswith('TDiffuse'))
        if kind != 'marking' and strongest > GRID_SHINE:
            index = struct.pack('>I', definitions.index('SpecScale'))
            items = [[i[0], i[1], struct.pack('>f', struct.unpack('>f', i[2])[0] * GRID_SHINE / strongest)]
                     if i[1]['parameterID'] == index else i for i in items]
        for key, picture in pictures.items():
            items.append(['SHADERINPUT', {'parameterID': struct.pack('>I', definitions.index(key)),
                                          'type': pssg_text('texture'), 'texture': pssg_text(picture)}, b''])
        shader[2] = items
        shader[1]['parameterSavedCount'] = struct.pack('>I', len(items))
    used = {}

    def collect(node):
        if node[0] == 'RENDERSTREAMINSTANCE':
            for item in node[2]:
                if item[0] == 'RENDERINSTANCESOURCE':
                    used[name(item, 'source')[1:]] = name(node, 'shader')
        elif isinstance(node[2], list):
            for child in node[2]:
                collect(child)
    collect(tree.root)
    blocks = {'#' + name(b): b for b in nodes(tree, 'DATABLOCK')}
    done, count = set(), Counter()
    for source in [s for segment in nodes(tree, 'SEGMENTSET') for s in segment[2] if s[0] == 'RENDERDATASOURCE']:
        kind, scale = kinds.get(used.get(name(source)), (None, None))
        streams = [s for s in source[2] if s[0] == 'RENDERSTREAM']
        if kind is None:
            continue
        [reference] = {name(s, 'dataBlock') for s in streams}
        if reference in done:
            raise SystemExit('two ground materials share their vertices')
        done.add(reference)
        count[kind] += 1
        block = blocks[reference]
        at = {}
        for s in block[2]:
            if s[0] == 'DATABLOCKSTREAM':
                at.setdefault(name(s, 'renderType'), []).append(
                    (struct.unpack('>I', s[1]['offset'])[0], name(s, 'dataType')))
                stride = struct.unpack('>I', s[1]['stride'])[0]
        raw = next(s for s in block[2] if s[0] == 'DATABLOCKDATA')[2]
        sets = [o + extra for o, form in at['ST'] for extra in ((0, 4) if form == 'half4' else (0,))]
        [(position, _)], [(colour, _)], [(normal, form)] = at['Vertex'], at['Color'], at['Normal']
        if form != 'half4':
            raise SystemExit('unsupported ground normals')
        out = []
        for p in range(0, len(raw), stride):
            x, _, z = struct.unpack_from('>3f', raw, p + position)
            first = struct.unpack_from('>2e', raw, p + sets[0])
            if kind in ('infield', 'feathered'):
                uv = [x / (scale[0] or 1), z / (scale[1] or 1)]
            elif kind == 'road':
                uv = [first[0] * (scale[0] or 1), first[1] * (scale[1] or 1)]
            else:
                uv = list(first)
            alpha, red, green, _ = raw[p+colour:p+colour+4]
            mask = {'road': (0, red, 0, 0), 'infield': (0, green, 0, 0),
                    'feathered': (0, red, 0, 0), 'marking': (alpha, 0, 0, 0)}[kind]
            out.append((raw[p+position:p+position+12], bytes(mask), uv,
                        struct.unpack_from('>2e', raw, p + sets[-1]), raw[p+normal:p+normal+8]))
        body = b''.join(a + b + struct.pack('>4f', *uv, *own) + n for a, b, uv, own, n in out)
        layout = [('Vertex', 'float3', 0), ('Color', 'uint_color_argb', 12), ('ST', 'float2', 16), ('ST', 'float2', 24),
                  ('Normal', 'half4', 32)]
        block[2] = [['DATABLOCKSTREAM', {'renderType': pssg_text(k), 'dataType': pssg_text(f), 'offset': struct.pack('>I', o),
                                         'stride': struct.pack('>I', 40)}, b''] for k, f, o in layout] + [['DATABLOCKDATA', {}, body]]
        block[1].update(streamCount=struct.pack('>I', 5), size=struct.pack('>I', len(body)))
        fresh = []
        for i in range(5):
            attributes = dict(streams[0][1])
            if 'id' in attributes:
                attributes['id'] = pssg_text(f'{name(streams[0])}_{i}') if i else attributes['id']
            attributes['subStream'] = struct.pack('>I', i)
            fresh.append(['RENDERSTREAM', attributes, b''])
        source[2] = [s for s in source[2] if s[0] != 'RENDERSTREAM'] + fresh
        source[1]['streamCount'] = struct.pack('>I', 5)
    print('ground meshes:', dict(count))
    return tree.write()


def sunlight(ours, theirs):
    """GRID's `lighting.xml` with the place and colour of Autosport's own sun.

    The sun is weakened until level ground gets no more of its light than on the filler track: a
    high sun at the strength of GRID's low ones turned the road white.

    Both games measure the angles alike: Autosport's baked shadows of Chicago and Barcelona fall
    where GRID's reading of them says. DRIG turns the filler's sky along with the sun.

    GRID's suns are golden and its road pictures are made for them; Autosport's grey tarmac turns
    yellow. So no channel goes below `PALEST`, Barcelona's sun, whose road looks right in DRIG.
    """
    values = {}

    def walk(e):
        values.update(e.attributes)
        for child in e.children:
            walk(child)
    walk(read_binary_xml(theirs))
    own = [float(v) for v in values['backlight_sun_colour'].split()]
    colour = [max(c / max(own), least) for c, least in zip(own, PALEST)]
    text = ours.decode()
    old = re.search(r'backlight_suncolour="([^"]*)"', text)
    if not old:
        raise SystemExit('the filler track has no sun colour in its lighting.xml')
    golden, luma = [float(c) for c in old[1].split()], (.2126, .7152, .0722)
    height = float(re.search(r'param heightangle="([^"]*)"', text)[1])
    light = [sum(map(float.__mul__, luma, c)) * abs(math.sin(math.radians(h)))
             for c, h in ((golden, height), ([c * max(golden) for c in colour], float(values['heightangle'])))]
    peak = max(golden) * min(1, light[0] / light[1])
    for key, scale in (('backlight_suncolour', peak), ('specular_colour', 1)):
        text = re.sub(rf'(param {key}=")[^"]*', lambda m: m[1] + ' '.join(f'{c * scale:.5f}' for c in colour), text)
    for key in ('heightangle', 'rotationangle'):
        angle = float(values[key])
        text, count = re.subn(rf'(param (?:spec_)?{key}=")[^"]*', lambda m: f'{m[1]}{angle:.1f}', text)
        if not count:
            raise SystemExit(f'the filler track has no {key} in its lighting.xml')
    print(f"sun: {float(values['heightangle']):.0f} degrees high, turned {float(values['rotationangle']):.0f}, strength {peak:.2f} for {max(golden):.2f}")
    print('sun colour:', ' '.join(f'{c:.3f}' for c in colour))
    return text.encode()


PALEST = 1, 0.886, 0.761


def shadow_cells(data, head, radix):
    """Every cell of a shadow grid, as rows: metres above the ground that the static shadow reaches.

    The header is the origin and the cells per metre (x, z), the cells per side and the radix. Each
    node covers radix x radix blocks. A negative value is a smaller node: -1 is the first one at the
    node's own offset, -2 the next.
    """
    size, found = struct.unpack_from('<2I', data, head + 16)
    node, span = 4 + radix*radix, radix
    if found != radix or size < 2 or (len(data) - head - 24) % node:
        raise SystemExit('unsupported shadow grid')
    while span < size:
        span *= radix
    rows = [bytearray(size) for _ in range(size)]

    def fill(at, span, x, z):
        step, children = span // radix, struct.unpack_from('<I', data, at)[0]
        for i, value in enumerate(struct.unpack_from(f'<{radix*radix}b', data, at + 4)):
            left, top = x + i % radix * step, z + i // radix * step
            if left >= size or top >= size or not value:
                continue
            if value > 0:
                width = min(step, size - left)
                for row in rows[top:top + step]:
                    row[left:left + width] = bytes([value]) * width
            elif step > 1:
                fill(children + (-value - 1)*node, step, left, top)
            else:
                raise SystemExit('unsupported shadow grid: a node below the last level')
    fill(head + 24, span, 0, 0)
    return rows


def shadow_grid(data):
    """Autosport's `shadow_map_day.clm` as GRID's `route.clm`: 10 x 10 blocks per node instead of 8 x 8."""
    if data[:4] != b'\x02\0\x01\x14':
        raise SystemExit('unsupported shadow grid version')
    rows, radix, node = shadow_cells(data, 4, 8), 10, 104
    size = len(rows)
    blocks = [bytes(row) for row in rows]
    while True:  # from the cells up: a block is one value, or the 100 blocks it is made of
        above = []
        for z in range(0, len(blocks), radix):
            band = blocks[z:z + radix]
            line = []
            for x in range(0, size, radix):
                parts = [v for row in band for v in (*row[x:x + radix], *[0]*(radix - len(row[x:x + radix])))]
                parts += [0] * (radix*radix - len(parts))
                line.append(parts[0] if type(parts[0]) is int and parts.count(parts[0]) == len(parts) else parts)
            above.append(line)
        blocks, size = above, len(above)
        if size == 1:
            break
    root = blocks[0][0]
    queue, out, end = [root if type(root) is list else [root]*radix*radix], bytearray(), 24 + node
    for parts in queue:  # grows while it is read: the children of a node lie side by side
        children = [v for v in parts if type(v) is list]
        codes, number = [], 0
        for v in parts:
            number -= type(v) is list
            codes.append(number if type(v) is list else v)
        out += struct.pack('<I100b', end if children else 0, *codes)
        queue += children
        end += node * len(children)
    return data[4:20] + struct.pack('<2I', len(rows), radix) + out


CITY_SHADE = 0.55  # by eye, with the user: the shade under Chicago's elevated railway


def exposure(effects):
    """GRID's `effects.xml` for a city: DRIG brightens a dark view less.

    Its automatic exposure lifts a view to `lumMin` at least, which made whole streets in the shade
    of tall buildings and bridges as light as open ones.
    """
    lower, count = re.subn(rb'(<Param name="lumMin">\s*)([\d.]+)', lambda m: m[1] + b'%.6f' % (float(m[2]) * CITY_SHADE), effects)
    if not count:
        raise SystemExit('the filler track has no exposure limit in its effects.xml')
    return lower


def distances(data, factor, kinds, trees=False):
    """An attribute list as binary XML, its last distance (where objects vanish) times `factor`.

    Placed `kinds` that the list lacks get its median distances: DRIG's own default ends at 100 m.
    Trees also keep their full model that much longer: Autosport's flat pictures take over at 60 to
    85 m, where the change shows; GRID's own do at up to 170 m.
    """
    # Yas Marina's route_7 lacks the space between two attributes.
    root = ElementTree.fromstring(re.sub(rb'(="[^"]*")(?=\w)', rb'\1 ', data))
    listed = [e for e in root if 'lod_distance_02' in e.attrib]
    middle = {k: f'{statistics.median(float(e.get(k)) for e in listed):.2f}'
              for k in ('lod_distance_00', 'lod_distance_01', 'lod_distance_02')}
    absent = [k for k in kinds if k not in {e.get('name') for e in listed}]
    for kind in absent:
        ElementTree.SubElement(root, listed[0].tag, {'name': kind, **middle})
    print(f'view distances: {len(listed)} listed, {len(absent)} kinds take the median {[*middle.values()]}')

    farther = ('lod_distance_01', 'lod_distance_02') if trees else ('lod_distance_02',)

    def element(e):
        attributes = {k: f'{float(v) * factor:.2f}' if k in farther else v for k, v in e.attrib.items()}
        return Element(e.tag, attributes.items(), None, map(element, e))
    return write_binary_xml(element(root))


FLOATS = {'shell', 'width', 'height', 'length', 'radius'}
INTEGERS = {'phantom', 'display', 'infMass', 'startsActive', 'collisionDetection', 'allocAlt', 'index'}
# What GRID's exporter writes for every element of a kind and Autosport's leaves out.
IMPLIED = {
    'TEMPLATESHAPEBOX': {'phantom': '0', 'display': '0'}, 'TEMPLATESHAPECYLINDER': {'phantom': '0', 'display': '0'},
    'TEMPLATECONSTRAINT': {'display': '0'}, 'TEMPLATEBEHAVIOURTYPE': {'sound': 'none', 'particles': 'none'},
    'TEMPLATERIGIDBODY': {'infMass': '0'},
}


def binary_pssg(root, like):
    """Text PSSG as a binary file with the schema (and database header) of the GRID file `like`."""
    model = Pssg(like)
    known, libraries, unnamed = set(model.attributes.values()), {}, 0

    def convert(e):
        nonlocal unnamed
        texts = {**IMPLIED.get(e.tag, {}), **e.attrib}
        if 'id' not in texts and e.tag != 'TEMPLATETRANSFORM':
            texts['id'] = f'unnamedObject{unnamed}'
            unnamed += 1
        out = {}
        for k, v in texts.items():
            if k in FLOATS:
                out[k] = struct.pack('>f', float(v))
            elif k in INTEGERS:
                out[k] = struct.pack('>I', int(v))
            elif k in known:
                out[k] = pssg_text(v)
        if e.tag == 'TEMPLATETRANSFORM':
            return [e.tag, out, struct.pack('>16f', *map(float, e.text.split()))]
        return [e.tag, out, [convert(c) for c in e]]
    for e in root:
        libraries.setdefault(e.tag, []).append(convert(e))
    model.root[2] = [['LIBRARY', {'type': pssg_text(kind)}, nodes] for kind, nodes in libraries.items()]
    return model.write()


def entities(placed, types, drawable, properties, like_placed, like_types, names, cloth, layouts):
    """`objects.ens` and `objecttypes.pssg` from their text forms, and the pose of the flags in `cloth`.

    `drawable` is the object library: placements of a template that draws from another one are left
    out; `names` are the new names of the layout's own drawings. `properties` is GRID's physics
    parameter file: names it lacks take the kind's default.
    """
    placed, types = (ElementTree.fromstring(x)[0] for x in (placed, types))
    shared_flags(types, layouts)
    renamed = {}
    for e in types.iter():
        if e.tag == 'TEMPLATESHAPECONE':  # GRID has no cones: a cylinder of the same volume
            e.tag = 'TEMPLATESHAPECYLINDER'
            e.set('height', e.get('fullHeight'))
            e.set('radius', str(float(e.get('baseRadius')) / 3 ** .5))
        for k, v in e.attrib.items():
            name = v.removeprefix('physparams.xml#')
            if name != v and f'"{name}"'.encode() not in properties:
                default = next(d for p, d in DEFAULT_PROPERTIES if name.startswith(p))
                renamed[name] = default
                e.set(k, 'physparams.xml#' + default)
    library = {e.get('id'): e for e in types.iter() if e.get('id')}

    for e in types.iter():
        for k, v in e.attrib.items():
            file, _, node = v.partition('#')
            if file == 'route_objects.pssg':
                e.set(k, 'objects.pssg#' + names.get(node, node))

    def draws_here(template):
        nodes = [library[t.get('uri')[1:]].get('uri').split('#')[1] for t in template.iter('TEMPLATETRANSFORMABLE')]
        return all(pssg_text(n) in drawable for n in nodes)  # barriers have a node but no drawing
    good = {e.get('id') for e in types if e.tag == 'TEMPLATEENTITY' and draws_here(e)}
    references, dropped = {}, set()
    for e in list(placed):
        if e.tag == 'TEMPLATEENTITYREFERENCE':
            name = e.get('uri').split('#')[1]
            e.set('uri', 'objecttypes.pssg#' + name)
            references['#' + e.get('id')] = name
    for e in list(placed):
        name = references.get(e.get('uri')) or e.get('uri').split('#')[1]
        if name not in good:
            dropped.add(name)
            placed.remove(e)
            continue
        for link in e.findall('TEMPLATEENTITYLINK'):
            e.remove(link)
    kept = Counter(e.tag for e in placed)
    print(f"entities: {kept['TEMPLATEENTITYINSTANCE']} props, {kept['TEMPLATEBASICENTITYINSTANCE']} solid ornaments; "
          f'left out: {sorted(dropped)}; physics names replaced: {renamed}')
    hung = flags(placed, types, references, cloth, drawable)
    return binary_pssg(placed, like_placed), binary_pssg(types, like_types), hung


def shared_flags(types, layouts):
    """Point the flags of the track's own library at the shapes that the track's first layout names.

    `cloth.xml` numbers them for that layout; the other layouts' files keep numbers of their own
    export, which lead to shapes of other flags.
    """
    own = {p.get('id'): p for p in types.iter('TEMPLATECLOTHTYPEPOOL')}
    waiting = {(kind.get('id'), i): own[part.get('uri')[1:]] for kind in types
               for i, part in enumerate(kind.findall('TEMPLATECLOTH'))}
    waiting = {k: p for k, p in waiting.items() if p.get('data').startswith('objects.pssg#')}
    for path in layouts:
        if not waiting:
            break
        other = ElementTree.fromstring(unpacked(path))[0]
        pools = {p.get('id'): p for p in other.iter('TEMPLATECLOTHTYPEPOOL')}
        for kind in other:
            for i, part in enumerate(kind.findall('TEMPLATECLOTH')):
                theirs, ours = pools[part.get('uri')[1:]], waiting.get((kind.get('id'), i))
                if ours is not None and all(ours.get(k).split('!')[0] == theirs.get(k).split('!')[0] for k in ('shaderfront', 'shaderback')):
                    ours.set('data', theirs.get('data'))
                    del waiting[kind.get('id'), i]


def cross(a, b):
    return [a[1]*b[2] - a[2]*b[1], a[2]*b[0] - a[0]*b[2], a[0]*b[1] - a[1]*b[0]]


def unit(v):
    length = math.hypot(*v)
    return [x/length for x in v]


def flags(placed, types, references, cloth, objects):
    """`clothFile.bin`: the pose in which every placed flag starts, which Autosport works out itself.

    A flag's model lies around its own centre; the points on the pole that hold it are named in
    both. The model is turned and moved so that they meet, and the wind does the rest.
    """
    def key(name):
        stem = name.rstrip('0123456789')
        return stem, int(name[len(stem):])

    def frame(points, side):
        """Along the pole points, across them towards `side`, and the direction the flag faces."""
        along = unit([b - a for a, b in zip(*points)])
        lean = sum(a*b for a, b in zip(along, side))
        across = unit([b - lean*a for a, b in zip(along, side)])
        return along, across, cross(along, across)
    shapes = {c.get('ID'): c for c in cloth}
    tree = Pssg(objects)
    items = {n[1]['id'][4:].decode(): n for library in tree.root[2] for n in library[2] if 'id' in n[1]}
    pools = {'#' + p.get('id'): p for p in types.iter('TEMPLATECLOTHTYPEPOOL')}
    kinds = {}
    for kind in types:
        points = {key(p.get('id').split('!')[0].removesuffix('_link')): p.find('TEMPLATETRANSFORM').text.split()[12:15]
                  for p in kind.iter('TEMPLATELINKPOINT') if '_link' in p.get('id')} if kind.find('TEMPLATECLOTH') is not None else {}
        for part in kind.findall('TEMPLATECLOTH'):
            if part.find('TEMPLATETRANSFORM') is None:
                still = ElementTree.Element('TEMPLATETRANSFORM')
                still.text = '1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 1'
                part.insert(0, still)
            pool = pools[part.get('uri')]
            data, *sides = [pool.get(k).split('#')[1] for k in ('data', 'shaderfront', 'shaderback')]
            lost = [n for n in (data, *sides) if n not in items]
            if lost:
                raise SystemExit(f"the flag {kind.get('id')} needs {lost}, which the track does not have")
            shape = shapes[items[data][2][12:].rstrip(b'\0').decode()]
            corners = [[float(v.get(k)) for k in 'xyz'] for v in shape.find('.//CLOTHVERTICES')]
            held = [(corners[int(n.get('index'))], [float(v) for v in points[key(n.get('name'))]])
                    for n in shape.find('.//CLOTHVERTEXNAMES')]
            model, pole = zip(*held)
            middle = [[sum(p[i] for p in points_)/len(held) for i in range(3)] for points_ in (model, pole)]
            far = max(((i, j) for i in range(len(held)) for j in range(i)), key=lambda q: math.dist(model[q[0]], model[q[1]]))
            whole = [sum(c[i] for c in corners)/len(corners) - middle[0][i] for i in range(3)]
            ours = frame([model[i] for i in far], whole)
            theirs = frame([pole[i] for i in far], (1, 0, 0))
            pose = []
            for corner in corners:
                parts = [sum((c - m)*a for c, m, a in zip(corner, middle[0], axis)) for axis in ours]
                pose.append([middle[1][i] + sum(t*axis[i] for t, axis in zip(parts, theirs)) for i in range(3)])
            off = max(math.dist(pose[int(n.get('index'))], q[1]) for n, q in zip(shape.find('.//CLOTHVERTEXNAMES'), held))
            if off > .1:
                raise SystemExit(f"the flag {kind.get('id')} does not fit its pole: {off:.2f} m off")
            kinds.setdefault(kind.get('id'), []).append(pose)
    records = []
    for e in placed:
        poses = kinds.get(references.get(e.get('uri')) or (e.get('uri') or '').split('#')[-1], [])
        if e.tag == 'TEMPLATEENTITYREFERENCE' or not poses:
            continue
        m = [float(v) for v in e.find('TEMPLATETRANSFORM').text.split()]
        for number, pose in enumerate(poses, 1):
            world = [[sum(p[k]*m[4*k + i] for k in range(3)) + m[12 + i] for i in range(3)] for p in pose]
            low = [min(p[i] for p in world) for i in range(3)]
            # Each corner is three bytes within the flag's box.
            scale = [255/max(max(p[i] for p in world) - low[i], .01) for i in range(3)]
            corners = bytes(min(round((p[i] - low[i])*scale[i]), 255) for p in world for i in range(3))
            body = struct.pack('>H6f', len(pose), *low, *scale) + corners
            body += bytes(-len(body) % 4)
            # The nth flag of one object is known by the object's position times n.
            records.append(struct.pack('>3f4I', *(v*number for v in m[12:15]), 1, len(body), 0, 0) + body)
    print(f'flags: {len(records)} of {len(kinds)} kinds')
    return struct.pack('>I', len(records)) + b''.join(records)


def unpacked(path):
    data = path.read_bytes()
    return gzip.decompress(data) if data[:2] == b'\x1f\x8b' else data


def locations(autosport):
    return sorted(p.parent for p in (autosport/'tracks'/'locations').glob('*/*/route_*/track.jpk')
                  if (p.parent/'progress_track.xml').is_file())


MAP_SIZE, MAP_CENTRE, MAP_TILT, MAP_ROAD, MAP_DEPTH = (15, 9), (.4, -.8), .6, .42, .18  # as GRID's own outlines


def outline_shapes(line, course):
    """The corners of a layout's outline on the Race Day page: `(x, y, red)` per part.

    GRID draws the road seen from the south at a tilt: a light ribbon whose red runs from 0 to 1
    along the lap, its dark sides below it and a mark on the start line.
    """
    middle = [((s[0][0] + s[3][0])/2, -(s[0][1] + s[3][1])/2) for s in track_strips(line)]
    gate = min(read_binary_xml(course).one('gates').all('gate'), key=lambda g: float(g.get('distance')))
    ends = [[float(v) for v in gate.one(side).value.split()] for side in ('left', 'right')]
    start = (ends[0][0] + ends[1][0])/2, -(ends[0][2] + ends[1][2])/2
    first = min(range(len(middle)), key=lambda i: math.dist(middle[i], start))
    middle = middle[first:] + middle[:first]
    low, high = [[f(p[i] for p in middle) for i in (0, 1)] for f in (min, max)]
    scale = min((MAP_SIZE[0] - MAP_ROAD)/(high[0] - low[0]), (MAP_SIZE[1]/MAP_TILT - MAP_ROAD)/(high[1] - low[1]))
    middle = [tuple((p[i] - (low[i] + high[i])/2)*scale for i in (0, 1)) for p in middle]
    # Points at an even distance, so that a bend stays round and a straight has few.
    steps = [math.dist(a, b) for a, b in zip(middle, middle[1:] + middle[:1])]
    total, points, at, walked = sum(steps), [], 0, 0
    count = max(int(total/.12), 8)
    for i in range(count):
        while walked + steps[at] < total*i/count:
            walked += steps[at]
            at += 1
        t, a, b = (total*i/count - walked)/(steps[at] or 1), middle[at], middle[(at + 1) % len(middle)]
        points.append((a[0] + (b[0] - a[0])*t, a[1] + (b[1] - a[1])*t))

    def across(i, half):
        (ax, ay), (bx, by) = points[(i - 1) % count], points[(i + 1) % count]
        (x, y), length = points[i % count], math.dist((ax, ay), (bx, by)) or 1
        nx, ny = (ay - by)/length*half, (bx - ax)/length*half
        return [(x + nx, (y + ny)*MAP_TILT), (x - nx, (y - ny)*MAP_TILT)]
    edges = [across(i, MAP_ROAD/2) for i in range(count + 1)]
    below = [[(x, y - MAP_DEPTH) for x, y in e] for e in edges]
    along = (points[1][0] - points[0][0])/(total/count)*.13, (points[1][1] - points[0][1])/(total/count)*.13*MAP_TILT
    mark = [(x + s*along[0], y + s*along[1]) for x, y in across(0, .5) for s in (-1, 1)]

    def quad(a, b, c, d):
        out = []
        for t in ((a, b, c), (c, b, d)):
            turn = (t[1][0]-t[0][0])*(t[2][1]-t[0][1]) - (t[1][1]-t[0][1])*(t[2][0]-t[0][0])
            out += t if turn > 0 else (t[0], t[2], t[1])  # counter-clockwise faces the viewer
        return out
    pieces = [(edges[i], edges[i+1], below[i], below[i+1], i) for i in range(count)]

    def ribbon(a, b, i):
        near, far = round(255*i/count), round(255*(i + 1)/count)
        return [(*p, near if p in a else far) for p in quad(*a, *b)]
    return {
        'null=track': [p for a, b, _, _, i in pieces for p in ribbon(a, b, i)],
        'null=base': [(*p, 0) for a, b, c, d, _ in pieces
                      for q in ((*c, *d), (a[0], c[0], b[0], d[0]), (a[1], c[1], b[1], d[1])) for p in quad(*q)],
        'null=start': [(*p, 0) for p in quad(*mark)]}


def outlines(layouts, menus):
    """The outlines of `layouts`, `(key, shapes)` each, as one menu package.

    `menus` is GRID's menu package: it supplies the materials, and Donington's outline as a model.
    """
    tree = Pssg(menus)
    items = {n[1]['id'][4:].decode(): n for library in tree.root[2] for n in library[2] if 'id' in n[1]}
    code = {v: k for k, v in tree.elements.items()}
    kinds = {id(n): library[1]['type'] for library in tree.root[2] for n in library[2]}

    def name(node, k='id'):
        return node[1].get(k, b'')[4:].decode('latin1')

    def word(v):
        return struct.pack('>I', v)
    sources = {name(s): group for group in items.values() if group[0] == 'SEGMENTSET' for s in group[2]}
    library, model = items['track_library_root'], items['don_0_root']
    model[2] = [n for n in model[2] if n[0] != 'USERDATA']  # its animation
    holder = next(n for n in library[2] if n[0] == 'NODE')
    entry = next(n for n in holder[2] if name(n) == 'tracks/don_0=don_0')
    holder[2] = [n for n in holder[2] if n[0] != 'NODE']
    kept = {id(library): (kinds[id(library)], library)}
    for number, (key, shapes) in enumerate(layouts):
        root, link = copy.deepcopy(model), copy.deepcopy(entry)
        root[1].update(id=pssg_text(key + '_root'), nickname=pssg_text(key))
        link[1].update({k: pssg_text(f'tracks/{key}={key}') for k in ('id', 'nickname')})
        holder[2].append(link)
        kept[id(root)] = kinds[id(model)], root
        for node in (n for n in root[2] if n[0] == 'RENDERNODE'):
            part_name = name(node, 'nickname')
            shape = shapes[part_name]
            node[1]['id'] = pssg_text(f'{part_name}!{number}')
            for part in node[2]:
                if part[0] == 'TRANSFORM':  # the depth of each layer stays
                    part[2] = part[2][:48] + struct.pack('>2f', *MAP_CENTRE) + part[2][56:]
                elif part[0] == 'BOUNDINGBOX':
                    part[2] = struct.pack('>6f', *(f(p[i] for p in shape) if i < 2 else 0 for f in (min, max) for i in range(3)))
            drawing = next(p for p in node[2] if p[0] == 'RENDERSTREAMINSTANCE')
            theirs = sources[name(drawing, 'indices')[1:]]
            group = copy.deepcopy(theirs)
            source = next(x for x in group[2] if name(x) == name(drawing, 'indices')[1:])
            index = next(p for p in source[2] if p[0] == 'RENDERINDEXSOURCE')
            their_block = items[name(next(p for p in source[2] if p[0] == 'RENDERSTREAM'), 'dataBlock')[1:]]
            block = copy.deepcopy(their_block)
            coloured = part_name == 'null=track'
            data = b''.join(struct.pack('>6f', x, y, 0, 0, 0, 1) + (bytes((255, r, r, r)) if coloured else b'') for x, y, r in shape)
            numbers = struct.pack(f'>{len(shape)}H', *range(len(shape)))
            index[1].update(count=word(len(shape)), maximumIndex=word(len(shape) - 1))
            index[2] = struct.pack('>3I', code['INDEXSOURCEDATA'], 4 + len(numbers), 0) + numbers
            block[1].update(size=word(len(data)), elementCount=word(len(shape)))
            next(p for p in block[2] if p[0] == 'DATABLOCKDATA')[2] = data
            for owner in (drawing, group, block):
                own_names(owner, f'~{number}')
            shader = items[name(drawing, 'shader')[1:]]
            for n, kind in ((group, theirs), (block, their_block), (shader, shader)):
                kept[id(n)] = kinds[id(kind)], n
            for n in (items[name(shader, 'shaderGroup')[1:]], *(items[name(i, 'texture')[1:]] for i in shader[2] if 'texture' in i[1])):
                kept[id(n)] = kinds[id(n)], n
    for part in tree.root[2]:
        part[2] = [n for kind, n in kept.values() if kind == part[1]['type']]
    tree.root[2] = [part for part in tree.root[2] if part[2]]
    return tree.write()


def own_names(node, suffix):
    """Give the exporter's `!` names of a copied drawing a suffix, where they are defined and used."""
    for k, v in node[1].items():
        if re.match(rb'#?!', v[4:]):
            node[1][k] = pssg_text(v[4:].decode() + suffix)
    for child in node[2] if isinstance(node[2], list) else []:
        own_names(child, suffix)


def texts(path):
    """The texts of a language file by their names."""
    data, at, parts = unpacked(path), 8, {}
    while at < len(data):
        kind, size = struct.unpack_from('>4sI', data, at)
        at += 12 if kind == b'SIDA' else 8  # this one also counts its pairs
        parts[kind] = data[at:at + size]
        at += size

    def text(kind, start):
        return parts[kind][start:parts[kind].index(0, start)].decode('utf-8', 'replace')
    out = {}
    for name, value in struct.iter_unpack('>2I', parts[b'SIDA']):
        out.setdefault(text(b'SIDB', name).lower(), text(b'LNGB', value))
    return out


def verify(out, cars=12):
    """Read the converted track back and stop at anything DRIG would draw wrongly or refuse."""
    route, problems = out/'route_0', []

    def pictures(tree):
        return {t[1]['id'][4:].decode() for library in tree.root[2] for t in library[2] if t[0] == 'TEXTURE'}

    def materials(file, bank):
        """Every drawn material needs a main picture that exists."""
        tree = Pssg(file.read_bytes())
        items = [x for library in tree.root[2] for x in library[2]]
        inputs = {g[1]['id'][4:].decode(): [d[1]['name'][4:].decode() for d in g[2] if d[0] == 'SHADERINPUTDEFINITION']
                  for g in items if g[0] == 'SHADERGROUP'}
        used, names = Counter(), []

        def walk(node):
            if node[0] == 'RENDERSTREAMINSTANCE':
                used[node[1]['shader'][5:].decode()] += 1
            elif isinstance(node[2], list):
                names.append(node[1].get('id', b'')[4:].decode())
                for child in node[2]:
                    walk(child)
        walk(tree.root)
        for shader in (x for x in items if x[0] == 'SHADERINSTANCE' and used[x[1]['id'][4:].decode()]):
            group = shader[1]['shaderGroup'][5:].decode()
            main = [i[1]['texture'][4:].decode().split('#')[1] for i in shader[2] if 'texture' in i[1]
                    and inputs[group][struct.unpack('>I', i[1]['parameterID'])[0]] == 'TDiffuseAlphaMap']
            draws_ = f"{file.name}: {used[shader[1]['id'][4:].decode()]} draws with {group}"
            if group != 'batched_track.fx' and not main:  # batches only cast shadows
                problems.append(draws_ + ' have no main picture')
            problems.extend(f'{draws_}: no picture {m}' for m in main if m not in bank)
        return names
    bank = pictures(Pssg((out/'tracksplit.pssg').read_bytes()))
    for file in (out/'tracksplit.pssg', route/'routesplit.pssg'):
        if file.is_file():
            far = sum(bool(re.match('LOW(BATCH)?_', n)) for n in materials(file, bank))
            if far:
                problems.append(f'{file.name}: {far} far copies are still drawn')
    materials(out/'objects.pssg', pictures(Pssg((out/'patchup_ot.pssg').read_bytes())))
    materials(out/'trees.pssg', pictures(Pssg((out/'treestextures.pssg').read_bytes())))
    for kind, header, record in (('ornament', 40, 52), ('tree', 36, 48)):
        data = (route/f'{kind}s.bin').read_bytes()
        first = struct.unpack_from('<2I', data, header - 8)[0]
        names = [data[p:data.index(0, p)].decode() for p in
                 (struct.unpack_from('<I', data, first + record*i)[0] for i in range(struct.unpack_from('<I', data, header - 4)[0]))]
        listed = {e.get('name') for e in read_binary_xml((route/f'{kind}_attributes.xml').read_bytes()).children}
        lost = [n for n in names if n not in listed]
        if lost:
            problems.append(f'{len(lost)} {kind} kinds have no view distance: {lost[:5]}')
    slots = len(re.findall(rb'\0\0\0\x07slot_\d\d(?!\d)', (route/'grids.pssg').read_bytes()))
    if slots < cars:
        problems.append(f'only {slots} start slots, its events need {cars}')
    if problems:
        raise SystemExit('the converted track is not right:\n  ' + '\n  '.join(problems))
    print('checked: ground, objects and trees have their pictures, no far copies, every kind has a view distance')


def convert(source, filler, out, skip, view, share, drift):
    """Write the converted track folder: `out` with one `route_0`, its collision still an OBJ file."""
    route = out/'route_0'
    route.mkdir(parents=True)
    take = set(TAKEN.lower().split())
    for ours, theirs, target, prefix in ((source.parent, filler.parent, out, ''), (source, filler, route, 'route/')):
        for file in theirs.iterdir():
            if file.is_file():
                own = ours/file.name
                use = prefix + file.name.lower() in take and own.is_file()
                content = unpacked(own if use else file)
                if use and file.suffix.lower() == '.pssg' and content:
                    content = finite(content, file.name)
                (target/file.name).write_bytes(content)
    for name, neutral in NEUTRAL.items():
        target = route/name.removeprefix('route/') if name.startswith('route/') else out/name
        target.write_bytes((filler.parents[2]/neutral).read_bytes())
    pair = (out/'objects.pssg', out/'patchup_ot.pssg')
    renamed = {}
    for path in pair:
        data, names = joined((source.parent/path.name, source/('route_' + path.name)))
        path.write_bytes(finite(data, path.name))
        renamed.update(names)
    sponsor_folder = next(p for p in source.parents if p.name.lower() == 'tracks')/'sponsors'
    for path, data in zip(pair, sponsors(*(p.read_bytes() for p in pair), sponsor_folder)):
        path.write_bytes(data)
    pair[0].write_bytes(lit(pair[0].read_bytes(), (filler.parent/pair[0].name).read_bytes(), pair[1].read_bytes()))
    track = out/'tracksplit.pssg'
    bank, like = shades(track.read_bytes(), source), (filler.parent/track.name).read_bytes()
    track.write_bytes(ground(bank, like, bank))
    light = out/'lighting.xml'
    light.write_bytes(sunlight(light.read_bytes(), unpacked(source.parent/'lighting_day.xml')))
    (route/'route.clm').write_bytes(shadow_grid(unpacked(source/'shadow_map_day.clm')))
    if source.parent.parent.name.lower() == 'cities':
        effects = out/'effects.xml'
        effects.write_bytes(exposure(effects.read_bytes()))
    split = route/'routesplit.pssg'
    if not (source/split.name).is_file() or not draws(Pssg(split.read_bytes()).root):
        split.unlink(missing_ok=True)  # optional in DRIG, which takes no empty one
    else:  # the road of the street circuits, on the pictures of tracksplit.pssg
        split.write_bytes(ground(split.read_bytes(), like, bank))
    for name, trees, library in (('ornaments.bin', False, 'objects.pssg'), ('trees.bin', True, 'trees.pssg')):
        placed, kinds = placements((source/name).read_bytes(), trees, (out/library).read_bytes(), skip)
        (route/name).write_bytes(placed)
        name = f"{'tree' if trees else 'ornament'}_attributes.xml"
        (route/name).write_bytes(distances((source/name).read_bytes(), view, kinds, trees))
    cloth = source.parent/'cloth.xml'
    cloth = ElementTree.fromstring(unpacked(cloth)) if cloth.is_file() else ()
    if len(cloth):
        (out/'cloth.xml').write_bytes(write_binary_xml(element(cloth)))
    placed, types, hung = entities(
        unpacked(source/'objects.ens'), unpacked(source/'route_objecttypes.pssg'), pair[0].read_bytes(),
        (filler.parents[3]/'raceload.jpk').read_bytes(), (filler/'objects.ens').read_bytes(),
        (filler.parent/'objecttypes.pssg').read_bytes(), renamed, cloth,
        sorted(source.parent.glob('route_*/route_objecttypes.pssg')))
    (route/'clothFile.bin').write_bytes(hung)
    (route/'objects.ens').write_bytes(placed)
    (out/'objecttypes.pssg').write_bytes(types)
    slots = grid_slots(unpacked(source/'grids.pssg'))
    if drift:
        gates = read_binary_xml((source/'progress_track.xml').read_bytes()).one('gates').all('gate')
        slots = drift_slots(slots, [[float(v) for v in g.one('crossing').value.split()] for g in gates])
    (route/'grids.pssg').write_bytes(slots)
    (route/'progress_track.xml').write_bytes(progress((source/'progress_track.xml').read_bytes()))
    line, brakes = ai_track((source/'ai_track.xml').read_bytes())
    (route/'ai_track.xml').write_bytes(line)
    people = source/'crowd_standing2.bin'
    if share > 0 and people.is_file():
        standing = crowd(unpacked(people), min(share, 1), track_strips(line))
        if standing:
            (route/'crowd_standing.bin').write_bytes(standing)
    classes = source/'ai_vehicle_track.xml'
    classes = classes.read_bytes() if classes.is_file() else None
    for file in route.glob('ai_vehicle_track*.xml'):
        file.write_bytes(ai_classes(classes, (filler/file.name).read_bytes(), line, brakes))
    (route/'collision.obj').write_text(collision(
        (source/'track.jpk').read_bytes(), slot_places((route/'grids.pssg').read_bytes())))
    verify(out, DRIFTERS if drift else 12)


def layout(job):
    """Convert one layout in a process of its own; what it printed comes back."""
    *settings, mesh = job
    out, report = settings[2], io.StringIO()
    with contextlib.redirect_stdout(report):
        try:
            convert(*settings)
        except SystemExit as error:
            raise RuntimeError(f'{report.getvalue()}{settings[0].name}: {error}') from None
    source, target = out/'route_0'/'collision.obj', out/'route_0'/'track.jpk'
    target.unlink(missing_ok=True)
    built = subprocess.run([str(x) for x in (mesh, 'build', source, target)], cwd=Path(__file__).resolve().parent.parent,
                           capture_output=True, text=True)
    if built.returncode:
        raise RuntimeError(f'{settings[0].name}: {built.stdout}{built.stderr}')
    source.unlink()
    return report.getvalue() + built.stdout.strip()


def main():
    a = argparse.ArgumentParser(description=__doc__)
    a.add_argument('autosport', type=Path, help='GRID Autosport folder (only read)')
    a.add_argument('grid', type=Path, help='GRID 2008 folder (only read)')
    a.add_argument('track', nargs='?', help='track name for all its layouts, or name/0,2 for some; without it all are listed')
    a.add_argument('--title', help='name in the menus (default: from the track name)')
    a.add_argument('--pack', type=int, choices=range(4, 10),
                   help='pack number, one per installed track (default: the first that no mod in local/mods has)')
    a.add_argument('--filler', default='tracks/europe/donington/route_0', help='GRID route for sky, light and menu data')
    a.add_argument('--skip', default='', help='object kinds to leave out, comma separated')
    a.add_argument('--view', type=float, default=3, help='how much farther than in Autosport objects stay visible and trees keep their full model')
    a.add_argument('--crowd', type=float, default=1, help='share of the spectators to keep, 0 to 1')
    a.add_argument('--drift', default='', help='race layouts that also get drift events, as 0,2; drift circuits always have them')
    a.add_argument('--career', choices=['europe', 'usa', 'japan'], help="also use the track in this region's career events and the global ones")
    a.add_argument('--tools', type=Path, help='folder of grid-track-mesh and grid-track-pack (default: target/release, local)')
    a.add_argument('--out', type=Path, help='folder under local/ for the finished mod (default: local/mods)')
    a.add_argument('--json', action='store_true', help='list the tracks as JSON, with the course of every layout')
    args = a.parse_args()
    routes, words = locations(args.autosport), texts(args.autosport/'language'/'language_eng.lng')

    def called(route):
        name = words.get(f'db_{route.parent.name}_{route.name}', '')
        return name.strip() or route.name.replace('_', ' ').title()

    def drifts(route):
        return 'DRIFT' in called(route)

    def lap(route):
        return float(read_binary_xml((route/'progress_track.xml').read_bytes()).one('track').get('total_distance'))

    if args.json:
        listed = {}
        ours = [t.name.lower() for t in args.grid.glob('tracks/*/*') if t.is_dir() and t.parent.name.lower() != 'frontend']
        for route in routes:
            course = read_binary_xml((route/'progress_track.xml').read_bytes())
            points = [[float(v) for v in g.one('crossing').value.split()] for g in course.one('gates').all('gate')]
            listed.setdefault(route.parent.name, {
                'name': route.parent.name, 'title': words.get('db_' + route.parent.name, route.parent.name), 'layouts': [],
                # GRID shortens some folder names: san_fran, okutama.
                'in_grid': any(route.parent.name.lower().startswith(t) or t.startswith(route.parent.name.lower()) for t in ours),
            })['layouts'].append({
                'route': route.name.removeprefix('route_'), 'title': called(route), 'drift': drifts(route),
                'metres': round(lap(route)),
                'course': [[round(x), round(z)] for x, _, z in points]})
        print(json.dumps(list(listed.values())))
        return
    if not args.track:
        for track in sorted({r.parent for r in routes}):
            print(f"{track.name}: {words.get('db_' + track.name, track.name)}")
            for route in (r for r in routes if r.parent == track):
                length = read_binary_xml((route/'progress_track.xml').read_bytes()).one('track').get('total_distance')
                print(f"    {route.name}  {float(length):6.0f} m  {called(route)}")
        return
    name, _, legs = args.track.partition('/')
    wanted = {'route_' + leg.removeprefix('route_') for leg in legs.split(',')} if legs else None
    sources = [r for r in routes if r.parent.name == name and (not wanted or r.name in wanted)]
    if not sources or wanted and len(sources) != len(wanted):
        raise SystemExit(f'no track {args.track} here')
    also = {'route_' + leg.removeprefix('route_') for leg in args.drift.split(',') if leg}
    if also - {r.name for r in sources}:
        raise SystemExit(f'--drift names layouts that are not converted: {sorted(also - {r.name for r in sources})}')
    repo = Path(__file__).resolve().parent.parent
    folders = [args.tools] if args.tools else [repo/'target'/'release', repo/'local']
    tools = {}
    for tool in ('grid-track-mesh', 'grid-track-pack'):
        tools[tool] = next((f/n for f in folders for n in (tool + '.exe', tool) if (f/n).is_file()), None)
        if tools[tool] is None:
            raise SystemExit(f'build it first: cargo build --release -p grid-probes --bin {tool}')
    title = args.title or words.get('db_' + name) or name.replace('_', ' ').title()
    mod = (args.out.resolve() if args.out else repo/'local'/'mods')/name.replace('_', '-')
    if mod.exists():
        raise SystemExit(f'{mod} exists already: move or remove it first')
    mod.parent.mkdir(parents=True, exist_ok=True)
    taken = {int(f.stem[-1]) for f in mod.parent.glob('*/database/dlc-database-a[4-9].bin')}
    pack = args.pack or next((n for n in range(4, 10) if n not in taken), None)
    if pack is None or pack in taken:
        raise SystemExit('pack numbers 4 to 9 are for one track each: move a mod out of local/mods, or choose a free --pack')
    # Everything here comes from the owner's games, so it stays under the ignored local/.
    with tempfile.TemporaryDirectory(dir=repo/'local', prefix='autosport-') as work:
        jobs = [(source, args.grid/args.filler, Path(work)/(name + source.name.removeprefix('route').replace('_0', '')),
                 set(args.skip.split(',')), args.view, args.crowd, drifts(source), tools['grid-track-mesh']) for source in sources]
        with ProcessPoolExecutor(min(len(jobs), 4)) as pool:
            for source, report in zip(sources, pool.map(layout, jobs)):
                print(f'== {source.name}: {called(source)}\n{report}', flush=True)
        added = [x for source, job in zip(sources, jobs) for x in (
            '--layout', job[2].name, called(source), job[2], f'{lap(source) / 1000:.1f}',
            *(['--drift', job[2].name] if drifts(source) else ['--also-drift', job[2].name] if source.name in also else []))]
        if args.career:
            added += ['--career', 1 + ['europe', 'usa', 'japan'].index(args.career)]
        subprocess.run([str(x) for x in (tools['grid-track-pack'], args.grid.as_posix(), args.filler, name, title, pack, mod, *added)],
                       cwd=repo, check=True)
        maps = [(job[2].name + '_0', outline_shapes(*((job[2]/'route_0'/f).read_bytes() for f in ('ai_track.xml', 'progress_track.xml'))))
                for job in jobs]
        (mod/'frontend').mkdir()
        (mod/'frontend'/f'fe_DLC_{pack}.pssg').write_bytes(
            outlines(maps, unpacked(args.grid/'frontend'/'feNonPersistentDatabase.pssg')))
    print(f'done: copy {mod} into the DRIG-data/mods folder')


if __name__ == '__main__':
    main()
