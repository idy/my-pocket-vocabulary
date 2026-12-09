#!/bin/sh
# scripts/package.sh [TARGET...]: builds My Pocket Vocabulary for each TARGET
# (aarch64-unknown-linux-gnu by default) and writes
# dist/<id>-<version>-<target>-<tier>.gzl, with each assembled app folder
# beside it in dist/wordbook-<target>.
#
# Supported targets:
#   aarch64-unknown-linux-gnu  Gizlet OS (lite); needs zig + GIZLET_RAYLIB_LIB
#   x86_64-pc-windows-msvc     Windows x64 (full); run on Windows with MSVC/CMake/LLVM
#   aarch64-apple-darwin       macOS Apple silicon (full); run on macOS
#   x86_64-apple-darwin        macOS Intel (full); cross-compiled on macOS
#
# Needs Python 3.11+ (or uv, or PYTHON naming one).
#
# Adapted from Overeaten (https://github.com/gizlet/overeaten), MIT License.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

if [ $# -eq 0 ]; then
    set -- aarch64-unknown-linux-gnu
fi

if [ -n "${PYTHON:-}" ]; then
    python=$PYTHON
elif python3 -c 'import tomllib' 2>/dev/null; then
    python=python3
elif command -v python >/dev/null 2>&1 && python -c 'import tomllib' 2>/dev/null; then
    python=python
elif command -v uv >/dev/null 2>&1; then
    python="uv run --no-project --python 3.12 python"
else
    echo "packaging needs Python 3.11 or newer; set PYTHON" >&2
    exit 1
fi

version=$($python -c 'import tomllib; print(tomllib.load(open("gizlet.toml", "rb"))["version"])')
export GIZLET_APP_VERSION="$version"
host_os=$(uname -s)

package_one() {
    target=$1
    out=$root/dist/wordbook-$target
    binary=wordbook

    case "$target" in
        aarch64-unknown-linux-gnu)
            : "${GIZLET_RAYLIB_LIB:?set GIZLET_RAYLIB_LIB to the folder holding runtime 1 libraylib.so}"
            [ -f "$GIZLET_RAYLIB_LIB/libraylib.so" ] || { echo "no libraylib.so in $GIZLET_RAYLIB_LIB" >&2; exit 1; }
            # bindgen reads raylib.h for the device: give it zig's glibc headers.
            zig_lib=$(zig env | sed -n -e 's/.*\.lib_dir = "\(.*\)".*/\1/p' -e 's/.*"lib_dir": *"\([^"]*\)".*/\1/p')
            inc=$zig_lib/libc/include
            [ -d "$inc/generic-glibc" ] || { echo "zig's glibc headers are missing under $inc" >&2; exit 1; }
            export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="$root/scripts/zig-cc"
            export CC_aarch64_unknown_linux_gnu="$root/scripts/zig-cc"
            export AR_aarch64_unknown_linux_gnu="zig ar"
            export BINDGEN_EXTRA_CLANG_ARGS_aarch64_unknown_linux_gnu="-isystem $inc/aarch64-linux-gnu -isystem $inc/generic-glibc -isystem $inc/any-linux-any"
            cargo build --release --locked --target "$target" --features gizlet-os
            ;;
        x86_64-pc-windows-msvc)
            case "$host_os" in
                MINGW*|MSYS*|CYGWIN*|Windows_NT) ;;
                *)
                    echo "cannot build $target on $host_os: run on Windows with Visual Studio C++ tools, CMake, and LLVM" >&2
                    exit 1
                    ;;
            esac
            binary=wordbook.exe
            cargo build --release --locked --target "$target"
            ;;
        aarch64-apple-darwin|x86_64-apple-darwin)
            if [ "$host_os" != "Darwin" ]; then
                echo "cannot build $target on $host_os: run on macOS" >&2
                exit 1
            fi
            cargo build --release --locked --target "$target"
            ;;
        *)
            echo "unsupported target: $target (supported: aarch64-unknown-linux-gnu, x86_64-pc-windows-msvc, aarch64-apple-darwin, x86_64-apple-darwin)" >&2
            exit 1
            ;;
    esac

    rm -rf "$out"
    mkdir -p "$out/bin" "$out/licenses"
    cp "target/$target/release/$binary" "$out/bin/$binary"
    cp LICENSE "$out/licenses/wordbook-MIT.txt"
    cp NOTICE.md ASSETS.md "$out/licenses/"
    cp licenses/*.txt "$out/licenses/"
    $python scripts/pack.py "$out" "$target"
}

for target in "$@"; do
    package_one "$target"
done
