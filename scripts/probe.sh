#!/usr/bin/env bash
set -uo pipefail
python3 scripts/probe_cases.py 2>&1
python3 scripts/probe_people.py 2>&1
