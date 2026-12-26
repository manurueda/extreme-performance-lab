"""Invented sessions of Claude Code, line by line, and what the program says of them. Nobody said any of it.

Everything that may never come out has the word `zqsaid`. Everything that is a name has `zqname`.
"""

import datetime
import json
import os
import subprocess
import sys
import tempfile

PROGRAM = os.environ.get("CC_PAST", "cc-past")
T0 = 1_796_119_200_000  # 2026-12-01T10:00:00.000Z
OPUS, HAIKU, NEXT = "claude-opus-5-6", "claude-haiku-5-5", "claude-next-1"
SAID = "zqsaid"
PRICES = """\
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-haiku-5-5]
input = 1
output = 5
cache_read = 0.1
cache_write_5m = 1.25
cache_write_1h = 2
"""
bad = good = 0


def stamp(ms):
    whole = datetime.datetime(1970, 1, 1) + datetime.timedelta(milliseconds=ms)
    return whole.strftime("%Y-%m-%dT%H:%M:%S.") + f"{ms % 1000:03d}Z"


def moment(text):
    """The milliseconds of a time such as 2026-10-25T00:50:00Z."""
    when = datetime.datetime.fromisoformat(text.replace("Z", "+00:00"))
    return round(when.timestamp() * 1000)


class File:
    """The lines of one agent. Times are seconds after `base`."""

    def __init__(self, base=T0, agent=None, cwd="/home/ana/zqsaid/zqname-shop", session="s"):
        self.base, self.agent, self.cwd, self.session, self.lines, self.n = base, agent, cwd, session, [], 0

    def put(self, kind, s, **more):
        self.n += 1
        line = {"type": kind, "uuid": f"{self.agent or 'main'}-{self.n}", "sessionId": self.session, "cwd": self.cwd,
                "isSidechain": self.agent is not None, "version": "2.1.358", "gitBranch": SAID}
        if s is not None:
            line["timestamp"] = stamp(self.base + round(s * 1000))
        if self.agent:
            line["agentId"] = self.agent
        line.update(more)
        self.lines.append(json.dumps(line, ensure_ascii=False))
        return self

    def raw(self, text):
        self.lines.append(text)
        return self

    def user(self, s, content=None, **more):
        content = f"{SAID} something" if content is None else content
        return self.put("user", s, message={"role": "user", "content": content}, **more)

    def person(self, s, how="typed", content=None):
        return self.user(s, content, promptSource=how)

    def notice(self, s):
        return self.user(s, promptSource="system", origin={"kind": "task-notification"})

    def peer(self, s):
        return self.user(s, isMeta=True, origin={"kind": "peer", "from": SAID})

    def task(self, s):
        return self.user(s)

    def later(self, s):
        return self.user(s, isMeta=True)

    def wrote(self, s, id, model=OPUS, tokens=(0, 0, 0, 0, 0), tool=None, inner=True, **more):
        """A line of an answer. `tokens`: input, output, read, 5 minutes, 1 hour. `tool`: (id, name)."""
        block = {"type": "text", "text": SAID}
        if tool:
            block = {"type": "tool_use", "id": tool[0], "name": tool[1], "input": {"command": SAID, "file_path": f"/home/ana/{SAID}"}}
        i, o, r, five, hour = tokens
        usage = {"input_tokens": i, "output_tokens": o, "cache_read_input_tokens": r, "cache_creation_input_tokens": five + hour}
        if inner:
            usage["cache_creation"] = {"ephemeral_5m_input_tokens": five, "ephemeral_1h_input_tokens": hour}
        message = {"id": id, "role": "assistant", "model": model, "content": [block], "stop_reason": None, "usage": usage}
        return self.put("assistant", s, message=message, **{"effort": "medium", **more})

    def result(self, s, *ids, failed=False):
        blocks = [{"type": "tool_result", "tool_use_id": id, "content": f"{SAID} result", **({"is_error": True} if failed else {})} for id in ids]
        return self.put("user", s, message={"role": "user", "content": blocks}, toolUseResult={"stdout": SAID, "filePath": f"/home/ana/{SAID}"})

    def text(self, end="\n"):
        return end.join(self.lines) + end


