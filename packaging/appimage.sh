#!/bin/sh
# appimage.sh COMMIT OUT: HudKata for Linux (x86_64) as an AppImage, from the release build
# (cargo build --release --package hudkata-app; BIN names another), in
# OUT/HudKata-<short commit>-x86_64.AppImage, and its .sha256 beside it (DEVELOP.md; the owner, Dec 21).
# Run from the repository's top folder on Linux, with PACK_PYTHON a Python that has Pillow (the
# workflow's pinned one) to draw the icon (dmg_art.py, the Mac's own).
#
# The AppImage holds the program, its .desktop entry and its icon, and nothing else: its code is
# Rust throughout, and what it loads from the system (glibc; for the Settings window, OpenGL, EGL,
# xkbcommon, Xcursor, Xrandr and Xi) every KDE desktop has. Built on Ubuntu 22.04, it runs on that
# glibc (2.35) or newer. appimagetool and the AppImage runtime are downloaded at pinned releases and
# checked against their SHA-256s, and run without FUSE (APPIMAGE_EXTRACT_AND_RUN).
set -eu
[ $# = 2 ] || { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }
COMMIT=$1 OUT=$2
BIN=${BIN:-target/release/hudkata}
PY=${PACK_PYTHON:-python3}
TOOL_URL=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
TOOL_SHA=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
SHORT=$(printf '%.7s' "$COMMIT")
[ -x "$BIN" ] || { echo "appimage.sh: no program at $BIN: build it first" >&2; exit 1; }
WORK=$(mktemp -d "${TMPDIR:-/tmp}/hudkata-appimage.XXXXXX")
trap 'rm -rf "$WORK"' EXIT INT TERM
fetch() { # URL SHA FILE: downloaded, and refused unless it matches
    curl -fsSL --retry 3 -o "$3" "$1" || { echo "appimage.sh: $1 couldn't be downloaded" >&2; exit 1; }
    echo "$2  $3" | sha256sum -c --quiet - || { echo "appimage.sh: $1 isn't the release pinned" >&2; exit 1; }
}
fetch "$TOOL_URL" "$TOOL_SHA" "$WORK/appimagetool"
fetch "$RUNTIME_URL" "$RUNTIME_SHA" "$WORK/runtime"
chmod +x "$WORK/appimagetool"
APP="$WORK/HudKata.AppDir"
mkdir -p "$APP/usr/bin" "$APP/usr/share/applications" "$APP/usr/share/icons/hicolor/256x256/apps" "$OUT"
cp "$BIN" "$APP/usr/bin/hudkata"
ln -s usr/bin/hudkata "$APP/AppRun"
"$PY" packaging/dmg_art.py icon "$WORK/art" >/dev/null
cp "$WORK/art/HudKata.iconset/icon_256x256.png" "$APP/usr/share/icons/hicolor/256x256/apps/hudkata.png"
ln -s usr/share/icons/hicolor/256x256/apps/hudkata.png "$APP/hudkata.png"
cat > "$APP/usr/share/applications/hudkata.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=HudKata
Comment=Any window, slid in from a display's edge
Exec=hudkata
Icon=hudkata
Categories=Utility;
X-AppImage-Version=$SHORT
DESKTOP
ln -s usr/share/applications/hudkata.desktop "$APP/hudkata.desktop"
IMAGE="$OUT/HudKata-$SHORT-x86_64.AppImage"
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$WORK/appimagetool" --no-appstream \
    --runtime-file "$WORK/runtime" "$APP" "$IMAGE" >&2
chmod +x "$IMAGE"
(cd "$OUT" && sha256sum "$(basename "$IMAGE")" > "$(basename "$IMAGE").sha256")
echo "$IMAGE"
