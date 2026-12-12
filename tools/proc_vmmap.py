"""Snapshot another process's committed address space by region type, owner module and allocation size (a VMMap-like attribution)."""
# Usage:
#   py -I tools/proc_vmmap.py snap --pid N --out snap.json      one snapshot, prints a summary
#   py -I tools/proc_vmmap.py diff a.json b.json                 what grew between two snapshots
#   snap --resident adds resident (working-set) bytes per allocation (QueryWorkingSetEx);
#   snap --peek N samples printable strings from the N largest private allocations of 256 MiB or more.
# Reads the target with OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ) and VirtualQueryEx;
# it does not suspend or modify the process. Windows only.
import argparse
import collections
import ctypes
import ctypes.wintypes as wt
import json
import sys

MEM_COMMIT, MEM_RESERVE = 0x1000, 0x2000
TYPES = {0x20000: 'private', 0x40000: 'mapped', 0x1000000: 'image'}
PROT = {0x01: 'NA', 0x02: 'R', 0x04: 'RW', 0x08: 'WC', 0x10: 'X', 0x20: 'RX', 0x40: 'RWX', 0x80: 'WCX'}
MB = 1 << 20


class MBI(ctypes.Structure):
    _fields_ = [('BaseAddress', ctypes.c_uint64), ('AllocationBase', ctypes.c_uint64),
                ('AllocationProtect', wt.DWORD), ('PartitionId', wt.WORD), ('RegionSize', ctypes.c_uint64),
                ('State', wt.DWORD), ('Protect', wt.DWORD), ('Type', wt.DWORD)]


def prot_name(p):
    base = PROT.get(p & 0xFF, hex(p & 0xFF))
    if p & 0x100:
        base += '+G'
    if p & 0x200:
        base += '+NC'
    if p & 0x400:
        base += '+WCB'
    return base


class WSX(ctypes.Structure):
    _fields_ = [('VirtualAddress', ctypes.c_uint64), ('VirtualAttributes', ctypes.c_uint64)]


def resident_bytes(psapi, h, start, size):
    pages = size // 4096
    done, total = 0, 0
    while done < pages:
        n = min(pages - done, 1 << 16)
        arr = (WSX * n)()
        for i in range(n):
            arr[i].VirtualAddress = start + (done + i) * 4096
        if psapi.QueryWorkingSetEx(h, arr, ctypes.sizeof(arr)):
            total += sum(1 for e in arr if e.VirtualAttributes & 1)
        done += n
    return total * 4096


