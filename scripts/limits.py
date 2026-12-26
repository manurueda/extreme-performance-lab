#!/usr/bin/env python3
"""The limits of cc-past, tried from outside: sessions that are made up here, and what it says of them.

  limits.py cases    one by one, each with what it should say
  limits.py model    many invented sessions, next to the same numbers worked out here
  limits.py broken   the same sessions with damage in them: nothing may crash, leak or stop adding up
  limits.py speed    how long and how much memory, for large ones
"""
import json
import os
import random
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import time

SHOP = "-home-ana-shop"
SHOP_IS = "/home/ana/shop"
A = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"
B = "77ab0000-bbbb-4bbb-8bbb-0000000000e2"
SECRET = "quiet-horse"
DAY = 86_400
T0 = 1_796_119_200_000  # 2026-12-01T10:00:00Z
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
PRICE = {"claude-opus-5-6": [4.0, 20.0, 0.2, 5.0, 8.0], "claude-haiku-9": [1, 2, 0, 1, 1]}
KINDS = ["input", "output", "cache_read", "cache_write_5m", "cache_write_1h"]
FEW = [10, 1, 0, 0, 0]
BAD = []


def stamp(ms):
    whole, rest = divmod(ms, 1000)
    return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(whole)) + f".{rest:03d}Z"


def at(seconds):
    return stamp(T0 + round(seconds * 1000))


class World:
    def __init__(self):
        self.root = os.path.realpath(tempfile.mkdtemp(prefix="limits-"))
        self.home = f"{self.root}/home"
        self.projects = f"{self.home}/.claude/projects"
        os.makedirs(self.projects)
        self.write("lab/lab.toml", "")
        self.prices = self.write("prices.toml", PRICES)

    def write(self, name, data):
        path = f"{self.root}/{name}"
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as out:
            out.write(data if isinstance(data, bytes) else data.encode())
        return path

    def session(self, name, lines, project=SHOP, tail=b""):
        return self.write(f"home/.claude/projects/{project}/{name}.jsonl", text(lines) + tail)

    def agent(self, session, name, about, lines, project=SHOP, tail=b""):
        base = f"home/.claude/projects/{project}/{session}/subagents/agent-{name}"
        if about is not None:
            self.write(f"{base}.meta.json", about if isinstance(about, bytes) else json.dumps(about))
        return self.write(f"{base}.jsonl", text(lines) + tail)

    def env(self, more=None):
        env = {"HOME": self.home, "TZ": "UTC", "CC_LAB_HOME": f"{self.root}/lab", "PATH": os.environ["PATH"]}
        env.update(more or {})
        return env

    def run(self, *arguments, env=None, seconds=60, cwd=None, prices=True):
        more = ["--prices", self.prices] if prices else []
        began = time.time()
        try:
            done = subprocess.run(["cc-past", *arguments, *more], env=self.env(env), cwd=cwd or f"{self.root}/lab",
                                  capture_output=True, timeout=seconds, stdin=subprocess.DEVNULL)
            code, out, err = done.returncode, done.stdout.decode(errors="replace"), done.stderr.decode(errors="replace")
        except subprocess.TimeoutExpired:
            code, out, err = "it hangs", "", ""
        return code, out, err, time.time() - began

    def json(self, *arguments, **more):
        code, out, err, _ = self.run(*arguments, "--json", **more)
        if code != 0:
            raise SystemExit(f"{arguments}: {code}: {err}")
        return [json.loads(line) for line in out.splitlines()]

    def one(self, *arguments, **more):
        all_of_them = self.json(*arguments, **more)
        assert len(all_of_them) == 1, (arguments, len(all_of_them))
        return all_of_them[0]

    def shell(self, script, seconds=60):
        done = subprocess.run(["bash", "-c", script], env=self.env(), cwd=f"{self.root}/lab", capture_output=True, timeout=seconds)
        return done.returncode, done.stdout.decode(errors="replace"), done.stderr.decode(errors="replace")

    def gone(self):
        subprocess.run(["chmod", "-R", "u+rwX", self.root], check=False)
        assert "/limits-" in self.root
        shutil.rmtree(self.root)


def text(lines):
    return b"".join((line if isinstance(line, bytes) else json.dumps(line).encode()) + b"\n" for line in lines)


NEXT = [0]


def line(kind, seconds, **more):
    NEXT[0] += 1
    one = {"type": kind, "uuid": f"u-{NEXT[0]}", "timestamp": at(seconds), "sessionId": A, "cwd": SHOP_IS,
           "isSidechain": False, "version": "2.1.358"}
    one.update(more)
    return one


def person(seconds, said="go", **more):
    return line("user", seconds, **{"promptSource": "typed", "message": {"role": "user", "content": said}, **more})


def task(seconds, said="look", **more):
    return line("user", seconds, **{"isSidechain": True, "message": {"role": "user", "content": said}, **more})


def notice(seconds):
    return line("user", seconds, promptSource="system", origin={"kind": "task-notification"},
                message={"role": "user", "content": "<task-notification>it has ended</task-notification>"})


def usage(tokens):
    return {"input_tokens": tokens[0], "output_tokens": tokens[1], "cache_read_input_tokens": tokens[2],
            "cache_creation_input_tokens": tokens[3] + tokens[4],
            "cache_creation": {"ephemeral_5m_input_tokens": tokens[3], "ephemeral_1h_input_tokens": tokens[4]}}


def answer(seconds, name, tokens, block, model="claude-opus-5-6", **more):
    message = {"id": name, "role": "assistant", "model": model, "content": [block], "usage": usage(tokens)}
    return line("assistant", seconds, effort="medium", message=message, **more)


def says(seconds, name, said="it is done", tokens=FEW, **more):
    return answer(seconds, name, tokens, {"type": "text", "text": said}, **more)


def uses(seconds, name, tool, call, tokens=FEW, **more):
    return answer(seconds, name, tokens, {"type": "tool_use", "id": call, "name": tool, "input": {"command": "ls"}}, **more)


def result(seconds, call, failed=False):
    block = {"type": "tool_result", "tool_use_id": call, "content": "a file"}
    if failed:
        block["is_error"] = True
    return line("user", seconds, message={"role": "user", "content": [block]})


def about(kind, description, call, **more):
    return {"agentType": kind, "description": description, "toolUseId": call, "spawnDepth": 1, "model": "claude-opus-5-6",
            "effort": "medium", "finished": True, **more}


def pick(value, *names):
    return [value[name] for name in names]


def check(name, got, want):
    if got == want:
        print(f"ok    {name}")
    else:
        BAD.append(name)
        print(f"BAD   {name}\n        got   {got}\n        want  {want}")


def show(name, value):
    print(f"see   {name}")
    for one in str(value).rstrip("\n").splitlines()[:40]:
        print(f"        {one[:230]}")


# ---------------------------------------------------------------------------------------------------------------- cases


