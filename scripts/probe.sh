#!/usr/bin/env bash
# Tries cc-past by hand on GitHub, with invented sessions. Only of this branch.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)/probe"
export PYTHONDONTWRITEBYTECODE=1
out="$(mktemp -d)"
mkdir "$out/was" "$out/now"
cp target/debug/cc-past "$out/was/"
tests() {
    cargo --config .github/cargo.toml nextest run -p cc-past --locked --no-fail-fast --color never --status-level fail \
        --final-status-level fail > "$out/tests.txt" 2>&1
    grep -E "^error|^ *(FAIL|Summary)|panicked" "$out/tests.txt" | sort -u | cut -c1-300
}

echo "==== as it was: which tests of the review do not pass"
tests
echo "==== with the changes: which tests do not like them"
git apply "$here/fixes.patch"
cargo --config .github/cargo.toml clippy -p cc-past --all-targets --locked -- -D warnings 2>&1 | grep -E "^(error|warning)" -A 6 | head -60
tests
cargo --config .github/cargo.toml build --quiet -p cc-past --bins --locked 2>&1 | tail -n 40
cp target/debug/cc-past "$out/now/"

echo "==== by hand, as it was and with the changes"
PATH="$out/was:$PATH" python3 "$here/cases.py" copies tables > "$out/a.txt" 2>&1
PATH="$out/now:$PATH" python3 "$here/cases.py" copies tables > "$out/b.txt" 2>&1
diff "$out/a.txt" "$out/b.txt"
grep -A 3 -E "^--- an agent of the old|called another way|as it is called" "$out/a.txt"

PATH="$out/was:$PATH" python3 "$here/fuzz.py" 2001 100 consistent > "$out/1.txt" 2>&1 &
CHANGED=1 PATH="$out/now:$PATH" python3 "$here/fuzz.py" 2001 100 consistent > "$out/2.txt" 2>&1 &
CHANGED=1 PATH="$out/now:$PATH" python3 "$here/fuzz.py" 3001 100 consistent > "$out/3.txt" 2>&1 &
CHANGED=1 PATH="$out/now:$PATH" python3 "$here/fuzz.py" 2001 300 looks-whole > "$out/4.txt" 2>&1 &
wait
echo "==== at random, as it was"
cat "$out/1.txt"
echo "==== at random, with the changes"
cat "$out/2.txt" "$out/3.txt" "$out/4.txt"
