#!/bin/sh
# release-settings.sh: the GitHub settings HudKata's releases rely on, as code. Needs gh, logged in;
# setup needs an admin of the repository. scripts/repo-admin.sh runs it (its RELEASE), passing its
# options on.
#
#   release-settings.sh check    read each setting back: exit 1 when one differs, 3 when the rest
#                                are right but some couldn't be read (GitHub shows some only to admins)
#   release-settings.sh setup    make each setting that's missing, asking first; a second run changes
#                                nothing
#
# Options: --repo OWNER/NAME (another repository, a fork, to try it); --reviewer LOGIN (who approves a
# release: the release environment's required reviewer, which setup makes and check reads back; the
# default is whoever runs it, which is wrong when an admin for a time runs it for the owner); --yes
# (no questions).
#
# What it sets:
# - the release environment: its reviewer approves each run that uses it, and it deploys only for
#   tags matching v*;
# - a ruleset on every tag: only admins create, move or delete one;
# - immutable releases: a published release's files and tag can't be changed;
# - the Pages site, published by a workflow;
# - the labels the review and release steps use.
# The release's signing secrets are the owner's to add, with the first release.
set -eu
REPO=MojoKata/HudKata
REVIEWER=
YES=
while [ $# -gt 0 ]; do
    case $1 in
        --repo) REPO=$2; shift 2 ;;
        --reviewer) REVIEWER=$2; shift 2 ;;
        --yes) YES=1; shift ;;
        *) break ;;
    esac
