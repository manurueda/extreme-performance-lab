#!/usr/bin/env bash
# Runs experiments one after another and leaves what they said, ready to be published.
#
#   measure.sh OUT LAB EXPERIMENT[=ARM[/ARM]]...
#
# In an arm, a plus sign is a space.
#
# OUT gets, for each one, EXP.md (what cc-report answers), EXP.jsonl (every record, one for each line), EXP.samples.jsonl
# (every sample of every measure) and EXP.log (what cc-bench said). An experiment that ends early is no reason to leave out
# the ones after it: it is said, and this ends with 1.
set -uo pipefail
out="${1:?where to}" lab="${2:?which lab}"
shift 2
mkdir -p "$out"
bad=0
for one in "$@"; do
  id="${one%%=*}"
  only=()
  if [ "$id" != "$one" ]; then
    IFS=/ read -ra arms <<< "${one#*=}"
    for arm in "${arms[@]}"; do only+=(--only "${arm//+/ }"); done
  fi
  echo "::group::$id"
  began=$SECONDS
  # Whoever looks for what went wrong there has only what this leaves, and nobody real said anything in it.
  cc-bench --lab "$lab" run "$id" --keep-conversation ${only[@]+"${only[@]}"} 2>&1 | tee "$out/$id.log" | tail -n 400
  code=${PIPESTATUS[0]}
  echo "::endgroup::"
  echo "$id ended with $code after $((SECONDS - began)) s"
  [ "$code" -eq 0 ] || { echo "::warning::$id ended with $code"; bad=1; }
  cc-report --lab "$lab" --markdown experiment "$id" > "$out/$id.md" || { echo "::warning::cc-report says nothing of $id"; bad=1; }
  python3 "$(dirname "$0")/collect.py" "$lab" "$id" "$out" || bad=1
  cat "$out/$id.md" >> "${GITHUB_STEP_SUMMARY:-/dev/null}"
done
exit "$bad"
