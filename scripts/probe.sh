#!/usr/bin/env bash
# Not for the repository. What a reviewer asks the programs on a machine of GitHub, where everything is invented.
set -uo pipefail
root="$PWD"
tmp="$(mktemp -d)"
title() { printf '\n######## %s\n' "$*"; }

title "0. programs"
cargo --config .github/cargo.toml build -p cc-sim --bins --locked 2>&1 | tail -1
releases=https://downloads.claude.ai/claude-code-releases
get() { curl --fail --silent --show-error --location --retry 5 --retry-all-errors "$@"; }
get -o "$tmp/claude" "$releases/2.1.358/linux-x64/claude"
echo "b4867406bbf4053e627d466a46dde08b509962e4f0cd240deefc08ed440617d5  $tmp/claude" | sha256sum --check --quiet && echo "2.1.358 is the one"
latest="$(get "$releases/latest")"
sha="$(get "$releases/$latest/manifest.json" | jq -er '.platforms["linux-x64"].checksum')"
get -o "$tmp/newest" "$releases/$latest/linux-x64/claude"
echo "$sha  $tmp/newest" | sha256sum --check --quiet && echo "the newest one is $latest"
chmod +x "$tmp/claude" "$tmp/newest"

cat > "$tmp/play.py" <<'PY'
"""Plays scenarios with the real Claude Code, and compares what the provider, Claude Code and cc-past say of each one."""
import fcntl, json, os, pathlib, pty, re, select, signal, struct, subprocess, sys, termios, time

root, tmp = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
seen = (root / "crates/cc-profiler/tests/seen.rs").read_text()
ours = (root / "crates/cc-profiler/tests/claude.rs").read_text()
sim = root / "crates/cc-sim/scenarios"


def const(text, name):
    return re.search(r'const %s: &str = r#"(.*?)"#;' % name, text, re.S)[1]


def says_no(fail):
    return f"""
[[rule]]
name = "one"
when = {{ agent = "main", turn = 1 }}
answer = [{{ tool = "Bash", input = {{ command = "echo one", description = "a" }} }}]
usage = {{ input = 11, cache_write = 100 }}

[[rule]]
name = "no"
when = {{ agent = "main" }}
{fail}
"""


TALK = const(seen, "TALK")
BAD = TALK.replace('answer = [{ text = "<summary>SUMMARY-WORD: they talked.</summary>" }]\n', "fail = { http = { status = 400 } }\n")
BAD = BAD.replace("usage = { input = 600, cache_read = 30000 }\nfirst_event_ms = 400\n", "")
SAYS = ["Do what the scenario says.", "And more.", "/compact", "And the rest."]
REFUSAL = 'answer = [{ tokens = 12 }]\nstop_reason = "refusal"\nstop_details = { type = "refusal", category = "cyber", explanation = "Not this." }'
SHORT = 'times = 1\nanswer = [{ tokens = 50 }]\nstop_reason = "max_tokens"'
ONCE = says_no(SHORT) + '\n[[rule]]\nname = "end"\nanswer = [{ text = "Done." }]\n'
TWICE = {"CLAUDE_CODE_MAX_RETRIES": "2"}
ALL = {
    "agents": ((sim / "three-agents.toml").read_text(), {}, None),
    "full": (const(seen, "FULL"), {"CLAUDE_CODE_AUTO_COMPACT_WINDOW": "100000"}, None),
    "too-long": (const(seen, "TOO_LONG"), {}, None),
    "by-hand": (TALK, {}, SAYS),
    "by-hand-fails": (BAD, {}, SAYS),
    "nested": (const(seen, "NESTED"), {}, None),
    "unlucky": (const(seen, "UNLUCKY"), {}, None),
    "refusal": (says_no(REFUSAL), {}, None),
    "max-once": (ONCE, {}, None),
    "max": (says_no('answer = [{ tokens = 50 }]\nstop_reason = "max_tokens"'), {}, None),
    "529": (says_no("fail = { http = { status = 529 } }"), TWICE, None),
    "400": (says_no("fail = { http = { status = 400 } }"), TWICE, None),
    "cut": (says_no("times = 1\nfail = { cut = { after_tokens = 12 } }") + '\n[[rule]]\nname = "end"\nanswer = [{ text = "Done." }]\n', TWICE, None),
    "bad-day": ((sim / "bad-day.toml").read_text(), {}, None),
    "work": (const(ours, "WORK"), {}, None),
}
NAMES = ("input", "output", "cache_read", "cache_write")


