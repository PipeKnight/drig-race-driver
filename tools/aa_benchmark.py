#!/usr/bin/env python3
"""Measure FPS per anti-aliasing mode and car reflection level on Windows, macOS and Linux and print the README table (docs/GRAPHICS_AA_BENCHMARK.md).

Every run opens the game's own window, drives a fixed script and logs every frame. The four scenes
run in all modes, then again in opposite order. Only ticks that every run of a scene has measured
count. Average FPS is 1000 / mean frame time; 1% low is the same for the slowest 1% of the frames.

  python3 tools/aa_benchmark.py --exe target/release/grid-app --game-root "/path/to/Grid"
  python3 tools/aa_benchmark.py --dry-run --game-root X     commands and expected minutes
  ... --mac-fullscreen 3024x1890                           fixed 1512x945 input for all three Mac modes
  ... --quick                                               one pass, about half the time

A run is thrown away and repeated when its window lost the focus or has the wrong size, or when
another program was busy. Start the same command again after a stop: finished runs are kept.
Needs a developer build (the default features): a player build has no frame trace. Standard
library only; no administrator or special macOS rights.
"""
import argparse
import ctypes
import gzip
import hashlib
import json
import math
import os
from pathlib import Path
import platform
from queue import Empty, SimpleQueue
import re
import shutil
import statistics
import subprocess
import sys
import threading
import time

ROOT = Path(__file__).resolve().parents[1]
CONFIG = Path(__file__).with_name("aa_benchmark_scenes.json")
SYSTEM = "linux" if sys.platform.startswith("linux") else sys.platform
ATTEMPTS = 3
QUIET_GPU = 20  # percent of the graphics card in use before a run
OTHERS_CPU = 10  # percent of all cores that other programs may use, before a run and on average during the drive
SHORT_WAIT = 2  # minutes to wait for a quiet machine while other scenes are left to go on with
ROUNDS = 4  # a scene disturbed by other programs is put off this many times
START_LIMIT = 150  # seconds a start may take to its first frame before it counts as stuck
FRAME_LIMIT = 60  # seconds without a new frame after that
MAX_GAP = 3  # percent between the average FPS of both passes; above it both are measured again, once
STALL_MS = 10_000  # frames go on but the drive does not
WARMUP_WINDOWS = 2  # one-second windows left out at the start of the drive
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)


class Rejected(Exception):
    """This run does not count; the same run may pass on the next attempt."""


class Busy(Rejected):
    """Other programs disturbed the run or kept it from starting; `programs` names them."""

    def __init__(self, reason, load=None):
        super().__init__(reason + (f" ({load_text(load)})" if load else ""))
        self.load = load


class Broken(Exception):
    """Repeating will not help."""


# ---- the log -----------------------------------------------------------------------------

def fields(line):
    return dict(re.findall(r"([a-z0-9_]+)=(\[[^\]]*\]|\"[^\"]*\"|\S+)", line))


def size_text(size):
    return f"{size[0]}x{size[1]}"


def render_size(size, render):
    """The 3D view's expected size, or None when the game changes it while driving."""
    if render == "native":
        return tuple(size)
    if render == "auto":
        return None
    rows = render_rows(size, render)
    return (round(size[0] * rows / size[1]), rows)


def render_rows(size, render):
    up, down = map(int, render.split("/"))
    return round(size[1] * up / down)


class Trace:
    """Reads the game's log line by line."""

    def __init__(self):
        self.frames = []    # (frame, tick, ms)
        self.windows = []   # one-second windows while driving
        self.open = 0       # frames already in a window
        self.setup = None
        self.info = {}
        self.finish = None
        self.stopped = None  # why the drive ended early
        self.moved = 0.0    # time of the last new tick
        self.load = None    # what other programs did while the counted ticks ran (load_between)
        self.smoke = 0      # most tyre smoke particles at any tick
        self.errors = []

    def line(self, line):
        if line.startswith("present_frame "):
            f = fields(line)
            tick, now = int(f["tick"]), float(f["t_ms"])
            if not self.frames or tick != self.frames[-1][1]:
                self.moved = now
            elif tick and now - self.moved > STALL_MS and not self.finish:
                self.stopped = self.stopped or f"the drive stands still at tick {tick}"
            self.frames.append((int(f["frame"]), tick, float(f["dt_ms"])))
        elif line.startswith("frame_stats "):
            f = fields(line)
            new = self.frames[self.open:]
            self.open = len(self.frames)
            if f.get("sim_ticks_per_s") not in (None, "-", "0.0") and " cover=tail" not in line and new:
                self.windows.append({"first": new[0][1], "last": new[-1][1], "unfocused": int(f["unfocused"]),
                                     "screen": f.get("screen"), "render": f.get("render")})
        # The host owns the OS window. screen_transition reports the inner scene's virtual window.
        elif line.startswith("front_end ") and " event=window_shown " in line:
            self.info["window_mode"] = fields(line).get("mode")
        elif line.startswith("frame_setup "):
            self.setup = fields(line)
        elif line.startswith("drive_script_complete "):
            self.finish = line.strip()
        elif not self.finish and (out := re.match(r"drive_race_result \d+\. You\s+(.*)", line)):
            self.stopped = f"the car is out of the race at tick {self.frames[-1][1] if self.frames else 0}: {out[1].strip()}"
        elif line.startswith("tyre_smoke event=tick "):
            self.smoke = max(self.smoke, int(fields(line)["particles"]))
        elif line.startswith("renderer adapter="):
            f = fields(line)
            self.info |= {"adapter": f["adapter"].strip('"'), "backend": f["backend"], "driver": f.get("driver_info", "").strip('"')}
        elif line.startswith("prototype_build "):
            self.info["revision"] = fields(line)["revision"]
        elif line.startswith("car_reflections level="):
            self.info["reflections"] = fields(line)["level"]
        elif line.startswith("graphics preset="):
            self.info["preset"] = fields(line)["preset"]
        elif re.match(r"graphics_\w+ prepared=true ", line):
            self.info["dlss"] = line.split()[0][len("graphics_"):].replace("_", "-")
            self.info["dlss_input"] = fields(line)["input"]
        elif re.match(r"metalfx (temporal|spatial)=", line):
            kind, state = line.split()[1].split("=")
            self.info["metalfx"], self.info["metalfx_state"] = kind, state
            self.info["metalfx_input"] = fields(line).get("input", "")
        if "panicked at" in line or "Validation Error" in line:
            self.errors.append(line.strip())

    def check(self, mode, reflection, size, ticks, smoke=False):
        """Raise unless the run measured what it was asked to measure."""
        if self.errors:
            raise Broken("the game reported an error: " + self.errors[0][:300])
        if not self.frames:
            raise Broken("no present_frame lines: use a developer build (default features), not a player build")
        if not self.setup:
            raise Broken("no frame_setup line: this program is too old for the benchmark")
        want = size_text(size)
        shown = {w["screen"] for w in self.windows} | {self.setup["physical"]}
        if shown != {want}:
            raise Rejected(f"wrong window size {', '.join(sorted(shown))}, expected {want}")
        if self.stopped:
            raise Broken(f"{self.stopped}; the script needs {ticks} ticks, so its controls no longer fit this version of the game")
        if not self.finish:
            raise Rejected(f"too slow or closed: the drive reached tick {self.frames[-1][1]} of {ticks}")
        if not self.finish.startswith(f"drive_script_complete ticks={ticks} "):
            raise Broken("unexpected end of the drive: " + self.finish[:80])
        if self.setup["present_mode"] != "AutoNoVsync" or self.setup["refresh_pacing"] == "true":
            raise Broken(f"VSync or frame pacing is on: {self.setup}")
        if smoke and not self.smoke:
            raise Broken("this scene should have tyre smoke, but there was none")
        used = self.windows[WARMUP_WINDOWS:]
        if len(used) < 4:
            raise Rejected(f"only {len(used)} measured seconds")
        if any(w["unfocused"] for w in used):
            raise Rejected("the game window lost the focus")
        if any(b[0] != a[0] + 1 or b[1] < a[1] for a, b in zip(self.frames, self.frames[1:])):
            raise Broken("frames are missing in the trace")
        info = self.info
        if info.get("reflections") != reflection:
            raise Broken(f"car reflections are {info.get('reflections')}, not {reflection}")
        if info.get("preset") != "Enhanced":
            raise Broken(f"graphics preset {info.get('preset')}")
        if mode["aa"] in ("dlaa", "dlss-quality"):
            if info.get("dlss") != mode["aa"]:
                raise Broken(f"{mode['label']} is not active: it needs a build with `--features dlaa`, the DLSS "
                             "library beside the program and an NVIDIA RTX card")
        elif "dlss" in info:
            raise Broken("DLSS is active in an SMAA run")
        if mode.get("metalfx", "off") != "off":
            if (info.get("metalfx"), info.get("metalfx_state")) != (mode["metalfx"], "active"):
                raise Broken(f"MetalFX {mode['metalfx']} is not active: {info.get('metalfx')}={info.get('metalfx_state')}")
        elif info.get("metalfx_state") == "active":
            raise Broken("MetalFX is active in a run without MetalFX")
        expected = render_size(size, mode["render"])
        drawn = {w["render"] for w in used if w["render"]}
        if mode.get("fullscreen"):
            if info.get("window_mode") != "fullscreen":
                raise Broken("the game did not confirm a fullscreen window")
            if any(w["render"] != size_text(expected) for w in used):
                raise Broken(f"expected fixed 3D view {size_text(expected)} in every measured window, got {drawn}")
            if mode["metalfx"] != "off" and info.get("metalfx_input") != size_text(expected):
                raise Broken(f"unexpected MetalFX input: {info.get('metalfx_input')}")
        elif expected and mode["aa"] != "dlss-quality":
            for text in drawn:
                got = tuple(map(int, text.split("x")))
                if max(abs(a - b) for a, b in zip(got, expected)) > 1:
                    raise Broken(f"3D view {text}, expected {size_text(expected)}")

    def result(self):
        used = self.windows[WARMUP_WINDOWS:]
        rows = [int(w["render"].split("x")[1]) for w in used if w["render"]]
        return {"trace": self.frames, "ticks": [used[0]["first"] + 1, used[-1]["last"]],
                "finish": self.finish, "info": self.info, "setup": self.setup,
                "input": self.info.get("dlss_input") or self.info.get("metalfx_input") or (used[0]["render"] or ""),
                "others_cpu": self.load and self.load["others"], "load": self.load, "mean_rows": statistics.fmean(rows) if rows else None}


