"""Sessions that are made up here, in a folder like the one of Claude Code, and the program that reads them."""

import datetime
import json
import os
import pathlib
import subprocess
import tempfile

BASE = datetime.datetime(2026, 12, 1, 10, 0, 0, tzinfo=datetime.timezone.utc)
SHOP = "-home-ana-shop"
SHOP_IS = "/home/ana/shop"
PRICES = """[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-haiku-9]
input = 1
output = 2
cache_read = 0
cache_write_5m = 1
cache_write_1h = 1
"""


def at(ms):
    moment = BASE + datetime.timedelta(milliseconds=ms)
    return moment.strftime("%Y-%m-%dT%H:%M:%S.") + f"{moment.microsecond // 1000:03}Z"


def back(text):
    moment = datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%S.%fZ").replace(tzinfo=datetime.timezone.utc)
    return round((moment - BASE).total_seconds() * 1000)


COUNT = [0]


def line(kind, ms, more, session="S"):
    COUNT[0] += 1
    one = {
        "type": kind, "uuid": f"u-{COUNT[0]}", "timestamp": at(ms), "sessionId": session, "cwd": SHOP_IS,
        "isSidechain": False, "version": "2.1.358",
    }
    one.update(more)
    return one


def person(ms, source="typed", text="go"):
    return line("user", ms, {"promptSource": source, "message": {"role": "user", "content": text}})


def task(ms, text="look", **more):
    return line("user", ms, {"isSidechain": True, "message": {"role": "user", "content": text}, **more})


def notice(ms):
    return line("user", ms, {
        "promptSource": "system", "origin": {"kind": "task-notification"},
        "message": {"role": "user", "content": "<task-notification>ended</task-notification>"},
    })


def usage(tokens):
    return {
        "input_tokens": tokens[0], "output_tokens": tokens[1], "cache_read_input_tokens": tokens[2],
        "cache_creation_input_tokens": tokens[3] + tokens[4],
        "cache_creation": {"ephemeral_5m_input_tokens": tokens[3], "ephemeral_1h_input_tokens": tokens[4]},
    }


FEW = (10, 1, 0, 0, 0)


def answer(ms, name, block, tokens=FEW, model="claude-opus-5-6"):
    message = {"id": name, "role": "assistant", "model": model, "content": [block], "usage": usage(tokens)}
    return line("assistant", ms, {"effort": "medium", "message": message})


def says(ms, name, **more):
    return answer(ms, name, {"type": "text", "text": "done"}, **more)


def uses(ms, name, tool, call, **more):
    return answer(ms, name, {"type": "tool_use", "id": call, "name": tool, "input": {"command": "ls"}}, **more)


def result(ms, call, failed=False):
    block = {"type": "tool_result", "tool_use_id": call, "content": "x"}
    if failed:
        block["is_error"] = True
    return line("user", ms, {"message": {"role": "user", "content": [block]}})


def about(call, kind="Explore", name="one", **more):
    return {"agentType": kind, "description": name, "toolUseId": call, "spawnDepth": 1, "finished": True, **more}


class World:
    def __init__(self):
        self.folder = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.folder.name).resolve()
        self.projects = self.root / "home/.claude/projects"
        self.projects.mkdir(parents=True)
        self.write("lab/lab.toml", "")
        self.prices = self.write("prices.toml", PRICES)

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def session(self, name, lines, project=SHOP):
        text = "".join(json.dumps(one, separators=(",", ":")) + "\n" for one in lines)
        return self.write(f"home/.claude/projects/{project}/{name}.jsonl", text)

    def agent(self, session, name, meta, lines, project=SHOP):
        base = f"home/.claude/projects/{project}/{session}/subagents/agent-{name}"
        if meta is not None:
            self.write(f"{base}.meta.json", json.dumps(meta))
        text = "".join(json.dumps(one, separators=(",", ":")) + "\n" for one in lines)
        return self.write(f"{base}.jsonl", text)

    def run(self, *words, program="cc-past", prices=True, env=None, cwd=None):
        words = [str(word) for word in words]
        if prices:
            words += ["--prices", str(self.prices)]
        variables = {
            "HOME": str(self.root / "home"), "TZ": "UTC", "CC_LAB_HOME": str(self.root / "lab"),
            "PATH": os.environ["PATH"], **(env or {}),
        }
        done = subprocess.run([program, *words], env=variables, cwd=cwd or self.root / "lab", capture_output=True, text=True)
        return done.returncode, done.stdout, done.stderr

    def json(self, *words, **more):
        code, out, err = self.run(*words, "--json", **more)
        if code != 0:
            raise RuntimeError(f"{words}: {code}: {err}")
        return [json.loads(one) for one in out.splitlines()]
