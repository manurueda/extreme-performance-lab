#!/usr/bin/env bash
# Measures cc-past, built as for a release, with invented sessions. It is not part of what is delivered.
set -uo pipefail
cargo --config .github/cargo.toml build --release -p cc-past --locked 2>&1 | tail -n 2
lscpu | grep -E 'Model name|^CPU\(s\)'
free -m | head -n 2
folder="$(mktemp -d)"
python3 -I scripts/medir.py target/release/cc-past prices.toml "$folder" --only large,agents,short,many
echo "measured: $?"
python3 -I scripts/raros.py target/release/cc-past prices.toml "$folder/raros"
