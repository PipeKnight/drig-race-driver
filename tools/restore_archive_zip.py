"""Restore files from HSE archive ZIPs and check every file against the ZIP's embedded inventory.

Works with the ZIPs of the 2026-12-07 batches (F1152 and the grid-compat batch): each holds an
`_archive_inventory.json` with path, bytes and SHA-256 per member. Members are extracted under
DEST at their member path (`local/...` -> DEST/local/..., `grid-research/grid-compat/...` ->
DEST/grid-research/grid-compat/...). Existing files are never overwritten: an identical file is
skipped, a different one stops the run. A member whose hash does not match is deleted again and
reported. `--only PREFIX` restores part of a ZIP. Prints a one-line verdict per ZIP and in total.

  py -I tools/restore_archive_zip.py --dest C:/Users/debros/Tools R:/HSE/Projects/grid/evidence/2026/2026-12-07-grid-compat
  py -I tools/restore_archive_zip.py --dest . --only local/driving/ R:/HSE/.../2026-12-07-main-local-october/driving.zip
"""
import argparse
import glob
import hashlib
import json
import os
import sys
import zipfile

CHUNK = 8 << 20
INVENTORY = "_archive_inventory.json"


def sha_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for b in iter(lambda: fh.read(CHUNK), b""):
            h.update(b)
    return h.hexdigest().upper()


def restore_zip(path, dest, only):
    done = skipped = bad = 0
    with zipfile.ZipFile(path) as z:
        inv = json.loads(z.read(INVENTORY))
        for m in inv["members"]:
            name = m["path"]
            if only and not name.startswith(only):
                continue
            parts = name.split("/")
            if name.startswith("/") or ".." in parts or ":" in parts[0]:
                sys.exit(f"restore: unsafe member path {name!r} in {path}")
            target = os.path.join(dest, *parts)
            if os.path.exists(target):
                if os.path.getsize(target) == m["bytes"] and sha_file(target) == m["sha256"]:
                    skipped += 1
                    continue
                sys.exit(f"restore: {target} exists and differs from the archive; move it away first")
            os.makedirs(os.path.dirname(target), exist_ok=True)
            h = hashlib.sha256()
            with z.open(name) as src, open(target + ".part", "xb") as out:
                for b in iter(lambda: src.read(CHUNK), b""):
                    h.update(b)
                    out.write(b)
            if h.hexdigest().upper() != m["sha256"]:
                os.remove(target + ".part")
                print(f"  MISMATCH {name}")
                bad += 1
                continue
            os.replace(target + ".part", target)
            done += 1
    print(f"{os.path.basename(path)}: restored {done}, already present {skipped}, mismatched {bad}")
    return done, skipped, bad


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--dest", required=True, help="folder the member paths are restored under")
    ap.add_argument("--only", default="", help="restore only members whose path starts with this")
    ap.add_argument("sources", nargs="+", help="ZIP files or folders holding them")
    a = ap.parse_args()
    zips = []
    for s in a.sources:
        zips += sorted(glob.glob(os.path.join(s, "*.zip"))) if os.path.isdir(s) else [s]
    if not zips:
        sys.exit("restore: no ZIP found")
    total = [0, 0, 0]
    for p in zips:
        for i, n in enumerate(restore_zip(p, a.dest, a.only)):
            total[i] += n
    verdict = "PASS" if total[2] == 0 else "FAIL"
    print(f"VERDICT {verdict}: {len(zips)} ZIPs, restored {total[0]}, already present {total[1]}, mismatched {total[2]}")
    sys.exit(0 if total[2] == 0 else 1)


if __name__ == "__main__":
    main()