# ---- numbers -----------------------------------------------------------------------------

def metrics(times):
    """Average FPS and 1 % low of frame times in ms."""
    if len(times) <= 100 or min(times) <= 0:
        raise Broken(f"unusable frame times ({len(times)})")
    slow = sorted(times, reverse=True)[:math.ceil(len(times) / 100)]
    return {"frames": len(times), "fps": 1000 / statistics.fmean(times), "low": 1000 / statistics.fmean(slow)}


def common_ticks(runs):
    return range(max(r["ticks"][0] for r in runs), min(r["ticks"][1] for r in runs) + 1)


def compare(runs, keys):
    """One scene: `runs` as (key, pass, result). The same end pose and the same ticks for all."""
    if len({r["finish"] for _, _, r in runs}) != 1:
        raise Broken("the runs ended at different places, so they did not draw the same drive")
    ticks = common_ticks([r for _, _, r in runs])
    if len(ticks) < 240:
        raise Broken(f"only {len(ticks)} ticks measured in every run")
    cells = {}
    for key in keys:
        times = [[ms for _, t, ms in r["trace"] if t in ticks] for k, _, r in runs if k == key]
        parts = [metrics(t) for t in times]
        one = [r for k, _, r in runs if k == key][0]
        cells[key] = metrics([ms for t in times for ms in t]) | {
            "passes": parts, "others_cpu": [r.get("others_cpu") for k, _, r in runs if k == key], "input": one["input"], "mean_rows": one["mean_rows"],
            "spread_fps": 100 * (max(p["fps"] for p in parts) / min(p["fps"] for p in parts) - 1),
            "spread_low": 100 * (max(p["low"] for p in parts) / min(p["low"] for p in parts) - 1)}
    return {"ticks": [ticks[0], ticks[-1]], "cells": cells}


def markdown(config, size, keys, scenes):
    head = "| Scenario |" + "".join(
        f" {config['modes'][m]['label']}<br>{config['reflections'][r]} |" for m, r in keys)
    lines = [head, "| --- |" + " ---: |" * len(keys)]
    for scene in config["scenes"]:
        done = scenes.get(scene["id"])
        if done:
            cells = [done["cells"][f"{m}_{r}"] for m, r in keys]
            lines.append(f"| {scene['label']} |" + "".join(
                f" {c['fps']:.2f}<br>({c['low']:.2f} 1% low) |" for c in cells))
    return "\n".join(lines)


# ---- the machine -------------------------------------------------------------------------

def text_of(command):
    try:
        return subprocess.run(command, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=20,
                              env=dict(os.environ, LC_ALL="C"),  # a decimal point and English words in every country
                              creationflags=NO_WINDOW).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


def snapshot():
    """(seconds, busy core seconds of the machine without interrupts or None, {pid: (name, parent, core seconds)})

    Names are lower case and without .exe. The kernel's own work for the graphics card and the disk is
    charged to `system` (Windows) and `kernel_task` (macOS)."""
    try:
        return {"win32": snapshot_windows, "linux": snapshot_linux}.get(SYSTEM, snapshot_ps)()
    except (OSError, AttributeError, ValueError, IndexError) as error:
        if not hasattr(snapshot, "told"):  # once; a failed look is left out
            snapshot.told = print(f"  cannot read the processor time of other programs: {error}", flush=True)
        return time.monotonic(), None, {}