def cases():
    print("== half an emoji: JSON.stringify writes it as \\ud83d, and that is good JSON")
    w = World()
    w.session(A, [person(0), says(10, "m1"), person(100, "look at \ud83d"), says(110, "m2")])
    check("half an emoji in what the person writes", pick(w.one("list"), "rounds", "working_ms", "requests", "broken_lines"),
          [2, 20_000, 2, 0])
    w.session(A, [person(0), says(10, "m1", "done \ud83d", [1000, 1000, 0, 0, 0])])
    check("half an emoji in what the model says", pick(w.one("list"), "requests", "cost_usd", "broken_lines"), [1, 0.024, 0])
    block = {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "echo \ud83d"}}
    w.session(A, [person(0), answer(10, "m1", FEW, block), result(12, "t1")])
    check("half an emoji in what a tool is asked", pick(w.one("list"), "requests", "broken_lines"), [1, 0])
    w.session(A, [person(0), uses(5, "m1", "Agent", "t1"), result(40, "t1"), says(45, "m2")])
    w.agent(A, "a1", about("Explore", "Look at \ud83d", "t1"), [task(5), says(39, "s1")])
    code, out, err, _ = w.run("show", A, "--json")
    got = json.loads(out)["by_agent"][1]
    check("half an emoji in what an agent is for", [got["type"], got["parent"], got["name"] is None, err.strip()],
          ["Explore", "main", False, ""])
    w.agent(A, "a1", about("Explore", "Look", "t1"), [task(5, "look at \ud83d"), says(39, "s1")])
    check("half an emoji in what an agent is asked", pick(w.one("show", A)["by_agent"][1], "stretches", "working_ms"), [1, 34_000])
    w.gone()

    print("== a tool whose name has the whole call in it, as the model writes it sometimes")
    w = World()
    odd = f'Task" prompt="Find why {SECRET} is slow in /home/ana/{SECRET}/till.rs" subagent_type="Explore'
    w.session(A, [person(0), uses(5, "m1", odd, "t1"), result(9, "t1", True), says(10, "m2")])
    page = f"{w.root}/page.html"
    for arguments in [["show", A], ["show", A, "--json"], ["show", A, "--no-names"], ["page", A, "--out", page],
                      ["page", A, "--out", page, "--no-names"]]:
        code, out, err, _ = w.run(*arguments)
        if arguments[0] == "page":
            out += open(page).read()
        check(f"what was said does not get out of {' '.join(arguments).replace(A, 'A').replace(w.root, '')}",
              SECRET in out + err, False)
    show("show", w.run("show", A)[1])
    w.gone()

    print("== the same lines twice")
    w = World()
    lines = [person(0), uses(5, "m1", "Bash", "t1"), result(8, "t1"), says(10, "m2")]
    w.session(A, lines + lines)
    one = w.one("show", A)
    got = pick(one, "rounds", "requests", "working_ms") + pick(one["by_tool"][0], "calls", "total_ms") + [one["by_agent"][0]["stretches"]]
    check("a file with its lines twice (the same uuid)", got, [1, 2, 10_000, 1, 3000, 1])
    # An agent that is born with a copy of the conversation.
    main = [person(0), uses(5, "m1", "Bash", "t1"), result(8, "t1"), uses(10, "m2", "Agent", "t2"), result(40, "t2"), says(45, "m3")]
    w.session(A, main)
    copy = [{**one, "isSidechain": True, "agentId": "f1"} for one in main[:4]]
    w.agent(A, "f1", about("fork", "Go on", "t2"), copy + [task(10.1), says(20, "s1"), uses(21, "s2", "Read", "t3"), result(22, "t3"), says(39, "s3")])
    one = w.one("show", A)
    tools = {tool["tool"]: pick(tool, "calls", "unfinished", "total_ms") for tool in one["by_tool"]}
    check("an agent whose file begins with a copy of the main one: requests", one["requests"], 6)
    check("an agent whose file begins with a copy of the main one: tools", tools,
          {"Agent": [1, 0, 30_000], "Bash": [1, 0, 3000], "Read": [1, 0, 1000]})
    show("its agents", [pick(agent, "agent", "started", "stretches", "working_ms", "tools", "path_ms") for agent in one["by_agent"]])
    w.gone()

    print("== requests before any message, and a day that somebody asks for")
    w = World()
    old = line("user", 0, message={"role": "user", "content": "go"})
    w.session(A, [old, says(5, "m1", tokens=[1000, 1000, 0, 0, 0]), says(9, "m2"), person(DAY), says(DAY + 10, "m3")])
    whole = {one["key"]: one["requests"] for one in w.json("cost", "--by", "day")}
    day = lambda day: {one["key"]: one["requests"] for one in w.json("cost", "--by", "day", "--since", day, "--until", day)}
    check("the days asked for one by one say what they say together", [day("2026-12-01"), day("2026-12-02")],
          [{"2026-12-01": whole["2026-12-01"]}, {"2026-12-02": whole["2026-12-02"]}])
    w.gone()

    print("== dates at the end of the calendar")
    w = World()
    w.session(A, [person(0), says(10, "m1")])
    for arguments in [["--until", "9999-12-31"], ["--until", "9999-12-30"], ["--until", "9999-01-01"], ["--since", "0001-01-01"],
                      ["--since", "1969-01-01", "--until", "2100-01-01"], ["--until", "2099-12-31T00:00:00Z"]]:
        code, out, err, _ = w.run("list", "--json", *arguments)
        check(f"list {' '.join(arguments)}", [code, len(out.splitlines()), err.strip()], [0, 1, ""])
    for name, when in [("year 9999", "9999-12-31T23:59:59.999Z"), ("year 9999, a little before", "9999-12-30T21:00:00.000Z"), ("1969", "1969-12-31T23:59:59.000Z"),
                       ("year 1", "0001-01-01T00:00:00.000Z"), ("a leap second", "2026-12-01T10:00:60.000Z"), ("nanoseconds", "2026-12-01T10:00:07.123456789Z"),
                       ("an offset", "2026-12-01T11:00:07+01:00"), ("no zone", "2026-12-01T10:00:07.000")]:
        w.session(A, [person(0), {**says(5, "m1"), "timestamp": when}, says(10, "m2")])
        said = []
        for arguments in [["list", "--json"], ["show", A], ["cost", "--by", "day", "--json"], ["page", A, "--out", f"{w.root}/page.html"]]:
            code, out, err, _ = w.run(*arguments, env={"TZ": "Pacific/Kiritimati"})
            said.append(code)
            if arguments == ["list", "--json"]:
                numbers = pick(json.loads(out), "started", "ended", "elapsed_ms", "working_ms", "requests")
        check(f"a line of {name}", said, [0, 0, 0, 0])
        show("  what it says", numbers)
    w.gone()

    print("== nobody reads what it says")
    w = World()
    w.session(A, [person(0), says(10, "m1")])
    w.session(B, [])
    code, out, _ = w.shell(f"(sleep 0.4; exec cc-past list) 2>&1 | true; echo ${{PIPESTATUS[0]}}")
    check("list 2>&1, and the reader has gone before the first note", out.strip(), "0")
    code, out, _ = w.shell("cc-past list 2>&1 | head -1; echo ${PIPESTATUS[0]}")
    show("list 2>&1 | head -1", out)
    code, out, _ = w.shell(f"cc-past list 2> /dev/full; echo $?")
    show("list 2> /dev/full: what it ends with", out.strip().splitlines()[-1])
    code, out, _ = w.shell(f"cc-past show {A} --json --prices ../prices.toml | head -c 1 > /dev/null; echo ${{PIPESTATUS[0]}}")
    check("show --json | head -c 1", out.strip(), "0")
    code, out, err = w.shell(f"cc-past show {A} --json --prices ../prices.toml > /dev/full; echo $?")
    check("show > /dev/full", out.strip(), "2")
    show("what it says then", err)
    w.gone()

    print("== the same session in two folders")
    w = World()
    w.session(A, [person(0), says(10, "m1")])
    w.session(A, [person(0), says(10, "m1")], project="-home-ana-shop-web")
    code, out, err, _ = w.run("list")
    short = out.splitlines()[1].split()[0]
    code, out, err, _ = w.run("show", short)
    check(f"what list calls it ({short}) is good for show", code, 0)
    show("what it says", err)
    check("and its whole name is good", w.run("show", A)[0], 0)
    check("cost counts it once", w.one("cost", "--by", "model")["requests"], 1)
    w.gone()

    print("== what is not a file")
    w = World()
    w.session(A, [person(0), says(10, "m1")])
    pipe = f"{w.root}/pipe"
    os.mkfifo(pipe)
    code, out, err, _ = w.run("list", "--prices", pipe, seconds=5, prices=False)
    show("--prices with a pipe where nobody writes", [code, err.strip()])
    os.mkfifo(f"{w.projects}/{SHOP}/{B}.jsonl")
    code, out, err, _ = w.run("list", "--json", seconds=5)
    check("a pipe in the place of a session", [code, len(out.splitlines())], [0, 1])
    show("what it says", err)
    os.makedirs(f"{w.projects}/{SHOP}/folder.jsonl")
    os.symlink("/nowhere", f"{w.projects}/{SHOP}/gone.jsonl")
    code, out, err, _ = w.run("list", "--json", seconds=5)
    check("a folder and a link to nowhere called like sessions", [code, len(out.splitlines())], [0, 1])
    show("what it says", err)
    os.symlink("..", f"{w.projects}/{SHOP}/loop")
    os.makedirs(f"{w.projects}/{SHOP}/{A}/subagents")
    os.symlink("..", f"{w.projects}/{SHOP}/{A}/subagents/up")
    w.agent(A, "a1", about("Explore", "Look", "t9"), [task(1), says(2, "s1")])
    code, out, err, _ = w.run("show", A, "--json", seconds=20)
    check("a loop of links: how many agents", [code, json.loads(out)["agents"]], [0, 1])
    w.gone()

    print("== nothing at all")
    w = World()
    for arguments in [["list"], ["list", "--json"], ["cost", "--by", "day"], ["cost", "--by", "day", "--json"], ["show", A], ["compare", A, B]]:
        code, out, err, _ = w.run(*arguments)
        show(f"no sessions: {' '.join(arguments)}", [code, out, err.strip()])
    w.session(A, [])
    w.session(B, [person(0)])
    page = f"{w.root}/page.html"
    for arguments in [["list"], ["show", A], ["show", A, "--json"], ["show", B], ["show", B, "--json"], ["compare", A, B], ["page", A, "--out", page],
                      ["page", B, "--out", page], ["cost", "--by", "model"]]:
        code, out, err, _ = w.run(*arguments)
        print(f"see   an empty file and one with only a message: {' '.join(arguments).replace(A, 'EMPTY').replace(B, 'ASKED').replace(w.root, '')}: {code}")
        show("  it says", out + err)
        for wrong in ["NaN", "inf", "panicked"]:
            check(f"  no {wrong}", wrong in out + err + (open(page).read() if arguments[0] == "page" else ""), False)
    w.agent(A, "a1", None, [])
    w.agent(A, "b2", about("Explore", "Look", "t1"), [task(5)])
    one = w.one("show", A)
    show("a session with an empty main file and two agents that did nothing", [pick(one, "agents", "started", "elapsed_ms"), one["by_agent"]])
    w.gone()

    print("== another order")
    w = World()
    w.session(A, [person(0), result(8, "t1"), uses(5, "m1", "Bash", "t1"), says(10, "m2")])
    one = w.one("show", A)
    show("a result that is written before its use", [pick(one, "working_ms", "elapsed_ms"), one["by_tool"]])
    w.session(A, [person(0), uses(5, "m1", "Bash", "t1"), uses(5.5, "m1", "Read", "t2"), result(9, "t2"), result(8, "t1"), says(10, "m2")])
    one = w.one("show", A)
    check("two results that come in another order", pick(one, "working_ms") + sorted(tool["total_ms"] for tool in one["by_tool"]), [10_000, 3000, 3500])
    w.session(A, [says(10, "m1"), person(0), says(20, "m2")])
    show("an answer that is written before its message", pick(w.one("list"), "rounds", "working_ms", "elapsed_ms", "requests"))
    w.gone()

    print("== whose the wait is, when the clocks of two files are not the same to the millisecond")
    for after in [-0.005, 0, 0.001, 0.005]:
        w = World()
        w.session(A, [person(0), uses(10, "m1", "Agent", "t1"), result(610, "t1", True), says(612, "m2")])
        w.agent(A, "a1", about("Explore", "Look", "t1"), [task(10), uses(12, "s1", "Bash", "t2"), result(610 + after, "t2", True)])
        one = w.one("show", A)
        got = {agent["agent"]: round(agent["path_ms"] / 1000) for agent in one["by_agent"]}
        check(f"an agent whose last line is {after * 1000:.0f} ms after the answer that the main one waited for", got, {"main": 12, "a1": 600})
        w.gone()

    print("== a zone that nobody knows")
    w = World()
    w.session(A, [person(0), says(10, "m1")])
    for zone in ["Mars/Phobos", "", ":", "EST5EDT", "UTC-3"]:
        code, out, err, _ = w.run("list", env={"TZ": zone})
        show(f"TZ={zone}", [code, out.splitlines()[1][:60], err.strip()])
    w.gone()

    print("== long names")
    w = World()
    w.session(A, [person(0), uses(5, "m1", "Agent", "t1"), result(40, "t1"), says(45, "m2")])
    w.agent(A, "a1", about("Explore", "Look " * 200, "t1"), [task(5), says(39, "s1")])
    code, out, err, _ = w.run("show", A)
    show("the longest line of show when a description has 1000 characters", max(len(one) for one in out.splitlines()))
    w.gone()

    print("== names that are left with --no-names")
    w = World()
    model = "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/acme-till"
    w.session(A, [person(0), {**says(10, "m1"), "message": {**says(10, "m1")["message"], "model": model}}, uses(12, "m2", "Agent", "t1"), result(40, "t1")])
    w.agent(A, "facade", about("Explore", "Mend the facade", "t1"), [task(12), says(39, "s1")])
    code, out, err, _ = w.run("show", A, "--json", "--no-names")
    check("the name of an agent that is made of the letters of a number", "facade" in out, False)
    check("the name of a model that somebody has given it", "acme-till" in out, False)
    w.gone()

    print("== what cannot be read")
    if os.getuid() != 0:
        w = World()
        w.session(A, [person(0), uses(5, "m1", "Agent", "t1"), result(40, "t1"), says(45, "m2")])
        w.agent(A, "a1", about("Explore", "Look", "t1"), [task(5), says(39, "s1")])
        w.session(B, [person(0), says(5, "m9")], project="-srv-quiet-horse")
        shut = [f"{w.projects}/{SHOP}/{A}/subagents/agent-a1.meta.json", f"{w.projects}/{SHOP}/{A}/subagents", f"{w.projects}/{SHOP}/{A}",
                f"{w.projects}/-srv-quiet-horse", f"{w.projects}/{SHOP}/{A}.jsonl", w.projects]
        for path in shut:
            mode = os.stat(path).st_mode & 0o777
            os.chmod(path, 0)
            for arguments in [["list", "--json"], ["show", A]]:
                code, out, err, _ = w.run(*arguments)
                show(f"{arguments[0]} without {path.replace(w.projects, '…')}: {code}, {len(out.splitlines())} lines", err)
                check("  no path in it", any(one in err + out for one in [w.root, ".claude", "-srv", "-home", SECRET]), False)
            os.chmod(path, mode)
        w.gone()

    print("== odd bytes")
    w = World()
    good = [person(0), says(10, "m1")]
    for name, data, want in [
        ("a mark at the beginning (BOM)", b"\xef\xbb\xbf" + text(good), [1, 1, 0]),
        ("the ends of lines of Windows", text(good).replace(b"\n", b"\r\n"), [1, 1, 0]),
        ("zeros at the end, as after a power cut", text(good) + b"\0" * 5000, [1, 1, 1]),
        ("half a line, and another one behind it in the same line", text(good) + text([says(20, "m2")])[:-30] + text([says(30, "m3"), says(40, "m4")]), [1, 2, 1]),
        ("bytes that are no text in what somebody said", text([person(0), says(5, "m0", "XX")]).replace(b"XX", b"\xff\xfe") + text([says(10, "m1")]), [1, 2, 0]),
        ("empty lines", b"\n\n" + text(good).replace(b"\n", b"\n\n \n") + b"\n", [1, 1, 0]),
        ("a list in the place of a line", b"[1]\n" + text(good), [1, 1, 1]),
        ("128 lists inside of each other in what nobody looks at", text(good + [b'{"type":"user","x":' + b"[" * 3000 + b"]" * 3000 + b"}"]), [1, 1, 0]),
    ]:
        w.write(f"home/.claude/projects/{SHOP}/{A}.jsonl", data)
        check(name, pick(w.one("list"), "rounds", "requests", "broken_lines"), want)
    w.gone()

    print("== a line that is too long")
    w = World()
    image = {"type": "image", "source": {"type": "base64", "data": "A" * (33 << 20)}}
    w.session(A, [person(0), says(10, "m1"), person(100, [{"type": "text", "text": "look"}, image]), says(110, "m2")])
    code, out, err, spent = w.run("list", "--json")
    show("a message of 33 MiB: rounds, working_ms, broken_lines", pick(json.loads(out), "rounds", "working_ms", "broken_lines") + [err.strip(), round(spent, 2)])
    w.gone()

    print("== where a page can go")
    w = World()
    w.session(A, [person(0), says(10, "m1")])
    before = sorted(os.path.join(folder, name) for folder, _, names in os.walk(w.home) for name in names)
    inside = f"{w.projects}/{SHOP}"
    os.symlink(f"{w.home}/.claude/new.html", f"{w.root}/link.html")
    os.makedirs(f"{w.root}/copy/projects/{SHOP}")
    shutil.copy(f"{inside}/{A}.jsonl", f"{w.root}/copy/projects/{SHOP}/{A}.jsonl")
    for name, arguments, cwd in [
        ("page.html, from inside of the folder", ["--out", "page.html"], inside),
        ("../../page.html, from inside", ["--out", "../../page.html"], inside),
        ("a link that leads inside", ["--out", f"{w.root}/link.html"], None),
        ("inside, with --from somewhere else", ["--out", f"{inside}/page.html", "--from", f"{w.root}/copy"], None),
        ("the file of a session, with --from somewhere else", ["--out", f"{inside}/{A}.jsonl", "--from", f"{w.root}/copy"], None),
        ("nothing", ["--out", ""], None), ("..", ["--out", ".."], None), ("a folder that is not there", ["--out", "no/page.html"], None),
        ("-", ["--out", "-"], None),
    ]:
        code, out, err, _ = w.run("page", A, *arguments, cwd=cwd)
        show(f"--out {name}", [code, out.strip(), err.strip()])
    after = sorted(os.path.join(folder, name) for folder, _, names in os.walk(w.home) for name in names)
    check("nothing new where Claude Code has its things", after, before)
    w.gone()

    print("== a page in the place of what is not a file")
    w = World()
    w.session(A, [person(0), says(10, "m1")])
    pipe, device = f"{w.root}/lab/pipe", f"{w.root}/lab/device"
    os.mkfifo(pipe)
    code, out, err, _ = w.run("page", A, "--out", pipe, seconds=5)
    show("--out PIPE: what is there after it", [code, "a pipe" if stat.S_ISFIFO(os.lstat(pipe).st_mode) else "a file", err.strip()])
    # /dev/null of a container, where everybody is root. This one is only a copy of it.
    if subprocess.run(["sudo", "-n", "mknod", "-m", "666", device, "c", "1", "3"], capture_output=True).returncode == 0:
        env = [f"{name}={value}" for name, value in w.env().items()]
        done = subprocess.run(["sudo", "-n", "env", *env, shutil.which("cc-past"), "page", A, "--out", device, "--prices", w.prices], capture_output=True, cwd=f"{w.root}/lab")
        check("root, and --out with a copy of /dev/null: it is still a device", [done.returncode, stat.S_ISCHR(os.lstat(device).st_mode)], [2, True])
        subprocess.run(["sudo", "-n", "chown", "-R", str(os.getuid()), w.root], capture_output=True)
    w.gone()

    print("== a page that does not fit, and one where nobody may write")
    w = World()
    w.session(A, [person(0), says(10, "m1")])
    small = f"{w.root}/small"
    os.makedirs(small)
    if subprocess.run(["sudo", "-n", "mount", "-t", "tmpfs", "-o", f"size=8k,uid={os.getuid()}", "tmpfs", small], capture_output=True).returncode == 0:
        w.write("small/page.html", "the old one")
        code, out, err, _ = w.run("page", A, "--out", f"{small}/page.html")
        check("a full disk: the old page is there, and nothing else", [code, open(f"{small}/page.html").read(), os.listdir(small)], [2, "the old one", ["page.html"]])
        show("what it says", err)
        subprocess.run(["sudo", "-n", "umount", small], capture_output=True)
    os.chmod(small, 0o500)
    code, out, err, _ = w.run("page", A, "--out", f"{small}/page.html")
    show("a folder where nobody may write", [code, err.strip()])
    w.gone()

    print("== an hour of work, and then an agent of one minute that is born with a copy of it")
    w = World()
    main = [person(0)]
    for n in range(36):
        main += [uses(n * 100 + 5, f"m{n}", "Bash", f"t{n}"), result(n * 100 + 95, f"t{n}")]
    main += [uses(3600, "m-fork", "Agent", "t-fork")]
    copy = [{**one, "isSidechain": True, "agentId": "f1"} for one in main[:-1]]
    w.session(A, main + [result(3661, "t-fork"), says(3665, "m-end")])
    w.agent(A, "f1", about("fork", "Say how it goes", "t-fork"), copy + [task(3600.1), says(3660, "s1")])
    one = w.one("show", A)
    fork = one["by_agent"][1]
    check("when it began, and for how long it worked", pick(fork, "started", "working_ms", "tools"), [at(3600.1), 59_900, 0])
    bash = next(tool for tool in one["by_tool"] if tool["tool"] == "Bash")
    check("the calls of Bash and their time", pick(bash, "calls", "total_ms"), [36, 3_240_000])
    check("how many worked at once", one["at_once"], {"most": 2, "ms": {"1": 3_605_100, "2": 59_900}})
    w.gone()

    print("== a session where every line is broken")
    w = World()
    w.session(A, [person(0), says(10, "m1")])
    w.write(f"home/.claude/projects/{SHOP}/{B}.jsonl", b"\0" * 4096)
    code, out, err, _ = w.run("list", "--json")
    show("a file full of zeros, as after a power cut: list says", [code, len(out.splitlines()), err.strip()])
    show("show says of it", pick(w.one("show", B), "broken_lines", "requests"))
    w.gone()

    print("== a day of 25 hours, and one of 23")
    w = World()
    for number, when in enumerate(["2026-10-24T21:30:00.000Z", "2026-10-24T22:30:00.000Z", "2026-10-25T22:30:00.000Z", "2026-10-25T23:30:00.000Z",
                                   "2026-03-28T23:30:00.000Z", "2026-03-29T21:30:00.000Z", "2026-03-29T22:30:00.000Z"]):
        w.session(f"s{number}", [{**person(0), "timestamp": when}, {**says(0, f"m{number}"), "timestamp": when.replace("30:00.000", "31:00.000")}])
    madrid = {"TZ": "Europe/Madrid"}
    check("each day with its requests", {row["key"][5:]: row["requests"] for row in w.json("cost", "--by", "day", env=madrid)},
          {"03-29": 2, "03-30": 1, "10-24": 1, "10-25": 2, "10-26": 1})
    check("those two days alone", [sum(row["requests"] for row in w.json("cost", "--by", "day", "--since", day, "--until", day, env=madrid)) for day in ["2026-03-29", "2026-10-25"]], [2, 2])
    w.gone()

    print("== a clock that goes back two seconds while the main one waits, and an agent that is interrupted")
    w = World()
    w.session(A, [person(0), uses(10, "m1", "Agent", "t1"), result(608.1, "t1"), says(612, "m2")])
    w.agent(A, "a1", about("Explore", "Look", "t1"), [task(10), uses(12, "s1", "Bash", "t2"), result(600, "t2"), says(610, "s2")])
    one = w.one("show", A)
    check("whose the ten minutes are", {agent["agent"]: round(agent["path_ms"] / 1000) for agent in one["by_agent"]}, {"main": 14, "a1": 598})
    w.gone()

    print("== the main file cannot be read, and those of its agents can")
    if os.getuid() != 0:
        w = World()
        path = w.session(A, [person(0), uses(5, "m1", "Agent", "t1", tokens=[1_000_000, 0, 0, 0, 0]), result(40, "t1"), says(45, "m2")])
        w.agent(A, "a1", about("Explore", "Look", "t1"), [task(5), says(39, "s1")])
        os.chmod(path, 0)
        code, out, err, _ = w.run("list", "--json")
        show("what list says", [pick(json.loads(out), "rounds", "requests", "cost_usd", "cost_known_usd", "broken_lines"), err.strip()])
        os.chmod(path, 0o600)
        w.gone()

    print("== the help")
    w = World()
    code, out, err, _ = w.run("list", "--help", prices=False)
    show("the lab in the help", [one.strip() for one in out.splitlines() if "CC_LAB_HOME" in one])
    w.gone()

    print("== numbers that make no sense")
    w = World()
    most = 2**64 - 1
    lines = [person(0)] + [says(5 + n, f"m{n}", tokens=[most, most, most, 0, most]) for n in range(3)]
    odd = says(20, "m9")
    odd["message"]["usage"] = {"input_tokens": -5, "output_tokens": 2.5, "cache_read_input_tokens": "7", "cache_creation_input_tokens": None}
    w.session(A, lines + [odd])
    w.session(B, [person(0), says(1, "k1")])
    for arguments in [["list", "--json"], ["show", A], ["compare", A, B, "--json"], ["compare", B, A], ["cost", "--by", "model"]]:
        code, out, err, _ = w.run(*arguments)
        check(f"{arguments[0]} with more tokens than there are numbers", code, 0)
    show("compare", w.run("compare", B, A)[1])
    w.gone()

    print("== --from")
    w = World()
    w.session(A, [person(0), says(10, "m1")])
    w.agent(A, "a1", about("Explore", "Look", "t1"), [task(5), says(9, "s1")])
    for name, path in [("a file", f"{w.projects}/{SHOP}/{A}.jsonl"), ("nothing there", f"{w.root}/{SECRET}"), ("empty", ""), ("a project with a slash", f"{w.projects}/{SHOP}/"),
                       ("the folder of a session", f"{w.projects}/{SHOP}/{A}"), ("home", w.home)]:
        code, out, err, _ = w.run("list", "--json", "--from", path)
        show(f"--from {name}", [code, len(out.splitlines()), err.strip()])
        check("  no path in it", w.root in err or SECRET in err, False)
    w.gone()

    print("== agents next to the sessions, as older versions left them")
    w = World()
    w.session(A, [person(0), uses(5, "m1", "Task", "t1"), result(40, "t1"), says(45, "m2")])
    w.session("agent-a1", [task(5), says(39, "s1", tokens=[1_000_000, 0, 0, 0, 0])])
    code, out, err, _ = w.run("list", "--json")
    show("what it says of them", [pick(json.loads(out), "agents", "requests", "cost_usd"), err.strip()])
    w.gone()

    print("== a session that goes on with another one, which has been cut")
    w = World()
    old = [person(0), uses(5, "m1", "Bash", "t1"), result(8, "t1"), says(10, "m2", tokens=[1000, 5, 0, 0, 0])]
    w.session(A, old)
    copy = [{**one, "sessionId": B} for one in old]
    w.session(B, copy + [person(DAY), says(DAY + 20, "m3")])
    total = w.one("cost", "--by", "project")
    check("cost counts what is in both once", pick(total, "requests", "sessions"), [3, 2])
    parts = [w.json("cost", "--by", "project", "--since", day, "--until", day) for day in ["2026-12-01", "2026-12-02"]]
    check("and by days too", [one[0]["requests"] for one in parts], [2, 1])
    w.gone()


