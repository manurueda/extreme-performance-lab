#!/usr/bin/env bash
set -uo pipefail
echo "######## seven"
python3 scripts/probe_seven.py 2>&1
python3 scripts/probe_look.py untimed /tmp/untimed.html 700
echo "######## pack"
python3 scripts/probe_pack.py 2>&1
echo "######## reverse"
python3 scripts/probe_reverse.py 2>&1
git status --short | head
