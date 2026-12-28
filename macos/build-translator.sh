#!/bin/bash
# Usage: bash macos/build-translator.sh <release/Translator>
# Optionally set SNAPINK_LLAMA_SOURCE_ZIP to a local copy of the pinned archive.
set -euo pipefail
[[ "$(uname -s)" == Darwin && "$(uname -m)" == arm64 ]] || { echo "Use an Apple silicon Mac in native mode."; exit 1; }
command -v cmake >/dev/null || { echo "Install CMake 3.20 or newer to build the translator."; exit 1; }
source_dir="$(cd "$(dirname "$0")" && pwd)"
dest="${1:?Missing translator output directory}"
mkdir -p "$dest"
build="$dest/../snapink-translator-build"
cmake -S "$source_dir" -B "$build" -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0
cmake --build "$build" --config Release --target SnapInkTranslate --parallel "${CMAKE_BUILD_PARALLEL_LEVEL:-3}"
cmake --install "$build" --config Release --prefix "$dest" --component Translator

worker="$dest/SnapInkTranslate"
test -s "$dest/LICENSE-llama.cpp.txt"
test -s "$dest/LICENSE-Hy-MT2.txt"
test "$(lipo -archs "$worker")" = arm64
minimum=$(otool -l "$worker" | awk '$1=="minos"{print $2}')
[[ "$minimum" == 13.0 || "$minimum" == 13.0.0 ]] || { echo "Unexpected helper deployment target $minimum"; exit 1; }
otool -L "$worker" | awk 'NR>1 && $1 !~ /^\/(usr\/lib|System\/Library)\// {print "Unexpected dependency", $1; exit 1}'
# An absent model argument must exit promptly with the helper's usage error.
status=0
"$worker" </dev/null || status=$?
test "$status" -eq 1
