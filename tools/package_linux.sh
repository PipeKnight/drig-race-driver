#!/bin/bash
# Build the native Linux x86_64 player and package the code-only DRIG tarball and AppImage (docs/LINUX.md).
#
# Runs inside Linux from a clean source checkout on a Linux filesystem; on the build PC
# tools/package_linux.ps1 syncs a commit into WSL2 and runs this under the build lock.
#
#   tools/package_linux.sh --version 0.1.2 --out DIR --tools DIR [--no-build] [--allow-dirty]
#                          [--cargo-args "ARGS"]
#
# --tools DIR caches the pinned appimagetool and AppImage runtime (downloaded from their official
# GitHub releases when missing; every use checks the SHA-256 below). Writes into --out:
#   DRIG-vVERSION-linux-x86_64.tar.gz   folder with drig, LICENSE, LICENSES/, README.txt, build.json,
#                                       recomplauncher.json (docs/RECOMPLAUNCHER.md)
#   DRIG-vVERSION-x86_64.AppImage       the same files in an AppImage (type 2, squashfs); its
#                                       recomplauncher.json sits at the AppDir root
#   SHA256SUMS.txt                      lines for both, replacing older lines of the same names
# No game files are included. Ends with one VERDICT line.
set -euo pipefail

APPIMAGETOOL_VERSION=1.9.1
APPIMAGETOOL_URL=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
RUNTIME_VERSION=20251108
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

# Player build by default (row 132): without the dev-tools feature, as tools/package_desktop.ps1.
version=""; out=""; tools=""; build=1; allow_dirty=0; cargo_args="--no-default-features --features names"
while [ $# -gt 0 ]; do
    case "$1" in
        --version) version=$2; shift 2 ;;
        --out) out=$2; shift 2 ;;
        --tools) tools=$2; shift 2 ;;
        --no-build) build=0; shift ;;
        --allow-dirty) allow_dirty=1; shift ;;
        --cargo-args) cargo_args=$2; shift 2 ;;
        *) echo "package_linux: unknown argument $1" >&2; exit 2 ;;
    esac
done
[ -n "$version" ] && [ -n "$out" ] && [ -n "$tools" ] || {
    echo "usage: package_linux.sh --version V --out DIR --tools DIR [--no-build] [--allow-dirty] [--cargo-args ARGS]" >&2
    exit 2
}
[ "$(uname -s)-$(uname -m)" = "Linux-x86_64" ] || { echo "VERDICT fail: needs Linux x86_64" >&2; exit 2; }

if ! command -v cargo >/dev/null && [ -f "$HOME/.cargo/env" ]; then
    . "$HOME/.cargo/env"
fi
for tool in cargo rustc git curl file readelf python3 sha256sum ldconfig; do
    command -v "$tool" >/dev/null || { echo "VERDICT fail: $tool not found" >&2; exit 2; }
done

repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo"
if [ "$allow_dirty" = 0 ] && [ -n "$(git status --porcelain --untracked-files=no)" ]; then
    echo "VERDICT fail: source checkout has local changes (use --allow-dirty for a test package)" >&2
    exit 3
fi
revision=$(git rev-parse HEAD)
dirty=$([ -n "$(git status --porcelain --untracked-files=no)" ] && echo true || echo false)
epoch=$(git log -1 --format=%ct)
export SOURCE_DATE_EPOCH=$epoch

# Pinned tools, verified on every use.
fetch() { # url sha256 path
    if [ ! -f "$3" ]; then
        mkdir -p "$(dirname "$3")"
        curl -fsSL --retry 3 -o "$3.part" "$1"
        mv "$3.part" "$3"
    fi
    echo "$2  $3" | sha256sum -c --quiet - || { echo "VERDICT fail: hash mismatch $3" >&2; exit 4; }
}
appimagetool="$tools/appimagetool-$APPIMAGETOOL_VERSION-x86_64.AppImage"
runtime="$tools/runtime-x86_64-$RUNTIME_VERSION"
fetch "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA256" "$appimagetool"
fetch "$RUNTIME_URL" "$RUNTIME_SHA256" "$runtime"
# A tool cache on a Windows drive may lose the executable bit; run a private copy.
work=$(mktemp -d "${TMPDIR:-/tmp}/drig-package.XXXXXX")
trap 'rm -rf "$work"' EXIT
cp "$appimagetool" "$work/appimagetool"
chmod +x "$work/appimagetool"

