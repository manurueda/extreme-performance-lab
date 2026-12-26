#!/usr/bin/env bash
set -uo pipefail
python3 scripts/probe_four.py 2>&1
python3 scripts/probe_look.py days /tmp/days.html 1100
