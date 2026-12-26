#!/usr/bin/env bash
set -uo pipefail
for one in seven eight nine cases six last; do echo; echo "######## $one"; python3 scripts/probe_$one.py 2>&1 | cut -c1-420; done
true