done
[ $# = 1 ] || { sed -n '2,/^set -eu/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 2; }

# The labels: name, colour, description
LABELS='accessibility|f143ab|Barrier affecting people with disabilities
dismiss|C5DEF5|A finding the work showed to be no defect, proposed for dismissal
field-test|5319E7|A release'"'"'s field test
future|e49c0b|
gap|f15ad3|
MVP|29e50d|
no|d60205|
refine|FBCA04|A finding that waits on the owner'"'"'s decision'

say() { printf '%s\n' "$*" >&2; }
die() { say "release-settings.sh: $*"; exit 1; }
CANT="(can't read)"
api() { _a=$(gh api "repos/$REPO$1" --jq "$2" 2>/dev/null) && printf '%s\n' "$_a" || echo "$CANT"; }
ask() {
    [ -z "$YES" ] || return 0
    printf '%s [y/N] ' "$1" >&2
    read -r _r </dev/tty || _r=
    [ "$_r" = y ] || [ "$_r" = Y ] || die "stopped"
}
reviewer() { [ -n "$REVIEWER" ] && echo "$REVIEWER" || gh api user --jq .login 2>/dev/null || echo "$CANT"; }
tags_ruleset() { gh api "repos/$REPO/rulesets" --jq '.[] | select(.name == "tags") | .id' 2>/dev/null || echo "$CANT"; }
labels_now() { gh label list --repo "$REPO" --limit 500 --json name --jq '.[].name' 2>/dev/null || echo "$CANT"; }

check() {
    DRIFT=0 UNREAD=0
    is() {      # WHAT NOW WANT
        if [ "$2" = "$3" ]; then say "ok       $1: $2"
        elif [ "$2" = "$CANT" ]; then say "unread   $1 (GitHub shows it to admins)"; UNREAD=1
        else say "DIFFERS  $1: $2 (want $3)"; DRIFT=1; fi
    }
    envs=$(api /environments '[.environments[].name] | index("release") != null')
    if [ "$envs" = true ]; then
        is "release environment" "$(api /environments/release '"\([.protection_rules[].type] | sort | join(",")), custom: \(.deployment_branch_policy.custom_branch_policies)"')" "branch_policy,required_reviewers, custom: true"
        is "release environment: reviewer" "$(api /environments/release '[.protection_rules[] | select(.type == "required_reviewers") | .reviewers[].reviewer.login] | join(",")')" "$(reviewer)"
        is "release environment: deploys" "$(api /environments/release/deployment-branch-policies '[.branch_policies[] | "\(.type) \(.name)"] | join(",")')" "tag v*"
    elif [ "$envs" = false ]; then is "release environment" missing there
    else is "release environment" "$CANT" there
    fi
    id=$(tags_ruleset)
    if [ "$id" = "$CANT" ]; then is "tags ruleset" "$CANT" there
    elif [ -z "$id" ]; then is "tags ruleset" missing there
    else
        is "tags ruleset" "$(api "/rulesets/$id" '"\(.enforcement) \(.target) \(.conditions.ref_name.include | join(",")) \([.rules[].type] | sort | join(","))"')" "active tag ~ALL creation,deletion,update"
        is "tags ruleset: admins bypass" "$(api "/rulesets/$id" 'if has("bypass_actors") then [.bypass_actors[] | select(.actor_type == "RepositoryRole" and .actor_id == 5)] | length else "(can'"'"'t read)" end')" 1
    fi
    is "immutable releases" "$(api /immutable-releases .enabled)" true
    pages=$(gh api "repos/$REPO/pages" --jq .build_type 2>/dev/null) || pages=none   # a refusal prints JSON
    is "Pages, published by a workflow" "$pages" workflow
    have=$(labels_now)
    if [ "$have" = "$CANT" ]; then is "labels" "$CANT" there
    else
        missing=$(printf '%s\n' "$LABELS" | cut -d'|' -f1 | while read -r l; do printf '%s\n' "$have" | grep -qx "$l" || printf '%s\n' "$l"; done | paste -sd' ' -)
        is "labels" "${missing:+missing }${missing:-there}" there
    fi
    [ "$DRIFT" = 0 ] || exit 1
    [ "$UNREAD" = 0 ] || exit 3
}

setup() {
    [ "$(gh api "repos/$REPO" --jq .permissions.admin)" = true ] || die "setup needs an admin of $REPO"
    say "== $REPO: the release's settings"
    if gh api "repos/$REPO/environments/release" >/dev/null 2>&1; then say "there    release environment"
    else
        who=$(reviewer)
        uid=$(gh api "users/$who" --jq .id) || die "no GitHub user $who"
        ask "Make the release environment ($who approves, v* tags only)?"
        printf '{"reviewers":[{"type":"User","id":%s}],"prevent_self_review":false,"deployment_branch_policy":{"protected_branches":false,"custom_branch_policies":true}}' "$uid" |
            gh api -X PUT "repos/$REPO/environments/release" --input - >/dev/null
        gh api -X POST "repos/$REPO/environments/release/deployment-branch-policies" -f name='v*' -f type=tag >/dev/null
        say "made     release environment"
    fi
    if [ -n "$(tags_ruleset)" ]; then say "there    tags ruleset"
    else
        ask "Make the tags ruleset (only admins create, move or delete any tag)?"
        gh api -X POST "repos/$REPO/rulesets" --input - >/dev/null <<'EOF'
{"name": "tags", "target": "tag", "enforcement": "active",
 "conditions": {"ref_name": {"include": ["~ALL"], "exclude": []}},
 "rules": [{"type": "creation"}, {"type": "update"}, {"type": "deletion"}],
 "bypass_actors": [{"actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "always"}]}
EOF
        say "made     tags ruleset"
    fi
    if [ "$(gh api "repos/$REPO/immutable-releases" --jq .enabled 2>/dev/null)" = true ]; then say "there    immutable releases"
    else
        ask "Turn on immutable releases?"
        gh api -X PUT "repos/$REPO/immutable-releases" >/dev/null
        say "made     immutable releases"
    fi
    if gh api "repos/$REPO/pages" >/dev/null 2>&1; then say "there    Pages"
    else
        ask "Make the Pages site, published by a workflow?"
        gh api -X POST "repos/$REPO/pages" -f build_type=workflow >/dev/null
        say "made     Pages"
    fi
    have=$(labels_now)
    printf '%s\n' "$LABELS" | while IFS='|' read -r name colour description; do
        if printf '%s\n' "$have" | grep -qx "$name"; then say "there    label $name"
        else
            gh label create "$name" --repo "$REPO" --color "$colour" --description "$description" >/dev/null
            say "made     label $name"
        fi
    done
    check
}

case $1 in
    check|setup) "$1" ;;
    *) die "no command $1 (check or setup)" ;;
esac
