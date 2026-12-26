#!/usr/bin/env bash
# Looks for where cc-past breaks. It is not part of what is delivered.
set -uo pipefail
root="$(mktemp -d)"
debug="$(command -v cc-past)"
echo "== all the tests of the program"
cargo --config .github/cargo.toml nextest run -p cc-past -p lab-trace --locked --no-fail-fast --profile ci 2>&1 | grep -E 'Summary|FAIL|SLOW|TIMEOUT' | head -n 20
echo "== thousands of folders"
cargo --config .github/cargo.toml build -p cc-past --example limits --locked 2>&1 | grep -E '^(error|warning)' -A 12 | head -n 80
timeout 400 target/debug/examples/limits 240 "${SEED:-1}" 4 2>&1 | cut -c 1-900 | head -n 80
echo "== what is private"
timeout 600 python3 -I scripts/limits_private.py "$debug" "$root/private" 2>&1 | cut -c 1-900 | head -n 400
echo "== what is odd"
timeout 600 python3 -I scripts/limits_odd.py "$debug" "$root/odd" 2>&1 | cut -c 1-1600 | head -n 300
exit 0