# ---------------------------------------------------------------------------------------------------------------- model


class Maker:
    """Invents a session, with times that never go back."""

    def __init__(self, seed):
        self.random = random.Random(seed)
        self.calls = 0
        self.answers = 0
        self.agents = {}

    def some(self, most=20_000):
        """A time in milliseconds. Often a round one, and often nothing."""
        return self.random.choice([0, 1, 1000, self.random.randrange(most), self.random.randrange(most)])

    def line(self, kind, ms, **more):
        return line(kind, ms / 1000, **more)

    def call(self):
        self.calls += 1
        return f"toolu_{self.calls}"

    def tokens(self):
        return [self.random.choice([0, 3, self.random.randrange(100_000)]) for _ in range(5)]

    def words(self):
        return f"{SECRET} {self.random.randrange(1000)} /home/ana/{SECRET}"

    def main(self, start):
        now, lines = start, []
        for _ in range(self.random.randrange(1, 5)):
            now += self.random.choice([self.some(), self.some(), 3_600_000, 20 * 3_600_000])
            source = self.random.choice(["typed", "queued", "sdk"])
            content = self.random.choice([self.words(), [{"type": "image", "source": {}}, {"type": "text", "text": self.words()}]])
            lines.append(self.line("user", now, promptSource=source, message={"role": "user", "content": content}))
            now = self.work(now, lines, 0, None)
            for _ in range(self.random.randrange(3)):
                now += self.some()
                lines.append(self.other(now))
                now = self.work(now, lines, 0, None)
        return lines

    def other(self, now):
        """Something that comes into the main file and is not of the person."""
        words = {"role": "user", "content": self.words()}
        stopped = {"role": "user", "content": [{"type": "text", "text": "[Request interrupted by user]"}]}
        command = {"role": "user", "content": "<command-name>/model</command-name>"}
        more = self.random.choice([
            {"promptSource": "system", "origin": {"kind": "task-notification"}, "message": words},
            {"isMeta": True, "origin": {"kind": "peer"}, "message": words},
            {"isMeta": True, "message": words},
            {"isCompactSummary": True, "message": words},
            {"message": stopped},
            {"message": command},
        ])
        return self.line("user", now, **more)

    def work(self, now, lines, depth, mine):
        for _ in range(self.random.randrange(4)):
            now = self.answer(now, lines, depth, mine)
        return now

    def answer(self, now, lines, depth, mine):
        rng = self.random
        self.answers += 1
        name, model, tokens = f"msg_{self.answers}", rng.choice(["claude-opus-5-6", "claude-opus-5-6", "claude-haiku-9", "claude-new-1"]), self.tokens()
        if rng.random() < 0.05:
            model = "<synthetic>"
        waits = []
        for _ in range(rng.randrange(1, 4)):
            now += self.some()
            kind = rng.choice(["text", "thinking", "tool", "tool", "agent"])
            if kind == "tool":
                call = self.call()
                block = {"type": "tool_use", "id": call, "name": rng.choice(["Bash", "Read", "mcp__acme__look"]), "input": {"command": self.words()}}
                waits.append((call, self.some(), None))
            elif kind == "agent" and depth < 2 and len(self.agents) < 12:
                call = self.call()
                block = {"type": "tool_use", "id": call, "name": "Agent", "input": {"prompt": self.words()}}
                end = self.agent(now + rng.choice([0, 0, 5, 300]), call, depth + 1, mine)
                behind = rng.random() < 0.4
                waits.append((call, 1 if behind else end - now + rng.choice([0, 0, 7]), None))
            elif kind == "thinking":
                block = {"type": "thinking", "thinking": self.words()}
            else:
                block = {"type": "text", "text": self.words()}
            message = {"id": name, "role": "assistant", "model": model, "content": [block], "usage": usage(tokens)}
            lines.append(self.line("assistant", now, effort=rng.choice(["low", "high"]), message=message))
        ends = sorted((now + long, call) for call, long, _ in waits)
        while ends:
            if rng.random() < 0.08:
                break
            many = min(len(ends), rng.choice([1, 1, 2]))
            some, ends = ends[:many], ends[many:]
            now = max(now, some[-1][0])
            blocks = [{"type": "tool_result", "tool_use_id": call, "content": self.words(), **({"is_error": True} if rng.random() < 0.2 else {})} for _, call in some]
            lines.append(self.line("user", now, message={"role": "user", "content": blocks}))
        return now

    def agent(self, now, call, depth, parent):
        name = "a%016x" % self.random.getrandbits(64)
        about_it = about(self.random.choice(["Explore", "general-purpose", "acme-fixer"]), f"Job {name[:5]}", call)
        if parent:
            about_it.update({"parentAgentId": parent, "spawnDepth": depth})
        lines = [self.line("user", now, isSidechain=True, message={"role": "user", "content": self.words()})]
        self.agents[name] = (about_it, lines)
        now = self.work(now, lines, depth, name)
        end = now
        while self.random.random() < 0.2:
            now += self.some(4_000_000)
            lines.append(self.line("user", now, isMeta=True, message={"role": "user", "content": self.words()}))
            now = self.work(now, lines, depth, name)
        return end


