#!/usr/bin/env bash
# The invented sessions of crates/cc-past/README.md, and whether the program says what its examples say. Temporary.
set -uo pipefail
# All at once. The other programs are not built here, so only what is said of cc-past counts.
said="$(mktemp -d)"
python3 scripts/check_docs.py --building >"$said/docs" 2>&1 &
python3 scripts/check_commands.py >"$said/commands" 2>&1 &
trap 'wait; echo "=== documents"; tail -5 "$said/docs"; echo "=== commands of cc-past that nobody understands"; grep -A1 ": cc-past" "$said/commands" || echo none; tail -1 "$said/commands"' EXIT
python3 - <<'PYTHON'
import difflib
import json
import os
import re
import subprocess
import tempfile
from datetime import datetime, timedelta, timezone
from pathlib import Path

top = Path(tempfile.mkdtemp())
projects = top / "home/.claude/projects"
OPUS, HAIKU = "claude-opus-5-6", "claude-haiku-5-5"


class File:
    def __init__(self, session, begin, project, agent=None, model=OPUS):
        self.session, self.begin, self.agent, self.model = session, begin, agent, model
        self.cwd = f"/home/ana/{project}"
        self.lines = []

    def line(self, kind, at, message, **more):
        moment = self.begin + timedelta(milliseconds=round(at * 1000))
        line = {
            "type": kind, "uuid": f"u-{self.session[:8]}-{self.agent}-{len(self.lines)}",
            "timestamp": moment.strftime("%Y-%m-%dT%H:%M:%S.") + f"{moment.microsecond // 1000:03}Z",
            "sessionId": self.session, "cwd": self.cwd, "isSidechain": self.agent is not None, "version": "2.1.358",
            "message": message, **more,
        }
        if self.agent:
            line["agentId"] = self.agent
        self.lines.append(json.dumps(line))
        return self

    def person(self, at):
        return self.line("user", at, {"role": "user", "content": "a question"}, promptSource="typed")

    def errand(self, at):
        return self.line("user", at, {"role": "user", "content": "an errand"})

    def answer(self, at, read, write, out, *tools):
        """`tools` are pairs of the id of a call and the name of the tool."""
        blocks = [{"type": "tool_use", "id": call, "name": name, "input": {}} for call, name in tools]
        usage = {
            "input_tokens": 12, "output_tokens": out, "cache_read_input_tokens": read,
            "cache_creation_input_tokens": write,
            "cache_creation": {"ephemeral_5m_input_tokens": write, "ephemeral_1h_input_tokens": 0},
        }
        message = {
            "id": f"msg-{self.session[:8]}-{self.agent}-{len(self.lines)}", "role": "assistant", "model": self.model,
            "content": blocks or [{"type": "text", "text": "an answer"}], "usage": usage,
        }
        return self.line("assistant", at, message, effort="high")

    def result(self, at, call, failed=False):
        block = {"type": "tool_result", "tool_use_id": call, "content": "a result"}
        if failed:
            block["is_error"] = True
        return self.line("user", at, {"role": "user", "content": [block]})

    def write(self, **meta):
        place = projects / self.cwd.replace("/", "-")
        path = place / f"{self.session}.jsonl"
        if self.agent:
            path = place / self.session / "subagents" / f"agent-{self.agent}.jsonl"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("\n".join(self.lines) + "\n")
        if meta:
            path.with_suffix(".meta.json").write_text(json.dumps(meta))


def moment(day, hour):
    # The zone of the examples is one hour before that of Greenwich.
    return datetime(2026, 12, day, hour - 1, tzinfo=timezone.utc)


