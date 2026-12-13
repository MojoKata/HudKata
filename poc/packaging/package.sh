#!/bin/sh
# package.sh COMMIT OUT: HudPoC.app from the release build (swift build -c release --package-path poc),
# signed, in OUT/HudPoC-<short commit>-arm64.dmg with an Applications shortcut, and its .sha256 beside
# it. Run from the repository's top folder, on a Mac.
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
SHORT=$(printf '%.7s' "$COMMIT")
WORK=$(mktemp -d "${TMPDIR:-/tmp}/hudpoc.XXXXXX")
trap 'rm -rf "$WORK"' EXIT INT TERM
APP="$WORK/stage/HudPoC.app"
mkdir -p "$APP/Contents/MacOS" "$OUT"
cp poc/.build/release/HudPoC "$APP/Contents/MacOS/HudPoC"
sed "s/COMMIT/$SHORT/" poc/packaging/Info.plist > "$APP/Contents/Info.plist"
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
ln -s /Applications "$WORK/stage/Applications"
DMG="$OUT/HudPoC-$SHORT-arm64.dmg"
rm -f "$DMG"
hdiutil create -volname "HudPoC $SHORT" -srcfolder "$WORK/stage" -fs HFS+ -format UDZO "$DMG" >/dev/null
(cd "$OUT" && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")
echo "$DMG"
