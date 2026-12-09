"""Self-test of tools/lock_board.py, the read-only board of the build, gpu and push locks.

    py -I tools/lock_board_test.py        # prints one PASS/FAIL line

Builds three throwaway lock roots with a fake process table and checks:
  current   the build holder is held with its limit and time, a second build slot holder
            (lock.2, night mode) is listed after it, a live waiter gets position 1 and
            a dead one none; a push lock whose holder died is stale; the gpu lock is free;
  history   history.jsonl holds become ok, failed (exit code kept), killed-at-limit,
            timed-out-in-queue, abandoned (holder gone, no release) and holding (the current
            holder); a dead queue entry logged twice by two cleaners is one row;
  legacy    holds.log lines that a jsonl release covers are not repeated; the others are
            "released (outcome unknown)", or killed-at-limit after a wrapper line in
            timeouts.log; a watchdog line without a holds.log line is a gpu killed-at-limit row;
  window    --hours drops old rows but keeps live ones; --text renders; the page server answers
            / and /api/state on a free port and never writes into the roots.
Python standard library only.
"""

import json
import os
import sys
import tempfile
import threading
import urllib.request
from datetime import datetime, timedelta, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lock_board as lb  # noqa: E402

UTC = timezone.utc
NOW = datetime(2026, 12, 1, 12, 0, 0, tzinfo=UTC)
START = NOW - timedelta(days=2)  # every fake process started then


def o(dt):
    """A .NET round-trip time as build_lock.ps1 writes it."""
    return dt.strftime("%Y-%m-%dT%H:%M:%S.") + f"{dt.microsecond:06d}0Z"


ALIVE = {100, 101, 103, 205}


def probe(pid):
    return ("alive", START) if int(pid) in ALIVE else ("gone", None)


def rec(pid, kind="build", purpose="job", minutes=30, queued=None, started=None, **extra):
    r = {"id": f"{kind}-{pid}-1", "kind": kind, "pid": pid, "pid_start": o(START), "purpose": purpose,
         "worktree": f"C:\\wt\\{purpose}", "hold_minutes": minutes, "priority": False,
         "queued_utc": o(queued or NOW - timedelta(minutes=5))}
    if started:
        r["started_utc"] = o(started)
        r["deadline_utc"] = o(started + timedelta(minutes=minutes))
    r.update(extra)
    return r


