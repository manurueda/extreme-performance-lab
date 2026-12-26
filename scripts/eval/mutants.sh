#!/usr/bin/env bash
# One version: of the small faults that somebody puts in what it adds, how many do its tests notice.
set -uo pipefail
git fetch -q origin "look/$1" && git worktree add -q --detach ../version FETCH_HEAD || exit 2
base="$(git merge-base origin/main HEAD)"; cd ../version || exit 2
git diff "$base" HEAD -- ':(glob)crates/*/src/**/*.rs' > ../added.diff
all="$(cargo mutants --in-diff ../added.diff --list 2> /dev/null | wc -l)"; parts=$(( (all + 139) / 140 )); [ "$parts" -ge 1 ] || parts=1
echo "$1: $all possible faults, one of each $parts is tried here"
timeout 65m cargo mutants --in-diff ../added.diff --shard "$(( ${2:-0} * parts / 2 ))/$parts" --test-tool nextest --in-place --timeout 90 --no-shuffle --colors never 2>&1 | grep -vE '^ *(Compiling|Finished)' | tail -60
for it in caught missed timeout unviable; do printf "MUTANTS $1 %s %s\n" "$it" "$(wc -l < mutants.out/$it.txt 2> /dev/null || echo '?')"; done
