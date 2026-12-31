"""Two windows of the game race each other on this machine (row 871, docs/ONLINE_RACE_PLAN.md): the AI drives both, and both logs and traces are compared.

usage: py -I tools/online_game_race.py GRID_APP GAME_ROOT NAME [--laps N] [--line DELAY,JITTER,LOSS] [--damage] [--host-game KEY=VALUE] [--join-game KEY=VALUE] [--event kill|stop] [--side host|join --port N [--address HOST]] [--menu SECONDS] [-- ARGUMENTS FOR BOTH GAMES]

Writes to local/online/NAME-host and NAME-join (log, window pictures) and NAME-a.tsv, NAME-b.tsv
(tools/net_race_compare.py). --event: 25 s after the start the joining game is ended, or stopped for
two seconds (not on Windows). --side starts one game only, for a race of two machines: the joining
one calls --address, the host waits there (127.0.0.1 without it, 0.0.0.0 for every network). --menu SECONDS: both games
start in Race Day instead, meet there (127.0.0.1), press Go To Race and drive; both are ended once
both are back in the menu, or after SECONDS. --host-event and --join-event KEY=VALUE set the [event] choice.
JOIN_ENV="A=1;B=2" (HOST_ENV for the host) gives the joining game further variables, such as GRID_MENU_PRESSES or,
with --damage, GRID_PART_STATE="900:bonnet=loose". The players are called Anna and Boris;
--host-game and --join-game (repeatable) put a line into [game] of one side, such as livery=4 or
team_livery=PATTERN,RRGGBB,RRGGBB,RRGGBB,07.
"""
import argparse
import os
import random
import re
import shutil
import signal
import subprocess
import sys
import threading
import time

SHOWN = re.compile(r"online version=1|race_for_two|drive_event_menu version=1 event=(?:page|go)|drive_race_result|drive_menu|panicked|^Error|^shader_error ")


def text(log):
    with open(log, encoding="utf-8", errors="replace") as f:
        return f.read()


def start(args, side, port):
    folder = f"local/online/{args.name}-{side}"
    shutil.rmtree(folder, ignore_errors=True)
    os.makedirs(folder)
    with open(f"{folder}/settings.ini", "w", encoding="utf-8") as f:
        f.write(f"[game]\nplayer_name = {'Anna' if side == 'host' else 'Boris'}\n")
        f.writelines(line + "\n" for line in (args.host_game if side == "host" else args.join_game))
    env = dict(
        os.environ, GRID_AUTOPILOT="1", GRID_AUDIO="off", GRID_RESULTS_CONTINUE="9", GRID_RESULTS_SHOT="4",
        GRID_ONLINE_LINE=args.line, GRID_ONLINE_TRACE=f"local/online/{args.name}-{'a' if side == 'host' else 'b'}.tsv",
    )
    env.setdefault("GRID_WINDOW_SHOT_TICKS", "60,500,2500")
    env.update(pair.split("=", 1) for pair in os.environ.get(f"{side.upper()}_ENV", "").split(";") if pair)
    if args.menu:
        with open(f"{folder}/settings.ini", "a", encoding="utf-8") as f:
            f.write(f"[event]\ntype = online_{side}\n")
            f.writelines(line + "\n" for line in (args.host_event if side == "host" else [f"address=127.0.0.1:{port}", *args.join_event]))
        env["GRID_ONLINE_HERE"] = f"127.0.0.1:{port}"
        env["GRID_MENU_DRIVE_TICKS"] = "60000"
        # Select: the page, the call, Race Options, Go To Race. Pressing it again changes nothing.
        env.setdefault("GRID_MENU_PRESSES", "25,3,ssssssssss")
    command = [
        os.path.abspath(args.app), "--menu", "--data-dir", folder, "--game-root", args.root, "--windowed", "--resolution", "1280x720", *args.more,
    ] if args.menu else [
        os.path.abspath(args.app), "--data-dir", folder, "--game-root", args.root, "--windowed", "--resolution", "1280x720",
        "--drive", "--time-trial-laps", str(args.laps), "--body-contacts", "derive", "--body-events", "derive",
        "--drive-ticks", "60000", f"--online-{side}", f"{args.address}:{port}", *args.more,
    ]
    if args.damage and not args.menu:
        command += ["--deformation", "derive"]
    log = f"{folder}/log.txt"
    with open(log, "w", encoding="utf-8") as out:
        return side, log, subprocess.Popen(command, stdout=out, stderr=subprocess.STDOUT, env=env)


def disturb(event, log, process):
    while process.poll() is None and "online version=1 event=start" not in text(log):
        time.sleep(0.5)
    time.sleep(25)
    if event == "kill":
        process.kill()
    else:
        process.send_signal(signal.SIGSTOP)
        time.sleep(2)
        process.send_signal(signal.SIGCONT)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("app")
    p.add_argument("root")
    p.add_argument("name")
    p.add_argument("--damage", action="store_true")
    p.add_argument("--host-game", action="append", default=[])
    p.add_argument("--join-game", action="append", default=[])
    p.add_argument("--host-event", action="append", default=[])
    p.add_argument("--join-event", action="append", default=[])
    p.add_argument("--after", type=float, default=0, help="with --menu: seconds in the menu at the end")
    p.add_argument("--menu", type=float, metavar="SECONDS")
    p.add_argument("--laps", type=int, default=1)
    p.add_argument("--line", default="0,0,0")
    p.add_argument("--event", choices=["kill", "stop"])
    p.add_argument("--side", choices=["host", "join"])
    p.add_argument("--port", type=int, default=random.randrange(42000, 48000))
    p.add_argument("--address", default="127.0.0.1", help="numbers, with --side")
    p.add_argument("--limit", type=float, default=600, help="seconds for the whole run")
    given = sys.argv[1:]
    cut = given.index("--") if "--" in given else len(given)
    args = p.parse_args(given[:cut])
    args.more = given[cut + 1:]
    games = [start(args, side, args.port) for side in ([args.side] if args.side else ["host", "join"])]
    if args.event:
        threading.Thread(target=disturb, args=(args.event, *games[-1][1:]), daemon=True).start()
    end, failed = time.time() + args.limit, False
    if args.menu:
        end = time.time() + args.menu
        while time.time() < end and not all("event=back_to_menu" in text(log) for _, log, _ in games):
            if any(process.poll() is not None for _, _, process in games):
                break
            time.sleep(1)
        # The menu again, with its picture.
        time.sleep(args.after)
        for side, log, process in games:
            back = process.poll() is None and "event=back_to_menu" in text(log)
            print(f"{side}: {'back in the menu' if back else 'NOT back in the menu'}")
            failed |= not back or "\nshader_error " in text(log)
            process.kill()
            process.wait()
            print("\n".join(line[:240] for line in text(log).splitlines() if SHOWN.search(line)))
        games = []
    for side, log, process in games:
        try:
            process.wait(max(1, end - time.time()))
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            print(f"{side}: TIMEOUT")
        expected = args.event == "kill" and side == "join"
        failed |= process.returncode != 0 and not expected or "\nshader_error " in text(log)
        print(f"--- {side} rc={process.returncode} {log}")
        print("\n".join(line[:240] for line in text(log).splitlines() if SHOWN.search(line)))
    if len(games) == 2 and args.event != "kill":
        traces = [f"local/online/{args.name}-{s}.tsv" for s in "ab"]
        failed |= subprocess.run([sys.executable, "-I", "tools/net_race_compare.py", *traces]).returncode != 0
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
