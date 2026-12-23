"""Read-only per-step sampler of every awake rigid body of the original GRID (research copy only).

    python -I tools/capture_grid_bodies.py SESSION.json DISCOVER.json SECONDS local/OUT
    python -I tools/capture_grid_bodies.py decode local/OUT local/OUT.tsv
    python -I tools/capture_grid_bodies.py selftest

For loose prop pieces, tyre stacks and lost wheels (docs/CAPTURE_BACKLOG.md rows 21 to 23 and
43). DISCOVER.json is the output of `tools/capture_grid_ai_brake.py discover`; it gives the cars.
The world is car -> +0xDB0 -> +8 -> +0x32C. Its awake bodies are a linked list (0xA71D70,
0xA692B0: head at world +0x3C or +0x40, selected by +0x60; next at body +0x300). The sampler
refuses to run unless that list holds every car.

Writes OUT.json (layout, cars, first full block of every body) and OUT.bin.z (zlib stream).
Per physics step (world +0x7C4 changed): f64 seconds, the 8 bytes at world +0x7C4, u32 count,
then count records of u32 address, u32 listed, body +0x190 .. +0x240 (position +0x1C0, angular
velocity +0x210, linear velocity +0x220). A record is written only when it changed. A body that
left the list (asleep or parked) is still read, with listed = 0.

The process is opened with VM_READ | QUERY_LIMITED_INFORMATION only, after the identity checks
of tools/capture_grid_ai_brake.py. Outputs must be new files under local/.
"""
import ctypes
import ctypes.wintypes as wt
import datetime
import hashlib
import json
import os
import struct
import sys
import time
import zlib

