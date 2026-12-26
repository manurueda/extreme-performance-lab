#!/usr/bin/env bash
# Not for the repository. What a reviewer asks the programs on a machine of GitHub, where everything is invented.
set -uo pipefail
root="$PWD"
tmp="$(mktemp -d)"
title() { printf '\n######## %s\n' "$*"; }

title "0. programs"
cargo --config .github/cargo.toml build -p cc-sim --bins --locked 2>&1 | tail -1
releases=https://downloads.claude.ai/claude-code-releases
curl --fail --silent --show-error --location --retry 5 --retry-all-errors -o "$tmp/claude" "$releases/2.1.358/linux-x64/claude"
echo "b4867406bbf4053e627d466a46dde08b509962e4f0cd240deefc08ed440617d5  $tmp/claude" | sha256sum --check --quiet && echo "2.1.358 is the one"
chmod +x "$tmp/claude"

cat > "$tmp/everyday.py" <<'PY'
"""A day at a terminal with the real Claude Code: which lines each thing that somebody does leaves, and what cc-past makes of them."""
import collections, fcntl, json, os, pathlib, pty, re, select, signal, struct, subprocess, sys, termios, time

root, tmp = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
program = tmp / "claude"

PLAIN = """
[[rule]]
name = "talk"
answer = [{ text = "Done." }]
usage = { input = 10, cache_read = 100 }
first_event_ms = 1500
"""
DAY = """
[[rule]]
name = "after a tool"
when = { agent = "main", after_tool = "Bash" }
answer = [{ text = "Done." }]
usage = { input = 10, cache_read = 100 }

[[rule]]
name = "after the clock"
when = { agent = "main", after_tool = "CronCreate" }
answer = [{ text = "Done." }]
usage = { input = 10, cache_read = 100 }

[[rule]]
name = "work"
when = { agent = "main", text = "Some work" }
answer = [{ tool = "Bash", input = { command = "sleep 6", description = "a" } }]
usage = { input = 10, cache_read = 100 }

[[rule]]
name = "behind"
when = { agent = "main", text = "Something behind" }
answer = [{ tool = "Bash", input = { command = "sleep 6", description = "b", run_in_background = true } }]
usage = { input = 10, cache_read = 100 }

[[rule]]
name = "clock"
when = { agent = "main", text = "Look every minute" }
answer = [{ tool = "CronCreate", input = { cron = "* * * * *", prompt = "Look again.", recurring = false } }]
usage = { input = 10, cache_read = 100 }
""" + PLAIN


class Sim:
    def __init__(self, folder, scenario, work):
        (folder / "scenario.toml").write_text(scenario)
        self.events, self.kept = folder / "events.jsonl", folder / "kept"
        command = ["cc-sim", "serve", "--scenario", folder / "scenario.toml", "--events", self.events, "--keep-requests", self.kept]
        self.program = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.url = self.program.stdout.readline().strip()

    def of(self, kind):
        if not self.events.exists():
            return []
        all = [json.loads(line) for line in self.events.read_text().splitlines() if line.endswith("}")]
        return [one for one in all if one["kind"] == kind]

    def requests(self):
        """What each request is for, as Claude Code says it, and how its last message begins."""
        for path in sorted(self.kept.glob("*.json")):
            one = json.loads(path.read_text())
            if "messages" not in one["path"] or not isinstance(one["body"], dict):
                continue
            headers = {name.lower(): value for name, value in one["headers"].items()}
            last = one["body"].get("messages", [{}])[-1].get("content", "")
            if isinstance(last, list):
                last = " / ".join(part.get("text") or part.get("type", "") for part in last)
            yield headers.get("x-claude-code-request-class"), len(one["body"].get("tools") or []), one["body"].get("max_tokens"), re.sub(r"\s+", " ", last)[-70:]

    def stop(self):
        self.program.send_signal(signal.SIGINT)
        return self.program.communicate()[1].strip().splitlines()[-1:]


def variables(home, url, more):
    return {
        "PATH": os.environ["PATH"], "HOME": str(home), "ANTHROPIC_BASE_URL": url, "ANTHROPIC_API_KEY": "cc-sim",
        "DISABLE_AUTOUPDATER": "1", "CLAUDE_CODE_DISABLE_FAST_MODE": "1", "CLAUDE_CODE_GATEWAY_HINT_HEADERS": "1",
        "HTTPS_PROXY": "http://127.0.0.1:9", "NO_PROXY": "127.0.0.1,localhost", "TERM": "xterm-256color", **more,
    }


