#!/usr/bin/env bash
# Which packages a change can break, as arguments for Cargo: those that it touches, and whoever uses them.
#   .github/affected.sh [BASE]
set -euo pipefail
base="$(git merge-base "${1:-origin/main}" HEAD)"
touched="$(git diff --name-only "$base" HEAD | sed -nE 's#^crates/([^/]+)/.*#\1#p' | sort -u)"
if [ -z "$touched" ]; then
  echo --workspace
  exit
fi
cargo metadata --format-version 1 --no-deps --locked | jq -r --arg touched "$touched" '
  [.packages[] | {name, uses: [.dependencies[] | select(.path) | .name]}] as $all
  # These, whoever uses one of them, whoever uses those, and so on until there are no more.
  | def everybody: . as $some
      | ($some + [$all[] | select(any(.uses[]; IN($some[]))) | .name] | unique) as $more
      | if ($more | length) == ($some | length) then $some else $more | everybody end;
    ($touched | split("\n") | map(select(IN($all[].name))) | unique | everybody)
  | if length == 0 then "--workspace" else map("-p " + .) | join(" ") end'
