"""Capture the README screenshot gallery from the interactive grid-app window (docs/assets/screenshots/).

Usage: py -I tools/readme_screenshots.py [--exe target/release/grid-app.exe] [--out local/readme-shots]
       [--only NAME,...] [--resolution 1600x900] [--reuse] [--publish]

Each shot is one real window run of the developer build: a launcher profile from settings/ (or the
event menu / career screen), with GRID_AUTOPILOT driving. GRID_WINDOW_SHOT_TICKS captures the
HUD at simulation ticks so shader warm-up and loading time do not affect the choice of shot.
Front-end screens use GRID_WINDOW_SHOTS (seconds). Each run gets its own data directory and
camera.ini and runs with audio off. The process stops after the last shot or --timeout seconds.

--publish converts the chosen frame of each shot (SHOTS[...]['pick'], or the last one) to a
1280x720 JPEG of at most 300 KB in docs/assets/screenshots/NAME.jpg. It needs Pillow: the
interpreter's own, or local/tools/pillow-*/ (a private unpacked wheel). Only frames of DRIG's
own renderer are written; no game file is copied.

Prints one line per shot (car label from the log, frames saved, verdict) and a final verdict.
Run it under tools/build_lock.ps1 -Gpu with -HoldMinutes that fits (about 1 minute per shot).
"""
import argparse
import os
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def shot_file(data, spec, at):
    if spec['view']:
        return data / f'window-shot-tick-{at}.png'
    return data / f'window-shot-{at:05.1f}.png'


# Tick ranges for the starting grid, opening corners and later action.
GRID = (125, 245, 325, 380)
OPENING = (490, 580, 660, 745, 830)
LATER = (960, 1280, 1450, 1580, 1690)

# Race shots use ticks, menu and career use seconds. Career is outside the README gallery.
SHOTS = {
    'shibuya': dict(profile='settings/race-shibuya.ini', args=[], view='chase_close', at=OPENING, pick=830),
    'yokohama': dict(profile='settings/race-yokohama.ini', args=['--car', 's15'], view='head-cam', at=GRID, pick=125),
    'long-beach': dict(profile='settings/race-long-beach.ini', args=['--car', 'sup'], view='chase_close', at=GRID, pick=245),
    'san-francisco': dict(profile='settings/race-san-francisco.ini', args=['--car', 'bmw'], view='chase_far', at=OPENING, pick=745),
    'spa': dict(profile='settings/race-spa.ini', args=['--car', 'dbr'], view='chase_close', at=OPENING, pick=745),
    'milan': dict(profile='settings/race-milan.ini', args=['--car', 'ccx'], view='head-cam', at=OPENING, pick=745),
    'istanbul': dict(profile='settings/series-prototype.ini', args=[], view='chase_close', at=OPENING, pick=830),
    'haruna': dict(profile='settings/touge-haruna.ini', args=[], view='chase_close', at=LATER, pick=1690),
    'donington': dict(profile='settings/series-open-wheel.ini', args=[], view='chase_close', at=GRID, pick=125),
    'detroit-derby': dict(profile='settings/demolition-derby.ini', args=[], view='chase_far', at=LATER, pick=1280),
    'le-mans': dict(profile='settings/le-mans-24.ini', args=[], view='head-cam', at=OPENING, pick=660),
    'menu': dict(profile='--menu', args=[], view=None, at=[4, 8], pick=8),
    'career': dict(profile='--career', args=[], view=None, at=[6, 12]),
}