class Sim:
    def __init__(self, folder, scenario, work):
        (folder / "scenario.toml").write_text(scenario)
        self.events = folder / "events.jsonl"
        soon, later = str(int(time.time()) + 3600), str(int(time.time()) + 300000)
        command = ["cc-sim", "serve", "--scenario", folder / "scenario.toml", "--events", self.events]
        for name, value in (("dir", work), ("soon", soon), ("later", later)):
            command += ["--set", f"{name}={value}"]
        self.program = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.url = self.program.stdout.readline().strip()

    def finished(self):
        if not self.events.exists():
            return []
        all = [json.loads(line) for line in self.events.read_text().splitlines() if line.endswith("}")]
        return [one for one in all if one["kind"] == "request_finished"]

    def stop(self):
        self.program.send_signal(signal.SIGINT)
        said = self.program.communicate()[1].strip().splitlines()
        return [line for line in said if "no rule" in line or "nobody" in line]


def variables(home, url, more):
    return {
        "PATH": os.environ["PATH"], "HOME": str(home), "ANTHROPIC_BASE_URL": url, "ANTHROPIC_API_KEY": "cc-sim",
        "DISABLE_AUTOUPDATER": "1", "CLAUDE_CODE_DISABLE_FAST_MODE": "1", "CLAUDE_CODE_GATEWAY_HINT_HEADERS": "1",
        "HTTPS_PROXY": "http://127.0.0.1:9", "NO_PROXY": "127.0.0.1,localhost", "TERM": "xterm-256color", **more,
    }


def past(projects, *words):
    command = ["cc-past", *words, "--from", projects, "--prices", root / "crates/cc-past/prices.toml"]
    done = subprocess.run(command, capture_output=True, text=True, timeout=60)
    return done.returncode, done.stdout, done.stderr


def look(projects):
    """The lines of the sessions: what they are, and never what they say."""
    for path in sorted(projects.rglob("*.jsonl")):
        print("    file", path.relative_to(projects).name)
        for line in path.read_text().splitlines():
            line = json.loads(line)
            if line.get("type") not in ("assistant", "user", "system"):
                continue
            message = line.get("message") if isinstance(line.get("message"), dict) else {}
            content = message.get("content")
            kinds = [one.get("name") or one.get("type") for one in content] if isinstance(content, list) else ""
            if isinstance(content, str):
                kinds = re.match(r"<[a-z-]+>|", content)[0] or "words"
            usage = message.get("usage") or {}
            tokens = [usage.get(name) for name in ("input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens")]
            about = {name: line[name] for name in ("subtype", "promptSource", "origin", "isMeta", "isCompactSummary", "isApiErrorMessage", "compactMetadata") if line.get(name)}
            model = (message.get("model") or "").replace("claude-", "")
            print("     ", line["type"], (line.get("timestamp") or "")[17:23], (message.get("id") or "")[-6:], model, message.get("stop_reason") or "", kinds, tokens if usage else "", about or "")


def compare(name, truth, result, projects, always=False):
    """Says what each one counts, and shows the lines if they do not agree."""
    asked = {}
    for one in truth:
        mine = asked.setdefault(one["model"], [0] * 5)
        mine[0] += 1
        for place, key in enumerate(NAMES, 1):
            mine[place] += one["usage"][key]
    said = {}
    for model, one in (result.get("modelUsage") or {}).items():
        said[model] = [one[key] for key in ("inputTokens", "outputTokens", "cacheReadInputTokens", "cacheCreationInputTokens")]
    code, out, err = past(projects, "cost", "--by", "model", "--json")
    ours = {}
    for line in out.splitlines():
        one = json.loads(line)
        t = one["tokens"]
        ours[one["key"]] = [one["requests"], t["input"], t["output"], t["cache_read"], t["cache_write_5m"] + t["cache_write_1h"]]
    same = asked == ours
    print(f"== {name}: {'the same' if same else 'NOT THE SAME'}; cc-past ended with {code}")
    print("   the provider: ", asked)
    print("   Claude Code:  ", said, result.get("total_cost_usd"))
    print("   cc-past:      ", ours)
    code, out, err = past(projects, "list", "--json")
    for line in out.splitlines():
        one = json.loads(line)
        print("   list:         ", {key: one[key] for key in ("rounds", "agents", "requests", "cost_usd", "cost_known_usd", "no_price", "broken_lines", "elapsed_ms", "working_ms")})
    if err.strip():
        print("   it says:      ", err.strip().replace("\n", " | "))
    if always or not same:
        look(projects)


