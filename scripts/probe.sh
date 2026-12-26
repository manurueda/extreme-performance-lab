#!/usr/bin/env bash
# What cc-past does at its limits: as it was given (base), and with what these commits try.
set -uo pipefail
here="$PWD"
base=7579802
cp target/debug/cc-past "$RUNNER_TEMP/cc-past-tried"
mkdir -p "$RUNNER_TEMP/tried" "$RUNNER_TEMP/given"
mv "$RUNNER_TEMP/cc-past-tried" "$RUNNER_TEMP/tried/cc-past"
git worktree add -q "$RUNNER_TEMP/base" "$base"
(cd "$RUNNER_TEMP/base" && CARGO_TARGET_DIR="$here/target" cargo --config .github/cargo.toml build -q -p cc-past --bins --locked 2>&1 | tail -3)
cp target/debug/cc-past "$RUNNER_TEMP/given/cc-past"
cmp "$RUNNER_TEMP/given/cc-past" "$RUNNER_TEMP/tried/cc-past" && echo "THEY ARE THE SAME PROGRAM"
clean="$PATH"
for which in given tried; do
  echo "################################ $which"
  export PATH="$RUNNER_TEMP/$which:$clean"
  python3 -B scripts/limits.py cases 2>&1 | grep -vE "^(ok|see) .*no (NaN|inf|panicked|path in it)" > "$RUNNER_TEMP/$which.txt"
  [ "$which" = given ] && cat "$RUNNER_TEMP/$which.txt"
  [ "$which" = tried ] && diff "$RUNNER_TEMP/given.txt" "$RUNNER_TEMP/tried.txt"
  python3 -B scripts/limits.py halves 2>&1
  for part in 0 1 2 3; do
    { python3 -B scripts/limits.py model $((10000 + part * 700)) $((10000 + part * 700 + 700)) 2>&1; python3 -B scripts/limits.py broken $((10000 + part * 200)) $((10000 + part * 200 + 200)) 2>&1; } > "$RUNNER_TEMP/$which-$part.txt" &
  done
  wait
  cat "$RUNNER_TEMP/$which"-?.txt
done
exit 0
