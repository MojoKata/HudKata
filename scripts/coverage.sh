#!/bin/sh
# coverage.sh: the core's unit tests, measured. Each of its modules needs 80% of its lines covered
# (DEVELOP.md, "Tests"); the drivers are left out. Needs cargo-llvm-cov and jq. The report as HTML
# goes to target/llvm-cov/html.
set -eu
cd "$(dirname "$0")/.."
cargo llvm-cov --package hudkata-core --json --summary-only --output-path target/coverage.json
cargo llvm-cov report --package hudkata-core --html >/dev/null
jq -r '.data[0].files[] | "\(.summary.lines.percent) \(.filename)"' target/coverage.json |
    awk -v root="$PWD/" '{
        sub(root, "", $2); low = $1 < 80
        printf "%6.2f%%  %s%s\n", $1, $2, low ? "  (below 80%)" : ""
        if (low) bad = 1
    } END { exit bad }'
