#!/usr/bin/env bash
# Not for the repository: what cc-past answers to somebody who types what its documents say.
set -uo pipefail
w="$(mktemp -d)"
python3 -I scripts/world.py example "$w/example"
mkdir -p "$w/lab" "$w/out"
python3 - > "$w/lab/prices.toml" <<'END'
import runpy
print(runpy.run_path("scripts/world.py")["PRICES"], end="")
END
echo "=== commands of the documents that it does not understand"
python3 scripts/check_commands.py | grep -A1 'cc-past ' || echo none
echo "=== the README, typed"
python3 scripts/readme.py "$w/example" "$w/lab" "$w/out"
echo "=== the documents"
python3 -m unittest scripts/test_check_docs.py 2>&1 | tail -3; python3 scripts/check_docs.py --building
