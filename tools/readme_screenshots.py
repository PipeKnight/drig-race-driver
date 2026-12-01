"""Capture the README screenshot gallery from the interactive grid-app window (docs/assets/screenshots/).

Usage: py -I tools/readme_screenshots.py [--exe target/release/grid-app.exe] [--out local/readme-shots]
       [--only NAME,...] [--resolution 1600x900] [--reuse] [--publish]

Each shot is one real window run of the developer build: a launcher profile from settings/ (or the
event menu / career screen), GRID_AUTOPILOT drives, `[diagnostics] window_shots` (GRID_WINDOW_SHOTS)
saves the window, HUD included, at the listed seconds after loading. Every run gets its own data dir
with sound at 0 and a camera.ini that picks the view (chase_close, head-cam, ...); the script also
calls local/mute_grid.ps1 once the window is up, when that file exists. The run is stopped (process
tree) once its last shot exists or after --timeout seconds.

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


def shot_file(data, second):
    """window_shots names its files window-shot-SSS.S.png (frame_pacing::install_window_shots)."""
    return data / f'window-shot-{float(second):05.1f}.png'

# name: profile (or --menu / --career), extra args, camera view, shot seconds, frame to publish (pick).
# The picks were chosen from the 2026-11-30 run; career is captured but not in the README gallery.
SHOTS = {
    'shibuya': dict(profile='settings/race-shibuya.ini', args=[], view='chase_close', at=[5, 16, 28], pick=16),
    'yokohama': dict(profile='settings/race-yokohama.ini', args=['--car', 's15'], view='head-cam', at=[5, 16, 28], pick=5),
    'long-beach': dict(profile='settings/race-long-beach.ini', args=['--car', 'sup'], view='chase_close', at=[5, 16, 28], pick=5),
    'san-francisco': dict(profile='settings/race-san-francisco.ini', args=['--car', 'bmw'], view='chase_far', at=[5, 16, 28], pick=16),
    'spa': dict(profile='settings/race-spa.ini', args=['--car', 'dbr'], view='chase_close', at=[5, 16, 28], pick=16),
    'milan': dict(profile='settings/race-milan.ini', args=['--car', 'ccx'], view='head-cam', at=[5, 16, 28], pick=16),
    'istanbul': dict(profile='settings/series-prototype.ini', args=[], view='chase_close', at=[5, 16, 28], pick=16),
    'haruna': dict(profile='settings/touge-haruna.ini', args=[], view='chase_close', at=[8, 18, 30], pick=30),
    'donington': dict(profile='settings/series-open-wheel.ini', args=[], view='chase_close', at=[5, 16, 28], pick=5),
    'detroit-derby': dict(profile='settings/demolition-derby.ini', args=[], view='chase_far', at=[8, 18, 30], pick=30),
    'le-mans': dict(profile='settings/le-mans-24.ini', args=[], view='head-cam', at=[5, 16, 28], pick=16),
    'menu': dict(profile='--menu', args=[], view=None, at=[4, 8], pick=4),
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
    env['GRID_WINDOW_SHOTS'] = ','.join(str(s) for s in spec['at'])
    w, h = resolution.split('x')
    if spec['profile'].startswith('--'):
        args = [spec['profile'], '--data-dir', str(data), '--resolution', resolution]
    else:
        args = ['--settings', str(ROOT / spec['profile']), '--data-dir', str(data), '--resolution', resolution,
                '--drive-ticks', '9000'] + spec['args']
    log = out / name / 'run.log'
    with open(log, 'w', encoding='utf-8', errors='replace') as f:
        p = subprocess.Popen([str(exe)] + args, stdout=f, stderr=subprocess.STDOUT, env=env, cwd=ROOT)
    last = shot_file(data, spec['at'][-1])
    mute = Path('C:/Dev/Reassembly/local/mute_grid.ps1')
    muted = False
    start = time.monotonic()
    code = None
    while time.monotonic() - start < timeout:
        code = p.poll()
        if code is not None or last.exists():
            break
        if not muted and mute.exists() and time.monotonic() - start > 6:
            subprocess.run(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', str(mute)],
                           capture_output=True, timeout=60)
            muted = True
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
    print(f"{name}: {verdict} frames={len(frames)} car={car.group(2) if car else '?'} "
          f"({car.group(1) if car else '?'}) route={route.group(1) if route else '?'} log={log}")
    return last.exists()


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
        src = shot_file(out / name / 'data', pick)
        if not src.exists():
            print(f'{name}: FAIL no {src}')
            ok = False
            continue
        img = Image.open(src).convert('RGB').resize((1280, 720), Image.LANCZOS)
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
