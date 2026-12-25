#!/usr/bin/env bash
# What .github/workflows/real-model.yml does with the real model.
#
#   real.sh run OUT [OPTION]...   runs EXPERIMENTS, only with the arms and tasks in ONLY, with these options of cc-bench
#   real.sh keep OUT              puts together what came out, unless the login is in it
#
# LIMIT_USD is for everything that is in this lab, and UNTIL is when it has to be over, in seconds since 1970.
set -euo pipefail
what="${1:?run or keep}" out="${2:?where to}"
shift 2
mkdir -p "$out" data/runs
shopt -s nullglob

case "$what" in
  run)
    # An empty one is none.
    [ -n "${ANTHROPIC_API_KEY-}" ] || unset ANTHROPIC_API_KEY
    [ -n "${CLAUDE_CODE_OAUTH_TOKEN-}" ] || unset CLAUDE_CODE_OAUTH_TOKEN
    if [ -z "${ANTHROPIC_API_KEY-}${CLAUDE_CODE_OAUTH_TOKEN-}" ]; then
      echo "::error::the environment real-model has no login. The first lines of its workflow say how to give it"
      exit 1
    fi
    # A run that does not say what it cost counts as much as the dearest one.
    left="$(python3 - "$LIMIT_USD" data/runs/*/run.json << 'END'
import json, sys
costs = [json.load(open(file))["cost_usd"] for file in sys.argv[2:]]
known = [cost.get("known", cost.get("estimated", {}).get("value")) for cost in costs if "unknown" not in cost]
print(f"{float(sys.argv[1]) - sum(known) - max(known, default=0) * (len(costs) - len(known)):.2f}")
END
    )"
    seconds=$((UNTIL - $(date +%s)))
    echo "$left USD and $seconds s are left"
    case "$left" in -* | 0.00) echo "::warning::the money is spent"; exit 0 ;; esac
    [ "$seconds" -gt 60 ] || { echo "::warning::the time is over"; exit 0; }
    read -ra experiments <<< "$EXPERIMENTS"
    IFS=, read -ra names <<< "${ONLY-}"
    for name in ${names[@]+"${names[@]}"}; do experiments+=(--only "$name"); done
    # When the time is over this is a Ctrl-C, so that the last run is written down too. GitHub would only kill it.
    (
      timeout --signal=INT --kill-after=3m "$seconds" \
        cc-bench run "${experiments[@]}" "$@" --spend --limit-usd "$left" --without-permissions 2>&1 \
        | tee -a "$out/said.log"
    ) &
    running=$! code=0
    # If somebody cancels, GitHub tells this shell alone, and some seconds later it kills everybody. With a Ctrl-C,
    # cc-bench writes down the run that it was in, and what it cost.
    trap 'pkill -INT -x cc-bench || true' INT
    trap '' TERM
    wait "$running" || code=$?
    # The signal ends that wait, and not the runs.
    while kill -0 "$running" 2> /dev/null; do wait "$running" || code=$?; done
    trap - INT TERM
    # That there is no more money or time is how this ends, and nobody's mistake. 124 is the time.
    if [ "$code" -ne 0 ]; then
      why="$(grep 'it ended early: ' "$out/said.log" | tail -n 1)" || true
      case "$code$why" in
        124* | *"USD are spent"* | *"limit of what may be spent"*) echo "::warning::${why:-the time is over}" ;;
        *) exit "$code" ;;
      esac
    fi
    ;;
  keep)
    records=(data/runs/*/run.json)
    [ "${#records[@]}" -gt 0 ] || { echo "::warning::there is no record"; exit 0; }
    for id in $(jq -r .experiment "${records[@]}" | sort -u); do
      cc-report --markdown experiment "$id" > "$out/$id.md" || echo "::warning::cc-report says nothing of $id"
      python3 "$(dirname "$0")/collect.py" . "$id" "$out"
    done
    # Claude Code can do anything there, also write the login into its work. GitHub hides it in a log, and not in a
    # file.
    for login in "${ANTHROPIC_API_KEY-}" "${CLAUDE_CODE_OAUTH_TOKEN-}"; do
      [ -n "$login" ] || continue
      code=0
      grep -rqF -f <(printf '%s\n' "$login") data "$out" --exclude=runs.tar.gz || code=$?
      # 1 is that it has looked everywhere, and it is not there.
      if [ "$code" -ne 1 ]; then
        echo "::error::the login may be in what was measured, so nothing of it goes out. Take that login away"
        exit 1
      fi
    done
    # The numbers of each run, and the work that it delivered. The conversation of a run goes when it ends, and one
    # that was killed still has its own. So that one stays here.
    tar -czf "$out/runs.tar.gz" "${records[@]%/run.json}"
    ;;
  *) echo "real.sh: run or keep, and not $what" >&2; exit 2 ;;
esac
