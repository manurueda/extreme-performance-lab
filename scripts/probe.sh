#!/usr/bin/env bash
# Not for the repository. What a reviewer asks the programs on a machine of GitHub, where everything is invented.
set -uo pipefail
root="$PWD"
tmp="$(mktemp -d)"
title() { printf '\n######## %s\n' "$*"; }
run() {
  printf '$ %s\n' "$*"
  "$@"
  printf -- '-- it ended with %s\n' "$?"
}

title "1. a computer where nobody has used Claude Code"
ls -d "$HOME/.claude/projects" 2>&1 | sed "s#$HOME#~#"
run cc-past list
run cc-past cost --by day
run cc-lab past list

title "2. the first five minutes, as README.md says them"
cargo --config .github/cargo.toml build -p cc-sim -p cc-audit -p cc-host -p cc-term --bins --locked 2>&1 | tail -1
python3 scripts/first_minutes.py > "$tmp/first.txt" 2>&1
code=$?
grep -A3 '^\$ cc-past' "$tmp/first.txt"
grep -E '^(WRONG|[0-9]+ commands)' "$tmp/first.txt"
echo "-- first_minutes.py ended with $code"

title "3. who knows cc-past"
cc-lab doctor > "$tmp/doctor.txt" 2>&1
echo "lines of cc-lab doctor that name cc-past: $(grep -c cc-past "$tmp/doctor.txt")"
echo "and prices: $(grep -ci price "$tmp/doctor.txt")"
mkdir "$tmp/lab" && (cd "$tmp/lab" && cc-lab init . --from "$root" > "$tmp/init.txt" 2>&1; ls)

title "4. the real Claude Code with a script"
releases=https://downloads.claude.ai/claude-code-releases
curl --fail --silent --show-error --location --retry 5 --retry-all-errors -o "$tmp/claude" "$releases/2.1.358/linux-x64/claude"
echo "b4867406bbf4053e627d466a46dde08b509962e4f0cd240deefc08ed440617d5  $tmp/claude" | sha256sum --check --quiet && echo "the program is the one"
chmod +x "$tmp/claude"

serve() { # NAME FOLDER [SCENARIO]
  cc-sim serve --scenario "${3:-$root/crates/cc-sim/scenarios/three-agents.toml}" --set dir="$2" --events "$tmp/$1.events" \
    > "$tmp/$1.url" 2> "$tmp/$1.report" &
  sim=$!
  for _ in $(seq 100); do [ -s "$tmp/$1.url" ] && break; sleep 0.1; done
  url="$(head -1 "$tmp/$1.url")"
}
over() { kill -INT "$sim" 2> /dev/null; wait "$sim" 2> /dev/null; }
ask() { # NAME FOLDER [VARIABLE=VALUE…] -- ARGUMENTS
  local name="$1" folder="$2" more=()
  shift 2
  while [ "$1" != -- ]; do more+=("$1"); shift; done
  shift
  (cd "$folder" && env -i PATH="$PATH" HOME="$tmp/home" ANTHROPIC_BASE_URL="$url" ANTHROPIC_API_KEY=cc-sim \
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 CLAUDE_CODE_DISABLE_FAST_MODE=1 CLAUDE_CODE_GATEWAY_HINT_HEADERS=1 \
    "${more[@]}" timeout 150 "$tmp/claude" -p "$@" --model claude-opus-5-6 --permission-mode bypassPermissions \
    --output-format json < /dev/null > "$tmp/$name.json" 2> "$tmp/$name.err")
  echo "claude ($name) ended with $?"
}
cat > "$tmp/look.py" <<'PY'
"""The lines of the sessions: what they are, and never what they say."""
import json, pathlib, sys

base = pathlib.Path(sys.argv[1])
short = len(sys.argv) > 2
for path in sorted(base.rglob("*")):
    if path.name.endswith(".meta.json"):
        print("about", path.relative_to(base), path.read_text())
    if path.suffix != ".jsonl":
        continue
    lines = [json.loads(line) for line in path.open()]
    print("file", path.relative_to(base), len(lines), "lines")
    if short:
        continue
    for line in lines:
        message = line.get("message") if isinstance(line.get("message"), dict) else {}
        content = message.get("content")
        kinds = [one.get("name") or one.get("type") for one in content] if isinstance(content, list) else type(content).__name__
        usage = message.get("usage") or {}
        tokens = [usage.get(name) for name in ("input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens")]
        about = {name: line[name] for name in ("subtype", "promptSource", "origin", "isMeta", "effort", "isSidechain") if line.get(name)}
        if line.get("type") in ("assistant", "user", "system"):
            print(" ", line["type"], (line.get("timestamp") or "")[17:23], (message.get("id") or "")[-6:], message.get("stop_reason"), kinds, tokens if usage else "", about)
        else:
            print(" ", line.get("type"))
PY
cat > "$tmp/truth.py" <<'PY'
"""What the provider says that it wrote, what Claude Code says that it used, and what cc-past says."""
import json, sys

