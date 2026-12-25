#!/bin/zsh
# Packs build/Backlight.app (run build-app.sh first) into a disk image to share.
# Signed without a name by default: an Apple Development signature shows its
# owner's email address and is not trusted on other Macs anyway.
# With a Developer ID, set BACKLIGHT_DMG_IDENTITY, then notarize the image.
set -euo pipefail
cd "${0:A:h}/.."
version=$(plutil -extract CFBundleShortVersionString raw app/Resources/Info.plist)
dmg="build/Backlight-$version.dmg"
stage=$(mktemp -d); chmod 755 "$stage"
trap 'rm -rf "$stage"' EXIT

ditto build/Backlight.app "$stage/Backlight.app"
strip -S -x "$stage/Backlight.app/Contents/MacOS/Backlight" 2>/dev/null
identity="${BACKLIGHT_DMG_IDENTITY:--}"
stamp=(--timestamp)
[[ $identity == - ]] && stamp=(--timestamp=none)
codesign --force --options runtime $stamp --sign "$identity" "$stage/Backlight.app"
codesign --verify --strict "$stage/Backlight.app"
cp "app/Resources/Read me first.txt" "$stage/"
ln -s /Applications "$stage/Applications"
hdiutil create -quiet -ov -volname Backlight -srcfolder "$stage" -format UDZO "$dmg"
hdiutil verify -quiet "$dmg"
echo "$PWD/$dmg"
