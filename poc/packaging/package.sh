#!/bin/sh
# package.sh COMMIT OUT: HudPoC.app from the release build (swift build -c release --package-path poc),
# signed ad hoc, in OUT/HudPoC-<short commit>-arm64.dmg with an Applications shortcut, and its .sha256
# beside it. Run from the repository's top folder, on a Mac.
set -eu
[ $# = 2 ] || { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }
COMMIT=$1 OUT=$2
SHORT=$(printf '%.7s' "$COMMIT")
WORK=$(mktemp -d "${TMPDIR:-/tmp}/hudpoc.XXXXXX")
trap 'rm -rf "$WORK"' EXIT INT TERM
APP="$WORK/stage/HudPoC.app"
mkdir -p "$APP/Contents/MacOS" "$OUT"
cp poc/.build/release/HudPoC "$APP/Contents/MacOS/HudPoC"
sed "s/COMMIT/$SHORT/" poc/packaging/Info.plist > "$APP/Contents/Info.plist"
codesign --force --sign - --timestamp=none "$APP"
codesign --verify --strict "$APP"
ln -s /Applications "$WORK/stage/Applications"
DMG="$OUT/HudPoC-$SHORT-arm64.dmg"
rm -f "$DMG"
hdiutil create -volname "HudPoC $SHORT" -srcfolder "$WORK/stage" -fs HFS+ -format UDZO "$DMG" >/dev/null
(cd "$OUT" && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")
echo "$DMG"