def play(program, name, always=False):
    scenario, more, says = ALL[name]
    folder = tmp / program.name.replace("claude", "pinned") / name
    home, work = folder / "home", folder / "work"
    home.mkdir(parents=True)
    work.mkdir()
    server = Sim(folder, scenario, work)
    command = [program, "-p"] + (["--input-format", "stream-json"] if says else ["Do what the scenario says."])
    command += ["--model", "claude-opus-5-6", "--output-format", "stream-json", "--verbose", "--permission-mode", "bypassPermissions"]
    env = variables(home, server.url, {"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", **more})
    claude = subprocess.Popen(command, cwd=work, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    left, result = list(says or []), {}

    def say():
        if left:
            claude.stdin.write(json.dumps({"type": "user", "message": {"role": "user", "content": left.pop(0)}}) + "\n")
            claude.stdin.flush()
        elif not claude.stdin.closed:
            claude.stdin.close()

    say()
    for line in claude.stdout:
        line = json.loads(line)
        if line.get("type") == "result":
            result = line
            say()
    code = claude.wait(timeout=150)
    told = server.stop()
    projects = home / ".claude/projects"
    if told or code:
        print(f"-- {name}: claude ended with {code}; {told}")
    compare(name, server.finished(), result, projects, always)
    return projects


def interactive(program):
    """Somebody at a terminal: what they say at the beginning, what they type meanwhile and afterwards, and commands."""
    folder = tmp / "interactive"
    config, work = folder / "config", folder / "work"
    config.mkdir(parents=True)
    work.mkdir()
    state = {"hasCompletedOnboarding": True, "theme": "dark", "projects": {str(work): {"hasTrustDialogAccepted": True}},
             "customApiKeyResponses": {"approved": ["cc-sim"], "rejected": []}}
    (config / ".claude.json").write_text(json.dumps(state))
    (config / "settings.json").write_text(json.dumps({"skipDangerousModePermissionPrompt": True}))
    slow = TALK.replace("answer = [{ tokens = 40 }]", "answer = [{ tokens = 40 }]\nfirst_event_ms = 2500")
    server = Sim(folder, slow, work)
    env = variables(folder / "home", server.url, {"CLAUDE_CONFIG_DIR": str(config)})
    (folder / "home").mkdir()
    pid, terminal = pty.fork()
    if pid == 0:
        os.chdir(work)
        os.execve(program, [str(program), "--model", "claude-opus-5-6", "--permission-mode", "bypassPermissions", "Do what the scenario says."], env)
    fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))
    screen = b""

    def rest(seconds, enough=lambda: False):
        nonlocal screen
        end = time.monotonic() + seconds
        while time.monotonic() < end and not enough():
            if select.select([terminal], [], [], 0.1)[0]:
                try:
                    screen += os.read(terminal, 65536)
                except OSError:
                    return

    def key(words, enter=True):
        os.write(terminal, words.encode())
        rest(1.0)
        if enter:
            os.write(terminal, b"\r")

    main = lambda: len([one for one in server.finished() if one["model"] == "claude-opus-5-6"])
    begun = lambda: server.events.exists() and '"request_started"' in server.events.read_text()
    rest(30, begun)
    key("While you work.")
    rest(30, lambda: main() >= 2)
    rest(2)
    key("And afterwards.")
    rest(30, lambda: main() >= 3)
    rest(2)
    key("! echo by hand")
    rest(4)
    key("/compact")
    rest(30, lambda: main() >= 4)
    rest(3)
    key("The end.")
    rest(30, lambda: main() >= 5)
    rest(6)
    key("/exit")
    rest(5)
    try:
        os.kill(pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    os.waitpid(pid, 0)
    server.stop()
    plain = re.sub(rb"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07|\x1b.", b" ", screen).decode(errors="replace")
    print("the last of the screen:", re.sub(r"\s+", " ", plain)[-300:])
    compare("interactive", server.finished(), {}, config / "projects", True)
    done = subprocess.run(["cc-past", "list", "--prices", root / "crates/cc-past/prices.toml"], env={**env}, capture_output=True, text=True)
    print("with CLAUDE_CONFIG_DIR alone:", done.returncode, done.stdout.strip().splitlines()[-1:] or done.stderr)


which, *names = sys.argv[3:]
program = tmp / which
if names == ["interactive"]:
    interactive(program)
else:
    for name in names or ALL:
        try:
            projects = play(program, name)
        except Exception as problem:
            print(f"== {name}: this script failed: {problem!r}")
    if which == "claude":
        print("\nwhat Claude Code adds up by itself, at the end of the file of a session:")
        for path in (tmp / "pinned/full/home/.claude/projects").rglob("*.jsonl"):
            for line in path.read_text().splitlines():
                if json.loads(line).get("type") in ("cost-state", "tools-used", "call-started"):
                    print("  ", line[:1500])
PY
title "1. what three of them count, with 2.1.358"
python3 "$tmp/play.py" "$root" "$tmp" claude
title "2. somebody at a terminal"
timeout 240 python3 "$tmp/play.py" "$root" "$tmp" claude interactive
title "3. the newest one, $latest"
python3 "$tmp/play.py" "$root" "$tmp" newest agents full by-hand nested work

title "4. the same provider, a session that goes on with another one"
mkdir -p "$tmp/more/home" "$tmp/more/work"
cc-sim serve --scenario "$root/crates/cc-sim/scenarios/three-agents.toml" --set dir="$tmp/more/work" --events "$tmp/more/events" > "$tmp/more/url" 2> /dev/null &
sim=$!
for _ in $(seq 100); do [ -s "$tmp/more/url" ] && break; sleep 0.1; done
ask() {
  (cd "$tmp/more/work" && env -i PATH="$PATH" HOME="$tmp/more/home" ANTHROPIC_BASE_URL="$(head -1 "$tmp/more/url")" ANTHROPIC_API_KEY=cc-sim \
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 CLAUDE_CODE_GATEWAY_HINT_HEADERS=1 timeout 150 "$tmp/claude" -p "$@" --model claude-opus-5-6 \
    --permission-mode bypassPermissions --output-format json < /dev/null | jq -r .session_id)
}
one="$(ask "Do what the scenario says.")"
two="$(ask "And once more." --resume "$one" --fork-session)"
same="$(ask "The last one." --resume "$one")"
kill -INT "$sim"; wait "$sim" 2> /dev/null
echo "sessions: ${one:0:8} ${two:0:8} ${same:0:8}; the provider answered $(grep -c '"request_finished"' "$tmp/more/events") times"
cc-past list --json --from "$tmp/more/home/.claude" --prices "$root/crates/cc-past/prices.toml" | jq -c '[.session[:8], .rounds, .agents, .requests, .tokens.output, .cost_usd]'
cc-past cost --by model --json --from "$tmp/more/home/.claude" --prices "$root/crates/cc-past/prices.toml" | jq -c '[.sessions, .requests, .tokens.output, .cost_usd]'

title "5. what quick.yml does not look at"
packages="-p cc-past -p lab-core -p lab-trace -p cc-report -p cc-lab"
RUSTDOCFLAGS="-D warnings -A rustdoc::private-intra-doc-links" cargo --config .github/cargo.toml doc $packages --no-deps --document-private-items --locked > "$tmp/doc.txt" 2>&1
echo "cargo doc ended with $?"; grep -E '^(error|warning)' -A6 "$tmp/doc.txt" | head -40
cargo --config .github/cargo.toml test $packages --locked --doc > "$tmp/doctest.txt" 2>&1
echo "the examples ended with $?"; grep -E '^test result|FAILED' "$tmp/doctest.txt" | head
python3 -m unittest scripts/test_check_docs.py 2>&1 | tail -1; python3 scripts/check_docs.py; echo "check_docs ended with $?"
rustup target add aarch64-apple-darwin > /dev/null 2>&1
CC_aarch64_apple_darwin="$root/.github/pretend.sh" CXX_aarch64_apple_darwin="$root/.github/pretend.sh" AR_aarch64_apple_darwin="$root/.github/pretend.sh" \
  CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER="$root/.github/pretend.sh" SDKROOT="$root/.github" \
  cargo --config .github/cargo.toml clippy -p cc-past -p lab-core -p lab-trace --all-targets --locked --target aarch64-apple-darwin -- -D warnings > "$tmp/mac.txt" 2>&1
echo "the lints for a Mac ended with $?"; grep -E '^(error|warning)' -A6 "$tmp/mac.txt" | head -40

title "6. the first five minutes and every command, with all the programs"
cargo --config .github/cargo.toml build --workspace --bins --locked 2>&1 | tail -1
python3 scripts/first_minutes.py > "$tmp/first.txt" 2>&1
code=$?
grep -E '^(WRONG|[0-9]+ commands)' "$tmp/first.txt"
echo "-- first_minutes.py ended with $code"
python3 scripts/check_commands.py > "$tmp/commands.txt" 2>&1
code=$?
tail -5 "$tmp/commands.txt"
echo "-- check_commands.py ended with $code"
