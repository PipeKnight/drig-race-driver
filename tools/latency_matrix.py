"""Latency matrix summary: medians of latency_stats windows per cell (row 467, tools/latency_matrix.ps1).

usage: py -I tools/latency_matrix.py CELL=RUN_DIR[;RUN_DIR...] ...
Each RUN_DIR holds the stdout.log of one GRID_LATENCY_TRACE run. Per cell it
prints the median over all windows but each run's first two of p50, p99 and
the stage means, the median fps of the frame_stats lines, and the frame_setup
line's present mode and frame latency (to confirm what the window used).
"""
import re
import statistics
import sys

FIELDS = ['p50_ms', 'p99_ms', 'tick', 'main', 'pace', 'wait', 'acquire', 'submit', 'present']


def windows(log):
    stats, fps, setup = [], [], ''
    with open(log, encoding='utf-8', errors='replace') as f:
        for line in f:
            if line.startswith('latency_stats '):
                stats.append({k: float(v) for k, v in re.findall(r'(\w+)=([-\d.na]+)', line) if k != 'version'})
            elif line.startswith('frame_stats ') and (m := re.search(r'\bfps=([\d.]+)', line)):
                fps.append(float(m[1]))
            elif line.startswith('frame_setup ') and not setup:
                setup = ' '.join(re.findall(r'(?:present_mode|frame_latency)=\S+', line))
    return stats[2:], fps[2:], setup


def median(values):
    values = [v for v in values if v == v]
    return statistics.median(values) if values else float('nan')


def main(argv):
    for arg in argv:
        cell, dirs = arg.split('=', 1)
        all_stats, all_fps, setups = [], [], set()
        for d in dirs.split(';'):
            stats, fps, setup = windows(f'{d}/stdout.log')
            all_stats += stats
            all_fps += fps
            setups.add(setup)
        cols = ' '.join(f'{k}={median(w.get(k, float("nan")) for w in all_stats):.2f}' for k in FIELDS)
        print(f'cell {cell:18} windows={len(all_stats):3} fps={median(all_fps):.1f} {cols} [{"; ".join(sorted(setups))}]')


if __name__ == '__main__':
    main(sys.argv[1:])