def past(projects, *words):
    command = ["cc-past", *words, "--from", projects, "--prices", root / "crates/cc-past/prices.toml"]
    done = subprocess.run(command, capture_output=True, text=True, timeout=60)
    return done.stdout if done.returncode == 0 else f"ended with {done.returncode}: {done.stderr}"


def look(projects):
    """The lines of the sessions: what they are, and not what they say."""
    for path in sorted(projects.rglob("*.jsonl")):
        print("  file", path.relative_to(projects).name)
        for line in path.read_text().splitlines():
            line = json.loads(line)
            message = line.get("message") if isinstance(line.get("message"), dict) else {}
            content = message.get("content")
            about = {name: line[name] for name in ("subtype", "promptSource", "origin", "isMeta", "turnCompanion", "sourceToolUseID", "scheduledTaskId", "scheduledFireId") if line.get(name)}
            if line.get("type") == "attachment":
                about = {key: value for key, value in line["attachment"].items() if key in ("type", "commandMode", "origin", "isMeta", "promptSource")}
                if about.get("type") != "queued_command":
                    continue
            elif line.get("type") not in ("assistant", "user", "system"):
                continue
            kinds = [one.get("name") or (one.get("text") or "")[:24] or one.get("type") for one in content] if isinstance(content, list) else (content or "")[:40]
            print("   ", line["type"], (line.get("timestamp") or "")[14:23], repr(kinds), about or "")


def told(projects, server):
    """What cc-past says, next to when the provider was really asked something."""
    for line in past(projects, "list", "--json").splitlines():
        one = json.loads(line)
        print("  list:", {key: one[key] for key in ("session", "rounds", "requests", "elapsed_ms", "working_ms", "waiting_ms")})
        whole = json.loads(past(projects, "show", one["session"], "--json"))
        for each in whole["by_round"]:
            print("   round", each["n"], each["started"][14:23], each["ended"][14:23], "worked", each["working_ms"], "requests", each["requests"])
        print("   stretches of main:", [each["stretches"] for each in whole["by_agent"] if each["agent"] == "main"])
    begun, ended = server.of("request_started"), server.of("request_finished")
    print("  the provider:", len(begun), "began and", len(ended), "ended;", sorted(collections.Counter(one[0] for one in server.requests()).items(), key=str))