def moment(said):
    whole, rest = said.rstrip("Z").split(".")
    import calendar
    return calendar.timegm(time.strptime(whole, "%Y-%m-%dT%H:%M:%S")) * 1000 + int(rest)


def join(spans):
    out = []
    for begin, end in sorted(one for one in spans if one[0] < one[1]):
        if out and begin <= out[-1][1]:
            out[-1][1] = max(out[-1][1], end)
        else:
            out.append([begin, end])
    return out


def length(spans):
    return sum(end - begin for begin, end in join(spans))


class File:
    """What one file says, as formato.md tells it."""

    def __init__(self, lines, main):
        self.rounds, self.stretches, self.requests, self.tools, self.seen = [], [], {}, {}, []
        now, last, open_calls, born = None, None, {}, False
        for one in lines:
            when, message = moment(one["timestamp"]), one["message"]
            content = message["content"]
            blocks = content if isinstance(content, list) else []
            results = [block for block in blocks if block["type"] == "tool_result"]
            if one["type"] == "assistant":
                last = when
                self.seen.append(when)
                if message["model"] != "<synthetic>":
                    known = self.requests.setdefault(message["id"], {"at": when, "round": len(self.rounds)})
                    known.update(model=message["model"], tokens=self.tokens(message["usage"]))
                for block in blocks:
                    if block["type"] == "tool_use":
                        open_calls[block["id"]] = (block["name"], when)
                        self.tools.setdefault(block["name"], []).append([block["id"], None, False])
            elif results:
                last = when
                self.seen.append(when)
                for block in results:
                    tool, begin = open_calls.pop(block["tool_use_id"])
                    call = next(call for call in self.tools[tool] if call[0] == block["tool_use_id"])
                    call[1:] = [when - begin, block.get("is_error", False)]
            else:
                texts = [block["text"] for block in blocks if block["type"] == "text"] if blocks else [content]
                stopped = blocks and texts and texts[0].startswith("[Request interrupted")
                person_wrote = main and one.get("promptSource") in ("typed", "queued", "sdk") and not one.get("isMeta")
                peer = one.get("origin", {}).get("kind") == "peer"
                told = one.get("promptSource") == "system" and one.get("origin", {}).get("kind") == "task-notification"
                for_it = (person_wrote or peer or told) if main else (not born or one.get("isMeta"))
                if stopped or one.get("isCompactSummary") or not for_it:
                    continue
                born = True
                self.seen.append(when)
                if person_wrote:
                    self.rounds.append(when)
                if now is not None and last is not None:
                    self.stretches.append((now, last))
                now, last = when, None
        if now is not None and last is not None:
            self.stretches.append((now, last))
        self.open = open_calls

    @staticmethod
    def tokens(used):
        inside = used["cache_creation"]
        return [used["input_tokens"], used["output_tokens"], used["cache_read_input_tokens"], inside["ephemeral_5m_input_tokens"], inside["ephemeral_1h_input_tokens"]]