TEAM = "5f3c0a1e-0000-4000-8000-0000000000e1"
begin = moment(1, 10)
main = File(TEAM, begin, "shop").person(0)
main.answer(10, 16_000, 8_000, 500, ("t1", "Bash")).result(70, "t1")
main.answer(90, 24_000, 4_000, 1_800, ("ta", "Agent"), ("tb", "Agent"), ("td", "Agent"))
main.result(312, "ta").result(419, "td").result(702, "tb")
main.answer(720, 28_000, 6_000, 600, ("t2", "Bash")).result(810, "t2", failed=True)
main.answer(850, 33_000, 7_200, 1_400)
main.person(2650).answer(2655, 16_000, 25_000, 900, ("t3", "Edit")).result(2655.3, "t3")
main.answer(2658, 38_000, 4_000, 700, ("t4", "Bash")).result(2808, "t4")
main.answer(2810, 39_000, 5_000, 1_800).write()


def agent(name, kind, says, call, begins, model=OPUS, **more):
    one = File(TEAM, begin, "shop", name, model).errand(begins)
    meta = {"agentType": kind, "description": says, "toolUseId": call, "spawnDepth": 1, "model": model, "effort": "high"}
    return one, {**meta, **more}


one, meta = agent("a1f0c3d2e4b596871", "Explore", "Read how the cart adds up", "ta", 91)
one.answer(96, 12_000, 6_000, 1_000, ("a1", "Read")).result(96.2, "a1").answer(308, 20_000, 4_100, 3_800).write(**meta)
mend, meta = agent("b27e9a0c5d1f34682", "general-purpose", "Mend the discount", "tb", 91)
mend.answer(150, 12_000, 8_000, 3_000, ("tc", "Agent")).result(519, "tc")
mend.answer(530, 20_000, 3_000, 3_000, ("b1", "Edit")).result(531, "b1")
mend.answer(535, 24_800, 2_000, 1_400, ("b2", "Bash")).result(655, "b2").answer(700, 28_000, 2_100, 1_500).write(**meta)
look, meta = agent(
    "c3d8b1f6e0a742953", "shop-reviewer", "Look for who else uses it", "tc", 151, parentAgentId=mend.agent, spawnDepth=2
)
look.answer(156, 12_000, 8_000, 1_200, ("c1", "Bash")).result(191, "c1").answer(515, 20_000, 4_000, 4_400).write(**meta)
tests, meta = agent("d4a6e2c9b8f015734", "general-purpose", "Write the tests of the cart", "td", 92, HAIKU)
tests.answer(240, 12_000, 8_000, 7_000).answer(415, 20_000, 5_300, 5_100).write(**meta)

web = File("c81d77f0-0000-4000-8000-0000000000e2", moment(2, 16), "web").person(0)
web.answer(60, 20_000, 5_000, 1_300).answer(400, 25_000, 3_000, 1_000).lines.append("half of a line")
web.person(4760).answer(5060, 30_000, 3_900, 2_000).write()
for session, hour, project, took in [("0be4d2a9", 12, "shop", 95), ("d19a63c4", 14, "docs", 30)]:
    small = File(f"{session}-0000-4000-8000-0000000000e3", moment(3, hour), project).person(0)
    small.answer(10, 20_000, 8_000, 1_400).answer(took, 25_000, 3_100, 2_000).write()

readme = Path("crates/cc-past/README.md").read_text()
(top / "lab").mkdir()
(top / "lab/prices.toml").write_text(re.search(r"```toml\n(.*?)```", readme, re.S)[1])
(top / "work").mkdir()
place = {"PATH": os.environ["PATH"], "HOME": str(top / "home"), "CC_LAB_HOME": str(top / "lab"), "TZ": "Europe/Madrid"}


def run(command):
    done = subprocess.run(command, shell=True, cwd=top / "work", env=place, capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr


for block in re.findall(r"```console\n(.*?)```", readme, re.S):
    for example in re.split(r"^\$ ", block, flags=re.M)[1:]:
        command, expected = example.split("\n", 1)
        code, says = run(command)
        print(f"=== {command}: {code}, {'as the README says' if says == expected else 'ANOTHER THING'}")
        if says != expected:
            print("".join(difflib.unified_diff(expected.splitlines(True), says.splitlines(True), "README", "program")))
print("=== the page has", (top / "work/page.html").stat().st_size, "bytes")
PYTHON
