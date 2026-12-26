#!/usr/bin/env bash
# All versions, with the same invented sessions.
set -uo pipefail
here="$PWD"; programs=()
for who in $(cat scripts/eval/who); do
  git fetch -q origin "look/$who" && git worktree add -q --detach "../v-$who" FETCH_HEAD || exit 2
  (cd "../v-$who" && CARGO_TARGET_DIR="$here/target" cargo --config .github/cargo.toml build -q -p cc-past --locked) || { echo "$who does not compile"; continue; }
  mkdir -p "../bin/$who" && cp target/debug/cc-past "../bin/$who/" && programs+=("$who=$(cd "../bin/$who" && pwd)/cc-past")
done
[ -x scripts/eval/ref.py ] && programs+=("ref=$here/scripts/eval/ref.py")
python3 scripts/eval/cruce.py --front --seeds 1-120 "${programs[@]}"
echo; echo =======================================
python3 scripts/eval/cruce.py --plain --seeds 1001-1150 "${programs[@]}"
echo; echo =======================================
python3 scripts/eval/cruce.py --seeds 2001-2200 "${programs[@]}"
echo; echo =======================================
python3 scripts/eval/path.py "${programs[@]}"