def waited(files, abouts, order):
    """Who the end waited for, moment by moment, as the README tells it. `order` is that of the agents, for two that end at once."""
    read = {name: File(lines, name == "main") for name, lines in files.items()}
    parent = {name: abouts[name].get("parentAgentId", "main") for name in files if name != "main"}
    by_call = {abouts[name]["toolUseId"]: name for name in abouts}
    children = {name: [one for one in order if parent.get(one) == name] for name in files}
    waits = {}
    for name, lines in files.items():
        waits[name], last, open_ones = [], None, {}
        born = False
        for one in lines:
            when, content = moment(one["timestamp"]), one["message"]["content"]
            blocks = content if isinstance(content, list) else []
            results = [block["tool_use_id"] for block in blocks if block["type"] == "tool_result"]
            if one["type"] == "assistant":
                last = when if born else None
                for block in blocks:
                    if block["type"] == "tool_use" and block["name"] == "Agent":
                        open_ones[block["id"]] = when
            elif results:
                if last is not None:
                    for call, begin in open_ones.items():
                        spans = join(read[by_call[call]].stretches)
                        answered = next((moment(other["timestamp"]) for other in lines if other["type"] == "user" and isinstance(other["message"]["content"], list)
                                         and any(block.get("tool_use_id") == call for block in other["message"]["content"])), None)
                        if not (spans and answered is not None and spans[0][1] > answered):
                            waits[name].append((max(last, begin), when))
                    last = when
                for call in results:
                    open_ones.pop(call, None)
            elif for_it(one, blocks, content, name == "main", born):
                born, last, open_ones = True, when, {}
        waits[name] = join(waits[name])
    active = {}

    def all_of(name):
        if name not in active:
            active[name] = join([span for span in read[name].stretches] + [tuple(span) for child in children[name] for span in all_of(child)])
        return active[name]

    inside = lambda spans, at: next((span for span in spans if span[0] <= at < span[1]), None)
    all_of("main")
    worked = {name: join(read[name].stretches) for name in files}

    def whose(name, at):
        if inside(worked[name], at) and not inside(waits[name], at):
            return name
        ends = [(inside(active[child], at)[1], -order.index(child), child) for child in children[name] if inside(active[child], at)]
        if ends:
            return whose(max(ends)[2], at)
        return name if inside(worked[name], at) else None

    edges = sorted({edge for spans in [*worked.values(), *waits.values()] for span in spans for edge in span})
    out = []
    for a, b in zip(edges, edges[1:]):
        who = whose("main", a)
        if who is None:
            continue
        if out and out[-1][0] == who and out[-1][1] + out[-1][2] == a:
            out[-1][2] += b - a
        else:
            out.append([who, a, b - a])
    return [[who, stamp(begin), long] for who, begin, long in out]


def for_it(one, blocks, content, main, born):
    """Whether something that comes in is a message for the agent."""
    texts = [block["text"] for block in blocks if block["type"] == "text"] if blocks else [content]
    if one.get("isCompactSummary") or (blocks and texts and texts[0].startswith("[Request interrupted")):
        return False
    if not main:
        return bool(not born or one.get("isMeta"))
    kind = one.get("origin", {}).get("kind")
    typed = one.get("promptSource") in ("typed", "queued", "sdk") and not one.get("isMeta")
    return typed or kind == "peer" or (one.get("promptSource") == "system" and kind == "task-notification")


def cost_of(requests):
    known, missing = 0.0, set()
    for one in requests:
        price = PRICE.get(one["model"])
        if price is None:
            missing.add(one["model"])
        else:
            known += sum(a * b for a, b in zip(price, one["tokens"])) / 1e6
    return known, sorted(missing)


def plus(all_of_them):
    return [sum(one[n] for one in all_of_them) for n in range(5)]


def near(a, b):
    return a is not None and b is not None and abs(a - b) < 1e-7 + 1e-9 * abs(b)


