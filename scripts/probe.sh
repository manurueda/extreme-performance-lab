#!/usr/bin/env bash
# What somebody who reviews cc-past tries by hand. It is not a part of the change.
set -uo pipefail
cd "$(dirname "$0")/.."
echo "##### scenes"
python3 scripts/probe/scenes.py 2>&1
echo
echo "##### what README.md types first, on a machine without sessions"
python3 - <<'PY'
import shlex, subprocess, sys
sys.path.insert(0, "scripts")
import first_minutes
for line, _ in first_minutes.commands((first_minutes.ROOT / "README.md").read_text()):
    if line.startswith("cc-past"):
        print(line, "->", subprocess.run(shlex.split(line), cwd=first_minutes.ROOT, stdin=subprocess.DEVNULL).returncode)
PY
echo
echo "##### sessions at random"
time python3 scripts/probe/oracle.py 120 2>&1
echo
echo "##### the real Claude Code"
cargo --config .github/cargo.toml build -p cc-sim --bins --locked 2>&1 | tail -1
timeout 420 python3 scripts/probe/real.py 2>&1
echo
echo "##### mutants"
df -h . | tail -1; du -sh target | cut -f1
python3 scripts/probe/mutants.py 780 2>&1
