#!/usr/bin/env python3
"""Measure FPS per anti-aliasing mode and car reflection level on Windows, macOS and Linux and print the README table (docs/GRAPHICS_AA_BENCHMARK.md).

Every run opens the game's own window, drives a fixed script and logs every frame. The four scenes
run in all modes, then again in opposite order. Only ticks that every run of a scene has measured
count. Average FPS is 1000 / mean frame time; 1% low is the same for the slowest 1% of the frames.

  python3 tools/aa_benchmark.py --exe target/release/grid-app --game-root "/path/to/Grid"
  python3 tools/aa_benchmark.py --dry-run --game-root X     commands and expected minutes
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
QUIET_CPU = 15  # percent of all cores in use before a run
QUIET_GPU = 20
OTHERS_CPU = 10  # percent of all cores that other programs may use on average during the drive
MAX_GAP = 3  # percent between the average FPS of both passes; above it both are measured again, once
STALL_MS = 10_000  # frames go on but the drive does not
WARMUP_WINDOWS = 2  # one-second windows left out at the start of the drive
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)


class Rejected(Exception):
    """This run does not count; the same run may pass on the next attempt."""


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
        self.load = []      # (seconds, busy core seconds of the machine, core seconds of the game)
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
        if "metalfx" in mode:
            if (info.get("metalfx"), info.get("metalfx_state")) != (mode["metalfx"], "active"):
                raise Broken(f"MetalFX {mode['metalfx']} is not active: {info.get('metalfx')}={info.get('metalfx_state')}")
        elif info.get("metalfx_state") == "active":
            raise Broken("MetalFX is active in a native run")
        expected = render_size(size, mode["render"])
        drawn = {w["render"] for w in used if w["render"]}
        if expected and mode["aa"] != "dlss-quality":
            for text in drawn:
                got = tuple(map(int, text.split("x")))
                if max(abs(a - b) for a, b in zip(got, expected)) > 1:
                    raise Broken(f"3D view {text}, expected {size_text(expected)}")

    def others(self):
        """Percent of all cores that other programs used on average while the counted ticks ran, or None."""
        load = self.load[WARMUP_WINDOWS - 1:]
        if len(load) < 2 or None in load[0] or None in load[-1]:
            return None
        seconds, busy, game = (b - a for a, b in zip(load[0], load[-1]))
        return max(0.0, 100 * (busy - game) / (seconds * os.cpu_count()))

    def result(self):
        used = self.windows[WARMUP_WINDOWS:]
        rows = [int(w["render"].split("x")[1]) for w in used if w["render"]]
        return {"trace": self.frames, "ticks": [used[0]["first"] + 1, used[-1]["last"]],
                "finish": self.finish, "info": self.info, "setup": self.setup,
                "input": self.info.get("dlss_input") or self.info.get("metalfx_input") or (used[0]["render"] or ""),
                "others_cpu": self.others(), "mean_rows": statistics.fmean(rows) if rows else None}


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
        return subprocess.run(command, capture_output=True, text=True, errors="replace", timeout=20,
                              creationflags=NO_WINDOW).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


def processes():
    """{pid: lower-case program name without .exe}"""
    found = {}
    if SYSTEM == "win32":
        import csv
        for row in csv.reader(text_of(["tasklist", "/FO", "CSV", "/NH"]).splitlines()):
            if len(row) > 1 and row[1].isdigit():
                found[int(row[1])] = row[0].lower().removesuffix(".exe")
    else:
        for line in text_of(["ps", "-A", "-o", "pid=,comm="]).splitlines():
            pid, _, name = line.strip().partition(" ")
            if pid.isdigit():
                found[int(pid)] = name.strip().rsplit("/", 1)[-1].lower()
    return found


def competitors(config, own=()):
    names = set(config["competitors"])
    return sorted({n for pid, n in processes().items() if n in names and pid not in own})


def cpu_times():
    """(busy, all) time of the whole machine since its start, in one unit."""
    if SYSTEM == "win32":
        idle, kernel, user = (ctypes.c_ulonglong() for _ in range(3))
        ctypes.windll.kernel32.GetSystemTimes(ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user))
        return kernel.value + user.value - idle.value, kernel.value + user.value  # kernel time contains idle time
    if SYSTEM == "linux":
        v = list(map(int, Path("/proc/stat").read_text().split("\n", 1)[0].split()[1:9]))
        return sum(v) - v[3] - v[4], sum(v)
    mach = ctypes.CDLL(None)
    mach.mach_host_self.restype = ctypes.c_uint
    ticks, count = (ctypes.c_uint * 4)(), ctypes.c_uint(4)
    if mach.host_statistics(ctypes.c_uint(mach.mach_host_self()), 3, ticks, ctypes.byref(count)):  # HOST_CPU_LOAD_INFO
        return None
    return sum(ticks) - ticks[2], sum(ticks)  # user, system, idle, nice


def cpu_busy():
    """Percent of all cores in use over one second, or None."""
    a = cpu_times()
    time.sleep(1)
    b = cpu_times()
    return 100 * (b[0] - a[0]) / max(1, b[1] - a[1]) if a and b else None


def game_seconds(app):
    """Processor seconds the game has used so far, or None."""
    if SYSTEM == "win32":
        made, ended, kernel, user = (ctypes.c_ulonglong() for _ in range(4))
        ok = ctypes.windll.kernel32.GetProcessTimes(ctypes.c_void_p(int(app._handle)), *map(ctypes.byref, (made, ended, kernel, user)))
        return (kernel.value + user.value) / 1e7 if ok else None
    if SYSTEM == "linux":
        v = Path(f"/proc/{app.pid}/stat").read_text().rsplit(")", 1)[1].split()
        return (int(v[11]) + int(v[12])) / os.sysconf("SC_CLK_TCK")
    parts = text_of(["ps", "-o", "time=", "-p", str(app.pid)]).strip().split(":")
    return sum(float(p) * 60 ** i for i, p in enumerate(reversed(parts))) if parts[0] else None


def load_sample(app):
    """(seconds, busy core seconds of the machine, core seconds of the game)"""
    now = time.monotonic()
    try:
        times = cpu_times()
        per_second = 1e7 if SYSTEM == "win32" else os.sysconf("SC_CLK_TCK")
        return now, times and times[0] / per_second, game_seconds(app)
    except (OSError, AttributeError, ValueError, IndexError):
        return now, None, None


def gpu_busy():
    if not shutil.which("nvidia-smi"):
        return None
    out = text_of(["nvidia-smi", "--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"]).split()
    return float(out[0]) if out and out[0].isdigit() else None


def wait_quiet(config):
    """Wait up to two minutes until the machine has nothing else to do."""
    end, told = time.time() + 120, None
    while True:
        names, cpu, gpu = competitors(config), cpu_busy(), gpu_busy()
        reason = (f"running: {', '.join(names)}" if names else
                  f"processor {cpu:.0f}% busy" if cpu is not None and cpu > QUIET_CPU else
                  f"graphics card {gpu:.0f}% busy" if gpu is not None and gpu > QUIET_GPU else None)
        if not reason:
            return
        if reason != told:
            print(f"  waiting for a quiet machine ({reason})", flush=True)
            told = reason
        if time.time() > end:
            raise Rejected("the machine is not quiet: " + reason)
        time.sleep(4)


def power_problem():
    if SYSTEM != "darwin":
        return None
    if "Battery Power" in text_of(["pmset", "-g", "batt"]):
        return "the Mac runs on battery: plug the charger in"
    if re.search(r"lowpowermode\s+1", text_of(["pmset", "-g"])):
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
    env = dict(config["environment"], **scene["environment"], WGPU_BACKEND=config["platforms"][SYSTEM]["backend"])
    return argv, env


def settings_text(mode, size):
    rows = mode["render"] if mode["render"] in ("native", "auto") else render_rows(size, mode["render"])
    return ("[osd]\nfps = on\n[front_end]\nshow = off\n[video]\n"
            f"render_height = {rows}\nrender_height_version = 2\npresent_mode = auto_no_vsync\nrefresh_pacing = off\n"
            + (f"metalfx = {mode['metalfx']}\n" if "metalfx" in mode else ""))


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
    trace, tries, seen, shown_scale = Trace(), 0, set(), scale
    with subprocess.Popen(argv, cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                          encoding="utf-8", errors="replace", creationflags=NO_WINDOW) as app, \
            gzip.open(folder / "run.log.gz", "wt", encoding="utf-8") as log:
        watchdog = threading.Timer(180 + 0.05 * scene["ticks"], app.kill)
        watchdog.start()
        try:
            for line in app.stdout:
                line = re.sub(r"\x1b\[[0-9;]*m", "", line)
                log.write(line)
                trace.line(line)
                if line.startswith("frame_setup ") and tries == 0:
                    to_front(app.pid)
                    tries = 1
                if line.startswith("frame_stats "):
                    shown_scale = float(trace.setup["scale"])
                    if trace.windows and trace.setup["physical"] != size_text(size):
                        break  # wrong size: no need to drive to the end
                    if int(fields(line)["unfocused"]) and tries < 4:
                        to_front(app.pid)
                        tries += 1
                        if tries == 4:
                            print("  the game window has no focus: please click it", flush=True)
                    if trace.windows and len(trace.windows) % 8 == 1:
                        threading.Thread(target=lambda: seen.update(competitors(config, {app.pid})), daemon=True).start()
                if line.startswith("frame_stats ") and trace.windows:
                    trace.load.append(load_sample(app))
                if trace.finish or trace.errors or trace.stopped:
                    break
        finally:
            watchdog.cancel()
            if app.poll() is None:
                app.terminate()
                try:
                    app.wait(10)
                except subprocess.TimeoutExpired:
                    app.kill()
    if seen and not options.any_machine:
        raise Rejected("another program started: " + ", ".join(sorted(seen)))
    return trace, shown_scale


def measure(config, options, folder, scene, mode, reflection, size, state):
    result = folder / "result.json"
    if result.exists():
        return json.loads(result.read_text(encoding="utf-8")), True
    for attempt in range(1, ATTEMPTS + 1):
        if folder.exists():
            folder.rename(folder.with_name(f"{folder.name}-rejected-{time.time_ns()}"))
        try:
            if not options.any_machine:
                if problem := power_problem():
                    raise Rejected(problem)
                wait_quiet(config)
            trace, scale = play(config, options, folder, scene, mode, reflection, size, state["scale"])
            if scale != state["scale"] and trace.setup and trace.setup["physical"] != size_text(size):
                state["scale"] = scale
                raise Rejected(f"the display's scale is {scale:g}, starting again with a matching window")
            if options.any_machine:
                for window in trace.windows:
                    window["unfocused"] = 0
            trace.check(mode, reflection, size, scene["ticks"], scene.get("smoke", False))
            item = trace.result()
            if not options.any_machine and (item["others_cpu"] or 0) > OTHERS_CPU:
                raise Rejected(f"other programs used {item['others_cpu']:.0f}% of the processor during the drive")
            result.write_text(json.dumps(item), encoding="utf-8")
            return item, False
        except Rejected as error:
            print(f"  rejected ({attempt} of {ATTEMPTS}): {error}", flush=True)
            last = error
    raise Broken(f"no valid run: {last}")


# ---- everything --------------------------------------------------------------------------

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
    trace.load = [(t, 5.0 * t, 3.0 * t) for t in range(8)]
    assert round(trace.others(), 3) == round(200 / os.cpu_count(), 3)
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
    print("self-test passed")


def main():
    config = json.loads(CONFIG.read_text(encoding="utf-8"))
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0], epilog="docs/GRAPHICS_AA_BENCHMARK.md")
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release" / ("grid-app.exe" if SYSTEM == "win32" else "grid-app"))
    parser.add_argument("--game-root", type=Path, help="folder of the installed Race Driver: GRID")
    parser.add_argument("--out", type=Path, help="results folder (default local/aa-benchmark/<start of the program's hash>)")
    parser.add_argument("--size", action="append", metavar="NAME|WxH", help="window size in real pixels: " + ", ".join(config["sizes"]))
    parser.add_argument("--scene", action="append", choices=[s["id"] for s in config["scenes"]])
    parser.add_argument("--mode", action="append", choices=list(config["modes"]))
    parser.add_argument("--reflections", action="append", choices=list(config["reflections"]))
    parser.add_argument("--quick", action="store_true", help="one pass instead of two")
    parser.add_argument("--dry-run", action="store_true", help="print the commands and the expected minutes")
    parser.add_argument("--any-machine", action="store_true", help="tool check only: no focus, load or power checks; the numbers mean nothing")
    parser.add_argument("--self-test", action="store_true")
    options = parser.parse_args()
    if options.self_test:
        return self_test(config)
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
    out = (options.out or ROOT / "local/aa-benchmark" / sha[:12]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    stamp = {"exe_sha256": sha, "scenes_sha256": hashlib.sha256(CONFIG.read_bytes()).hexdigest(), "passes": passes,
             "checks": not options.any_machine}
    receipt = out / "started.json"
    if receipt.exists():
        if json.loads(receipt.read_text(encoding="utf-8")) != stamp:
            parser.error(f"{out} holds runs of another program, scene file or option; choose another --out")
    receipt.write_text(json.dumps(stamp), encoding="utf-8")
    if not options.any_machine and (problem := power_problem()):
        parser.error(problem)
    keep_awake()
    todo = [s for _, _, keys, scenes in work for s in scenes for _ in keys] * passes
    print(f"{len(todo)} runs, about {minutes(config, todo):.0f} minutes. Do not touch the keyboard, the mouse or other "
          f"windows until it is done.\nResults: {out}", flush=True)
    state = {"scale": config["platforms"][SYSTEM]["scale"]}
    summary = stamp | {"machine": machine(), "date": time.strftime("%Y-%m-%d"), "sizes": {}, "failures": [], "disturbed": []}
    started, count, fresh = time.time(), 0, 0
    for name, entry, keys, scenes in work:
        order = [(1, k) for k in keys] + [(2, k) for k in reversed(keys)] * (passes - 1)
        part = summary["sizes"][name] = {"pixels": entry["pixels"], "scenes": {}}
        for scene in scenes:
            runs = []
            before, count = count, count + len(order)
            try:
                for turn, (mode, reflection) in order:
                    key = f"{mode}_{reflection}"
                    print(f"[{before + len(runs) + 1}/{len(todo)}] {name} {scene['label']}: {config['modes'][mode]['label']}, {reflection}", flush=True)
                    item, kept = measure(config, options, out / name / scene["id"] / f"{turn}-{key}", scene,
                                         config["modes"][mode], reflection, entry["pixels"], state)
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
                                             config["modes"][mode], reflection, entry["pixels"], state)
                        fresh += not kept
                        runs.append((key, turn, item))
                part["scenes"][scene["id"]] = done = compare(runs, names)
                for key in names:
                    if done["cells"][key]["spread_fps"] > MAX_GAP:
                        summary["disturbed"].append(f"{name} {scene['label']} {key}: {done['cells'][key]['spread_fps']:.1f}%")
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
