#!/usr/bin/env bash
# Not for the repository: what somebody tries by hand who did not write the program. Here, only what was fixed, with the
# program that had the faults next to the one of now.
set -uo pipefail
root="$PWD"
here="$root/scripts/tester"
bins="$root/target/bins"
said="$root/target/said"
export PYTHONDONTWRITEBYTECODE=1
mkdir -p "$bins/new" "$bins/old" "$said"
title() { printf '\n\n======== %s\n' "$1"; }
took() { echo "  ($((SECONDS - began)) s)"; }

title "the two programs"
began=$SECONDS
command -v strace > /dev/null || sudo -n apt-get install -y -qq strace > /dev/null 2>&1
cp target/debug/cc-past target/debug/cc-lab "$bins/new/"
git worktree add -q --detach target/old 0d28ce2
CARGO_TARGET_DIR="$root/target" cargo --config .github/cargo.toml build --locked -q -p cc-past --bins --manifest-path target/old/Cargo.toml || echo "the old one does not build"
cp target/debug/cc-past "$bins/old/"
cmp -s "$bins/old/cc-past" "$bins/new/cc-past" && echo "THEY ARE THE SAME PROGRAM"
old="$bins/old/cc-past" new="$bins/new/cc-past"
took

title "what made two of the faults come out: the first time it was my script that was wrong"
began=$SECONDS
ZQ_ONLY="14 18" python3 "$here/t_again.py" "$old" "$new" 2>&1
took

title "what can be new"
began=$SECONDS
python3 "$here/t_new.py" "$old" "$new" "$bins/new/cc-lab" 2>&1
took

title "the old one and the one of now, about the same sessions"
began=$SECONDS
for what in "whole 0..20" "small 100..180" "odd 200..250" "strange 0..400"; do
  # shellcheck disable=SC2086
  python3 "$here/t_same.py" "$old" "$new" $what 2>&1
done
took
git worktree remove --force target/old
git status --short
