"""Checks traced phone races against the import: every file a race opened comes with the base list or its choice.

Usage: py -I tools/phone_content_check.py TRACE_DIR

TRACE_DIR holds the <name>.files and <name>/event.ini that tools/phone_track_survey.py --files wrote. An event's
choice is its track and itself with its cars, as the phone's import copies them (docs/ANDROID_TRACKS.md).
"""
import configparser, pathlib, sys

# The team's default livery: every menu asks for it, and the events whose cars wear nothing else bring it.
# The menu music: the import leaves the music out, and the game looks whether it is there first.
NOT_NEEDED = {'frontend/persistentdataupdate.xml', 'audio/femusic.wio'}
# What the menu reads of every route that is there, to say what it offers.
MENU_READS = {'grids.pssg', 'progress_track.xml', 'ai_track.xml'}
LISTS = pathlib.Path(__file__).resolve().parents[1] / 'android/app/src/main/assets/grid-import'


def rows(name):
    return [l.split('\t') for l in (LISTS / name).read_text(encoding='utf-8').splitlines()]


def main():
    base = {r[2].lower() for r in rows('import.txt') if len(r) == 3}
    content = rows('content.txt')
    events = {r[1]: r[4].split(',') for r in content if r[0] == 'event' and r[3] == 'all'}
    any_car = {r[1] for r in content if r[0] == 'event' and r[3] == 'any'}
    files = [(int(r[0]), r[2], set(r[3].split(','))) for r in content if len(r) == 4]
    bad = 0
    print(f'{"event":18} {"opened":>6} {"missing":>7} {"import MB":>9} {"not opened MB":>13}')
    for trace in sorted(pathlib.Path(sys.argv[1]).glob('*.files')):
        ini = configparser.ConfigParser()
        ini.read(trace.with_suffix('') / 'event.ini')
        event = ini['event']
        items = {'track:' + '/'.join(event['route'].split('/')[1:3]), 'event:' + event['type']}
        items |= {'car:' + c for c in events.get(event['type'], [])}
        brought = {p.lower(): s for s, p, owners in files if owners & items and p.lower() not in base}
        opened = {l.lower() for l in trace.read_text(encoding='utf-8').splitlines()}
        missing = sorted(opened - base - brought.keys() - NOT_NEEDED)
        # The trace ran on a full installation. Its menu looked at every route,
        read = {}
        for folder, _, name in (p.rpartition('/') for p in missing):
            read.setdefault(folder, set()).add(name)
        missing = [p for p in missing if '/route_' not in p or not read[p.rpartition('/')[0]] <= MENU_READS]
        # and an event for any car drew opponents from all cars; a phone draws them from the cars that it has.
        if event['type'] in any_car:
            cars = {p.lower() for _, p, owners in files if any(o.startswith('car:') for o in owners)}
            missing = [p for p in missing if p not in cars]
        bad += len(missing)
        unread = sum(s for p, s in brought.items() if p not in opened)
        print(f'{trace.stem:18} {len(opened):6} {len(missing):7} {sum(brought.values()) / 1e6:9.0f} {unread / 1e6:13.0f}')
        for path in missing:
            print('   ', path)
    print('phone_content_check', 'FAILED' if bad else 'ok')
    sys.exit(bad > 0)


main()
