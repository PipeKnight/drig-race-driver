"""Window first-frames check: every launch mode's window opens hidden and shows no blank (system white) frame while it loads.

Usage: py -I tools/window_first_frames.py EXE OUT_DIR --mode MODE[,MODE...] [--backend vulkan|dx12]
       [--route ROUTE] [--sample-ms MS] [--timeout S] [--game-root DIR] [--expect-blank]

Starts EXE silently (GRID_AUDIO=off) in one launch mode, finds the top-level windows of its process
tree (EnumWindows, Toolhelp parent ids) and, from the first moment one is visible, samples its
client area every few milliseconds for SAMPLE_MS (StretchBlt of the screen into a 32x18 halftone
thumbnail). A sample is blank when at least 90 % of the thumbnail's pixels have every channel at
0xD0 or above: the system's unpainted window, which the owner saw as a white flash while a race
loaded. Then it stops the process tree. Modes:

  hosted-scripted     --settings RACE --drive-ticks N   (one-window host; the smoke runners' race)
  hosted-interactive  --settings RACE, autopilot         (one-window host, drive input, fade)
  player-race         --race with DATA/settings.ini      (player quick start: menu -> race)
  menu                no flags                            (player front end, one window)
  menu-fullscreen     --fullscreen                        (borderless full screen)
  career              --career                            (career front end, one window)
  dev-race            --drive --route R --drive-ticks N   (own window, no drive input)
  viewer              --route R                           (static resource viewer, own window)
  menu-screen         --menu-screen                       (event menu, own window)
  career-screen       --career-screen                     (career screen, own window)
  processes           GRID_FRONT_END=processes --menu     (supervisor; the menu in a child process)

Verdict per mode: PASS when a window became visible within TIMEOUT, no sample was blank and the
log has an `event=window_shown` line (transition.rs / front_end_host.rs); `--expect-blank` inverts
the blank part (to show on an old build that the check catches the flash). The screen is read, so
another window over the game's shows in the samples: `fg=` is the share of samples with the game's
window in the foreground; under 90% the verdict is COVERED (rerun). Logs and `result.json` stay in OUT_DIR/MODE. Windows only.
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import subprocess
import sys
import time
from ctypes import wintypes
from pathlib import Path

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

THUMB_W, THUMB_H = 32, 18
RACE_INI = (
    "[game]\nroute = {route}\ncar = df3\n[drive]\nenabled = on\nlaps = 1\nopponents = 3\n"
    "[sound]\neffects = 0\nspeech = 0\nmusic = 0\n[front_end]\nshow = off\n[diagnostics]\nautopilot = on\n"
    "[private]\nbody_contacts = derive\nbody_events = derive\ndeformation = derive\n"
)
SILENT_INI = "[sound]\neffects = 0\nspeech = 0\nmusic = 0\n"
WINDOW = ["--windowed", "--resolution", "1280x720"]


def mode_args(mode: str, out: Path, route: str) -> tuple[list[str], dict[str, str]]:
    data = out / "data"
    data.mkdir(parents=True, exist_ok=True)
    race = out / "race.ini"
    race.write_text(RACE_INI.format(route=route), encoding="utf-8")
    (data / "settings.ini").write_text(
        RACE_INI.format(route=route) if mode == "player-race" else SILENT_INI, encoding="utf-8"
    )
    d = ["--data-dir", str(data)]
    table = {
        "hosted-scripted": (["--settings", str(race), *d, *WINDOW, "--drive-ticks", "6000"], {}),
        "hosted-interactive": (["--settings", str(race), *d, *WINDOW], {"GRID_AUTOPILOT": "1"}),
        "player-race": ([*d, *WINDOW, "--race"], {}),
        "menu": ([*d, *WINDOW], {}),
        "menu-fullscreen": ([*d, "--fullscreen"], {}),
        "career": (["--career", *d, *WINDOW], {}),
        "dev-race": (["--drive", "--route", route, "--drive-ticks", "6000", *d], {"GRID_AUTOPILOT": "1"}),
        "viewer": (["--route", route, *d], {}),
        "menu-screen": (["--menu-screen", *d], {}),
        "career-screen": (["--career-screen", *d], {}),
        "processes": (["--menu", *d], {"GRID_FRONT_END": "processes"}),
    }
    if mode not in table:
        raise SystemExit(f"unknown mode {mode}; one of {', '.join(table)}")
    return table[mode]


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [
        ("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD), ("th32ProcessID", wintypes.DWORD),
        ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wintypes.DWORD),
        ("cntThreads", wintypes.DWORD), ("th32ParentProcessID", wintypes.DWORD),
        ("pcPriClassBase", ctypes.c_long), ("dwFlags", wintypes.DWORD), ("szExeFile", ctypes.c_wchar * 260),
    ]


kernel32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE


def process_tree(root: int) -> set[int]:
    snap = kernel32.CreateToolhelp32Snapshot(2, 0)
    parents: dict[int, int] = {}
    entry = PROCESSENTRY32W()
    entry.dwSize = ctypes.sizeof(entry)
    ok = kernel32.Process32FirstW(snap, ctypes.byref(entry))
    while ok:
        parents[entry.th32ProcessID] = entry.th32ParentProcessID
        ok = kernel32.Process32NextW(snap, ctypes.byref(entry))
    kernel32.CloseHandle(snap)
    tree = {root}
    grew = True
    while grew:
        grew = False
        for pid, parent in parents.items():
            if parent in tree and pid not in tree:
                tree.add(pid)
                grew = True
    return tree


WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)


def windows_of(pids: set[int]) -> list[tuple[int, bool]]:
    found: list[tuple[int, bool]] = []

    def visit(hwnd, _):
        pid = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        if pid.value in pids and user32.GetWindow(hwnd, 4) == 0:  # GW_OWNER: top-level, unowned
            rect = wintypes.RECT()
            user32.GetClientRect(hwnd, ctypes.byref(rect))
            if rect.right > 64 and rect.bottom > 64:
                found.append((hwnd, bool(user32.IsWindowVisible(hwnd))))
        return True

    user32.EnumWindows(WNDENUMPROC(visit), 0)
    return found


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", wintypes.DWORD), ("biWidth", ctypes.c_long), ("biHeight", ctypes.c_long),
        ("biPlanes", wintypes.WORD), ("biBitCount", wintypes.WORD), ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD), ("biXPelsPerMeter", ctypes.c_long), ("biYPelsPerMeter", ctypes.c_long),
        ("biClrUsed", wintypes.DWORD), ("biClrImportant", wintypes.DWORD),
    ]


def thumbnail(hwnd: int) -> tuple[float, float] | None:
    """(blank share, mean luma 0..1) of the window's client area as shown on screen."""
    rect = wintypes.RECT()
    if not user32.GetClientRect(hwnd, ctypes.byref(rect)) or rect.right <= 0 or rect.bottom <= 0:
        return None
    origin = wintypes.POINT(0, 0)
    user32.ClientToScreen(hwnd, ctypes.byref(origin))
    screen = user32.GetDC(0)
    mem = gdi32.CreateCompatibleDC(screen)
    bmp = gdi32.CreateCompatibleBitmap(screen, THUMB_W, THUMB_H)
    old = gdi32.SelectObject(mem, bmp)
    gdi32.SetStretchBltMode(mem, 4)  # HALFTONE: an average, not a sample
    gdi32.StretchBlt(mem, 0, 0, THUMB_W, THUMB_H, screen, origin.x, origin.y, rect.right, rect.bottom, 0x00CC0020)
    header = BITMAPINFOHEADER(ctypes.sizeof(BITMAPINFOHEADER), THUMB_W, -THUMB_H, 1, 32, 0, 0, 0, 0, 0, 0)
    pixels = (ctypes.c_ubyte * (THUMB_W * THUMB_H * 4))()
    gdi32.SelectObject(mem, old)
    gdi32.GetDIBits(mem, bmp, 0, THUMB_H, pixels, ctypes.byref(header), 0)
    gdi32.DeleteObject(bmp)
    gdi32.DeleteDC(mem)
    user32.ReleaseDC(0, screen)
    light = 0
    luma = 0.0
    n = THUMB_W * THUMB_H
    for i in range(n):
        b, g, r = pixels[4 * i], pixels[4 * i + 1], pixels[4 * i + 2]
        light += min(r, g, b) >= 0xD0
        luma += (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255
    return light / n, luma / n


def run_mode(exe: Path, out: Path, mode: str, args: argparse.Namespace) -> dict:
    out.mkdir(parents=True, exist_ok=True)
    argv, extra = mode_args(mode, out, args.route)
    if args.game_root:
        argv = ["--game-root", args.game_root, *argv]
    env = dict(os.environ, GRID_AUDIO="off", WGPU_BACKEND=args.backend, **extra)
    log = open(out / "stdout.log", "wb")
    err = open(out / "stderr.log", "wb")
    start = time.perf_counter()
    proc = subprocess.Popen([str(exe), *argv], stdout=log, stderr=err, env=env)
    pids = {proc.pid}
    last_tree = 0.0
    shown_at = None
    hwnd = None
    samples: list[dict] = []
    exit_code = None
    try:
        while time.perf_counter() - start < args.timeout:
            now = time.perf_counter()
            if now - last_tree > 0.1:
                pids = process_tree(proc.pid)
                last_tree = now
            if proc.poll() is not None and len(pids) <= 1:
                exit_code = proc.returncode
                break
            if hwnd is None:
                for h, visible in windows_of(pids):
                    if visible:
                        hwnd, shown_at = h, now
                        break
                if hwnd is None:
                    time.sleep(0.002)
                    continue
            t = time.perf_counter()
            if t - shown_at > args.sample_ms / 1000:
                break
            if not user32.IsWindowVisible(hwnd):
                hwnd = None  # a supervised screen hands over to the next window
                continue
            thumb = thumbnail(hwnd)
            if thumb:
                samples.append({
                    "ms": round((t - shown_at) * 1000, 1),
                    "blank": thumb[0] >= 0.9,
                    "light": round(thumb[0], 3),
                    "luma": round(thumb[1], 3),
                    "fg": user32.GetForegroundWindow() == hwnd,
                })
    finally:
        if proc.poll() is None:
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(proc.pid)], capture_output=True)
            proc.wait(10)
        log.close()
        err.close()
    text = (out / "stdout.log").read_text(encoding="utf-8", errors="replace") + (
        out / "stderr.log"
    ).read_text(encoding="utf-8", errors="replace")
    shown_lines = [line for line in text.splitlines() if "event=window_shown" in line]
    blanks = [s for s in samples if s["blank"]]
    visible = shown_at is not None
    blank_ok = bool(blanks) if args.expect_blank else not blanks
    ok = visible and bool(samples) and blank_ok and bool(shown_lines)
    # The samples read the screen: another window in front hides this one.
    covered = bool(samples) and sum(s["fg"] for s in samples) < 0.9 * len(samples)
    result = {
        "mode": mode,
        "backend": args.backend,
        "verdict": "COVERED" if ok and covered else "PASS" if ok else "FAIL",
        "visible_after_s": round(shown_at - start, 2) if visible else None,
        "samples": len(samples),
        "blank_samples": len(blanks),
        "first_blank_ms": blanks[0]["ms"] if blanks else None,
        "last_blank_ms": blanks[-1]["ms"] if blanks else None,
        "first_luma": samples[0]["luma"] if samples else None,
        "max_light_share": max((s["light"] for s in samples), default=None),
        "fg_share": round(sum(s["fg"] for s in samples) / len(samples), 2) if samples else None,
        "window_shown_lines": shown_lines[:3],
        "exit_code": exit_code,
        "args": argv,
    }
    (out / "result.json").write_text(json.dumps({**result, "sample_list": samples}, indent=1), encoding="utf-8")
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("exe", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--mode", required=True)
    parser.add_argument("--backend", default="vulkan", choices=["vulkan", "dx12"])
    parser.add_argument("--route", default="tracks/europe/donington/route_0")
    parser.add_argument("--sample-ms", type=int, default=1500)
    parser.add_argument("--timeout", type=float, default=90)
    parser.add_argument("--game-root")
    parser.add_argument("--expect-blank", action="store_true")
    args = parser.parse_args()
    if sys.platform != "win32":
        raise SystemExit("Windows only")
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
    failed = 0
    for mode in args.mode.split(","):
        r = run_mode(args.exe.resolve(), args.out / f"{mode}-{args.backend}", mode, args)
        failed += r["verdict"] != "PASS"
        print(
            f"window_first_frames mode={mode} backend={args.backend} verdict={r['verdict']} "
            f"visible_after_s={r['visible_after_s']} samples={r['samples']} blank={r['blank_samples']} "
            f"blank_ms={r['first_blank_ms']}..{r['last_blank_ms']} first_luma={r['first_luma']} "
            f"fg={r['fg_share']} shown_lines={len(r['window_shown_lines'])} exit={r['exit_code']}"
        )
    print(f"window_first_frames verdict={'PASS' if not failed else 'FAIL'} failed={failed} out={args.out}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