def expected(files):
    """The numbers of a session: `files` is the lines of each agent, and the main one is the first."""
    read = {name: File(lines, name == "main") for name, lines in files.items()}
    seen, own = set(), {}
    for name, one in read.items():
        own[name] = [request for key, request in one.requests.items() if key not in seen]
        seen |= set(one.requests)
    spans = [span for one in read.values() for span in one.stretches]
    requests = [request for name in read for request in own[name]]
    begin, end = min((span[0] for span in spans), default=None), max((span[1] for span in spans), default=None)
    known, missing = cost_of(requests)
    busy = join(spans)
    out = {"rounds": len(read["main"].rounds), "requests": len(requests), "tokens": plus([one["tokens"] for one in requests]), "agents": len(read) - 1,
           "working_ms": length(spans), "elapsed_ms": end - begin if spans else 0, "cost_known_usd": known, "no_price": missing}
    if spans:
        out["started"], out["ended"] = stamp(begin), stamp(end)
    rounds = read["main"].rounds
    by_round = []
    for n, start in enumerate(rounds):
        last = end if end is not None else max(when for one in read.values() for when in one.seen)
        stop = rounds[n + 1] if n + 1 < len(rounds) else max(last, start)
        inside = sum(max(0, min(stop, b) - max(start, a)) for a, b in busy)
        mine = [one for one in own["main"] if one["round"] == n + 1]
        for name in read:
            if name != "main":
                mine += [one for one in own[name] if sum(start <= one["at"] for start in rounds) == n + 1]
        by_round.append([n + 1, stamp(start), stamp(stop), inside, len(mine)])
    out["by_round"] = by_round
    agents = {}
    for name, one in read.items():
        worked = one.stretches
        agents[name] = [len(worked), length(worked), len(own[name]), plus([request["tokens"] for request in own[name]]), sum(map(len, one.tools.values())),
                        stamp(min(span[0] for span in worked)) if worked else None, stamp(max(span[1] for span in worked)) if worked else None]
    out["by_agent"] = agents
    tools = {}
    for one in read.values():
        for tool, calls in one.tools.items():
            sums = tools.setdefault(tool, [0, 0, 0, 0, 0])
            for _, long, failed in calls:
                sums[0] += 1
                sums[1] += failed
                sums[2] += long is None
                sums[3] += long or 0
                sums[4] = max(sums[4], long or 0)
    out["by_tool"] = tools
    edges = sorted({edge for one in read.values() for span in join(one.stretches) for edge in span} | ({begin, end} if spans else set()))
    at_once = {}
    for a, b in zip(edges, edges[1:]):
        many = sum(any(x <= a and b <= y for x, y in join(one.stretches)) for one in read.values())
        at_once[many] = at_once.get(many, 0) + b - a
    out["at_once"] = at_once
    return out


def said(one):
    """The same, from what the program answers."""
    out = {name: one[name] for name in ["rounds", "requests", "agents", "working_ms", "elapsed_ms", "cost_known_usd", "no_price"]}
    out["tokens"] = [one["tokens"][kind] for kind in KINDS]
    if one["elapsed_ms"] or any(agent["stretches"] for agent in one["by_agent"]):
        out["started"], out["ended"] = one["started"], one["ended"]
    out["by_round"] = [pick(row, "n", "started", "ended", "working_ms", "requests") for row in one["by_round"]]
    out["by_agent"] = {row["agent"]: [row["stretches"], row["working_ms"], row["requests"], [row["tokens"][kind] for kind in KINDS], row["tools"], row["started"], row["ended"]]
                       for row in one["by_agent"]}
    out["by_tool"] = {row["tool"]: pick(row, "calls", "failed", "unfinished", "total_ms", "longest_ms") for row in one["by_tool"]}
    out["at_once"] = {int(many): long for many, long in one["at_once"]["ms"].items()}
    return out


def adds_up(one):
    """What has to be true of any session, whatever is in its files."""
    wrong = []

    def true(name, value):
        if not value:
            wrong.append(name)

    true("waiting is elapsed without working", one["waiting_ms"] == one["elapsed_ms"] - one["working_ms"] >= 0)
    true("the path adds up to the work", sum(step["ms"] for step in one["path"]) == one["working_ms"])
    ends = [(moment(step["started"]), step["ms"]) for step in one["path"]]
    true("the path has no overlaps", all(a + long <= b for (a, long), (b, _) in zip(ends, ends[1:])))
    true("at once adds up to elapsed", sum(one["at_once"]["ms"].values()) == one["elapsed_ms"])
    true("the most at once", one["at_once"]["most"] == max([int(many) for many in one["at_once"]["ms"]], default=0))
    true("the requests of the agents add up", sum(agent["requests"] for agent in one["by_agent"]) == one["requests"])
    for kind in KINDS:
        true("the tokens of the agents add up", sum(agent["tokens"][kind] for agent in one["by_agent"]) == one["tokens"][kind])
    true("the money of the agents adds up", near(sum(agent["cost_known_usd"] for agent in one["by_agent"]), one["cost_known_usd"]))
    true("the requests of the rounds are not more", sum(row["requests"] for row in one["by_round"]) <= one["requests"])
    true("the work of the rounds is not more", sum(row["working_ms"] for row in one["by_round"]) <= one["working_ms"])
    true("no agent works more than all", all(agent["working_ms"] <= one["working_ms"] for agent in one["by_agent"]))
    true("nobody is waited for longer than they work", all(agent["path_ms"] <= agent["working_ms"] for agent in one["by_agent"]))
    true("the tools are possible", all(tool["failed"] + tool["unfinished"] <= tool["calls"] and tool["longest_ms"] <= tool["total_ms"] and tool["busy_ms"] <= tool["total_ms"]
                                       for tool in one["by_tool"]))
    return wrong


def put(world, name, maker, main, project=SHOP):
    world.session(name, main, project)
    for agent, (about_it, lines) in maker.agents.items():
        world.agent(name, agent, about_it, lines, project)


def go_on(seed, main):
    """Another session that goes on with this one: a copy of its lines, and more. The answer is who invented what is new, too."""
    maker = Maker(seed + 1_000_000)
    maker.answers = maker.calls = 100_000
    more = maker.main(moment(main[-1]["timestamp"]) - T0 + maker.random.choice([1000, 3_600_000, 30 * 3_600_000]))
    return maker, [{**one, "sessionId": B} for one in main + more]


def model(first_seed, last_seed):
    differ, wrong, first = {}, {}, {}
    many = last_seed - first_seed
    for seed in range(first_seed, last_seed):
        maker = Maker(seed)
        main = maker.main(maker.random.randrange(10 * DAY * 1000))
        w = World()
        put(w, A, maker, main)
        if seed % 2:
            # What is in both is paid once, on its day.
            other, lines = go_on(seed, main)
            put(w, B, other, lines, "-srv-tea")
            files = [main, *(lines for _, lines in maker.agents.values()), lines, *(lines for _, lines in other.agents.values())]
            days, seen = {}, set()
            for number, one in enumerate(files):
                for key, request in File(one, number in (0, len(maker.agents) + 1)).requests.items():
                    if key not in seen:
                        seen.add(key)
                        day = days.setdefault(stamp(request["at"])[:10], [0] * 6)
                        for place, value in enumerate([1, *request["tokens"]]):
                            day[place] += value
            got = {row["key"]: [row["requests"], *(row["tokens"][kind] for kind in KINDS)] for row in w.json("cost", "--by", "day")}
            if got != days:
                differ["cost of two sessions"] = differ.get("cost of two sessions", 0) + 1
                first.setdefault("cost of two sessions", (seed, got, days))
        one = w.one("show", A)
        got, want = said(one), expected({"main": main, **{name: lines for name, (_, lines) in maker.agents.items()}})
        for name in want:
            same = near(got.get(name), want[name]) if name == "cost_known_usd" else got.get(name) == want[name]
            if not same:
                differ[name] = differ.get(name, 0) + 1
                first.setdefault(name, (seed, got.get(name), want[name]))
        for name in adds_up(one):
            wrong[name] = wrong.get(name, 0) + 1
        order = [row["agent"] for row in one["by_agent"]]
        want = waited({"main": main, **{name: lines for name, (_, lines) in maker.agents.items()}}, {name: about_it for name, (about_it, _) in maker.agents.items()}, order)
        got = [pick(step, "agent", "started", "ms") for step in one["path"]]
        if got != want:
            differ["path"] = differ.get("path", 0) + 1
            first.setdefault("path", (seed, got, want))
        # Some time that begins and ends exactly when something happened.
        moments = [moment(line_of_it["timestamp"]) for lines in [main, *(lines for _, lines in maker.agents.values())] for line_of_it in lines]
        since, until = sorted(maker.random.choices(moments, k=2))
        if seed % 2 == 0:
            asked = {}
            for number, lines in enumerate([main, *(lines for _, lines in maker.agents.values())]):
                for key, request in File(lines, number == 0).requests.items():
                    asked.setdefault(key, request["at"])
            want = sum(since <= at_it <= until for at_it in asked.values())
            got = sum(row["requests"] for row in w.json("cost", "--by", "model", "--since", stamp(since), "--until", stamp(until)))
            if got != want:
                differ["cost of a window"] = differ.get("cost of a window", 0) + 1
                first.setdefault("cost of a window", (seed, got, want))
        for agent, (about_it, _) in maker.agents.items():
            row = next(row for row in one["by_agent"] if row["agent"] == agent)
            if row["parent"] != about_it.get("parentAgentId", "main"):
                differ["parent"] = differ.get("parent", 0) + 1
        w.gone()
    print(f"{many} sessions: {len(first)} kinds of numbers differ from the model, {len(wrong)} do not add up")
    for name, (seed, got, want) in first.items():
        BAD.append(name)
        print(f"BAD   {name}: {differ[name]} times, first {seed}\n        got   {str(got)[:600]}\n        want  {str(want)[:600]}")
    for name, times in wrong.items():
        BAD.append(name)
        print(f"BAD   {name}: {times} times")


