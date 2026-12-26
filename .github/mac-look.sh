#!/usr/bin/env bash
# What a person would try with cc-past on a Mac. It is not part of the program.
set -uo pipefail
out="${1:?where to}"
mkdir -p "$out"
here="$PWD/scripts/probe"
export PYTHONPATH="$here" PYTHONDONTWRITEBYTECODE=1
{
  cc-past --version
  echo "=== odd files, questions and places"
  python3 "$here/edges.py" | grep -E "WRONG|right,"
  echo "=== many invented sessions against a second opinion"
  python3 "$here/check.py" 20
  echo "=== files that somebody has hurt"
  python3 "$here/damage.py" 20
  echo "=== the zone of the Mac, and its own folder"
  python3 "$here/look.py" "$RUNNER_TEMP/seen" > /dev/null
  mkdir -p "$RUNNER_TEMP/home/.claude"
  cp -R "$RUNNER_TEMP/seen/projects" "$RUNNER_TEMP/home/.claude/projects"
  sudo systemsetup -settimezone Europe/Madrid > /dev/null 2>&1
  ls -l /etc/localtime
  env -u TZ HOME="$RUNNER_TEMP/home" cc-past list
  env -u TZ HOME="$RUNNER_TEMP/home" cc-past show babaf5d6 | head -12
  env -u TZ HOME="$RUNNER_TEMP/home" cc-past page babaf5d6 --out "$out/small.html"
  env -u TZ HOME="$RUNNER_TEMP/home" cc-past page babaf5d6 --out "$RUNNER_TEMP/home/.CLAUDE/Projects/x.html"
  echo "ends with $?"
  echo "=== large ones"
  python3 "$here/big.py" "$RUNNER_TEMP/one" 200 0
  python3 "$here/big.py" "$RUNNER_TEMP/many" 200 150
  for one in one many; do
    /usr/bin/time -l cc-past list --from "$RUNNER_TEMP/$one" 2>&1 | grep -E "real|maximum resident|began|KiB|cc0|abc0"
  done
} 2>&1 | tee "$out/said.txt"
