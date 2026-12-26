"""Sessions that are made up here, and what should come out of them, worked out from the description of the format and from
the words of the request. It does not look at how cc-past does it."""

import copy
import datetime as dt
import heapq
import json
import os
import re
from zoneinfo import ZoneInfo

EPOCH = dt.datetime(1970, 1, 1, tzinfo=dt.timezone.utc)
SAID = "zqsaid"  # What somebody said. It may never get out.
PATHS = "zqpath"  # A folder above that of the project. It may never get out.
NAMED = "zqname"  # What an agent is for, or a project. It gets out, but not with --no-names.

PRICES = {
    "claude-opus-5-6": (4.0, 20.0, 0.2, 5.0, 8.0),
    "claude-sonnet-5-6": (2.0, 10.0, 0.1, 2.5, 4.0),
    "claude-haiku-4-5-20251001": (1.0, 5.0, 0.1, 1.25, 2.0),
}
KINDS = ("input", "output", "cache_read", "cache_write_5m", "cache_write_1h")


def iso(ms):
    return (EPOCH + dt.timedelta(milliseconds=ms)).strftime("%Y-%m-%dT%H:%M:%S.") + f"{ms % 1000:03d}Z"


def ms_of(text):
    return (dt.datetime.fromisoformat(text.replace("Z", "+00:00")) - EPOCH) // dt.timedelta(milliseconds=1)


def day_of(ms, zone):
    return (EPOCH + dt.timedelta(milliseconds=ms)).astimezone(ZoneInfo(zone)).strftime("%Y-%m-%d")


def prices_toml(prices=None):
    names = ("input", "output", "cache_read", "cache_write_5m", "cache_write_1h")
    out = []
    for model, five in (prices or PRICES).items():
        out.append(f'["{model}"]\n' + "".join(f"{n} = {v}\n" for n, v in zip(names, five)))
    return "\n".join(out)


def munge(folder):
    return re.sub(r"[^A-Za-z0-9]", "-", folder)


# ---------------------------------------------------------------------------------------------- the lines


