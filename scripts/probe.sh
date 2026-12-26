#!/usr/bin/env bash
# Tries cc-past by hand on GitHub, with invented sessions, and breaks it to see which tests notice. Only of this branch.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)/probe"
export PYTHONDONTWRITEBYTECODE=1
out="$(mktemp -d)"
# The one that is here now, for the others will change what is in target/.
cp target/debug/cc-past "$out/"
PATH="$out:$PATH" python3 "$here/fuzz.py" 1 150 consistent > "$out/1.txt" 2>&1 &
PATH="$out:$PATH" python3 "$here/fuzz.py" 1001 150 consistent > "$out/2.txt" 2>&1 &
PATH="$out:$PATH" python3 "$here/fuzz.py" 1 500 looks-whole > "$out/3.txt" 2>&1 &
python3 "$here/breaks.py" 0 99 2>&1
wait
cat "$out/1.txt" "$out/2.txt" "$out/3.txt"
