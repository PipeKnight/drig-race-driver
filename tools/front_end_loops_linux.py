#!/usr/bin/env python3
"""Front-end loop memory check on Linux (backlog row 566, docs/FRONT_END_FLOW.md section 5).

Runs `grid-app --menu` in one process, Menu -> Loading -> Race -> Loading -> Menu, RACES
times, like tools/front_end_loops.ps1, and samples the process at every menu from outside:
private memory (smaps_rollup), its split by kind of mapping, open files, threads and the GPU memory
nvidia-smi gives this process. `used` is what glibc's heap holds for live blocks (all libraries),
`live` the Rust part of it (feature mem-attrib). Prints one table and the slope over the last half.

    python3 -I tools/front_end_loops_linux.py --exe target/release/grid-app --races 25
"""
import argparse, os, re, subprocess, sys, time


def smaps(pid):
    out = {}
    try:
        with open(f"/proc/{pid}/smaps_rollup") as f:
            for line in f:
                m = re.match(r"(\w+):\s+(\d+) kB", line)
                if m:
                    out[m[1]] = int(m[2]) / 1024
    except OSError:
        pass
    return out


def regions(pid):
    """Resident anonymous MB by kind of mapping: `heap` the main malloc heap, `arena` glibc's
    64 MB-aligned thread heaps, `mmap` other unnamed mappings, `file` private pages of files."""
    out, kind = dict(heap=0.0, arena=0.0, mmap=0.0, file=0.0), "file"
    try:
        with open(f"/proc/{pid}/smaps") as f:
            for line in f:
                if m := re.match(r"([0-9a-f]+)-([0-9a-f]+) \S+ \S+ \S+ \d+\s*(.*)", line):
                    lo, hi, name = int(m[1], 16), int(m[2], 16), m[3].strip()
                    thread_heap = lo % (64 << 20) == 0 and hi - lo <= 64 << 20
                    kind = "heap" if name == "[heap]" else "file" if name else "arena" if thread_heap else "mmap"
                elif line.startswith("Anonymous:"):
                    out[kind] += int(line.split()[1]) / 1024
    except OSError:
        pass
    return out


def gpu_mb(pid):
    """GPU memory of the process: graphics clients show only in the full query."""
    try:
        text = subprocess.run(["nvidia-smi", "-q", "-d", "PIDS"], capture_output=True, text=True, timeout=20).stdout
    except (OSError, subprocess.TimeoutExpired):
        return 0.0
    m = re.search(rf"Process ID\s*:\s*{pid}\b.*?Used GPU Memory\s*:\s*(\d+) MiB", text, re.S)
    return float(m[1]) if m else 0.0


def sample(pid):
    s = smaps(pid)
    try:
        files = len(os.listdir(f"/proc/{pid}/fd"))
        threads = len(os.listdir(f"/proc/{pid}/task"))
    except OSError:
        files = threads = 0
    return dict(private=s.get("Private_Clean", 0) + s.get("Private_Dirty", 0), anon=s.get("Anonymous", 0),
                swap=s.get("Swap", 0), **regions(pid), files=files, threads=threads, gpu=gpu_mb(pid))


def slope(values):
    """Least-squares growth per race over the last half."""
    v = values[len(values) // 2:]
    n = len(v)
    if n < 2:
        return 0.0
    mx, my = (n - 1) / 2, sum(v) / n
    return sum((i - mx) * (y - my) for i, y in enumerate(v)) / sum((i - mx) ** 2 for i in range(n))


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--exe", default="target/release/grid-app")
    p.add_argument("--races", type=int, default=25)
    p.add_argument("--ticks", type=int, default=300)
    p.add_argument("--out", default="local/front-end-loops")
    p.add_argument("--minutes", type=float, default=25, help="stop the run after this long")
    p.add_argument("--limit", type=float, default=10, help="allowed growth, MB per race over the last half")
    a = p.parse_args()
    root = os.environ["GRID_GAME_ROOT"]
    data = os.path.join(os.path.abspath(a.out), "data")
    os.makedirs(data, exist_ok=True)
    with open(os.path.join(data, "settings.ini"), "w") as f:
        f.write(f"[sound]\neffects = 0\n[front_end]\nshow = off\n[game]\nroot = {root}\n")
    env = dict(os.environ, GRID_MENU_AUTO=str(a.ticks), GRID_AUTOPILOT="1", GRID_MENU_LOOPS=str(a.races))
    env.setdefault("DISPLAY", ":0")
    log_path = os.path.join(a.out, "grid-app.log")
    rows, verdict, start, shaders = [], "", time.time(), 0
    with open(log_path, "w") as log, open(log_path + ".err", "w") as err:
        app = subprocess.Popen([os.path.abspath(a.exe), "--menu", "--data-dir", data], env=env,
                               stdout=subprocess.PIPE, stderr=err, text=True, errors="replace")
        # A silent hang must end too: the reader below blocks on the pipe.
        import threading
        timer = threading.Timer(a.minutes * 60, app.kill)
        timer.start()
        for line in app.stdout:
            log.write(line)
            if "front_end_loops version=1 event=menu" in line:
                r = sample(app.pid)
                r["t"] = time.time() - start
                r["used"] = float(m[1]) if (m := re.search(r"heap_alloc_mb=([\d.]+)", line)) else 0.0
                r["live"] = float(m[1]) if (m := re.search(r"live_mb=([\d.]+)", line)) else 0.0
                r["tags"] = m[1] if (m := re.search(r"live_tags=(\S+)", line)) else ""
                rows.append(r)
            elif line.startswith("shader_error "):
                shaders += 1
            elif "front_end_loops version=1 races=" in line:
                verdict = line.strip()
        code = app.wait()
        timer.cancel()
    keys = ["t", "private", "anon", "swap", "heap", "arena", "mmap", "file", "used", "live", "gpu", "files", "threads"]
    print("race " + " ".join(f"{k:>8}" for k in keys))
    for i, r in enumerate(rows):
        print(f"{i:4} " + " ".join(f"{r[k]:8.0f}" for k in keys) + ("  " + r["tags"] if r["tags"] else ""))
    grow = {k: slope([r[k] for r in rows]) for k in keys[1:]}
    ok = not shaders and len(rows) == a.races + 1 and grow["private"] <= a.limit and grow["gpu"] <= a.limit
    print("per race over the last half: " + " ".join(f"{k}={v:+.2f}" for k, v in grow.items()))
    print(f"front_end_loops_linux exit={code} races={len(rows) - 1} shader_errors={shaders} verdict={'pass' if ok else 'fail'} log={log_path}")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
