"""Read-only board of the build, gpu and push locks: holders, queues and the history of holds.

    py -I tools/lock_board.py                      # page on http://127.0.0.1:8765/, refreshes itself
    py -I tools/lock_board.py --port 8770          # another port
    py -I tools/lock_board.py --text [--hours 24] [--limit 30]   # prints once and exits
    py -I tools/lock_board.py --json [--hours 24]  # the same state as JSON (tests, scripts)

Reads each lock root of tools/build_lock.ps1 (C:\\cargo-build\\build-lock, gpu-lock and push-lock;
GRID_BUILD_LOCK_ROOT, GRID_GPU_LOCK_ROOT and GRID_PUSH_LOCK_ROOT as there): `lock` (the holder's
record; the build lock's night slots add `lock.2` and `lock.3`), `queue\\*.json` (the waiters), `history.jsonl` (one event per line: queued, acquired,
released with exit code and outcome, left-queue, killed-at-limit, dead-holder-cleared) and
`holds.log`, plus the build root's `timeouts.log`. It never writes, deletes or locks anything
there. A hold that a client older than history.jsonl released appears from holds.log as
"released (outcome unknown)"; a wrapper or watchdog line in timeouts.log marks it killed at the
limit. Outcomes: ok, failed, error, next-round (push_main gave the push lock back for another
round), released (no exit code given), killed-at-limit, dead-holder-cleared (the holder died
and the next holder found its lock), abandoned (holder or waiter gone without a record),
timed-out-in-queue, left-queue, dead-in-queue. Windows only for the process checks (ctypes);
Python standard library only. Self-test: tools/lock_board_test.py.
"""

import argparse
import ctypes
import json
import os
import re
import sys
import threading
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

KINDS = ("push", "build", "gpu")
UTC = timezone.utc
TERMINAL = ("released", "killed-at-limit", "left-queue")


# ---- inputs ------------------------------------------------------------------------------------

def lock_roots(env=None):
    """Lock roots by kind, resolved as tools/build_lock.ps1 does."""
    env = os.environ if env is None else env
    base = env.get("GRID_BUILD_LOCK_ROOT")
    build = base or r"C:\cargo-build\build-lock"
    gpu = env.get("GRID_GPU_LOCK_ROOT") or (os.path.join(base, "gpu") if base else r"C:\cargo-build\gpu-lock")
    push = env.get("GRID_PUSH_LOCK_ROOT") or (os.path.join(base, "push") if base else r"C:\cargo-build\push-lock")
    return {"push": Path(push), "build": Path(build), "gpu": Path(gpu)}


