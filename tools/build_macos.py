"""Build the native macOS game and package a code-only DRIG.app (docs/MACOS.md).

Optionally embed private game data and create a portable DMG.
"""

import argparse
import json
import os
from pathlib import Path
import plistlib
import platform
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]

MARKERS = ("grid.exe", "cars/lac/lac.ned", "database/schema.bin", "database/database.bin")
MAC_DATA = Path("Contents/Resources/Data")
MAC_IMAGE = Path("Contents/MacOS/GRID")


def installation(path):
    """Return the flat PC folder or Feral bundle root, including private staging."""
    path = Path(path).expanduser().resolve()
    if all((path / marker).is_file() for marker in MARKERS):
        return path
    if path.parts[-3:] == MAC_DATA.parts:
        path = path.parents[2]
    data = path / MAC_DATA
    if ((path / MAC_IMAGE).is_file() and (data / "tracks").is_dir()
            and all((data / marker).is_file() for marker in MARKERS[1:])):
        return path
    return None


def copy_game(source, game):
    """Clone only the data and parameter source. Never execute the original."""
    if (source / "grid.exe").is_file():
        subprocess.run(["/bin/cp", "-cR", str(source), str(game)], check=True)
    else:
        (game / MAC_DATA).parent.mkdir(parents=True)
        (game / MAC_IMAGE).parent.mkdir(parents=True)
        subprocess.run(["/bin/cp", "-cR", str(source / MAC_DATA), str(game / MAC_DATA)], check=True)
        shutil.copyfile(source / MAC_IMAGE, game / MAC_IMAGE)


# Finder supplies no command line or useful working directory. The launcher
# only chooses the data folder and the game folder and starts the engine. The
# engine writes the run log itself (DATA_DIR/playtest/drig-*.log, the newest
# 10 kept), as on Windows and Linux: a Finder start has no terminal, so the
# engine redirects its own output; a terminal start keeps its console output.
# Every launch gets the same data folder unless it passes --data-dir itself.
LAUNCHER = r'''#!/bin/sh
set -eu
macos_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
engine="$macos_dir/grid-app"
resources="$(dirname "$macos_dir")/Resources"
cd "$resources"
user_args=$#
own_data_dir=0
for arg in "$@"; do
    if [ "$arg" = "--data-dir" ]; then own_data_dir=1; fi
done
if [ "$own_data_dir" -eq 0 ]; then
    bundle_dir="$(dirname "$(dirname "$(dirname "$macos_dir")")")"
    data_dir="${GRID_DATA_DIR:-$bundle_dir/DRIG-data}"
    if [ -z "${GRID_DATA_DIR:-}" ] && ! (mkdir -p "$data_dir" && probe=$(mktemp "$data_dir/.drig-write-test.XXXXXX") && rm "$probe") 2>/dev/null; then
        data_dir="$HOME/Library/Application Support/GRID Reassembly"
    fi
    mkdir -p "$data_dir"
    set -- --data-dir "$data_dir" "$@"
fi
if [ "$user_args" -ne 0 ]; then
    if [ -d "$resources/Grid" ]; then
        exec "$engine" --game-root "$resources/Grid" "$@"
    fi
    exec "$engine" "$@"
fi
if [ -d "$resources/Grid" ]; then
    game_root="$resources/Grid"
else
    root_file="$data_dir/game-root.txt"
    game_root=""
    if [ -f "$root_file" ]; then IFS= read -r game_root < "$root_file" || true; fi
    valid_game() {
        [ -n "$1" ] || return 1
        if [ -f "$1/grid.exe" ] && [ -f "$1/cars/lac/lac.ned" ]; then
            return 0
        fi
        case "$1" in
            */Contents/Resources/Data|*/Contents/Resources/Data/) ;;
            *) [ -f "$1/Contents/MacOS/GRID" ] || return 1 ;;
        esac
        "$engine" --check-game-copy "$1" >/dev/null 2>&1
    }
    if ! valid_game "$game_root"; then
        # Let the engine honour settings.ini and Steam precedence when it
        # can discover a local Mac installation without a file dialog.
        if [ -f "/Applications/GRID.app/Contents/Resources/Data/cars/lac/lac.ned" ] ||
           [ -f "$HOME/Applications/GRID.app/Contents/Resources/Data/cars/lac/lac.ned" ]; then
            exec "$engine" --data-dir "$data_dir"
        fi
        game_root=$(/usr/bin/osascript <<'APPLESCRIPT'
set edition to button returned of (display dialog "Select your purchased copy of Race Driver: GRID (2008)." buttons {"Cancel", "Windows folder", "Mac app"} default button "Mac app" cancel button "Cancel")
if edition is "Mac app" then
    return POSIX path of (choose file of type {"com.apple.application-bundle"} with prompt "Select GRID.app")
else
    return POSIX path of (choose folder with prompt "Select the GRID folder containing grid.exe and cars")
end if
APPLESCRIPT
        ) || exit 0
        if ! valid_game "$game_root"; then
            /usr/bin/osascript -e 'display alert "GRID game files not found or unsupported" message "Select Feral GRID.app 1.0 or a complete Windows GRID 2008 folder."'
            exit 1
        fi
        printf '%s
' "$game_root" > "$root_file"
    fi
fi
exec "$engine" --data-dir "$data_dir" --game-root "$game_root"
'''


