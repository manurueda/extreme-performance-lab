#!/usr/bin/env bash
# Not for the repository: what somebody tries by hand who did not write the program.
set -uo pipefail
here="$PWD/scripts/tester"
export PYTHONDONTWRITEBYTECODE=1
(cd "$here" && python3 t_more.py 2>&1)
printf '\n\n======== files without sense\n'
began=$SECONDS
(cd "$here" && python3 t_fuzz.py 0..600 2>&1)
echo "  $((SECONDS - began)) s"
git status --short
