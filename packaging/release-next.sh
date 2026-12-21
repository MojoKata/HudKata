#!/bin/sh
# release-next.sh COMMIT DIR: master's HudKata Next as the draft pre-release `next`, to install beside
# the proof of concept (DEVELOP.md, "HudKata Next"). CI's `next` job runs it on a push to master that
# changes the Rust app, once every other job has passed, with DIR holding
# HudKata-Next-<short commit>-arm64.dmg and its .sha256, no more and no fewer. It deletes every
# `next` draft an earlier push made, then makes it again at COMMIT with the two files and notes on
# opening the app. A draft makes no tag, and only people with write access see it. The proof of
# concept's draft, `dev`, is poc/packaging/release-dev.sh's.
#
# Needs gh, with GH_TOKEN allowed to write the repository's contents, and GITHUB_REPOSITORY (CI's).
# It refuses, touching nothing, when a release named `next` isn't a draft: someone published it by
# hand, and only a person deletes a published release.
set -eu
[ $# = 2 ] || { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }
COMMIT=$1 DIR=$2 TAG=next
REPO=${GITHUB_REPOSITORY:?GITHUB_REPOSITORY names the repository}
say() { printf '%s\n' "$*" >&2; }
die() { say "release-next.sh: $*"; exit 1; }
case $COMMIT in *[!0-9a-f]*) die "$COMMIT isn't a commit's full SHA" ;; esac
[ ${#COMMIT} = 40 ] || die "$COMMIT isn't a commit's full SHA"
SHORT=$(printf '%.7s' "$COMMIT")
DMG="HudKata-Next-$SHORT-arm64.dmg"
have=$(cd "$DIR" && ls | sort | tr '\n' ' ')
want=$(printf '%s\n' "$DMG" "$DMG.sha256" | sort | tr '\n' ' ')
[ "$have" = "$want" ] || die "$DIR holds: $have; the $TAG files are: $want"
(cd "$DIR" && sha256sum -c --quiet "$DMG.sha256") >&2 || die "$DMG doesn't match its .sha256"
NOTES=$(mktemp "${TMPDIR:-/tmp}/notes.XXXXXX")
trap 'rm -f "$NOTES"' EXIT INT TERM
cat > "$NOTES" <<NOTES
HudKata Next, the Rust app, at [\`$SHORT\`](https://github.com/$REPO/commit/$COMMIT), to install beside HudKata, the proof of concept, on a Mac with Apple silicon and macOS 14 or newer (\`DEVELOP.md\`, "HudKata Next").

**Signed for development only, and never published.** Each merge to master that changes the Rust app replaces this draft; only people with write access to the repository see it, and it makes no tag.

1. Open \`$DMG\` and drag **HudKata Next** to **Applications** (its window says how, and its **Fix Mac won't open.txt** says the rest).
2. Quit HudKata first (its menu bar item, **Quit HudKata**): the two take the same keys, so only one runs at a time. HudKata Next won't start beside it, and quits when HudKata starts.
3. Allow it once, as it isn't notarized: in Terminal, \`xattr -dr com.apple.quarantine "/Applications/HudKata Next.app"\`, or open it and then System Settings › Privacy & Security › **Open Anyway**. Each new build needs this once again.
4. Its item in the menu bar is a window's top half and **Next**; its menu quits it. It has no HUDs yet: they come as its driver is built.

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
    --title "HudKata Next $SHORT (development signature)" --notes-file "$NOTES" "$DIR/$DMG" "$DIR/$DMG.sha256"
say "the $TAG draft on $REPO holds HudKata Next at $SHORT"
