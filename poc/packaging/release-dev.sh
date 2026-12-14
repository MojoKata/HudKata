#!/bin/sh
# release-dev.sh COMMIT DIR: master's HudKata as the draft pre-release `dev`, for the final look on a
# Mac (DEVELOP.md). CI's `dev` job runs it on each push to master once the proof of concept's job has
# passed, with DIR holding HudKata-<short commit>-arm64.dmg and its .sha256, no more and no fewer. It
# deletes every `dev` draft an earlier push made, then makes it again at COMMIT with the two files and
# notes on opening the app. A draft makes no tag, and only people with write access see it.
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
have=$(cd "$DIR" && ls | sort | tr '\n' ' ')
want=$(printf '%s\n' "$DMG" "$DMG.sha256" | sort | tr '\n' ' ')
[ "$have" = "$want" ] || die "$DIR holds: $have; the dev files are: $want"
(cd "$DIR" && sha256sum -c --quiet "$DMG.sha256") >&2 || die "$DMG doesn't match its .sha256"
NOTES=$(mktemp "${TMPDIR:-/tmp}/notes.XXXXXX")
trap 'rm -f "$NOTES"' EXIT INT TERM
cat > "$NOTES" <<NOTES
HudKata, the macOS proof of concept, at [\`$SHORT\`](https://github.com/$REPO/commit/$COMMIT), for the final look on a Mac with Apple silicon and macOS 14 or newer (\`DEVELOP.md\`).

**Signed for development only, and never published.** Each merge to master replaces this draft; only people with write access to the repository see it, and it makes no tag.

1. Open \`$DMG\` and drag **HudKata** to **Applications** (its window says how, and its **Fix Mac won't open.txt** says the rest).
2. Open HudKata. macOS stops it the first time: System Settings › Privacy & Security › **Open Anyway**.
3. HudKata asks for **Accessibility** and **Screen & System Audio Recording**: turn HudKata on under both, then open it again. It is signed with the development certificate "HudKata Dev (CI)", so the permissions last from build to build. If HudKata is listed and checked but still asks, clear them once: \`tccutil reset Accessibility com.mojokata.hudkata\` and \`tccutil reset ScreenCapture com.mojokata.hudkata\`. (The proof of concept's old HudPoC entries can go: the − button in both lists.)
4. HudKata's mark in the menu bar says how: focus a window, then **Cmd, Cmd** (tap Cmd twice) and **H** to make it a HUD; **Cmd, Cmd** and its number slide it out or back in; a click on the HUD window in the bottom-right corner is the same as **Cmd, Cmd**. **Quit HudKata** brings the windows back first.

\`shasum -a 256 -c $DMG.sha256\` checks the download.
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
    --title "HudKata $SHORT (development signature)" --notes-file "$NOTES" "$DIR/$DMG" "$DIR/$DMG.sha256"
say "the $TAG draft on $REPO holds HudKata at $SHORT"
