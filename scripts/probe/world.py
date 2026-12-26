"""Sessions that are made up, to try cc-past by hand. Nothing here is of anybody."""

import datetime
import json
import os
import pathlib
import shutil
import subprocess

BASE = 1_796_119_200_000  # 2026-12-01T10:00:00Z
PRICES = """
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-haiku-9]
input = 1.0
output = 2.0
cache_read = 0.0
cache_write_5m = 1.0
cache_write_1h = 1.0
"""


def at(ms):
    ms = BASE + int(ms)
    when = datetime.datetime.fromtimestamp(ms // 1000, datetime.timezone.utc)
    return when.strftime("%Y-%m-%dT%H:%M:%S") + ".%03dZ" % (ms % 1000)


class Track:
    """The lines of one file. Times are in milliseconds since BASE."""

    count = 0

    def __init__(self, sid, cwd, agent=None, model="claude-opus-5-6", effort="medium"):
        self.sid, self.cwd, self.agent, self.model, self.effort = sid, cwd, agent, model, effort
        self.lines = []

    def add(self, kind, ms, **more):
        Track.count += 1
        line = {
            "type": kind, "uuid": f"u{Track.count}", "timestamp": at(ms), "sessionId": self.sid, "cwd": self.cwd,
            "isSidechain": self.agent is not None, "version": "2.1.358",
        }
        if self.agent:
            line["agentId"] = self.agent
        line.update(more)
        self.lines.append(line)
        return line

    def person(self, ms, text="do it", source="typed", listed=False):
        content = [{"type": "text", "text": text}] if listed else text
        return self.add("user", ms, promptSource=source, message={"role": "user", "content": content})

    def task(self, ms, text="look"):
        return self.add("user", ms, message={"role": "user", "content": text})

    def more(self, ms, text="and that"):
        return self.add("user", ms, isMeta=True, message={"role": "user", "content": text})

    def peer(self, ms, text="hello", meta=True):
        return self.add("user", ms, isMeta=meta, origin={"kind": "peer"}, message={"role": "user", "content": text})

    def notice(self, ms):
        text = "<task-notification>it has ended</task-notification>"
        return self.add("user", ms, promptSource="system", origin={"kind": "task-notification"},
                        message={"role": "user", "content": text})

    def says(self, ms, mid, tokens=(10, 1, 0, 0, 0), block=None, model=None, **more):
        block = block or {"type": "text", "text": "it is done"}
        usage = {
            "input_tokens": tokens[0], "output_tokens": tokens[1], "cache_read_input_tokens": tokens[2],
            "cache_creation_input_tokens": tokens[3] + tokens[4],
            "cache_creation": {"ephemeral_5m_input_tokens": tokens[3], "ephemeral_1h_input_tokens": tokens[4]},
        }
        message = {"id": mid, "role": "assistant", "model": model or self.model, "content": [block], "usage": usage}
        return self.add("assistant", ms, effort=self.effort, message=message, **more)

    def uses(self, ms, mid, tool, call, tokens=(10, 1, 0, 0, 0), model=None):
        block = {"type": "tool_use", "id": call, "name": tool, "input": {"command": "ls", "prompt": "look"}}
        return self.says(ms, mid, tokens, block, model)

    def result(self, ms, *calls, failed=False):
        blocks = [{"type": "tool_result", "tool_use_id": call, "content": "a file"} for call in calls]
        if failed:
            for block in blocks:
                block["is_error"] = True
        return self.add("user", ms, message={"role": "user", "content": blocks})

    def text(self):
        return "".join(json.dumps(line, separators=(",", ":")) + "\n" for line in self.lines)


class World:
    def __init__(self, root, prices=PRICES):
        self.root = pathlib.Path(root)
        shutil.rmtree(self.root, ignore_errors=True)
        self.projects = self.root / "home/.claude/projects"
        self.projects.mkdir(parents=True)
        (self.root / "lab").mkdir()
        (self.root / "lab/lab.toml").write_text("")
        if prices:
            (self.root / "lab/prices.toml").write_text(prices)

    @staticmethod
    def folder(cwd):
        return "".join(one if one.isalnum() and one.isascii() else "-" for one in cwd)

    def session(self, track):
        path = self.projects / self.folder(track.cwd) / f"{track.sid}.jsonl"
        path.parent.mkdir(exist_ok=True)
        path.write_text(track.text())
        return path

    def agent(self, track, about=None, project=None):
        folder = self.projects / self.folder(project or track.cwd) / track.sid / "subagents"
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f"agent-{track.agent}.jsonl").write_text(track.text())
        if about is not None:
            (folder / f"agent-{track.agent}.meta.json").write_text(json.dumps(about))

    def run(self, *arguments, zone="UTC", home=None, lab=True, program="cc-past"):
        env = {"PATH": os.environ["PATH"], "HOME": str(home or self.root / "home"), "TZ": zone}
        if lab:
            env["CC_LAB_HOME"] = str(self.root / "lab")
        return subprocess.run([program, *map(str, arguments)], env=env, cwd=self.root / "lab", stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, text=True)

    def json(self, *arguments, **more):
        done = self.run(*arguments, "--json", **more)
        if done.returncode != 0:
            raise SystemExit(f"{arguments}: {done.returncode}: {done.stderr}")
        return [json.loads(line) for line in done.stdout.splitlines()]

    def show(self, *arguments, **more):
        """Prints what somebody would see."""
        done = self.run(*arguments, **more)
        print(f"\n$ cc-past {' '.join(map(str, arguments))}")
        print(done.stdout, end="")
        if done.stderr:
            print("".join(f"[stderr] {line}\n" for line in done.stderr.splitlines()), end="")
        print(f"[code {done.returncode}]")
        return done


def about(kind, description, call, depth=1, **more):
    return {"agentType": kind, "description": description, "toolUseId": call, "spawnDepth": depth,
            "model": "claude-opus-5-6", "effort": "medium", "finished": True, **more}