class World:
    """A home with the files of Claude Code, and a lab with prices."""

    def __init__(self, prices=PRICES):
        self.folder = tempfile.TemporaryDirectory(prefix="zqsaid-")
        self.root = self.folder.name
        self.home = os.path.join(self.root, "home")
        self.claude = os.path.join(self.home, ".claude")
        self.projects = os.path.join(self.claude, "projects")
        self.lab = os.path.join(self.root, "lab")
        self.project = os.path.join(self.projects, "-home-ana-zqsaid-zqname-shop")
        os.makedirs(self.project)
        os.makedirs(self.lab)
        if prices is not None:
            self.write(os.path.join(self.lab, "prices.toml"), prices)

    def write(self, path, text):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as out:
            out.write(text if isinstance(text, bytes) else text.encode("utf-8", "surrogatepass"))
        return path

    def session(self, id, file, project=None):
        text = file.text() if isinstance(file, File) else file
        return self.write(os.path.join(project or self.project, f"{id}.jsonl"), text)

    def agent(self, session, id, file, meta=None, project=None):
        inside = os.path.join(project or self.project, session, "subagents")
        text = file.text() if isinstance(file, File) else file
        path = self.write(os.path.join(inside, f"agent-{id}.jsonl"), text)
        if meta is not None:
            self.write(os.path.join(inside, f"agent-{id}.meta.json"), meta if isinstance(meta, (str, bytes)) else json.dumps(meta))
        return path

    def env(self, **more):
        env = {"HOME": self.home, "CC_LAB_HOME": self.lab, "TZ": "UTC", "PATH": os.environ["PATH"]}
        env.update(more)
        return {key: value for key, value in env.items() if value is not None}

    def ask(self, *words, cwd=None, env=None, timeout=60, **more):
        done = subprocess.run([PROGRAM, *words], capture_output=True, env=env or self.env(**more), cwd=cwd or self.home, timeout=timeout, stdin=subprocess.DEVNULL)
        return done.returncode, done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace")

    def json(self, *words, **more):
        code, out, err = self.ask(*words, "--json", **more)
        if code != 0:
            raise SystemExit(f"{words} ended with {code}: {err}")
        return [json.loads(line) for line in out.splitlines()]


def meta(description="zqname agent", call=None, kind="general-purpose", parent=None, **more):
    out = {"agentType": kind, "description": description, "spawnDepth": 1, "model": OPUS, "effort": "medium", "finished": True}
    if call:
        out["toolUseId"] = call
    if parent:
        out["parentAgentId"] = parent
    return {**out, **more}


def part(name):
    print(f"\n#### {name}")


def near(a, b):
    if isinstance(a, bool) or isinstance(b, bool) or a is None or b is None:
        return a is b or a == b
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(a - b) < 1e-9 * max(1, abs(a), abs(b))
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(near(a[k], b[k]) for k in a)
    if isinstance(a, (list, tuple)) and isinstance(b, (list, tuple)):
        return len(a) == len(b) and all(map(near, a, b))
    return a == b


def eq(name, got, want):
    global bad, good
    if near(got, want):
        good += 1
        return True
    bad += 1
    print(f"BAD {name}\n    got  {got!r}\n    want {want!r}")
    return False


def ok(name, true, say=""):
    global bad, good
    if true:
        good += 1
        return True
    bad += 1
    print(f"BAD {name} {say}")
    return False


def look(title, said):
    """Shows an answer to whoever reads this."""
    code, out, err = said
    print(f"---- {title}: ends with {code}")
    if out.strip():
        print("\n".join("  | " + line for line in out.rstrip("\n").split("\n")))
    if err.strip():
        print("\n".join("  ! " + line for line in err.rstrip("\n").split("\n")))


def done():
    print(f"\n{good} good, {bad} bad")