def ev(event, at, pid, kind="build", purpose="job", **fields):
    base = {"ts_utc": o(at), "event": event, "id": f"{kind}-{pid}-1", "kind": kind, "pid": pid,
            "pid_start": o(START), "purpose": purpose, "worktree": f"C:\\wt\\{purpose}", "priority": False,
            "limit_min": 30, "queued_utc": o(at)}
    base.update(fields)
    return json.dumps(base)


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def setup(tmp):
    roots = {"build": tmp / "build", "gpu": tmp / "build" / "gpu", "push": tmp / "build" / "push"}
    b = roots["build"]
    write(b / "lock", json.dumps(rec(100, purpose="holder", minutes=55, started=NOW - timedelta(minutes=10),
                                     queued=NOW - timedelta(minutes=12))))
    write(b / "lock.2", json.dumps(rec(103, purpose="nightslot", minutes=55, started=NOW - timedelta(minutes=4),
                                       queued=NOW - timedelta(minutes=4), slot=2)))
    write(b / "queue" / "0000000000000000001-101.json", json.dumps(rec(101, purpose="waiter")))
    write(b / "queue" / "0000000000000000002-102.json", json.dumps(rec(102, purpose="deadwaiter")))
    write(roots["push"] / "lock", json.dumps(rec(500, kind="push", purpose="push_main", started=NOW - timedelta(minutes=3))))
    write(roots["gpu"] / "lock", "")
    t = NOW - timedelta(hours=1)
    lines = [
        ev("queued", t, 200, purpose="okjob"),
        ev("acquired", t + timedelta(seconds=20), 200, purpose="okjob", wait_s=20, started_utc=o(t + timedelta(seconds=20))),
        ev("released", t + timedelta(seconds=80), 200, purpose="okjob", outcome="ok", exit_code=0, wait_s=20, hold_s=60),
        ev("queued", t, 201, purpose="slowjob"),
        ev("acquired", t, 201, purpose="slowjob", wait_s=0, started_utc=o(t)),
        ev("killed-at-limit", t + timedelta(minutes=31), 201, purpose="slowjob", outcome="killed-at-limit", hold_s=1860),
        ev("released", t + timedelta(minutes=31, seconds=1), 201, purpose="slowjob", outcome="killed-at-limit", exit_code=124, hold_s=1861),
        ev("queued", t, 202, purpose="impatient"),
        ev("left-queue", t + timedelta(minutes=9), 202, purpose="impatient", outcome="timed-out-in-queue", wait_s=540),
        ev("queued", t, 203, purpose="vanished"),
        ev("acquired", t + timedelta(seconds=5), 203, purpose="vanished", wait_s=5, started_utc=o(t + timedelta(seconds=5))),
        ev("queued", t, 204, purpose="deadq"),
        ev("left-queue", t + timedelta(minutes=2), 204, purpose="deadq", outcome="dead-in-queue", wait_s=120),
        ev("left-queue", t + timedelta(minutes=2, seconds=1), 204, purpose="deadq", outcome="dead-in-queue", wait_s=121),
        ev("queued", t, 206, purpose="badtests"),
        ev("acquired", t, 206, purpose="badtests", wait_s=0, started_utc=o(t)),
        ev("released", t + timedelta(seconds=30), 206, purpose="badtests", outcome="failed", exit_code=3, hold_s=30),
        ev("queued", NOW - timedelta(minutes=12), 100, purpose="holder"),
        ev("acquired", NOW - timedelta(minutes=10), 100, purpose="holder", wait_s=120, started_utc=o(NOW - timedelta(minutes=10))),
        "{not json",
    ]
    old = NOW - timedelta(hours=30)
    lines += [ev("queued", old, 207, purpose="ancient"),
              ev("acquired", old, 207, purpose="ancient", started_utc=o(old)),
              ev("released", old + timedelta(seconds=10), 207, purpose="ancient", outcome="ok", exit_code=0, hold_s=10)]
    write(b / "history.jsonl", "\n".join(lines) + "\n")
    rel200 = t + timedelta(seconds=80)
    holds = [
        f"{o(rel200)}\t200\t60\t30\tokjob\tC:\\wt\\okjob",
        f"{o(t + timedelta(minutes=20))}\t300\t95\t30\tlegacyjob\tC:\\wt\\legacy",
        f"{o(t + timedelta(minutes=40))}\t301\t1800\t30\tlegacykilled\tC:\\wt\\legacy",
    ]
    write(b / "holds.log", "\r\n".join(holds) + "\r\n")
    timeouts = [
        f"{o(t + timedelta(minutes=39, seconds=50))} wrapper: pid 301 [legacykilled] in C:\\wt\\legacy reached its limit of 30 min; killed 3 process(es)",
        f"{o(t + timedelta(minutes=45))} watchdog: pid 400 [gpujob] in C:\\wt\\gpu held the gpu lock 34.1 min, limit 30 min + 180 s grace; killed 2 process(es)",
    ]
    write(b / "timeouts.log", "\r\n".join(timeouts) + "\r\n")
    return roots


def snapshot(root):
    return {str(p): (p.stat().st_size, p.stat().st_mtime_ns) for p in sorted(Path(root).rglob("*")) if p.is_file()}


