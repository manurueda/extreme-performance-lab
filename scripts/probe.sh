#!/usr/bin/env bash
# Not for the repository: what somebody tries by hand who did not write the program.
set -uo pipefail
here="$PWD/scripts/tester"
out="$PWD/target/tester"
fast="$PWD/target/release/cc-past"
mkdir -p "$out"
export PYTHONDONTWRITEBYTECODE=1
part() { printf '\n\n======== %s\n' "$*"; }

part "the words of the request"
(cd "$here" && python3 t_letter.py 2>&1)
CC_LAB_HOME="" HOME=/tmp cc-past list; echo "an empty CC_LAB_HOME: $?"
ls /usr/share/zoneinfo/EST5EDT 2>&1 | head -1
TZ=EST5EDT date

cargo build --release --locked -q -p cc-past
part "a session that goes on"
(cd "$here" && python3 t_live.py "$fast" 2>&1)
part "speed"
(cd "$here" && python3 t_speed.py "$fast" "$out/speed" 2>&1)

part "pages, with the letters of an Android telephone"
sudo apt-get install -y -qq fonts-roboto-unhinted > /dev/null 2>&1 || sudo apt-get install -y -qq fonts-roboto > /dev/null 2>&1
fc-list | grep -ci roboto
(cd "$here" && python3 pages.py "$out/pages" && python3 t_page_more.py "$out/pages")
for name in "$out"/pages/*.html; do sed -i 's/font: 14px\/1.45 system-ui,/font: 14px\/1.45 Roboto,/' "$name"; done
grep -c "1.45 Roboto," "$out/pages/clock.html"
(cd "$here" && timeout 300 python3 t_chrome.py "$out"/pages/*.html | grep -v "asked for")
part "the pages, for somebody to look at"
(cd "$out/pages" && tar czf - ./clock.html | base64 -w 200 | sed 's/^/PAGES /')
