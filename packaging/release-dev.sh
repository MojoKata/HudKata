#!/bin/sh
# release-dev.sh COMMIT DIR: master's HudKata as the draft pre-release `dev` (DEVELOP.md). CI's `dev`
# job runs it on a push to master that changes the Rust app, once every other job has passed, with
# DIR holding HudKata-<short commit>-arm64.dmg, HudKata-<short commit>-x86_64.dmg,
# HudKata-<short commit>-x86_64.AppImage and their .sha256s, no more and no fewer. It deletes every
# `dev` draft an earlier push made, then makes it again at COMMIT with the six files and notes on
# opening the app, on a Mac and on Linux. A draft makes no tag, and only people with write access see it. HudKata-POC's
# draft, `poc`, is poc/packaging/release-poc.sh's.
#
# Needs gh, with GH_TOKEN allowed to write the repository's contents, and GITHUB_REPOSITORY (CI's).
# It refuses, touching nothing, when a release named `dev` isn't a draft: someone published it by
# hand, and only a person deletes a published release.
set -eu
[ $# = 2 ] || { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }
COMMIT=$1 DIR=$2 TAG=dev
REPO=${GITHUB_REPOSITORY:?GITHUB_REPOSITORY names the repository}
say() { printf '%s\n' "$*" >&2; }
die() { say "release-dev.sh: $*"; exit 1; }
case $COMMIT in *[!0-9a-f]*) die "$COMMIT isn't a commit's full SHA" ;; esac
[ ${#COMMIT} = 40 ] || die "$COMMIT isn't a commit's full SHA"
SHORT=$(printf '%.7s' "$COMMIT")
DMG="HudKata-$SHORT-arm64.dmg"
INTEL="HudKata-$SHORT-x86_64.dmg"
IMAGE="HudKata-$SHORT-x86_64.AppImage"
have=$(cd "$DIR" && ls | sort | tr '\n' ' ')
want=$(printf '%s\n' "$DMG" "$DMG.sha256" "$INTEL" "$INTEL.sha256" "$IMAGE" "$IMAGE.sha256" | sort | tr '\n' ' ')
[ "$have" = "$want" ] || die "$DIR holds: $have; the $TAG files are: $want"
for f in "$DMG" "$INTEL" "$IMAGE"; do
    (cd "$DIR" && sha256sum -c --quiet "$f.sha256") >&2 || die "$f doesn't match its .sha256"
done
NOTES=$(mktemp "${TMPDIR:-/tmp}/notes.XXXXXX")
trap 'rm -f "$NOTES"' EXIT INT TERM
cat > "$NOTES" <<NOTES
HudKata at [\`$SHORT\`](https://github.com/$REPO/commit/$COMMIT): on a Mac with macOS 26, \`$DMG\` for Apple silicon and \`$INTEL\` for Intel; and on Linux (x86_64) in an X11 session, Ubuntu 22.04 with KDE Plasma first (\`DEVELOP.md\`).

**On a Mac:**

**Signed for development only, and never published.** Each merge to master that changes the app replaces this draft; only people with write access to the repository see it, and it makes no tag.

1. If HudKata-POC (or an older HudKata, the proof of concept) runs, quit it from its menu bar item first: they take the same keys.
2. Open your Mac's \`.dmg\` and drag **HudKata** to **Applications**, replacing the one there (its window says how, and its **Fix Mac won't open.txt** says the rest).
3. Allow it once, as it isn't notarized: in Terminal, \`xattr -dr com.apple.quarantine "/Applications/HudKata.app"\`, or open it and then System Settings › Privacy & Security › **Open Anyway**. Each new build needs this once again.
4. HudKata asks for **Accessibility** and **Screen & System Audio Recording** if it hasn't them: turn HudKata on under both, then open it again. It is signed with the development certificate "HudKata Dev (CI)", so the permissions last from build to build. If it is listed and checked but still asks, clear them once: \`tccutil reset Accessibility com.mojokata.hudkata\` and \`tccutil reset ScreenCapture com.mojokata.hudkata\`.
5. Its first start takes over HudKata Next's HUDs, keeping the proof of concept's as \`huds.poc.json\` in \`~/Library/Application Support/HudKata/\`. HudKata Next.app can then go.

\`shasum -a 256 -c $DMG.sha256\` (or \`$INTEL.sha256\`) checks the download.

**On Linux (X11):**

1. \`sha256sum -c $IMAGE.sha256\` checks the download.
2. \`chmod +x $IMAGE\`, then run it. If it won't start for want of FUSE, \`APPIMAGE_EXTRACT_AND_RUN=1 ./$IMAGE\` runs it without.
3. The prefix is **Ctrl, Ctrl**; HudKata's icon is in the system tray, and Settings… in its menu sets the rest, starting at login among them.
NOTES
found=$(gh api "repos/$REPO/releases" --paginate --jq ".[] | select(.tag_name == \"$TAG\") | \"\(.id) \(.draft)\"") ||
    die "the releases of $REPO couldn't be read"
! printf '%s\n' "$found" | grep -q ' false$' ||
    die "$REPO has a published release $TAG: delete it by hand (and its tag), then run this job again; nothing was changed"
for id in $(printf '%s\n' "$found" | cut -d' ' -f1); do
    gh api -X DELETE "repos/$REPO/releases/$id" >/dev/null
    say "deleted the old $TAG draft ($id)"
done
gh release create "$TAG" --repo "$REPO" --draft --prerelease --target "$COMMIT" \
    --title "HudKata $SHORT (development signature)" --notes-file "$NOTES" "$DIR/$DMG" "$DIR/$DMG.sha256" \
    "$DIR/$INTEL" "$DIR/$INTEL.sha256" "$DIR/$IMAGE" "$DIR/$IMAGE.sha256"
say "the $TAG draft on $REPO holds HudKata at $SHORT"
