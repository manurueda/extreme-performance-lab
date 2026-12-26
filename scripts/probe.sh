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

title "an agent of a workflow whose work is in two files"
began=$SECONDS
python3 "$here/t_half.py" "$old" "$new" 2>&1
took

title "the last questions"
began=$SECONDS
python3 "$here/t_end.py" "$old" "$new" 2>&1
took
git worktree remove --force target/old
git status --short
