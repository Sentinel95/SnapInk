#!/bin/bash
# Run from a logged-in macOS desktop with Xcode Command Line Tools CMake and Rust.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
[[ "$(uname -s)" == Darwin && "$(uname -m)" == arm64 ]] || { echo "Use an Apple silicon Mac in native mode."; exit 1; }
[[ "$(sw_vers -productVersion | cut -d. -f1)" -ge 13 ]] || { echo "macOS 13 or newer is required."; exit 1; }
command -v cargo >/dev/null || { echo "Install stable Rust from https://rustup.rs and retry."; exit 1; }
xcrun --find clang >/dev/null
target=aarch64-apple-darwin
rustc -vV
export CARGO_BUILD_TARGET="$target"
export MACOSX_DEPLOYMENT_TARGET=13.0
export CARGO_TARGET_DIR="$PWD/target"
mkdir -p target dist
work="$(mktemp -d "$PWD/target/snapink-mac.XXXXXXXX")"
stage="$work/stage"
app="$stage/SnapInk.app"
exe="$app/Contents/MacOS/SnapInk"
version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' macos/Info.plist)
dmg="$PWD/dist/SnapInk-v$version-macOS-arm64.dmg"
echo "Checking SnapInk $version on macOS $(sw_vers -productVersion) arm64"
plutil -lint macos/Info.plist
test "$(/usr/libexec/PlistBuddy -c 'Print :LSMinimumSystemVersion' macos/Info.plist)" = "13.0"
xcrun clang -fobjc-arc -fblocks -Werror=unguarded-availability-new -Werror=objc-method-access macos/Tests.m \
    -framework AppKit -framework Vision -framework UniformTypeIdentifiers -framework Carbon -framework CoreGraphics -framework CoreText -o "$work/NativeTests"
"$work/NativeTests"
translator="$CARGO_TARGET_DIR/$target/release/Translator"
bash macos/build-translator.sh "$translator"
# Collect all independent failures in one run, but never package a failing build.
cargo test --release --locked --bin SnapInk --no-run
tests_failed=0
cargo test --release --locked --bin SnapInk -- --test-threads=1 || tests_failed=1
if [[ "${GITHUB_ACTIONS:-}" == true && "${SNAPINK_TEST_PASTEBOARD:-}" == 1 ]]; then
    cargo test --release --locked --bin SnapInk mac_copy_pasteboard_after_ocr_selection -- --ignored --test-threads=1 \
        | tee "$work/pasteboard.log" || tests_failed=1
    grep -Fq "test result: ok. 1 passed;" "$work/pasteboard.log" || tests_failed=1
fi

# The disposable runner checks the actual CPU model. A normal local build
# never downloads a pack. Developers can opt in by providing a local path.
if [[ "${GITHUB_ACTIONS:-}" == true || -n "${SNAPINK_TEST_MODEL:-}" ]]; then
    (
        model="Hy-MT2-1.8B-Q4_K_M.gguf"
        staged="$translator/Language Packs/$model"
        mkdir -p "$translator/Language Packs"
        if [[ -n "${SNAPINK_TEST_MODEL:-}" ]]; then
            source_model="$SNAPINK_TEST_MODEL"
            [[ "$source_model" == /* ]] || { echo "Use an absolute model path"; exit 1; }
        else
            source_model="$work/$model"
            curl --fail --silent --show-error --location --retry 3 --max-time 180 \
                "https://huggingface.co/tencent/Hy-MT2-1.8B-GGUF/resolve/main/$model?download=true" -o "$source_model"
        fi
        echo "dc5f44fcf1fa496ee7ad725982c0c8c553a4de00259b53af84c4b89fb0c06699  $source_model" | shasum -a 256 -c -
        if [[ ! -e "$staged" && ! -L "$staged" ]]; then
            ln -s "$source_model" "$staged"
            trap 'unlink "$staged"' EXIT
        elif [[ ! "$staged" -ef "$source_model" ]]; then
            echo "A different model already exists at $staged"
            exit 1
        fi
        cargo test --release --locked --bin SnapInk -- --ignored --test-threads=1 --nocapture \
            offline::tests model_dashboard ocr_memory_cycle macbook_neo_model_roundtrip | tee "$work/model-tests.log"
        grep -Fq "test result: ok. 7 passed;" "$work/model-tests.log"
    )
fi

[[ "$tests_failed" == 0 ]] || { echo "Tests failed. Stopping before packaging."; exit 1; }
echo "Native and Rust tests passed. Building the release."
cargo build --release --locked --bin SnapInk
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/Helpers" "$work/SnapInk.iconset"
helper="$app/Contents/Helpers/SnapInkTranslate"
install -m 755 "$translator/SnapInkTranslate" "$helper"
cp "$translator/LICENSE-llama.cpp.txt" "$translator/LICENSE-Hy-MT2.txt" "$app/Contents/Resources/"
sed -n '/^Chinese to English dictionary/,/^Windows offline translator/{ /^Windows offline translator/!p; }' \
    models/THIRD-PARTY-NOTICES.txt > "$app/Contents/Resources/Dictionary-notices.txt"
grep -q 'CC BY-SA' "$app/Contents/Resources/Dictionary-notices.txt"
codesign --force --sign - --timestamp=none "$helper"
install -m 755 "$CARGO_TARGET_DIR/$target/release/SnapInk" "$exe"
cp macos/Info.plist "$app/Contents/"
xcrun clang -fobjc-arc macos/Icon.m -framework AppKit -framework CoreGraphics -o "$work/Icon"
"$work/Icon" "$work/SnapInk.iconset"
iconutil -c icns "$work/SnapInk.iconset" -o "$app/Contents/Resources/SnapInk.icns"
test "$(lipo -archs "$exe")" = arm64
minimum=$(otool -l "$exe" | awk '$1=="minos"{print $2}')
[[ "$minimum" == 13.0 || "$minimum" == 13.0.0 ]] || { echo "Unexpected deployment target $minimum"; exit 1; }
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict --verbose=2 "$app"
"$exe" >"$work/launch.log" 2>&1 &
pid=$!
sleep 4
if ! kill -0 "$pid" 2>/dev/null; then cat "$work/launch.log"; exit 1; fi
kill -TERM "$pid"
wait "$pid" || test "$?" -eq 143
ln -s /Applications "$stage/Applications"
cp macos/ReadMe.txt "$stage/"
hdiutil create -volname "SnapInk v$version" -format UDZO -fs HFS+ -srcfolder "$stage" "$work/SnapInk.dmg"
hdiutil verify "$work/SnapInk.dmg"
mkdir "$work/mounted"
hdiutil attach -readonly -nobrowse -mountpoint "$work/mounted" "$work/SnapInk.dmg"
trap 'hdiutil detach "$work/mounted" || true' EXIT
codesign --verify --deep --strict "$work/mounted/SnapInk.app"
cmp "$exe" "$work/mounted/SnapInk.app/Contents/MacOS/SnapInk"
cmp "$helper" "$work/mounted/SnapInk.app/Contents/Helpers/SnapInkTranslate"
test -z "$(find "$work/mounted/SnapInk.app" -iname '*.gguf' -print)"
hdiutil detach "$work/mounted"
trap - EXIT
mv "$work/SnapInk.dmg" "$dmg"
shasum -a 256 "$dmg"
echo "Verified $dmg"
