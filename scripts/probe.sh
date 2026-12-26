#!/usr/bin/env bash
# What is tried by hand. It is not a part of the change.
set -uo pipefail
cd "$(dirname "$0")/.."
export PYTHONDONTWRITEBYTECODE=1
echo "##### speed, with --release"
cargo build --release -p cc-past --bins --locked 2>&1 | tail -1
(export PATH="$PWD/target/release:$PATH"; python3 scripts/limits.py speed 2>&1)
echo "##### cases"
cargo --config .github/cargo.toml build -p cc-past --bins --locked 2>&1 | tail -1
(export PATH="$PWD/target/debug:$PATH"; python3 scripts/limits.py cases 2>&1 | grep -vE "^(ok|see) .*no (NaN|inf|panicked|path in it)" | cut -c1-600)
(export PATH="$PWD/target/debug:$PATH"; python3 scripts/limits.py model 10000 10400 2>&1 | cut -c1-600; python3 scripts/limits.py broken 10000 10200 2>&1 | cut -c1-600)
echo "##### sessions at random"
python3 scripts/probe/oracle.py 200 2>&1
echo "##### the real Claude Code"
cargo --config .github/cargo.toml build -p cc-sim --bins --locked 2>&1 | tail -1
(cd scripts/probe && timeout 200 python3 real.py both full talk) 2>&1
(cd scripts/probe && timeout 260 python3 typed.py) 2>&1
echo "##### what README.md types first, and every command that a document shows"
cargo --config .github/cargo.toml build --workspace --bins --locked 2>&1 | tail -1
timeout 300 python3 scripts/first_minutes.py > /tmp/minutes.txt 2>&1; echo "it ended with $?"
grep -aE '^(\$|--|WRONG|[0-9]+ commands|cc-past)' /tmp/minutes.txt
python3 scripts/check_commands.py 2>&1 | tail -3; echo "check_commands ended with ${PIPESTATUS[0]}"
exit 0