def peek(k32, h, base, reserved, committed_ranges, samples=256):
    import re
    strings = collections.Counter()
    zero_pages = read_pages = 0
    best = []
    buf = ctypes.create_string_buffer(4096)
    got = ctypes.c_size_t()
    step = max(1, sum(r[1] for r in committed_ranges) // 4096 // samples)
    for start, size in committed_ranges:
        for off in range(0, size, step * 4096):
            if k32.ReadProcessMemory(h, ctypes.c_uint64(start + off), buf, 4096, ctypes.byref(got)):
                read_pages += 1
                data = buf.raw
                if data.count(0) == 4096:
                    zero_pages += 1
                runs = re.findall(rb'[ -~]{6,}', data)
                for m in runs:
                    strings[m[:48].decode('ascii')] += 1
                if runs:
                    best.append((sum(map(len, runs)), ' | '.join(r.decode('ascii') for r in runs)[:2000]))
    best.sort(key=lambda t: -t[0])
    return {'read_pages': read_pages, 'zero_pages': zero_pages, 'strings': strings.most_common(20),
            'pages': [t[1] for t in best[:4]]}


def scan(pid, resident=False, peek_n=0):
    k32 = ctypes.WinDLL('kernel32', use_last_error=True)
    k32.ReadProcessMemory.argtypes = [wt.HANDLE, ctypes.c_uint64, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]
    psapi = ctypes.WinDLL('psapi', use_last_error=True)
    k32.OpenProcess.restype = wt.HANDLE
    k32.VirtualQueryEx.argtypes = [wt.HANDLE, ctypes.c_uint64, ctypes.POINTER(MBI), ctypes.c_size_t]
    k32.VirtualQueryEx.restype = ctypes.c_size_t
    psapi.GetMappedFileNameW.argtypes = [wt.HANDLE, ctypes.c_uint64, wt.LPWSTR, wt.DWORD]
    psapi.QueryWorkingSetEx.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.DWORD]
    h = k32.OpenProcess(0x0400 | 0x0010, False, pid)
    if not h:
        sys.exit(f'OpenProcess({pid}) failed: {ctypes.get_last_error()}')
    allocs = {}
    addr, mbi, buf = 0, MBI(), ctypes.create_unicode_buffer(1024)
    names = {}
    while addr < 0x7FFFFFFF0000:
        if not k32.VirtualQueryEx(h, addr, ctypes.byref(mbi), ctypes.sizeof(mbi)):
            break
        size = mbi.RegionSize
        if mbi.State in (MEM_COMMIT, MEM_RESERVE):
            base = mbi.AllocationBase
            a = allocs.get(base)
            if a is None:
                kind = TYPES.get(mbi.Type, hex(mbi.Type))
                name = ''
                if kind != 'private':
                    if base not in names:
                        n = psapi.GetMappedFileNameW(h, base, buf, 1024)
                        names[base] = buf.value.rsplit('\\', 1)[-1] if n else ''
                    name = names[base]
                a = allocs[base] = {'type': kind, 'name': name, 'alloc_prot': prot_name(mbi.AllocationProtect),
                                    'reserved': 0, 'committed': 0, 'prot': collections.Counter(), 'ranges': []}
            a['reserved'] += size
            if mbi.State == MEM_COMMIT:
                a['committed'] += size
                a['prot'][prot_name(mbi.Protect)] += size
                if mbi.Protect & 0xFF not in (0x01,) and not mbi.Protect & 0x100:
                    a['ranges'].append((mbi.BaseAddress, size))
        addr = mbi.BaseAddress + size
    if resident:
        for a in allocs.values():
            a['resident'] = sum(resident_bytes(psapi, h, st, sz) for st, sz in a['ranges'])
    if peek_n:
        big = sorted((a for a in allocs.values() if a['type'] == 'private' and a['reserved'] >= 256 * MB),
                     key=lambda a: -a['committed'])[:peek_n]
        for a in big:
            a['peek'] = peek(k32, h, 0, a['reserved'], a['ranges'])
    k32.CloseHandle(h)
    for a in allocs.values():
        a['prot'] = dict(a['prot'])
        del a['ranges']
    return {f'{b:#x}': a for b, a in allocs.items()}


def bucket(n):
    for lim, name in ((64 << 10, '<64K'), (1 * MB, '64K-1M'), (4 * MB, '1-4M'), (16 * MB, '4-16M'),
                      (64 * MB, '16-64M'), (256 * MB, '64-256M')):
        if n < lim:
            return name
    return '>=256M'


