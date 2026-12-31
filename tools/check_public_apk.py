"""Prove that a public DRIG APK holds code only, no original GRID file (docs/ANDROID.md "Public APK").

    py -I tools/check_public_apk.py PATH.apk [--manifest LIST]...

Fails closed (exit 1) when any entry of the APK
  - lies outside the code-only layout (AndroidManifest.xml, classes*.dex, resources.arsc, res/,
    META-INF/, kotlin/ metadata, lib/arm64-v8a/*.so, and the three import assets
    assets/grid-import/import.txt, content.txt and settings.ini, and three exact build
    outputs: assets/dexopt/baseline.prof(m) and DebugProbesKt.bin);
  - is any other file under assets/ (the private bundle lives in assets/grid-data/);
  - has a game-file extension (.pssg, .wip, .big, .raw, .exe, .bin outside kotlin/, ...) anywhere;
  - has the SHA-256 of a file that import.txt or content.txt lists (every file a phone can import, so
    a game file under another name is caught as well), or one of the lists is missing or empty;
  - is a lib/ ABI other than arm64-v8a.
Prints one verdict line: public_apk=pass entries=N bytes=B manifest_hashes=M so=..., or
public_apk=fail reasons=... followed by at most 20 offending entries. Exit 2 on a usage error.
"""

import argparse
import hashlib
import re
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
IMPORT = ROOT / "android" / "app" / "src" / "main" / "assets" / "grid-import"
DEFAULT_MANIFESTS = [str(IMPORT / "import.txt"), str(IMPORT / "content.txt")]

ALLOWED_ASSETS = {"assets/grid-import/import.txt", "assets/grid-import/content.txt", "assets/grid-import/settings.ini"}
# Exact names the Android release build adds by itself: ART baseline profiles (androidx
# profileinstaller) and kotlinx-coroutines' debug-probe stub. Still hash-checked against the manifest.
BUILD_OUTPUTS = {"assets/dexopt/baseline.prof", "assets/dexopt/baseline.profm", "DebugProbesKt.bin"}
ALLOWED = [
    re.compile(r"^AndroidManifest\.xml$"),
    re.compile(r"^classes\d*\.dex$"),
    re.compile(r"^resources\.arsc$"),
    re.compile(r"^res/[^/].*$"),
    re.compile(r"^META-INF/[^/].*$"),
    re.compile(r"^kotlin/[^/].*\.kotlin_builtins$"),
    re.compile(r"^lib/arm64-v8a/lib[0-9A-Za-z_\-]+\.so$"),
]
# Extensions of GRID's own files (install folder, audio banks, databases, textures, speech).
GAME_EXTENSIONS = {
    ".pssg", ".wip", ".big", ".raw", ".exe", ".dll", ".bin", ".dat", ".dds", ".ogg", ".wav", ".xwb",
    ".xsb", ".xgs", ".fev", ".fsb", ".lng", ".pak", ".csv", ".tsv", ".ini", ".xml", ".nfs", ".cat",
}
# Extensions allowed where ALLOWED already admits them (res/ XML, the import settings.ini).
GAME_EXTENSION_EXEMPT = [re.compile(r"^res/.*\.xml$"), re.compile(r"^AndroidManifest\.xml$")]


def read_manifest(path):
    hashes = {}
    for line in Path(path).read_text(encoding="utf-8").splitlines()[2:]:
        parts = line.split("\t")
        if len(parts) in (3, 4) and re.fullmatch(r"[0-9a-f]{64}", parts[1]):
            hashes[parts[1]] = parts[2]
    return hashes


def check(apk, manifest_hashes):
    problems = []  # (reason, entry)
    entries = 0
    total = 0
    libs = []
    with zipfile.ZipFile(apk) as z:
        for info in z.infolist():
            if info.is_dir():
                continue
            name = info.filename
            entries += 1
            total += info.file_size
            lower = name.lower()
            if name in BUILD_OUTPUTS:
                pass
            elif lower.startswith("assets/"):
                if name not in ALLOWED_ASSETS:
                    problems.append(("asset", name))
            elif not any(p.match(name) for p in ALLOWED):
                problems.append(("layout", name))
            if "grid-data" in lower or lower.endswith("bundle.txt"):
                problems.append(("bundle", name))
            ext = Path(lower).suffix
            if ext in GAME_EXTENSIONS and name not in ALLOWED_ASSETS and name not in BUILD_OUTPUTS and not any(p.match(name) for p in GAME_EXTENSION_EXEMPT):
                problems.append(("extension", name))
            if lower.startswith("lib/"):
                if not lower.startswith("lib/arm64-v8a/"):
                    problems.append(("abi", name))
                else:
                    libs.append(f"{name.rsplit('/', 1)[1]}:{info.file_size}")
            digest = hashlib.sha256()
            with z.open(info) as f:
                for chunk in iter(lambda: f.read(1 << 20), b""):
                    digest.update(chunk)
            hit = manifest_hashes.get(digest.hexdigest())
            if hit is not None:
                problems.append(("game-file:" + hit, name))
    return entries, total, libs, problems


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("apk")
    parser.add_argument("--manifest", action="append", help="instead of the committed import.txt and content.txt")
    args = parser.parse_args(argv)
    if not Path(args.apk).is_file():
        print(f"public_apk=fail reasons=missing-apk path={args.apk}")
        return 2
    hashes = {}
    for path in args.manifest or DEFAULT_MANIFESTS:
        try:
            listed = read_manifest(path)
        except OSError as e:
            print(f"public_apk=fail reasons=manifest-unreadable ({e})")
            return 1
        if not listed:
            print(f"public_apk=fail reasons=manifest-empty path={path}")
            return 1
        hashes.update(listed)
    try:
        entries, total, libs, problems = check(args.apk, hashes)
    except zipfile.BadZipFile as e:
        print(f"public_apk=fail reasons=not-a-zip ({e})")
        return 1
    if not libs:
        problems.append(("no-native-library", "lib/arm64-v8a/libgrid_android.so"))
    if problems:
        reasons = sorted({r.split(":", 1)[0] for r, _ in problems})
        print(f"public_apk=fail reasons={','.join(reasons)} offending={len(problems)} entries={entries} apk={args.apk}")
        for reason, name in problems[:20]:
            print(f"  {reason}\t{name}")
        return 1
    print(f"public_apk=pass entries={entries} bytes={total} manifest_hashes={len(hashes)} so={','.join(libs)} apk={args.apk}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
