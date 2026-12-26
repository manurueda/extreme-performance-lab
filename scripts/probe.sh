#!/usr/bin/env bash
# Tries cc-past by hand on GitHub, with invented sessions. Only of this branch.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)/probe"
export PYTHONDONTWRITEBYTECODE=1
out="$(mktemp -d)"
mkdir "$out/was" "$out/now"
cp target/debug/cc-past "$out/was/"

echo "==== as it was, by hand"
PATH="$out/was:$PATH" python3 "$here/cases.py" fields broken copies tables 2>&1

echo "==== as it was, how long it takes"
cargo build --release --quiet -p cc-past --locked 2>&1 | tail -n 5
python3 "$here/heavy.py" "$PWD/target/release/cc-past" 2>&1

echo "==== with the changes: which tests do not like them"
git worktree add --quiet "$out/broken" HEAD
cp -r target "$out/broken/target"
git apply "$here/fixes.patch"
cargo --config .github/cargo.toml nextest run -p cc-past --locked --no-fail-fast --color never --status-level fail \
    --final-status-level fail > "$out/tests.txt" 2>&1
grep -E "^error|^ *(FAIL|Summary)|panicked|left:|right:|^\"" "$out/tests.txt" | cut -c1-1200
cargo --config .github/cargo.toml build --quiet -p cc-past --bins --locked 2>&1 | tail -n 40
cp target/debug/cc-past "$out/now/"

(cd "$out/broken" && python3 "$here/breaks.py" 41 99 > "$out/breaks.txt" 2>&1) &
export PATH="$out/now:$PATH"
python3 "$here/fuzz.py" 2001 90 consistent > "$out/1.txt" 2>&1 &
python3 "$here/fuzz.py" 3001 90 consistent > "$out/2.txt" 2>&1 &
python3 "$here/fuzz.py" 2001 300 looks-whole > "$out/3.txt" 2>&1 &
echo "==== with the changes, by hand"
python3 "$here/cases.py" clock unread days_of_the_unread without_a_reason copies tables 2>&1
wait
echo "==== with the changes, at random"
cat "$out/1.txt" "$out/2.txt" "$out/3.txt"
echo "==== as it was, broken"
cat "$out/breaks.txt"
