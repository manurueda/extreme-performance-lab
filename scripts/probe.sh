#!/usr/bin/env bash
# Runs all that the documents of cc-past show, on invented sessions. It goes before the end.
set -uo pipefail
repo="$PWD"
make="python3 -I $repo/scripts/probe_past.py"
top="$(mktemp -d)"
export TZ=UTC
unset CC_LAB_HOME CLAUDE_CONFIG_DIR

part() { printf '\n@@@ %s\n' "$*"; }
# Types a command, and says what it answers, what it says aside (with !) and how it ends.
t() {
  printf '\n$ %s\n' "$*"
  "$@" > "$top/out" 2> "$top/err"
  local code=$?
  cat "$top/out"
  sed 's/^/! /' "$top/err"
  echo "-- $code"
  cat "$top/out" "$top/err" >> "$top/everything"
}

export HOME="$top/ana"
mkdir -p "$HOME/.claude"
$make example "$HOME/.claude/projects"
find "$HOME" -type f -exec sha256sum {} + | sort > "$top/before"; sleep 1; touch "$top/began"; sleep 1

part help
t cc-past
t cc-past -h
t cc-past --help
for one in list show cost compare page; do t cc-past "$one" --help; done
t cc-past --version
t cc-past help cost

part the examples of the README, in the repository
t cc-past list
t cc-past show 5f3c
t cc-past cost --by project --since 2026-12-01
t cc-past compare 71f5 5f3c
cd "$top" && export CC_LAB_HOME="$repo"
t cc-past page 5f3c --out session.html
ls -l session.html | cut -c1-10
grep -c '<script' session.html
grep -oE '(href|src)="[^"]*"' session.html | sort | uniq -c | head
t cc-past cost --by day
t cc-past cost
t cc-past cost --by model
t cc-past cost --by agent
t cc-past show 71f5
t cc-past show c04d

part json
t cc-past list --json
t cc-past show 5f3c --json
t cc-past cost --by project --json
t cc-past compare 71f5 5f3c --json
t cc-past page 5f3c --out session.html --json

part without names
t cc-past --no-names list
t cc-past show 5f3c --no-names
t cc-past cost --by project --no-names
t cc-past cost --by agent --no-names
t cc-past page 5f3c --no-names --out numbers.html

part the numbers
python3 -I - <<'PY'
import json, subprocess
def ask(*words):
    said = subprocess.run(["cc-past", *words, "--json"], capture_output=True, text=True)
    return [json.loads(line) for line in said.stdout.splitlines()]
for one in ask("list"):
    whole = ask("show", one["session"])[0]
    same = {key: whole.get(key) == value for key, value in one.items()}
    path, at_once = sum(x["ms"] for x in whole["path"]), sum(x["ms"] for x in whole["at_once"])
    print(one["session"][:4], "list = show:", all(same.values()),
          "| working + waiting = elapsed:", one["working_ms"] + one["waiting_ms"] == one["elapsed_ms"],
          "| path = working:", path == one["working_ms"], "| at_once = elapsed:", at_once == one["elapsed_ms"],
          "| path of the agents = working:", sum(x["path_ms"] for x in whole["by_agent"]) == one["working_ms"],
          "| working of the agents:", sum(x["working_ms"] for x in whole["by_agent"]), ">=", one["working_ms"],
          "| cost of agents, of rounds:", *(round(sum(x["cost_usd"] for x in whole[by]) - one["cost_usd"], 12) for by in ("by_agent", "by_round")),
          "| most_at_once:", one["most_at_once"], [x["most"] for x in whole["at_once"]], "agents:", one["agents"], "rows:", len(whole["by_agent"]))
    print("  rounds:", [(x["n"], x["started"][11:19], x["ended"][11:19], x["working_ms"], x["waiting_ms"]) for x in whole["by_round"]])
    print("  keys:", *(f"{by}: {' '.join(whole[by][0])};" for by in ("by_round", "by_agent", "by_tool", "at_once", "path") if whole[by]))
print("cost keys:", " ".join(ask("cost")[0]))
one = ask("compare", "71f5", "5f3c")[0]
print("difference = second less first:", {key: one["difference"][key] == one["b"][key] - one["a"][key] for key in one["difference"] if isinstance(one["a"].get(key), int)}, "keys:", " ".join(one["difference"]))
PY