# --------------------------------------------------------------------------------------------------------------- broken


def damage(rng, data):
    """The same file with something wrong in it."""
    lines = data.splitlines(keepends=True)
    kind = rng.choice(["cut", "lose", "twice", "swap", "bytes", "clock", "clocks", "stamp", "join", "shuffle", "null", "emoji"])
    if not lines:
        return kind, data
    at_line = rng.randrange(len(lines))
    if kind == "cut":
        return kind, data[:rng.randrange(len(data))]
    if kind == "lose":
        return kind, b"".join(one for one in lines if rng.random() > 0.3)
    if kind == "twice":
        return kind, b"".join(one * rng.choice([1, 1, 2]) for one in lines)
    if kind == "swap":
        other = rng.randrange(len(lines))
        lines[at_line], lines[other] = lines[other], lines[at_line]
    if kind == "shuffle":
        rng.shuffle(lines)
    if kind == "bytes":
        data = bytearray(data)
        for _ in range(rng.randrange(1, 6)):
            data[rng.randrange(len(data))] = rng.randrange(256)
        return kind, bytes(data)
    if kind in ("clock", "clocks"):
        # From a line on, or in every line, the clock says something else.
        out = []
        back = rng.choice([-3000, -60_000, -3_600_000, 7_200_000])
        for place, one in enumerate(lines):
            whole = json.loads(one)
            if kind == "clocks":
                back = rng.randrange(-5000, 5000)
            if place >= at_line or kind == "clocks":
                whole["timestamp"] = stamp(max(0, moment(whole["timestamp"]) + back))
            out.append(json.dumps(whole).encode() + b"\n")
        return kind, b"".join(out)
    if kind == "stamp":
        whole = json.loads(lines[at_line])
        whole["timestamp"] = rng.choice([None, 5, "", "yesterday", "9999-12-31T23:59:59.999Z", "1969-01-01T00:00:00.000Z", "2026-12-01"])
        lines[at_line] = json.dumps(whole).encode() + b"\n"
    if kind == "join":
        lines[at_line] = lines[at_line].rstrip(b"\n")
    if kind == "emoji":
        return kind, data.replace(SECRET.encode(), SECRET.encode() + b"\\ud83d")
    if kind == "null":
        whole = json.loads(lines[at_line])
        name = rng.choice(list(whole))
        whole[name] = rng.choice([None, 5, [], {}, "x", True, [{}], {"content": [[]]}])
        lines[at_line] = json.dumps(whole).encode() + b"\n"
    return kind, b"".join(lines)


def damage_about(rng, about_it, others):
    """What the file next to that of an agent says, with something wrong in it."""
    about_it = dict(about_it)
    name = rng.choice(["parentAgentId", "parentAgentId", "toolUseId", "spawnDepth", "agentType", "description", "all"])
    if name == "all":
        return rng.choice([b"", b"{", b"[]", b"null", json.dumps(about_it).encode()[:-20], b"\xff\xfe"])
    about_it[name] = rng.choice([None, 3, "", [], rng.choice(others), "main", "nobody", 99])
    return about_it


def broken(first_seed, last_seed):
    seen, first, kinds = {}, {}, {}
    many = last_seed - first_seed

    def wrong(name, seed, kind, more=""):
        seen[name] = seen.get(name, 0) + 1
        kinds.setdefault(name, {}).setdefault(kind, 0)
        kinds[name][kind] += 1
        first.setdefault(name, (seed, kind, more))

    for seed in range(first_seed, last_seed):
        rng = random.Random(seed)
        w = World()
        zone = rng.choice(["UTC", "America/New_York", "Pacific/Kiritimati"])
        done, before = [], None
        for name, project in [(A, SHOP), (B, "-srv-tea")]:
            maker = Maker(seed * 10 + len(done))
            main = maker.main(rng.randrange(5 * DAY * 1000))
            if before and rng.random() < 0.4:
                maker, main = go_on(seed, before)
                done.append("goes on")
            before = main
            for agent, (about_it, lines) in list(maker.agents.items()):
                if rng.random() < 0.15:
                    # It is born with a copy of the conversation until then.
                    born = moment(lines[0]["timestamp"])
                    copy = [{**one, "isSidechain": True} for one in main if moment(one["timestamp"]) < born]
                    maker.agents[agent] = (about_it, copy + lines)
                    done.append("copy")
                if rng.random() < 0.15:
                    maker.agents[agent] = (damage_about(rng, about_it, [*maker.agents, "toolu_1", "toolu_2"]), maker.agents[agent][1])
                    done.append("about")
            put(w, name, maker, main, project)
            files = [f"{w.projects}/{project}/{name}.jsonl"] + [f"{w.projects}/{project}/{name}/subagents/agent-{agent}.jsonl" for agent in maker.agents]
            for _ in range(rng.choice([1, 1, 2, 5])):
                path = rng.choice(files)
                data = open(path, "rb").read()
                try:
                    kind, data = damage(rng, data)
                except (ValueError, KeyError, AttributeError, TypeError):
                    continue
                done.append(kind)
                open(path, "wb").write(data)
        kind = "+".join(sorted(set(done)))
        page = f"{w.root}/page.html"
        texts, whole, days = [], None, []
        for arguments in [["list"], ["list", "--json"], ["show", A], ["show", A, "--json"], ["show", B, "--json", "--no-names"], ["compare", A, B, "--json"],
                          ["cost", "--by", "day", "--json"], ["cost", "--by", "project", "--json"], ["cost", "--by", "model", "--json"], ["cost", "--by", "agent", "--json"],
                          ["page", A, "--out", page]]:
            code, out, err, spent = w.run(*arguments, env={"TZ": zone})
            texts.append(out + err)
            if code != 0 or "panicked" in err:
                wrong(f"{arguments[0]} ends with {code}", seed, kind, err[:400])
                continue
            if spent > 5:
                wrong(f"{arguments[0]} takes {spent:.0f} s", seed, kind)
            if arguments[0] == "show" and "--json" in arguments:
                for name in adds_up(json.loads(out)):
                    wrong(name, seed, kind)
            if arguments[0] == "cost":
                rows = [json.loads(one) for one in out.splitlines()]
                sums = [sum(row["requests"] for row in rows)] + plus([[row["tokens"][one] for one in KINDS] for row in rows])
                if arguments[2] == "day":
                    whole, days = sums, rows
                elif whole is not None and sums != whole:
                    wrong("the costs by one thing and by another are not the same", seed, kind, f"{arguments[2]}: {sums}, day: {whole}")
        if os.path.exists(page):
            texts.append(open(page).read())
        if any(SECRET in one or w.root in one for one in texts):
            place = next(one for one in texts if SECRET in one or w.root in one)
            wrong("something that was said gets out", seed, kind, re.sub(r"\s+", " ", place[max(0, place.find(SECRET) - 200):][:400]))
        for row in days:
            code, out, err, _ = w.run("cost", "--by", "day", "--json", "--since", row["key"], "--until", row["key"], env={"TZ": zone})
            rows = [json.loads(one) for one in out.splitlines()]
            if [one["requests"] for one in rows] != [row["requests"]]:
                wrong("a day alone is not what it is among the others", seed, kind, f"{row['key']}: {[pick(one, 'key', 'requests') for one in rows]} and not {row['requests']}: {err[:200]}")
        w.gone()
    print(f"{many} damaged sessions: {len(seen)} kinds of problems")
    for name, times in sorted(seen.items(), key=lambda one: -one[1]):
        BAD.append(name)
        print(f"BAD   {name}: {times} times, first {first[name]}\n        by damage {dict(sorted(kinds[name].items(), key=lambda one: -one[1])[:8])}")


def halves():
    """A file that somebody is still writing, cut at each of its bytes."""
    w = World()
    lines = [person(0, "año \U0001f600"), uses(5, "m1", "Bash", "t1"), result(8, "t1"), says(10, "m2", "sí \U0001f600"), person(20, "más"), says(30, "m3")]
    for name, data in [("as it is", b"".join(json.dumps(one, ensure_ascii=False).encode() + b"\n" for one in lines)), ("with escapes", text(lines))]:
        broken_ones, less, codes, before = 0, 0, set(), 0
        for end in range(0, len(data) + 1, 3):
            w.write(f"home/.claude/projects/{SHOP}/{A}.jsonl", data[:end])
            one = w.one("show", A)
            broken_ones += one["broken_lines"] > 0
            less += one["requests"] < before
            before = one["requests"]
            codes.add(tuple(adds_up(one)))
        check(f"a file cut at each third byte, {name}: broken, less than before, what does not add up", [broken_ones, less, codes], [0, 0, {()}])
    w.gone()


# ---------------------------------------------------------------------------------------------------------------- speed