def main():
    fails = []

    def check(name, cond, detail=""):
        if not cond:
            fails.append(f"{name}{': ' + str(detail) if detail else ''}")

    with tempfile.TemporaryDirectory(prefix="lock-board-") as d:
        tmp = Path(d)
        roots = setup(tmp)
        before = snapshot(tmp)
        st = lb.build_state(roots, now=NOW, hours=24, probe=probe)
        locks = {lk["kind"]: lk for lk in st["locks"]}

        b = locks["build"]
        check("current build held", b["status"] == "held" and b["holder"]["pid"] == 100, b["status"])
        check("current build times", b["holder"]["held_s"] == 600 and b["holder"]["limit_min"] == 55
              and b["holder"]["wait_s"] == 120 and b["holder"]["over_s"] == 0, b["holder"])
        check("second slot", [(h["pid"], h["slot"]) for h in b["holders"]] == [(100, 1), (103, 2)]
              and b["holders"][1]["held_s"] == 240, b["holders"])
        q = {e["pid"]: e for e in b["queue"]}
        check("queue live position", q.get(101, {}).get("position") == 1 and q[101]["wait_s"] == 300, q.get(101))
        check("queue dead entry", 102 in q and not q[102]["alive"] and "position" not in q[102], q.get(102))
        check("push stale", locks["push"]["status"] == "stale", locks["push"]["status"])
        check("gpu free", locks["gpu"]["status"] == "free" and not locks["gpu"]["queue"], locks["gpu"])

        rows = {}
        for r in st["history"]:
            rows.setdefault((r["kind"], r["pid"]), []).append(r)
        one = lambda pid, kind="build": (rows.get((kind, pid)) or [{}])  # noqa: E731
        check("ok", [r["outcome"] for r in one(200)] == ["ok"] and one(200)[0]["hold_s"] == 60
              and one(200)[0]["wait_s"] == 20, one(200))
        check("failed", one(206)[0].get("outcome") == "failed" and one(206)[0]["exit_code"] == 3, one(206))
        check("killed", one(201)[0].get("outcome") == "killed-at-limit" and one(201)[0]["exit_code"] == 124, one(201))
        check("queue timeout", one(202)[0].get("outcome") == "timed-out-in-queue" and one(202)[0]["wait_s"] == 540, one(202))
        check("abandoned", one(203)[0].get("outcome") == "abandoned", one(203))
        check("dead-in-queue once", len(one(204)) == 1 and one(204)[0]["outcome"] == "dead-in-queue", one(204))
        check("holding", one(100)[0].get("outcome") == "holding" and one(100)[0]["hold_s"] == 600, one(100))
        check("legacy unknown", one(300)[0].get("outcome") == "released (outcome unknown)"
              and one(300)[0]["source"] == "holds.log" and one(300)[0]["hold_s"] == 95, one(300))
        check("legacy wrapper kill", one(301)[0].get("outcome") == "killed-at-limit", one(301))
        check("watchdog row", one(400, "gpu")[0].get("outcome") == "killed-at-limit"
              and one(400, "gpu")[0]["hold_s"] == 2046, one(400, "gpu"))
        check("window drops old", (("build", 207) not in rows), sorted(rows))
        all_rows = lb.build_state(roots, now=NOW, hours=0, probe=probe)["history"]
        check("hours 0 keeps all", any(r["pid"] == 207 for r in all_rows))
        short = lb.build_state(roots, now=NOW, hours=0.1, probe=probe)["history"]
        check("window keeps live", {r["pid"] for r in short} == {100}, [(r["pid"], r["outcome"]) for r in short])

        text = lb.render_text(st, limit=50)
        check("text", "build held: pid 100 [holder]" in text and "push  STALE" in text and "gpu   free" in text
              and "timed-out-in-queue" in text and "1. pid 101 [waiter]" in text
              and "build held: pid 103 [nightslot]" in text and "[slot 2]" in text, text[:400])

        os.environ["GRID_BUILD_LOCK_ROOT"] = str(roots["build"])
        os.environ.pop("GRID_GPU_LOCK_ROOT", None)
        os.environ.pop("GRID_PUSH_LOCK_ROOT", None)
        check("roots from env", lb.lock_roots() == roots, lb.lock_roots())

        lb.Handler.roots = roots
        srv = lb.ThreadingHTTPServer(("127.0.0.1", 0), lb.Handler)
        th = threading.Thread(target=srv.serve_forever, daemon=True)
        th.start()
        try:
            port = srv.server_address[1]
            page = urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=10).read().decode()
            api = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/api/state?hours=0", timeout=10).read())
            check("page", "<title>Lock board</title>" in page and "api/state" in page)
            check("api", {lk["kind"] for lk in api["locks"]} == {"push", "build", "gpu"} and len(api["history"]) >= 10,
                  len(api["history"]))
        finally:
            srv.shutdown()
            srv.server_close()
        check("read-only", snapshot(tmp) == before)

    if fails:
        print(f"lock_board_test: FAIL ({len(fails)}): " + "; ".join(fails))
        return 1
    print("lock_board_test: PASS (current, history, legacy, window, text, page, read-only)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
