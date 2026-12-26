#!/usr/bin/env bash
# Tries cc-past by hand on GitHub, with invented sessions. It is only of this branch.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)/probe"
export PYTHONDONTWRITEBYTECODE=1
python3 "$here/cases.py" 2>&1
python3 "$here/fuzz.py" 1 220 2>&1
