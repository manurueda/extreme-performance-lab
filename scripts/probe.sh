#!/usr/bin/env bash
# What somebody who has just arrived gets, command by command, the third time. This file is not delivered.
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
grep -n -A6 'cc-past list' "$first"
tail -n 3 "$first"
section "Every command that a document shows"
python3 scripts/check_commands.py 2>&1 | tail -n 6
python3 scripts/check_docs.py

section "Somebody who has not used Claude Code yet"
run cc-past list
run cc-past cost --by day
run cc-past show 5f3c
run cc-past list --from /nowhere
run env CLAUDE_CONFIG_DIR=/nowhere cc-past list
mkdir -p "$(dirname "$first")/empty/projects"
run cc-past list --from "$(dirname "$first")/empty"

world="$(mktemp -d)"
python3 scripts/probe_world.py "$world"
export HOME="$world/home" TZ=UTC
export RUSTUP_HOME=/home/runner/.rustup CARGO_HOME=/home/runner/.cargo
mkdir -p "$world/code/shop"
kept() { (cd "$HOME/.claude" && find . -type f -exec sha256sum {} + | sort | sha256sum; find . | wc -l); }
before="$(kept)"

section "In the repository, which is the lab, as README.md says"
run cc-past list
git status --porcelain

section "From every folder, as the README of cc-past says"
cd "$world/code/shop"
run cc-past list --limit 1
cc-lab init ~/lab | grep -E "prices|note|lab is"
export CC_LAB_HOME=~/lab    # in the file that your shell reads when it starts
run cc-past list --limit 1
section "And what that does to the rest of the lab, in the repository"
cd "$repo"
env -u CC_LAB_HOME cc-report demo > /dev/null 2>&1; echo "demo: $?"
env -u CC_LAB_HOME cc-report experiment EXP-DEMO 2>&1 | head -n 3
echo "-- and with CC_LAB_HOME"
cc-report experiment EXP-DEMO 2>&1 | head -n 3
env -u CC_LAB_HOME cc-report demo --remove --yes > /dev/null 2>&1
unset CC_LAB_HOME

section "The folder that every user has"
cd "$world/code/shop"
cc-lab init ~/.local/share/cc-lab | grep -E "prices|lab is"
run cc-past list --limit 1
rm -rf "${world:?}/home/.local"

section "With the programs of a release, out of the repository"
mkdir "$world/release"
cp "$repo/target/debug/cc-lab" "$repo/target/debug/cc-past" "$repo/prices.toml" "$world/release/"
cd ~
PATH="$world/release:/usr/bin:/bin" cc-lab init ~/other
ls ~/other
(cd ~/other && PATH="$world/release:/usr/bin:/bin" cc-past list --limit 1)

section "What nobody knows"
cd "$repo"
run cc-past show 01d0
echo; cc-past show 01d0 --json | jq -c 'del(.tokens)'
run cc-past compare 01d0 5f3c
echo; cc-past compare 01d0 5f3c --json | jq -c '.difference'
cc-past page 01d0 --out "$world/old.html" > /dev/null && sed 's/<[^>]*>/ /g' "$world/old.html" | grep -v '^ *$' | sed -n '/^ *Session/,$p' | head -n 24 | tr -s ' \n' ' '; echo
section "Without the file of the main agent"
run cc-past show feed
echo; cc-past show feed --json 2>/dev/null | jq -c 'del(.tokens)'
run cc-past compare feed 5f3c
echo "-- list and cost of that day"
cc-past list --since 2026-12-07 --until 2026-12-07 --json | jq -c '{cost_usd, cost_known_usd, unread_files, elapsed_ms}'
cc-past cost --by day --since 2026-12-07 --until 2026-12-07 --json | jq -c .
run cc-past cost --by day --since 2026-12-07 --until 2026-12-07

section "What was summed up"
run cc-past list --since 2026-12-08 --until 2026-12-08
run cc-past cost --by day --since 2026-12-08 --until 2026-12-08
cc-past list --since 2026-12-08 --until 2026-12-08 --json | jq -c '{summaries, cost_usd, requests}'

section "A name that cannot be one"
run cc-past show b0bb
run cc-past show b0bb --no-names
run cc-past cost --by model

section "What the README says of the numbers, and its names"
python3 scripts/probe_sums.py
python3 scripts/probe_fields.py prices.toml

section "Without names: how many lines have one"
words='shop|tea|acme|mend|slow test|old notes|cups'
for ask in "list" "show 5f3c" "show b0bb" "cost --by project" "cost --by agent" "compare 5f3c b0bb"; do
  for how in "" "--json"; do
    # shellcheck disable=SC2086
    printf '%s %s: with names %s, without %s\n' "$ask" "$how" \
      "$(cc-past $ask $how 2>&1 | grep -c -i -E "$words")" "$(cc-past $ask $how --no-names 2>&1 | grep -c -i -E "$words")"
  done
done
cc-past page b0bb --no-names --out "$world/shown.html" > /dev/null
echo "page: $(grep -c -i -E "$words" "$world/shown.html")"
section "The page"
python3 - "$world/shown.html" <<'PY'
import base64, hashlib, re, sys
text = open(sys.argv[1]).read()
style = re.search(r"<style>(.*?)</style>", text, re.DOTALL)[1]
said = re.search(r"style-src '(sha256-[^']+)'", text)[1]
print("its style is the one that its policy lets in:", said == "sha256-" + base64.b64encode(hashlib.sha256(style.encode()).digest()).decode())
print("style in a tag:", len(re.findall(r"<[^>]+ style=", text)), " script:", text.count("<script"), " addresses:", len(re.findall(r"https?://", text)))
PY

section "A line of more than 32 MiB"
mkdir -p "$world/large/projects/-odd"
python3 - "$world" <<'PY'
import json, sys
one = {"type": "user", "uuid": "u1", "timestamp": "2026-12-01T10:00:00.000Z", "cwd": "/home/ana/odd", "promptSource": "typed", "message": {"role": "user", "content": "go"}}
two = {"type": "assistant", "uuid": "u2", "timestamp": "2026-12-01T10:00:05.000Z", "message": {"id": "m1", "model": "claude-opus-5-6", "content": [{"type": "text", "text": "x"}], "usage": {"input_tokens": 1}}}
with open(sys.argv[1] + "/large/projects/-odd/1a49e000.jsonl", "w") as out:
    out.write(json.dumps(one) + "\n" + json.dumps({**two, "uuid": "u3", "more": "x" * (33 << 20)}) + "\n" + json.dumps(two) + "\n")
PY
run cc-past list --from "$world/large"

section "It changes nothing there"
[ "$before" = "$(kept)" ] && echo "the same" || echo "SOMETHING CHANGED"

section "Help"
run cc-past --help
run cc-past show --help
section "Links in the comments"
export HOME=/home/runner
RUSTDOCFLAGS="-D warnings -A rustdoc::private-intra-doc-links" cargo --config .github/cargo.toml doc -p cc-past -p lab-core -p lab-trace -p cc-report -p cc-lab -p cc-audit -p cc-mcp --no-deps --document-private-items --locked 2>&1 | tail -n 3
exit 0