if [ "$build" = 1 ]; then
    # The `--version` line: DRIG <ver> (revision <12 hex>[-dirty]), as tools/package_desktop.ps1.
    GRID_BUILD_REVISION="${revision:0:12}$([ "$dirty" = true ] && echo -dirty || true)"
    export GRID_BUILD_REVISION
    # shellcheck disable=SC2086
    cargo build --release --locked -p grid-app --bin grid-app $cargo_args
fi
target_dir=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
binary="$target_dir/release/grid-app"
file -b "$binary" | grep -q "ELF 64-bit LSB pie executable, x86-64" || {
    echo "VERDICT fail: $binary is not an x86-64 ELF executable" >&2; exit 5; }
# Required glibc: the newest version needed without the WEAK flag (std references
# pidfd_spawnp@GLIBC_2.39 weakly and falls back when the loader lacks it).
required_glibc() {
    readelf -V "$@" | awk '/Name: GLIBC_/ && /Flags: none/ {print $3}' | sort -V | tail -1
}
glibc=$(required_glibc "$binary")

name="DRIG-v$version-linux-x86_64"
# AppImage catalog convention: no "linux" in the name (docs/UPDATES.md section 2).
appimage_name="DRIG-v$version-x86_64.AppImage"
stage="$work/$name"
mkdir -p "$stage"
install -m 755 "$binary" "$stage/drig"
install -m 644 LICENSE "$stage/LICENSE"
# RecompLauncher reads its manifest from the top of the tarball's folder and from the
# AppImage's root (docs/RECOMPLAUNCHER.md).
install -m 644 recomplauncher.json "$stage/recomplauncher.json"
cp -r LICENSES "$stage/LICENSES"
install -m 644 crates/grid-app/assets/fonts/FiraMono-LICENSE "$stage/LICENSES/FiraMono-OFL-1.1.txt"
cat > "$stage/build.json" <<EOF
{
  "version": "$version",
  "source_revision": "$revision",
  "source_dirty": $dirty,
  "target": "x86_64-unknown-linux-gnu",
  "rustc": "$(rustc -V)",
  "min_glibc": "${glibc#GLIBC_}",
  "bundled_game_data": false
}
EOF
cat > "$stage/README.txt" <<EOF
DRIG $version for Linux x86_64 (source $revision)

DRIG is an independent open-source engine for Race Driver: GRID (2008). It contains no game
files: it reads them from your own purchased Windows installation of GRID.

Start:      ./drig            (or the .AppImage; chmod +x it first)
Help:       ./drig --help
Game files: found in the Steam libraries (~/.steam/steam, ~/.local/share/Steam and the Flatpak
            Steam, plus every library in steamapps/libraryfolders.vdf), or pass
            --game-root /path/to/Grid (the folder with grid.exe and cars/).
            File names are matched ignoring case, so a copy from Windows works as it is.
Data:       settings, records, replays and logs stay next to the program (portable); the
            AppImage keeps them next to the .AppImage file. --data-dir DIR overrides this.

