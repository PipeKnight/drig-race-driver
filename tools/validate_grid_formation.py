"""Compare the isolated original grid formation with the port's slot centres.

Runs local/formation/grid-formation-probe.exe (tools/build_grid_formation_probe.cmd)
on the inputs that `grid-formation GAME_ROOT OUT_DIR` wrote, then compares the
original's X/Z words with port.tsv. Private: OUT_DIR must be under local/.
Usage: py -I tools/validate_grid_formation.py IMAGE OUT_DIR
"""
import argparse
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def rows(path):
    result = {}
    for line in path.read_text().splitlines():
        cells = line.split('\t')
        if cells[0] != 'P':
            raise ValueError(f'{path.name}: {line}')
        result[cells[1]] = cells[2:4]
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('image', type=Path)
    parser.add_argument('out', type=Path)
    args = parser.parse_args()
    out = args.out.resolve()
    if not out.is_relative_to((ROOT / 'local').resolve()):
        raise ValueError('Private evidence only')
    original = out / 'original.tsv'
    original.unlink(missing_ok=True)
    probe = ROOT / 'local/formation/grid-formation-probe.exe'
    run = subprocess.run([str(probe), str(args.image), str(out / 'inputs.tsv'), str(original)],
                         capture_output=True, text=True, timeout=120)
    if run.returncode:
        raise SystemExit(f'probe failed {run.returncode}: {run.stdout.strip()}')
    port, native = rows(out / 'port.tsv'), rows(original)
    assert port.keys() == native.keys()
    differ = [k for k in port if port[k] != native[k]]
    groups = {}
    for key, words in native.items():
        group = groups.setdefault(key.split('/')[0], {'cases': 0, 'differ': 0})
        group['cases'] += 1
        group['differ'] += key in differ
    report = {'probe': run.stdout.strip(), 'cases': len(port), 'differ': differ, 'groups': groups}
    (out / 'validation.json').write_text(json.dumps(report, indent=1))
    print(f"formation cases={len(port)} differ={len(differ)} "
          f"verdict={'pass' if not differ else 'FAIL'} report={out / 'validation.json'}")


if __name__ == '__main__':
    main()
