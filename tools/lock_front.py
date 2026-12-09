"""Keep Codex/OpenCode jobs at the front of the build and gpu lock queues (owner, 2026-12-01).

    py -I tools/lock_front.py --dry-run --once      # show what one pass would do, change nothing
    py -I tools/lock_front.py --until 23:59         # every 5 min until 23:59 local time
    py -I tools/lock_front.py --interval 60         # another period in seconds
    py -I tools/lock_front.py --release-all         # put every parked waiter back now and exit

Waiters of tools/build_lock.ps1 keep their exact queue file and re-create it if it disappears, so
renaming or deleting an entry cannot move a running waiter. This tool parks a waiter instead: it
suspends the waiting PowerShell process, renames its queue file to a name that sorts after every
front entry, and later renames it back to the original name and resumes the process once no front
entry sorts after that original name. While parked, the entry stays in the queue (its process is
alive); if the front keeps queuing, a parked entry is renamed again behind the newest front entry.

Front: a waiter whose process ancestry has a process named codex* or opencode*, or whose worktree
is under a `.codex` folder. Never parked: front waiters, a waiter whose process or ancestor holds
any lock (its hold would run into the hold limit), and a waiter that holds the lock right now.

State: C:\\cargo-build\\lock-front\\state.json; actions go to lock_front.log beside it. At the
deadline, on Ctrl+C or on an error, every parked waiter is put back and resumed. If the process is
killed hard, run --release-all. Lock roots follow GRID_BUILD_LOCK_ROOT / GRID_GPU_LOCK_ROOT.
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import datetime as dt
import json
import os
import sys
import time

ROOTS = {
    'build': os.environ.get('GRID_BUILD_LOCK_ROOT', r'C:\cargo-build\build-lock'),
    'gpu': os.environ.get('GRID_GPU_LOCK_ROOT', r'C:\cargo-build\gpu-lock'),
}
HOME = os.environ.get('GRID_LOCK_FRONT_HOME', r'C:\cargo-build\lock-front')
STATE = os.path.join(HOME, 'state.json')
LOG = os.path.join(HOME, 'lock_front.log')
FRONT_NAMES = ('codex', 'opencode')

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
ntdll = ctypes.WinDLL('ntdll')


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [('dwSize', wt.DWORD), ('cntUsage', wt.DWORD), ('th32ProcessID', wt.DWORD),
                ('th32DefaultHeapID', ctypes.c_size_t), ('th32ModuleID', wt.DWORD),
                ('cntThreads', wt.DWORD), ('th32ParentProcessID', wt.DWORD),
                ('pcPriClassBase', ctypes.c_long), ('dwFlags', wt.DWORD),
                ('szExeFile', ctypes.c_wchar * 260)]


k32.CreateToolhelp32Snapshot.restype = wt.HANDLE
k32.OpenProcess.restype = wt.HANDLE


def process_table():
    """pid -> (parent pid, exe name)."""
    snap = k32.CreateToolhelp32Snapshot(2, 0)
    table = {}
    e = PROCESSENTRY32W()
    e.dwSize = ctypes.sizeof(e)
    ok = k32.Process32FirstW(snap, ctypes.byref(e))
    while ok:
        table[e.th32ProcessID] = (e.th32ParentProcessID, e.szExeFile.lower())
        ok = k32.Process32NextW(snap, ctypes.byref(e))
    k32.CloseHandle(snap)
    return table


def ancestry(pid, table):
    chain, seen = [], set()
    while pid in table and pid not in seen and len(chain) < 20:
        seen.add(pid)
        chain.append((pid, table[pid][1]))
        pid = table[pid][0]
    return chain


def suspend(pid, resume=False):
    h = k32.OpenProcess(0x0800, False, pid)  # PROCESS_SUSPEND_RESUME
    if not h:
        return False
    try:
        fn = ntdll.NtResumeProcess if resume else ntdll.NtSuspendProcess
        return fn(wt.HANDLE(h)) == 0
    finally:
        k32.CloseHandle(h)


def now_ticks():
    return int((time.time() + 62135596800) * 10_000_000)


def log(msg, dry=False):
    line = f"{dt.datetime.now():%Y-%m-%d %H:%M:%S} {'[dry] ' if dry else ''}{msg}"
    print(line, flush=True)
    if not dry:
        with open(LOG, 'a', encoding='utf-8') as f:
            f.write(line + '\n')


def read_json(path):
    try:
        with open(path, encoding='utf-8-sig') as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def load_state():
    s = read_json(STATE) or {}
    return {k: s.get(k, {}) for k in ROOTS}


def save_state(state):
    tmp = STATE + '.tmp'
    with open(tmp, 'w', encoding='utf-8') as f:
        json.dump(state, f, indent=1)
    os.replace(tmp, STATE)


def holder_pids():
    pids = set()
    for root in ROOTS.values():
        # lock, plus the night build slots lock.2 and lock.3 (only the build root has them).
        for name in ('lock', 'lock.2', 'lock.3'):
            r = read_json(os.path.join(root, name))
            if r and r.get('pid'):
                pids.add(int(r['pid']))
    return pids


def queue(kind, table):
    d = os.path.join(ROOTS[kind], 'queue')
    out = []
    try:
        names = sorted(n for n in os.listdir(d) if n.endswith('.json'))
    except OSError:
        return out
    for n in names:
        r = read_json(os.path.join(d, n))
        if not r or not r.get('pid') or int(r['pid']) not in table:
            continue
        pid = int(r['pid'])
        chain = ancestry(pid, table)
        front = any(name.startswith(FRONT_NAMES) for _, name in chain) or \
            '\\.codex\\' in (r.get('worktree') or '').lower()
        out.append({'name': n, 'pid': pid, 'front': front, 'chain': [p for p, _ in chain],
                    'purpose': (r.get('purpose') or '')[:60], 'worktree': r.get('worktree') or ''})
    return out


def rename(kind, old, new):
    d = os.path.join(ROOTS[kind], 'queue')
    os.replace(os.path.join(d, old), os.path.join(d, new))


def unpark(kind, pid, info, table, dry, why):
    d = os.path.join(ROOTS[kind], 'queue')
    cur, orig = info['parked'], info['orig']
    if not dry:
        if os.path.exists(os.path.join(d, cur)):
            if os.path.exists(os.path.join(d, orig)):
                os.remove(os.path.join(d, cur))
            else:
                rename(kind, cur, orig)
        if int(pid) in table:
            suspend(int(pid), resume=True)
    log(f"{kind}: back pid {pid} [{info.get('purpose', '')}] as {orig} ({why})", dry)


def one_pass(state, dry):
    table = process_table()
    holders = holder_pids()
    actions = 0
    for kind in ROOTS:
        parked = state[kind]
        # Forget parked waiters that ended.
        for pid in list(parked):
            if int(pid) not in table:
                log(f"{kind}: parked pid {pid} [{parked[pid].get('purpose', '')}] ended", dry)
                if not dry:
                    p = os.path.join(ROOTS[kind], 'queue', parked[pid]['parked'])
                    if os.path.exists(p):
                        os.remove(p)
                del parked[pid]
                actions += 1
        q = queue(kind, table)
        fronts = [e['name'] for e in q if e['front']]
        last_front = max(fronts) if fronts else None
        # Put back parked waiters with no front entry behind their original place; move the rest
        # behind the newest front entry.
        renames = []
        for pid in sorted(parked, key=lambda p: parked[p]['orig']):
            info = parked[pid]
            if last_front is None or last_front < info['orig']:
                unpark(kind, pid, info, table, dry, 'no front entry behind it')
                if not dry:
                    del parked[pid]
                actions += 1
            elif info['parked'] < last_front:
                renames.append(pid)
        # Park non-front waiters that sort before a front entry.
        to_park = [e for e in q if not e['front'] and str(e['pid']) not in parked
                   and last_front and e['name'] < last_front]
        base = max(now_ticks(), int(last_front.split('-')[0]) + 1) if last_front else now_ticks()
        i = 0
        for pid in renames:
            info = parked[pid]
            new = f"{base + i:019d}-{pid}.json"
            i += 1
            if not dry:
                try:
                    rename(kind, info['parked'], new)
                    info['parked'] = new
                except OSError as ex:
                    log(f"{kind}: could not move parked pid {pid}: {ex}")
                    continue
            log(f"{kind}: parked pid {pid} moved behind the newest front entry as {new}", dry)
            actions += 1
        for e in to_park:
            pid = e['pid']
            if holders & set(e['chain']):
                log(f"{kind}: skip pid {pid} [{e['purpose']}]: it or an ancestor holds a lock", dry)
                continue
            new = f"{base + i:019d}-{pid}.json"
            i += 1
            if dry:
                log(f"{kind}: would park pid {pid} [{e['purpose']}] {e['name']} -> {new}", dry)
                actions += 1
                continue
            if not suspend(pid):
                log(f"{kind}: could not suspend pid {pid}; left in place")
                continue
            # Re-check after the suspend: the waiter may have taken the lock meanwhile.
            src = os.path.join(ROOTS[kind], 'queue', e['name'])
            if pid in holder_pids() or not os.path.exists(src):
                suspend(pid, resume=True)
                log(f"{kind}: pid {pid} took the lock or left the queue; resumed, not parked")
                continue
            try:
                rename(kind, e['name'], new)
            except OSError as ex:
                suspend(pid, resume=True)
                log(f"{kind}: could not rename {e['name']}: {ex}; resumed")
                continue
            parked[str(pid)] = {'orig': e['name'], 'parked': new, 'purpose': e['purpose'],
                                'worktree': e['worktree'], 'since': dt.datetime.now().isoformat()}
            save_state(state)
            log(f"{kind}: parked pid {pid} [{e['purpose']}] {e['name']} -> {new}")
            actions += 1
    if not dry:
        save_state(state)
    return actions


def release_all(state, why):
    table = process_table()
    n = 0
    for kind in ROOTS:
        for pid, info in list(state[kind].items()):
            unpark(kind, pid, info, table, False, why)
            del state[kind][pid]
            n += 1
    save_state(state)
    return n


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('--interval', type=int, default=300, help='seconds between passes (default 300)')
    ap.add_argument('--until', default='23:59', help='local HH:MM today to stop (default 23:59)')
    ap.add_argument('--once', action='store_true', help='one pass, then exit (parked waiters stay parked)')
    ap.add_argument('--dry-run', action='store_true', help='print what a pass would do; change nothing')
    ap.add_argument('--release-all', action='store_true', help='put every parked waiter back and exit')
    a = ap.parse_args()
    os.makedirs(HOME, exist_ok=True)
    state = load_state()
    if a.release_all:
        n = release_all(state, 'release-all')
        print(f"VERDICT: released {n} parked waiter(s); log {LOG}")
        return 0
    if a.dry_run or a.once:
        n = one_pass(state, a.dry_run)
        print(f"VERDICT: one pass, {n} action(s){' (dry run)' if a.dry_run else ''}; log {LOG}")
        return 0
    hh, mm = (int(x) for x in a.until.split(':'))
    deadline = dt.datetime.now().replace(hour=hh, minute=mm, second=0, microsecond=0)
    if deadline <= dt.datetime.now():
        print('VERDICT: fail, --until is already past')
        return 2
    log(f"start: every {a.interval} s until {deadline:%Y-%m-%d %H:%M}, pid {os.getpid()}")
    total, why = 0, 'deadline'
    try:
        while dt.datetime.now() < deadline:
            total += one_pass(state, False)
            time.sleep(max(1, min(a.interval, (deadline - dt.datetime.now()).total_seconds())))
    except KeyboardInterrupt:
        why = 'interrupted'
    except Exception as ex:  # put everything back before failing
        why = f'error: {ex!r}'
    n = release_all(state, why)
    log(f"stop ({why}): {total} action(s), released {n} parked waiter(s)")
    print(f"VERDICT: {'pass' if why == 'deadline' else why}; {total} action(s); log {LOG}")
    return 0 if why in ('deadline', 'interrupted') else 1


if __name__ == '__main__':
    sys.exit(main())
