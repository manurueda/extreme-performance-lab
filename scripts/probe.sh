#!/usr/bin/env bash
# What a reviewer tries by hand. It is not a part of the work.
export PYTHONDONTWRITEBYTECODE=1
cd "$(dirname "$0")/probe" || exit 1
python3 odd.py old_version,halves,clock_change,names,begins 2>&1
echo; echo "######## G. Random sessions with what is seldom"
python3 fuzz2.py 75 2>&1
(cd ../.. && cargo build --release -p cc-past --locked -q)
python3 odd.py daily "$PWD/../../target/release/cc-past" 2>&1
echo; echo "######## H. The same with two lines changed: the order of list, and what is counted once"
cd ../..
git apply scripts/probe/fix.patch
cargo --config .github/cargo.toml build -p cc-past --bins --locked -q 2>&1 | tail -3
(cd scripts/probe && python3 fuzz2.py 40 2>&1 && python3 say.py resumed 2>&1 | head -30)
cargo --config .github/cargo.toml nextest run -p cc-past --locked --no-fail-fast 2>&1 | grep -E "FAIL|Summary|panicked" | sort -u | head -20
exit 0
