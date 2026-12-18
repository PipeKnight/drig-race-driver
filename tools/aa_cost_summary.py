"""Summarise tools/aa_cost_ab.ps1 runs: per-pass GPU/CPU ms for stage-split runs, frame timing per cell otherwise.

Usage: py -I tools/aa_cost_summary.py OUTROOT [GLOB] [--top N]
Stage-split runs (r-p~...) print the top passes by GPU ms and the lamp span sums; timing runs (r-<cell>~<rep>)
print fps, 1 % low, render/main/gpu ms and the r_submit/r_encode medians per cell, the mean over reps.
Windows count only after the last warm-up Done / race_start mark, the first stage-split window and the
first two timing windows are dropped. A gpu_pass value is a mean over the frames in which that pass name
ran, so a sum over names is a per-frame cost only when each name runs every frame (docs/GRAPHICS_AA_COST.md)."""
import collections, glob, os, re, statistics as st, sys

args = [a for a in sys.argv[1:] if not a.startswith("--")]
top = int(sys.argv[sys.argv.index("--top") + 1]) if "--top" in sys.argv else 10
if "--top" in sys.argv: args.remove(str(top))
root = args[0] if args else "local/aa-cost"
pattern = args[1] if len(args) > 1 else "r-*"


def race_lines(d):
    try:
        lines = open(os.path.join(d, "stdout.log"), encoding="utf-8", errors="replace").read().splitlines()
    except OSError:
        return []
    marks = [i for i, l in enumerate(lines) if "reason=race_start" in l or "pipeline_warmup phase=Done" in l]
    return lines[max(marks) if marks else 0:]


cells = collections.defaultdict(list)
for d in sorted(glob.glob(os.path.join(root, pattern))):
    name = os.path.basename(d)[2:]
    if name.startswith("shots~"):
        continue
    lines = race_lines(d)
    if name.startswith("p~"):
        g, c, wins = collections.defaultdict(list), collections.defaultdict(list), 0
        for l in lines:
            if l.startswith("gpu_window"):
                wins += 1
            m = re.match(r"gpu_pass rank=\d+ gpu_ms=([\d.]+) .* cpu_ms=([\d.]+) name=(.*)", l)
            if m and wins > 1:
                g[m.group(3)].append(float(m.group(1))); c[m.group(3)].append(float(m.group(2)))
        mean = lambda v: sum(v) / len(v)
        rows = sorted(g, key=lambda k: -mean(g[k]))
        total = sum(mean(g[k]) for k in rows if "/" not in k)
        print(f"{name} windows={max(0, wins - 1)} top-level-gpu-sum={total:.2f} ms")
        for k in rows[:top]:
            print(f"  {mean(g[k]):6.3f} gpu  {mean(c[k]):6.3f} cpu  {k}")
        for pre in ("lamp_backing", "lamp_stock", "lamp_cover"):
            ks = [k for k in g if k.split("/")[-1].startswith(pre)]
            if ks:
                print(f"  SUM {pre}: gpu {sum(mean(g[k]) for k in ks):.3f} cpu {sum(mean(c[k]) for k in ks):.3f} names {len(ks)}")
        continue
    cell = name.rsplit("~", 1)[0]
    rows = []
    for l in lines:
        if l.startswith("frame_stats ") and "sim_ticks_per_s=" in l:
            kv = dict(re.findall(r"(\w+)=(\S+)", l))
            try:
                if float(kv.get("sim_ticks_per_s", 0)) > 0:
                    rows.append(kv)
            except ValueError:
                pass
    rows = rows[2:]
    if not rows:
        cells[cell].append(None)
        continue
    hist = collections.Counter()
    for r in rows:
        for b, n in re.findall(r"(\d+(?:\.\d+)?):(\d+)", r.get("ft_hist", "")):
            hist[float(b)] += int(n)
    total, low, acc = sum(hist.values()), None, 0
    for b in sorted(hist, reverse=True):
        acc += hist[b]
        if total and acc >= total * 0.01:
            low = 1000 / b
            break
    num = lambda k: st.median(float(r[k]) for r in rows if k in r) if any(k in r for r in rows) else float("nan")
    cells[cell].append(dict(fps=sum(float(r["frames"]) for r in rows) / len(rows), low=low, render=num("render_ms"),
                            main=num("main_ms"), gpu=num("gpu_ms"), rsub=num("r_submit"), renc=num("r_encode")))
if cells:
    print("cell | fps | 1%low | render_ms | main_ms | gpu_ms | r_submit | r_encode | per-rep fps")
for cell in sorted(cells):
    rs = [r for r in cells[cell] if r]
    if not rs:
        print(cell, "| no race windows")
        continue
    m = lambda k: st.mean(r[k] for r in rs if r[k] is not None) if any(r[k] is not None for r in rs) else float("nan")
    print(f"{cell} | {m('fps'):.1f} | {m('low'):.1f} | {m('render'):.2f} | {m('main'):.2f} | {m('gpu'):.2f} | "
          f"{m('rsub'):.2f} | {m('renc'):.2f} | " + "/".join(f"{r['fps']:.1f}" for r in rs))
