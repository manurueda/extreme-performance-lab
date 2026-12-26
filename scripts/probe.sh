#!/usr/bin/env bash
# Only for a review, and not to be kept: what src/time and --no-names say, against somebody else's account.
set -uo pipefail
here=scripts/rev2
case "$(cat $here/what)" in
  numbers)
    python3 $here/check.py hand
    python3 $here/check.py truth 500 12
    python3 $here/check.py truth 200 40
    python3 $here/check.py weird 20000
    echo "--- days"
    time python3 $here/days.py
    rev2 dates 2026-12-01 " 2026-12-01" 2026-12-01T10:00 "2026-12-01 10:00" 2026-12-01T10 2026-12-01T24:00 2026-12-01T10:00Z 2026-12-01T10:00+02:00 \
      "2026-12-01T10:00[Europe/Madrid]" "2026-12-01T10:00+01:00[Europe/Madrid]" 20261201 2026-12 2026-W49-2 2026-335 9999-12-31 1969-12-31 1970-01-01 0000-01-01 -000001-01-01 \
      2026-02-30 2026-03-08T02:30 2026-11-01T01:30 T10:00 10:00 hoy "" 2026-12-01T10:00:00.123456789 +002026-12-01 "2026-12-01[America/New_York]" "2026-12-01T10:00:60" 2>&1
    echo "--- names"
    python3 $here/leaks.py
    echo "--- speed"
    cargo --config .github/cargo.toml build --release -p cc-past --bins --locked 2>&1 | tail -1
    /usr/bin/time -v target/release/rev2 speed 2>&1 | grep -E "stretches|Maximum|Elapsed|panick|overflow"
    echo "with what the tests check too (overflow of the numbers):"
    timeout 300 rev2 speed 2>&1 | tail -12
    ;;
  joined)
    python3 $here/check.py hand
    python3 $here/check.py money
    python3 $here/leaks.py
    python3 $here/check.py weird 20000
    python3 $here/check.py truth 500 12
    python3 $here/check.py truth 200 40
    echo "--- with what I propose"
    BROKEN=90 python3 $here/check.py hand
    BROKEN=90 python3 $here/check.py truth 500 12
    ;;
  last)
    python3 $here/check.py hand
    python3 $here/check.py truth 500 12
    python3 $here/check.py truth 200 40
    ;;
  broken)
    python3 $here/check.py hand
    python3 $here/check.py money
    python3 $here/leaks.py
    python3 $here/check.py weird 20000
    echo "--- with what I propose"
    BROKEN=90 python3 $here/check.py hand
    BROKEN=90 python3 $here/check.py truth 500 12
    BROKEN=90 python3 $here/check.py truth 200 40
    BROKEN=90 python3 $here/check.py weird 20000
    BROKEN=90 timeout 300 rev2 speed 2>&1 | tail -12
    echo "--- broken"
    python3 $here/broken.py 18
    ;;
esac
