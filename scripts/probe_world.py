"""Invented sessions, to try cc-past by hand. Nothing here is of anybody."""
import datetime, json, os, pathlib, subprocess, sys

T0 = datetime.datetime(2026, 12, 1, 10, 0, 0, tzinfo=datetime.timezone.utc)
PRICES = """[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0
"""

def at(s):
    t = T0 + datetime.timedelta(milliseconds=round(s * 1000))
    return t.strftime("%Y-%m-%dT%H:%M:%S.") + f"{t.microsecond // 1000:03d}Z"

N = [0]
def line(kind, s, **more):
    N[0] += 1
    one = {"type": kind, "uuid": f"u{N[0]}", "timestamp": at(s), "sessionId": "x", "cwd": "/home/ana/shop", "isSidechain": False}
    one.update(more)
    return {k: v for k, v in one.items() if v is not ...}

def person(s, text="go", **more):
    return line("user", s, promptSource="typed", message={"role": "user", "content": text}, **more)

def task(s, text="look", **more):
    return line("user", s, isSidechain=True, message={"role": "user", "content": text}, **more)

def notice(s):
    return line("user", s, promptSource="system", origin={"kind": "task-notification"}, message={"role": "user", "content": "<task-notification>x</task-notification>"})

def usage(i=10, o=1, r=0, w5=0, w1=0):
    return {"input_tokens": i, "output_tokens": o, "cache_read_input_tokens": r, "cache_creation_input_tokens": w5 + w1,
            "cache_creation": {"ephemeral_5m_input_tokens": w5, "ephemeral_1h_input_tokens": w1}}

def answer(s, id, *blocks, model="claude-opus-5-6", tokens=None, **more):
    return line("assistant", s, effort="medium", message={"id": id, "role": "assistant", "model": model, "content": list(blocks), "usage": tokens or usage()}, **more)

def says(s, id, **more):
    return answer(s, id, {"type": "text", "text": "done"}, **more)

def use(call, name="Bash"):
    return {"type": "tool_use", "id": call, "name": name, "input": {"command": "ls"}}

def uses(s, id, call, name="Bash", **more):
    return answer(s, id, use(call, name), **more)

def result(s, *calls, bad=False, **more):
    return line("user", s, message={"role": "user", "content": [{"type": "tool_result", "tool_use_id": c, "content": "x", **({"is_error": True} if bad else {})} for c in calls]}, **more)

class World:
    def __init__(self, root):
        self.root = pathlib.Path(root)
        (self.root / "home/.claude/projects").mkdir(parents=True, exist_ok=True)
        (self.root / "lab").mkdir(exist_ok=True)
        (self.root / "lab/lab.toml").write_text("")
        (self.root / "prices.toml").write_text(PRICES)
        self.projects = self.root / "home/.claude/projects"

    def raw(self, name, text):
        path = self.projects / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text if isinstance(text, bytes) else text.encode())
        return path

    def session(self, id, lines, project="-home-ana-shop"):
        return self.raw(f"{project}/{id}.jsonl", "".join(json.dumps(l, ensure_ascii=False) + "\n" for l in lines))

    def agent(self, session, id, lines, about=None, project="-home-ana-shop"):
        if about is not None:
            self.raw(f"{project}/{session}/subagents/agent-{id}.meta.json", json.dumps(about))
        return self.raw(f"{project}/{session}/subagents/agent-{id}.jsonl", "".join(json.dumps(l, ensure_ascii=False) + "\n" for l in lines))

    def run(self, *arguments, prices=True, program="cc-past", env=None, tz="UTC"):
        words = [program, *arguments] + (["--prices", str(self.root / "prices.toml")] if prices else [])
        whole = {"HOME": str(self.root / "home"), "TZ": tz, "CC_LAB_HOME": str(self.root / "lab"), "PATH": os.environ["PATH"], **(env or {})}
        out = subprocess.run(words, env=whole, cwd=self.root / "lab", capture_output=True)
        return out.returncode, out.stdout.decode(errors="replace"), out.stderr.decode(errors="replace")

    def json(self, *arguments, **more):
        code, out, err = self.run(*arguments, "--json", **more)
        if err.strip() or code:
            print(f"   [{code}] {err.strip()}")
        return [json.loads(l) for l in out.splitlines()]

def about(kind, name, call, **more):
    return {"agentType": kind, "description": name, "toolUseId": call, "spawnDepth": 1, "model": "claude-opus-5-6", "effort": "medium", "finished": True, **more}

def clock(moment):
    t = datetime.datetime.fromisoformat(moment.replace("Z", "+00:00"))
    return round((t - T0).total_seconds(), 3)

def path(one):
    return " | ".join(f"{p['agent']} {clock(p['started'])}+{p['ms'] / 1000:g}" for p in one["path"])
