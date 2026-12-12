"""Read-only per-step sampler of the original GRID AI drivers and race manager (research copy only).

    python -I tools/capture_grid_ai_rows.py SESSION.json DISCOVER.json SECONDS local/OUT

DISCOVER.json is the output of `tools/capture_grid_ai_brake.py discover` (driver,
own car state and vehicle per driver). The race manager is found by scanning for
the start-controller vtable 0xCAFF68 (manager = hit - 0xAF0, docs/FIRST_CORNER_LIVE.md
§22) whose manager holds the race-start factors 1.05/1.25 at +0xBF8; without exactly one
such manager the manager block is zeros.

Writes OUT.json (layout, addresses, per-driver behaviour objects) and OUT.bin.z
(zlib stream of fixed-size records, one per physics step: world +0x7C4 changed).
Record: f64 QPC seconds, world +0x7C4 (8 bytes), then per driver in DISCOVER order:
  driver+0x2AC0 window (0x6B0: path obstacle, behaviour vector +0x2C74, request
  +0x2CE0, current behaviour +0x2DC0, view +0x2DD0, pacing +0x2E4C.., mistake slot
  +0x3100, pacing A/B +0x3154/+0x3158, flags +0x316C),
  the 21 test pointers at driver+0x3EA0 (0x54),
  current behaviour object (0x60, zeros when none),
  the 21 tests (0x30 each, by type index, zeros when none),
  own car state (0x140),
  vehicle +0xE00 (0x80: published inputs), +0x1888 (4: catch-up torque factor),
  +0x196C (4: gear), the four wheel grip factors (wheel block +0x1990 + i*0x150,
  +0x80), physical +0x1D0 (0x60: pose, angular and linear velocity);
then manager +0 (0xC00) and the running event *(manager+0xBD0) (0x90).
docs/AI_OVERTAKING_RESEARCH.md, docs/AI_AVOID_RECOVERY_RESEARCH.md and
docs/AI_MISTAKES_PACING_RESEARCH.md give the field meanings; the capture of
2026-12-12 is described in docs/AI_LIVE_ROWS_2026_12.md.

The process is opened with VM_READ | QUERY_LIMITED_INFORMATION only, after the
same identity checks as tools/capture_grid_ai_brake.py. Outputs must be new
files under local/.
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
VIEW_VTABLE = 0xCF7FAC
START_CONTROLLER_VTABLE = 0xCAFF68
LO, LEN = 0x2AC0, 0x6B0
BEH, TEST, TESTS, OWN, MGR, EVT = 0x60, 0x30, 21, 0x140, 0xC00, 0x90
VEH = [(0xE00, 0x80), (0x1888, 4), (0x196C, 4)] + [(0x1990 + i * 0x150 + 0x80, 4) for i in range(4)]
PHYS = 0x60
k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.OpenProcess.restype = wt.HANDLE
k32.ReadProcessMemory.argtypes = [wt.HANDLE, wt.LPCVOID, wt.LPVOID, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
k32.QueryFullProcessImageNameW.argtypes = [wt.HANDLE, wt.DWORD, wt.LPWSTR, ctypes.POINTER(wt.DWORD)]
k32.GetProcessTimes.argtypes = [wt.HANDLE] + [ctypes.POINTER(wt.FILETIME)] * 4
k32.GetExitCodeProcess.argtypes = [wt.HANDLE, ctypes.POINTER(wt.DWORD)]


class MBI(ctypes.Structure):
    _fields_ = [("BaseAddress", ctypes.c_void_p), ("AllocationBase", ctypes.c_void_p),
                ("AllocationProtect", wt.DWORD), ("RegionSize", ctypes.c_size_t),
                ("State", wt.DWORD), ("Protect", wt.DWORD), ("Type", wt.DWORD)]


k32.VirtualQueryEx.argtypes = [wt.HANDLE, ctypes.c_void_p, ctypes.POINTER(MBI), ctypes.c_size_t]
k32.VirtualQueryEx.restype = ctypes.c_size_t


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


def main():
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    session, disc, seconds, out = sys.argv[1], sys.argv[2], float(sys.argv[3]), sys.argv[4]
    if "local" not in os.path.abspath(out).replace("\\", "/").split("/"):
        sys.exit("output must be under local/")
    if os.path.exists(out + ".json") or os.path.exists(out + ".bin.z"):
        sys.exit("output exists")
    if not 1 <= seconds <= 1800:
        sys.exit("1..1800 s")
    s, h = open_checked(session)
    buf = ctypes.create_string_buffer(0x100000)
    got = ctypes.c_size_t()

    def read(addr, size):
        if not k32.ReadProcessMemory(h, ctypes.c_void_p(addr), buf, size, ctypes.byref(got)) or got.value != size:
            raise OSError(f"read {addr:x}")
        return ctypes.string_at(buf, size)

    def u32(addr):
        return struct.unpack("<I", read(addr, 4))[0]

    d = json.load(open(disc, encoding="utf-8"))
    if d["pid"] != s["Pid"]:
        sys.exit("discovery is from another process")
    drv = []
    for r in d["drivers"]:
        driver, own, car = int(r["driver"], 16), int(r["own"], 16), int(r["car"], 16)
        if u32(driver + 0x2DD0) != VIEW_VTABLE or u32(driver - 0x40) != own:
            sys.exit("driver layout changed")
        physical = u32(u32(car + 0xDB0) + 8)
        drv.append((driver, own, car, physical))
    world = u32(drv[0][3] + 0x32C)
    hits = []
    addr, m = 0x10000, MBI()
    pat = struct.pack("<I", START_CONTROLLER_VTABLE)
    while addr < 0x7FFE0000 and k32.VirtualQueryEx(h, ctypes.c_void_p(addr), ctypes.byref(m), ctypes.sizeof(m)):
        base, size = m.BaseAddress or 0, m.RegionSize
        if m.State == 0x1000 and m.Protect in (0x04, 0x40) and size <= 0x10000000:
            for off in range(0, size, 0x100000):
                try:
                    chunk = read(base + off, min(0x100000, size - off))
                except OSError:
                    continue
                i = chunk.find(pat)
                while i != -1:
                    if i % 4 == 0:
                        hits.append(base + off + i)
                    i = chunk.find(pat, i + 4)
        addr = base + size
    # The vtable also appears in stale copies: keep the hit whose manager carries the
    # race-start factors 1.05 and 1.25 at +0xBF8/+0xBFC.
    managers = []
    for hit in hits:
        try:
            if read(hit - 0xAF0 + 0xBF8, 8) == struct.pack("<2f", 1.05, 1.25):
                managers.append(hit - 0xAF0)
        except OSError:
            pass
    mgr = managers[0] if len(managers) == 1 else 0
    per_driver = LEN + 0x54 + BEH + TESTS * TEST + OWN + sum(n for _, n in VEH) + PHYS
    meta = {"format": "AIR01", "pid": s["Pid"], "utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "world": f"{world:x}", "manager_hits": [f"{x:x}" for x in hits], "manager": f"{mgr:x}",
            "drivers": [{"driver": f"{a:x}", "own": f"{b:x}", "car": f"{c:x}", "physical": f"{p:x}",
                         "car_index": r["car_index"], "grid_index": r["grid_index"]}
                        for (a, b, c, p), r in zip(drv, d["drivers"])],
            "record": {"head": 16, "driver": per_driver, "window": [LO, LEN], "test_pointers": [0x3EA0, 0x54], "behaviour": BEH,
                       "tests": [TESTS, TEST], "own": OWN, "vehicle": VEH, "physical": PHYS,
                       "manager": MGR, "event": EVT}}
    meta["record"]["size"] = 16 + len(drv) * per_driver + MGR + EVT
    zero_beh, zero_test = bytes(BEH), bytes(TEST)
    z = zlib.compressobj(1)
    rows, errors, last = 0, 0, None
    code = wt.DWORD()
    end = time.perf_counter() + seconds
    with open(out + ".bin.z", "xb") as f:
        while time.perf_counter() < end:
            w = read(world + 0x7C4, 8)
            if w == last:
                time.sleep(0.0003)
                continue
            last = w
            t = time.perf_counter()
            try:
                parts = [struct.pack("<d", t), w]
                for driver, own, car, physical in drv:
                    win = read(driver + LO, LEN)
                    parts.append(win)
                    cur = struct.unpack_from("<I", win, 0x2DC0 - LO)[0]
                    tpb = read(driver + 0x3EA0, 0x54)
                    parts.append(tpb)
                    parts.append(read(cur, BEH) if cur else zero_beh)
                    tp = struct.unpack("<21I", tpb)
                    parts.extend(read(p, TEST) if p else zero_test for p in tp)
                    parts.append(read(own, OWN))
                    parts.extend(read(car + o, n) for o, n in VEH)
                    parts.append(read(physical + 0x1D0, PHYS))
                if mgr:
                    mb = read(mgr, MGR)
                    ev = struct.unpack_from("<I", mb, 0xBD0)[0]
                    parts += [mb, read(ev, EVT) if ev else bytes(EVT)]
                else:
                    parts.append(bytes(MGR + EVT))
            except OSError:
                errors += 1
                if k32.GetExitCodeProcess(h, ctypes.byref(code)) and code.value != 259:
                    break
                if errors > 2000:
                    break
                continue
            f.write(z.compress(b"".join(parts)))
            rows += 1
        f.write(z.flush())
    meta["rows"], meta["read_errors"] = rows, errors
    with open(out + ".json", "x", encoding="utf-8") as f:
        json.dump(meta, f, indent=1)
    print(json.dumps({"rows": rows, "errors": errors, "drivers": len(drv), "manager": meta["manager"],
                      "manager_hits": len(hits), "out": out}))


main()
