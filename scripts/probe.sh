#!/usr/bin/env bash
# Tries cc-past by hand with invented sessions, and gives back everything that it says.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
command -v strace > /dev/null || sudo apt-get install -y -qq strace > /dev/null 2>&1
command -v cc-lab > /dev/null || (cd "$here/.." && cargo --config .github/cargo.toml build -p cc-lab --locked 2>&1 | tail -1)
python3 "$here/probe/drive.py" "$work"
echo "-----BEGIN OUT-----"
tar -C "$work" -cJf - out | base64 -w 3000
echo "-----END OUT-----"