class Session:
    """A session that somebody could have had."""

    def __init__(self, rng, sid, cwd, models, most_agents=8):
        self.rng, self.sid, self.cwd, self.models, self.most = rng, sid, cwd, models, most_agents
        self.main, self.agents, self.n = [], {}, 0
        self.broken, self.half, self.old = 0, None, None
        self.efforts, self.agains = {}, 0

    def id(self, what):
        self.n += 1
        return f"{what}_{self.sid[:13]}_{self.n}"

    def base(self, kind, t, agent=None, **more):
        one = {
            "parentUuid": None, "type": kind, "uuid": self.id("u"), "timestamp": iso(t), "sessionId": self.sid,
            "cwd": self.cwd, "isSidechain": agent is not None, "version": "2.1.358", "gitBranch": f"{SAID}-branch",
            "userType": "external", "entrypoint": "cli",
        }
        if agent:
            one["agentId"] = agent
        one.update(more)
        return one

    def person(self, t, source=None):
        rng = self.rng
        text = {"type": "text", "text": f"{SAID} do it"}
        image = {"type": "image", "source": {"type": "base64", "data": SAID}}
        content = rng.choice([f"{SAID} do it", f"{SAID} do it", [text], [image, text], [text, image], [image]])
        source = source or rng.choice(["typed", "typed", "queued", "sdk"])
        return self.base("user", t, promptSource=source, message={"role": "user", "content": content})

    def notice(self, t, agent=None):
        text = f"<task-notification>{SAID}</task-notification>"
        return self.base("user", t, agent, promptSource="system", origin={"kind": "task-notification"},
                         message={"role": "user", "content": text})

    def peer(self, t, agent=None):
        return self.base("user", t, agent, isMeta=True, origin={"kind": "peer", "name": SAID},
                         message={"role": "user", "content": f"{SAID} hello"})

    def task(self, t, agent):
        return self.base("user", t, agent, message={"role": "user", "content": f"{SAID} your task"})

    def later(self, t, agent):
        return self.base("user", t, agent, isMeta=True, message={"role": "user", "content": f"{SAID} and that"})

    def stopped(self, t, agent=None):
        text = self.rng.choice(["[Request interrupted by user]", "[Request interrupted by user for tool use]"])
        return self.base("user", t, agent, message={"role": "user", "content": [{"type": "text", "text": text}]})

    def answer(self, t, mid, model, tokens, block, agent=None, effort=None):
        written = tokens[3] + tokens[4]
        usage = {"input_tokens": tokens[0], "output_tokens": tokens[1], "cache_read_input_tokens": tokens[2],
                 "cache_creation_input_tokens": written, "service_tier": "standard"}
        if tokens[4] or self.rng.random() < 0.7:
            usage["cache_creation"] = {"ephemeral_5m_input_tokens": tokens[3], "ephemeral_1h_input_tokens": tokens[4]}
        more = {"effort": effort} if effort else {}
        return self.base("assistant", t, agent, requestId=f"{SAID}-req", **more, message={
            "id": mid, "type": "message", "role": "assistant", "model": model, "content": [block],
            "stop_reason": None, "usage": usage})

    def synthetic(self, t, agent=None):
        block = {"type": "text", "text": f"API Error: {SAID}"}
        return self.base("assistant", t, agent, isApiErrorMessage=True, message={
            "id": self.id("syn"), "role": "assistant", "model": "<synthetic>", "content": [block],
            "usage": {"input_tokens": 0, "output_tokens": 0}})

    def results(self, t, calls, agent=None):
        blocks = []
        for call, failed in calls:
            one = {"type": "tool_result", "tool_use_id": call, "content": self.rng.choice(
                [f"{SAID} out", [{"type": "text", "text": f"{SAID} out"}]])}
            if failed:
                one["is_error"] = True
            elif self.rng.random() < 0.3:
                one["is_error"] = False
            blocks.append(one)
        return self.base("user", t, agent, message={"role": "user", "content": blocks},
                         toolUseResult={"stdout": SAID, "filePath": f"/home/{PATHS}/x"})

    def noise(self, lines, t, agent=None):
        """Lines that are for nobody."""
        rng = self.rng
        some = [
            lambda: self.base("system", t, agent, subtype="turn_duration", durationMs=5, content=SAID),
            lambda: self.base("attachment", t, agent, attachment={"type": "file", "content": SAID, "filename": SAID}),
            lambda: self.base("progress", t, agent, data={"type": "hook_progress", "command": SAID}),
            lambda: {"type": "last-prompt", "lastPrompt": SAID, "sessionId": self.sid},
            lambda: {"type": "ai-title", "aiTitle": SAID, "sessionId": self.sid},
            lambda: {"type": "custom-title", "customTitle": SAID, "sessionId": self.sid},
            lambda: {"type": "summary", "summary": SAID, "leafUuid": "x"},
            lambda: {"type": "mode", "mode": SAID, "sessionId": self.sid},
            lambda: {"type": "queue-operation", "operation": "enqueue", "timestamp": iso(t), "content": SAID,
                     "sessionId": self.sid},
            lambda: {"type": "file-history-snapshot", "snapshot": {"files": {f"/home/{PATHS}/a": SAID}}},
            lambda: {"type": "something-new", "timestamp": iso(t), "deep": [[{"text": SAID}]], "message": 7},
        ]
        if agent is None:
            plain = lambda text, **more: self.base("user", t, message={"role": "user", "content": text}, **more)
            some += [
                lambda: plain(f"<system-reminder>{SAID}</system-reminder>", isMeta=True),
                lambda: plain(f"<command-name>/{SAID}</command-name>\n<command-args>{SAID}</command-args>"),
                lambda: plain(f"<local-command-stdout>{SAID}</local-command-stdout>"),
                lambda: plain(f"<local-command-caveat>{SAID}</local-command-caveat>", isMeta=True),
                lambda: self.stopped(t),
            ]
        lines.append(rng.choice(some)())

    def compact(self, lines, t, agent=None):
        lines.append(self.base("system", t, agent, subtype="compact_boundary", content=SAID))
        lines.append(self.base("user", t + 1, agent, isCompactSummary=True, isVisibleInTranscriptOnly=True,
                               message={"role": "user", "content": f"This session goes on. {SAID}"}))

    # ------------------------------------------------------------------------------------------ what happens

    def tokens(self):
        rng = self.rng
        big = lambda most: rng.choice([0, rng.randint(1, 50), rng.randint(1, most)])
        return (rng.randint(1, 3000), rng.randint(1, 9000), big(60_000), big(9000), big(9000))

    def turn(self, lines, t, agent, depth, pend):
        """The agent has a message. Writes what it does, and says when it ended."""
        rng = self.rng
        effort = self.efforts.setdefault(agent, rng.choice(["low", "medium", "high", "max", None]))
        model = rng.choice(self.models)
        asks = rng.randint(1, 4)
        for ask in range(asks):
            t += rng.randint(300, 20_000)
            if rng.random() < 0.05:
                lines.append(self.synthetic(t, agent))
                t += rng.randint(1, 3000)
            if rng.random() < 0.1:
                model = rng.choice(self.models)
            mid, tokens = self.id("msg"), self.tokens()
            blocks = []
            if rng.random() < 0.4:
                blocks.append({"type": "thinking", "thinking": SAID, "signature": SAID})
            if rng.random() < 0.6:
                blocks.append({"type": "text", "text": f"{SAID} I look"})
            uses = []
            if ask < asks - 1 or rng.random() < 0.15:
                for _ in range(rng.choice([1, 1, 1, 2, 3])):
                    uses.append(self.use(agent, depth))
            if not blocks and not uses:
                blocks.append({"type": "text", "text": f"{SAID} done"})
            whole = blocks + [use["block"] for use in uses]
            began = {}
            for place, block in enumerate(whole):
                if place:
                    t += rng.choice([0, 0, rng.randint(1, 2000)])
                said = tokens
                if place < len(whole) - 1 and rng.random() < 0.3:
                    said = (tokens[0], rng.randint(1, 5), *tokens[2:])  # What stood there before the end.
                lines.append(self.answer(t, mid, model, said, block, agent, effort))
                if block["type"] == "tool_use":
                    began[block["id"]] = t
            if rng.random() < 0.15:
                self.noise(lines, t + rng.randint(0, 50), agent)
            if not uses:
                continue
            stop = ask == asks - 1  # Somebody interrupts, and some of them never answer.
            ends = []
            for use in uses:
                begin, call = began[use["block"]["id"]], use["block"]["id"]
                if use["how"] == "tool":
                    end = begin + rng.choice([rng.randint(2, 90), rng.randint(100, 40_000)])
                elif use["how"] == "front":
                    child, over = self.child(begin + rng.randint(0, 50), depth + 1, call, agent, use["name"])
                    self.agents[child]["over"] = True
                    end = over + rng.randint(0, 30)
                elif use["how"] == "behind":
                    child, over = self.child(begin + rng.randint(0, 50), depth + 1, call, agent, use["name"])
                    heapq.heappush(pend, (over, child))
                    end = begin + rng.randint(5, 80)
                else:  # One more message for one that has ended.
                    over = self.again(use["to"], begin + rng.randint(1, 40), depth + 1)
                    heapq.heappush(pend, (over, use["to"]))
                    end = begin + rng.randint(3, 30)
                ends.append((end, call, rng.random() < 0.15, use["how"]))
            ends.sort()
            never = set()
            if stop:
                never = {one[1] for one in ends if one[3] in ("tool", "front") and rng.random() < 0.6}
            # The person can write in the middle.
            middle = agent is None and rng.random() < 0.06
            row = []
            for place, (end, call, failed, _) in enumerate(ends):
                if call in never:
                    continue
                before, t = t, max(t, end)
                if middle and t - before > 1000:
                    lines.append(self.person(before + rng.randint(1, t - before - 1), "queued"))
                    middle = False
                row.append((call, failed))
                more = any(one[1] not in never for one in ends[place + 1:])
                if more and rng.random() < 0.2:
                    continue  # Several answers in one line.
                lines.append(self.results(t, row, agent))
                row = []
            if stop:
                t_stop = max([t] + [end for end, call, _, how in ends if call in never and how == "front"])
                t = max(t, t_stop) + rng.randint(1, 500)
                lines.append(self.stopped(t, agent))
                return t
        if rng.random() < 0.1:
            self.noise(lines, t + rng.randint(1, 5000), agent)
        if rng.random() < 0.04:
            self.compact(lines, t + rng.randint(1, 5000), agent)
        return t

    def use(self, agent, depth):
        rng = self.rng
        call = self.id("toolu")
        block = {"type": "tool_use", "id": call, "input": {"command": f"cat {SAID}", "description": SAID}}
        free = [one for one, about in self.agents.items() if about["parent"] == (agent or "main") and about["over"]]
        how = rng.random()
        room = len(self.agents) < self.most and depth < 3
        if room and how < 0.3:
            block["name"] = rng.choice(["Agent", "Agent", "Agent", "Task"])
            behind = rng.random() < 0.4
            name = f"{NAMED} job {self.n}"
            block["input"] = {"prompt": SAID, "description": name, "run_in_background": behind}
            return {"how": "behind" if behind else "front", "block": block, "name": name}
        if free and how < 0.4 and self.agains < 4:
            self.agains += 1
            to = rng.choice(free)
            block["name"] = "SendMessage"
            self.agents[to]["over"] = False
            return {"how": "again", "block": block, "to": to}
        block["name"] = rng.choice(["Bash", "Bash", "Read", "Edit", "Grep", "WebFetch", f"mcp__{NAMED}srv__look"])
        return {"how": "tool", "block": block}

    def child(self, t, depth, call, parent, name):
        rng = self.rng
        agent = f"a{rng.getrandbits(64):016x}"
        lines = [self.task(t, agent)]
        meta = {"agentType": rng.choice(["general-purpose", "Explore", f"{NAMED}-fixer"]), "description": name,
                "toolUseId": call, "spawnDepth": depth, "model": self.models[0], "finished": True}
        if parent:
            meta["parentAgentId"] = parent
        about = self.agents[agent] = {"lines": lines, "meta": meta, "parent": parent or "main", "over": False}
        about["over_at"] = self.life(lines, t, agent, depth)
        effort = self.efforts.get(agent)
        meta["effort"] = effort or "medium"
        lost = rng.random()
        if lost < 0.06:
            about["meta"] = None
        elif lost < 0.12:
            for field in ("description", "agentType", "effort"):
                if rng.random() < 0.5:
                    del meta[field]
        return agent, about["over_at"]

    def again(self, agent, t, depth):
        about = self.agents[agent]
        t = max(t, about["over_at"] + 1)
        about["lines"].append(self.later(t, agent))
        about["over_at"] = self.life(about["lines"], t, agent, depth)
        return about["over_at"]

    def life(self, lines, t, agent, depth):
        pend = []
        now = self.turn(lines, t, agent, depth, pend)
        while pend:
            when, who = heapq.heappop(pend)
            now = max(when, now) + self.rng.randint(1, 60)
            self.agents[who]["over"] = True
            lines.append(self.notice(now, agent))
            now = self.turn(lines, now, agent, depth, pend)
        for one, about in self.agents.items():
            if about["parent"] == (agent or "main") and one != agent:
                about["over"] = True
        return now

    def live(self, t, rounds):
        """The main agent, until nothing is left to do."""
        rng, pend, now, next_one = self.rng, [], t, t
        while rounds or pend:
            can = ([(next_one, 0)] if rounds else []) + ([(pend[0][0], 1)] if pend else [])
            when, kind = min(can)
            at = max(when, now) + rng.randint(1, 60)
            if kind == 0:
                rounds -= 1
                if rng.random() < 0.05:
                    self.main.append(self.peer(at))
                    now = self.turn(self.main, at, None, 0, pend)
                    at = now + rng.randint(1000, 60_000)
                self.main.append(self.person(at))
                if rng.random() < 0.07:  # Nothing comes of it.
                    now = at + rng.randint(100, 2000)
                    self.main.append(self.stopped(now))
                    next_one = now + rng.randint(1000, 60_000)
                    continue
            else:
                _, who = heapq.heappop(pend)
                self.agents[who]["over"] = True
                self.main.append(self.notice(at))
            now = self.turn(self.main, at, None, 0, pend)
            think = [rng.randint(1000, 60_000), rng.randint(60_000, 7_200_000), rng.randint(3_600_000, 90_000_000)]
            next_one = now + rng.choices(think, [6, 3, 1])[0]
        return now

    def go_on(self, sid, gap, rounds):
        """Another session that goes on with this one, and begins with a copy of its lines."""
        new = Session(self.rng, sid, self.cwd, self.models, self.most)
        new.main = copy.deepcopy(self.main)
        for line in new.main:
            if "sessionId" in line:
                line["sessionId"] = sid
        new.old = self.sid
        last = max(ms_of(line["timestamp"]) for line in new.main if "timestamp" in line)
        new.live(last + gap, rounds)
        return new

    # ------------------------------------------------------------------------------------------ the files

    def write(self, projects, spoil=True):
        rng = self.rng
        folder = os.path.join(projects, munge(self.cwd))
        os.makedirs(folder, exist_ok=True)
        self.broken = 0
        self.put(os.path.join(folder, f"{self.sid}.jsonl"), self.main, spoil)
        beside = os.path.join(folder, self.sid)
        if self.agents:
            os.makedirs(os.path.join(beside, "subagents"), exist_ok=True)
            os.makedirs(os.path.join(beside, "tool-results"), exist_ok=True)
            with open(os.path.join(beside, "tool-results", "b1.txt"), "w") as file:
                file.write(SAID)
        for agent, about in self.agents.items():
            name = os.path.join(beside, "subagents", f"agent-{agent}")
            self.put(name + ".jsonl", about["lines"], spoil)
            if about["meta"] is not None:
                with open(name + ".meta.json", "w") as file:
                    json.dump(about["meta"], file)
        return os.path.join(folder, f"{self.sid}.jsonl")

    def text(self, line):
        text = json.dumps(line, ensure_ascii=self.rng.random() < 0.5)
        try:
            text.encode()
        except UnicodeEncodeError:  # Half an emoji, that whoever writes these files leaves as an escape.
            text = json.dumps(line)
        return text

    def put(self, path, lines, spoil):
        rng = self.rng
        texts = [self.text(line) for line in lines]
        if spoil and rng.random() < 0.15:
            for _ in range(rng.randint(1, 3)):
                bad = rng.choice(['{"type":"assistant", oh ' + SAID, SAID, f'["{SAID}"]', f'"{SAID}"', "{}}", "17",
                                  texts[0][: len(texts[0]) // 2]])
                texts.insert(rng.randint(1, len(texts)), bad)
                self.broken += 1
        whole = "\n".join(texts) + "\n"
        if spoil and rng.random() < 0.15:
            extra = json.dumps(self.answer(0, "msg_half", "claude-half", (1, 1, 1, 1, 1), {"type": "text", "text": SAID}))
            whole += extra[: rng.randint(1, len(extra) - 1)]
        with open(path, "w") as file:
            file.write(whole)


# ---------------------------------------------------------------------------------------------- what should come out


def union(spans):
    out = []
    for begin, end in sorted(span for span in spans if span[0] < span[1]):
        if out and begin <= out[-1][1]:
            out[-1][1] = max(out[-1][1], end)
        else:
            out.append([begin, end])
    return [tuple(one) for one in out]


def size(spans):
    return sum(end - begin for begin, end in spans)


def message_for(line, main, first):
    """Whether a line `user` without results is a message for the agent, and whether it is of the person."""
    content = line["message"]["content"] if isinstance(line.get("message"), dict) else None
    if content is None or line.get("isCompactSummary"):
        return None
    listed = isinstance(content, list)
    texts = [b.get("text", "") for b in content if b.get("type") == "text"] if listed else [content]
    if listed and texts and texts[0].startswith("[Request interrupted"):
        return None
    origin = (line.get("origin") or {}).get("kind")
    if origin == "peer":
        return "other"
    if line.get("promptSource") == "system" and origin == "task-notification":
        return "other"
    if main:
        if line.get("isMeta"):
            return None
        return "person" if line.get("promptSource") in ("typed", "queued", "sdk") else None
    if first or line.get("isMeta"):
        return "other" if texts else None
    return None


def follow(lines, main):
    """What the file of an agent says of it."""
    got = {"stretches": [], "rounds": [], "requests": {}, "tools": [], "parts": [], "effort": None, "models": [],
           "summaries": 0}
    answered = {b["tool_use_id"] for line in lines if line.get("type") == "user" and isinstance(line.get("message"), dict)
                and isinstance(line["message"].get("content"), list) for b in line["message"]["content"]
                if b.get("type") == "tool_result"}
    asked, now, first, going = None, None, True, {}

    def works(at, waits=False):
        nonlocal asked, now
        if now is None:
            if asked is None:
                return
            now, asked = [asked, asked], None
        got["parts"].append((now[1], at, waits))
        now[1] = at

    for line in lines:
        at = ms_of(line["timestamp"]) if "timestamp" in line else None
        if line["type"] == "assistant":
            works(at)
            message = line["message"]
            got["effort"] = line.get("effort") or got["effort"]
            for block in message["content"]:
                if block["type"] == "tool_use":
                    tool = {"tool": block["name"], "id": block["id"], "begin": at, "end": None, "failed": False,
                            "front": block["name"] in ("Agent", "Task") and not block["input"].get("run_in_background")}
                    got["tools"].append(tool)
                    going[block["id"]] = tool
            if message["model"] != "<synthetic>":
                one = got["requests"].setdefault(message["id"], {"at": at, "round": len(got["rounds"])})
                usage = message["usage"]
                inside = usage.get("cache_creation")
                hour = inside["ephemeral_1h_input_tokens"] if inside else 0
                five = inside["ephemeral_5m_input_tokens"] if inside else usage["cache_creation_input_tokens"]
                one["model"] = message["model"]
                one["tokens"] = (usage["input_tokens"], usage["output_tokens"], usage["cache_read_input_tokens"], five, hour)
        elif line["type"] == "user":
            content = line["message"]["content"]
            results = [b for b in content if b["type"] == "tool_result"] if isinstance(content, list) else []
            if results:
                works(at, any(tool["front"] for tool in going.values()))
                for block in results:
                    tool = going.pop(block["tool_use_id"])
                    tool["end"], tool["failed"] = at, bool(block.get("is_error"))
                continue
            got["summaries"] += bool(line.get("isCompactSummary"))
            whose = message_for(line, main, first)
            first = False
            if whose:
                if now:
                    got["stretches"].append(tuple(now))
                now, asked = None, at
                going = {call: tool for call, tool in going.items() if call in answered}
                if whose == "person":
                    got["rounds"].append(at)
    if now:
        got["stretches"].append(tuple(now))
    return got


def cost_of(requests, prices=PRICES):
    known, missing = 0.0, set()
    for one in requests:
        if one["model"] in prices:
            known += sum(p * t for p, t in zip(prices[one["model"]], one["tokens"])) / 1e6
        else:
            missing.add(one["model"])
    return {"cost_usd": None if missing else known, "cost_known_usd": known, "no_price": sorted(missing)}


def add_up(requests):
    return {name: sum(one["tokens"][place] for one in requests) for place, name in enumerate(KINDS)}


class Expected:
    """All the numbers of a session."""

    def __init__(self, session, prices=PRICES):
        self.session, self.prices = session, prices
        self.agents = [dict(follow(session.main, True), id="main", kind="main", name=None, parent=None)]
        for agent, about in session.agents.items():
            meta = about["meta"] or {}
            one = dict(follow(about["lines"], False), id=agent, kind=meta.get("agentType"), name=meta.get("description"))
            one["effort"] = one["effort"] or meta.get("effort")
            one["parent"] = (meta.get("parentAgentId") or "main") if about["meta"] is not None else None
            self.agents.append(one)
        seen = set()
        for one in self.agents:
            one["requests"] = {k: v for k, v in one["requests"].items() if not (k in seen or seen.add(k))}
        self.spans = [span for one in self.agents for span in one["stretches"]]
        self.busy = union(self.spans)
        self.begin = min((span[0] for span in self.spans), default=None)
        self.end = max((span[1] for span in self.spans), default=None)
        self.project = session.cwd.rstrip("/").split("/")[-1]

    def requests(self):
        return [one for agent in self.agents for one in agent["requests"].values()]

    def list(self):
        requests = self.requests()
        elapsed, working = self.end - self.begin, size(self.busy)
        return {
            "session": self.session.sid, "project": self.project, "started": iso(self.begin), "ended": iso(self.end),
            "elapsed_ms": elapsed, "working_ms": working, "waiting_ms": elapsed - working,
            "rounds": len(self.agents[0]["rounds"]), "agents": len(self.agents) - 1, "requests": len(requests),
            "tokens": add_up(requests), **cost_of(requests, self.prices), "broken_lines": self.session.broken,
            "summaries": sum(one["summaries"] for one in self.agents), "untimed_requests": 0, "unread_files": 0,
        }

    def rounds(self):
        begins = self.agents[0]["rounds"]
        out = []
        for n, begin in enumerate(begins):
            end = begins[n + 1] if n + 1 < len(begins) else max(self.end, begin)
            mine = [one for one in self.agents[0]["requests"].values() if one["round"] == n + 1]
            for agent in self.agents[1:]:
                last = n + 1 == len(begins)
                mine += [one for one in agent["requests"].values() if one["at"] >= begin and (last or one["at"] < end)]
            inside = [(max(b, begin), min(e, end)) for b, e in self.busy]
            out.append({"n": n + 1, "started": iso(begin), "ended": iso(end), "working_ms": size(union(inside)),
                        "requests": len(mine), **cost_of(mine, self.prices)})
        return out

    def by_agent(self):
        out = {}
        for one in self.agents:
            requests = list(one["requests"].values())
            out[one["id"]] = {
                "agent": one["id"], "name": one["name"], "type": one["kind"], "parent": one["parent"],
                "effort": one["effort"], "models": sorted({r["model"] for r in requests}),
                "started": iso(one["stretches"][0][0]), "ended": iso(one["stretches"][-1][1]),
                "stretches": len(one["stretches"]), "working_ms": size(one["stretches"]), "requests": len(requests),
                "tokens": add_up(requests), **cost_of(requests, self.prices), "tools": len(one["tools"]),
            }
        return out

    def by_tool(self):
        out = {}
        for tool in (tool for one in self.agents for tool in one["tools"]):
            row = out.setdefault(tool["tool"], {"tool": tool["tool"], "calls": 0, "failed": 0, "unfinished": 0,
                                                "total_ms": 0, "longest_ms": 0})
            row["calls"] += 1
            if tool["end"] is None:
                row["unfinished"] += 1
                continue
            row["failed"] += tool["failed"]
            row["total_ms"] += tool["end"] - tool["begin"]
            row["longest_ms"] = max(row["longest_ms"], tool["end"] - tool["begin"])
        return out

    def at_once(self):
        edges = sorted({edge for span in self.spans for edge in span})
        out = {}
        for begin, end in zip(edges, edges[1:]):
            n = sum(1 for b, e in self.spans if b <= begin and end <= e)
            out[n] = out.get(n, 0) + end - begin
        most = max((n for n in out if n), default=0)
        return {"most": most, "ms": {str(n): ms for n, ms in out.items() if ms}}

    def path(self):
        """The time in which somebody worked, each piece of one: whoever does something, or the last to end of those that
        it waits for."""
        place = {one["id"]: at for at, one in enumerate(self.agents)}
        below = [[] for _ in self.agents]
        for at, one in enumerate(self.agents[1:], 1):
            below[place.get(one["parent"], 0)].append(at)
        active = [None] * len(self.agents)

        def reach(at):
            spans = list(self.agents[at]["stretches"])
            for child in below[at]:
                spans += reach(child)
            active[at] = union(spans)
            return active[at]

        reach(0)
        own = [union([(b, e) for b, e, waits in one["parts"] if not waits]) for one in self.agents]
        edges = sorted({edge for spans in own + active for span in spans for edge in span}
                       | {edge for span in self.spans for edge in span})
        in_it = lambda spans, begin: next((span for span in spans if span[0] <= begin < span[1]), None)

        def whose(at, begin):
            if in_it(own[at], begin):
                return at, False
            go = [(in_it(active[child], begin)[1], child) for child in below[at] if in_it(active[child], begin)]
            if not go:
                return (at if in_it(union(self.agents[at]["stretches"]), begin) else None), False
            last = max(end for end, _ in go)
            who, tie = whose(next(child for end, child in go if end == last), begin)
            return who, tie or sum(end == last for end, _ in go) > 1

        out, tied = [], False
        for begin, end in zip(edges, edges[1:]):
            if not in_it(self.busy, begin):
                continue
            who, tie = whose(0, begin)
            tied |= tie
            name = self.agents[who]["id"]
            if out and out[-1][0] == name and out[-1][1] + out[-1][2] == begin:
                out[-1][2] += end - begin
            else:
                out.append([name, begin, end - begin])
        return [{"agent": who, "started": iso(begin), "ms": ms} for who, begin, ms in out], tied

    def worked_in(self, since, until):
        inside = any(b < until and e > since for b, e in self.spans if b < e)
        return inside or any(since <= one["at"] < until for one in self.requests())


def newest_first(all):
    """One that goes on with another one is as new as what is new in it."""
    copied = {sid: set() for sid in (one.session.sid for one in all)}
    by = {one.session.sid: one for one in all}
    began = {}
    for one in all:
        old = by.get(one.session.old)
        known = set(old.agents[0]["requests"]) if old else set()
        copied[one.session.sid] = known
        new = [r["at"] for k, r in one.agents[0]["requests"].items() if k not in known]
        began[one.session.sid] = min(new) if old and new else one.begin
    return sorted(all, key=lambda one: began[one.session.sid], reverse=True)


def bill(chosen, by, zone, since=0, until=1 << 62):
    """The money of these sessions, the newest first. What is in several of them counts once."""
    seen, groups = set(), {}
    for one in reversed(chosen):
        for agent in one.agents:
            for name, request in agent["requests"].items():
                if name in seen:
                    continue
                seen.add(name)
                if not since <= request["at"] < until:
                    continue
                key = {"day": lambda: day_of(request["at"], zone), "project": lambda: one.project,
                       "model": lambda: request["model"], "agent": lambda: agent["kind"]}[by]()
                group = groups.setdefault(key, ([], set()))
                group[0].append(request)
                group[1].add(one.session.sid)
    prices = chosen[0].prices if chosen else PRICES
    return {key: {"by": by, "key": key, "sessions": len(who), "requests": len(requests), "tokens": add_up(requests),
                  **cost_of(requests, prices)} for key, (requests, who) in groups.items()}