PATH = r"C:\Users\debros\Tools\grid-research\grid-compat\grid.exe"
SHA = "b1da1b2d9469fb0c973dbaaad29b230c1567f212c54de849326f80b4aece34a6"
BODY = 0x450
LO, HI = 0x190, 0x240
MAX_BODIES = 1024
k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.OpenProcess.restype = wt.HANDLE
k32.GetCurrentProcess.restype = wt.HANDLE
k32.ReadProcessMemory.argtypes = [wt.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
k32.QueryFullProcessImageNameW.argtypes = [wt.HANDLE, wt.DWORD, wt.LPWSTR, ctypes.POINTER(wt.DWORD)]
k32.GetProcessTimes.argtypes = [wt.HANDLE] + [ctypes.POINTER(wt.FILETIME)] * 4


def open_checked(session):
    s = json.load(open(session, encoding="utf-8-sig"))
    if s["Path"] != PATH or s["ExeSHA256"] != SHA:
        sys.exit("session is not the research copy")
    if hashlib.sha256(open(PATH, "rb").read()).hexdigest() != SHA:
        sys.exit("executable hash changed")
    h = k32.OpenProcess(0x0010 | 0x1000, False, int(s["Pid"]))
    if not h:
        sys.exit("cannot open process")
    buf = ctypes.create_unicode_buffer(1024)
    n = wt.DWORD(1024)
    k32.QueryFullProcessImageNameW(h, 0, buf, ctypes.byref(n))
    if buf.value.lower() != PATH.lower():
        sys.exit("process path mismatch")
    ft = [wt.FILETIME() for _ in range(4)]
    k32.GetProcessTimes(h, *[ctypes.byref(f) for f in ft])
    created = (ft[0].dwHighDateTime << 32) | ft[0].dwLowDateTime
    dt = datetime.datetime.fromisoformat(s["StartedUtc"].replace("Z", "").split(".")[0] + "+00:00")
    rec = int((dt - datetime.datetime(1601, 1, 1, tzinfo=datetime.timezone.utc)).total_seconds() * 1e7)
    if abs(created - rec) > 2e7:
        sys.exit("process start time mismatch")
    return s, h


def reader(h, base=0):
    buf = ctypes.create_string_buffer(0x2000)
    got = ctypes.c_size_t()

    def read(addr, size):
        if not k32.ReadProcessMemory(h, base + addr, buf, size, ctypes.byref(got)) or got.value != size:
            raise OSError(f"read {addr:x}")
        return ctypes.string_at(buf, size)
    return read


def u32(data, at=0):
    return struct.unpack_from("<I", data, at)[0]


def walk(read, head):
    """The bodies of one list: address -> block; stops at a loop or a bad pointer."""
    found = {}
    while head and head not in found and len(found) < MAX_BODIES:
        found[head] = read(head, BODY)
        head = u32(found[head], 0x300)
    return found


def list_head(read, world):
    sel = u32(read(world + 0x60, 4))
    return u32(read(world + 0x3C + sel * 4, 4)) if sel in (0, 1) else 0


def capture(read, cars, seconds, out, alive=lambda: True):
    world = u32(read(cars[0] + 0x32C, 4))
    missing = []
    for _ in range(200):  # the list may be rebuilt while it is read
        try:
            missing = [c for c in cars if c not in walk(read, list_head(read, world))]
        except OSError:
            missing = cars
        if not missing:
            break
        time.sleep(0.003)
    if missing:
        sys.exit("the awake-body list does not hold cars " + ", ".join(f"{c:x}" for c in missing))
    first, last_slice = {}, {}
    meta = {"format": "GBD01", "utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "world": f"{world:x}", "cars": [f"{c:x}" for c in cars], "slice": [LO, HI]}
    z = zlib.compressobj(1)
    steps = errors = torn = 0
    last = None
    slow = 0.0
    end = time.perf_counter() + seconds
    with open(out + ".bin.z", "xb") as f:
        while time.perf_counter() < end:
            try:
                w = read(world + 0x7C4, 8)
                if w == last:
                    time.sleep(0.0003)
                    continue
                t = time.perf_counter()
                last = w
                bodies = walk(read, list_head(read, world))
                listed = set(bodies)
                for a in last_slice.keys() - listed:
                    bodies[a] = read(a, BODY)
                torn += read(world + 0x7C4, 8) != w
            except OSError:
                errors += 1
                if errors > 2000 or not alive():
                    break
                continue
            rec = []
            for a, b in bodies.items():
                if a not in first:
                    first[a] = {"step": steps, "block": b.hex()}
                cut = struct.pack("<II", a, a in listed) + b[LO:HI]
                if last_slice.get(a) != cut:
                    last_slice[a] = cut
                    rec.append(cut)
            f.write(z.compress(struct.pack("<d", t) + w + struct.pack("<I", len(rec)) + b"".join(rec)))
            steps += 1
            slow = max(slow, time.perf_counter() - t)
        f.write(z.flush())
    meta.update(steps=steps, read_errors=errors, torn=torn, slowest_ms=round(slow * 1e3, 2), bodies=len(first),
                first={f"{a:x}": v for a, v in first.items()})
    with open(out + ".json", "x", encoding="utf-8") as f:
        json.dump(meta, f)
    print(json.dumps({k: meta[k] for k in ("steps", "read_errors", "torn", "slowest_ms", "bodies")}))


def records(out):
    """Yields (step, seconds, counter bytes, address, listed, slice)."""
    data = zlib.decompress(open(out + ".bin.z", "rb").read())
    at = step = 0
    size = 8 + HI - LO
    while at < len(data):
        t, w, n = struct.unpack_from("<d8sI", data, at)
        at += 20
        for _ in range(n):
            a, listed = struct.unpack_from("<II", data, at)
            yield step, t, w, a, listed, data[at + 8:at + size]
            at += size
        step += 1


def decode(out, tsv):
    cars = json.load(open(out + ".json"))["cars"]
    with open(tsv, "x") as f:
        f.write("step\tt\tbody\tcar\tlisted\tx\ty\tz\twx\twy\twz\tvx\tvy\tvz\n")
        for step, t, _, a, listed, s in records(out):
            v = struct.unpack_from("<3f", s, 0x1C0 - LO) + struct.unpack_from("<3f", s, 0x210 - LO) + struct.unpack_from("<3f", s, 0x220 - LO)
            car = cars.index(f"{a:x}") if f"{a:x}" in cars else -1
            f.write(f"{step}\t{t:.4f}\t{a:x}\t{car}\t{listed}\t" + "\t".join(f"{q:.4f}" for q in v) + "\n")


def selftest():
    """Walk fake bodies in this process: a car, a piece that falls and then leaves the list."""
    import tempfile
    import threading
    mem = ctypes.create_string_buffer(0x4000)
    base = ctypes.addressof(mem) - 0x10000
    world, car, piece = 0x10000, 0x11000, 0x12000

    def put(addr, fmt, *v):
        struct.pack_into(fmt, mem, addr - 0x10000, *v)
    put(world + 0x60, "<I", 1)
    put(world + 0x40, "<I", piece)
    put(piece + 0x300, "<I", car)
    put(car + 0x32C, "<I", world)
    stop = threading.Event()

    def play():
        for i in range(1, 60):
            put(piece + 0x1C4, "<f", 10.0 - i)
            if i == 40:
                put(world + 0x40, "<I", car)
            put(world + 0x7C4, "<I", i)
            time.sleep(0.01)
        stop.set()
    with tempfile.TemporaryDirectory() as d:
        th = threading.Thread(target=play)
        th.start()
        capture(reader(k32.GetCurrentProcess(), base), [car], 0.9, os.path.join(d, "a"))
        th.join()
        R = [r for r in records(os.path.join(d, "a")) if r[3] == piece]
        y = [struct.unpack_from("<f", r[5], 0x1C4 - LO)[0] for r in R]
        assert len(R) > 40 and y == sorted(y, reverse=True) and y[-1] == -49.0, (len(R), y[-1:])
        assert R[0][4] == 1 and R[-1][4] == 0
        decode(os.path.join(d, "a"), os.path.join(d, "a.tsv"))
    print("selftest: passed")


def main():
    if sys.argv[1:] == ["selftest"]:
        return selftest()
    if len(sys.argv) == 4 and sys.argv[1] == "decode":
        return decode(sys.argv[2], sys.argv[3])
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    session, disc, seconds, out = sys.argv[1], sys.argv[2], float(sys.argv[3]), sys.argv[4]
    if "local" not in os.path.abspath(out).replace("\\", "/").split("/"):
        sys.exit("output must be under local/")
    if os.path.exists(out + ".json") or os.path.exists(out + ".bin.z"):
        sys.exit("output exists")
    if not 1 <= seconds <= 600:
        sys.exit("1..600 s")
    s, h = open_checked(session)
    d = json.load(open(disc, encoding="utf-8"))
    if d["pid"] != s["Pid"]:
        sys.exit("discovery is from another process")
    read = reader(h)
    cars = [u32(read(u32(read(int(r["car"], 16) + 0xDB0, 4)) + 8, 4)) for r in d["drivers"]]
    code = wt.DWORD()
    capture(read, cars, seconds, out, lambda: bool(k32.GetExitCodeProcess(h, ctypes.byref(code))) and code.value == 259)


if __name__ == "__main__":
    main()
