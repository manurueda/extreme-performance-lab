#!/usr/bin/env bash
# Not for the repository: what cc-past answers to somebody who types what its documents say, the second time.
set -uo pipefail
w="$(mktemp -d)" # Outside of the repository, so there is no lab.toml above.
for kind in example many odd; do python3 -I scripts/world.py "$kind" "$w/$kind"; done
python3 scripts/extra.py "$w"
mkdir -p "$w/lab" "$w/out"
prices="$w/lab/prices.toml"
python3 - > "$prices" <<'PY'
import runpy
print(runpy.run_path("scripts/world.py")["PRICES"], end="")
PY

say() { echo; echo "=== $*"; }
more=()
# ask WORLD WORDS...: in the home of that world, with the lab. `more` has other variables.
ask() {
  local world="$1" code; shift
  (cd "$w/$world" && env -i PATH="$PATH" HOME="$w/$world" CC_LAB_HOME="$w/lab" TZ=UTC "${more[@]}" cc-past "$@" 2> "$w/err")
  code=$?
  sed 's/^/2> /' "$w/err"
  echo "[$world: cc-past $* ends with $code]"
}

say "commands of the documents that it does not understand"
python3 scripts/check_commands.py | grep -A1 'cc-past ' || echo none
say "the README, typed"
python3 scripts/readme.py "$w/example" "$w/lab" "$w/out"
say "the documents"
python3 -m unittest scripts/test_check_docs.py 2>&1 | tail -3; python3 scripts/check_docs.py --building

