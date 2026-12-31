#!/bin/bash
# Start the built AppImage offline on clean Ubuntu 22.04 without GRID files or host XKB-X11 (docs/LINUX.md).
#
#   tools/appimage_smoke.sh RELEASE_DIR
#
# RELEASE_DIR holds exactly one DRIG-v*-x86_64.AppImage (tools/package_linux.sh). Builds a small
# ubuntu:22.04 image with Mesa Vulkan and Xvfb, then runs the AppImage with no network: `--version`
# must answer, the window must map on Xvfb, the Career host must attach with the "GRID was not found"
# setup screen, and the log must hold no panic or wgpu validation error. Used by the PR workflow
# (.github/workflows/appimage.yml) and the release workflow (release-packages.yml). Needs Docker.
# Ends with one VERDICT line.
set -euo pipefail

release=${1:?usage: tools/appimage_smoke.sh RELEASE_DIR}
release=$(cd "$release" && pwd)

docker build -q -t drig-appimage-smoke - <<'DOCKERFILE' >/dev/null
FROM ubuntu:22.04
RUN apt-get update -q && apt-get install -y --no-install-recommends \
    libasound2 libudev1 libvulkan1 mesa-vulkan-drivers libwayland-client0 \
    libxcursor1 libxi6 libxrandr2 x11-utils xvfb \
    && rm -rf /var/lib/apt/lists/*
DOCKERFILE

docker run --rm --init --network none -i -v "$release:/release:ro" \
    drig-appimage-smoke bash -se -o pipefail <<'SMOKE'
if ldconfig -p | grep 'libxkbcommon-x11.so.0'; then
    echo 'VERDICT fail: unexpected host libxkbcommon-x11' >&2
    exit 1
fi
shopt -s nullglob
image=(/release/DRIG-v*-x86_64.AppImage)
if [ "${#image[@]}" != 1 ]; then
    echo "VERDICT fail: expected one DRIG-v*-x86_64.AppImage, found ${#image[@]}" >&2
    exit 1
fi
timeout -k 5s 25s "${image[0]}" --appimage-extract-and-run --version | grep '^DRIG '
mkfifo /tmp/x-display
Xvfb -nolisten tcp -ac -screen 0 800x600x24 -displayfd 3 \
    3>/tmp/x-display >/tmp/xvfb.log 2>&1 &
xvfb=$!
trap 'kill "$xvfb" 2>/dev/null || true; cat /tmp/xvfb.log' EXIT
display=$(timeout 15s head -n1 /tmp/x-display)
test -n "$display"
# -displayfd prints the bare number; X11 needs the colon.
export DISPLAY=":$display"
timeout 8s xdpyinfo >/dev/null
timeout -k 5s 45s "${image[0]}" --appimage-extract-and-run \
    --data-dir /tmp/drig-data >/tmp/drig.log 2>&1 &
game=$!
trap 'kill "$game" "$xvfb" 2>/dev/null || true; cat /tmp/xvfb.log /tmp/drig.log' EXIT
sleep 20
kill -0 "$game"
timeout 8s xwininfo -name DRIG | grep 'Map State: IsViewable'
grep 'event=attach screen=Career' /tmp/drig.log
grep 'GRID was not found automatically' /tmp/drig.log
if grep -E 'panicked at|wgpu Validation Error|^shader_error ' /tmp/drig.log; then
    echo 'VERDICT fail: panic, validation error or shader error' >&2
    exit 1
fi
echo "VERDICT pass image=$(basename "${image[0]}")"
SMOKE