def parse_time(text):
    """A .NET round-trip ('o') or ISO time as an aware UTC datetime; None if it does not parse."""
    if not text or not isinstance(text, str):
        return None
    t = text.strip()
    m = re.match(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(?:\.(\d+))?(Z|[+-]\d\d:\d\d)?$", t)
    if not m:
        return None
    frac = (m.group(2) or "0")[:6].ljust(6, "0")
    zone = m.group(3) or "Z"
    try:
        dt = datetime.fromisoformat(f"{m.group(1)}.{frac}{'+00:00' if zone == 'Z' else zone}")
    except ValueError:
        return None
    return dt.astimezone(UTC)


def read_text(path):
    """File text, shared with writers (Python opens with read and write share); '' if missing."""
    try:
        with open(path, "rb") as f:
            return f.read().decode("utf-8", "replace")
    except OSError:
        return ""


def read_record(path):
    text = read_text(path).strip().lstrip("\ufeff")
    if not text:
        return None
    try:
        r = json.loads(text)
        return r if isinstance(r, dict) else None
    except ValueError:
        return None


def read_events(root):
    events = []
    for line in read_text(Path(root) / "history.jsonl").splitlines():
        line = line.strip().lstrip("\ufeff")
        if not line:
            continue
        try:
            ev = json.loads(line)
        except ValueError:
            continue  # a line being written, or damaged
        if isinstance(ev, dict) and ev.get("event"):
            events.append(ev)
    return events


def read_holds_log(root, kind):
    """holds.log lines: release time, pid, seconds held, limit, purpose, worktree[, build overlap]."""
    out = []
    for line in read_text(Path(root) / "holds.log").splitlines():
        cols = line.rstrip("\r").split("\t")
        if len(cols) < 6:
            continue
        ts = parse_time(cols[0])
        try:
            pid, held = int(cols[1]), int(float(cols[2]))
        except ValueError:
            continue
        if not ts:
            continue
        try:
            limit = float(cols[3])
        except ValueError:
            limit = None
        out.append({"kind": kind, "ts": ts, "pid": pid, "hold_s": held, "limit_min": limit,
                    "purpose": cols[4], "worktree": cols[5],
                    "build_overlap_s": int(cols[6]) if len(cols) > 6 and cols[6].strip().isdigit() else None})
    return out


TIMEOUT_RE = re.compile(r"^(\S+) (wrapper|watchdog): pid (\d+) \[(.*)\] in (.*?) (?:reached its limit of ([\d.]+) min|held the( \w+)? lock ([\d.]+) min, limit ([\d.]+) min)")


def read_timeouts(build_root):
    out = []
    for line in read_text(Path(build_root) / "timeouts.log").splitlines():
        m = TIMEOUT_RE.match(line.strip())
        if not m or not parse_time(m.group(1)):
            continue
        who = m.group(2)
        kind = (m.group(7) or " build").strip() if who == "watchdog" else None
        limit = m.group(6) if who == "wrapper" else m.group(9)
        out.append({"ts": parse_time(m.group(1)), "who": who, "pid": int(m.group(3)), "purpose": m.group(4),
                    "worktree": m.group(5), "kind": kind, "limit_min": float(limit) if limit else None,
                    "held_min": float(m.group(8)) if m.group(8) else None})
    return out


# ---- processes (read-only) ---------------------------------------------------------------------

class _FileTime(ctypes.Structure):
    _fields_ = [("lo", ctypes.c_uint32), ("hi", ctypes.c_uint32)]


def process_start(pid):
    """(state, start): state 'alive', 'gone' or 'unknown' (no access); start as UTC datetime or None."""
    if os.name != "nt":
        try:
            os.kill(int(pid), 0)
            return "alive", None
        except ProcessLookupError:
            return "gone", None
        except OSError:
            return "unknown", None
    try:
        pid = int(pid)
    except (TypeError, ValueError):
        return "gone", None
    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    k32.OpenProcess.restype = ctypes.c_void_p
    k32.OpenProcess.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
    k32.GetProcessTimes.argtypes = [ctypes.c_void_p] + [ctypes.POINTER(_FileTime)] * 4
    k32.GetExitCodeProcess.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_uint32)]
    k32.CloseHandle.argtypes = [ctypes.c_void_p]
    h = k32.OpenProcess(0x1000, 0, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
    if not h:
        return ("unknown", None) if ctypes.get_last_error() == 5 else ("gone", None)
    try:
        code = ctypes.c_uint32()
        if k32.GetExitCodeProcess(h, ctypes.byref(code)) and code.value != 259:  # STILL_ACTIVE
            return "gone", None
        times = [_FileTime() for _ in range(4)]
        if not k32.GetProcessTimes(h, *[ctypes.byref(t) for t in times]):
            return "alive", None
        ft = (times[0].hi << 32) | times[0].lo
        return "alive", datetime(1601, 1, 1, tzinfo=UTC) + timedelta(microseconds=ft // 10)
    finally:
        k32.CloseHandle(h)


def record_alive(rec, probe=process_start):
    """True when the record's process still runs (same start time when the record has one)."""
    if not rec or not rec.get("pid"):
        return False
    state, start = probe(rec["pid"])
    if state == "gone":
        return False
    want = parse_time(rec.get("pid_start"))
    if state == "alive" and start and want:
        return abs((start - want).total_seconds()) < 2
    return True


# ---- state -------------------------------------------------------------------------------------

def seconds(a, b):
    return int((b - a).total_seconds()) if a and b else None


def short_worktree(path):
    p = (path or "").rstrip("\\/")
    return re.split(r"[\\/]", p)[-1] if p else ""


SLOT_FILES = ("lock", "lock.2", "lock.3")  # build slots; gpu and push have only `lock`


def current_lock(kind, root, now, probe):
    """State of one lock. `holders` lists every slot holder (the build lock has up to 3 at
    night: lock, lock.2, lock.3; an all-slots holder appears once); `holder` is the first live
    one (or the first stale one), as before; status is held if any holder lives."""
    out = {"kind": kind, "root": str(root), "status": "free", "holder": None, "holders": [], "queue": []}
    seen = set()
    for slot, name in enumerate(SLOT_FILES if kind == "build" else SLOT_FILES[:1], 1):
        holder = read_record(root / name)
        if not holder:
            continue
        key = holder.get("id") or (holder.get("pid"), holder.get("started_utc"))
        if key in seen:
            continue
        seen.add(key)
        alive = record_alive(holder, probe)
        started = parse_time(holder.get("started_utc"))
        deadline = parse_time(holder.get("deadline_utc"))
        out["holders"].append({
            "id": holder.get("id"), "pid": holder.get("pid"), "purpose": holder.get("purpose"),
            "worktree": holder.get("worktree"), "priority": bool(holder.get("priority")),
            "limit_min": holder.get("hold_minutes"), "started_utc": holder.get("started_utc"),
            "held_s": seconds(started, now), "wait_s": seconds(parse_time(holder.get("queued_utc")), started),
            "over_s": seconds(deadline, now) if deadline and now > deadline else 0,
            "watchdog_pid": holder.get("watchdog_pid"), "alive": alive,
            "slot": "all" if holder.get("all_slots") else slot})
    if out["holders"]:
        live = [h for h in out["holders"] if h["alive"]]
        out["status"] = "held" if live else "stale"
        out["holder"] = (live or out["holders"])[0]
    qdir = root / "queue"
    try:
        files = sorted(p for p in qdir.iterdir() if p.suffix == ".json")
    except OSError:
        files = []
    for f in files:
        rec = read_record(f)
        if not rec:
            continue
        out["queue"].append({
            "id": rec.get("id"), "pid": rec.get("pid"), "purpose": rec.get("purpose"),
            "worktree": rec.get("worktree"), "priority": bool(rec.get("priority")),
            "limit_min": rec.get("hold_minutes"), "queued_utc": rec.get("queued_utc"),
            "wait_s": seconds(parse_time(rec.get("queued_utc")), now), "alive": record_alive(rec, probe)})
    live = [q for q in out["queue"] if q["alive"]]
    for i, q in enumerate(live, 1):
        q["position"] = i
    return out


def hold_rows(roots, now, locks, probe):
    """One row per hold from history.jsonl, then holds.log lines no event covers."""
    rows = {}
    order = []
    events = []
    for kind in KINDS:
        for ev in read_events(roots[kind]):
            ev.setdefault("kind", kind)
            events.append(ev)
    events.sort(key=lambda e: parse_time(e.get("ts_utc")) or datetime.min.replace(tzinfo=UTC))
    seen = set()
    for ev in events:
        hid = ev.get("id") or f"{ev.get('kind')}-{ev.get('pid')}-{ev.get('queued_utc')}"
        key = (hid, ev["event"])
        if key in seen and ev["event"] != "queued":
            continue  # two cleaners logged the same dead entry or holder
        seen.add(key)
        r = rows.get(hid)
        if r is None:
            r = rows[hid] = {"id": hid, "kind": ev.get("kind"), "pid": ev.get("pid"), "pid_start": ev.get("pid_start"),
                             "purpose": ev.get("purpose"), "worktree": ev.get("worktree"),
                             "priority": bool(ev.get("priority")), "limit_min": ev.get("limit_min"),
                             "queued_utc": ev.get("queued_utc"), "acquired_utc": None, "ended_utc": None,
                             "wait_s": None, "hold_s": None, "exit_code": None, "outcome": None,
                             "note": None, "source": "history"}
            order.append(hid)
        ts = ev.get("ts_utc")
        e = ev["event"]
        if e == "queued":
            r["queued_utc"] = r["queued_utc"] or ts
        elif e == "acquired":
            r["acquired_utc"] = ev.get("started_utc") or ts
            r["wait_s"] = ev.get("wait_s")
        elif e in TERMINAL:
            strong = r["outcome"] == "killed-at-limit"
            if not strong:
                r["outcome"] = ev.get("outcome") or ("killed-at-limit" if e == "killed-at-limit" else e)
                r["ended_utc"] = ts
            for k in ("hold_s", "wait_s", "exit_code", "note", "build_overlap_s"):
                if ev.get(k) is not None:
                    r[k] = ev[k]
            if e != "left-queue":
                r["acquired_utc"] = r["acquired_utc"] or ev.get("started_utc")
        elif e == "dead-holder-cleared":
            if r["outcome"] is None:
                r["outcome"] = "dead-holder-cleared"
                r["ended_utc"] = ts
                r["hold_s"] = ev.get("hold_s")
                r["acquired_utc"] = r["acquired_utc"] or ev.get("started_utc")
    live_ids = {}
    for lk in locks:
        for h in lk.get("holders") or ([lk["holder"]] if lk["holder"] else []):
            if h.get("id"):
                live_ids[h["id"]] = "holding" if h.get("alive", lk["status"] == "held") else None
        for q in lk["queue"]:
            if q.get("id"):
                live_ids[q["id"]] = "queued" if q["alive"] else None
    for hid in order:
        r = rows[hid]
        if r["outcome"]:
            continue
        state = live_ids.get(hid)
        if state is None and hid not in live_ids and record_alive({"pid": r["pid"], "pid_start": r["pid_start"]}, probe):
            state = "holding" if r["acquired_utc"] else "queued"
        if state:
            r["outcome"] = state
            if state == "holding":
                r["hold_s"] = seconds(parse_time(r["acquired_utc"]), now)
            else:
                r["wait_s"] = seconds(parse_time(r["queued_utc"]), now)
        else:
            r["outcome"] = "abandoned"
            r["note"] = "holder gone without releasing" if r["acquired_utc"] else "waiter gone from the queue"
    out = [rows[h] for h in order]

    # holds.log lines of older clients, and timeouts.log kills of holds that have no line.
    released = {}
    for r in out:
        if r["ended_utc"] and r["outcome"] not in ("abandoned",):
            released.setdefault((r["kind"], r["pid"]), []).append(parse_time(r["ended_utc"]))
    timeouts = read_timeouts(roots["build"])
    legacy = []
    for kind in KINDS:
        for h in read_holds_log(roots[kind], kind):
            if any(t and abs((t - h["ts"]).total_seconds()) < 15 for t in released.get((kind, h["pid"]), [])):
                continue
            killed = any(t["who"] == "wrapper" and t["pid"] == h["pid"] and 0 <= (h["ts"] - t["ts"]).total_seconds() < 300
                         for t in timeouts)
            legacy.append({"id": f"{kind}-{h['pid']}-log-{h['ts'].isoformat()}", "kind": kind, "pid": h["pid"],
                           "purpose": h["purpose"], "worktree": h["worktree"], "priority": False,
                           "limit_min": h["limit_min"], "queued_utc": None,
                           "acquired_utc": (h["ts"] - timedelta(seconds=h["hold_s"])).isoformat(),
                           "ended_utc": h["ts"].isoformat(), "wait_s": None, "hold_s": h["hold_s"], "exit_code": None,
                           "outcome": "killed-at-limit" if killed else "released (outcome unknown)",
                           "build_overlap_s": h["build_overlap_s"], "note": None, "source": "holds.log"})
    for t in timeouts:
        if t["who"] != "watchdog":
            continue
        kind = t["kind"] if t["kind"] in KINDS else "build"
        if any(abs((parse_time(r["ended_utc"]) - t["ts"]).total_seconds()) < 120
               for r in out if r["kind"] == kind and r["pid"] == t["pid"] and r["outcome"] == "killed-at-limit"):
            continue
        held = int((t["held_min"] or 0) * 60)
        legacy.append({"id": f"{kind}-{t['pid']}-timeout-{t['ts'].isoformat()}", "kind": kind, "pid": t["pid"],
                       "purpose": t["purpose"], "worktree": t["worktree"], "priority": False,
                       "limit_min": t["limit_min"], "queued_utc": None,
                       "acquired_utc": (t["ts"] - timedelta(seconds=held)).isoformat(), "ended_utc": t["ts"].isoformat(),
                       "wait_s": None, "hold_s": held, "exit_code": None, "outcome": "killed-at-limit",
                       "build_overlap_s": None, "note": "watchdog killed the holder", "source": "timeouts.log"})
    return out + legacy


def row_time(r):
    for k in ("ended_utc", "acquired_utc", "queued_utc"):
        t = parse_time(r.get(k))
        if t:
            return t
    return None


def build_state(roots=None, now=None, hours=24.0, probe=process_start):
    roots = roots or lock_roots()
    now = now or datetime.now(UTC)
    locks = [current_lock(k, Path(roots[k]), now, probe) for k in KINDS]
    rows = hold_rows({k: Path(v) for k, v in roots.items()}, now, locks, probe)
    since = now - timedelta(hours=hours) if hours and hours > 0 else None
    keep = []
    for r in rows:
        t = row_time(r)
        if r["outcome"] in ("holding", "queued") or (t and (since is None or t >= since)):
            r["sort_utc"] = t.isoformat() if t else None
            r["worktree_short"] = short_worktree(r.get("worktree"))
            keep.append(r)
    keep.sort(key=lambda r: r["sort_utc"] or "", reverse=True)
    return {"now_utc": now.isoformat(), "hours": hours, "roots": {k: str(v) for k, v in roots.items()},
            "locks": locks, "history": keep}


# ---- text --------------------------------------------------------------------------------------

def fmt_s(s):
    if s is None:
        return "-"
    s = int(s)
    if s < 60:
        return f"{s}s"
    if s < 3600:
        return f"{s // 60}m{s % 60:02d}s"
    return f"{s // 3600}h{(s % 3600) // 60:02d}m"


def fmt_local(text):
    t = parse_time(text)
    return t.astimezone().strftime("%m-%d %H:%M:%S") if t else "-"


def render_text(state, limit=30):
    lines = [f"lock_board: {datetime.fromisoformat(state['now_utc']).astimezone():%Y-%m-%d %H:%M:%S} local"]
    for lk in state["locks"]:
        if lk["status"] == "free":
            lines.append(f"{lk['kind']:<5} free")
        for h in lk.get("holders") or ([lk["holder"]] if lk["holder"] else []):
            tag = "held" if h.get("alive", True) else "STALE (holder gone, lock not released)"
            over = f", OVER LIMIT by {fmt_s(h['over_s'])}" if h.get("over_s") else ""
            slot = f" [slot {h['slot']}]" if lk["kind"] == "build" and h.get("slot") not in (None, 1) else ""
            lines.append(f"{lk['kind']:<5} {tag}: pid {h['pid']} [{h['purpose']}] {short_worktree(h['worktree'])}, "
                         f"{fmt_s(h['held_s'])} of {h['limit_min']} min{over}{slot}")
        for q in lk["queue"]:
            pos = f"{q['position']}." if q.get("position") else "dead"
            prio = " priority" if q["priority"] else ""
            lines.append(f"      {pos} pid {q['pid']} [{q['purpose']}]{prio} {short_worktree(q['worktree'])}, waiting {fmt_s(q['wait_s'])}")
    hist = [r for r in state["history"] if r["outcome"] not in ("holding", "queued")]
    lines.append(f"history: last {state['hours']:g} h, {min(limit, len(hist))} newest of {len(hist)}")
    lines.append(f"  {'ended':<14} {'lock':<5} {'outcome':<26} {'wait':>7} {'hold':>7} {'limit':>5} {'pid':>6}  purpose / worktree")
    for r in hist[:limit]:
        code = f" exit {r['exit_code']}" if r.get("exit_code") not in (None, 0) else ""
        lines.append(f"  {fmt_local(r['ended_utc'] or r['sort_utc']):<14} {r['kind']:<5} {(r['outcome'] + code)[:26]:<26} "
                     f"{fmt_s(r['wait_s']):>7} {fmt_s(r['hold_s']):>7} {r['limit_min'] if r['limit_min'] is not None else '-':>5} "
                     f"{r['pid']:>6}  {(r['purpose'] or '')[:60]} / {r['worktree_short']}")
    counts = {}
    for r in hist:
        counts[r["outcome"]] = counts.get(r["outcome"], 0) + 1
    summary = ", ".join(f"{k} {v}" for k, v in sorted(counts.items(), key=lambda kv: -kv[1]))
    lines.append(f"lock_board: {len(hist)} holds in {state['hours']:g} h{': ' + summary if summary else ''}")
    return "\n".join(lines)


# ---- page --------------------------------------------------------------------------------------

PAGE = r"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Lock board</title>
<style>
:root { --bg:#f6f7f9; --panel:#fff; --text:#1d2330; --muted:#677084; --line:#dfe3ea; --ok:#1f8a4c; --bad:#c23b32;
  --warn:#b7791f; --info:#2f6fd0; --chip:#eef1f5; color-scheme: light; }
@media (prefers-color-scheme: dark) { :root { --bg:#14171c; --panel:#1c2027; --text:#e4e8ef; --muted:#9099aa; --line:#2c323c;
  --ok:#4cc27e; --bad:#ef6b62; --warn:#e0a84a; --info:#6ea2f2; --chip:#262b34; color-scheme: dark; } }
* { box-sizing: border-box; }
body { margin:0; background:var(--bg); color:var(--text); font:14px/1.45 system-ui, "Segoe UI", sans-serif; }
main { max-width: 1280px; margin: 0 auto; padding: 16px; }
header { display:flex; align-items:baseline; gap:12px; flex-wrap:wrap; margin-bottom: 12px; }
h1 { font-size: 20px; margin: 0; } h2 { font-size: 15px; margin: 0 0 8px; }
.muted { color: var(--muted); } .mono { font-family: ui-monospace, Consolas, monospace; font-size: 12.5px; }
.locks { display:grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 12px; margin-bottom: 16px; }
.card { background: var(--panel); border:1px solid var(--line); border-radius: 8px; padding: 12px 14px; min-width: 0; }
.state { font-weight: 600; } .free { color: var(--ok); } .held { color: var(--info); } .stale, .over { color: var(--bad); }
.bar { height: 6px; background: var(--chip); border-radius: 3px; margin: 8px 0 4px; overflow: hidden; }
.bar > div { height: 100%; background: var(--info); } .bar.over > div { background: var(--bad); }
.queue { margin: 8px 0 0; padding: 0; list-style: none; } .queue li { padding: 4px 0; border-top: 1px dashed var(--line); }
.purpose { overflow-wrap: anywhere; }
.queue .purpose, td.purpose { display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
.filters { display:flex; gap: 8px; flex-wrap: wrap; align-items: center; margin-bottom: 8px; }
select, input { background: var(--panel); color: var(--text); border: 1px solid var(--line); border-radius: 6px; padding: 4px 8px; font: inherit; }
.tablewrap { overflow-x: auto; background: var(--panel); border:1px solid var(--line); border-radius: 8px; }
table { border-collapse: collapse; width: 100%; } th, td { text-align: left; padding: 6px 8px; border-bottom: 1px solid var(--line); vertical-align: top; }
th { font-weight: 600; color: var(--muted); font-size: 12px; position: sticky; top: 0; background: var(--panel); }
td.num { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
.chip { display:inline-block; padding: 1px 7px; border-radius: 10px; background: var(--chip); font-size: 12px; white-space: nowrap; }
.o-ok { color: var(--ok); } .o-failed, .o-error, .o-killed-at-limit, .o-abandoned, .o-dead-holder-cleared, .o-dead-in-queue { color: var(--bad); }
.o-timed-out-in-queue, .o-left-queue, .o-next-round { color: var(--warn); } .o-holding, .o-queued { color: var(--info); }
#err { color: var(--bad); }
</style></head>
<body><main>
<header><h1>Lock board</h1><span class="muted" id="stamp">loading…</span><span id="err"></span></header>
<section class="locks" id="locks"></section>
<section>
  <div class="filters">
    <h2 style="margin:0 8px 0 0">History</h2>
    <label>Lock <select id="f-kind"><option value="">all</option><option>push</option><option>build</option><option>gpu</option></select></label>
    <label>Outcome <select id="f-outcome"><option value="">all</option></select></label>
    <label>Worktree <select id="f-wt"><option value="">all</option></select></label>
    <label>Last <select id="f-hours"><option value="3">3 h</option><option value="12">12 h</option><option value="24" selected>24 h</option><option value="72">3 days</option><option value="168">7 days</option><option value="0">all</option></select></label>
    <input id="f-text" placeholder="purpose or pid" size="16">
    <span class="muted" id="count"></span>
  </div>
  <div class="tablewrap"><table>
    <thead><tr><th>Ended / since</th><th>Lock</th><th>Outcome</th><th>Waited</th><th>Held</th><th>Limit</th><th>PID</th><th>Purpose</th><th>Worktree</th></tr></thead>
    <tbody id="rows"></tbody></table></div>
  <p class="muted">Read-only; refreshes every 3 s. Rows marked “outcome unknown” come from holds.log of clients older than history.jsonl.</p>
</section>
</main>
<script>
const $ = id => document.getElementById(id);
const esc = s => String(s ?? '').replace(/[&<>"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
const dur = s => { if (s == null) return '–'; s = Math.round(s); if (s < 60) return s + 's';
  if (s < 3600) return Math.floor(s/60) + 'm ' + String(s%60).padStart(2,'0') + 's';
  return Math.floor(s/3600) + 'h ' + String(Math.floor(s%3600/60)).padStart(2,'0') + 'm'; };
const when = t => { if (!t) return '–'; const d = new Date(t); return d.toLocaleString([], {month:'2-digit', day:'2-digit', hour:'2-digit', minute:'2-digit', second:'2-digit'}); };
const wt = p => (p || '').replace(/[\\/]+$/, '').split(/[\\/]/).pop();
let state = null;
const prefs = (() => { try { return JSON.parse(localStorage.getItem('lockboard') || '{}'); } catch { return {}; } })();
for (const k of ['kind','outcome','wt','hours','text']) if (prefs[k] != null) { const el = $('f-' + k); if (el) el.value = prefs[k]; }
function save() { try { localStorage.setItem('lockboard', JSON.stringify({kind:$('f-kind').value, outcome:$('f-outcome').value, wt:$('f-wt').value, hours:$('f-hours').value, text:$('f-text').value})); } catch {} }
function fillSelect(el, values) {
  const cur = el.value || prefs[el.id.slice(2)] || '';
  el.innerHTML = '<option value="">all</option>' + values.map(v => `<option${v===cur?' selected':''}>${esc(v)}</option>`).join('');
  if (cur && !values.includes(cur)) el.insertAdjacentHTML('beforeend', `<option selected>${esc(cur)}</option>`);
}
function renderLocks() {
  $('locks').innerHTML = state.locks.map(lk => {
    let body;
    if (lk.status === 'free') body = `<div class="state free">free</div>`;
    else body = (lk.holders && lk.holders.length ? lk.holders : [lk.holder]).map(h => {
      const pct = h.limit_min ? Math.min(100, 100 * h.held_s / (h.limit_min * 60)) : 0;
      const over = h.over_s > 0; const alive = h.alive !== false;
      const slot = lk.kind === 'build' && h.slot != null && h.slot !== 1 ? ` <span class="chip">slot ${esc(h.slot)}</span>` : '';
      return `<div class="state ${alive ? 'held' : 'stale'}">${alive ? 'held' : 'stale: holder gone, lock not released'}${slot}${over ? ` <span class="over">· over limit by ${dur(h.over_s)}</span>` : ''}</div>
        <div class="purpose">${esc(h.purpose)}${h.priority ? ' <span class="chip">priority</span>' : ''}</div>
        <div class="muted mono">pid ${esc(h.pid)} · ${esc(wt(h.worktree))}</div>
        <div class="bar${over ? ' over' : ''}"><div style="width:${pct}%"></div></div>
        <div class="muted">held ${dur(h.held_s)} of ${h.limit_min ?? '?'} min${h.wait_s != null ? ` · waited ${dur(h.wait_s)}` : ''}</div>`;
    }).join('');
    const q = lk.queue.map(e => `<li><b>${e.position ? e.position + '.' : 'dead'}</b> <span class="purpose" title="${esc(e.purpose)}">${esc(e.purpose)}</span>${e.priority ? ' <span class="chip">priority</span>' : ''}
        <div class="muted mono">pid ${esc(e.pid)} · ${esc(wt(e.worktree))} · waiting ${dur(e.wait_s)} · limit ${e.limit_min ?? '?'} min</div></li>`).join('');
    return `<div class="card"><h2>${lk.kind} lock</h2>${body}${lk.queue.length ? `<div class="muted" style="margin-top:8px">queue (${lk.queue.filter(e=>e.alive).length})</div><ul class="queue">${q}</ul>` : '<div class="muted" style="margin-top:8px">queue empty</div>'}</div>`;
  }).join('');
}
function renderRows() {
  const k = $('f-kind').value, o = $('f-outcome').value, w = $('f-wt').value, t = $('f-text').value.trim().toLowerCase();
  const rows = state.history.filter(r => (!k || r.kind === k) && (!o || r.outcome === o) && (!w || r.worktree_short === w)
    && (!t || (r.purpose || '').toLowerCase().includes(t) || String(r.pid) === t));
  $('count').textContent = `${rows.length} of ${state.history.length}`;
  $('rows').innerHTML = rows.slice(0, 1000).map(r => {
    const live = r.outcome === 'holding' || r.outcome === 'queued';
    const code = r.exit_code != null && r.exit_code !== 0 ? ` (exit ${r.exit_code})` : '';
    const cls = 'o-' + r.outcome.replace(/[^a-z-]/g, '');
    return `<tr><td class="num">${when(live ? (r.acquired_utc || r.queued_utc) : (r.ended_utc || r.sort_utc))}</td><td>${r.kind}${r.priority ? ' <span class="chip">prio</span>' : ''}</td>
      <td><span class="chip ${cls}" title="${esc(r.note || r.source)}">${esc(r.outcome)}${code}</span></td>
      <td class="num">${dur(r.wait_s)}</td><td class="num">${dur(r.hold_s)}</td><td class="num">${r.limit_min ?? '–'}${r.limit_min != null ? ' min' : ''}</td>
      <td class="num mono">${esc(r.pid)}</td><td class="purpose" title="${esc(r.purpose)}">${esc(r.purpose)}</td><td class="mono" title="${esc(r.worktree)}">${esc(r.worktree_short)}</td></tr>`;
  }).join('');
}
async function refresh() {
  try {
    const res = await fetch('api/state?hours=' + encodeURIComponent($('f-hours').value), {cache: 'no-store'});
    state = await res.json(); $('err').textContent = '';
    $('stamp').textContent = 'updated ' + new Date(state.now_utc).toLocaleTimeString();
    fillSelect($('f-outcome'), [...new Set(state.history.map(r => r.outcome))].sort());
    fillSelect($('f-wt'), [...new Set(state.history.map(r => r.worktree_short).filter(Boolean))].sort());
    renderLocks(); renderRows();
  } catch (e) { $('err').textContent = ' · board server not reachable'; }
}
for (const id of ['f-kind','f-outcome','f-wt','f-text']) $(id).addEventListener('input', () => { save(); if (state) renderRows(); });
$('f-hours').addEventListener('change', () => { save(); refresh(); });
refresh(); setInterval(refresh, 3000);
</script></body></html>
"""


class Handler(BaseHTTPRequestHandler):
    roots = None

    def log_message(self, *args):
        pass

    def send(self, code, ctype, body):
        data = body.encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        url = urlparse(self.path)
        if url.path in ("/", "/index.html"):
            return self.send(200, "text/html; charset=utf-8", PAGE)
        if url.path == "/api/state":
            try:
                hours = float(parse_qs(url.query).get("hours", ["24"])[0])
            except ValueError:
                hours = 24.0
            return self.send(200, "application/json", json.dumps(build_state(self.roots, hours=hours)))
        return self.send(404, "text/plain", "not found")


def main(argv=None):
    ap = argparse.ArgumentParser(description="Read-only board of the build, gpu and push locks.")
    ap.add_argument("--text", action="store_true", help="print the board once and exit")
    ap.add_argument("--json", action="store_true", help="print the state as JSON once and exit")
    ap.add_argument("--hours", type=float, default=24.0, help="history window in hours (0: all; default 24)")
    ap.add_argument("--limit", type=int, default=30, help="history rows in --text (default 30)")
    ap.add_argument("--port", type=int, default=8765, help="page port on 127.0.0.1 (default 8765)")
    ap.add_argument("--minutes", type=float, default=0, help="stop the page server after N minutes (default: until Ctrl+C)")
    a = ap.parse_args(argv)
    if a.text or a.json:
        state = build_state(hours=a.hours)
        print(json.dumps(state, indent=1) if a.json else render_text(state, a.limit))
        return 0
    Handler.roots = lock_roots()
    try:
        srv = ThreadingHTTPServer(("127.0.0.1", a.port), Handler)
    except OSError as e:
        print(f"lock_board: FAIL cannot listen on 127.0.0.1:{a.port} ({e}); another board may run there, or pass --port")
        return 1
    print(f"lock_board: serving http://127.0.0.1:{a.port}/ (read-only; Ctrl+C stops it)", flush=True)
    if a.minutes > 0:
        threading.Timer(a.minutes * 60, srv.shutdown).start()
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        srv.server_close()
    print("lock_board: stopped")
    return 0


if __name__ == "__main__":
    sys.exit(main())
