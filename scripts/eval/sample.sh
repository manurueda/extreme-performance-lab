#!/usr/bin/env bash
# One version: what somebody sees.
set -uo pipefail
git fetch -q origin "look/$1" && git worktree add -q --detach ../version FETCH_HEAD || exit 2
here="$PWD"; pip install -q --break-system-packages playwright > /dev/null 2>&1 || pip install -q playwright; cd ../version || exit 2
cargo --config .github/cargo.toml build -q -p cc-past --locked || { echo "it does not compile"; exit 1; }
PATH="$PWD/target/debug:$PATH" python3 "$here/scripts/eval/sample.py" cc-past "$here/sample/$1"; code=$?
rm -rf "${here:?}/sample/${1:?}/data" "${here:?}/sample/${1:?}/home"; exit $code
