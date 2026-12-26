#!/usr/bin/env bash
# The exam of cc-past, on a machine of GitHub: scripts/try.sh NAME+quick. The program is there as somebody would install it,
# because how long it takes and how much memory it wants count. If it does not exist yet, its questions fail, and those about
# what was there before do not.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
cargo --config .github/cargo.toml build --locked --bin cc-report || exit 2
if [ -f crates/cc-past/Cargo.toml ]; then
  cargo build --release --locked -p cc-past || exit 2
fi
PATH="$PWD/target/release:$PWD/target/debug:$PATH" python3 exam/run.py