def summary(allocs, top=25):
    by_type = collections.Counter()
    by_name = collections.Counter()
    by_bucket = collections.defaultdict(lambda: [0, 0])
    by_prot = collections.Counter()
    for a in allocs.values():
        c = a['committed']
        by_type[a['type']] += c
        if a['type'] != 'private':
            by_name[f"{a['type']}:{a['name']}"] += c
        else:
            b = by_bucket[bucket(c)]
            b[0] += 1
            b[1] += c
            for p, s in a['prot'].items():
                by_prot[p] += s
    out = ['committed_mb ' + ' '.join(f'{t}={v / MB:.0f}' for t, v in by_type.most_common())]
    out.append('private_by_alloc_size ' + ' '.join(f'{k}:n={v[0]},mb={v[1] / MB:.0f}' for k, v in sorted(by_bucket.items(), key=lambda kv: -kv[1][1])))
    out.append('private_by_protect ' + ' '.join(f'{p}={v / MB:.0f}' for p, v in by_prot.most_common() if v >= MB))
    out.append('mapped_image_top ' + ' '.join(f'{n}={v / MB:.0f}' for n, v in by_name.most_common(12)))
    cls = collections.defaultdict(lambda: [0, 0, 0])
    for a in allocs.values():
        if a['type'] != 'private':
            k = a['type']
        elif any('WCB' in p for p in a['prot']):
            k = 'private_writecombined'
        elif a['reserved'] >= 256 * MB:
            k = 'private_arena_256M+'
        elif a['reserved'] == 0xFD0000:
            k = 'private_heap_segment_0xFD0000'
        else:
            k = 'private_other'
        c = cls[k]
        c[0] += 1
        c[1] += a['committed']
        c[2] += a.get('resident', 0)
    out.append('classes ' + ' '.join(f'{k}:n={v[0]},committed={v[1] / MB:.0f},resident={v[2] / MB:.0f}' for k, v in sorted(cls.items())))
    for b, a in allocs.items():
        if 'peek' in a:
            p = a['peek']
            out.append(f"peek {b} committed={a['committed'] / MB:.0f} read={p['read_pages']} zero={p['zero_pages']} strings=" + ' | '.join(f'{s}x{n}' for s, n in p['strings']))
    big = sorted(((a['committed'], b, a) for b, a in allocs.items() if a['type'] == 'private'), key=lambda t: -t[0])[:top]
    out.append('largest_private ' + ' '.join(f"{b}:{c / MB:.0f}/{a['reserved'] / MB:.0f}{'/' + ','.join(a['prot'])}" for c, b, a in big))
    return '\n'.join(out)


def diff(a, b, top=25):
    grown = []
    for k, v in b.items():
        before = a.get(k, {}).get('committed', 0)
        if v['committed'] != before:
            grown.append((v['committed'] - before, k, v, k in a))
    gone = sum(v['committed'] for k, v in a.items() if k not in b)
    new_allocs = [g for g in grown if not g[3]]
    sizes = collections.Counter()
    for d, _, v, _ in new_allocs:
        sizes[(v['type'], bucket(v['committed']), ','.join(sorted(v['prot'])))] += d
    out = [f"delta_mb total={sum(g[0] for g in grown) / MB - gone / MB:.0f} new_allocs={len(new_allocs)}:{sum(g[0] for g in new_allocs) / MB:.0f} "
           f"grown_existing={sum(g[0] for g in grown if g[3]) / MB:.0f} freed={gone / MB:.0f}"]
    out.append('new_by_kind ' + ' '.join(f'{t}/{s}/{p}={v / MB:.0f}' for (t, s, p), v in sizes.most_common(12)))
    grown.sort(key=lambda g: -g[0])
    out.append('top_growth ' + ' '.join(f"{k}:{d / MB:+.0f}({v['type']}{':' + v['name'] if v['name'] else ''},{'new' if not e else 'old'})" for d, k, v, e in grown[:top]))
    return '\n'.join(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest='cmd', required=True)
    s = sub.add_parser('snap')
    s.add_argument('--pid', type=int, required=True)
    s.add_argument('--out')
    s.add_argument('--resident', action='store_true')
    s.add_argument('--peek', type=int, default=0)
    d = sub.add_parser('diff')
    d.add_argument('a')
    d.add_argument('b')
    args = ap.parse_args()
    if args.cmd == 'snap':
        allocs = scan(args.pid, args.resident, args.peek)
        if args.out:
            with open(args.out, 'w', encoding='utf-8') as f:
                json.dump(allocs, f)
        print(summary(allocs))
    else:
        with open(args.a, encoding='utf-8') as f:
            a = json.load(f)
        with open(args.b, encoding='utf-8') as f:
            b = json.load(f)
        print(diff(a, b))


if __name__ == '__main__':
    main()
