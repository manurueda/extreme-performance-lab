#!/usr/bin/env bash
# Prints the pages of a few more invented sessions, for whoever reviews them.
set -uo pipefail
out="$(mktemp -d)"
REV4_IN="$PWD/scripts/rev4b" REV4_OUT="$out" cargo --config .github/cargo.toml test -q -p cc-past --test rev4 --locked \
  -- --nocapture pages_for_whoever_reviews 2>&1 | tail -60
echo "=== BEGIN pages"
tar -C "$out" -czf - . | base64 -w 1000
echo "=== END pages"
