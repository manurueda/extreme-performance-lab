#!/usr/bin/env bash
# Not for the repository: what somebody tries by hand who did not write the program.
set -uo pipefail
here="$PWD/scripts/tester"
export PYTHONDONTWRITEBYTECODE=1
(cd "$here" && python3 t_last.py 2>&1)
printf '\n\n======== whether the tests see it if somebody breaks what they are about\n'
began=$SECONDS
cargo nextest run -p cc-past --locked --no-fail-fast --cargo-quiet --color never 2>&1 | grep Summary
echo "as it is: $((SECONDS - began)) s"
python3 "$here/mutants.py"
git status --short
