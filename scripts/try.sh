#!/usr/bin/env bash
# Tests what is committed here on the machines of GitHub, with Linux, waits, and says only what failed.
#
#   scripts/try.sh NAME           what the change can break
#   scripts/try.sh NAME+quick     only the packages that it touches, and what scripts/probe.sh prints. Two or three minutes
#   scripts/try.sh NAME+stack     in its place, the stack of deploy/, if it changed since the last time
#   scripts/try.sh NAME+release   in its place, building and packing the programs
#   scripts/try.sh NAME+e2e       in its place, the real Claude Code against the simulated provider
#   scripts/try.sh NAME+real      in its place, cc-mcp, cc-index and cc-remote with servers, tools and libraries of others
#   scripts/try.sh NAME+measure   in its place, everything that can be measured there for nothing. It takes hours
#   scripts/try.sh NAME+look      in its place, what the programs say on a Mac. Those are few, so as seldom as possible.
#                                 NAME+look-windows--keys asks only those two questions of .github/mac-look.sh
#
# It ends with 0 if everything passed. It pushes to the branch try/NAME, which is yours alone: whatever was there goes.
set -euo pipefail
name="${1:?which name? scripts/try.sh NAME}"
case "$name" in
  *+quick) workflow=quick.yml ;;
  *+stack) workflow=stack.yml ;;
  *+release) workflow=release.yml ;;
  *+e2e) workflow=e2e.yml ;;
  *+real) workflow=real-tools.yml ;;
  *+measure*) workflow=measure.yml ;;
  *+look*) workflow=mac-look.yml ;;
  *) workflow=try.yml ;;
esac
sha="$(git rev-parse HEAD)"
repo="$(gh repo view --json nameWithOwner --jq .nameWithOwner)"
if git merge-base --is-ancestor HEAD origin/main; then
  echo "there is nothing here that is not on main: commit first" >&2
  exit 2
fi
[ -z "$(git status --porcelain --untracked-files=no)" ] || echo "warning: what is not committed is not tested" >&2
git push --quiet --force origin "HEAD:refs/heads/try/$name" 2> >(grep -v '^remote:' >&2)

run=""
# GitHub does not know a new workflow until it has started it once, and that is no reason to stop.
for turn in $(seq 30); do
  run="$(gh api -X GET "repos/$repo/actions/workflows/$workflow/runs" -f head_sha="$sha" -f branch="try/$name" -F per_page=1 \
    --jq '.workflow_runs[0].id // empty' 2> /dev/null || true)"
  # What `gh` prints when there is an error is not a number.
  [[ "$run" =~ ^[0-9]+$ ]] && break
  run=""
  # Some start only when certain files change, or when a commit is new there. But somebody has asked for this one.
  if [ "$turn" = 10 ]; then gh workflow run "$workflow" --ref "try/$name" > /dev/null 2>&1 || true; fi
  sleep 4
done
[ -n "$run" ] || { echo "GitHub has not started anything for $sha" >&2; exit 2; }
echo "https://github.com/$repo/actions/runs/$run" >&2

# One question every 20 seconds: everybody who works here shares the 5,000 that GitHub answers in an hour.
while :; do
  state="$(gh api "repos/$repo/actions/runs/$run" --jq '.status + " " + (.conclusion // "")' || true)"
  case "$state" in completed*) break ;; esac
  sleep 20
done
echo "${state#completed }"
if [ "$workflow" = quick.yml ]; then
  # What the programs said to whoever tried them by hand, also when everything passed.
  gh run view "$run" --repo "$repo" --log | awk -F'\t' '$2 == "Probe"' | cut -f3- | sed -E 's/^[0-9T:.-]+Z //; s/\x1b\[[0-9;]*m//g' \
    | sed '/##\[group\]/,/##\[endgroup\]/d' | grep -vE '^(##\[|\s*(Compiling|Checking|Finished) )' | tail -n "${TRY_LINES:-150}" || true
fi
[ "$state" = "completed success" ] && exit 0
# Without the names of the job and of the step, and without the time, which are at the beginning of every line.
gh run view "$run" --repo "$repo" --log-failed | cut -f3- | sed -E 's/^[0-9T:.-]+Z //; s/\x1b\[[0-9;]*m//g' \
  | grep -vE '^(##\[|\s*(Compiling|Checking|Downloading|Downloaded|Fresh) )' | tail -n "${TRY_LINES:-150}"
exit 1
