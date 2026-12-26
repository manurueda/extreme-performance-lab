#!/usr/bin/env bash
# What a reviewer tries by hand. It is not a part of the work.
export PYTHONDONTWRITEBYTECODE=1
cd "$(dirname "$0")/probe" || exit 1
python3 say.py looks behind resumed first_time wrong dates 2>&1
python3 say.py documents 2>&1
echo; echo "######## 9. Random sessions, next to a reference written from the words of the request"
python3 fuzz.py 75 2>&1
echo; echo "######## 10. Time and memory, with --release"
(cd ../.. && cargo build --release -p cc-past --locked -q)
python3 size.py "$PWD/../../target/release/cc-past" 2>&1
echo; echo "######## 11. Pages"
python3 pages.py 15 2>&1
exit 0