Needs:      x86_64, glibc ${glibc#GLIBC_} or newer, a Vulkan driver (Mesa or the GPU vendor's),
            X11 or Wayland, ALSA (PulseAudio and PipeWire provide it). The AppImage needs
            FUSE 2 (libfuse2) or: ./$appimage_name --appimage-extract-and-run

License: GPL-3.0-or-later (LICENSE); third-party notices in LICENSES/.
Source: https://github.com/PipeKnight/drig-race-driver
EOF

mkdir -p "$out"
out=$(cd "$out" && pwd)
tarball="$out/$name.tar.gz"
appimage="$out/$appimage_name"
rm -f "$tarball" "$appimage"
find "$stage" -exec touch -h -d "@$epoch" {} +
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$epoch" -C "$work" -cf - "$name" \
    | gzip -n -9 > "$tarball"

# AppImage: the same files under usr/, a desktop entry and the icon at the AppDir root.
appdir="$work/AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/lib" "$appdir/usr/share/doc/drig"
install -m 755 "$stage/drig" "$appdir/usr/bin/drig"
cp -r "$stage/LICENSE" "$stage/LICENSES" "$stage/README.txt" "$stage/build.json" "$appdir/usr/share/doc/drig/"
install -m 644 crates/grid-app/assets/macos/DRIG.png "$appdir/drig.png"
install -m 644 "$stage/recomplauncher.json" "$appdir/recomplauncher.json"
# winit opens XKB at runtime, so ldd on the player alone cannot find it.
# Include the matching XKB libraries and their XCB extension, but leave the
# host display server, C library, and graphics drivers to the host distro.
libraries=$(ldconfig -p)
for pair in libxkbcommon.so.0:libxkbcommon0 libxkbcommon-x11.so.0:libxkbcommon-x11-0 libxcb-xkb.so.1:libxcb-xkb1; do
    soname=${pair%:*}
    package=${pair#*:}
    library=$(awk -v name="$soname" '$1 == name && /x86-64/ && !found {print $NF; found = 1}' <<< "$libraries")
    copyright="/usr/share/doc/$package/copyright"
    if [ ! -r "$library" ] || [ ! -r "$copyright" ]; then
        echo "VERDICT fail: install $package and its copyright file (docs/LINUX.md)" >&2
        exit 5
    fi
    install -m 755 "$library" "$appdir/usr/lib/$soname"
    install -m 644 "$copyright" "$appdir/usr/share/doc/drig/LICENSES/$package.txt"
done
appimage_glibc=$(required_glibc "$binary" "$appdir"/usr/lib/*.so.*)
if [ "$(printf '%s\n' "$appimage_glibc" GLIBC_2.35 | sort -V | tail -1)" != GLIBC_2.35 ]; then
    echo "VERDICT fail: AppImage requires $appimage_glibc; use the Ubuntu 22.04 build environment (docs/LINUX.md)" >&2
    exit 5
fi
sed -i "s/\"min_glibc\": \"${glibc#GLIBC_}\"/\"min_glibc\": \"${appimage_glibc#GLIBC_}\"/" \
    "$appdir/usr/share/doc/drig/build.json"
cat > "$appdir/drig.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=DRIG
Comment=Open-source engine for Race Driver: GRID (2008)
Exec=drig
Icon=drig
Categories=Game;
Terminal=false
X-AppImage-Version=$version
EOF
# The runtime sets APPIMAGE to the .AppImage file; the engine keeps its portable
# data folder next to that file (docs/LINUX.md "Data folder").
cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
export LD_LIBRARY_PATH="$here/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$here/usr/bin/drig" "$@"
EOF
chmod 755 "$appdir/AppRun"
find "$appdir" -exec touch -h -d "@$epoch" {} +
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$work/appimagetool" --no-appstream \
    --runtime-file "$runtime" "$appdir" "$appimage" > "$work/appimagetool.log" 2>&1 || {
    cat "$work/appimagetool.log" >&2; echo "VERDICT fail: appimagetool" >&2; exit 6; }

sums="$out/SHA256SUMS.txt"
touch "$sums"
awk -v tarball="$name.tar.gz" -v image="$appimage_name" '$2 != tarball && $2 != image' "$sums" > "$work/sums"
(cd "$out" && sha256sum "$name.tar.gz" "$appimage_name") >> "$work/sums"
sort -k2 "$work/sums" > "$sums"
if grep -qF "\"$appimage_name\"" recomplauncher.json; then launcher=ok; else launcher=stale; fi
echo "built $revision dirty=$dirty min_glibc=${glibc#GLIBC_} appimagetool=$APPIMAGETOOL_VERSION runtime=$RUNTIME_VERSION"
grep -F -e "$name.tar.gz" -e "$appimage_name" "$sums"
ls -l "$tarball" "$appimage" | awk '{print $5, $NF}'
echo "VERDICT pass out=$out recomplauncher=$launcher"
