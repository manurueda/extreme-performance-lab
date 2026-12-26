#!/usr/bin/env bash
# Not for the repository: what a reviewer asks.
set -uo pipefail
export CARGO_TERM_COLOR=never CARGO_INCREMENTAL=1 PYTHONPATH=scripts PYTHONDONTWRITEBYTECODE=1
for one in ask5 ask3 ask4 ask2 ask; do
  echo; echo "######## $one, after $SECONDS s"
  python3 "scripts/$one.py"
done
echo; echo "######## the page, next to one that is drawn apart, after $SECONDS s"
python3 scripts/pages.py 700
echo; echo "######## one thing broken at a time, after $SECONDS s"
python3 scripts/mutants.py 0 $(((24 * 60 - SECONDS) / 60 - 4))
git checkout --quiet crates
echo "after $SECONDS s"