def create_dmg(bundle, destination):
    """Create a read-only compressed image with the app and an Applications link."""
    bundle, destination = Path(bundle).resolve(), Path(destination).resolve()
    if destination.exists():
        raise FileExistsError(destination)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", str(bundle)], check=True)
    destination.parent.mkdir(parents=True, exist_ok=True)
    private = ROOT / "local"
    private.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="dmg-stage-", dir=private) as stage:
        subprocess.run(["/bin/cp", "-cR", str(bundle), str(Path(stage) / "DRIG.app")], check=True)
        (Path(stage) / "Applications").symlink_to("/Applications")
        subprocess.run(["hdiutil", "create", "-volname", "GRID", "-srcfolder", stage,
                        "-format", "UDZO", str(destination)], check=True)
    subprocess.run(["hdiutil", "verify", str(destination)], check=True)
    print(f"Created {destination}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--no-build", action="store_true",
                        help="package an existing native release binary without rebuilding")
    parser.add_argument("--binary", type=Path, help="verified native executable to package with --no-build")
    parser.add_argument("--source-root", type=Path, help="source checkout that produced the executable")
    parser.add_argument("--game-root", type=Path,
                        help="embed your purchased Windows GRID folder or Feral GRID.app; keep this build private")
    parser.add_argument("--output-dir", type=Path,
                        help="bundle directory (required with --game-root; must be inside ignored local/)")
    parser.add_argument("--dmg", type=Path, help="create a compressed DMG at this new path inside local/")
    args = parser.parse_args()
    source_root = args.source_root.resolve() if args.source_root else ROOT
    if args.binary and not args.no_build:
        parser.error("--binary requires --no-build")
    if sys.platform != "darwin":
        parser.error("run this script on macOS; Windows and Android use their own build tools")
    private = (ROOT / "local").resolve()
    for path in [args.output_dir, args.dmg]:
        if path and args.game_root and not path.resolve().is_relative_to(private):
            parser.error("bundles containing game data and their DMGs must stay under ignored local/")
    if args.game_root:
        args.game_root = installation(args.game_root)
        if args.game_root is None:
            parser.error("select a complete Windows GRID folder or Feral GRID.app")
        if not args.output_dir:
            parser.error("--game-root requires --output-dir under ignored local/")
    if args.dmg and args.dmg.exists():
        parser.error("DMG already exists; choose a new output path")
    if args.binary:
        binary = args.binary.resolve()
        release = binary.parent
    else:
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=source_root))
        release = Path(metadata["target_directory"]) / "release"
        binary = release / "grid-app"
        if not args.no_build:
            command = ["cargo", "build", "--release", "--locked", "-p", "grid-app", "--bin", "grid-app"]
            build_directory = metadata.get("build_directory", metadata["target_directory"])
            if any(char.isspace() for char in build_directory):
                # SDL's generated pkg-config flags truncate library paths at whitespace.
                with tempfile.TemporaryDirectory(prefix="drig-cargo-", dir="/private/tmp") as build:
                    env = dict(os.environ, CARGO_BUILD_BUILD_DIR=build)
                    subprocess.run(command, env=env, cwd=source_root, check=True)
            else:
                subprocess.run(command, cwd=source_root, check=True)
    if not binary.is_file():
        parser.error(f"native release binary missing: {binary}; unset CARGO_BUILD_TARGET/build.target")
    subprocess.run(["lipo", str(binary), "-verify_arch", platform.machine()], check=True)
    bundle = (args.output_dir.resolve() if args.output_dir else release) / "DRIG.app"
    if args.game_root and bundle.exists():
        parser.error("private bundle already exists; use a fresh output directory")
    if not args.game_root and (bundle / "Contents/Resources/Grid").exists():
        parser.error("existing bundle contains private game data; use a fresh output directory")
    if args.game_root and (args.game_root / MAC_IMAGE).is_file():
        # A release tag from before Mac data support must not produce an unusable DMG.
        subprocess.run([str(binary), "--check-game-copy", str(args.game_root)], check=True)
    contents = bundle / "Contents"
    macos = contents / "MacOS"
    macos.mkdir(parents=True, exist_ok=True)
    (contents / "Resources").mkdir(exist_ok=True)
    if args.game_root:
        # APFS clone-on-write avoids a second physical copy of the 10 GB install.
        game = contents / "Resources/Grid"
        copy_game(args.game_root, game)
        # Archive extraction often creates owner-only directories. The app
        # must also be readable after an administrator copies it to Applications.
        for path in [game, *game.rglob("*")]:
            if not path.is_symlink():
                path.chmod(0o755 if path.is_dir() else 0o644)
    shutil.copy2(binary, macos / "grid-app")
    launcher = macos / "DRIG"
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source_root, text=True).strip()
    # The bundle version is the workspace version ([workspace.package] in Cargo.toml).
    version = re.search(r'^version = "([^"]+)"', (source_root / "Cargo.toml").read_text(encoding="utf-8"), re.M).group(1)
    launcher.write_text(LAUNCHER, encoding="utf-8")
    launcher.chmod(0o755)
    icon = ROOT / "crates/grid-app/assets/macos/DRIG.icns"
    if icon.is_file():
        shutil.copy2(icon, contents / "Resources/DRIG.icns")
    shutil.copy2(source_root / "LICENSE", contents / "Resources/LICENSE.txt")
    third_party_licenses = source_root / "LICENSES"
    if third_party_licenses.is_dir():
        shutil.copytree(third_party_licenses, contents / "Resources/LICENSES", dirs_exist_ok=True)
    shutil.copy2(source_root / "crates/grid-app/assets/fonts/FiraMono-LICENSE",
                 contents / "Resources/FiraMono-LICENSE.txt")
    with (contents / "Info.plist").open("wb") as out:
        plistlib.dump({
            "CFBundleExecutable": "DRIG",
            "CFBundleIdentifier": "org.reassembly.drig",
            "CFBundleName": "DRIG",
            "CFBundleDisplayName": "DRIG",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": version,
            "CFBundleVersion": version,
            "LSApplicationCategoryType": "public.app-category.games",
            "GCSupportsGameMode": True,  # macOS 14 and 15
            "LSSupportsGameMode": True,  # macOS 26 and later
            **({"CFBundleIconFile": "DRIG.icns"} if icon.is_file() else {}),
            "NSHighResolutionCapable": True,
        }, out)
    (contents / "Resources/build.json").write_text(json.dumps({
        "source_revision": revision, "architecture": platform.machine(),
        "bundled_game_data": bool(args.game_root),
    }, indent=2) + "\n", encoding="utf-8")
    # Local ad-hoc signing needs no Apple account. This is not notarization.
    subprocess.run(["codesign", "--force", "--sign", "-", str(bundle)], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", str(bundle)], check=True)
    print(f"Created {bundle}")
    print("PRIVATE: includes your purchased game data." if args.game_root else "No original game files included.")
    if args.dmg:
        create_dmg(bundle, args.dmg)


if __name__ == "__main__":
    main()
