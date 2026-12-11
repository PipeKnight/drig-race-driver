"""Count present stalls in phone logs: frame_stats windows whose slowest render frame spent long in r_present.

Usage: py -I tools/phone_present_stalls.py [--ms 150] [--list] PATH [PATH ...]
Each PATH is a phone log-*.txt (Download/GRID-Reassembly) or a folder searched recursively for them, such as
local/android-bench. Per log it prints the revision (file name suffix), the baked shadow filter (`shadow_layout
... filter=N`), the frame_stats windows and seconds, and the windows whose `rworst` r_present (vkQueuePresentKHR,
field 11 of render_ms/r_meshes/.../r_present/r_cleanup, frame_split.rs worst_field) is at least --ms, with the
largest one. --list adds each stall's log time. Ends with totals per filter and one verdict line: "stalls" when any
log has one. This is the count behind F997 (filter 3 runs stalled for ~0.4 s, filter 1 runs never did; L25).
Read-only; prints no log lines.
"""
import argparse
import collections
import pathlib
import re

LINE = re.compile(r'^\[\s*([0-9.]+)\]\s+frame_stats\s.*?\brworst=([0-9./]+)')
FILTER = re.compile(r'shadow_layout patched=true .*?\bfilter=(\d+)')
PRESENT = 10  # index of r_present in rworst


def logs(paths):
    for p in map(pathlib.Path, paths):
        if p.is_dir():
            yield from sorted(p.rglob('log-*.txt'))
        else:
            yield p


def scan(path, ms):
    filt, windows, first, last, stalls = '?', 0, None, None, []
    with open(path, encoding='utf-8', errors='replace') as f:
        for line in f:
            m = FILTER.search(line)
            if m:
                filt = m.group(1)
                continue
            m = LINE.match(line)
            if not m:
                continue
            t = float(m.group(1))
            parts = m.group(2).split('/')
            if len(parts) <= PRESENT:
                continue
            windows += 1
            first = t if first is None else first
            last = t
            present = float(parts[PRESENT])
            if present >= ms:
                stalls.append((t, present))
    return filt, windows, (last - first) if windows else 0.0, stalls


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--ms', type=float, default=150.0, help='r_present threshold in ms (default 150)')
    ap.add_argument('--list', action='store_true', help='print every stall time')
    ap.add_argument('paths', nargs='+')
    a = ap.parse_args()
    totals = collections.defaultdict(lambda: [0, 0, 0.0, 0])  # runs, runs with stalls, seconds, stalls
    any_stall = False
    for path in logs(a.paths):
        filt, windows, secs, stalls = scan(path, a.ms)
        if windows == 0:
            continue
        rev = path.stem.rsplit('-', 1)[-1][:8]
        worst = max((p for _, p in stalls), default=0.0)
        print(f'{path}  rev={rev} filter={filt} windows={windows} s={secs:.0f} stalls={len(stalls)} max_ms={worst:.1f}')
        if a.list and stalls:
            print('   ' + ' '.join(f'{t:.1f}s:{p:.0f}' for t, p in stalls))
        t = totals[filt]
        t[0] += 1
        t[1] += bool(stalls)
        t[2] += secs
        t[3] += len(stalls)
        any_stall |= bool(stalls)
    for filt, (runs, bad, secs, n) in sorted(totals.items()):
        print(f'filter={filt}: {n} stalls >= {a.ms:.0f} ms in {bad} of {runs} runs ({secs:.0f} s)')
    print('VERDICT ' + ('stalls' if any_stall else 'none') + f' (r_present >= {a.ms:.0f} ms)')


if __name__ == '__main__':
    main()
