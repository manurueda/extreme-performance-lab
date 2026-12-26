#!/usr/bin/env bash
# What is tried by hand. It is not a part of the change.
cd "$(dirname "$0")/.."
export PYTHONDONTWRITEBYTECODE=1
python3 scripts/probe/mutants.py 1500 'text-last' 'pipe-is-opened' 'half-is-never-broken' 'no-id-no-request' 'model-first' 'call-twice' 'launchers-of-meta' 'request-at-last' 'unread-is-nothing' 'newest-by-end' 'closed-project-unsaid' 'no-busy-no-day' 'large-first-not' 'round-by-clock' 'round-ends-before' 'tie-last' 'cache-not-in-parts' 'cache-short-only' 'parent-keeps-its-name' 'never-ended-is-no-time' 'waited-not-longest' 'w: caveat-is-words' 'new: moved-folder-not-heard' 'w: copy-keeps-launches' 'w: any-effort' 'w: bounds-of-all' 'w: rounds-without-time' 'w: round-cost-of-unread' 'w: difference-no-summaries' 2>&1
exit 0
