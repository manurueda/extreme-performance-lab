#!/usr/bin/env python3
"""Invented sessions of somebody who works with Claude Code every day, to try cc-past by hand.

Every text that somebody could have said has a mark, zq000123, that must never come out. What may come out unless
--no-names is asked has other marks: nm000123 for descriptions, pj01 for projects, ty01 for kinds of agents and mc01 for
the servers of tools.
"""
import json
import os
import random
import sys
from datetime import datetime, timezone


def iso(ms):
    s, m = divmod(ms, 1000)
    return datetime.fromtimestamp(s, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S") + f".{m:03d}Z"


def at(text):
    """2026-12-01T10:00:00.000 in UTC, to milliseconds."""
    d = datetime.fromisoformat(text)
    if d.tzinfo is None:
        d = d.replace(tzinfo=timezone.utc)
    whole = d.replace(microsecond=0)
    return int(whole.timestamp()) * 1000 + d.microsecond // 1000


class World:
    def __init__(self, root, seed):
        self.root = root
        self.rng = random.Random(seed)
        self.n = 0
        self.names = 0
        self.sessions = []

    def secret(self, what="text"):
        self.n += 1
        return f"zq{self.n:06d} {what}"

    def secret_path(self):
        self.n += 1
        return f"/home/zq{self.n:06d}/private/zq{self.n:06d}.rs"

    def name(self, text):
        self.names += 1
        return f"{text} nm{self.names:06d}"

    def ident(self, prefix, size=24):
        return prefix + "".join(self.rng.choice("0123456789abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ") for _ in range(size))

    def hexa(self, size):
        return "".join(self.rng.choice("0123456789abcdef") for _ in range(size))

    def uuid(self):
        h = self.hexa(32)
        return f"{h[:8]}-{h[8:12]}-4{h[13:16]}-a{h[17:20]}-{h[20:]}"


class Agent:
    """A file: the main agent of a session, or a subagent."""

    def __init__(self, session, ident=None, model="claude-opus-5-6", effort="high"):
        self.s = session
        self.w = session.w
        self.id = ident
        self.model = model
        self.effort = effort
        self.lines = []  # (when, order, object or raw text)
        self.meta = None

    def put(self, when, obj):
        self.lines.append([when, len(self.lines), obj])

    def base(self, kind, when):
        o = {
            "parentUuid": self.w.uuid(),
            "isSidechain": self.id is not None,
            "type": kind,
            "uuid": self.w.uuid(),
            "timestamp": iso(when),
            "sessionId": self.s.id,
            "cwd": self.s.cwd,
            "version": "2.1.358",
            "gitBranch": self.w.secret("branch"),
            "userType": "external",
        }
        if self.id is not None:
            o["agentId"] = self.id
        return o

    # What comes in

    def person(self, when, source="typed", image=False):
        o = self.base("user", when)
        o["promptSource"] = source
        text = self.w.secret("what the person asks")
        o["message"] = {"role": "user", "content": text}
        if image:
            o["message"]["content"] = [
                {"type": "text", "text": text},
                {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": self.w.secret("image")}},
            ]
        self.put(when, o)

    def notice(self, when):
        o = self.base("user", when)
        o["origin"] = {"kind": "task-notification"}
        o["promptSource"] = "system"
        if self.id is not None:
            o["isMeta"] = True
        o["message"] = {"role": "user", "content": f"<task-notification>{self.w.secret('notice')}</task-notification>"}
        self.put(when, o)

    def peer(self, when):
        o = self.base("user", when)
        o["origin"] = {"kind": "peer", "from": self.w.secret("peer")}
        o["isMeta"] = True
        o["message"] = {"role": "user", "content": self.w.secret("from another session")}
        self.put(when, o)

    def errand(self, when, as_list=False):
        o = self.base("user", when)
        text = self.w.secret("the errand of an agent")
        o["message"] = {"role": "user", "content": [{"type": "text", "text": text}] if as_list else text}
        self.put(when, o)

    def later(self, when):
        o = self.base("user", when)
        o["isMeta"] = True
        o["message"] = {"role": "user", "content": self.w.secret("another message for an agent")}
        self.put(when, o)

    def interrupt(self, when):
        o = self.base("user", when)
        o["message"] = {"role": "user", "content": [{"type": "text", "text": "[Request interrupted by user] " + self.w.secret("x")}]}
        self.put(when, o)

    def slash(self, when):
        o = self.base("user", when)
        o["message"] = {"role": "user", "content": f"<command-name>/model</command-name> {self.w.secret('command')}"}
        self.put(when, o)
        o = self.base("user", when + 1)
        o["message"] = {"role": "user", "content": f"<local-command-stdout>{self.w.secret('printed')}</local-command-stdout>"}
        self.put(when + 1, o)
        o = self.base("user", when + 2)
        o["isMeta"] = True
        o["message"] = {"role": "user", "content": f"<local-command-caveat>{self.w.secret('caveat')}</local-command-caveat>"}
        self.put(when + 2, o)

    def compact(self, when):
        o = self.base("system", when)
        o["subtype"] = "compact_boundary"
        o["content"] = self.w.secret("system")
        self.put(when, o)
        o = self.base("user", when + 1)
        o["isCompactSummary"] = True
        o["message"] = {"role": "user", "content": self.w.secret("what was said before")}
        self.put(when + 1, o)

    # What the agent does

    def usage(self, inp, out, read, five, hour, split=True):
        u = {
            "input_tokens": inp,
            "output_tokens": out,
            "cache_read_input_tokens": read,
            "cache_creation_input_tokens": five + hour,
            "service_tier": "standard",
        }
        if split:
            u["cache_creation"] = {"ephemeral_5m_input_tokens": five, "ephemeral_1h_input_tokens": hour}
        return u

    def answer(self, when, blocks, usage, mid=None, model=None, stop="tool_use"):
        """A request: a line for each block, with its own time."""
        mid = mid or self.w.ident("msg_")
        for t, block in zip(when, blocks):
            o = self.base("assistant", t)
            o["effort"] = self.effort
            o["requestId"] = self.w.ident("req_")
            u = usage[min(len(usage) - 1, blocks.index(block))] if isinstance(usage, list) else usage
            o["message"] = {
                "id": mid,
                "type": "message",
                "role": "assistant",
                "model": model or self.model,
                "content": [block],
                "stop_reason": stop,
                "usage": u,
            }
            self.put(t, o)
        return mid

    def failed_api(self, when):
        o = self.base("assistant", when)
        o["isApiErrorMessage"] = True
        o["message"] = {
            "id": self.w.uuid(),
            "role": "assistant",
            "model": "<synthetic>",
            "content": [{"type": "text", "text": "API Error: " + self.w.secret("api error")}],
            "usage": self.usage(0, 0, 0, 0, 0),
        }
        self.put(when, o)

    def result(self, when, uses, failed=()):
        """The results of one or several tools in one line."""
        o = self.base("user", when)
        o["message"] = {
            "role": "user",
            "content": [
                {"type": "tool_result", "tool_use_id": u, "content": self.w.secret("what a tool printed"), **({"is_error": True} if u in failed else {})}
                for u in uses
            ],
        }
        o["toolUseResult"] = {"stdout": self.w.secret("stdout"), "filePath": self.w.secret_path()}
        self.put(when, o)

    def text(self):
        return {"type": "text", "text": self.w.secret("what claude says")}

    def thinking(self):
        return {"type": "thinking", "thinking": self.w.secret("what claude thinks"), "signature": self.w.secret("signature")}

    def tool(self, name, extra=None):
        ident = self.w.ident("toolu_")
        inp = {"command": self.w.secret("command"), "file_path": self.w.secret_path(), "description": self.w.secret("what the command is for")}
        inp.update(extra or {})
        return ident, {"type": "tool_use", "id": ident, "name": name, "input": inp}

    def noise(self):
        """Lines that count for nothing, and that have what was said."""
        r = self.w.rng
        out = []
        for _ in range(r.randint(2, 6)):
            k = r.choice(["system", "attachment", "queue-operation", "custom-title", "ai-title", "last-prompt", "mode", "file-history-snapshot", "summary", "new-thing"])
            o = {"type": k, "sessionId": self.s.id, "content": self.w.secret(k), "title": self.w.secret(k), "lastPrompt": self.w.secret(k), "summary": self.w.secret(k)}
            if k in ("system", "attachment", "queue-operation"):
                o["timestamp"] = iso(self.s.t0 + r.randint(-3_600_000, 9_000_000_000))
            if k == "file-history-snapshot":
                o["snapshot"] = {"files": {self.w.secret_path(): self.w.secret("file")}}
            out.append(o)
        return out

    def write(self, shuffle=True):
        r = self.w.rng
        if shuffle:
            self.lines.sort(key=lambda x: (x[0], x[1]))
        rows = [x[2] for x in self.lines]
        for o in self.noise() if shuffle else []:
            rows.insert(r.randint(0, len(rows)), o)
        if self.id is None:
            path = os.path.join(self.s.folder, self.s.id + ".jsonl")
        else:
            path = os.path.join(self.s.folder, self.s.id, "subagents", f"agent-{self.id}.jsonl")
            os.makedirs(os.path.dirname(path), exist_ok=True)
            if self.meta is not None:
                with open(path[: -len(".jsonl")] + ".meta.json", "w") as f:
                    f.write(self.meta if isinstance(self.meta, str) else json.dumps(self.meta))
        with open(path, "wb") as f:
            for o in rows:
                if isinstance(o, bytes):
                    f.write(o)
                else:
                    f.write(json.dumps(o, ensure_ascii=False).encode() + b"\n")
        self.path = path


class Session:
    def __init__(self, world, cwd, t0, ident=None, model="claude-opus-5-6", effort="high"):
        self.w = world
        self.id = ident or world.uuid()
        self.cwd = cwd
        self.t0 = t0
        self.folder = os.path.join(world.root, cwd.replace("/", "-").replace(".", "-") or "-")
        os.makedirs(self.folder, exist_ok=True)
        self.main = Agent(self, None, model, effort)
        self.subs = []
        world.sessions.append(self)

    def sub(self, model="claude-sonnet-5-6", effort="medium", kind="general-purpose", name=None, parent=None, use=None, ident=None):
        a = Agent(self, ident or "a" + self.w.hexa(16), model, effort)
        a.meta = {"agentType": kind, "description": name or self.w.name("Look at something"), "toolUseId": use, "spawnDepth": 1 if parent in (None, self.main) else 2,
                  "model": model, "effort": effort, "finished": True, "prompt": self.w.secret("meta")}
        if parent is not None and parent.id is not None:
            a.meta["parentAgentId"] = parent.id
        self.subs.append(a)
        return a

    def write(self, shuffle=True):
        for a in [self.main, *self.subs]:
            a.write(shuffle)
        junk = os.path.join(self.folder, self.id, "tool-results")
        if self.subs:
            os.makedirs(junk, exist_ok=True)
            with open(os.path.join(junk, "x.txt"), "w") as f:
                f.write(self.w.secret("tool result in a file"))


MIN = 60_000
HOUR = 3_600_000
DAY = 86_400_000

TOOLS = ["Bash", "Bash", "Bash", "Read", "Read", "Edit", "Grep", "Write", "WebFetch", "mcp__mc01__search", "mcp__mc02__open_page"]
KINDS = ["general-purpose", "general-purpose", "Explore", "ty01-reviewer", "ty02-tester"]
JOBS = ["Look for the slow test", "Review the change", "Write the tests", "Read the documents", "Fix the build", "Compare the two designs", "Measure the start", "Look at the errors of last night"]


def usage_of(a, r):
    out = r.randint(40, 3000)
    five = r.choice([0, 0, r.randint(200, 9000)])
    hour = r.choice([0, r.randint(200, 20000)])
    return a.usage(r.randint(1, 60), out, r.randint(5_000, 140_000), five, hour, split=not (hour == 0 and r.random() < 0.3))


def turn(a, t, depth, steps, back=None, slow=1.0):
    """What an agent does with a message that came at t. Gives when it ended, and adds to `back` who still works."""
    r = a.w.rng
    for step in range(steps):
        t0 = t + int(r.randint(1500, 14000) * slow)
        blocks, uses = [], []
        if r.random() < 0.6:
            blocks.append(a.thinking())
        if r.random() < 0.4:
            blocks.append(a.text())
        many = r.choice([1, 1, 1, 2, 3])
        launch = depth < 3 and r.random() < (0.22 if depth == 0 else 0.05)
        if launch:
            many = r.choice([1, 2, 3, 4])
            behind = back is not None and r.random() < 0.45
            for _ in range(many):
                name = a.w.name(r.choice(JOBS))
                kind = r.choice(KINDS)
                ident, b = a.tool("Agent", {"description": name, "subagent_type": kind, "prompt": a.w.secret("prompt"), "run_in_background": behind})
                blocks.append(b)
                uses.append((ident, name, kind))
        else:
            for _ in range(many):
                tool = r.choice(TOOLS)
                ident, b = a.tool(tool)
                blocks.append(b)
                uses.append((ident, tool, None))
        times = [t0]
        for _ in blocks[1:]:
            times.append(times[-1] + r.choice([0, 1, r.randint(20, 900), r.randint(200, 2500)]))
        u = usage_of(a, r)
        if r.random() < 0.15:
            early = dict(u)
            early["output_tokens"] = 1
            a.answer(times, blocks, [early] * (len(blocks) - 1) + [u])
        else:
            a.answer(times, blocks, u)
        when = times[-len(uses):]
        t = times[-1]
        if launch:
            ends = []
            for (ident, name, kind), t1 in zip(uses, when):
                model = r.choice(["claude-sonnet-5-6", "claude-sonnet-5-6", "claude-haiku-5-5", "claude-opus-5-6"] + (["claude-nova-9"] if a.s.strange else []))
                c = a.s.sub(model=model, effort=r.choice(["low", "medium", "high"]), kind=kind, name=name, parent=a, use=ident)
                x = r.random()
                if x < 0.05:
                    c.meta = None
                elif x < 0.10:
                    del c.meta["description"]
                elif x < 0.13:
                    del c.meta["effort"], c.meta["agentType"]
                begin = t1 + r.randint(5, 400)
                c.errand(begin, as_list=r.random() < 0.2)
                e = turn(c, begin, depth + 1, r.choice([1, 2, 3, 4, 6, 9]), None, slow=r.choice([0.5, 1.0, 2.5]))
                if behind:
                    ends.append(t1 + r.randint(20, 300))
                    a.result(ends[-1], [ident])
                    back.append((e + r.randint(5, 900), c))
                else:
                    ends.append(e + r.randint(5, 500))
                    a.result(ends[-1], [ident])
            t = max(ends)
        else:
            ends = []
            for (ident, tool, _), t1 in zip(uses, when):
                if r.random() < 0.01:
                    continue  # it never ended
                ends.append(t1 + (r.randint(20, 900) if tool in ("Read", "Edit", "Grep", "Write") else r.choice([r.randint(100, 4000), r.randint(2000, 90000), r.randint(30000, 600000)])))
                a.result(ends[-1], [ident], failed=[ident] if r.random() < 0.08 else [])
            t = max(ends, default=t)
        if r.random() < 0.02:
            t += r.randint(500, 3000)
            a.failed_api(t)
    t += int(r.randint(1500, 9000) * slow)
    blocks = [a.thinking(), a.text()] if r.random() < 0.5 else [a.text()]
    times = [t, t + r.randint(100, 4000)][: len(blocks)]
    a.answer(times, blocks, usage_of(a, r), stop="end_turn")
    return times[-1]


def life(s, t, rounds, steps):
    """A session: rounds of a person, with the agents that work behind and that wake the main one when they end."""
    r = s.w.rng
    m = s.main
    for n in range(rounds):
        x = r.random()
        if x < 0.08:
            m.slash(t - r.randint(2000, 9000))
        if x > 0.95:
            m.compact(t - r.randint(2000, 9000))
        if 0.5 < x < 0.54:
            m.peer(t)
        else:
            m.person(t, r.choice(["typed", "typed", "typed", "queued", "sdk"]), image=r.random() < 0.1)
        back = []
        begin = t
        end = turn(m, t, 0, r.randint(*steps), back)
        if r.random() < 0.12:
            m.person(begin + r.randint(1000, max(2000, end - begin)), "queued")  # while Claude works
        if r.random() < 0.05:
            end += 700
            m.interrupt(end)
        while back:
            back.sort(key=lambda b: b[0])
            tc, child = back.pop(0)
            m.notice(tc)
            if tc > end:
                end = turn(m, tc, 1, r.choice([0, 0, 1, 2]), back)
            if r.random() < 0.06:
                tl = tc + r.choice([r.randint(MIN, 5 * MIN), r.randint(HOUR, 5 * HOUR)])
                child.later(tl)
                e = turn(child, tl, 2, r.randint(0, 3))
                back.append((e + 200, child))
        t = end + r.choice([r.randint(3000, 40000), r.randint(MIN, 12 * MIN), r.randint(5 * MIN, 90 * MIN), r.randint(HOUR, 20 * HOUR) if r.random() < 0.3 else r.randint(MIN, 20 * MIN)])
    return end


def resume(old, t, rounds, steps, cut=None):
    """A session that goes on in another one: it begins with a copy of the lines of the old one."""
    s = Session(old.w, old.cwd, t, model=old.main.model, effort=old.main.effort)
    s.strange = old.strange
    old.main.lines.sort(key=lambda x: (x[0], x[1]))
    for when, _, o in old.main.lines[:cut]:
        if isinstance(o, bytes):
            continue
        o = dict(o)
        o["sessionId"] = s.id
        s.main.put(when, o)
    end = life(s, t, rounds, steps)
    return s, end


HOME = "/home/zq900001-ana"
PROJECTS = [f"{HOME}/zq900002/shop-pj01", f"{HOME}/blog-pj02", f"{HOME}/zq900003-work/lantern-pj03", f"{HOME}/zq900003-work/api.pj04", f"{HOME}/notes pj05"]


def daily(root, seed=20261226, first="2026-11-09T07:00:00", days=46):
    """Seven weeks of somebody who works every day in five projects."""
    w = World(root, seed)
    r = w.rng
    begin = at(first)
    done = []
    for d in range(days):
        weekday = (d % 7) < 5
        for _ in range(r.choice([1, 2, 2, 3]) if weekday else r.choice([0, 0, 1])):
            t = begin + d * DAY + r.randint(0, 15 * HOUR + 30 * MIN)
            if done and r.random() < 0.14:
                old = r.choice(done[-8:])
                t = max(t, old.last + 10 * MIN)
                s, end = resume(old, t, r.randint(1, 3), (1, 5))
            else:
                s = Session(w, r.choice(PROJECTS), t, model=r.choice(["claude-opus-5-6"] * 5 + ["claude-fable-5-2", "claude-sonnet-5-6"]), effort=r.choice(["high", "high", "medium", "max"]))
                s.strange = r.random() < 0.12
                end = life(s, t, r.choice([1, 2, 3, 5, 9]), r.choice([(1, 4), (2, 9)]))
            s.last = end
            done.append(s)
    for s in w.sessions:
        s.write()
    return w


def monster(root, seed=7):
    """A session of three days with more than 150 agents."""
    w = World(root, seed)
    r = w.rng
    s = Session(w, f"{HOME}/zq900002/tower-pj06", at("2026-12-15T07:12:00"))
    s.strange = False
    t = s.t0
    m = s.main
    n = 0
    while len(s.subs) < 155:
        m.person(t, "typed")
        end = turn(m, t, 9, 2)
        # A fan of agents, some behind and some not.
        t1 = end + 2500
        uses = []
        behind = n % 2 == 1
        for k in range(r.randint(6, 22)):
            name = w.name(r.choice(JOBS))
            kind = r.choice(KINDS)
            ident, b = m.tool("Agent", {"description": name, "run_in_background": behind})
            uses.append((ident, b, name, kind, t1 + 40 * k))
        m.answer([u[4] for u in uses], [u[1] for u in uses], usage_of(m, r))
        back, ends = [], []
        for ident, _, name, kind, t2 in uses:
            c = s.sub(model=r.choice(["claude-sonnet-5-6", "claude-haiku-5-5", "claude-opus-5-6"]), kind=kind, name=name, parent=m, use=ident)
            c.errand(t2 + 30)
            e = turn(c, t2 + 30, 1, r.randint(3, 14))
            if behind:
                m.result(t2 + 900, [ident])
                back.append((e + 40, c))
            else:
                ends.append(e + 60)
                m.result(ends[-1], [ident])
        if behind:
            end = max(u[4] for u in uses) + 4000
            m.answer([end], [m.text()], usage_of(m, r), stop="end_turn")
            back.sort(key=lambda b: b[0])
            for tc, _ in back:
                m.notice(tc)
                if tc > end:
                    end = turn(m, tc, 9, r.choice([0, 1]))
        else:
            end = turn(m, max(ends), 9, 3)
        n += 1
        t = end + r.choice([5 * MIN, 40 * MIN, 9 * HOUR])
    s.write()
    return w


def digest(root):
    import hashlib
    h = hashlib.sha256()
    for base, dirs, files in sorted(os.walk(root)):
        dirs.sort()
        for f in sorted(files):
            p = os.path.join(base, f)
            h.update(os.path.relpath(p, root).encode())
            with open(p, "rb") as x:
                h.update(x.read())
    return h.hexdigest()[:16]


if __name__ == "__main__":
    out = sys.argv[1]
    daily(os.path.join(out, "daily"))
    monster(os.path.join(out, "monster"))
    print(digest(out))
