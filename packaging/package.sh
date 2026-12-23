#!/bin/sh
# package.sh COMMIT OUT: the app from the release build (cargo build --release --package hudkata-app),
# signed, in OUT/<FILE>-<short commit>-<arch>.dmg (arm64 on Apple silicon, x86_64 on Intel: the Mac
# it's built on), and its .sha256 beside it. Run from the
# repository's top folder, on a Mac, with PACK_PYTHON a Python that has Pillow and dmgbuild (the
# workflow's pinned ones). The app is HudKata (DEVELOP.md): NAME and FILE below, and Info.plist's
# id and name.
#
# The .dmg opens to its own window (docs/mockups/dmg-window): the app, an arrow with "Drag" and
# Applications; under them "Fix Mac won't open.txt" and the license. dmg_art.py draws the icon and
# the window; iconutil and tiffutil make the .icns and the background's two sizes in one; the app's
# own --set-icon gives the text files their small icons; dmgbuild makes the .dmg (dmg_settings.py).
#
# (Inside the `if` below, the shell doesn't stop at a failure, so each step of sign_dev says its own.)
#
# Signed with the development certificate "HudKata Dev (CI)" when HUDPOC_SIGNING_P12 (the .p12,
# base64) and HUDPOC_SIGNING_PASSWORD are set (the repository's secrets, which a push to master's run
# has and a fork's pull request's doesn't), so the permissions a person grants it last from build to
# build (A2.7); ad hoc otherwise, or if signing with it fails. Development only: a release is signed
# with the owner's own identity.
set -eu
[ $# = 2 ] || { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }
COMMIT=$1 OUT=$2
NAME="HudKata" FILE=HudKata
SHORT=$(printf '%.7s' "$COMMIT")
WORK=$(mktemp -d "${TMPDIR:-/tmp}/hudkata.XXXXXX")
trap 'rm -rf "$WORK"' EXIT INT TERM
PY=${PACK_PYTHON:-python3}
ART="$WORK/art"
STAGE="$WORK/stage"
APP="$STAGE/$NAME.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$OUT"
# the icon and the window's pictures
"$PY" packaging/dmg_art.py icon "$ART"
iconutil -c icns "$ART/HudKata.iconset" -o "$ART/HudKata.icns"
"$PY" packaging/dmg_art.py window "$ART"
tiffutil -cathidpicheck "$ART/background.png" "$ART/background@2x.png" -out "$ART/background.tiff" >/dev/null
cp target/release/hudkata "$APP/Contents/MacOS/hudkata"
cp "$ART/HudKata.icns" "$APP/Contents/Resources/HudKata.icns"
sed "s/COMMIT/$SHORT/" packaging/Info.plist > "$APP/Contents/Info.plist"
sign_dev() {
    KC="$WORK/sign.keychain-db"
    KCPW=$(openssl rand -hex 16)
    security create-keychain -p "$KCPW" "$KC" || return 1
    security set-keychain-settings -lut 3600 "$KC"
    security unlock-keychain -p "$KCPW" "$KC"
    printf '%s' "$HUDPOC_SIGNING_P12" | base64 --decode > "$WORK/dev.p12"
    security import "$WORK/dev.p12" -k "$KC" -P "$HUDPOC_SIGNING_PASSWORD" -T /usr/bin/codesign >/dev/null || return 1
    rm -f "$WORK/dev.p12"
    security set-key-partition-list -S apple-tool:,apple: -s -k "$KCPW" "$KC" >/dev/null
    # shellcheck disable=SC2046 # the user's keychains, as security lists them
    security list-keychains -d user -s "$KC" $(security list-keychains -d user | tr -d '"')
    # by its SHA-1: a self-signed certificate isn't a trusted identity, so its name alone isn't found
    SHA1=$(security find-certificate -c "HudKata Dev (CI)" -Z "$KC" | sed -n 's/^SHA-1 hash: //p')
    [ -n "$SHA1" ] || return 1
    codesign --force --sign "$SHA1" --keychain "$KC" --timestamp=none "$APP" || return 1
    codesign --verify "$APP" || return 1
    codesign -dv "$APP" 2>&1 | grep -E '^(Authority|Signature|Identifier)' >&2 || true
}
if [ -n "${HUDPOC_SIGNING_P12:-}" ] && [ -n "${HUDPOC_SIGNING_PASSWORD:-}" ] && sign_dev; then
    echo "signed with HudKata Dev (CI)" >&2
else
    echo "signed ad hoc (no development certificate, or signing with it failed)" >&2
    codesign --force --sign - --timestamp=none "$APP"
fi
codesign --verify "$APP"
if [ -n "${KC:-}" ]; then security delete-keychain "$KC" 2>/dev/null || true; fi
# the help file and the license, with their small icons
cp packaging/fix-mac-wont-open.txt "$STAGE/Fix Mac won't open.txt"
cp LICENSE "$STAGE/LICENSE.txt"
for f in "$STAGE/Fix Mac won't open.txt" "$STAGE/LICENSE.txt"; do
    "$APP/Contents/MacOS/hudkata" --set-icon "$ART/text-icon.png" "$f" || echo "no icon for $f" >&2
done
ARCH=$(uname -m)
case $ARCH in arm64 | x86_64) ;; *) echo "package.sh: no app for $ARCH" >&2; exit 1 ;; esac
DMG="$OUT/$FILE-$SHORT-$ARCH.dmg"
rm -f "$DMG"
# dmgbuild's hdiutil step fails now and then on CI's Macs: three tries
tries=0
DMGBUILD="$(dirname "$PY")/dmgbuild"
[ -x "$DMGBUILD" ] || DMGBUILD=dmgbuild
until "$DMGBUILD" -s packaging/dmg_settings.py -D stage="$STAGE" -D app="$NAME.app" \
        -D icns="$ART/HudKata.icns" -D background="$ART/background.tiff" "$NAME" "$DMG"; do
    tries=$((tries + 1))
    [ "$tries" -lt 3 ] || { echo "package.sh: dmgbuild failed $tries times" >&2; exit 1; }
    sleep 5
done
(cd "$OUT" && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")
echo "$DMG"
