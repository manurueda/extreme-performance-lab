#!/usr/bin/env bash
# What cc-past does at its limits. The numbers with the program as the tests have it, which stops where a number does not fit,
# and the times with the one that somebody uses.
set -uo pipefail
python3 -V
[ -x /usr/bin/time ] || sudo apt-get install -y -qq time > /dev/null 2>&1
python3 scripts/limits.py cases 2>&1
timeout 600 python3 scripts/limits.py model 400 2>&1
timeout 900 python3 scripts/limits.py broken 400 2>&1
cargo --config .github/cargo.toml build --release -p cc-past --locked 2>&1 | tail -1
PATH="$PWD/target/release:$PATH" timeout 900 python3 scripts/limits.py speed 2>&1
exit 0
