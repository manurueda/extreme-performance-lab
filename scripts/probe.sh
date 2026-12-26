#!/usr/bin/env bash
# Not for the repository: many more sessions than the first time.
set -uo pipefail
here="$PWD/scripts/w1"
mkdir -p target/w1
( python3 "$here/compare.py" cc-past 1000..1120; python3 "$here/compare.py" cc-past 5000..5060 --many ) > target/w1/1 2>&1 &
( python3 "$here/compare.py" cc-past 2000..2250 --small ) > target/w1/2 2>&1 &
( python3 "$here/compare.py" cc-past 3000..3300 --small --odd; python3 "$here/compare.py" cc-past 6000..6100 --small --odd --many ) > target/w1/3 2>&1 &
( python3 "$here/compare.py" cc-past 4000..4100 --odd ) > target/w1/4 2>&1 &
wait
head -n 60 target/w1/1 target/w1/2 target/w1/3 target/w1/4
