#!/usr/bin/env bash
# One version: the exam, and how fast it is.
set -uo pipefail
git fetch -q origin "look/$1" && git worktree add -q --detach ../version FETCH_HEAD || exit 2
here="$PWD"; cd ../version || exit 2
cargo --config .github/cargo.toml build -q -p cc-past --locked && cargo build -q --release -p cc-past --locked || { echo "it does not compile"; exit 1; }
echo "=== exam of $1 ==="
PATH="$PWD/target/debug:$PATH" python3 "$here/scripts/eval/exam.py" --program cc-past; echo "exam ends with $?"
PATH="$PWD/target/release:$PATH" python3 "$here/scripts/eval/exam.py" --program cc-past --speed --only speed; echo "speed ends with $?"
if [ -f "$here/scripts/eval/exam2.py" ]; then
  echo "=== hard cases of $1 ==="
  PATH="$PWD/target/debug:$PATH" python3 "$here/scripts/eval/exam2.py" --program cc-past --json ../hard.json; echo "hard cases end with $?"
  echo "HARD $1 $(tr -d '\n' < ../hard.json)"
fi
