#!/usr/bin/env bash
# Not for the repository: what a reviewer asks.
set -uo pipefail
export CARGO_TERM_COLOR=never CARGO_INCREMENTAL=1
python3 scripts/ask.py
echo; echo "#### one thing broken at a time"
python3 scripts/mutants.py 0 19
git checkout --quiet crates
