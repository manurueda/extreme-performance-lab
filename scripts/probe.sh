#!/usr/bin/env bash
# What is tried by hand. It is not a part of the change.
cd "$(dirname "$0")/.."
export PYTHONDONTWRITEBYTECODE=1
python3 scripts/probe/mutants.py 1500 2>&1
exit 0
