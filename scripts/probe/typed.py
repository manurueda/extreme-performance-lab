"""The real Claude Code in a terminal, with somebody who types, against cc-sim. And one with forks."""

import fcntl
import json
import os
import pathlib
import pty
import re
import select
import signal
import struct
import subprocess
import tempfile
import termios
import time

import real

SCENARIO = """
[[rule]]
name = "summarise"
when = { class = "compaction" }
answer = [{ text = "<summary>SUMMARY-WORD: they talked.</summary>" }]
usage = { input = 600, cache_read = 30000 }

[[rule]]
name = "a tool"
when = { agent = "main", text = "FIRST" }
answer = [{ text = "I look." }, { tool = "Bash", input = { command = "sleep 1; echo one", description = "a" } }]

[[rule]]
name = "slow"
when = { agent = "main", text = "SLOW" }
answer = [{ tokens = 600 }]
tokens_per_second = 100

[[rule]]
name = "an agent"
when = { agent = "main", text = "AGENT" }
answer = [{ tool = "Agent", input = { description = "x", prompt = "WORKER", subagent_type = "general-purpose", run_in_background = false } }]

[[rule]]
name = "the agent works"
when = { agent = "sub" }
answer = [{ tokens = 30 }]
first_event_ms = 9000

[[rule]]
name = "a slow tool"
when = { agent = "main", text = "LONG" }
answer = [{ tool = "Bash", input = { command = "sleep 6; echo two", description = "b" } }]

[[rule]]
name = "end"
when = { agent = "main" }
answer = [{ text = "Done with it." }]
"""


class Terminal:
    def __init__(self, words, folder, env):
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))
        self.child = subprocess.Popen(words, cwd=folder, env=env, stdin=slave, stdout=slave, stderr=slave, start_new_session=True)
        os.close(slave)
        self.screen = b""

    def read(self, seconds):
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            ready, _, _ = select.select([self.master], [], [], 0.05)
            if ready:
                try:
                    self.screen += os.read(self.master, 65536)
                except OSError:
                    return

    def type(self, text, then=0.5):
        os.write(self.master, text.encode())
        self.read(0.4)
        os.write(self.master, b"\r")
        self.read(then)

    def seen(self):
        text = re.sub(rb"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07|\x1b.", b"", self.screen).decode(errors="replace")
        return re.sub(r"\s+", " ", text)[-1500:]


def answers(home):
    files = list((home / ".claude/projects").glob("*/*.jsonl"))
    return sum(path.read_text().count('"type":"assistant"') for path in files)


def wait(terminal, home, more, limit=25):
    until = time.monotonic() + limit
    while answers(home) < more and time.monotonic() < until:
        terminal.read(0.3)
    terminal.read(1.0)