def snapshot_windows():
    query, size, need = ctypes.windll.ntdll.NtQuerySystemInformation, 1 << 20, ctypes.c_ulong()
    while True:
        buffer = ctypes.create_string_buffer(size)
        status = query(5, buffer, size, ctypes.byref(need)) & 0xFFFFFFFF  # SystemProcessInformation
        if status != 0xC0000004:  # the buffer is too small
            break
        size *= 2
    now = time.monotonic()
    if status:
        raise OSError(f"NtQuerySystemInformation {status:#x}")
    found, at, start = {}, 0, ctypes.addressof(buffer)
    number = lambda offset, kind: kind.from_buffer(buffer, at + offset).value
    while True:
        pid, length, text = number(80, ctypes.c_uint64), number(56, ctypes.c_uint16), number(64, ctypes.c_uint64)
        if pid:  # 0 is the idle time
            name = ctypes.string_at(text, length).decode("utf-16-le", "replace").lower().removesuffix(".exe") if text else "?"
            found[pid] = name, number(88, ctypes.c_uint64), (number(40, ctypes.c_int64) + number(48, ctypes.c_int64)) / 1e7
        step = number(0, ctypes.c_uint32)
        if not step:
            break
        at += step
    cores = (ctypes.c_int64 * 6 * os.cpu_count())()  # idle, kernel with idle, user, dpc, interrupt, count
    if query(8, cores, ctypes.sizeof(cores), ctypes.byref(need)):  # SystemProcessorPerformanceInformation
        return now, None, found
    return now, sum(c[1] + c[2] - c[0] - c[3] - c[4] for c in cores) / 1e7, found


def snapshot_linux():
    tick = os.sysconf("SC_CLK_TCK")
    user, nice, system = map(int, Path("/proc/stat").read_text().split("\n", 1)[0].split()[1:4])
    now, found = time.monotonic(), {}
    for entry in os.listdir("/proc"):
        if entry.isdigit():
            try:
                head, _, tail = Path("/proc", entry, "stat").read_text().rpartition(")")
            except OSError:
                continue  # it has ended
            v = tail.split()
            found[int(entry)] = head.partition("(")[2].lower(), int(v[1]), (int(v[11]) + int(v[12])) / tick
    return now, (user + nice + system) / tick, found


def snapshot_ps():
    # What ended between two looks stays unknown on a Mac.
    return time.monotonic(), None, read_ps(text_of(["ps", "-A", "-o", "pid=,ppid=,time=,comm="]))


def read_ps(text):
    """Rows such as `  412     1  12:03.45 /System/Library/.../WindowServer`; minutes may exceed 59."""
    found = {}
    for line in text.splitlines():
        row = re.match(r"\s*(\d+)\s+(\d+)\s+(?:(\d+)-)?([\d:]+(?:[.,]\d+)?)\s*(.*)", line)
        if row:
            pid, parent, days, clock, name = row.groups()
            seconds = sum(float(p) * 60 ** i for i, p in enumerate(reversed(clock.replace(",", ".").split(":"))))
            found[int(pid)] = name.strip().rsplit("/", 1)[-1].lower() or "?", int(parent), seconds + 86400 * int(days or 0)
    return found


def load_between(config, shots, game=None):
    """Who used the processor from the first to the last snapshot, in percent of all cores.

    `others` is what counts against a run. Not in it: the game and this tool with everything they
    started, the shells around this tool, and the system's own programs that work because of the
    game (`companions` of the platform: window manager, graphics driver, kernel)."""
    shots = [shot for shot in shots if shot[2]]  # without looks that failed
    used, names, parents = {}, {}, {}
    known = {pid: row[2] for pid, row in shots[0][2].items()} if shots else {}
    for old, new in zip(shots, shots[1:]):
        most = (new[0] - old[0]) * os.cpu_count()  # nobody can use more between two looks
        for pid, (name, parent, seconds) in new[2].items():
            # A smaller time means a new program with an old pid. The name proves nothing: Linux threads change
            # theirs. A program that one look has missed goes on from where it was seen last.
            before = known.get(pid, 0.0)
            used[pid] = used.get(pid, 0) + min(most, seconds - before if seconds >= before else seconds)
            known[pid] = seconds
    for shot in shots:
        for pid, (name, parent, _) in shot[2].items():
            names[pid], parents[pid] = name, parent
    span = shots[-1][0] - shots[0][0] if shots else 0
    if span <= 0 or not used:
        return None

    def owner(pid):
        """The game or this tool, whichever started this process, or None."""
        seen = set()
        while pid in parents and pid not in seen:
            if pid in (game, os.getpid()):
                return pid
            seen.add(pid)
            pid = parents[pid]
        return None

    wrappers, pid = set(), parents.get(os.getpid())
    while pid in names and names[pid] in ("py", "python", "python3", "powershell", "pwsh", "cmd", "bash", "zsh", "sh", "nice", "timeout"):
        wrappers.add(pid)
        pid = parents[pid]
    percent, companions = 100 / (span * os.cpu_count()), set(config["platforms"][SYSTEM]["companions"])
    parts, others = {"game": 0.0, "tool": 0.0, "companions": 0.0}, []
    for pid, seconds in used.items():
        share = seconds * percent
        if owner(pid) is not None and owner(pid) == game:
            parts["game"] += share
        elif pid in wrappers or owner(pid):
            parts["tool"] += share
        elif names[pid] in companions or names[pid].split("/")[0] in companions:  # kworker/3:1-events
            parts["companions"] += share
        elif share > 0 or names[pid] in config["competitors"]:
            others.append((share, names[pid], pid))
    # Programs that started and ended between two looks: only the machine's total has them.
    ended = 0.0
    if None not in (shots[0][1], shots[-1][1]):
        ended = max(0.0, (shots[-1][1] - shots[0][1] - sum(used.values())) * percent)
    programs = {}
    for share, name, pid in sorted(others, reverse=True):  # the busiest process gives the pid
        row = programs.setdefault(name, {"name": name, "pid": pid, "processes": 0, "percent": 0.0})
        row["percent"] += share
        row["processes"] += 1
    top = sorted(programs.values(), key=lambda row: -row["percent"])[:3]
    for row in top:
        row["percent"] = round(row["percent"], 1)
    return {"others": round(sum(v for v, _, _ in others) + ended, 1), "top": top, "short_lived": round(ended, 1),
            "seconds": round(span, 1), "competitors": sorted({n for _, n, _ in others} & set(config["competitors"])),
            **{k: round(v, 1) for k, v in parts.items()}}


def load_text(load):
    """The three busiest other programs in words."""
    rows = [f"{t['name']} [{t['pid']}{' and ' + str(t['processes'] - 1) + ' more' if t['processes'] > 1 else ''}] {t['percent']}%"
            for t in load["top"]]
    if load["short_lived"] >= 1:
        rows.append(f"short-lived programs {load['short_lived']}%")
    return "most processor time: " + ", ".join(rows)


