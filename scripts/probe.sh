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
(began=$SECONDS; cargo build --release --locked -q -p cc-past && echo "built in $((SECONDS - began)) s") > "$said/release.txt" 2>&1 &

title "what made each fault come out"
began=$SECONDS
python3 "$here/t_again.py" "$old" "$new" 2>&1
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

title "files without sense"
began=$SECONDS
CC_PAST="$new" python3 "$here/t_fuzz.py" 5000..5150 2>&1
CC_PAST="$new" python3 "$here/t_fuzz.py" 6000..6400 --more 2>&1
took

title "against another program that counts"
began=$SECONDS
cd "$here/oracle"
ZQ_TZ=Europe/Madrid python3 compare.py "$new" 1000..1012 > "$said/zone-1.txt" 2>&1 & one=$!
ZQ_TZ=America/New_York ZQ_BASE=1793404800000 python3 compare.py "$new" 2000..2030 --small > "$said/zone-2.txt" 2>&1 & two=$!
ZQ_TZ=Asia/Kathmandu python3 compare.py "$new" 3000..3025 --odd > "$said/zone-3.txt" 2>&1 & three=$!
ZQ_TZ=Australia/Lord_Howe ZQ_BASE=1790900000000 python3 compare.py "$new" 4000..4020 --odd > "$said/zone-4.txt" 2>&1 & four=$!
wait "$one" "$two" "$three" "$four"
cd "$root"
cat "$said"/zone-*.txt
took

title "the scripts of the first time, with both: only what changed"
began=$SECONDS
plain() { sed -E 's/zqsaid-[A-Za-z0-9_]{8}/zqsaid-X/g; s/={5,}/=====/g; s/-{8,}/--------/g; s/Your sessions, the newest first/Your sessions, the last to end first/; s/the second one less the first( one)?\./the second less the first./'; }
for one in hand edges outside private prices daily letter more last; do
  for who in old new; do
    CC_PAST="$bins/$who/cc-past" python3 "$here/t_$one.py" 2>&1 | plain > "$said/$one-$who.txt"
  done
  echo
  echo "---- $one: $(tail -n 1 "$said/$one-old.txt") before, $(tail -n 1 "$said/$one-new.txt") now"
  diff -U0 "$said/$one-old.txt" "$said/$one-new.txt" | grep -vE '^(---|\+\+\+|@@)' | cut -c1-360 | head -n 150
done
took

title "how long and how much memory"
wait
cat "$said/release.txt"
began=$SECONDS
python3 "$here/t_speed.py" target/release/cc-past "$root/target/speed" talk messages "1000 agents" 2>&1
took

title "while somebody writes"
began=$SECONDS
ZQ_LIVE=9 python3 "$here/t_live.py" target/release/cc-past 2>&1
took
git worktree remove --force target/old
git status --short
