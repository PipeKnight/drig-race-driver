"""Interactive window check of the post-race results screen in the front-end art (row 69, docs/RACE_HUD.md section 6.7).

Usage: py -I tools/results_window_check.py EXE OUT_DIR [--data-dir local] [--art-off]
       [--shot-after S] [--laps N] [--opponents N] [--route ROUTE] [--discipline D] [--timeout S]
       [--follow S] [--series NAME] [--car STEM] [--drift-scene]
       [--drift-rival STEM[:LIVERY]] [--rules NAME] [--profile FILE]

Starts EXE silently (GRID_AUDIO=off, sound volumes 0) in a 1280x800 window with the autopilot
(GRID_AUTOPILOT=1, `--drive-ticks`) on a short race written to OUT_DIR/race.ini. When the car
finishes, the stats screen shows first and pages by itself (2 s each: a free race the big position
page, then the fastest lap; a drift event the drift total), then the next screen. The diagnostics
`results_shot` (results_art.rs) saves `window-shot-results.png` SHOT_AFTER seconds after the first
board shows with the art loaded (the stats screen: SHOT_AFTER 1 shoots the big page, 3 the
second), and prints `results_shot path=... art=on|off rows=N`; GRID_RESULTS_CONTINUE presses
Continue at SHOT_AFTER + 6 s. The script then stops the game and copies the shot to OUT_DIR.

Verdict: PASS when the shot exists and, with the art on, a `results_art board rows=N drift=D
drawn=K` line (printed when the art sets up a board) has K > 0 items drawn. `--art-off` runs the
experimental `results_art_off` diagnostics (the plain panel) for the "before" side of a matched
pair; it needs only the shot. `--discipline` (settings `[drive] discipline`, e.g. drift_battle on a
route such as tracks/europe/nurburgring/route_1) shows the drift scoreboard after the stats page;
its board line ends in `screen=DriftScoreboard`, the stats screen's in `screen=Stats`. With the art on, each screen must log
`results_art enter screen=X seconds=S done`; the results and drift screens slide in (S > 0, the
`enter` event of their own animation, 0.4 s), the stats screen has no `enter` or `exit` event
(S = 0). A small SHOT_AFTER such as 0.25 shoots a sliding screen mid-slide. `--follow S` keeps the
game running S seconds after the shot, so the stats pages and GRID_RESULTS_CONTINUE (SHOT_AFTER +
6 s) leave their screens, and requires a second enter that slides, and an exit line for every
left screen other than the stats screen: with a drift discipline the scoreboard slides out and
the results slide in. `--series NAME` (settings `[game] series`, e.g. pro_tuned) fills the grid from
that series' roster, so the results rows carry the drivers' names (row 48). `--drift-scene` runs a
Drift GP (`discipline = drift_grand_prix`, no opponents, `[game] car` from the Drift GP pool:
`--car`, default s15) as a race from the menu (`--from-menu`),
so the pre-race pair staging and the post-race `drift_results_sequence` scene run (row 54,
docs/DISCIPLINES.md section 7; the solo field's autopilot drives, `drive_tick::SoloPilot`); it
requires the staged pair with the rival's intro cue (`race_start_drift_stage event=ready`) and the
scene's start and Done lines after the stats board, with the counts and the winner
(`drift_scene=Result … counts=… player_wins=…`). `--drift-rival STEM[:LIVERY]`
names the staged rival as a career Drift GP does (`[drive] drift_rival_car` / `drift_rival_livery`)
and requires the ready line to name that car. A drift scene also leaves
`window-shot-drift-scene.png`, taken as the result shows. `--rules NAME` requires the race to run on
that set of `ai_choreographer.xml` (`drive_race_manager` line) and counts the race manager's events in
the summary. `--profile FILE` runs that race profile (e.g. settings/pro-touge.ini) instead of one built
from the options above; with `--laps N` its laps are replaced. Routes without a `grid_drift_intro` pair
stage on the standing fallback slots (docs/FRONT_END_FLOW.md). The log and
`result.txt` stay in OUT_DIR. Windows only.
"""
import argparse
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('exe')
    ap.add_argument('out')
    ap.add_argument('--data-dir', default='local')
    ap.add_argument('--art-off', action='store_true')
    ap.add_argument('--shot-after', type=float, default=4.)
    ap.add_argument('--laps', type=int)
    ap.add_argument('--opponents', type=int, default=7)
    ap.add_argument('--route')
    ap.add_argument('--discipline')
    ap.add_argument('--timeout', type=float, default=900.)
    ap.add_argument('--follow', type=float, default=0.,
                    help='keep running this long after the shot (GRID_RESULTS_CONTINUE leaves the screen) '
                         'and require the exit of the leaving screen and the enter of the next')
    ap.add_argument('--car', help='[game] car stem (e.g. s15); --drift-scene defaults to s15')
    ap.add_argument('--series', help='[game] series: the grid and driver names of this series (e.g. pro_tuned)')
    ap.add_argument('--drift-scene', action='store_true',
                    help='a Drift GP from the menu: require the pair staging and the results scene (row 54)')
    ap.add_argument('--drift-rival', help='STEM[:LIVERY]: the rival a career Drift GP names (implies --drift-scene)')
    ap.add_argument('--profile', help='run this race profile instead of one built from the options')
    ap.add_argument('--rules', help='require this race-manager set, e.g. single_demolition_race or midnight_touge')
    args = ap.parse_args()
    rival_car, _, rival_livery = (args.drift_rival or '').partition(':')
    if args.drift_rival:
        args.drift_scene = True
    if args.drift_scene:
        args.discipline = 'drift_grand_prix'
        args.opponents = 0
        args.car = args.car or 's15'
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    data = Path(args.data_dir)
    data.mkdir(parents=True, exist_ok=True)
    shot = data / 'window-shot-results.png'
    scene_shot = data / 'window-shot-drift-scene.png'
    for old in (shot, scene_shot):
        if old.exists():
            old.unlink()
    settings = data / 'settings.ini'
    if not settings.exists():
        settings.write_text('[sound]\neffects = 0\nspeech = 0\nmusic = 0\n')
    race = out / 'race.ini'
    game = ((f'route = {args.route}\n' if args.route else '') + (f'series = {args.series}\n' if args.series else '')
            + (f'car = {args.car}\n' if args.car else ''))
    race.write_text((f'[game]\n{game}' if game else '')
                    + f'[drive]\nenabled = on\nlaps = {args.laps or 1}\n'
                    + (f'opponents = {args.opponents}\n' if args.opponents else '')
                    + (f'discipline = {args.discipline}\n' if args.discipline else '')
                    + (f'drift_rival_car = {rival_car}\n' if rival_car else '')
                    + (f'drift_rival_livery = {rival_livery}\n' if rival_livery else '')
                    + 'grid_position = back\n'
                    # Opponents need the derived body contacts (as tools/menu_loop_smoke.ps1).
                    + '[private]\nbody_contacts = derive\nbody_events = derive\ndeformation = derive\n')
    if args.profile:
        text = Path(args.profile).read_text(encoding='utf-8')
        race.write_text(re.sub(r'(?m)^laps = .*$', f'laps = {args.laps}', text) if args.laps else text)
    env = dict(os.environ, GRID_EXTRA_CONTENT='off', GRID_AUDIO='off', GRID_AUTOPILOT='1', GRID_RESULTS_SHOT=str(args.shot_after),
               GRID_RESULTS_CONTINUE=str(args.shot_after + 6.))
    env.pop('GRID_RESULTS_ART_OFF', None)
    if args.art_off:
        env['GRID_RESULTS_ART_OFF'] = '1'
    log_path = out / 'grid-app.log'
    with open(log_path, 'w') as log:
        proc = subprocess.Popen([str(Path(args.exe).resolve()), '--data-dir', str(data), '--settings', str(race),
                                 '--resolution', '1280x800', '--drive-ticks', '72000']
                                + (['--from-menu'] if args.drift_scene else []),
                                stdout=log, stderr=subprocess.STDOUT, env=env)
        start = time.time()
        saved_at = None
        try:
            ran, last = 0., start
            while ran < args.timeout and proc.poll() is None:
                time.sleep(0.5)
                # A job that was paused as a whole wakes up late: that time does not count.
                now = time.time()
                ran, last = ran + min(now - last, 5.), now
                if saved_at is None and 'results_shot path=' in log_path.read_text(errors='replace'):
                    saved_at = time.time()
                # The shot is written a frame or two after the line; give it a moment.
                if saved_at is not None and shot.exists() and time.time() - saved_at > max(2., args.follow):
                    break
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(10)
                except subprocess.TimeoutExpired:
                    proc.kill()
    text = log_path.read_text(errors='replace')
    shots = re.findall(r'results_shot path=\S+ art=(\w+) rows=(\d+)', text)
    boards = [(int(r), d, int(k), sc) for r, d, k, sc in
              re.findall(r'results_art board rows=(\d+) drift=(\w+) drawn=(\d+)(?: screen=(\w+))?', text)]
    enters = [(sc, float(t)) for sc, t in re.findall(r'results_art enter screen=(\w+) seconds=([\d.]+) done', text)]
    exits = [(sc, float(t)) for sc, t in re.findall(r'results_art exit screen=(\w+) seconds=([\d.]+) done', text)]
    if shot.exists():
        shutil.copy2(shot, out / 'window-shot-results.png')
    if scene_shot.exists():
        shutil.copy2(scene_shot, out / 'window-shot-drift-scene.png')
    problems = re.findall(r'^shader_error .*', text, re.M)
    if not shots:
        problems.append('no results_shot line (did the race finish?)')
    if not shot.exists():
        problems.append('no window-shot-results.png')
    if not args.art_off and not any(b[2] > 0 for b in boards):
        problems.append('no results_art board line with drawn > 0')
    # The stats screen has no `enter`/`exit` event; the others slide.
    sliding = [t for sc, t in enters if sc != 'Stats']
    if not args.art_off and not enters:
        problems.append('no results_art enter line')
    if not args.art_off and any(t <= 0 for t in sliding):
        problems.append('a results_art enter line with seconds 0 on a sliding screen (the slide-in did not run)')
    left = [sc for sc, _ in enters[:-1] if sc != 'Stats']
    if args.follow and not args.art_off and not (sliding and len(enters) > 1
                                                 and all(any(e == sc for e, _ in exits) for sc in left)):
        problems.append('no second enter that slides, or a left screen without its exit (the screen change did not slide)')
    if args.drift_scene:
        staged = re.search(r'race_start_drift_stage event=ready .*rival=(\w+).* cue=(\w+)', text)
        if staged and rival_car and staged.group(1) != rival_car:
            problems.append(f'the staged rival is {staged.group(1)}, not the named {rival_car}')
        if not re.search(r'drift_scene=Result .*counts=\[[^]]*\] player_wins=(true|false)', text):
            problems.append('no drift_scene=Result line with the counts and the winner')
        start = text.find('drift_scene=start')
        done = text.find('drift_scene=Done')
        board = re.search(r'results_art board rows=\d+ drift=\w+ drawn=\d+ screen=Stats', text)
        stats = board.start() if board else -1
        if not staged:
            problems.append('no staged pair with its intro cue line')
        if start < 0 or done < start:
            problems.append('no drift results scene start and Done')
        elif stats < 0 or stats > start:
            problems.append('the stats board did not show before the drift results scene')
    rules = re.findall(r'drive_race_manager version=1 rules=(\w+)', text)
    events = len(re.findall(r'drive_ai_event .* event=\w+ .*start ahead=', text))
    finish = re.findall(r'drive_trial_event .*type=finish .*', text)[-2:]
    if args.rules and rules != [args.rules]:
        problems.append(f'race-manager rules {rules}, not {args.rules}')
    if args.art_off and boards:
        problems.append('art drawn although results_art_off')
    verdict = 'PASS' if not problems else 'FAIL: ' + '; '.join(problems)
    summary = (f'{verdict}\nshot={shots[-1] if shots else None} boards={boards[-3:]} enters={enters[-3:]} exits={exits[-3:]} '
               f'elapsed_s={time.time() - start:.0f}\nrules={rules} manager_events={events} finish={finish}\nlog={log_path}\n')
    (out / 'result.txt').write_text(summary)
    print(summary, end='')
    sys.exit(0 if not problems else 1)


if __name__ == '__main__':
    main()