class Watch:
    """Takes a snapshot every second while the game runs."""

    def __init__(self):
        self.shots, self.first, self.over = [], None, threading.Event()
        self.lock = threading.Lock()
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.thread.start()

    def look(self):
        with self.lock:
            self.shots.append(snapshot())

    def run(self):
        while not self.over.is_set():
            self.look()
            self.over.wait(1)

    def counted(self):
        """The counted part of the drive begins now."""
        self.look()
        self.first = len(self.shots) - 1

    def stop(self):
        self.over.set()
        self.thread.join()
        self.look()
        return self.shots[self.first or 0:]


def gpu_busy():
    if not shutil.which("nvidia-smi"):
        return None
    out = text_of(["nvidia-smi", "--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"]).split()
    return float(out[0]) if out and out[0].isdigit() else None


def wait_quiet(config, patience, calm):
    """Wait up to `patience` minutes until other programs have been idle for `calm` seconds."""
    end, told = time.time() + 60 * patience, None
    since, shot = time.time(), snapshot()
    while True:
        time.sleep(1)
        now = snapshot()
        load, gpu = load_between(config, [shot, now]), gpu_busy()
        shot = now
        reason = (None if not load else f"running: {', '.join(load['competitors'])}" if load["competitors"] else
                  f"other programs use {load['others']:.0f}% of the processor" if load["others"] > OTHERS_CPU else None)
        reason = reason or (f"the graphics card is {gpu:.0f}% busy" if gpu is not None and gpu > QUIET_GPU else None)
        if not reason:
            if time.time() - since >= calm:
                return
            continue
        since = time.time()
        if told is None or since - told > 60:
            print(f"  waiting for a quiet machine: {reason}" + (f" ({load_text(load)})" if load else ""), flush=True)
            told = since
        if since > end:
            raise Busy("the machine is not quiet: " + reason, load)
        time.sleep(3)


def mac_window_counts():
    """Count Quartz IDs once before the benchmark. Never ask for window descriptions."""
    try:
        cg = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
        cf = ctypes.CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")
        create = cg.CGWindowListCreate
        create.argtypes, create.restype = [ctypes.c_uint32, ctypes.c_uint32], ctypes.c_void_p
        count, release = cf.CFArrayGetCount, cf.CFRelease
        count.argtypes, count.restype = [ctypes.c_void_p], ctypes.c_long
        release.argtypes, release.restype = [ctypes.c_void_p], None

        def size(options):
            ids = create(options, 0)  # kCGNullWindowID
            if not ids:  # no GUI session
                return None
            try:
                return count(ids)
            finally:
                release(ids)

        return size(0), size(1)  # kCGWindowListOptionAll, kCGWindowListOptionOnScreenOnly
    except (OSError, AttributeError):
        return None, None


def mac_session_note(processes, counts):
    total, visible = counts
    parts = []
    if total is not None and visible is not None:
        parts.append(f"{total} window IDs, {visible} on screen")
    if any(name == "steam_osx" for name, _, _ in processes.values()):
        parts.append("Steam running")
    return "Mac session: " + ", ".join(parts) if parts else ""


def power_problem():
    if SYSTEM != "darwin":
        return None
    if "Battery Power" in text_of(["pmset", "-g", "batt"]):
        return "the Mac runs on battery: plug the charger in"
    if re.search(r"\b(low)?powermode\s+1\b", text_of(["pmset", "-g"])):
        return "Low Power Mode is on: turn it off in System Settings > Battery"
    return None


