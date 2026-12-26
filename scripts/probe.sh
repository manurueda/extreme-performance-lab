#!/usr/bin/env bash
# Not for the repository: what a reviewer asks.
set -uo pipefail
export CARGO_TERM_COLOR=never CARGO_INCREMENTAL=1 PYTHONPATH=scripts PYTHONDONTWRITEBYTECODE=1
echo; echo "######## ask6, after $SECONDS s"
python3 scripts/ask6.py
echo; echo "######## and if a line with an answer of the main one is a copy, in the file of another agent, after $SECONDS s"
git apply --stat --apply scripts/copies.patch
cargo --config .github/cargo.toml build -p cc-past --bins --locked 2>&1 | tail -20
cargo --config .github/cargo.toml nextest run -p cc-past --locked --no-fail-fast --status-level fail --final-status-level fail --failure-output never 2>&1 | tail -12
for one in ask5 ask3 ask2; do
  echo; echo "######## $one with it, after $SECONDS s"
  python3 "scripts/$one.py" | grep -v "^  out|"
done
git checkout --quiet crates
echo "after $SECONDS s"
