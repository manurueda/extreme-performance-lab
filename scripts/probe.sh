#!/usr/bin/env bash
# Looks for where cc-past breaks. It is not part of what is delivered.
set -uo pipefail
root="$(mktemp -d)"
echo "== the program with --release"
since="$(date +%s)"
cargo --config .github/cargo.toml build --release -p cc-past --locked 2>&1 | tail -n 2
fast="$PWD/target/release/cc-past"
ls -l "$fast"
echo "($(($(date +%s) - since)) s)"
nproc
free -m | head -n 2
df -h "$root" | tail -n 1
echo "== the smallest files"
timeout 200 python3 -I scripts/limits_odd.py "$fast" "$root/odd" repeat root 2>&1 | cut -c 1-900 | head -n 200
echo "== the shapes of 200 MB"
timeout 1200 python3 -I scripts/limits_large.py "$fast" "$root/large" 2>&1 | cut -c 1-400 | head -n 400
exit 0
