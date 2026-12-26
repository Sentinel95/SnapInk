#!/bin/bash
# Run from a logged-in macOS desktop with Xcode Command Line Tools and Rust.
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
    -framework AppKit -framework Vision -framework UniformTypeIdentifiers -framework Carbon -framework CoreGraphics -o "$work/NativeTests"
"$work/NativeTests"
cargo test --release --locked -- --test-threads=1
if [[ "${GITHUB_ACTIONS:-}" == true && "${SNAPINK_TEST_PASTEBOARD:-}" == 1 ]]; then
    cargo test --release --locked mac_copy_pasteboard_after_ocr_selection -- --ignored --test-threads=1
fi

echo "Native and Rust tests passed. Building the release."
cargo build --release --locked --bin SnapInk
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$work/SnapInk.iconset"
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
hdiutil create -volname SnapInk -format UDZO -fs HFS+ -srcfolder "$stage" "$work/SnapInk.dmg"
hdiutil verify "$work/SnapInk.dmg"
mkdir "$work/mounted"
hdiutil attach -readonly -nobrowse -mountpoint "$work/mounted" "$work/SnapInk.dmg"
trap 'hdiutil detach "$work/mounted" || true' EXIT
codesign --verify --deep --strict "$work/mounted/SnapInk.app"
cmp "$exe" "$work/mounted/SnapInk.app/Contents/MacOS/SnapInk"
hdiutil detach "$work/mounted"
trap - EXIT
mv "$work/SnapInk.dmg" "$dmg"
shasum -a 256 "$dmg"
echo "Verified $dmg"