def machine():
    info = {"system": f"{platform.system()} {platform.release()} ({platform.version()})", "python": platform.python_version()}
    if SYSTEM == "win32":
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as key:
            info["cpu"] = winreg.QueryValueEx(key, "ProcessorNameString")[0].strip()
        kib = ctypes.c_ulonglong()
        ctypes.windll.kernel32.GetPhysicallyInstalledSystemMemory(ctypes.byref(kib))
        info["ram_gib"] = round(kib.value / 2**20)
    elif SYSTEM == "darwin":
        info["system"] = "macOS " + platform.mac_ver()[0]
        info["model"] = text_of(["sysctl", "-n", "hw.model"]).strip()
        info["cpu"] = text_of(["sysctl", "-n", "machdep.cpu.brand_string"]).strip()
        info["ram_gib"] = round(int(text_of(["sysctl", "-n", "hw.memsize"]) or 0) / 2**30)
    else:
        name = re.search(r"model name\s*: (.*)", Path("/proc/cpuinfo").read_text())
        info["cpu"] = name[1] if name else platform.machine()
        info["ram_gib"] = round(os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES") / 2**30)
    return info


def keep_awake():
    if SYSTEM == "darwin":
        subprocess.Popen(["caffeinate", "-dis", "-w", str(os.getpid())])
    elif SYSTEM == "win32":
        ctypes.windll.kernel32.SetThreadExecutionState(ctypes.c_uint(0x80000003))  # system and display, until we end


def to_front(pid):
    """Ask the system to bring the game's window to the front. It may refuse; the focus check decides."""
    try:
        if SYSTEM == "win32":
            front_windows(pid)
        elif SYSTEM == "darwin":
            front_macos(pid)
    except (OSError, AttributeError, ValueError) as error:
        print(f"  could not bring the window to the front ({error}): click it", flush=True)


def front_windows(pid):
    from ctypes import wintypes
    user32, kernel32 = ctypes.windll.user32, ctypes.windll.kernel32
    user32.GetForegroundWindow.restype = wintypes.HWND
    handles = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def collect(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(wintypes.HWND(hwnd), ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(wintypes.HWND(hwnd)) and user32.GetWindowTextLengthW(wintypes.HWND(hwnd)):
            handles.append(hwnd)
        return True

    user32.EnumWindows(collect, 0)
    if not handles:
        return
    hwnd, front = wintypes.HWND(handles[0]), user32.GetForegroundWindow()
    if front == hwnd.value:
        return
    # Windows lets a program take the focus only together with the thread that has it.
    mine = kernel32.GetCurrentThreadId()
    theirs = user32.GetWindowThreadProcessId(wintypes.HWND(front), None) if front else 0
    message = wintypes.MSG()
    user32.PeekMessageW(ctypes.byref(message), None, 0, 0, 0)
    joined = theirs and theirs != mine and user32.AttachThreadInput(mine, theirs, True)
    try:
        user32.BringWindowToTop(hwnd)
        user32.SetForegroundWindow(hwnd)
    finally:
        if joined:
            user32.AttachThreadInput(mine, theirs, False)


def front_macos(pid):
    """[[NSRunningApplication runningApplicationWithProcessIdentifier:pid] activateWithOptions:3]; needs no rights."""
    ctypes.CDLL("/System/Library/Frameworks/AppKit.framework/AppKit")
    objc = ctypes.CDLL("/usr/lib/libobjc.A.dylib")
    objc.objc_getClass.restype = objc.sel_registerName.restype = ctypes.c_void_p
    objc.objc_getClass.argtypes = objc.sel_registerName.argtypes = [ctypes.c_char_p]
    address = ctypes.cast(objc.objc_msgSend, ctypes.c_void_p).value
    find = ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_int)(address)
    activate = ctypes.CFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong)(address)
    app = find(objc.objc_getClass(b"NSRunningApplication"),
               objc.sel_registerName(b"runningApplicationWithProcessIdentifier:"), pid)
    if app:
        activate(app, objc.sel_registerName(b"activateWithOptions:"), 3)


# ---- one run -----------------------------------------------------------------------------

def command(config, exe, game_root, scene, mode, reflection, request, data):
    args = [str(ROOT / a) if a.startswith("settings/") else a for a in scene["args"]]
    argv = [str(exe), "--game-root", str(game_root), *config["common_args"], *args, "--car-reflections", reflection,
            "--aa", mode["aa"], "--resolution", size_text(request), "--drive-ticks", str(scene["ticks"]), "--data-dir", str(data)]
    if mode.get("fullscreen"):
        # A bare --drive --route opens a developer window that ignores --fullscreen.
        # An explicit settings file selects the same host as a normal launcher race.
        if "--settings" not in argv:
            argv.extend(["--settings", str(Path(data) / "settings.ini")])
        argv.append("--fullscreen")
    env = dict(config["environment"], **scene["environment"], GRID_EXTRA_CONTENT="off", WGPU_BACKEND=config["platforms"][SYSTEM]["backend"])
    return argv, env


def settings_text(mode, size):
    rows = mode["render"] if mode["render"] in ("native", "auto") else render_rows(size, mode["render"])
    return ("[osd]\nfps = on\n[front_end]\nshow = off\n[video]\n"
            f"render_height = {rows}\nrender_height_version = 2\npresent_mode = auto_no_vsync\nrefresh_pacing = off\n"
            + (f"metalfx = {mode['metalfx']}\n" if "metalfx" in mode else ""))


def thread_dump(app, path):
    """Windows: the stacks of all threads of a stuck game. Returns what became of it."""
    if SYSTEM != "win32":
        return "no thread dump on this system"
    import msvcrt
    try:
        with open(path, "wb") as file:
            # 0x1000 = MiniDumpWithThreadInfo; stacks and modules are always in it, the heap is not.
            ok = ctypes.windll.dbghelp.MiniDumpWriteDump(ctypes.c_void_p(int(app._handle)), app.pid,
                                                         ctypes.c_void_p(msvcrt.get_osfhandle(file.fileno())), 0x1000, None, None, None)
        return f"thread dump {path.name}" if ok else "the thread dump failed"
    except OSError as error:
        return f"the thread dump failed: {error}"


class Lines:
    """Reads the game's output on a thread of its own. The game waits when the pipe is full (4 KiB on
    Windows), so nothing that may wait for the game can be allowed to hold up the reading."""

    def __init__(self, app):
        self.app, self.lines = app, SimpleQueue()
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.thread.start()

    def run(self):
        try:
            for line in self.app.stdout:
                self.lines.put(line)
        finally:
            self.lines.put(None)

    def __iter__(self):
        while True:
            try:
                line = self.lines.get(timeout=1)  # a wait without an end would swallow Ctrl+C on Windows
            except Empty:
                continue
            if line is None:
                return
            yield line

    def close(self):
        """Call after the game has ended."""
        self.thread.join(10)
        if not self.thread.is_alive():
            self.app.stdout.close()


class Front:
    """Brings the game's window to the front on a thread of its own: Windows waits for the game's window there."""

    def __init__(self, pid):
        self.pid, self.thread = pid, None

    def ask(self):
        if self.thread is None or not self.thread.is_alive():
            self.thread = threading.Thread(target=to_front, args=(self.pid,), daemon=True)
            self.thread.start()


class Stuck:
    """Ends a game that shows no new frame: after START_LIMIT s without a first one, then after FRAME_LIMIT s."""

    def __init__(self, app, path):
        self.app, self.path, self.reason = app, path, None
        self.seen, self.limit, self.over = time.monotonic(), START_LIMIT, threading.Event()
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.thread.start()

    def frame(self):
        self.seen, self.limit = time.monotonic(), FRAME_LIMIT

    def run(self):
        while not self.over.wait(1):
            if time.monotonic() - self.seen > self.limit:
                what = "first" if self.limit == START_LIMIT else "new"
                self.reason = f"the game is stuck: no {what} frame for {self.limit} s, {thread_dump(self.app, self.path)}"
                self.app.kill()
                return

    def stop(self):
        self.over.set()
        self.thread.join()


def play(config, options, folder, scene, mode, reflection, size, scale):
    """Start the game once, read its log to the end of the drive and return the trace and the window's scale."""
    data = folder / "data"
    data.mkdir(parents=True)
    (data / "settings.ini").write_text(settings_text(mode, size), encoding="utf-8")
    (data / "camera.ini").write_text(f"current_camera = {scene['camera']}\n", encoding="utf-8")
    request = [round(v / scale) for v in size]
    argv, extra = command(config, options.exe, options.game_root, scene, mode, reflection, request, data)
    (folder / "command.json").write_text(json.dumps({"argv": argv, "environment": extra}, indent=2), encoding="utf-8")
    env = {k: v for k, v in os.environ.items() if not k.startswith(("GRID_", "WGPU_", "RUST_LOG", "NVSDK_NGX_"))} | extra
    trace, tries, shown_scale = Trace(), 0, scale
    with gzip.open(folder / "run.log.gz", "wt", encoding="utf-8") as log:
        app = subprocess.Popen(argv, cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                               encoding="utf-8", errors="replace", creationflags=NO_WINDOW)
        lines, front = Lines(app), Front(app.pid)
        watchdog = threading.Timer(180 + 0.05 * scene["ticks"], app.kill)
        watchdog.start()
        watch, stuck = Watch(), Stuck(app, folder / "hang.dmp")
        try:
            for line in lines:
                if line.startswith("present_frame "):
                    stuck.frame()
                line = re.sub(r"\x1b\[[0-9;]*m", "", line)
                log.write(line)
                trace.line(line)
                if line.startswith("frame_setup ") and tries == 0:
                    front.ask()
                    tries = 1
                if line.startswith("frame_stats "):
                    shown_scale = float(trace.setup["scale"])
                    if trace.windows and trace.setup["physical"] != size_text(size):
                        break  # wrong size: no need to drive to the end
                    if int(fields(line)["unfocused"]) and tries < 4:
                        front.ask()
                        tries += 1
                        if tries == 4:
                            print("  the game window has no focus: please click it", flush=True)
                    if len(trace.windows) == WARMUP_WINDOWS and watch.first is None:
                        watch.counted()
                if trace.finish or trace.errors or trace.stopped:
                    break
        finally:
            watchdog.cancel()
            stuck.stop()
            trace.load = load_between(config, watch.stop(), app.pid)
            if app.poll() is None:
                app.terminate()
                try:
                    app.wait(10)
                except subprocess.TimeoutExpired:
                    app.kill()
                    app.wait()
            lines.close()
    if stuck.reason and not trace.finish:
        raise Rejected(stuck.reason)
    return trace, shown_scale


def measure(config, options, folder, scene, mode, reflection, size, state, patience):
    """The result of one run, and whether it was there already. A disturbed run is repeated."""
    result = folder / "result.json"
    if result.exists():
        return json.loads(result.read_text(encoding="utf-8")), True
    for attempt in range(1, ATTEMPTS + 1):
        if folder.exists():
            folder.rename(folder.with_name(f"{folder.name}-rejected-{time.time_ns()}"))
        trace = None
        try:
            if not options.any_machine:
                if problem := power_problem():
                    raise Rejected(problem)
                wait_quiet(config, patience, state["calm"])
            trace, scale = play(config, options, folder, scene, mode, reflection, size, state["scale"])
            if scale != state["scale"] and trace.setup and trace.setup["physical"] != size_text(size):
                state["scale"] = scale
                raise Rejected(f"the display's scale is {scale:g}, starting again with a matching window")
            if options.any_machine:
                for window in trace.windows:
                    window["unfocused"] = 0
            trace.check(mode, reflection, size, scene["ticks"], scene.get("smoke", False))
            load = trace.load
            if load and not options.any_machine:
                if load["competitors"]:
                    raise Busy("another program started: " + ", ".join(load["competitors"]), load)
                if load["others"] > OTHERS_CPU:
                    raise Busy(f"other programs used {load['others']:.0f}% of the processor during the drive", load)
            item = trace.result()
            result.write_text(json.dumps(item), encoding="utf-8")
            state["calm"] = 1
            return item, False
        except Rejected as error:
            last, load = error, getattr(error, "load", None) or (trace and trace.load)
            text = str(error) + (f" ({load_text(load)})" if load and not isinstance(error, Busy) else "")
            print(f"  rejected ({attempt} of {ATTEMPTS}): {text}", flush=True)
            folder.mkdir(parents=True, exist_ok=True)
            (folder / "rejected.json").write_text(json.dumps({"reason": text, "load": load}, indent=2), encoding="utf-8")
            state["rejections"].append({"time": time.strftime("%H:%M:%S"), "run": folder.name, "scene": scene["id"], "reason": text, "load": load})
            if isinstance(error, Busy):
                state["calm"] = 10  # look longer before the next start
                if trace is None:
                    break  # it has waited long enough already
    if isinstance(last, Busy):
        raise last
    raise Broken(f"no valid run: {last}")


# ---- everything --------------------------------------------------------------------------

def mac_fullscreen(config, pixels):
    """Use the same fixed half-size 3D view for all three Mac modes."""
    name = "mac-fullscreen-" + size_text(pixels)
    mac = config["platforms"]["darwin"]
    mac["sizes"] = [name]
    config["sizes"][name] = {"pixels": pixels, "note": "Fullscreen, fixed 0.5x per axis"}
    for key in mac["modes"]:
        mode = config["modes"][key]
        mode.update(render="1/2", fullscreen=True)
        mode.setdefault("metalfx", "off")
    return name


def plan(config, options):
    here = config["platforms"][SYSTEM]
    work = []
    for name in options.size or here["sizes"]:
        entry = config["sizes"].get(name) or {"pixels": [int(v) for v in name.split("x")], "note": ""}
        modes = options.mode or here["modes"] + entry.get("extra_modes", [])
        keys = [(m, r) for m in modes for r in options.reflections or config["reflections"]]
        scenes = [s for s in config["scenes"] if not options.scene or s["id"] in options.scene]
        work.append((name, entry, keys, scenes))
    return work


def minutes(config, runs):
    load = config["platforms"][SYSTEM]["load_seconds"]
    return sum(load + 0.016 * scene["ticks"] for scene in runs) / 60


def self_test(config):
    """Check the numbers, the log reader and every mode's settings without the game."""
    assert metrics([10.] * 198 + [20.] * 2) == {"frames": 200, "fps": 1000 / 10.1, "low": 50.}
    assert render_size((2560, 1440), "2/3") == (1707, 960) and render_size((2560, 1440), "auto") is None
    assert "metalfx = temporal" in settings_text(config["modes"]["metalfx-temporal"], (2560, 1440))
    trace, frame, tick = Trace(), 0, 0
    trace.line("renderer adapter=\"Card X\" backend=Vulkan driver=\"D\" driver_info=\"1.2\" features=X")
    trace.line("car_reflections level=static size=128 sky_only=true")
    trace.line("graphics preset=Enhanced resolution=2560x1440 shadow_size=1")
    trace.line("frame_setup present_mode=AutoNoVsync physical=2560x1440 logical=2560x1440 scale=1 monitor_hz=[165.00] refresh_pacing=false")
    for _ in range(8):
        for _ in range(60):
            frame, tick = frame + 1, tick + 1
            trace.line(f"present_frame frame={frame} t_ms=1 dt_ms=16.0 tick={tick} alpha=0 view=x")
        trace.line("frame_stats fps=60 frames=60 sim_ticks_per_s=62.5 render=2560x1440 screen=2560x1440 unfocused=0 ft_hist=1")
    trace.line("drive_script_complete ticks=480 pose=[1] velocity=[2]")
    trace.check(config["modes"]["smaa"], "static", (2560, 1440), 480)
    run = trace.result()
    assert run["ticks"] == [122, 480] and trace.info["adapter"] == "Card X"
    done = compare([("smaa_static", 1, run), ("smaa_static", 2, run)], ["smaa_static"])
    assert done["ticks"] == [122, 480] and round(done["cells"]["smaa_static"]["fps"], 2) == 62.5
    wreck = Trace()
    wreck.line("present_frame frame=1 t_ms=1 dt_ms=16.0 tick=604 alpha=0")
    wreck.line("drive_race_result 12. You  Wrecked, 0 laps")
    assert wreck.stopped == "the car is out of the race at tick 604: Wrecked, 0 laps"
    # The game (50) with a child, this tool, a companion, a busy stranger, one that starts later, and 1 s of short-lived ones.
    me, friend = os.getpid(), config["platforms"][SYSTEM]["companions"][0]
    fixed = {70: ("kworker/1:0-events", 2, 500.0), 50: ("grid-app", me, 1.0), me: ("python", 7, 1.0), 9: (friend, 1, 1.0), 60: ("rclone", 1, 5.0)}
    later = {70: ("kworker/1:0-mm", 2, 500.0), 50: ("grid-app", me, 9.0), 51: ("helper", 50, 2.0), me: ("python", 7, 2.0), 9: (friend, 1, 4.0),
             60: ("rclone", 1, 8.0), 61: ("cargo", 1, 2.0)}
    load, core = load_between(config, [(0.0, 100.0, fixed), (5.0, None, {}), (10.0, 120.0, later)], 50), 10 / os.cpu_count()
    near = lambda a, seconds: abs(a - seconds * core) <= 0.051
    assert near(load["game"], 10) and near(load["tool"], 1) and near(load["companions"], 3), load
    assert near(load["others"], 3 + 2 + 1) and [t["pid"] for t in load["top"]] == [60, 61], load
    rows = read_ps("    1     0   0:12.34 /sbin/launchd\n  412     1 123:03,50 /System/My Files/WindowServer\n"
                   "  500     1   0:00.00 (bash)\n  501     1   0:00.01 \nnonsense\n  502     1 1-02:00:01 x\n")
    assert rows == {1: ("launchd", 0, 12.34), 412: ("windowserver", 1, 7383.5), 500: ("(bash)", 1, 0.0),
                    501: ("?", 1, 0.01), 502: ("x", 1, 93601.0)}, rows
    client = read_ps("  123 1 0:00.00 /Applications/Steam.app/Contents/MacOS/steam_osx")
    helper = read_ps("  123 1 0:00.01 /Applications/Steam.app/steam_osx_helper")
    assert mac_session_note(client, (3975, 24)) == "Mac session: 3975 window IDs, 24 on screen, Steam running"
    assert mac_session_note(helper, (23, 0)) == "Mac session: 23 window IDs, 0 on screen"
    assert mac_session_note(client, (None, None)) == "Mac session: Steam running"
    assert not mac_session_note({}, (None, 12))
    # Missed by one look, then there again with its whole life of 900 s: only the 1 s since the first look counts.
    shots = [(0.0, None, {5: ("a", 1, 899.0), 6: ("b", 1, 1.0)}), (1.0, None, {6: ("b", 1, 1.0)}),
             (2.0, None, {5: ("a", 1, 900.0), 6: ("b", 1, 1.0)})]
    assert abs(load_between(config, shots)["others"] - 50 / os.cpu_count()) <= 0.051
    assert load_between(config, [shots[0], (1.0, None, {})]) is None and load_between(config, []) is None
    assert load["competitors"] == ["cargo"] and "rclone [60]" in str(Busy("x", load))
    trace.windows[4]["unfocused"] = 3
    for change, expected in ((None, Rejected), ("metalfx-spatial", Broken)):
        try:
            trace.check(config["modes"][change or "smaa"], "static", (2560, 1440), 480)
        except (Rejected, Broken) as error:
            assert type(error) is expected or change, error
        else:
            raise AssertionError("a bad run passed")
    for system in config["platforms"].values():
        assert set(system["modes"]) <= set(config["modes"]) and set(system["sizes"]) <= set(config["sizes"])
    assert "Donington" in markdown(config, None, [("smaa", "static")], {config["scenes"][0]["id"]: done})
    # The fullscreen comparison must never mix native SMAA, auto height or a MetalFX fallback.
    pixels = [3024, 1890]
    profile = mac_fullscreen(config, pixels)
    assert config["platforms"]["darwin"]["sizes"] == [profile]
    trace.line("front_end version=1 event=window_shown physical=3024x1890 mode=fullscreen")
    trace.line("screen_transition version=1 event=window_shown physical=3024x1890 mode=windowed")
    trace.setup.update(physical="3024x1890")
    for w in trace.windows:
        w.update(render="1512x945", screen="3024x1890", unfocused=0)
    for key, fx in [("smaa", "off"), ("metalfx-spatial", "spatial"), ("metalfx-temporal", "temporal")]:
        mode = config["modes"][key]
        argv, _ = command(config, "exe", "game", config["scenes"][0], mode, "static", (1512, 945), "data")
        settings = settings_text(mode, pixels).splitlines()
        assert "--settings" in argv and "--fullscreen" in argv and "render_height = 945" in settings and f"metalfx = {fx}" in settings
        if fx != "off":
            trace.line(f"metalfx {fx}=active input=1512x945 output=3024x1890")
        trace.check(mode, "static", pixels, 480)
    for key in ("smaa", "metalfx-spatial", "metalfx-temporal"):
        if key == "metalfx-temporal":
            trace.windows[-1]["render"] = "2016x1260"
        try:
            trace.check(config["modes"][key], "static", pixels, 480)
        except Broken:
            continue
        raise AssertionError(f"wrong upscaler or render size passed for {key}")
    # The game must be able to write and end while nobody takes its lines.
    app = subprocess.Popen([sys.executable, "-I", "-c", "print(('x' * 99 + chr(10)) * 20000, end='')"], stdout=subprocess.PIPE,
                           text=True, creationflags=NO_WINDOW)
    lines = Lines(app)
    assert app.wait(60) == 0 and sum(1 for _ in lines) == 20000
    lines.close()
    print("self-test passed")


def main():
    config = json.loads(CONFIG.read_text(encoding="utf-8"))
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0], epilog="docs/GRAPHICS_AA_BENCHMARK.md")
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release" / ("grid-app.exe" if SYSTEM == "win32" else "grid-app"))
    parser.add_argument("--game-root", type=Path, help="folder of the installed Race Driver: GRID")
    parser.add_argument("--out", type=Path, help="results folder (default local/aa-benchmark/<start of the program's hash>)")
    sizes = parser.add_mutually_exclusive_group()
    sizes.add_argument("--mac-fullscreen", metavar="WxH",
                       help="macOS fullscreen output in physical pixels, fixed half-resolution 3D view in every mode")
    sizes.add_argument("--size", action="append", metavar="NAME|WxH", help="window size in real pixels: " + ", ".join(config["sizes"]))
    parser.add_argument("--scene", action="append", choices=[s["id"] for s in config["scenes"]])
    parser.add_argument("--mode", action="append", choices=list(config["modes"]))
    parser.add_argument("--reflections", action="append", choices=list(config["reflections"]))
    parser.add_argument("--patience", type=float, default=20, metavar="MINUTES",
                        help="longest wait for a quiet machine when no other scene is left (default 20)")
    parser.add_argument("--quick", action="store_true", help="one pass instead of two")
    parser.add_argument("--dry-run", action="store_true", help="print the commands and the expected minutes")
    parser.add_argument("--any-machine", action="store_true", help="tool check only: no focus, load or power checks; the numbers mean nothing")
    parser.add_argument("--self-test", action="store_true")
    options = parser.parse_args()
    if options.self_test:
        return self_test(config)
    profile = None
    if options.mac_fullscreen is not None:
        if SYSTEM != "darwin" or not re.fullmatch(r"[0-9]{3,5}x[0-9]{3,5}", options.mac_fullscreen):
            parser.error("--mac-fullscreen requires macOS and an output size such as 3024x1890")
        pixels = [int(v) for v in options.mac_fullscreen.split("x")]
        if any(v % 2 for v in pixels) or not (320 <= pixels[0] <= 16384 and 480 <= pixels[1] <= 8640):
            parser.error("--mac-fullscreen needs even dimensions and a supported render height")
        if not set(options.mode or []) <= set(config["platforms"]["darwin"]["modes"]):
            parser.error("--mac-fullscreen supports smaa, metalfx-spatial and metalfx-temporal only")
        profile = mac_fullscreen(config, pixels)
    work = plan(config, options)
    passes = 1 if options.quick else 2
    if options.dry_run:
        for name, entry, keys, scenes in work:
            runs = [s for s in scenes for _ in keys] * passes
            size = entry["pixels"]
            print(f"# {name}: {size_text(size)} pixels, {len(runs)} runs, about {minutes(config, runs):.0f} minutes. {entry['note']}")
            for scene in scenes:
                for mode, reflection in keys:
                    request = [round(v / config["platforms"][SYSTEM]["scale"]) for v in size]
                    argv, env = command(config, options.exe, options.game_root or "GAME", scene, config["modes"][mode], reflection, request, "DATA")
                    print(" ".join(f"{k}={v}" for k, v in env.items()), subprocess.list2cmdline(argv))
                    if scene is scenes[0] and reflection == keys[0][1]:
                        print("    settings.ini:", settings_text(config["modes"][mode], size).replace("\n", "; "))
        print(f"# expected total: {sum(minutes(config, [s for s in w[3] for _ in w[2]] * passes) for w in work):.0f} minutes")
        return 0
    if not options.exe.is_file():
        parser.error(f"no program at {options.exe}; build it first (docs/GRAPHICS_AA_BENCHMARK.md)")
    if not options.game_root or not options.game_root.is_dir():
        parser.error("--game-root needs the folder of the installed game")
    options.exe, options.game_root = options.exe.resolve(), options.game_root.resolve()
    sha = hashlib.sha256(options.exe.read_bytes()).hexdigest()
    key = sha[:12] + ("-" + profile if profile else "")
    out = (options.out or ROOT / "local/aa-benchmark" / key).resolve()
    out.mkdir(parents=True, exist_ok=True)
    stamp = {"exe_sha256": sha, "scenes_sha256": hashlib.sha256(CONFIG.read_bytes()).hexdigest(), "passes": passes,
             "checks": not options.any_machine}
    if profile:
        stamp["profile"] = profile
    receipt = out / "started.json"
    if receipt.exists():
        if json.loads(receipt.read_text(encoding="utf-8")) != stamp:
            parser.error(f"{out} holds runs of another program, scene file or option; choose another --out")
    receipt.write_text(json.dumps(stamp), encoding="utf-8")
    if not options.any_machine and (problem := power_problem()):
        parser.error(problem)
    if SYSTEM == "darwin" and (note := mac_session_note(snapshot()[2], mac_window_counts())):
        print(note, flush=True)
    keep_awake()
    todo = [s for _, _, keys, scenes in work for s in scenes for _ in keys] * passes
    print(f"{len(todo)} runs, about {minutes(config, todo):.0f} minutes. Do not touch the keyboard, the mouse or other "
          f"windows until it is done.\nResults: {out}", flush=True)
    state = {"scale": config["platforms"][SYSTEM]["scale"], "calm": 1, "rejections": []}
    summary = stamp | {"machine": machine(), "date": time.strftime("%Y-%m-%d"), "sizes": {}, "failures": [], "disturbed": [], "rejections": state["rejections"]}
    started, count, fresh = time.time(), 0, 0
    for name, entry, keys, scenes in work:
        order = [(1, k) for k in keys] + [(2, k) for k in reversed(keys)] * (passes - 1)
        part = summary["sizes"][name] = {"pixels": entry["pixels"], "scenes": {}}
        queue = [(scene, 1, count + i * len(order)) for i, scene in enumerate(scenes)]
        count += len(order) * len(scenes)
        while queue:
            scene, turn_of_scene, before = queue.pop(0)
            runs = []
            patience = min(options.patience, SHORT_WAIT) if queue else options.patience
            try:
                for turn, (mode, reflection) in order:
                    key = f"{mode}_{reflection}"
                    print(f"[{before + len(runs) + 1}/{len(todo)}] {name} {scene['label']}: {config['modes'][mode]['label']}, {reflection}", flush=True)
                    item, kept = measure(config, options, out / name / scene["id"] / f"{turn}-{key}", scene,
                                         config["modes"][mode], reflection, entry["pixels"], state, patience)
                    fresh += not kept
                    runs.append((key, turn, item))
                    summary["program"] = item["info"] | {"display": item["setup"].get("monitor_hz"), "scale": item["setup"]["scale"]}
                names = [f"{m}_{r}" for m, r in keys]
                done = compare(runs, names)
                for mode, reflection in keys:  # a disturbed pass: measure both again, once
                    key = f"{mode}_{reflection}"
                    if options.any_machine or done["cells"][key]["spread_fps"] <= MAX_GAP:
                        continue
                    print(f"  {config['modes'][mode]['label']}, {reflection}: the passes differ by "
                          f"{done['cells'][key]['spread_fps']:.1f}%, measuring both again", flush=True)
                    runs = [r for r in runs if r[0] != key]
                    for turn in range(1, passes + 1):
                        item, kept = measure(config, options, out / name / scene["id"] / f"{turn}-{key}-again", scene,
                                             config["modes"][mode], reflection, entry["pixels"], state, patience)
                        fresh += not kept
                        runs.append((key, turn, item))
                part["scenes"][scene["id"]] = done = compare(runs, names)
                for key in names:
                    if done["cells"][key]["spread_fps"] > MAX_GAP:
                        summary["disturbed"].append(f"{name} {scene['label']} {key}: {done['cells'][key]['spread_fps']:.1f}%")
            except Busy as error:
                if turn_of_scene < ROUNDS:
                    print(f"  putting off {scene['label']}; finished runs are kept", flush=True)
                    queue.append((scene, turn_of_scene + 1, before))
                else:
                    summary["failures"].append({"size": name, "scene": scene["id"], "reason": str(error)})
                    print(f"  FAILED {scene['label']}: {error}", flush=True)
            except Broken as error:
                summary["failures"].append({"size": name, "scene": scene["id"], "reason": str(error)})
                print(f"  FAILED {scene['label']}: {error}", flush=True)
            table = markdown(config, entry, keys, part["scenes"])
            part["table"] = table
            (out / f"table-{name}.md").write_text(table + "\n", encoding="utf-8")
            (out / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
        cells = [c for s in part["scenes"].values() for c in s["cells"].values()]
        if cells:
            print(f"\n{name}, {size_text(entry['pixels'])} pixels:\n{table}\n"
                  f"{sum(c['frames'] for c in cells)} frames; largest gap between passes "
                  f"{max(c['spread_fps'] for c in cells):.2f}% (average), {max(c['spread_low'] for c in cells):.2f}% (1% low)\n", flush=True)
    print(f"{'FAILED: ' + str(len(summary['failures'])) + ' scene(s)' if summary['failures'] else 'DONE'} "
          f"after {(time.time() - started) / 60:.0f} minutes, {fresh} new runs. Tables and summary.json: {out}")
    if summary["disturbed"]:
        print("DISTURBED, do not publish: the passes still differ by more than "
              f"{MAX_GAP}%: " + "; ".join(summary["disturbed"]))
    return 1 if summary["failures"] or summary["disturbed"] else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        sys.exit("\nstopped; start the same command again to go on")
