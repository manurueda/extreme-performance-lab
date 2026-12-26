#!/usr/bin/env bash
# Breaks one thing at a time and says which tests complain. Only for a review.
set -uo pipefail
python3 scripts/rev4_mutate.py
