"""Draw the Track Converter icon (a circuit with its driving direction) as icon.png and icon.ico."""
import math
import struct
import zlib
from pathlib import Path

CIRCUIT = [(.22, .70), (.20, .42), (.30, .24), (.50, .22), (.60, .34), (.52, .47), (.62, .55), (.80, .46), (.84, .62), (.72, .78), (.46, .80)]


def smooth(points, steps=12):
    out = []
    for i in range(len(points)):
        a, b, c, d = (points[(i + k) % len(points)] for k in (-1, 0, 1, 2))
        for s in range(steps):
            t = s/steps
            out.append(tuple(.5*(2*b[k] + (c[k]-a[k])*t + (2*a[k]-5*b[k]+4*c[k]-d[k])*t*t + (3*b[k]-a[k]-3*c[k]+d[k])*t**3) for k in (0, 1)))
    return out


def away(p, a, b):
    dx, dy = b[0]-a[0], b[1]-a[1]
    t = max(0, min(1, ((p[0]-a[0])*dx + (p[1]-a[1])*dy)/((dx*dx + dy*dy) or 1)))
    return math.hypot(p[0]-a[0]-t*dx, p[1]-a[1]-t*dy)


def picture(size):
    line, soft = smooth(CIRCUIT, 12 if size > 64 else 5), 1/size
    segments = list(zip(line, line[1:] + line[:1]))
    wide = .052 if size > 40 else .07
    tip, back = (.40, .235), .13  # the arrow head on the top stretch, pointing right
    head = [(tip[0] + back, tip[1]), (tip[0] - .02, tip[1] - .12), (tip[0] - .02, tip[1] + .12)]
    rows = []
    for j in range(size):
        row = bytearray([0])
        for i in range(size):
            p = ((i + .5)/size, (j + .5)/size)
            # A rounded square, dark at the bottom.
            q = [max(abs(v - .5) - .5 + .2 + .01, 0) for v in p]
            alpha = max(0, min(1, (.2 - math.hypot(*q))/soft + .5))
            colour = [30 + 26*(1 - p[1]), 34 + 30*(1 - p[1]), 44 + 38*(1 - p[1])]

            def paint(new, cover):
                cover = max(0, min(1, cover))
                colour[:] = [c + (n - c)*cover for c, n in zip(colour, new)]
            near = min(away(p, a, b) for a, b in segments)
            paint((235, 238, 242), (wide - near)/soft + .5)
            sides = [((b[0]-a[0])*(p[1]-a[1]) - (b[1]-a[1])*(p[0]-a[0]))/math.dist(a, b) for a, b in zip(head, head[1:] + head[:1])]
            inside = max(min(sides), min(-s for s in sides))
            paint((30, 34, 44), (inside + .03)/soft + .5)
            paint((255, 120, 30), inside/soft + .5)
            row += bytes(round(c) for c in colour) + bytes([round(alpha*255)])
        rows.append(bytes(row))

    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>2I5B', size, size, 8, 6, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(b''.join(rows), 9)) + chunk(b'IEND', b''))


if __name__ == '__main__':
    here, sizes = Path(__file__).parent, (256, 64, 48, 32, 16)
    pictures = [picture(s) for s in sizes]
    (here/'icon.png').write_bytes(pictures[0])
    at, head = 6 + 16*len(sizes), struct.pack('<3H', 0, 1, len(sizes))
    for size, data in zip(sizes, pictures):
        head += struct.pack('<4B2H2I', size % 256, size % 256, 0, 0, 1, 32, len(data), at)
        at += len(data)
    (here/'icon.ico').write_bytes(head + b''.join(pictures))
