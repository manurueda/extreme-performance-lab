#!/usr/bin/env bash
# Uses cc-past by hand, with sessions that are made up. It is not delivered.
set -uo pipefail
cargo --config .github/cargo.toml build --release -p cc-past --locked 2>&1 | tail -2
export CC_PAST_RELEASE="$PWD/target/release/cc-past"
ls -l "$CC_PAST_RELEASE"
python3 scripts/probe.py
echo "######## the commands of the documents, of the programs that are built here"
python3 scripts/check_commands.py | grep -v 'No such file' | grep -B1 -A1 'cc-past\|cc-lab\|cc-report\|cc-audit\|cc-mcp\|commands,' | grep -A1 '^[^ ]*: cc-\(past\|lab\)\|commands,' || true
exit 0
