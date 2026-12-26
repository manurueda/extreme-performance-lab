#!/usr/bin/env bash
# What somebody who has just arrived gets, command by command, the second time. This file is not delivered.
set -uo pipefail
repo="$PWD"
cargo --config .github/cargo.toml build --bins --locked -p cc-past -p cc-lab 2>&1 | tail -2
export PATH="$repo/target/debug:$PATH"
section() { printf '\n######## %s\n' "$*"; }
run() { printf '\n$ %s\n' "$*"; "$@"; echo "-- ended with $?"; }

section "The programs that a release brings"
python3 scripts/package.py --list | tr '\n' ' '; echo
world="$(mktemp -d)"
python3 scripts/probe_world.py "$world"
export HOME="$world/home" TZ=UTC
export RUSTUP_HOME=/home/runner/.rustup CARGO_HOME=/home/runner/.cargo
mkdir -p "$world/code/shop"
kept() { (cd "$HOME/.claude" && find . -type f -exec sha256sum {} + | sort | sha256sum; find . | wc -l); }
before="$(kept)"

section "A lab that cc-lab init has just made"
run cc-lab init "$world/lab" --from "$repo"
ls "$world/lab"
cd "$world/lab"
run cc-past list --limit 1

section "The prices in the folder that every user has, from the folder of a project"
cd "$world/code/shop"
mkdir -p "$HOME/.local/share/cc-lab"
cp "$repo/crates/cc-past/prices.toml" "$HOME/.local/share/cc-lab/"
run cc-past list --limit 1
section "And then in the repository, which has a lab.toml and no prices"
cd "$repo"
run cc-past list --limit 1
cd "$world/code/shop"

section "An old session next to a new one"
run cc-past compare 01d0 5f3c
echo; cc-past compare 01d0 5f3c --json 2>/dev/null | jq -c '.difference'
run cc-past cost --by day --project tea

section "The newest first"
run cc-past list
run cc-past list --limit 3
section "Only one day"
run cc-past list --since 2026-12-05 --until 2026-12-05
run cc-past cost --by project --since 2026-12-05 --until 2026-12-05
run cc-past list --project SHOP --limit 1

section "By the name that its person gave it"
run cc-past show mend-the-shop

section "What the README says of the numbers"
python3 "$repo/scripts/probe_sums.py"

section "Without names: how many lines have one"
for words in "list" "show 5f3c" "cost --by project" "cost --by agent" "compare 5f3c 77ab"; do
  for how in "" "--json"; do
    # shellcheck disable=SC2086
    printf '%s %s: with names %s, without %s\n' "$words" "$how" \
      "$(cc-past $words $how 2>&1 | grep -c -i -E 'shop|tea|acme|mend|slow test|old notes')" \
      "$(cc-past $words $how --no-names 2>&1 | grep -c -i -E 'shop|tea|acme|mend|slow test|old notes')"
  done
done
cc-past page 5f3c --no-names --out "$world/shown.html" > /dev/null
echo "page: $(grep -c -i -E 'shop|tea|acme|mend|slow test' "$world/shown.html")"

section "Where the sessions are"
for from in "$HOME/.claude" "$HOME/.claude/projects" "$HOME/.claude/projects/-home-ana-tea"; do
  printf '%s: ' "${from#"$HOME"}"; cc-past list --from "$from" --json 2>/dev/null | wc -l
done
mkdir "$world/other" && cp -R "$HOME/.claude/projects" "$world/other/"
printf 'CLAUDE_CONFIG_DIR: '; env HOME=/nowhere CLAUDE_CONFIG_DIR="$world/other" cc-past list --json 2>/dev/null | wc -l

section "It changes nothing there"
[ "$before" = "$(kept)" ] && echo "the same" || echo "SOMETHING CHANGED"

section "A file that nobody can read"
chmod 000 "$HOME/.claude/projects/-home-ana-shop/77ab2222-bbbb-4bbb-8bbb-0000000000e2.jsonl"
run cc-past list
run cc-past show 77ab
exit 0
