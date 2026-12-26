#!/usr/bin/env bash
# The last look, with everything together. It is not part of the program.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)/probe"
export PYTHONPATH="$here" PYTHONDONTWRITEBYTECODE=1
echo "=== the examples of the README"
python3 "$here/readme.py"
export TZ=UTC
echo "=== odd files, questions and places"
python3 "$here/edges.py" | tail -12
echo "=== many invented sessions against a second opinion"
python3 "$here/check.py" 60 | tail -4
echo "=== files that somebody has hurt"
python3 "$here/damage.py" 60 | tail -4
echo "=== is what a page says what --json says"
python3 "$here/pages.py" 40 | tail -4
python3 "$here/look.py" "$RUNNER_TEMP/look" > "$RUNNER_TEMP/look.txt" 2>&1
echo "=== the pages in a browser"
timeout 300 python3 "$here/shots.py" "$RUNNER_TEMP/shots" "$RUNNER_TEMP"/look/pages/*.html /tmp/past-days.html
echo "=== the pages on paper"
command -v pdftotext > /dev/null || { sudo apt-get update -qq; sudo apt-get install -y -qq --no-install-recommends poppler-utils > /dev/null 2>&1; }
timeout 300 python3 "$here/papers.py" "$RUNNER_TEMP/papers" /tmp/past-days.html "$RUNNER_TEMP"/look/pages/{large,small}.html
echo "=== large ones"
python3 "$here/big.py" "$RUNNER_TEMP/one" 200 0
python3 "$here/big.py" "$RUNNER_TEMP/many" 200 150
python3 "$here/big.py" "$RUNNER_TEMP/all" 100 20 10
for it in one many all; do find "$RUNNER_TEMP/$it" -type f -printf '%s\n' | awk -v it=$it '{ s += $1 } END { printf "%s: %.1f MB in %d files\n", it, s / 1e6, NR }'; done
CARGO_TERM_COLOR=never cargo build --release -p cc-past --locked 2>&1 | tail -1
nproc
fast="$PWD/target/release/cc-past"
timed() { /usr/bin/time -f "%e s, %M KiB, ends with %x: $*" "$@" 2>&1 > "$RUNNER_TEMP/out.txt" | grep -v "table of prices" | sed "s#$RUNNER_TEMP/##g; s#$PWD/target/release/##"; }
for turn in 1 2 3; do
  for it in one many all; do
    timed "$fast" list --from "$RUNNER_TEMP/$it"
  done
done
for it in one many; do
  id="$("$fast" list --json --from "$RUNNER_TEMP/$it" 2> /dev/null | jq -r .session)"
  timed "$fast" show "$id" --from "$RUNNER_TEMP/$it"
  timed "$fast" page "$id" --out "$RUNNER_TEMP/$it.html" --from "$RUNNER_TEMP/$it"
done
timed "$fast" cost --from "$RUNNER_TEMP/all"
echo "=== files to look at"
bash "$here/give.sh" "$RUNNER_TEMP"/papers/past-days-letter.pdf "$RUNNER_TEMP"/papers/past-days-a4.pdf
