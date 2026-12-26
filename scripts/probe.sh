#!/usr/bin/env bash
# Breaks one thing at a time, and says which tests notice. Not part of anything that is delivered.
set -uo pipefail
export PROPTEST_MAX_SHRINK_ITERS=0
folder="$(mktemp -d)"
if [ -f scripts/asks ]; then
  echo "== strange sessions"
  timeout 300 python3 -B scripts/strange.py check "$folder/strange" 2>&1
  timeout 120 python3 -B scripts/strange.py say "$folder/strange" 2>&1
  echo "== by chance"
  for seed in 1 2 3; do timeout 200 python3 -B scripts/chance.py "$folder/chance$seed" 120 "$seed" 2>&1; done
fi
[ -d "$folder/strange" ] || python3 -B scripts/strange.py check "$folder/strange" > /dev/null 2>&1
python3 -B scripts/strange.py dump "$folder/strange" > "$folder/good" 2>&1
echo "== breaks"
began="$SECONDS"
for number in $(cat scripts/which); do
  if [ "$((SECONDS - began))" -gt "${LIMIT:-960}" ]; then echo "left $number"; continue; fi
  now="$SECONDS"
  filter='package(cc-past) and not test(it_fits_in_a_telephone)'
  if [ "$number" -ge 270 ] && [ "$number" -lt 300 ]; then filter='package(cc-past)'; fi
  if [ "$number" -ge 900 ] || [ "$number" = 0 ]; then filter='package(cc-past) or package(lab-trace)'; fi
  CC_PAST_BREAK="$number" cargo --config .github/cargo.toml --color never nextest run $PACKAGES --locked --profile broken \
    --color never --max-fail 6 -E "$filter" > "$folder/said" 2>&1
  code=$?
  git clean -fdq crates
  git checkout -q -- crates
  names="$(sed -E 's/\x1b\[[0-9;]*m//g' "$folder/said" | grep -E '^ *(FAIL|TIMEOUT|ABORT|SIG[A-Z]+|TMT|LEAK-FAIL) ' \
    | sed -E 's/^[^]]*\] *//; s/^\( *[0-9]+\/[0-9]+\) *//; s/^cc-past(::)?//' | sort -u | tr '\n' ';')"
  count="$(printf '%s' "$names" | tr -cd ';' | wc -c)"
  seen=""
  if [ "$count" -le 1 ]; then
    CC_PAST_BREAK="$number" timeout 120 python3 -B scripts/strange.py dump "$folder/strange" > "$folder/bad" 2>&1
    seen="strange: $(diff "$folder/good" "$folder/bad" | grep -c '^>') differ: $(diff "$folder/good" "$folder/bad" \
      | grep '^>' | cut -d' ' -f4- | head -4 | tr '\n' ',')"
  fi
  echo "$number | $code | $count | $names | $((SECONDS - now)) s | $seen"
  if [ "$number" = 0 ] || { [ "$code" != 0 ] && [ "$count" = 0 ]; }; then tail -n 25 "$folder/said"; fi
done
echo "== it took $((SECONDS - began)) s"
exit 0