total, requests = {}, 0
for name in sys.argv[2:]:
    for line in open(name):
        event = json.loads(line)
        text = json.dumps(event)
        usage = event.get("usage") or (event.get("body") or {}).get("usage")
        if usage and "finished" in text:
            requests += 1
            for key, value in usage.items():
                total[key] = total.get(key, 0) + value
print("the provider:", requests, "requests", total)
result = json.load(open(sys.argv[1]))
print("claude:", result.get("total_cost_usd"), json.dumps(result.get("modelUsage")), "turns", result.get("num_turns"), "ms", result.get("duration_ms"))
PY
cat > "$tmp/brief.py" <<'PY'
import json, sys

for line in sys.stdin:
    one = json.loads(line)
    print({name: one[name] for name in one if name not in ("by_round", "by_agent", "by_tool", "at_once", "path")})
    for name in ("by_round", "by_agent", "by_tool", "path"):
        for each in one.get(name, []):
            print("  ", name, each)
    if "at_once" in one:
        print("  ", "at_once", one["at_once"])
PY
prices="$root/crates/cc-past/prices.toml"
from="$tmp/home/.claude/projects"
mkdir -p "$tmp/home" "$tmp/work"
work="$(cd "$tmp/work" && pwd -P)"
serve one "$work"
head -c 700 "$tmp/one.events" 2> /dev/null
ask one "$work" -- "Do what the scenario says."
over
tail -4 "$tmp/one.err"
python3 "$tmp/look.py" "$from"
python3 "$tmp/truth.py" "$tmp/one.json" "$tmp/one.events"
grep -m1 -i 'finished' "$tmp/one.events" | head -c 900; echo
id="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["session_id"])' "$tmp/one.json")"
cc-past show "$id" --json --from "$from" --prices "$prices" | python3 "$tmp/brief.py"
cc-past show "$id" --from "$from" --prices "$prices"

title "5. the same, gone on with in another session, and in the same one"
serve two "$work"
ask fork "$work" -- "And once more." --resume "$id" --fork-session
ask again "$work" -- "The last one." --resume "$id"
over
python3 "$tmp/look.py" "$from" short
fork="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["session_id"])' "$tmp/fork.json")"
python3 "$tmp/truth.py" "$tmp/fork.json" "$tmp/one.events" "$tmp/two.events"
python3 "$tmp/truth.py" "$tmp/again.json" "$tmp/two.events"
cc-past list --json --from "$from" --prices "$prices" | python3 "$tmp/brief.py"
cc-past cost --by model --json --from "$from" --prices "$prices"

title "6. what README.md shows, in the folder of the repository, for whoever has sessions"
run env HOME="$tmp/home" cc-past list

title "7. a folder with a name of its own"
mkdir -p "$tmp/old" "$tmp/new"
old="$(cd "$tmp/old" && pwd -P)"
new="$(cd "$tmp/new" && pwd -P)"
serve three "$old"
ask old "$old" CLAUDE_CODE_PROJECT_DIR_NAME=shared -- "Do what the scenario says."
was="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["session_id"])' "$tmp/old.json")"
ask new "$new" CLAUDE_CODE_PROJECT_DIR_NAME=shared -- "And once more." --resume "$was" --fork-session
over
tail -2 "$tmp/new.err"
ls "$from"
cc-past list --from "$from" --prices "$prices" --json | python3 -c '
import json, sys
for line in sys.stdin:
    one = json.loads(line)
    print(one["session"][:8], one["project"], one["requests"], one["cost_usd"])'

title "8. small things"
mkdir "$tmp/broken" && echo 'approvers = "ada"' > "$tmp/broken/lab.toml"
run cc-past --lab "$tmp/broken" list --from "$from"
run cc-lab --lab "$tmp/broken" status
mkdir -p "$tmp/names/projects/-a" "$tmp/names/projects/-x-unknown"
line() { printf '{"type":"user","timestamp":"2026-12-01T10:00:00Z","promptSource":"typed","message":{"content":"a"}%s}\n{"type":"assistant","timestamp":"2026-12-01T10:00:09Z","message":{"id":"%s","model":"claude-opus-5-6","content":[],"usage":{"input_tokens":1000000}}%s}\n' "$2" "$1" "$2"; }
line m1 "" > "$tmp/names/projects/-a/aaaa0000-0000-4000-8000-000000000001.jsonl"
line m2 ',"cwd":"/x/unknown"' > "$tmp/names/projects/-x-unknown/bbbb0000-0000-4000-8000-000000000002.jsonl"
run cc-past cost --by project --json --from "$tmp/names" --prices "$prices"
run cc-past list --json --from "$tmp/names" --prices "$prices"
mkfifo "$tmp/pipe"
run timeout 5 cc-past list --from "$from" --prices "$tmp/pipe"
run cc-lab --json past list --limit 1 --from "$from"
