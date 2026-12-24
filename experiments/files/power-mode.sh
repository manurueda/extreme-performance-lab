#!/bin/sh
# Runs a program with another energy mode of a Mac that is plugged in, and puts back the one that there was.
#
#   power-mode.sh MODE PROGRAM...        0: automatic, 1: low, 2: high
#
# It needs `sudo` without a password for `pmset`. A Mac without a high mode refuses 2, and then nothing runs.
set -eu
mode=$1
shift
# `powermode` where there is a high one, and `lowpowermode` where there is not.
now=$(pmset -g custom | awk '/^AC Power/ { ac = 1; next } /^[^ ]/ { ac = 0 } ac && /^ *(low)?powermode / { print $1, $2; exit }')
[ -n "$now" ] || { echo "this Mac says no energy mode for when it is plugged in" >&2; exit 1; }
back() { sudo -n pmset -c "${now% *}" "${now#* }"; }
trap back EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
sudo -n pmset -c "${now% *}" "$mode"
"$@"