part where the prices are
unset CC_LAB_HOME
mkdir -p "$top/nowhere" && cd "$top/nowhere"
t cc-past list
t cc-past cost
t cc-past show c04d
t cc-past --lab "$repo" list --limit 1
CC_LAB_HOME="$repo" t cc-past list --limit 1
t cc-past --prices "$repo/prices.toml" list --limit 1
t cc-lab init "$top/lab" --from "$repo"
ls "$top/lab"
t cc-past --lab "$top/lab" list --limit 1
cp "$repo/prices.toml" "$top/lab/"
t cc-past --lab "$top/lab" list --limit 1
cd "$top/lab/experiments" && t cc-past list --limit 1
cd "$top/nowhere"
CC_LAB_HOME="$repo" t cc-lab past list --limit 1

part a table of prices
awk '/^```toml/{on=1;next} /^```/{on=0} on' "$repo/crates/cc-past/README.md" > readme.toml
wc -l < readme.toml
mkdir odd && $make odd "$PWD/odd/projects"
t cc-past --from odd --prices readme.toml show ab77
t cc-past --from odd --prices readme.toml show ab77 --json
t cc-past --prices readme.toml cost --by model
printf '[claude-opus-5-6]\ninput = 4.0\noutput = 20.0\n' > short.toml
t cc-past --prices short.toml list
printf '[claude-opus-5-6]\ninput = -4.0\noutput = 20.0\ncache_read = 1\ncache_write_5m = 1\ncache_write_1h = 1\n' > less.toml
t cc-past --prices less.toml list
printf '[claude-opus-5-6]\ninput = cheap\n' > word.toml
t cc-past --prices word.toml list
printf '["us.anthropic.claude-opus-5-6-v1:0"]\ninput = 4\noutput = 20\ncache_read = 0.2\ncache_write_5m = 5\ncache_write_1h = 8\nnote = "mine"\n' > quoted.toml
t cc-past --from odd --prices quoted.toml cost --by model
: > empty.toml
t cc-past --prices empty.toml list --limit 1
t cc-past --prices nothing.toml list
mkdir badlab && printf 'x = 1\n' > badlab/prices.toml
t cc-past --lab badlab list
printf 'what = 1\n' > badlab/lab.toml
t cc-past --lab badlab list
export CC_LAB_HOME="$repo"

part how many
mkdir many && $make many "$PWD/many/projects"
t cc-past --from many list
cc-past --from many list --json | wc -l
t cc-past --from many list --limit 2
t cc-past --from many list --limit 30
script -qec "cc-past --from many list" /dev/null | tail -n 5
t cc-past --from many list --limit 0
t cc-past --from many cost --limit 2
t cc-past --from many show 0
t cc-past --from many show 01
cc-past --from many list | head -n 1
echo "${PIPESTATUS[*]}"

part which sessions
t cc-past list --project SHO
t cc-past list --project zoo
t cc-past list --project notes --limit 1 --since 2026-12-01 --until 2026-12-31
t cc-past list --since 2026-12-02
t cc-past list --until 2026-12-01
t cc-past list --since 2026-12-01T12:00
t cc-past cost --since 2026-12-01T12:00
t cc-past list --since 2026-12-01T12:00Z
t cc-past list --since 2026-12-01T12:00:30.5+02:00
t cc-past list --since yesterday
t cc-past list --until 2026-13-01
t cc-past list --since 2026-12-05 --until 2026-12-01
TZ=America/New_York t cc-past list
TZ=America/New_York t cc-past list --since 2026-12-01T06:00
TZ=Pacific/Auckland t cc-past cost
TZ=Pacific/Auckland t cc-past show 5f3c

part what does not happen every day
t cc-past --from odd list
t cc-past --from odd list --json --limit 3
t cc-past --from odd cost
t cc-past --from odd cost --by model
t cc-past --from odd cost --by agent
t cc-past --from odd list --since 2026-12-04 --until 2026-12-04
t cc-past --from odd list --limit 1 --project shop
t cc-past --from odd show bb22
t cc-past --from odd show dd44
t cc-past --from odd show ee55
t cc-past --from odd show ee55 --json
t cc-past --from odd show ff66
t cc-past --from odd show ff66 --no-names
t cc-past --from odd cost --by model --no-names
t cc-past --from odd cost --by agent --no-names
t cc-past --from odd show ab88
t cc-past --from odd compare ee55 dd44
t cc-past --from odd compare dd44 dd44
t cc-past --from odd page ee55 --out odd.html

