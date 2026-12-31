"""Windows Race Day smoke from Main through setup, race, Results and back (docs/FRONT_END_FLOW.md).

Run under the GPU lock, with a Release developer build and a full game copy:
  py -I tools/race_day_window_check.py target/release/grid-app.exe local/retire-01
  py -I tools/race_day_window_check.py target/release/grid-app.exe local/finish-01 --finish
  py -I tools/race_day_window_check.py target/release/grid-app.exe local/history-01 --history
  py -I tools/race_day_window_check.py target/release/grid-app.exe local/legs-01 --paired natural
  py -I tools/race_day_window_check.py target/release/grid-app.exe local/field-01 --field derby
  py -I tools/race_day_window_check.py target/release/grid-app.exe local/day-01 --field endurance-finish
  py -I tools/race_day_window_check.py target/release/grid-app.exe local/rewind-01 --field midnight-random --rewind
  py -I tools/race_day_window_check.py target/release/grid-app.exe local/paired-01 --paired retire --rewind
  py -I tools/race_day_window_check.py target/release/grid-app.exe local/restart-01 --paired restart
  py -I tools/race_day_window_check.py target/release/grid-app.exe local/gp-01 --drift-gp retire --check-audio

The default changes an assist, retires, watches a replay and launches a
different series with the menu keys. --finish drives the first race to
completion with the AI, exits the replay and changes series with the same
menu keys. --history uses automated menu entry after Main and also
checks the saved lap count across Pause Restart, retirement, Results Restart
and a two-lap finish. --paired checks both Pro Touge leg boards, Replay,
direction-specific records and the return to Main after a complete, skipped
or retired second leg. --field checks a special-event classification (for a
Midnight Touge the closing scene of the two cars instead: it has no table) and
the return to Main. --rewind checks pause, camera cycling, stepping and
slow motion, Flashback on both sides of a Pause restart, and pause,
camera cycling and stepping in Full Replay after field retirement.
With --paired retire it crosses a split twice per leg and checks the shared allowance.
--paired restart adds a whole-event restart on the second grid and a third
Flashback on the new first grid. The settings and captures live in a new directory.
--drift-gp taps Exit once during automatic replay reveal (finish) or loop
(retire), then checks the personal scoreboard and the return to Main.
No global input or desktop capture.
Image checks reject blank frames, not visual differences.
With WGPU_VALIDATION=1 on Vulkan, require the Khronos layer and fail on its errors.
"""
import argparse
from array import array
import ctypes
from ctypes import wintypes
import hashlib
import json
import math
import os
from pathlib import Path
import queue
import re
import shutil
import struct
import subprocess
import sys
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from hud_window_check import game_window, png_rgb


ENTER, BACK = (13, 0x1C), (27, 1)
UP, DOWN, LEFT, RIGHT = (38, 0x148), (40, 0x150), (37, 0x14B), (39, 0x14D)
ANSI = re.compile(r"\x1b\[[\d;]*m")
FAILURE = re.compile(r"panicked at|Validation Error|event=go_failed|Cannot save screenshot|Failed to map screenshot"
                     r"|^gpu_device_lost |^gpu_uncaptured_error |^shader_error |Couldn't get swap chain texture: Validation")

# Event, route, car and any field-specific settings. The class fields
# come from the actual grid, not the catalogue's nominal maximum.
FIELDS = {
    "derby": ("Demolition_D", "tracks/usa/detroit/route_8", "stk", "opponents = 11"),
    "derby-finish": ("Demolition_D", "tracks/usa/detroit/route_9", "stk", "opponents = 1"),
    "derby-long-finish": ("Demolition_D", "tracks/usa/detroit/route_8", "stk", "opponents = 1"),
    "endurance": ("Le_Mans", "tracks/europe/le_mans/route_0", "dbr", "time = 12"),
    "endurance-finish": ("Le_Mans", "tracks/europe/le_mans/route_0", "dbr", "time = 12"),
    "series": ("le_mans_series", "tracks/europe/donington/route_0", "dbr", ""),
    "downhill-finish": ("illegal_touge", "tracks/japan/haruna/route_6", "350", "direction = downhill"),
    "uphill-finish": ("illegal_touge", "tracks/japan/haruna/route_6", "350", "direction = uphill"),
    "midnight-random": ("illegal_touge", "tracks/japan/haruna/route_8", "sup", "direction = random"),
    "solo": ("time_trial", "tracks/europe/donington/route_0", "sup", ""),
}

DRIFT_GP = {
    "retire": ("tracks/japan/yokohama_docks/route_0", "gto", "1280x720"),
    "finish": ("tracks/japan/okutama/route_2", "cor", "1280x1024"),
}


