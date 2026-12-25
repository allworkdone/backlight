#!/bin/zsh
# Builds build/Backlight.app. Pass "debug" for a build that can simulate a controller.
set -euo pipefail
cd "${0:A:h}/.."
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH" MACOSX_DEPLOYMENT_TARGET=26.0
kind="${1:-release}"
out="build/Backlight.app"
[[ $kind == debug ]] && out="build/debug/Backlight.app"

(cd engine && cargo build --release -q)
(cd app && swift build -q -c "$kind" --product Backlight)

rm -rf "$out"
mkdir -p "$out/Contents/MacOS" "$out/Contents/Resources"
cp "app/.build/$kind/Backlight" "$out/Contents/MacOS/"
# Symbols are more than half of the file, and only a debugger needs them.
[[ $kind == debug ]] || strip -ruT "$out/Contents/MacOS/Backlight"
cp app/Resources/Info.plist "$out/Contents/"
cp THIRD_PARTY.md "$out/Contents/Resources/"
[[ -f app/Resources/AppIcon.icns ]] && cp app/Resources/AppIcon.icns "$out/Contents/Resources/"

# The same identity every time, so macOS remembers the screen recording permission.
identity="${BACKLIGHT_IDENTITY:-$(security find-identity -v -p codesigning | awk '/Apple Development/ {print $2; exit}')}"
codesign --force --options runtime --sign "${identity:--}" "$out"
codesign --verify --strict "$out"
echo "$PWD/$out"
