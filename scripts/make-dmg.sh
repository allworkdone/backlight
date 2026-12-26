#!/bin/zsh
# Builds the app and packs it into a disk image to share.
# Signed without a name by default: an Apple Development signature shows its
# owner's email address and is not trusted on other Macs anyway.
# Needs uv, which fetches dmgbuild to lay out the window.
# With a Developer ID, set BACKLIGHT_DMG_IDENTITY, then notarize the image.
set -euo pipefail
cd "${0:A:h}/.."
version=$(plutil -extract CFBundleShortVersionString raw app/Resources/Info.plist)
dmg="build/Backlight-$version.dmg"
scripts/build-app.sh >/dev/null
stage=$(mktemp -d); chmod 755 "$stage"
trap 'rm -rf "$stage"' EXIT

ditto build/Backlight.app "$stage/Backlight.app"
identity="${BACKLIGHT_DMG_IDENTITY:--}"
stamp=(--timestamp)
[[ $identity == - ]] && stamp=(--timestamp=none)
codesign --force --options runtime $stamp --sign "$identity" "$stage/Backlight.app"
codesign --verify --strict "$stage/Backlight.app"
cp "dmg/Read me first.txt" "$stage/"
swift dmg/background.swift "$stage"
# A mounted older copy would take the volume name.
[[ -d /Volumes/Backlight ]] && hdiutil detach -quiet /Volumes/Backlight
uvx -q dmgbuild@1.6.7 -s dmg/settings.py -D stage="$stage" Backlight "$dmg" >/dev/null
hdiutil verify -quiet "$dmg"
mkdir "$stage/check"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$stage/check" "$dmg"
signed=0; codesign --verify --strict "$stage/check/Backlight.app" || signed=$?
hdiutil detach -quiet "$stage/check"
(( signed == 0 )) || { rm -f "$dmg"; exit 1; }
echo "$PWD/$dmg"
