#!/usr/bin/env bash
# Prints files as text, to be read from the log: give.sh FILE...
for it in "$@"; do
  echo "@@FILE $(basename "$it")"
  base64 -w 1000 "$it"
  echo "@@END"
done
