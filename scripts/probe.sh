#!/usr/bin/env bash
# Not for the repository: what a reviewer asks.
set -uo pipefail
PYTHONPATH=scripts python3 scripts/ask3.py
echo; echo "#### the page, next to one that is drawn apart"
python3 scripts/pages.py 350