def image_detail(path):
    width, height, rows = png_rgb(path)
    colors = {tuple(c >> 3 for c in row[x:x + 3])
              for row in rows[height // 4:3 * height // 4:8] for x in range(0, width * 3, 24)}
    if path.stem in ("main", "main-return", "selection") or path.stem.endswith("-returned"):
        # A visible 2D panel can hide a missing garage. Sample both outer
        # margins, away from the panel and the letterbox bars at 1280x720.
        for side, start in (("left", 0), ("right", (7 * width // 8) * 3)):
            margin = {tuple(row[x:x + 3])
                      for row in rows[height // 4:3 * height // 4:8]
                      for x in range(start, start + (width // 8) * 3, 24)}
            if len(margin) < 16:
                raise ValueError(f"{path.name}: flat {side} garage background ({len(margin)} colours)")
    if len(colors) < 16:
        raise ValueError(f"{path.name}: only {len(colors)} centre colour bins")
    return len(colors)


def check_opening(path):
    """A covered Main must still show the bottom-right loading row."""
    width, height, rows = png_rgb(path)
    if any(max(row) > 24 for row in rows[height // 4:3 * height // 4:8]):
        return  # warm-up already finished
    bright = sum(min(row[x:x + 3]) > 90 for row in rows[-100:]
                 for x in range((width - 300) * 3, width * 3, 3))
    if bright < 64:
        raise ValueError(f"{path.name}: no loading row on covered Main")


def check_audio(path):
    """Check the game's output bus, independent of the desktop mixer."""
    with path.open("rb") as stream:
        header = stream.read(44)
        fmt, channels, rate = struct.unpack_from("<HHI", header, 20)
        size = struct.unpack_from("<I", header, 40)[0]
        if (header[:4] != b"RIFF" or header[8:16] != b"WAVEfmt " or fmt != 3
                or not channels or not rate or size + 44 != path.stat().st_size):
            raise RuntimeError(f"Invalid float recording: {path}")
        active = 0
        # Count complete 100 ms blocks, so a single click cannot pass.
        block_bytes = 4 * channels * (rate // 10)
        for _ in range(size // block_bytes):
            samples = array("f", stream.read(block_bytes))
            if max(samples) > 0.001 or min(samples) < -0.001:
                active += 1
        if active < 10:
            raise RuntimeError(f"Less than one second of game audio in {path}")
        print(f"Race audio: {channels} channels at {rate} Hz, {active / 10:.1f} s with signal")


def read_log(pipe, log, events, rewind):
    with log.open("w", encoding="utf-8") as file:
        for raw in pipe:
            line = ANSI.sub("", raw).rstrip()
            print(line, file=file)
            if (line.startswith(("front_end ", "drive_career ", "drive_event_menu ", "drive_menu ",
                                 "drive_post_race ", "drive_post_race_pills ", "drive_race_replay ",
                                 "race_start_presentation ", "results_art board", "drive_assists ",
                                 "drive_autopilot ", "raceday_garage ", "results_shot ", "pipeline_warmup phase=Done",
                                 "drive_replay ", "drive_trial_event ", "drive_race_history ", "prototype_build ",
                                 "drive_touge ", "results_art enter ", "window_shot at_s=",
                                 "drive_drift_scoreboard_pills ", "start_lights enabled=", "drift_scene_shot ",
                                 "screen_transition ", "race_start_drift_stage ", "drive_drift_event "))
                    or (rewind and line.startswith(("drive_sample ", "drive_flashback ")))
                    or "pause_input screen=" in line or "replay_input mode=" in line
                    or "Screenshot saved to " in line or FAILURE.search(line)):
                file.flush()
                events.put(line)
    events.put(None)


def exercise(process, events, out, args):
    deadline = time.monotonic() + args.timeout
    automated = any((args.history, args.paired, args.field, args.drift_gp))
    hwnd = None
    history = []
    user = ctypes.windll.user32
    user.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]

    def expect(pattern, seconds=100):
        until = min(deadline, time.monotonic() + seconds)
        match = re.compile(pattern)

        def next_line():
            remaining = until - time.monotonic()
            try:
                if remaining <= 0:
                    raise queue.Empty
                return events.get(timeout=remaining)
            except queue.Empty:
                raise TimeoutError(f"Expected {pattern}, last event: {history[-1:]}") from None

        for line in iter(next_line, None):
            if line.startswith("gpu_device_lost "):
                # Let the app close its log and write its recovery report.
                process.wait(timeout=20)
                raise RuntimeError(f"Device lost (exit {process.returncode}): {line}")
            # Planned retirements follow the pause command. A wreck or DQ
            # instead of the requested lap cannot be resolved by waiting.
            if line.startswith("drive_post_race ") and "stage=results reason=" in line:
                raise RuntimeError(f"Race ended early while waiting for {pattern}: {line}")
            if FAILURE.search(line):
                raise RuntimeError(f"Expected {pattern}, got {line!r}")
            history.append(line)
            if found := match.search(line):
                return found
        raise RuntimeError(f"Process exited before {pattern}, last event: {history[-1:]}")

    def window():
        nonlocal hwnd
        current = game_window(process.pid)
        if not current or hwnd and current != hwnd:
            raise RuntimeError(f"Hosted window changed: {hwnd} -> {current}")
        hwnd = current
        return current

    def tap(*keys):
        for vk, scan in keys:
            target = window()
            for msg, flags in ((0x100, 0), (0x101, 3 << 30)):
                if not user.PostMessageW(target, msg, vk, 1 | (scan << 16) | flags):
                    raise ctypes.WinError()
                threading.Event().wait(0.13)  # key hold / release, below the menu repeat delay

    def press_until(key, pattern, action):
        # Replay still owns its exit frame. The input layer samples the keys
        # once per frame: a short down/up pair can disappear between frames.
        target = window()
        vk, scan = key
        started = time.monotonic()
        if not user.PostMessageW(target, 0x100, vk, 1 | (scan << 16)):
            raise ctypes.WinError()
        try:
            expect(pattern, 15)
        finally:
            if not user.PostMessageW(target, 0x101, vk, 1 | (scan << 16) | (3 << 30)):
                raise ctypes.WinError()
        print(f"Input: {action} after {(time.monotonic() - started) * 1000:.0f} ms", flush=True)

    def pause_press(key, link, confirm=False):
        screen = fr"Confirm\({link}\)" if confirm else "Main"
        state = fr"pause_input screen={screen} focus={link} neutral="
        press_until(key, state + "false$", f"{link} {'popup' if confirm else 'focused'}")
        # A second Down or Enter needs a separate, sampled release.
        expect(state + "true$", 15)

    def retire():
        pause_press(UP, "RetireRace")
        pause_press(ENTER, "RetireRace", confirm=True)
        press_until(ENTER, "action=retire-race ", "retirement accepted")

    def shot(name, dest):
        expect(r"Screenshot saved to .*[/\\]" + re.escape(name) + "$")
        shutil.copyfile(out / name, out / dest)

    def garage_shot(dest):
        # Compilation can finish just before a shot. The one-second reveal
        # can still be in progress: accept only 'at_s=... path=...' requests
        # without the 'covered=true' marker, not a delayed disk write.
        attached = next(i for i in reversed(range(len(history))) if "event=attach screen=" in history[i])
        if not any("pipeline_warmup phase=Done " in line for line in history[attached:]):
            expect("pipeline_warmup phase=Done ", 180)
        name = expect(r"window_shot at_s=[1-9]\d* path=.*[/\\](window-shot-\d+\.\d+\.png)$", 90)[1]
        shot(name, dest)

    def saved_laps(expected):
        state = json.loads((out / "achievements/progress.json").read_text(encoding="utf-8"))
        if state.get("total_laps") != expected:
            raise RuntimeError(f"Expected {expected} saved laps, got {state.get('total_laps')}")

    def saved_speed():
        state = json.loads((out / "achievements/progress.json").read_text(encoding="utf-8"))
        return state.get("top_speed_mps", 0)

    def saved_best():
        state = json.loads((out / "achievements/progress.json").read_text(encoding="utf-8"))
        records = state.get("lap_bests", {})
        if records.get("tracks/europe/donington/route_0:1:sup") != 23.5:
            raise RuntimeError("Race overwrote a different direction's PB")
        return records.get("tracks/europe/donington/route_0:0:sup")

    def result_board():
        expect(r"items=\[Continue, Replay, Restart\] focus=0 art=true$")
        expect(r"results_art board rows=12 drift=false drawn=[1-9]\d* screen=Results .*flags=11 teams=11 points=0")

    def results_shot(dest):
        board = expect(r"^results_shot .*")[0]
        if not board.endswith(" art=on rows=12 screen=Results"):
            raise RuntimeError(f"Unexpected results_shot: {board}")
        shot("window-shot-results.png", dest)
        image_detail(out / dest)

    def pause_restart():
        press_until(BACK, "action=open screen=Main", "pause opened")
        pause_press(DOWN, "InstantReplay")
        pause_press(DOWN, "Restart")
        pause_press(ENTER, "Restart", confirm=True)
        press_until(ENTER, "action=restart_darken ", "restart accepted")
        expect("action=restart$")

    def restart_attempts():
        saved_laps(7)
        expect(r"drive_trial_event .*type=lap .*completed=1 target=2$", 240)
        pause_restart()
        expect("segment=1 phase=Go ")
        saved_laps(7)
        expect(r"drive_trial_event .*type=lap .*completed=1 target=2$", 240)
        press_until(BACK, "action=open screen=Main", "pause opened")
        saved_laps(7)
        if saved_best() is not None or saved_speed() != 0:
            raise RuntimeError("Uncommitted attempt reached the profile")
        retire()
        expect("segment=1 accepted_laps=1 total_laps=8 saved=true$")
        result_board()
        results_shot("one-lap-retirement.png")
        saved_laps(8)
        retired = saved_best()
        peak = saved_speed()
        if not retired or retired <= 0 or not peak > 0:
            raise RuntimeError("Retirement lost the accepted lap or peak speed")
        tap(LEFT, ENTER, ENTER)
        expect("command=Restart stage=Hidden")
        expect("segment=2 phase=Go ")
        saved_laps(8)
        expect(r"drive_trial_event .*type=lap .*completed=1 target=2$", 240)
        saved_laps(8)
        if saved_best() != retired or saved_speed() != peak:
            raise RuntimeError("Restart changed the records before the next finish")
        return retired, peak

    def replay_controls(instant):
        pause, slow = (0x70, 0x3B), (0x75, 0x40)
        sequence = [(pause, "pause"), ((0x77, 0x42), "next"), ((0x76, 0x41), "previous"),
                    ((0xBE, 0x34), "forward"), ((0xBC, 0x33), "back")]
        if instant:
            sequence += [(slow, "slow"), (pause, "resume"), (slow, "normal"), (pause, "stop")]
        for key, name in sequence:
            press_until(key, "replay_input mode=", f"Replay {name}")

    def replay_from_results():
        press_until(RIGHT, r"items=\[Continue, Replay, Restart\] focus=1 art=true$", "Replay focused")
        press_until(ENTER, r"command=Replay\(Full\) stage=Results", "Replay accepted")
        expect(r"event=start kind=Full origin=Results .* frames=[1-9]\d* ")
        if args.rewind:
            replay_controls(instant=False)
        press_until(BACK, "event=exit origin=Results", "replay closed")
        press_until(LEFT, r"items=\[Continue, Replay, Restart\] focus=0 art=true$", "Continue focused")

    def race(series):
        finish = args.history or (args.finish and series == "pro_tuned")
        begin = len(history)
        route = "tracks/europe/donington/route_0"
        car = "sup" if series == "pro_tuned" else r"(?!sup )\S+"
        laps = "2" if args.history else "1" if series == "pro_tuned" else r"\d+"
        expect(fr"event=go type={series} route={route} car={car} laps={laps} ")
        expect("event=build screen=Race")
        expect("event=attach screen=Loading")
        expect("event=attach screen=Race", 180)
        window()
        setup = history[begin:]
        if not any(f"drive_replay version=1 route={route} opponents=11 grid_position=12" in l for l in setup):
            raise RuntimeError(f"{series}: expected the player at the back of a full grid")
        # Both --finish races use the AI's driving aids, even when the
        # second one ends by retirement. Check the player's choice at Go.
        scripted = args.finish or args.history
        if any(l.startswith("drive_autopilot enabled=true") for l in setup) != scripted:
            raise RuntimeError(f"{series}: unexpected driver")
        tcs = "on" if scripted else "25%"
        if not any(l.startswith(f"drive_assists tcs={tcs},") for l in setup):
            raise RuntimeError(f"{series}: expected live TCS {tcs}")
        if not args.history:
            profile = (out / "event-menu.ini").read_text(encoding="utf-8")
            if not re.search(r"(?m)^tcs=25%(?:\s|$)", profile):
                raise RuntimeError(f"{series}: changed assist missing in the event profile")
        lights = int(expect(r"phase=Lights tick=(\d+)", 180)[1])
        go = int(expect(r"phase=Go tick=(\d+)")[1])
        if go <= lights:
            raise RuntimeError("Start lights did not hold the grid")
        shot("window-shot-tick-700.png", f"{series}-race.png")
        # A late readback can otherwise lead to a misleading timeout on a
        # later input, long after the race has already failed to draw.
        image_detail(out / f"{series}-race.png")
        if finish:
            if args.history:
                retired, peak = restart_attempts()
            expect(fr"drive_trial_event .*type=lap .*completed={laps} target={laps}$", 360)
            finished = expect(fr"drive_trial_event .*type=finish .*laps={laps} .*best_lap=([0-9.]+) ")
            expect("stage=stats$")
            if args.history:
                expect("segment=2 accepted_laps=2 total_laps=10 saved=true$")
                saved_laps(10)
                expected_pb = min(retired, float(finished[1]))
                if saved_speed() < peak:
                    raise RuntimeError("Finish lost the earlier peak speed")
                if abs(saved_best() - expected_pb) > 1e-8:
                    raise RuntimeError(f"Expected best accepted lap {expected_pb}, got {saved_best()}")
            press_until(ENTER, "stage=finish_replay$", "finish replay opened")
            expect("event=finish_replay_ready$")
            press_until(BACK, "event=exit origin=Results", "finish replay closed")
        else:
            press_until(BACK, "action=open screen=Main", "pause opened")
            retire()
        result_board()
        if not args.history:
            results_shot(f"{series}-results.png")
        if not finish:
            if any("stage=stats" in l or "stage=finish_replay" in l for l in history[begin:]):
                raise RuntimeError("Retirement entered finish presentation")
            if series == "pro_tuned":
                replay_from_results()
        press_until(ENTER, "command=Continue stage=Results", "Continue accepted")
        expect("event=exit screen=Race code=21")
        expect("event=attach screen=Loading")
        expect("raceday_garage event=ready")
        expect("event=attach screen=Menu")
        window()
        if args.check_audio:
            check_audio(out / "drig-audio.wav")
        if args.history:
            saved_laps(10)
            if sum(l.startswith("drive_race_history ") for l in history) != 2:
                raise RuntimeError("Unexpected history write count")
        if not args.history:
            garage_shot(f"{series}-returned.png")
        return go - lights

    def drift_gp():
        route, car, _ = DRIFT_GP[args.drift_gp]
        finish = args.drift_gp == "finish"
        expect(fr"event=go type=drift_gp route={route} car={car} laps=1 opponents=0 ")
        expect("event=attach screen=Loading")
        expect(fr"race_start_drift_stage event=ready route={route} .*cue=DriftGPIntro\w* ", 180)
        expect("event=attach screen=Race", 180)
        window()
        expect("phase=Reveal ", 180)
        expect("race_start_drift_stage event=restored segment=0 ")
        lights = int(expect(r"phase=Lights tick=(\d+)")[1])
        go = int(expect(r"phase=Go tick=(\d+)")[1])
        lights_log = next((line for line in history if line.startswith("start_lights enabled=true ")), "")
        if not lights_log:
            raise RuntimeError("Missing start-light timing")
        seconds = float(lights_log.split("sequence_seconds=")[1])
        if go - lights != math.ceil(seconds / 0.016) - 1:
            raise RuntimeError(f"Unexpected hold: {go - lights} ticks for {seconds} s")
        if finish:
            expect(r"drive_trial_event .*type=finish .*laps=1 .*invalid_attempts=0$", 300)
        else:
            press_until(BACK, "action=open screen=Main", "pause opened")
            retire()
        start = expect(r"drift_scene=start .* score=(\d+) rival_score=(\d+)")
        scores = tuple(map(int, start.groups()))
        field = next((re.search(r" cars=1 rivals=(\d+) ", line) for line in history
                      if line.startswith("drive_drift_event ") and "discipline=drift_grand_prix " in line), None)
        banked = [row.groups() for line in history if (row := re.match(
            r"drive_drift_event .* car=(\d+) banked score=(\d+) estimated=(\w+) status=(\w+)$", line))]
        if not field or len(banked) != 1 + int(field[1]) or len(banked) < 2:
            raise RuntimeError(f"Incomplete GP classification: {banked}")
        # The staged rival is the last entrant, not the highest score.
        if (banked[0] != ("0", str(scores[0]), "false", "Finished" if finish else "Retired")
                or banked[-1] != (field[1], str(scores[1]), "true", "Virtual")
                or (not finish and scores[0]) or not scores[1]):
            raise RuntimeError(f"Unexpected staged scores: {scores} vs {banked}")
        if sum(line.endswith(" stage=stats") for line in history) != int(finish):
            raise RuntimeError("Only a GP finish should show Stats")
        expect("drift_scene=Counting ")
        for beat in ("Counted", "Result", "Done"):
            row = expect(fr"drift_scene={beat} .*counts=\[(\d+), (\d+)\] player_wins=(\w+)")
            if tuple(map(int, row.groups()[:2])) != scores or row[3] != str(scores[0] > scores[1]).lower():
                raise RuntimeError(f"Wrong count or winner: {row[0]}")
        expect("stage=finish_replay reason=scene$")
        expect(r"event=start kind=Full origin=Results .* frames=[1-9]\d* ")
        if finish:
            expect("event=fade_to_clear .*reason=post_race_replay$")
        else:
            expect("event=fade_to_black .*reason=post_race_replay_loop$")
        # Release before the one-second transition finishes. A later exit
        # in ordinary playback must not count as a successful early exit.
        threading.Event().wait(0.35)
        tap(BACK)
        ack = expect(r"event=(exit origin=Results |finish_replay_ready|fade_to_clear )", 8)
        if "exit origin=Results" not in ack[0]:
            raise RuntimeError(f"Lost Exit during the automatic replay transition: {ack[0]}")
        if sum("reason=post_race_replay_exit" in line for line in history) != int(finish):
            raise RuntimeError("Exit must reverse the reveal or reuse the loop fade")
        expect("command=Finalize stage=Scoreboard$")
        expect(r"drive_drift_scoreboard_pills .*items=\[Continue, Replay, Restart\] focus=0 art=true$")
        expect("results_art enter screen=DriftScoreboard .* done$")
        expect(r"^results_shot .* art=on rows=[1-9]\d* screen=DriftScoreboard$")
        shot("window-shot-results.png", "gp-table.png")
        press_until(ENTER, "command=Continue stage=Scoreboard$", "leave scoreboard")
        expect("event=exit screen=Race code=21")
        expect("event=attach screen=Menu")
        window()
        if sum("action=open screen=Main" in line for line in history) != int(not finish):
            raise RuntimeError("Replay input leaked to Pause")
        saved_laps(7 + int(finish))
        if args.check_audio:
            check_audio(out / "drig-audio.wav")
        return [go - lights]

    def paired_race():
        restart = args.paired == "restart"
        retire_early = restart or args.paired == "retire"
        expect(r"event=go type=legal_touge route=tracks/japan/haruna/route_7 car=350 laps=1 ")
        expect("event=build screen=Race")
        expect("event=attach screen=Loading")
        expect("event=attach screen=Race", 180)
        window()
        if not any("drive_touge version=1 event=setup runs=2 run2=subroute_1" in line for line in history):
            raise RuntimeError("Missing reverse run setup")
        if not any("route=tracks/japan/haruna/route_7 opponents=1 grid_position=2" in line for line in history):
            raise RuntimeError("Expected a paired start in the rear slot")
        holds = []
        for leg in range(2):
            segment = leg
            lights = int(expect(fr"segment={leg} phase=Lights tick=(\d+)", 180)[1])
            go = int(expect(fr"segment={leg} phase=Go tick=(\d+)")[1])
            holds.append(go - lights)
            saved_laps(7 + leg)
            if args.rewind:
                # This road's first split comes about 21/17 s after GO.
                # Rewind across it, then drive through the same gate again.
                tick = go + (1600 if not leg else 1408)
                expect(fr"^drive_sample .*event=tick segment={leg} tick={tick} ")
                jump_in(leg)
                expect(fr"^drive_sample .*event=tick segment={leg} tick={tick} ")
            if leg and retire_early:
                if restart:
                    pause_restart()
                    segment = 2
                    expect("event=restart_race run=1 previous_run=2 segment=2")
                    lights = int(expect(r"segment=2 phase=Lights tick=(\d+)")[1])
                    go = int(expect(r"segment=2 phase=Go tick=(\d+)")[1])
                    holds.append(go - lights)
                    saved_laps(8)
                    rewind_attempt(segment, go)
                    saved_laps(8)
                press_until(BACK, "action=open screen=Main", "pause opened")
                retire()
            else:
                expect(r"drive_trial_event .*type=lap .*completed=1 target=1$", 260)
                expect(r"drive_trial_event .*type=finish .*laps=1 .*invalid_attempts=0$")
                expect(fr"segment={leg} .*stage=stats$")
                expect(fr"segment={leg} accepted_laps=1 total_laps={8 + leg} saved=true$")
                saved_laps(8 + leg)
                press_until(ENTER, "stage=finish_replay$", f"leg {leg+1} stats closed")
                expect("event=finish_replay_ready$")
                press_until(BACK, "event=exit origin=Results", f"leg {leg+1} finish replay closed")
                expect("command=Finalize stage=Results")
            expect(fr"items=\[Continue, Replay{', Restart' if segment == 1 else ''}\] focus=0 art=true$")
            expect("results_art board rows=2 drift=false drawn=[1-9][0-9]* screen=Results ")
            if not leg:
                shot("window-shot-results.png", "pair-table.png")
                press_until(RIGHT, r"items=\[Continue, Replay\] focus=1 art=true$", "Replay focused")
                press_until(ENTER, r"command=Replay\(Full\) stage=Results", "Replay accepted")
                expect(r"event=start kind=Full origin=Results segment=0 .* frames=[1-9]\d* ")
                press_until(BACK, "event=exit origin=Results", "replay closed")
                press_until(LEFT, r"items=\[Continue, Replay\] focus=0 art=true$", "Continue focused")
                saved_laps(8)
            else:
                expect("results_art enter screen=Results .* done$")
            press_until(ENTER, fr"segment={segment} .*command=Continue stage=Results", f"segment {segment} Continue")
            if not leg:
                expect("event=run_end run=1 ")
                expect("event=run_start run=2 subroute=1 slots=kept$")
        if holds != [124] * (3 if restart else 2):
            raise RuntimeError(f"Unexpected paired countdowns: {holds}")
        if not retire_early:
            expect("event=combined_start ")
            expect("drift_scene=Counting ")
            if args.paired == "skip":
                tap(ENTER)
                expect("drift_scene=Counted ")
                press_until(ENTER, "drift_scene=Done ", "close counted totals")
            else:
                expect("drift_scene=Result ")
                expect("drift_scene=Done ")
        expect("event=exit screen=Race code=21")
        expect("event=attach screen=Menu")
        window()
        if args.check_audio:
            check_audio(out / "drig-audio.wav")
        saved_laps(8 if retire_early else 9)
        return holds

    def jump_in(segment):
        press_until(ENTER, fr"event=start kind=Instant origin=Race segment={segment} ", "Instant Replay")
        replay_controls(instant=True)
        press_until((0x7B, 0x58), r"^drive_flashback .*event=(jump_in |refused |failed )", "F12")
        if "event=jump_in " not in history[-1]:
            raise RuntimeError(history[-1])
        return int(expect(fr"^drive_flashback .*event=resume segment={segment} tick=(\d+) origin=Some\(Race\)", 30)[1])

    def rewind_attempt(segment, go):
        # Leave more than ten seconds of driving before opening Replay.
        # For timed endurance, cross the first hour (30 real seconds) so
        # the time-of-day log can also demonstrate the rewind.
        delay = 2000 if args.field == "endurance" else 800
        tick = (go + delay + 15) // 16 * 16
        expect(fr"^drive_sample .*event=tick segment={segment} tick={tick} ")
        target = jump_in(segment)
        if segment == 0:
            # Compare a second of driving, then on the next attempt retire
            # as soon as possible: replay can still own the first live input.
            compare_until = (target + 64 + 15) // 16 * 16
            expect(fr"^drive_sample .*event=tick segment=0 tick={compare_until} ")
            saved_laps(7)

    def field_race():
        kind, route, car, _ = FIELDS[args.field]
        touge = kind == "illegal_touge"
        start = expect(fr"event=go type={kind} route={route} car={car} laps=1 .*subroute=(\d+)$")
        # Seed 17 draws 7, so this Random fixture launches uphill.
        if int(start[1]) != int(args.field in ("uphill-finish", "midnight-random")):
            raise RuntimeError(f"Unexpected direction: {start[0]}")
        expect("event=attach screen=Loading")
        expect("event=attach screen=Race", 180)
        window()
        holds = []
        if args.field != "solo":
            lights = int(expect(r"phase=Lights tick=(\d+)", 180)[1])
            go = int(expect(r"phase=Go tick=(\d+)")[1])
            if go <= lights:
                raise RuntimeError("Start lights did not hold the grid")
            holds.append(go - lights)
        else:
            expect("type=countdown remaining=GO", 180)
        # A staged intro can run beyond tick 700, unlike a standing start.
        shot_tick = 1500 if touge else 700
        shot(f"window-shot-tick-{shot_tick}.png", "field-race.png")
        if args.rewind:
            profile = (out / "event-menu.ini").read_bytes()
            rewind_attempt(0, go)
            pause_restart()
            lights = int(expect(r"segment=1 phase=Lights tick=(\d+)", 180)[1])
            go = int(expect(r"segment=1 phase=Go tick=(\d+)")[1])
            holds.append(go - lights)
            if holds[0] != holds[1] or (out / "event-menu.ini").read_bytes() != profile:
                raise RuntimeError("Pause Restart changed the grid hold or race profile")
            rewind_attempt(1, go)
        accepted = 0
        if args.field.endswith("-finish"):
            if args.field == "endurance-finish":
                # The limit, not the configured lap cap, ends this race.
                finish = expect(r"drive_trial_event .*type=finish .*laps=(\d+) seconds=", args.timeout)
                accepted = int(finish[1])
            else:
                expect(r"drive_trial_event .*type=lap .*completed=1 target=1$", 300)
                expect(r"drive_trial_event .*type=finish .*laps=1 .*invalid_attempts=0$")
                accepted = 1
            expect("stage=stats$")
            if touge:
                press_until(ENTER, "drift_scene=start ", "closing scene opened")
                scene = expect(r"drift_scene_shot path=.*[/\\]([^/\\]+\.png) beat=Result ")[1]
                shot(scene, "field-scene.png")
            else:
                press_until(ENTER, "stage=finish_replay$", "finish replay opened")
            expect("event=finish_replay_ready$")
            press_until(BACK, "event=exit origin=Results", "finish replay closed")
        else:
            press_until(BACK, "action=open screen=Main", "pause opened")
            retire()
        if not touge:
            if args.field != "solo":
                expect(r"items=\[Continue, Replay, Restart\] focus=0 art=true$")
            expect(r"results_art board rows=\d+ drift=false drawn=[1-9]\d* screen=Results ")
            shot("window-shot-results.png", "field-table.png")
            if args.rewind:
                replay_from_results()
            press_until(ENTER, "command=Continue stage=Results", "leave field table")
        expect("event=exit screen=Race code=21")
        expect("event=attach screen=Menu")
        window()
        saved_laps(7 + accepted)
        records = json.loads((out / "achievements/progress.json").read_bytes())["lap_bests"]
        record = records.get(f"{route}:{start[1]}:{car}")
        if accepted:
            best = next(float(line.split("best_lap=")[1].split()[0]) for line in history
                        if line.startswith("drive_trial_event ") and "type=finish " in line)
            if not record or abs(record - best) > 1e-8:
                raise RuntimeError(f"Saved PB {record} does not match the best accepted lap {best}")
        elif record is not None:
            raise RuntimeError("Retirement without a lap produced a record")
        if touge:
            if f"{route}:{1-int(start[1])}:{car}" in records:
                raise RuntimeError("Single-run PB not isolated by direction")
            selection = (out / "settings.ini").read_text(encoding="utf-8")
            profile = (out / "event-menu.ini").read_text(encoding="utf-8")
            if FIELDS[args.field][3] not in selection or f"subroute = {start[1]}" not in profile:
                raise RuntimeError("Direction preference or resolved race profile changed")
        if args.check_audio:
            check_audio(out / "drig-audio.wav")
        return holds

    expect("event=open window=one")
    expect("event=attach screen=Career")
    if args.navigation:
        shot("window-shot-000.6.png", "main-opening.png")
    garage_shot("main.png")
    tap(DOWN, ENTER)
    expect("event=main_menu link=free_race")
    expect("raceday_garage event=ready")
    expect("event=attach screen=Menu")
    window()
    if not automated:
        garage_shot("selection.png")
        tap(ENTER)
        expect("event=page page=Options")
        if args.navigation:
            garage_shot("options.png")
        tap(BACK)
        expect("event=page page=Selection")
        if not args.navigation:
            tap(ENTER)
            expect("event=page page=Options")
            tap(UP, UP, ENTER)
            expect("event=page page=DriverAids")
            tap(RIGHT, RIGHT, BACK)
            expect("event=save_aids assists=tcs=25%")
        if (out / "event-menu.ini").exists() or any("event=build screen=Race" in l for l in history):
            raise RuntimeError("Race prepared before Go To Race")
        if not args.navigation:
            tap(DOWN, DOWN, ENTER)
    holds = []
    if args.field:
        holds = field_race()
    elif args.drift_gp:
        holds = drift_gp()
    elif args.paired:
        holds = paired_race()
    elif not args.navigation:
        holds.append(race("pro_tuned"))
    if not automated and not args.navigation:
        # Continue wraps to Discipline; Pro Muscle follows Pro Tuned.
        tap(DOWN, RIGHT, ENTER)
        expect("event=page page=Options")
        tap(ENTER)
        holds.append(race("pro_muscle"))
    if not automated:
        tap(BACK)
        expect("event=back_to_main_menu")
    expect("event=attach screen=Career")
    window()
    garage_shot("main-return.png")
    tap(ENTER)
    link = expect(r"event=main_menu link=(\S+)")[1]
    print(f"Back to Main: Enter selected {link}", flush=True)
    if not args.observe_focus and link != "free_race":
        raise RuntimeError(f"Lost Race Day focus on return: {link}")
    if link == "free_race":
        expect("event=attach screen=Menu")
        window()
    if not user.PostMessageW(hwnd, 0x10, 0, 0):
        raise ctypes.WinError()
    if process.wait(timeout=20) != 0:
        raise RuntimeError(f"Unexpected exit {process.returncode}")
    return holds


def check_pair(text, out, mode):
    """Compare what the boards actually printed with the final counters and profile."""
    retired = mode in ("retire", "restart")
    start, end = "event=attach screen=Race\n", "event=exit screen=Race code=21\n"
    if text.count(start) != 1 or text.count(end) != 1 or text.index(start) >= text.index(end):
        raise RuntimeError("Expected both legs in a single race session")
    race = text.split(start)[1].split(end)[0]
    dispatch = "event=exit next=Code(21)"
    if race.count(dispatch) != 1 or re.search(
            r"^(drive_post_race .*stage=|results_art board )", race.split(dispatch)[1], re.M):
        raise RuntimeError("Race dispatch was not final")
    if (race.count("stage=stats\n") != 2 - retired or race.count("event=combined_start ") != 1 - retired
            or race.count("command=Continue stage=Results") != 2):
        raise RuntimeError("Wrong number of Stats, combined scenes or leg boards")
    drivers = None
    totals = [0, 0]
    for leg, section in enumerate(race.split("command=Continue stage=Results")[:2]):
        rows = [r.split("|") for r in re.findall(r"^drive_post_race_table .*cells=(.*)$", section, re.M)[:3]]
        if len(rows) != 3 or rows[0] != ["Pos", "Name", "Time", "Vehicle", "Team", "Penalty"]:
            raise RuntimeError(f"Missing leg {leg+1} board: {rows}")
        if any(len(row) != 6 or row[0] != f"{rank:02}" for rank, row in enumerate(rows[1:], 1)):
            raise RuntimeError(f"Invalid leg rows: {rows}")
        identities = {(r[1], r[3], r[4]) for r in rows[1:]}
        if (len(identities) != 2 or sum(name == "You" for name, _, _ in identities) != 1
                or drivers is not None and identities != drivers):
            raise RuntimeError(f"Unexpected drivers: {drivers} -> {identities}")
        drivers = identities
        for row in rows[1:]:
            car = int(row[1] != "You")
            if retired and leg and not car:
                if row[2] != "DNF":
                    raise RuntimeError(f"Retirement recorded as finish: {row}")
            else:
                stamp = re.fullmatch(r"(\d+):(\d\d)\.(\d\d)", row[2])
                if not stamp:
                    raise RuntimeError(f"Missing finish time: {row}")
                minutes, seconds, hundredths = map(int, stamp.groups())
                totals[car] += minutes * 6000 + seconds * 100 + hundredths
    if not retired:
        done = re.search(r"drift_scene=Done .*counts=\[(\d+), (\d+)\] player_wins=(\w+)", race)
        if not done or list(map(int, done.groups()[:2])) != totals or (done[3] == "true") != (totals[0] < totals[1]):
            raise RuntimeError(f"Combined outcome disagrees with displayed times: {totals}")
        fade = "0.50" if mode == "skip" else "1.00"
        if f"event=fade_to_black seconds={fade} reason=touge_combined_exit" not in race:
            raise RuntimeError(f"Unexpected combined exit for {mode}")
    times = re.findall(r"^drive_trial_event .*type=finish .*best_lap=([0-9.]+) ", race, re.M)
    best = json.loads((out / "achievements/progress.json").read_bytes())["lap_bests"]
    expected = {"tracks/europe/donington/route_0:1:sup": 23.5}
    expected.update({f"tracks/japan/haruna/route_7:{i}:350": float(t) for i, t in enumerate(times)})
    if (len(times) != 2 - retired or best.keys() != expected.keys()
            or any(abs(best[k] - t) > 1e-8 for k, t in expected.items())):
        raise RuntimeError(f"Unexpected lap records for {mode}: {best} vs {expected}")


def check_day(text, rows):
    """Compare the live day clock and final order with the displayed board."""
    if "drive_le_mans version=1 time_limit=720 clock_scale=120 laps=52\n" not in text:
        raise RuntimeError("Missing 12-minute race clock")
    replay = re.search(r"^drive_race_replay .*kind=Full origin=Results .* start=([\d.]+) end=([\d.]+)", text, re.M)
    if not replay or float(replay[2]) - float(replay[1]) < 720:
        raise RuntimeError("Full replay did not cover the entire timed race")
    clock = re.findall(r"^drive_time_of_day .*clock=(\d\d):(\d\d:\d\d) day=(\w+) headlights=(\w+)", text, re.M)
    hours = []
    for hour, *_ in clock:
        if not hours or hours[-1] != int(hour):
            hours.append(int(hour))
    if (hours != [h % 24 for h in range(15, 40)] or clock[-1][1] != "00:00"
            or not any(c[2:] == ("false", "on") for c in clock) or clock[-1][2:] != ("true", "off")):
        raise RuntimeError(f"Incomplete 24-hour cycle: {clock}")
    field = re.findall(r"^drive_lemans_result .*place=(\d+) car=(\d+) name=(.*?) class=(\w+) "
                       r"class_place=(\d+) progress=(-?[\d.]+) time=(\S+) status=(.+)$", text, re.M)
    if len(field) != len(rows) or sorted(int(r[1]) for r in field) != list(range(len(rows))):
        raise RuntimeError("Incomplete endurance classification")
    # Overall Results order is by progress. Class places use the live
    # running order, which puts classified cars ahead of retirements.
    classes = {}
    previous = float("inf")
    for row, (place, car, name, category, within, distance, result, status) in zip(rows, field):
        if float(distance) > previous:
            raise RuntimeError("Endurance field is not in descending progress order")
        previous = float(distance)
        if (row[0] != place.zfill(2) or row[4] != category.upper() or row[2] != result
                or row[1] != ("You" if car == "0" else name)):
            raise RuntimeError(f"Classification mismatch at {place}: {row}, {name} {category} {result}")
        if not ((status == "Finished" and result == "1440:00.00")
                or (car != "0" and status.startswith("Out(") and result == "DNF")):
            raise RuntimeError(f"Invalid end-of-day result: {status} {result}")
        classes.setdefault(category, []).append((status != "Finished", int(within)))
    for category, places in classes.items():
        ordered = sorted(places, key=lambda p: p[0])
        if [p[1] for p in ordered] != list(range(1, len(places) + 1)):
            raise RuntimeError(f"Wrong class order for {category}: {places}")


def check_paired_rewind(text, restart=False):
    remaining = re.findall(r"^drive_flashback .*event=jump_in segment=(\d+) .* remaining=(\d+)$", text, re.M)
    expected = [("0", "3"), ("1", "2")]
    if restart:
        expected.append(("2", "3"))
        directions = re.findall(r"^drive_race_replay .*event=direction subroute=(\d+) "
                                r"director_cameras=[1-9]\d* zones=[1-9]\d*$", text, re.M)
        text, marker, fresh = text.partition("event=restart_race run=1 previous_run=2 segment=2")
        if not marker or directions != ["1", "0"] or "event=direction subroute=0 " not in fresh:
            raise RuntimeError("Restart did not restore the forward grid and replay director")
        jump = re.search(r"^drive_flashback .*event=jump_in segment=2 .* target=(\d+) ", fresh, re.M)
        if not jump or not re.search(fr"event=resume segment=2 tick={jump[1]} origin=Some\(Race\)"
                                    r".*?\ndrive_menu [^\n]*segment=2 tick=\d+ action=retire-race ",
                                    fresh[jump.end():], re.S):
            raise RuntimeError("Missing resume or retirement on the restarted grid")
    if remaining != expected:
        raise RuntimeError(f"Incorrect Flashback allowance across grids: {remaining}")
    for leg in range(2):
        start = text.index(f"segment={leg} phase=Go ")
        section = text[start:].split("command=Continue stage=Results", 1)[0]
        marker = fr"^drive_lap_event .*segment={leg} tick=(\d+) type=sector lap=1 sector=1 "
        crossings = list(re.finditer(marker, section, re.M))
        if len(crossings) != 2 or crossings[0][1] != crossings[1][1]:
            raise RuntimeError(f"First split did not repeat on leg {leg+1}")
        first, second = crossings
        between = section[first.end():second.start()]
        before, jump, after = between.partition(f"event=jump_in segment={leg} ")
        signed = r"^osd_splits shown=2 rows=1:(\d+:\d+\.\d+,2:[+-]\d+:\d+\.\d+)$"
        # A Pro Touge shows no split times, only a penalty beside a name [O].
        if (not jump or f"event=resume segment={leg} " not in after
                or re.search(signed, section, re.M)):
            raise RuntimeError(f"No Flashback, or a split time shown, on leg {leg+1}")


def check_replay_controls(text, results=True):
    """Compare keyboard acknowledgements with the two paused frames and playback clocks."""
    events = iter(line for line in text.splitlines() if "replay_input mode=" in line
                  or line.startswith("drive_race_replay ") and "event=start " in line)
    for kind in ("Instant", "Instant") + ("Full",) * results:
        start = next(events, "")
        if f"kind={kind} " not in start:
            raise RuntimeError(f"Expected {kind} Replay, got {start}")
        actions = ["pause", "next", "previous", "forward", "back"]
        if kind == "Instant":
            actions += ["slow", "resume", "normal", "stop"]
        last = None
        for action in actions:
            row = next(events, "")
            if "replay_input mode=" not in row:
                raise RuntimeError(f"Missing {kind} Replay control: {action}")
            state = dict(re.findall(r"(\w+)=(\S+)", row.split("replay_input ")[1]))
            before, after, dt = (float(state[k]) for k in ("before", "time", "dt"))
            slow = action in ("slow", "resume")
            play = action in ("resume", "normal")
            rate = (0.1 if slow else 1.) if play else 0.
            delta = {"forward": 1 / 60, "back": -1 / 60}.get(action, rate * dt)
            camera = r"Some\(View\(\d+\)\)" if action == "next" else r"Some\(Director\)"
            if (state["mode"] != ("Play" if play else "Pause") or state["slow"] != str(slow).lower()
                    or not re.fullmatch(camera, state["camera"]) or float(state["rate"]) != rate
                    or not math.isclose(after - before, delta, abs_tol=0.000003)
                    or (last is not None and action not in ("normal", "stop") and abs(last - before) > 0.000003)):
                raise RuntimeError(f"Unexpected {kind} Replay state for {action}: {row}")
            last = after
    if extra := next(events, ""):
        raise RuntimeError(f"Unexpected extra Replay event: {extra}")
    if not results:
        return
    full = text.partition("event=start kind=Full origin=Results ")[2]
    playing, _, returned = full.partition("event=exit origin=Results ")
    visibility = re.findall(r"results_replay active=true dim=(\w+) board=(\w+)", playing)
    if not visibility or set(visibility) != {("false", "false")}:
        raise RuntimeError(f"Results overlay during replay: {set(visibility)}")
    if "results_replay active=false dim=true board=true" not in returned:
        raise RuntimeError("Results did not return after replay")


def check_rewind(text, timed, progress, results=True):
    """Follow both branches from the same grid through the adopted replay frame."""
    events = iter(text.splitlines())

    def take(pattern):
        for line in events:
            if match := re.match(pattern, line):
                return match
        raise RuntimeError(f"Missing or out-of-order rewind event: {pattern}")

    maximum = int(take(r"drive_flashback .*event=install maximum=(\d+) ")[1])
    if maximum != 4 or text.count("event=jump_in ") != 2 or text.count("event=resume segment=") != 2:
        raise RuntimeError("Expected one Flashback per Normal attempt")
    # The automated driver receives the same inputs on both traversals.
    # Compare simulation time and car state, excluding only wall time.
    samples = {}
    for segment, tick, elapsed, state in re.findall(
            r"^drive_sample .*event=tick segment=(\d+) tick=(\d+) seconds=(\S+) wall_seconds=\S+ (.+)$", text, re.M):
        samples.setdefault((int(segment), int(tick)), []).append((elapsed, state))
    poses = []
    distance = 0.0
    for segment in range(2):
        poses.append(take(fr"drive_sample .*event=tick segment={segment} tick=1 .*pose=(\[.*?\])")[1])
        go = int(take(fr"race_start_presentation segment={segment} phase=Go tick=(\d+)")[1])
        if timed:
            take(fr"drive_time_of_day .*segment={segment} tick=\d+ clock=16:00:00 ")
        source = int(take(fr"drive_race_replay .*event=start kind=Instant origin=Race segment={segment} tick=(\d+) ")[1])
        jump = take(fr"drive_flashback .*event=jump_in segment={segment} from={source} "
                    fr"target=(\d+) checkpoint=(\d+) cut=true remaining={maximum - 1}$")
        target, base = map(int, jump.groups())
        if not go < target < source or base > target:
            raise RuntimeError(f"Invalid Flashback interval: GO {go}, {jump[0]}")
        take(fr"drive_flashback .*event=restored segment={segment} from={source} target={target} "
             fr"checkpoint={base} ran={target - base} ")
        take(fr"replay_effects .*event=adopt segment={segment} tick={target} shown=Some\({target}\)")
        take(fr"drive_flashback .*event=resume segment={segment} tick={target} origin=Some\(Race\)")
        paused = int(take(fr"drive_menu .*segment={segment} tick=(\d+) action=open screen=Main")[1])
        if not target + (64 if segment == 0 else 0) <= paused < source:
            raise RuntimeError(f"Pause did not land on the retained branch: {target}, {paused}, {source}")
        overlap = [states for (s, tick), states in samples.items()
                   if s == segment and target <= tick <= paused and len(states) > 1]
        if len(overlap) < (4 if segment == 0 else 1) or any(len(set(states)) != 1 for states in overlap):
            raise RuntimeError(f"Simulation samples diverged after Flashback on attempt {segment}")
        # Both attempts count for the odometer, but only the one that
        # reaches Results can set a peak. Keep one sample per surviving
        # tick and interpolate gaps when telemetry skipped unchanged input.
        speeds = {int(t): math.hypot(*json.loads(v)[:3]) for t, v in re.findall(
            fr"^drive_sample .*event=tick segment={segment} tick=(\d+) .*?velocity=(\[.*?\])", text, re.M)
            if int(t) <= paused}
        previous = 0
        for tick, speed in sorted(speeds.items()):
            distance += 0.016 * (tick - previous) * (speeds.get(previous, 0) + speed) / 2
            previous = tick
        # Convert the trapezoidal integral to the simulation's end-of-tick sum.
        distance += 0.016 * speeds[previous] / 2
        if timed:
            clocks = re.findall(fr"^drive_time_of_day .*segment={segment} tick=(\d+) clock=15:(\d\d):(\d\d) ",
                                text, re.M)
            # The hour toggles once while advancing from the checkpoint;
            # the event can precede the final jump-in frame.
            if not any(base <= int(t) <= paused and abs(int(m) * 60 + int(s) - (int(t) - go - 1) * 1.92) <= 1
                       for t, m, s in clocks):
                raise RuntimeError(f"Day clock did not rewind with the race: {clocks}")
        if not segment:
            take(r"drive_menu .*action=restart$")
    if poses[0] != poses[1]:
        raise RuntimeError("Restart changed the physical starting pose")
    take(fr"drive_menu .*segment=1 tick={paused} action=retire-race ")
    take(r"drive_race_history .*segment=1 accepted_laps=0 total_laps=7 saved=true$")
    saved_peak = progress.get("top_speed_mps", 0)
    if not math.isclose(max(speeds.values()), saved_peak, abs_tol=0.001):
        raise RuntimeError(f"Retained peak {max(speeds.values())} differs from saved {saved_peak}")
    added = progress["total_m"] - 142.5
    if not math.isclose(added, distance, abs_tol=0.5) or not math.isclose(
            added, sum(progress["car_m"].values()), abs_tol=1e-5):
        raise RuntimeError(f"Retained distance {distance} differs from saved {added} or per-car totals")
    if not results:
        return
    replay = take(fr"drive_race_replay .*event=start kind=Full origin=Results segment=1 tick={paused} "
                  r".* end=([\d.]+) .* frames=[1-9]\d* ")
    # The 30 Hz recording stores the first simulation tick in each frame
    # interval. Retirement may be one or two 16 ms ticks after that sample.
    frame = paused * 16 * 30 // 1000
    last_tick = (frame * 1000 + 16 * 30 - 1) // (16 * 30)
    if abs(float(replay[1]) - last_tick * 0.016) > 0.001:
        raise RuntimeError("Full Replay retained frames past retirement or ended early")
    take(r"drive_race_replay .*event=exit origin=Results ")
    take(fr"drive_post_race .*segment=1 tick={paused} command=Continue stage=Results$")


def check_midnight(text, case, size):
    """One run of two cars, their closing scene and a replay; no table on any way out."""
    if size != 2 or "event=run_start run=2" in text or "event=combined_start" in text:
        raise RuntimeError("Expected one two-car run")
    side = 0 if case == "downhill-finish" else 1
    if (f"event=setup runs=1 subroute={side} player_slot=0\n" not in text
            or "opponents=1 grid_position=1 " not in text
            or text.count("segment=0 phase=Reveal ") != 1
            or re.findall(r"^osd_stack groups=(.+)$", text, re.M) != ["race_group"]):
        raise RuntimeError("Wrong single-run setup, intro or timer")
    if (not re.search(r"^paired_intro_panels event=ready .*", text, re.M)
            or "paired_intro_panels event=visible" not in text or "paired_intro_panels event=hidden" not in text):
        raise RuntimeError("The intro did not name the two drivers")
    if "stage=Results\n" in text or re.search(r"^results_art board .*screen=Results", text, re.M):
        raise RuntimeError("A Midnight Touge showed a results table")
    scenes = [m.start() for m in re.finditer(r"^drive_head_to_head .*event=results_scene ", text, re.M)]
    replays = [(m.start(), int(m[1])) for m in re.finditer(
        r"^drive_race_replay .*event=start kind=Full origin=Results segment=0 tick=(\d+) .* frames=[1-9]\d* ", text, re.M)]
    stats = [(m.start(), int(m[1])) for m in re.finditer(r"^drive_post_race .*tick=(\d+) stage=stats$", text, re.M)]
    finished = re.findall(r"^drive_trial_event .*type=finish tick=(\d+) ", text, re.M)
    if not case.endswith("-finish"):
        if "action=retire-race " not in text or scenes or replays or stats or finished:
            raise RuntimeError("Retirement did not leave the event at once")
        return
    if (any(len(found) != 1 for found in (finished, stats, scenes, replays))
            or not stats[0][0] < scenes[0] < replays[0][0]
            or not int(finished[0]) <= stats[0][1] <= replays[0][1]):
        raise RuntimeError(f"Invalid finish, Stats, scene or Full Replay: {finished}, {stats}, {scenes}, {replays}")


def check_field(text, case, rewind_progress=None):
    touge = FIELDS[case][0] == "illegal_touge"
    if rewind_progress is not None:
        check_rewind(text, case == "endurance", rewind_progress, results=not touge)
    # A full race logs every driving input. Keep only the events used
    # below before making repeated passes over the trace.
    prefixes = ("front_end ", "drive_replay ", "drive_post_race", "drive_trial_event ",
                "drive_race_replay ", "drive_menu ", "drive_race_history ", "drive_lap_event ",
                "drive_demolition ", "drive_touge ", "drive_le_mans ", "drive_lemans_result ",
                "drive_time_of_day ", "osd_stack ", "race_start_presentation ",
                "paired_intro_panels ", "results_art board ", "drive_head_to_head ")
    text = "".join(line for line in text.splitlines(keepends=True) if line.startswith(prefixes))
    if text.count("event=attach screen=Race\n") != 1 or text.count("event=exit screen=Race code=21\n") != 1:
        raise RuntimeError("Expected one complete race session")
    if case == "solo":
        size = 1
    else:
        grid = re.search(r"^drive_replay .* opponents=(\d+) grid_position=", text, re.M)
        if not grid:
            raise RuntimeError("No starting grid")
        size = int(grid[1]) + 1
    if touge:
        check_midnight(text, case, size)
        history = re.findall(r"^drive_race_history .*accepted_laps=(\d+) total_laps=(\d+) saved=true$", text, re.M)
        expected = int(case.endswith("-finish"))
        if history != [(str(expected), str(7 + expected))]:
            raise RuntimeError(f"Unexpected accepted lap history: {history}")
        return
    board = re.search(r"^results_art board rows=(\d+) .*screen=Results .*teams=(\d+) .*classes=(\d+)$", text, re.M)
    rows = [r.split("|") for r in re.findall(r"^drive_post_race_table .* cells=(.*)$", text, re.M)]
    if rewind_progress is not None:
        # Focus changes redraw the table. Every redraw, including the one
        # after Full Replay, must retain the exact classification.
        first = rows[:size + 1]
        after = text.partition("event=exit origin=Results ")[2]
        if ("drive_post_race_table " not in after or len(rows) < 2 * len(first)
                or any(rows[i:i + size + 1] != first for i in range(0, len(rows), size + 1))):
            raise RuntimeError("Missing or changed classification across Results Replay")
        rows = first
    if not board or int(board[1]) != size or len(rows) != size + 1 or any(len(r) != 6 for r in rows):
        raise RuntimeError(f"Expected a stable {size}-car table: {rows[:2]}")
    header, *rows = rows
    if any(row[0] != f"{i:02}" for i, row in enumerate(rows, 1)) or sum(r[1] == "You" for r in rows) != 1:
        raise RuntimeError("Bad rank order or player identity")
    if not case.endswith("-finish"):
        retired = re.search(r"^drive_menu .*tick=(\d+) action=retire-race ", text, re.M)
        continued = re.search(r"^drive_post_race .*tick=(\d+) command=Continue stage=Results$", text, re.M)
        if not retired or not continued or retired[1] != continued[1] or "stage=stats" in text:
            raise RuntimeError("Retirement did not hold the race at the pause tick")
        if "type=finish tick=" in text or "stage=finish_replay" in text:
            raise RuntimeError("Retirement produced a finish")
    else:
        finished = re.findall(r"^drive_trial_event .*type=finish tick=(\d+) ", text, re.M)
        replay = re.findall(r"^drive_race_replay .*event=start kind=Full origin=Results segment=0 "
                            r"tick=(\d+) .* frames=[1-9]\d* ", text, re.M)
        stats = re.findall(r"^drive_post_race .*tick=(\d+) stage=stats$", text, re.M)
        finalized = re.findall(r"^drive_post_race .*tick=(\d+) command=Finalize stage=Results$", text, re.M)
        # A rival may still be driving while Stats is open. The field freezes
        # when Full Replay starts, or immediately at the timed limit.
        if (len(finished) != 1 or len(stats) != 1 or len(replay) != 1 or finalized != replay
                or not int(finished[0]) <= int(stats[0]) <= int(replay[0])
                or (case == "endurance-finish" and finished != replay)):
            raise RuntimeError(f"Invalid finish, Stats, Full Replay or Results: {finished}, {stats}, {replay}, {finalized}")
    expected = int(case.endswith("-finish"))
    if case == "endurance-finish":
        laps = re.findall(r"^drive_trial_event .*type=lap .*completed=(\d+) target=52$", text, re.M)
        expected = len(laps)
        finish = re.findall(r"^drive_trial_event .*type=finish .*laps=(\d+) seconds=([\d.]+) ", text, re.M)
        if (not laps or list(map(int, laps)) != list(range(1, expected + 1))
                or len(finish) != 1 or int(finish[0][0]) != expected or not 720 <= float(finish[0][1]) < 720.017):
            raise RuntimeError(f"Wrong timed finish or accepted lap sequence: {finish}, {laps}")
    history = re.findall(r"^drive_race_history .*accepted_laps=(\d+) total_laps=(\d+) saved=true$", text, re.M)
    if history != [(str(expected), str(7 + expected))]:
        raise RuntimeError(f"Unexpected accepted lap history: {history}")
    if case == "solo":
        if rows[0][2] != "Retired (0)" or rows[0][5] != "--":
            raise RuntimeError(f"Unexpected solo result: {rows[0]}")
    elif case in ("endurance", "endurance-finish", "series"):
        timed = "drive_le_mans version=1 time_limit=720 " in text
        if timed != case.startswith("endurance") or size < 15 or int(board[3]) != 12 or int(board[2]) != 12:
            raise RuntimeError(f"Bad event clock, field size or visible class/team counts: {board[0]}")
        if header[4] != "Class" or {r[4] for r in rows} != {"LMP1", "LMP2", "GT1", "GT2"}:
            raise RuntimeError("Missing classes in the complete field")
        player = next(r for r in rows if r[1] == "You")
        if case == "endurance-finish":
            check_day(text, rows)
        elif player[2] != "DNF":
            raise RuntimeError("Retired driver received a classification time")
        if case == "endurance" and rows[0][2] != "1440:00.00 *":
            raise RuntimeError(f"Wrong scaled time: {rows[0]}")
    elif case.startswith("derby"):
        if size != (12 if case == "derby" else 2) or f"drive_demolition version=1 event=setup cars={size} " not in text:
            raise RuntimeError("Unexpected Derby field")
        if case == "derby":
            if not re.fullmatch(r"00:3[0-3]\.\d\d \*", rows[0][2]) or rows[-1][1] != "You":
                raise RuntimeError(f"Unexpected early Derby estimate or player rank: {rows[0]}")
            if any(not re.fullmatch(r"0:3[0-3]\.\d{3}", row[5]) for row in rows[:-1]):
                raise RuntimeError("An estimated lap fell outside the event base and variance")
        else:
            go = re.search(r"^race_start_presentation segment=0 phase=Go tick=(\d+)", text, re.M)
            gate = re.search(r"^drive_lap_event .*tick=(\d+) type=start lap=1 ", text, re.M)
            lap = re.findall(r"^drive_lap_event .*tick=(\d+) type=finish lap=1 .* valid=true ", text, re.M)
            if not go or not gate or not 0 <= int(gate[1]) - int(go[1]) < 625 or lap != finished:
                raise RuntimeError("Stadium start was not on the grid run-up or finish missed its first lap")


def check_renderer(text):
    if FAILURE.search(text) or text.count("event=open window=one") != 1:
        raise RuntimeError("Unexpected renderer or host state")
    if error := re.search(r"ERROR wgpu_hal::vulkan::instance: VALIDATION .*", text):
        raise RuntimeError(f"Vulkan validation failed: {error[0]}")
    if os.environ.get("WGPU_VALIDATION") == "1" and "backend: Vulkan" in text:
        if 'Insert instance layer "VK_LAYER_KHRONOS_validation"' not in text:
            raise RuntimeError("Vulkan validation not confirmed; check VK_LAYER_PATH and VK_LOADER_DEBUG=layer")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("out", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--navigation", action="store_true", help="return to Main without launching a race")
    mode.add_argument("--first-visit", action="store_true",
                      help="navigate without a saved event and check the initial selection")
    mode.add_argument("--finish", action="store_true")
    mode.add_argument("--history", action="store_true")
    mode.add_argument("--paired", choices=("natural", "skip", "retire", "restart"))
    mode.add_argument("--field", choices=FIELDS)
    mode.add_argument("--drift-gp", choices=DRIFT_GP)
    parser.add_argument("--rewind", action="store_true", help="rewind across Pause Restart or on each paired leg")
    parser.add_argument("--silent", action="store_true", help="run with all volumes at 0")
    parser.add_argument("--check-audio", action="store_true",
                        help="record and verify game audio during each race")
    parser.add_argument("--observe-focus", action="store_true",
                        help="for baseline measurements only: report lost focus instead of failing")
    parser.add_argument("--timeout", type=int)
    parser.add_argument("--sha256")
    args = parser.parse_args()
    if args.paired == "restart":
        args.rewind = True
    elif args.rewind and args.paired != "retire" and args.field not in ("midnight-random", "series", "endurance"):
        parser.error("--rewind requires --paired retire/restart or --field midnight-random, series or endurance")
    if args.timeout is None:
        args.timeout = 2100 if args.field == "endurance-finish" else 720
    args.navigation |= args.first_visit
    automated = any((args.history, args.paired, args.field, args.drift_gp))
    if args.navigation and args.check_audio:
        parser.error("--check-audio requires a race")
    out = args.out.resolve()
    with args.exe.open("rb") as file:
        digest = hashlib.file_digest(file, "sha256").hexdigest()
    if args.sha256 and digest != args.sha256.lower():
        parser.error("Unexpected executable SHA-256")
    out.mkdir(parents=True)
    if automated:
        # A legacy solo result on the same circuit belongs to another
        # car and ruleset. It must neither win the PB nor be overwritten.
        legacy = out / "playtest/time-trial-records.tsv"
        legacy.parent.mkdir()
        solo = (b"GRID_TRIAL_BESTS\t1\tlac\tdonington-route0\tassisted-auto\trules1\n"
                b"2\tdeformation\t60000000000\t125000000000\tcontrol\n")
        legacy.write_bytes(solo)
        (out / "achievements").mkdir()
        (out / "achievements/progress.json").write_text(
            json.dumps({"version": 1, "total_m": 142.5, "total_laps": 7,
                        "lap_bests": {"tracks/europe/donington/route_0:1:sup": 23.5}}),
            encoding="ascii")
    event = ("type = legal_touge\nroute = tracks/japan/haruna/route_7\ncar = 350\n" if args.paired else
             "type = pro_tuned\nroute = tracks/europe/donington/route_0\ncar = sup\n")
    resolution = "1280x720"
    if args.field:
        kind, route, car, extra = FIELDS[args.field]
        event = f"type = {kind}\nroute = {route}\ncar = {car}\n{extra}\n"
    elif args.drift_gp:
        route, car, resolution = DRIFT_GP[args.drift_gp]
        event = f"type = drift_gp\nroute = {route}\ncar = {car}\nopponents = 0\n"
    (out / "settings.ini").write_text(
        "[update]\ncheck = off\n" if args.first_visit else
        f"[event]\n{event}"
        f"laps = {2 if args.history else 1}\ndifficulty = normal\ngrid = back\n[update]\ncheck = off\n", encoding="utf-8")
    if args.silent:
        with (out / "settings.ini").open("a", encoding="utf-8") as settings:
            settings.write("[sound]\neffects = 0\nspeech = 0\nmusic = 0\n")
    env = {k: v for k, v in os.environ.items() if not k.startswith("GRID_")}
    env["GRID_EXTRA_CONTENT"] = "off"  # the original's pages, cars and fields
    if not args.navigation:
        env["RUST_LOG"] = ",".join(filter(None, (env.get("RUST_LOG"), "grid_app::pause_menu=trace")))
    if args.rewind:
        env["RUST_LOG"] += ",grid_app::replay=trace,grid_app::results_art=trace"
    if env.get("WGPU_VALIDATION") == "1":
        env.setdefault("WGPU_DEBUG", "1")
        env.setdefault("VK_LOADER_DEBUG", "layer")
    env.update(GRID_WINDOW_SHOTS="0.6,5,9,16,30,60,100,150,200",
               GRID_WINDOW_SHOT_TICKS="300,700,1500" if args.field and kind == "illegal_touge" else "300,700",
               GRID_SERIES_SEED="17")
    if args.check_audio:
        env["GRID_AUDIO_RECORD"] = str(out)
    if args.finish:
        env.update(GRID_MENU_DRIVE_TICKS="30000", GRID_AUTOPILOT="1")
    if automated:
        ticks = "60000" if args.field == "endurance-finish" else "30000"
        env.update(GRID_MENU_AUTO=ticks, GRID_MENU_AUTO_RACES="1", GRID_AUTOPILOT="1",
                   GRID_ACHIEVEMENTS_CHECK="1")
    # Stats and Results share a renderer; capture only the visible table.
    env.update(GRID_RESULTS_SHOT="1.5", GRID_RESULTS_SHOT_SCREEN="scoreboard" if args.drift_gp else "results")
    events = queue.Queue()
    log = out / "window.log"
    print(f"Race Day: sha256={digest} log={log}", flush=True)
    with subprocess.Popen([args.exe.resolve(), "--data-dir", out, "--windowed", "--resolution", resolution],
                          env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                          text=True, encoding="utf-8", errors="replace") as process:
        reader = threading.Thread(target=read_log, args=(process.stdout, log, events, args.rewind), daemon=True)
        reader.start()
        try:
            ticks = exercise(process, events, out, args)
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)
            reader.join(timeout=10)
    text = log.read_text(encoding="utf-8")
    if automated and legacy.read_bytes() != solo:
        raise RuntimeError("Race replaced the separate solo trial file")
    check_renderer(text)
    if ("drive_autopilot enabled=true" in text) != (args.finish or automated):
        raise RuntimeError("Unexpected driving mode")
    images = ["main.png", "main-return.png"]
    if args.navigation:
        if args.first_visit:
            expected = "event=selection type=pro_tuned route=tracks/japan/okutama/route_0 car=sup "
            first = next((line for line in text.splitlines() if "drive_event_menu " in line
                          and "event=selection " in line), "")
            if expected not in first or "event=open types=pro_tuned:" not in text:
                raise RuntimeError(f"Unexpected first event: {first}")
            preview = next((line for line in text.splitlines() if line.startswith("raceday_preview ")), "")
            if not re.fullmatch(r"raceday_preview route=okutama_0 meshes=[1-9]\d* "
                                r"picture=car_free_race_sup_00 loaded=true", preview):
                raise RuntimeError(f"Unexpected first card: {preview}")
        if not args.observe_focus:
            check_opening(out / "main-opening.png")
        if "event=build screen=Race" in text:
            raise RuntimeError("Unexpected race build while navigating")
        detail = {name: image_detail(out / name) for name in images + ["selection.png", "options.png"]}
        print(f"PASS: Main -> Race Day -> Options -> Race Day -> Main; one window, colour bins={detail}")
        return
    if args.field:
        progress = json.loads((out / "achievements/progress.json").read_bytes()) if args.rewind else None
        if args.rewind:
            check_replay_controls(text, results=kind != "illegal_touge")
        check_field(text, args.field, progress)
        images += ["field-race.png"]
        if kind != "illegal_touge":
            images += ["field-table.png"]
        elif args.field.endswith("-finish"):
            images += ["field-scene.png"]
        description = f"field ({args.field})"
        if args.rewind:
            description += " + two Flashbacks and Pause Restart"
            description += " and Results Replay" if kind != "illegal_touge" else ""
    elif args.drift_gp:
        if args.check_audio:
            cue = re.search(r"^race_start_drift_stage event=ready .*cue=(\w+) ", text, re.M)[1]
            play, done = f"speech_intro event=play cue={cue} file=", f"speech_intro event=complete cue={cue}\n"
            if (text.count(play) != 1 or text.count(done) != 1
                    or not text.index(play) < text.index(done) < text.index("phase=Lights")):
                raise RuntimeError("Missing or interrupted GP intro voice")
        if ("command=Continue stage=Results" in text or "screen=Results " in text
                or text.count("command=Finalize stage=Scoreboard") != 1):
            raise RuntimeError("Expected only the GP personal board after Replay")
        images += ["window-shot-tick-300.png", "window-shot-drift-counts.png",
                   "window-shot-drift-scene.png", "gp-table.png"]
        description = f"Drift GP ({args.drift_gp}), single-tap replay exit"
    elif args.paired:
        check_pair(text, out, args.paired)
        if args.rewind:
            check_paired_rewind(text, restart=args.paired == "restart")
        images.append("pair-table.png")
        if args.paired == "natural":
            images += ["window-shot-drift-counts.png", "window-shot-drift-scene.png"]
        description = ("three Flashbacks across both grids and Restart" if args.paired == "restart"
                       else f"two Pro Touge leg boards ({args.paired})")
    elif args.history:
        images.append("pro_tuned-race.png")
        images.append("one-lap-retirement.png")
        description = "both restarts + saved laps 7 -> 7 -> 8 -> 8 -> 10"
    else:
        images.append("pro_tuned-race.png")
        description = ("AI finish + replay, second series + retire" if args.finish
                       else "two series, retire + replay")
        images += ["selection.png", "pro_muscle-race.png"]
        images += [f"{s}-{p}.png" for s in ("pro_tuned", "pro_muscle") for p in ("results", "returned")]
    detail = {name: image_detail(out / name) for name in images}
    print(f"PASS: Main -> Race Day -> {description}"
          f" -> Results -> Race Day -> Main; one window, lights={ticks} ticks, colour bins={detail}")


if __name__ == "__main__":
    main()