part where the sessions are
t cc-past --from "$HOME/.claude" list --limit 1
t cc-past --from "$HOME/.claude/projects" list --limit 1
t cc-past --from "$HOME/.claude/projects/-home-ana-notes" list --limit 1
HOME="$top/nobody" CLAUDE_CONFIG_DIR="$top/ana/.claude" t cc-past list --limit 1
HOME="$top/nobody" t cc-past list
HOME="$top/nobody" t cc-past cost --json
HOME="$top/nobody" t cc-past show 5f3c
t env -u HOME cc-past list
t cc-past --from "$top/$RANDOM-zq7secret" list
t cc-past --from "$repo/docs" list
cp "$HOME/.claude/projects/-home-ana-notes/"*.jsonl "$top/set"
mkdir -p aside/projects/-home-ana-notes && cp "$HOME/.claude/projects/-home-ana-notes/"*.jsonl aside/projects/-home-ana-notes/
( cd aside/projects/-home-ana-notes && one="$(ls ./*.jsonl)" && cp "$one" "${one%.jsonl}.orphaned-1-x.jsonl" && cp "$one" "$one.superseded-1" \
  && cp "$one" "what is this.jsonl" && ln -s "$top/set" linked.jsonl && mkdir ../closed && chmod 0 ../closed )
t cc-past --from aside list
mkdir -p aside/projects/-home-ana-other && cp "$HOME/.claude/projects/-home-ana-notes/"*.jsonl aside/projects/-home-ana-other/
t cc-past --from aside show c04d
chmod 700 aside/projects/closed

part mistakes
t cc-past show 9999
t cc-past show 'zq7 secret'
t cc-past show ''
t cc-past show
t cc-past compare 5f3c
t cc-past page 5f3c
t cc-past page 5f3c --out "$HOME/.claude/zq7secret.html"
t cc-past page 5f3c --out "$top/not-there/zq7secret.html"
t cc-past page 5f3c --out "$top"
t cc-past cost --by week
t cc-past --what
t cc-past watch
printf 'old\n' > there.html; t cc-past page c04d --out there.html; head -c 15 there.html; echo

part nothing is written there, and nothing that was said gets out
find "$HOME" -newer "$top/began" | head
find "$HOME" -type f -exec sha256sum {} + | sort | cmp - "$top/before" && echo "the same files"
grep -c zq7 "$top/everything" session.html numbers.html odd.html
find "$HOME" "$top/nowhere/odd" -type f | wc -l

part lines and files with too much in them
mkdir -p big/projects/-home-ana-shop
one=big/projects/-home-ana-shop/ab990000-0000-4000-8000-000000000001.jsonl
cp "$HOME/.claude/projects/-home-ana-notes/"*.jsonl "$one"
python3 -I -c 'import sys; sys.stdout.write("{\"type\":\"user\",\"x\":\"" + "a" * (33 << 20) + "\"}\n")' >> "$one"
t cc-past --from big list
truncate -s 4200M "$one"
( cd "$repo" && cargo --config .github/cargo.toml build --release --locked -q -p cc-past ) 2> /dev/null
PATH="$repo/target/release:$PATH" t cc-past --from big list
rm -r -- "${top:?}/nowhere/big"

part the commands of cc-past in all the documents
cd "$repo" && python3 -I - <<'PY'
import sys, tempfile
sys.path.insert(0, "scripts")
import check_commands as check
bad = count = 0
with tempfile.TemporaryDirectory() as nowhere:
    for where, words, spoken in check.shown(check.ours()):
        if words[0] == "cc-past":
            count += 1
            wrong = check.ask(words, spoken, nowhere)
            print(where, " ".join(words), "" if wrong is None else f"WRONG: {wrong}")
            bad += wrong is not None
print(count, "commands,", bad, "wrong")
PY

part how long it takes
nproc; grep -m1 'model name' /proc/cpuinfo
python3 -I scripts/probe_medir.py target/release/cc-past prices.toml "$top/measure" --only large,agents,short --times 3
python3 -I scripts/probe_medir.py target/release/cc-past prices.toml "$top/measure2" --only many --commands list,cost --times 2
exit 0