def typed(program):
    print("\n=== typed", flush=True)
    home = pathlib.Path(tempfile.mkdtemp()).resolve()
    work = pathlib.Path(tempfile.mkdtemp(prefix="shop-")).resolve()
    (home / ".claude").mkdir()
    state = {
        "hasCompletedOnboarding": True, "theme": "dark", "projects": {str(work): {"hasTrustDialogAccepted": True}},
        "customApiKeyResponses": {"approved": ["cc-sim"], "rejected": []},
    }
    (home / ".claude.json").write_text(json.dumps(state))
    (home / ".claude/.claude.json").write_text(json.dumps(state))
    (home / ".claude/settings.json").write_text(json.dumps({"skipDangerousModePermissionPrompt": True}))
    # A command and a skill of whoever types: both make the model work.
    (home / ".claude/commands").mkdir()
    (home / ".claude/commands/greet.md").write_text("---\ndescription: Says hello\n---\nSay hello.\n")
    (home / ".claude/skills/wave").mkdir(parents=True)
    (home / ".claude/skills/wave/SKILL.md").write_text("---\nname: wave\ndescription: Waves\n---\nWave.\n")
    out, sim, url = real.begin(SCENARIO, work)
    env = {
        "PATH": os.environ["PATH"], "HOME": str(home), "ANTHROPIC_BASE_URL": url, "ANTHROPIC_API_KEY": "cc-sim", "TERM": "xterm-256color",
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_AUTOUPDATER": "1", "CLAUDE_CODE_DISABLE_FAST_MODE": "1",
        "CLAUDE_CODE_GATEWAY_HINT_HEADERS": "1", "CLAUDE_CODE_DISABLE_FEATURE_FLAGS": "1", "DISABLE_ERROR_REPORTING": "1", "TZ": "UTC",
        "LANG": "C.UTF-8", "CLAUDE_CONFIG_DIR": str(home / ".claude"),
    }
    terminal = Terminal([str(program), "--model", "claude-opus-5-6", "--permission-mode", "bypassPermissions"], work, env)

    def say(text, more, limit=20):
        """Types it, and waits until there are so many answers more."""
        there = answers(home)
        terminal.type(text, 0.5)
        wait(terminal, home, there + more, limit)

    try:
        terminal.read(6)
        say("Do the FIRST thing.", 3)
        terminal.type("/cost", 1.5)
        os.write(terminal.master, b"\x1b")
        # Minutes later in real life: here, some seconds.
        terminal.read(5)
        say("/greet", 1)
        terminal.read(5)
        say("/wave", 1)
        terminal.read(3)
        # While it writes, somebody says something else, that waits in the queue.
        there = answers(home)
        terminal.type("Be SLOW now.", 2)
        terminal.type("And this waits in the queue.", 1)
        wait(terminal, home, there + 2)
        # While a tool goes on, too.
        there = answers(home)
        terminal.type("A LONG tool now.", 2.5)
        terminal.type("And this comes in the middle.", 1)
        wait(terminal, home, there + 2)
        # Somebody sends an agent to the background in the middle.
        there = answers(home)
        terminal.type("An AGENT now.", 3)
        os.write(terminal.master, b"\x02")
        terminal.read(1)
        os.write(terminal.master, b"\x02")
        wait(terminal, home, there + 3)
        # And somebody presses Escape in the middle of an answer.
        terminal.type("Be SLOW once more.", 2)
        os.write(terminal.master, b"\x1b")
        terminal.read(2)
        say("The last one.", 1, 10)
        terminal.type("/exit", 3)
    finally:
        if terminal.child.poll() is None:
            terminal.child.send_signal(signal.SIGTERM)
            try:
                terminal.child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                terminal.child.kill()
        sim.send_signal(signal.SIGTERM)
    print("claude ended with", terminal.child.returncode, "| what was on the screen at the end:", terminal.seen())
    real.look(home, out)


FORK = """
[[rule]]
name = "work"
when = { agent = "main", turn = 1 }
answer = [{ tool = "Bash", input = { command = "sleep 1; echo one", description = "a" } }]
usage = { input = 11, cache_write = 1000 }

[[rule]]
name = "fork"
when = { agent = "main", turn = 2 }
answer = [{ tool = "Agent", input = { description = "x", prompt = "FORKED", subagent_type = "fork" } }]
usage = { input = 12, cache_read = 1000 }

[[rule]]
name = "the fork"
when = { agent = "sub" }
answer = [{ tokens = 60 }]
usage = { input = 13, cache_read = 1000 }
first_event_ms = 1500

[[rule]]
name = "end"
when = { agent = "main" }
answer = [{ text = "Done." }]
usage = { input = 14, cache_read = 1000 }
"""


def main():
    program = real.claude()
    try:
        typed(program)
    except Exception as problem:
        print(f"!! typed: {type(problem).__name__}: {problem}")
    os.environ["CLAUDE_CODE_FORK_SUBAGENT"] = "1"
    try:
        real.play(program, "fork", FORK)
    except Exception as problem:
        print(f"!! fork: {type(problem).__name__}: {problem}")


if __name__ == "__main__":
    main()
