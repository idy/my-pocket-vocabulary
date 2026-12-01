#!/bin/sh
# scripts/package.sh [TARGET]: builds My Pocket Vocabulary for aarch64
# Gizlet OS and writes dist/<id>-<version>-aarch64-unknown-linux-gnu-lite.gzl,
# with the app folder beside it in dist/wordbook.
#
# Needs Python 3.11+ (or uv, or PYTHON naming one), zig, the Rust target
# aarch64-unknown-linux-gnu and Gizlet runtime 1's libraylib.so: set
# GIZLET_RAYLIB_LIB to the folder holding it. gizlet/os builds it with
# `bazel build --config=r36s //runtime:raylib`.
#
# Adapted from Overeaten (https://github.com/gizlet/overeaten), MIT License.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
target=aarch64-unknown-linux-gnu
if [ $# -gt 0 ] && [ "$1" != "$target" ]; then
    echo "My Pocket Vocabulary is packaged for $target only: it plays through Gizlet runtime 1's GStreamer" >&2
    exit 1
fi
out=$root/dist/wordbook

: "${GIZLET_RAYLIB_LIB:?set GIZLET_RAYLIB_LIB to the folder holding runtime 1 libraylib.so}"
[ -f "$GIZLET_RAYLIB_LIB/libraylib.so" ] || { echo "no libraylib.so in $GIZLET_RAYLIB_LIB" >&2; exit 1; }

if [ -n "${PYTHON:-}" ]; then
    python=$PYTHON
elif python3 -c 'import tomllib' 2>/dev/null; then
    python=python3
elif command -v uv >/dev/null; then
    python="uv run --no-project --python 3.12 python"
else
    echo "packaging needs Python 3.11 or newer; set PYTHON" >&2
    exit 1
fi

# bindgen reads raylib.h for the device: give it zig's glibc headers.
zig_lib=$(zig env | sed -n -e 's/.*\.lib_dir = "\(.*\)".*/\1/p' -e 's/.*"lib_dir": *"\([^"]*\)".*/\1/p')
inc=$zig_lib/libc/include
[ -d "$inc/generic-glibc" ] || { echo "zig's glibc headers are missing under $inc" >&2; exit 1; }
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="$root/scripts/zig-cc"
export CC_aarch64_unknown_linux_gnu="$root/scripts/zig-cc"
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_unknown_linux_gnu="-isystem $inc/aarch64-linux-gnu -isystem $inc/generic-glibc -isystem $inc/any-linux-any"

cd "$root"
cargo build --release --locked --target "$target" --features gizlet-os

rm -rf "$out"
mkdir -p "$out/bin" "$out/assets" "$out/licenses"
cp "target/$target/release/wordbook" "$out/bin/wordbook"
cp -R assets/fonts assets/badges assets/library "$out/assets/"
cp LICENSE "$out/licenses/wordbook-MIT.txt"
cp NOTICE.md ASSETS.md "$out/licenses/"
cp assets/fonts/Inter-OFL.txt assets/fonts/SpaceGrotesk-OFL.txt assets/fonts/DroidSansFallback-LICENSE.txt "$out/licenses/"
cp assets/badges/LICENSE-GRAPHICS.txt "$out/licenses/twemoji-CC-BY-4.0.txt"
$python scripts/pack.py "$out" "$target"
