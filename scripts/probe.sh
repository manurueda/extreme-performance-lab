#!/usr/bin/env bash
# Not for the repository: what somebody tries by hand who did not write the program.
set -uo pipefail
here="$PWD/scripts/tester"
out="$PWD/target/tester"
mkdir -p "$out"
export PYTHONDONTWRITEBYTECODE=1
part() { printf '\n\n======== %s\n' "$*"; }

part "in the background"
start=$SECONDS
(cd "$here" && python3 t_hand.py > "$out/hand" 2>&1) &
(cd "$here" && python3 t_edges.py > "$out/edges" 2>&1) &
(cd "$here" && python3 t_outside.py > "$out/outside" 2>&1) &
(cd "$here" && python3 t_prices.py > "$out/prices" 2>&1) &
wait
(cd "$here" && python3 t_private.py > "$out/private" 2>&1) &
(cd "$here" && python3 t_screens.py 5000..5012 > "$out/screens-1" 2>&1) &
(cd "$here" && ZQ_AGENTS=70 ZQ_ROUNDS=30 ZQ_TOOLS=25 python3 t_screens.py 6000..6004 > "$out/screens-2" 2>&1) &
(cd "$here" && ZQ_BASE=1793340000000 ZQ_TZ=America/New_York python3 t_screens.py 7000..7010 --odd > "$out/screens-3" 2>&1) &
wait
zone() { (cd "$here/oracle" && ZQ_TZ="$1" ZQ_BASE="$2" python3 compare.py cc-past "$3" --small > "$out/zone-$4" 2>&1); }
zone America/New_York 1793000000000 9000..9012 1 &  # 2026-10-26, and on 2026-11-01 the clock goes back
zone Europe/Madrid 1774300000000 9100..9112 2 &     # 2026-03-23, and on 2026-03-29 it goes forward
zone Australia/Lord_Howe 1790500000000 9200..9212 3 & # 2026-09-27, and on 2026-10-04 it goes half an hour forward
zone Asia/Kathmandu 1796119200000 9300..9306 4 &
wait
zone Africa/Cairo 1776500000000 9400..9412 5 &      # 2026-04-18, and on 2026-04-24 there is no midnight
zone America/Santiago 1788100000000 9500..9512 6 &  # 2026-08-30, and on 2026-09-06 there is no midnight
zone Pacific/Kiritimati 1796119200000 9600..9606 7 &
wait
(cd "$here" && python3 t_race.py > "$out/race" 2>&1)
echo "it took $((SECONDS - start)) s"

for name in hand edges outside prices private screens-1 screens-2 screens-3 zone-1 zone-2 zone-3 zone-4 zone-5 zone-6 zone-7 race; do
  part "$name"
  head -c 60000 "$out/$name"
done

part "pages in a real Chrome"
(cd "$here" && python3 pages.py "$out/pages")
(cd "$here" && timeout 300 python3 t_chrome.py "$out"/pages/*.html)
part "the pages, for somebody to look at"
(cd "$out/pages" && tar czf - ./*.html | base64 -w 200 | sed 's/^/PAGES /')