def filler(size):
    line_of_text = 'let total = items.iter().map(|one| one.price * one.many).sum::<f64>();\\n  \\"ok\\" '
    return (line_of_text * (size // len(line_of_text) + 1))[:size].rstrip("\\")


def cut(said, size):
    return said[:size].rstrip("\\")


def compact(value):
    return json.dumps(value, separators=(",", ":"))


def turns(out, prefix, start, size, big=0, every=0):
    """Turns as they are, until there is so much: what is thought, said, asked to a tool and answered. `big` is how large the answer of
    a tool is each so many turns."""
    thought, answered, large = filler(2500), filler(4500), filler(big) if big else ""
    common = f'"sessionId":"{A}","cwd":"/home/ana/shop","isSidechain":false,"version":"2.1.358","gitBranch":"main","userType":"external"'
    wrote, turn, now = 0, 0, start
    while wrote < size:
        turn += 1
        name = f"msg_{prefix}{turn:08d}abcdefghij"
        used = compact(usage([turn % 50, turn % 900, 18_000 + turn, turn % 700, turn % 300]))
        lines = []
        if turn % 20 == 1:
            now += 30_000
            lines.append(f'{{"type":"user","uuid":"{prefix}{turn}p","timestamp":"{stamp(now)}",{common},"promptSource":"typed","message":{{"role":"user","content":"{cut(thought, 600)}"}}}}')
        for block in [f'{{"type":"thinking","thinking":"","signature":"{thought}"}}', f'{{"type":"text","text":"{cut(thought, 700)}"}}',
                      f'{{"type":"tool_use","id":"toolu_{prefix}{turn}","name":"Bash","input":{{"command":"{cut(thought, 900)}"}}}}']:
            now += 900
            lines.append(f'{{"type":"assistant","uuid":"{prefix}{turn}{now}","timestamp":"{stamp(now)}",{common},"effort":"medium","message":{{"id":"{name}","role":"assistant","model":"claude-opus-5-6","content":[{block}],"stop_reason":null,"usage":{used}}}}}')
        now += 700
        body = large if big and turn % every == 0 else answered
        lines.append(f'{{"type":"user","uuid":"{prefix}{turn}r","timestamp":"{stamp(now)}",{common},"message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_{prefix}{turn}","content":"{body}"}}]}},"toolUseResult":{{"stdout":"{cut(answered, 2000)}"}}}}')
        chunk = ("\n".join(lines) + "\n").encode()
        out.write(chunk)
        wrote += len(chunk)
    return now


def tiny(out, size):
    """The shortest lines that a request can have, one for each."""
    wrote, turn = 0, 0
    while wrote < size:
        chunk = []
        for _ in range(2000):
            turn += 1
            when = stamp(T0 + turn * 40)
            if turn % 50 == 1:
                chunk.append(f'{{"type":"user","uuid":"p{turn}","timestamp":"{when}","sessionId":"{A}","cwd":"/home/ana/shop","promptSource":"typed","message":{{"role":"user","content":"go"}}}}')
            chunk.append(f'{{"type":"assistant","uuid":"a{turn}","timestamp":"{when}","sessionId":"{A}","cwd":"/home/ana/shop","isSidechain":false,"message":{{"id":"msg_01{turn:022d}","role":"assistant","model":"claude-opus-5-6","content":[{{"type":"text","text":"ok"}}],"usage":{{"input_tokens":1,"output_tokens":2,"cache_read_input_tokens":3,"cache_creation_input_tokens":4}}}}}}')
        data = ("\n".join(chunk) + "\n").encode()
        out.write(data)
        wrote += len(data)


def measure(w, name, *arguments, prices=True, times=3):
    best = None
    for _ in range(times):
        more = ["--prices", w.prices] if prices else []
        report = f"{w.root}/time.txt"
        done = subprocess.run(["/usr/bin/time", "-f", "%e %M %U %S", "-o", report, "cc-past", *arguments, *more], env=w.env(), cwd=f"{w.root}/lab", capture_output=True)
        spent, memory, user, system = open(report).read().split()[-4:]
        one = (float(spent), int(memory) / 1024, float(user) + float(system), done.returncode, len(done.stdout))
        best = min(best, one) if best else one
    mark = "" if best[0] < 5 and best[1] < 200 else "   <-- more than it may"
    if mark:
        BAD.append(name)
    print(f"      {name:<64} {best[0]:6.2f} s {best[1]:7.0f} MB   processor {best[2]:6.2f} s   ends {best[3]}, says {best[4]} bytes{mark}", flush=True)


def speed(brief=False):
    print(f"{os.cpu_count()} processors")
    MB = 1_000_000

    def all_commands(w, name):
        page = f"{w.root}/page.html"
        for arguments in [["list"], ["show", A], ["show", A, "--json"], ["cost", "--by", "day"], ["page", A, "--out", page]]:
            measure(w, f"{name}: {' '.join(one for one in arguments if one not in (A, page))}", *arguments)
        print(f"      the page has {os.path.getsize(page) / 1e6:.2f} MB")

    w = World()
    path = w.session(A, [])
    with open(path, "wb") as out:
        turns(out, "m", T0, 200 * MB, 5 * MB, 1000)
    all_commands(w, "one file of 200 MB with some lines of 5 MB")
    subprocess.run("sync; echo 3 | sudo -n tee /proc/sys/vm/drop_caches", shell=True, capture_output=True)
    measure(w, "the same, when it is not in memory yet: list", "list", times=1)
    w.gone()

    w = World()
    path = w.session(A, [])
    with open(path, "wb") as out:
        tiny(out, 200 * MB)
    all_commands(w, "one file of 200 MB with the shortest lines")
    w.gone()

    w = World()
    path = w.session(A, [])
    with open(path, "wb") as out:
        turns(out, "m", T0, 60 * MB)
    for number in range(150):
        path = w.agent(A, f"a{number:016x}", about("Explore", f"Job {number}", f"toolu_m{number + 2}"), [])
        with open(path, "wb") as out:
            out.write(text([task(number)]))
            turns(out, f"s{number}x", T0 + number * 1000, 1.6 * MB, MB, 60)
    all_commands(w, "300 MB, with 150 agents")
    w.gone()
    if brief:
        return

    w = World()
    w.session(A, [person(0), says(10, "m1")])
    said_it = filler(5 * MB)
    for number in range(8):
        path = w.agent(A, f"a{number:016x}", about("Explore", f"Job {number}", "t1"), [])
        with open(path, "wb") as out:
            out.write(text([task(number)]))
            for turn in range(5):
                out.write(compact(says(number + turn, f"s{number}-{turn}", "THE-TEXT")).replace("THE-TEXT", said_it).encode() + b"\n")
    measure(w, "200 MB in 8 agents, all of it texts of 5 MB: list", "list")
    w.gone()

    w = World()
    w.session(A, [person(0), says(10, "m1")])
    said_it = filler(31 << 20)
    for number in range(8):
        path = w.agent(A, f"a{number:016x}", about("Explore", f"Job {number}", "t1"), [])
        with open(path, "wb") as out:
            out.write(text([task(number)]))
            out.write(compact(says(number + 1, f"s{number}", "THE-TEXT")).replace("THE-TEXT", said_it).encode() + b"\n")
    measure(w, "8 agents with a text of 31 MiB each (it reads up to 32): list", "list")
    del said_it
    w.gone()

    w = World()
    for number in range(500):
        with open(w.session("%08x-aaaa-4aaa-8aaa-%012x" % (random.Random(number).getrandbits(32), number), []), "wb") as out:
            turns(out, f"q{number}x", T0 + number * 3_600_000, 2 * MB)
    measure(w, "1 GB in 500 sessions: list", "list")
    measure(w, "1 GB in 500 sessions: cost --by day", "cost", "--by", "day")
    w.gone()

    for many in [5000, 20_000]:
        w = World()
        for number in range(many):
            name = "%08x-aaaa-4aaa-8aaa-%012x" % (random.Random(number).getrandbits(32), number)
            w.session(name, [person(number), says(number + 1, f"m{number}")])
        measure(w, f"{many} small sessions: list", "list")
        measure(w, f"{many} small sessions: list --json", "list", "--json")
        measure(w, f"{many} small sessions: cost --by day", "cost", "--by", "day")
        for number in range(many):
            name = "%08x-aaaa-4aaa-8aaa-%012x" % (random.Random(number).getrandbits(32), number)
            os.makedirs(f"{w.projects}/{SHOP}/{name}/tool-results")
        measure(w, f"{many}, each with a folder: list --json", "list", "--json")
        measure(w, f"{many}, each with a folder: list --json --from PROJECT", "list", "--json", "--from", f"{w.projects}/{SHOP}")
        w.gone()

    w = World()
    w.session(A, [one for n in range(3000) for one in (person(n * 100), says(n * 100 + 50, f"m{n}"))])
    for number in range(1500):
        w.agent(A, f"a{number:016x}", about("Explore", f"Job {number}", f"t{number}"),
                [one for n in range(4) for one in (task(number * 7 + n * 5000, isMeta=n > 0), says(number * 7 + n * 5000 + 900, f"s{number}-{n}"))])
    all_commands(w, "3000 rounds and 1500 agents that work four times each")
    w.gone()


if __name__ == "__main__":
    what = sys.argv[1]
    if what == "cases":
        cases()
    elif what == "model":
        model(int(sys.argv[2]), int(sys.argv[3]))
    elif what == "broken":
        broken(int(sys.argv[2]), int(sys.argv[3]))
    elif what == "halves":
        halves()
    elif what == "speed":
        speed(sys.argv[2:] == ["brief"])
    print(f"-- {what}: {len(BAD)} bad: {BAD}")
