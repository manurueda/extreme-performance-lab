#!/usr/bin/env bash
# What a person would try with cc-past. It is not part of the program.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)/probe"
export PYTHONPATH="$here" PYTHONDONTWRITEBYTECODE=1 TZ=UTC
cc-past --version
echo "=== odd files, questions and places"
python3 "$here/edges.py"
echo "=== many invented sessions against a second opinion"
python3 "$here/check.py" 60
echo "=== files that somebody has hurt"
python3 "$here/damage.py" 60
echo "=== is what a page says what --json says"
python3 "$here/pages.py" 40
echo "=== how it looks"
python3 "$here/look.py" "$RUNNER_TEMP/look"
echo "=== the pages in a browser"
timeout 300 python3 "$here/shots.py" "$RUNNER_TEMP/shots" "$RUNNER_TEMP"/look/pages/*.html
echo "=== large ones"
python3 "$here/big.py" "$RUNNER_TEMP/one" 200 0
python3 "$here/big.py" "$RUNNER_TEMP/many" 200 150
python3 "$here/big.py" "$RUNNER_TEMP/all" 100 20 10
du -sm "$RUNNER_TEMP/one" "$RUNNER_TEMP/many" "$RUNNER_TEMP/all"
CARGO_TERM_COLOR=never cargo build --release -p cc-past --locked 2>&1 | tail -1
nproc
fast="$PWD/target/release/cc-past"
timed() { /usr/bin/time -f "%es, %M KiB, ends with %x: $*" "$@" 2>&1 > "$RUNNER_TEMP/out.txt" | grep -v "table of prices" | sed "s#$RUNNER_TEMP/##; s#$PWD/target/release/##"; }
id="$("$fast" list --json --from "$RUNNER_TEMP/one" 2> /dev/null | jq -r .session)"
timed "$fast" list --from "$RUNNER_TEMP/one"
timed "$fast" show "$id" --from "$RUNNER_TEMP/one"
timed taskset -c 0 "$fast" show "$id" --from "$RUNNER_TEMP/one"
timed "$fast" cost --by agent --from "$RUNNER_TEMP/one"
id="$("$fast" list --json --from "$RUNNER_TEMP/many" 2> /dev/null | jq -r .session)"
timed "$fast" list --from "$RUNNER_TEMP/many"
timed "$fast" show "$id" --from "$RUNNER_TEMP/many"
timed "$fast" page "$id" --out "$RUNNER_TEMP/many.html" --from "$RUNNER_TEMP/many"
ls -l "$RUNNER_TEMP/many.html" | awk '{print $5, "bytes of page"}'
timed "$fast" cost --from "$RUNNER_TEMP/many"
timed "$fast" list --from "$RUNNER_TEMP/all"
timed "$fast" cost --from "$RUNNER_TEMP/all"
echo "=== files to look at"
bash "$here/give.sh" "$RUNNER_TEMP"/shots/large.pdf "$RUNNER_TEMP"/shots/large-1280-light.jpg "$RUNNER_TEMP"/shots/crowd-360-dark.jpg
