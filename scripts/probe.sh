#!/usr/bin/env bash
# What somebody who has just arrived gets, command by command. This file is not delivered.
set -uo pipefail
repo="$PWD"
cargo --config .github/cargo.toml build --workspace --bins --locked 2>&1 | tail -2
export PATH="$repo/target/debug:$PATH"
section() { printf '\n######## %s\n' "$*"; }
run() { printf '\n$ %s\n' "$*"; "$@"; echo "-- ended with $?"; }

section "The first five minutes, as rust.yml types them: no sessions of Claude Code on this machine"
ls -d "$HOME/.claude/projects" 2>&1
first="$(mktemp)"
python3 scripts/first_minutes.py > "$first" 2>&1
echo "first_minutes.py ended with $?"
grep -n -A4 'cc-past list' "$first"
tail -n 8 "$first"
section "Every command that a document shows"
python3 scripts/check_commands.py 2>&1 | tail -n 6

section "Somebody with sessions"
world="$(mktemp -d)"
python3 scripts/probe_world.py "$world"
export HOME="$world/home" TZ=UTC
export RUSTUP_HOME=/home/runner/.rustup CARGO_HOME=/home/runner/.cargo
mkdir -p "$world/code/shop"
section "In the repository, which is the lab, as README.md says"
run cc-past list
section "The same, after copying the prices next to lab.toml"
cp crates/cc-past/prices.toml prices.toml
run cc-past list
git status --porcelain
section "In the folder of a project, where somebody works each day"
cd "$world/code/shop"
run cc-past list --limit 2
run env CC_LAB_HOME="$repo" cc-past list --limit 2
run cc-past --lab "$repo" list --limit 2
run cc-lab past list --limit 2
run cc-lab --lab "$repo" past list --limit 2
section "The commands of its README, one by one"
export CC_LAB_HOME="$repo"
run cc-past list --project shop --since 2026-12-01 --until 2026-12-07 --limit 10
run cc-past show 5f3c
run cc-past cost --by day
run cc-past cost --by project
run cc-past cost --by model
run cc-past cost --by agent
run cc-past compare 5f3c 77ab
run cc-past page 5f3c --out session.html
run cc-past page 5f3c --out session.html --json
run cc-past page 5f3c --out new/session.html
run cc-past page 5f3c --no-names --out shown.html
run cc-past list --no-names
run cc-past show 5f3c --no-names
section "What it says and what it answers in JSON"
(cd "$repo" && python3 scripts/probe_fields.py "$repo/crates/cc-past/prices.toml")
run cc-past cost --by project --json
run cc-past cost --by agent --json
echo; echo '$ cc-past show 01d0 --json'; cc-past show 01d0 --json | jq -c 'del(.tokens)'
run cc-past show 01d0
echo; echo '$ cc-past show 0dd0 --json'; cc-past show 0dd0 --json | jq -c '{project, by_tool, at_once, elapsed_ms}'
run cc-past show 0dd0
section "What is in two sessions"
run cc-past cost --by day --limit 1
run cc-past cost --by project --project shop
section "Whoever asks in another way"
run cc-past show "my title"
run cc-past show
run cc-past cost
run cc-past list --since yesterday
run cc-past list --since 2026-12-01T10:00
run cc-past list --project nothing
run env HOME=/nowhere cc-past list
section "Help"
run cc-past --help
run cc-past list --help
run cc-past show --help
run cc-past cost --help
run cc-past compare --help
run cc-past page --help
section "The page"
echo "PAGE-BEGIN"; gzip -9c session.html | base64 -w 200; echo "PAGE-END"
cd "$repo"
rm -f prices.toml
section "Links in the comments"
unset HOME; export HOME=/home/runner
RUSTDOCFLAGS="-D warnings -A rustdoc::private-intra-doc-links" cargo --config .github/cargo.toml doc -p cc-past -p lab-core -p lab-trace -p cc-report -p cc-lab --no-deps --document-private-items --locked 2>&1 | tail -n 15
exit 0
