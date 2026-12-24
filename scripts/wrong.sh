#!/usr/bin/env bash
# Proves that the checks of a task reject the wrong solutions that are in its folder `wrong/`.
#
#   scripts/wrong.sh fixtures/EP-01...
#
# Each one is a patch over the beginning, like the reference. If there is a line `Rejected by: one check, another` before
# the patch, exactly those checks have to fail: one that does not even compile proves nothing. CC_BENCH says which
# cc-bench to use. It ends with 0 if all are rejected, 1 if one is not, and 2 if it could not look.
set -euo pipefail
bench="${CC_BENCH:-target/debug/cc-bench}"
[ $# -gt 0 ] || { echo "which tasks? scripts/wrong.sh fixtures/EP-01" >&2; exit 2; }
scratch="$(mktemp -d)"
trap 'rm -rf "${scratch:?}"' EXIT
bad=0
for task in "$@"; do
  name="$(basename "$task")"
  for patch in "$task"/wrong/*.patch; do
    [ -e "$patch" ] || { echo "BAD  $name has no wrong solutions"; bad=1; continue; }
    # The same task, but with this one as its reference.
    copy="$scratch/$name-$(basename "$patch" .patch)"
    cp -R "$task" "$copy"
    reference="$(sed -nE 's/^reference = "(.*)"$/\1/p' "$task/task.toml")"
    cp "$patch" "$copy/${reference:?}"
    code=0
    "$bench" check --reference-only --json "$copy" >"$scratch/report.json" || code=$?
    [ "$code" -le 1 ] || { echo "cc-bench ended with $code" >&2; exit 2; }
    failed="$(jq -r '[.reference[0][]? | select(.passed | not) | .check] | join(", ")' "$scratch/report.json")"
    wanted="$(sed -nE '/^diff --git /q; s/^Rejected by: (.*)$/\1/p' "$patch")"
    if [ -z "$failed" ] || [ "$failed" != "${wanted:-$failed}" ]; then
      echo "BAD  $name $(basename "$patch"): rejected by [$failed]${wanted:+, and it should be by [$wanted]}"
      jq -r '.problems[]' "$scratch/report.json" | tail -n 60
      bad=1
    else
      echo "good $name $(basename "$patch"): rejected by $failed"
    fi
    rm -rf "${copy:?}"
  done
done
exit "$bad"