class Terminal:
    def __init__(self, folder, scenario, first, more=None):
        self.config, self.work = folder / "config", folder / "work"
        self.config.mkdir(parents=True)
        (self.work / ".claude/commands").mkdir(parents=True)
        (self.work / ".claude/skills/tidy").mkdir(parents=True)
        (self.work / ".claude/commands/notes.md").write_text("---\ndescription: Write the notes\n---\nWrite the notes.\n")
        (self.work / ".claude/skills/tidy/SKILL.md").write_text("---\nname: tidy\ndescription: Tidy up\n---\nTidy up.\n")
        (folder / "home").mkdir()
        state = {"hasCompletedOnboarding": True, "theme": "dark", "projects": {str(self.work): {"hasTrustDialogAccepted": True}},
                 "customApiKeyResponses": {"approved": ["cc-sim"], "rejected": []}}
        (self.config / ".claude.json").write_text(json.dumps(state))
        (self.config / "settings.json").write_text(json.dumps({"skipDangerousModePermissionPrompt": True}))
        self.server, self.screen = Sim(folder, scenario, self.work), b""
        self.env = variables(folder / "home", self.server.url, {"CLAUDE_CONFIG_DIR": str(self.config), "CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION": "1", **(more or {})})
        self.pid, self.terminal = pty.fork()
        if self.pid == 0:
            os.chdir(self.work)
            os.execve(program, [str(program), "--model", "claude-opus-5-6", "--permission-mode", "bypassPermissions", first], self.env)
        fcntl.ioctl(self.terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))

    def rest(self, seconds, enough=lambda: False):
        end = time.monotonic() + seconds
        while time.monotonic() < end and not enough():
            if select.select([self.terminal], [], [], 0.1)[0]:
                try:
                    self.screen += os.read(self.terminal, 65536)
                except OSError:
                    return

    def key(self, words, enter=True):
        print("  >", time.strftime("%M:%S", time.gmtime()), repr(words))
        os.write(self.terminal, words.encode())
        self.rest(1.0)
        if enter:
            os.write(self.terminal, b"\r")

    def quiet(self, most=40, still=3.0):
        """Until the provider has had nothing to do for a while."""
        def calm():
            begun, ended = len(self.server.of("request_started")), len(self.server.of("request_finished"))
            if begun != self.last or begun != ended:
                self.last, self.since = begun, time.monotonic()
            return begun == ended and time.monotonic() - self.since > still
        self.last, self.since = -1, time.monotonic()
        self.rest(most, calm)

    def seen(self, most=300):
        plain = re.sub(rb"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07|\x1b.", b" ", self.screen).decode(errors="replace")
        return re.sub(r"\s+", " ", plain)[-most:]

    def end(self):
        self.key("/exit")
        self.rest(5)
        try:
            os.kill(self.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        os.waitpid(self.pid, 0)
        print("  the provider says:", self.server.stop())


print("-- what Claude Code asks for by itself")
first = Terminal(tmp / "first", PLAIN, "Do what the scenario says.")
first.rest(30, lambda: first.server.of("request_finished"))
first.quiet()
for words in ("And afterwards.", "And once more."):
    first.key(words)
    first.quiet()
first.end()
others = []
for kind, tools, most, last in first.server.requests():
    print("  request:", kind, f"{tools} tools, max_tokens {most}:", repr(last))
    if kind not in others:
        others.append(kind)
told(first.config / "projects", first.server)

print("-- a day")
mine = [f'[[rule]]\nname = "by itself: {kind}"\nwhen = {{ class = "{kind}" }}\nanswer = [{{ text = "run the tests" }}]\nusage = {{ input = 10, cache_read = 100 }}\n' for kind in others[1:] if kind and kind != "compaction"]
day = Terminal(tmp / "day", "\n".join(mine) + DAY, "Do what the scenario says.")
day.rest(30, lambda: day.server.of("request_finished"))
day.quiet()
for words in ("And afterwards.", "And once more."):
    day.key(words)
    day.quiet()
print("  the screen before the suggestion:", day.seen())
day.key("\t")
print("  the screen after it:", day.seen(200))
day.quiet()
for words in ("/notes", "/tidy", "! echo by hand"):
    day.key(words)
    day.quiet()
day.key("Some work.")
day.rest(3)
day.key("And look at this too.")
day.quiet()
day.key("Something behind.")
day.quiet(40, 9.0)
day.key("Look every minute.")
day.quiet()
before = len(day.server.of("request_started"))
day.rest(150, lambda: len(day.server.of("request_started")) > before + 1)
day.quiet()
day.end()
look(day.config / "projects")
told(day.config / "projects", day.server)

print("-- without a terminal, and a command as the first thing")
for name, words in (("command", "/notes"), ("skill", "/tidy")):
    folder = tmp / name
    work = folder / "work"
    (work / ".claude/commands").mkdir(parents=True)
    (work / ".claude/skills/tidy").mkdir(parents=True)
    (work / ".claude/commands/notes.md").write_text("Write the notes.\n")
    (work / ".claude/skills/tidy/SKILL.md").write_text("---\nname: tidy\ndescription: Tidy up\n---\nTidy up.\n")
    server = Sim(folder, PLAIN, work)
    env = variables(folder / "home", server.url, {"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"})
    done = subprocess.run([program, "-p", words, "--model", "claude-opus-5-6"], cwd=work, env=env, capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)
    print("  claude -p", words, "ended with", done.returncode, repr(done.stdout[:60]), server.stop())
    look(folder / "home/.claude/projects")
    told(folder / "home/.claude/projects", server)
    print(past(folder / "home/.claude/projects", "list"))
PY
title "1. everyday"
timeout 600 python3 "$tmp/everyday.py" "$root" "$tmp" 2>&1

title "2. prices that nobody ends"
mkdir -p "$tmp/empty/-x"
mkfifo "$tmp/pipe"
timeout 5 cc-past list --from "$tmp/empty" --prices "$tmp/pipe"; echo "a pipe: $?"
head -c 300000000 /dev/zero | tr '\0' '#' > "$tmp/large.toml"
/usr/bin/time -f '%M KB, %e s' timeout 60 cc-past list --from "$tmp/empty" --prices "$tmp/large.toml"; echo "300 MB: $?"
exit 0