def run_shot(exe, out, name, spec, resolution, timeout):
    data = out / name / 'data'
    data.mkdir(parents=True, exist_ok=True)
    for old in data.glob('window-shot-*.png'):
        old.unlink()
    (data / 'settings.ini').write_text(
        '[sound]\neffects = 0\nspeech = 0\nmusic = 0\n[front_end]\nshow = off\n', encoding='utf-8')
    if spec['view']:
        (data / 'camera.ini').write_text(f"current_camera = {spec['view']}\n", encoding='utf-8')
    env = dict(os.environ)
    env['GRID_AUTOPILOT'] = '1'
    env['GRID_AUDIO'] = 'off'
    timing = 'GRID_WINDOW_SHOT_TICKS' if spec['view'] else 'GRID_WINDOW_SHOTS'
    env[timing] = ','.join(str(s) for s in spec['at'])
    if spec['profile'].startswith('--'):
        args = [spec['profile'], '--data-dir', str(data), '--resolution', resolution]
    else:
        args = ['--settings', str(ROOT / spec['profile']), '--data-dir', str(data), '--resolution', resolution,
                '--drive-ticks', '9000'] + spec['args']
    log = out / name / 'run.log'
    with open(log, 'w', encoding='utf-8', errors='replace') as f:
        p = subprocess.Popen([str(exe)] + args, stdout=f, stderr=subprocess.STDOUT, env=env, cwd=ROOT)
    last = shot_file(data, spec, spec['at'][-1])
    start = time.monotonic()
    code = None
    while time.monotonic() - start < timeout:
        code = p.poll()
        if code is not None or last.exists():
            break
        time.sleep(1)
    time.sleep(1.5)  # let the last PNG finish writing
    if p.poll() is None:
        subprocess.run(['taskkill', '/T', '/F', '/PID', str(p.pid)], capture_output=True)
        p.wait(30)
    frames = sorted(data.glob('window-shot-*.png'))
    text = log.read_text(encoding='utf-8', errors='replace')
    car = re.search(r'drive_car car=(\S+) label="([^"]*)"', text)
    route = re.search(r'route=(tracks/\S+)', text)
    verdict = 'pass' if last.exists() else ('exit %s' % code if code is not None else 'timeout')
    shader = re.search(r'^shader_error .*', text, re.M)
    if shader:
        verdict = shader[0]
    print(f"{name}: {verdict} frames={len(frames)} car={car.group(2) if car else '?'} "
          f"({car.group(1) if car else '?'}) route={route.group(1) if route else '?'} log={log}")
    return last.exists() and not shader


def publish(out, names):
    try:
        from PIL import Image
    except ImportError:
        for wheel in sorted((ROOT.parent.parent.parent / 'local' / 'tools').glob('pillow-*')) + \
                sorted((ROOT / 'local' / 'tools').glob('pillow-*')):
            sys.path.insert(0, str(wheel))
        from PIL import Image
    dest = ROOT / 'docs' / 'assets' / 'screenshots'
    dest.mkdir(parents=True, exist_ok=True)
    ok = True
    for name in names:
        spec = SHOTS[name]
        pick = spec.get('pick', spec['at'][-1])
        src = shot_file(out / name / 'data', spec, pick)
        if not src.exists():
            print(f'{name}: FAIL no {src}')
            ok = False
            continue
        with Image.open(src) as frame:
            img = frame.convert('RGB').resize((1280, 720), Image.LANCZOS)
        target = dest / f'{name}.jpg'
        for quality in (85, 80, 75, 70, 65, 60):
            img.save(target, 'JPEG', quality=quality, optimize=True, progressive=True)
            if target.stat().st_size <= 300_000:
                break
        size = target.stat().st_size
        ok &= size <= 300_000
        print(f'{name}: {target.relative_to(ROOT)} {size // 1024} KB q={quality} from {src.name}')
    return ok


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('--exe', default='target/release/grid-app.exe')
    ap.add_argument('--out', default='local/readme-shots')
    ap.add_argument('--only', default='')
    ap.add_argument('--resolution', default='1600x900')
    ap.add_argument('--timeout', type=int, default=150)
    ap.add_argument('--reuse', action='store_true', help='do not run; publish existing frames')
    ap.add_argument('--publish', action='store_true')
    a = ap.parse_args()
    exe = (ROOT / a.exe).resolve()
    out = (ROOT / a.out).resolve()
    names = [n for n in a.only.split(',') if n] or list(SHOTS)
    unknown = [n for n in names if n not in SHOTS]
    if unknown:
        sys.exit(f'FAIL: unknown shot {unknown}; known: {", ".join(SHOTS)}')
    ok = True
    if not a.reuse:
        if not exe.exists():
            sys.exit(f'FAIL: {exe} is missing (build grid-app --release first)')
        for name in names:
            ok &= run_shot(exe, out, name, SHOTS[name], a.resolution, a.timeout)
    if a.publish:
        ok &= publish(out, names)
    print(f"readme_screenshots: {'PASS' if ok else 'FAIL'} shots={len(names)} out={out}")
    sys.exit(0 if ok else 1)


if __name__ == '__main__':
    main()
