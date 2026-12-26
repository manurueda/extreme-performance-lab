#!/usr/bin/env python3
"""What the numbers have to be, worked out from the words of the request in the slowest and plainest way.

    oracle.py FOLDER PRICES.toml        one JSON object: {"list": [...], "show": {session: ...}, "cost": {by: [...]}}

Nothing of the program is used here. Times are put into elementary spans between any two moments that matter, and in each
of them everything is asked again from the definition.
"""

import collections
import datetime
import json
import os
import random
import sys
import tomllib
import zoneinfo

KINDS = ("input", "output", "cache_read", "cache_write_5m", "cache_write_1h")


def ms(text):
    text = text.replace("+00:00", "Z")
    when = datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%S.%fZ" if "." in text else "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.timezone.utc)
    return round((when - datetime.datetime(1970, 1, 1, tzinfo=datetime.timezone.utc)).total_seconds() * 1000)


def said(at):
    if at is None:
        return None
    when = datetime.datetime(1970, 1, 1) + datetime.timedelta(milliseconds=at)
    return when.strftime("%Y-%m-%dT%H:%M:%S.") + f"{at % 1000:03d}Z"


def read(path):
    """The lines that are JSON, and how many are broken. The last one without an end is not broken."""
    raw = open(path, "rb").read()
    parts = raw.split(b"\n")
    last = parts.pop()  # what is behind the last end of a line
    lines, broken = [], 0
    for one in parts:
        if not one.strip():
            continue
        try:
            value = json.loads(one)
        except ValueError:
            broken += 1
            continue
        if isinstance(value, dict):
            lines.append(value)
    if last.strip():
        try:
            value = json.loads(last)
            if isinstance(value, dict):
                lines.append(value)
        except ValueError:
            pass
    return timed(lines), broken


def timed(lines):
    """One of the two kinds that count and has no time takes the one of the last of them. If there is none, it does not count."""
    out, before = [], None
    for line in lines:
        if line.get("type") in ("assistant", "user"):
            try:
                ms(line.get("timestamp"))
                before = line["timestamp"]
            except (AttributeError, ValueError, TypeError):
                line.pop("timestamp", None)
                if before is None:
                    continue
                line["timestamp"] = before
        out.append(line)
    return out


def body(line):
    message = line.get("message")
    return message if isinstance(message, dict) else {}


def blocks(line):
    content = body(line).get("content")
    return [one for one in content if isinstance(one, dict)] if isinstance(content, list) else []


def first_text(line):
    content = body(line).get("content")
    if isinstance(content, str):
        return content
    for one in blocks(line):
        if one.get("type") == "text":
            return one.get("text", "")
    return None


def message(line, main, first):
    """What a line is for its agent: person, other, or nothing."""
    if line.get("type") != "user" or any(b.get("type") == "tool_result" for b in blocks(line)):
        return None
    if line.get("isCompactSummary"):
        return None
    text = first_text(line)
    if text is not None and text.startswith("[Request interrupted"):
        return None
    kind = (line.get("origin") or {}).get("kind")
    if main:
        if kind == "peer":
            return "other"
        if line.get("isMeta"):
            return None
        if line.get("promptSource") in ("typed", "queued", "sdk"):
            return "person"
        if line.get("promptSource") == "system" and kind == "task-notification":
            return "other"
        return None
    if first:
        return "other"
    later = line.get("isMeta") and isinstance(body(line).get("content"), str)  # a list comes with a picture or a skill
    if later or kind in ("peer", "task-notification") or line.get("promptSource") in ("typed", "queued", "sdk"):
        return "other"
    return None


class Agent:
    def __init__(self, name, lines, broken, meta):
        self.name, self.lines, self.broken, self.meta = name, lines, broken, meta
        self.stretches, self.persons = [], []
        begun = end = None
        first = True
        self.known = None
        self.first, self.efforts = None, [line["effort"] for line in lines if isinstance(line.get("effort"), str)]
        for line in lines:
            if "timestamp" not in line:
                continue
            at = ms(line["timestamp"])
            what = message(line, name == "main", first)
            if line.get("type") == "user" and not any(b.get("type") == "tool_result" for b in blocks(line)):
                first = False
            works = line.get("type") == "assistant" or any(b.get("type") == "tool_result" for b in blocks(line))
            if what or works:
                self.first = at if self.first is None else self.first
                self.known = at if self.known is None else min(self.known, at)
            if what:
                if begun is not None and end is not None:
                    self.stretches.append((begun, end))
                begun, end = at, None
                if what == "person":
                    self.persons.append(at)
            elif line.get("type") == "assistant" or any(b.get("type") == "tool_result" for b in blocks(line)):
                if begun is not None:
                    end = max(end or begun, at)
        if begun is not None and end is not None:
            self.stretches.append((begun, end))
        self.persons.sort()  # the rounds go by the clock

    def waits(self):
        """From the last line that it wrote to the last result that came before it wrote again, and what it waited for."""
        out, wrote, last, ids = [], None, None, set()
        for line in [*self.lines, {"type": "assistant", "timestamp": None}]:
            results = [b["tool_use_id"] for b in blocks(line) if b.get("type") == "tool_result"] if line.get("type") == "user" else []
            if results and wrote is not None:
                at = ms(line["timestamp"])
                last = at if last is None else max(last, at)
                ids |= set(results)
            if line.get("type") == "assistant":
                if last is not None and last > wrote:
                    out.append((wrote, last, ids))
                wrote, last, ids = line["timestamp"] and ms(line["timestamp"]), None, set()
        return out

    def at_work(self, begin, end):
        """The stretch that covers this elementary span, if there is one."""
        return next((s for s in self.stretches if s[0] <= begin and end <= s[1]), None)


def tokens(usage):
    sane = lambda number: min(max(number, 0), 1_000_000_000)
    made = usage.get("cache_creation")
    whole = sane(usage.get("cache_creation_input_tokens", 0))
    made = made if isinstance(made, dict) else {}
    hour = sane(made.get("ephemeral_1h_input_tokens", 0))
    five = sane(made["ephemeral_5m_input_tokens"]) if "ephemeral_5m_input_tokens" in made else max(0, whole - hour)
    return dict(zip(KINDS, (sane(usage.get("input_tokens", 0)), sane(usage.get("output_tokens", 0)), sane(usage.get("cache_read_input_tokens", 0)), five, hour)))


class Session:
    def __init__(self, folder, name):
        path = os.path.join(folder, name + ".jsonl")
        self.name = name
        self.agents = [Agent("main", *read(path), {})]
        inside = os.path.join(folder, name, "subagents")
        if os.path.isdir(inside):
            for file in sorted(os.listdir(inside)):
                if file.startswith("agent-") and file.endswith(".jsonl"):
                    who = file[len("agent-") : -len(".jsonl")]
                    try:
                        meta = json.load(open(os.path.join(inside, f"agent-{who}.meta.json")))
                    except OSError:
                        meta = None
                    self.agents.append(Agent(who, *read(os.path.join(inside, file)), meta))
        self.agents[1:] = sorted(self.agents[1:], key=lambda a: (a.first is None, a.first or 0, a.name))
        self.cwd = next(line["cwd"] for line in self.agents[0].lines if "cwd" in line)
        self.requests = {}  # id: [who, when, model, tokens]
        self.tools = {}
        for agent in self.agents:
            for line in agent.lines:
                if line.get("type") == "assistant":
                    said_ = body(line)
                    if said_ and said_.get("model") != "<synthetic>":
                        one = self.requests.setdefault(said_["id"], [agent.name, ms(line["timestamp"]), None, dict.fromkeys(KINDS, 0)])
                        if one[0] == agent.name:
                            one[2] = said_["model"]
                            if isinstance(said_["usage"], dict):
                                one[3] = tokens(said_["usage"])
                    for block in blocks(line):
                        if block.get("type") == "tool_use":
                            self.tools.setdefault(block["id"], [agent.name, block["name"], ms(line["timestamp"]), None, False])
                for block in blocks(line):
                    if block.get("type") == "tool_result" and block["tool_use_id"] in self.tools:
                        use = self.tools[block["tool_use_id"]]
                        if use[3] is None:
                            use[3], use[4] = ms(line["timestamp"]), bool(block.get("is_error"))
        self.begin = min((s[0] for a in self.agents for s in a.stretches), default=None)
        self.end = max((s[1] for a in self.agents for s in a.stretches), default=None)
        self.known = min((a.known for a in self.agents if a.known is not None), default=None)

    def spans(self):
        """Elementary spans between any two moments that matter."""
        edges = {t for a in self.agents for s in a.stretches for t in s}
        edges |= {t for u in self.tools.values() for t in (u[2], u[3]) if t is not None}
        edges |= set(self.agents[0].persons)
        edges = sorted(t for t in edges if self.begin is not None and self.begin <= t <= self.end)
        return list(zip(edges, edges[1:]))


def cost(prices, requests):
    known, lost = 0.0, set()
    for _, _, model, used in requests:
        if model in prices:
            known += sum(used[kind] * prices[model][kind] for kind in KINDS) / 1e6
        else:
            lost.add(model)
    return (None if lost else known), known, sorted(lost)


def add(requests):
    return {kind: sum(one[3][kind] for one in requests) for kind in KINDS}


def union(spans):
    out = []
    for b, e in sorted(s for s in spans if s[1] > s[0]):
        if out and b <= out[-1][1]:
            out[-1][1] = max(out[-1][1], e)
        else:
            out.append([b, e])
    return out


def length(spans):
    return sum(e - b for b, e in union(spans))


def row(session, prices):
    spans = session.spans()
    working = sum(e - b for b, e in spans if any(a.at_work(b, e) for a in session.agents))
    elapsed = 0 if session.begin is None else session.end - session.begin
    requests = list(session.requests.values())
    whole, known, lost = cost(prices, requests)
    return {
        "session": session.name, "project": os.path.basename(session.cwd),
        "started": said(session.known if session.begin is None else session.begin), "ended": said(session.known if session.end is None else session.end),
        "elapsed_ms": elapsed, "working_ms": working, "waiting_ms": elapsed - working, "rounds": len(session.agents[0].persons),
        "agents": len(session.agents) - 1, "requests": len(requests), "tokens": add(requests), "cost_usd": whole,
        "cost_known_usd": known, "no_price": lost, "broken_lines": sum(a.broken for a in session.agents),
        "unread_files": 0,
        "untimed_requests": sum(not any(s[0] <= r[1] <= s[1] for a in session.agents if a.name == r[0] for s in a.stretches) for r in requests),
    }


def show(session, prices):
    out = row(session, prices)
    spans = session.spans()
    persons = session.agents[0].persons
    rounds = []
    for n, begin in enumerate(persons):
        end = persons[n + 1] if n + 1 < len(persons) else max(session.end or begin, begin)
        limit = persons[n + 1] if n + 1 < len(persons) else float("inf")
        inside = [r for r in session.requests.values() if begin <= r[1] < limit]
        rounds.append({"n": n + 1, "started": said(begin), "ended": said(end), "requests": len(inside), "cost_usd": cost(prices, inside)[0],
                       "working_ms": sum(e - b for b, e in spans if begin <= b and e <= limit and any(a.at_work(b, e) for a in session.agents))})
    out["by_round"] = rounds
    out["by_agent"] = []
    for agent in session.agents:
        own = [r for r in session.requests.values() if r[0] == agent.name]
        meta = agent.meta
        out["by_agent"].append({
            "agent": agent.name, "name": (meta or {}).get("description"),
            "type": "main" if agent.name == "main" else (meta or {}).get("agentType"),
            "parent": None if agent.name == "main" or meta is None else meta.get("parentAgentId", "main"),
            "effort": agent.efforts[-1] if agent.efforts else (meta or {}).get("effort"),
            "models": sorted({r[2] for r in own}),
            "started": said(min((s[0] for s in agent.stretches), default=agent.known)),
            "ended": said(max((s[1] for s in agent.stretches), default=agent.known)),
            "stretches": len(agent.stretches), "working_ms": sum(e - b for b, e in agent.stretches), "requests": len(own),
            "tokens": add(own), "cost_usd": cost(prices, own)[0], "tools": sum(u[0] == agent.name for u in session.tools.values()),
        })
    tools = collections.defaultdict(list)
    for use in session.tools.values():
        tools[use[1]].append(use)
    out["by_tool"] = {}
    for name, uses in tools.items():
        times = [max(0, u[3] - u[2]) for u in uses if u[3] is not None]
        out["by_tool"][name] = {"calls": len(uses), "failed": sum(u[4] for u in uses), "unfinished": sum(u[3] is None for u in uses),
                                "total_ms": sum(times), "longest_ms": max(times, default=0),
                                "busy_ms": length([(u[2], u[3]) for u in uses if u[3] is not None])}
    at_once = collections.Counter()
    for b, e in spans:
        at_once[sum(a.at_work(b, e) is not None for a in session.agents)] += e - b
    out["at_once"] = {"most": max(at_once, default=0), "ms": {str(k): v for k, v in sorted(at_once.items())}}
    out["path"] = path(session)
    return out


def path(session):
    """Whose each moment is, asked from the main one down, by the words of the plan (5.9).

    Whoever is in a wait that has an owner gives it to the owner. If not, whoever works has it. If not, it goes to the one
    below whose branch goes on longest without a stop. If there is none, it stays.
    """
    names = [a.name for a in session.agents]
    agents = {a.name: a for a in session.agents}
    above = {}
    for agent in session.agents[1:]:
        parent = (agent.meta or {}).get("parentAgentId", "main")
        above[agent.name] = parent if parent in agents else "main"
    circle = []
    for name in above:
        seen, at = {name}, above[name]
        while at != "main" and at not in seen:
            seen.add(at)
            at = above[at]
        if at != "main":
            circle.append(name)
    for name in circle:
        above[name] = "main"
    below = {name: [one for one in names[1:] if above[one] == name] for name in names}

    def branch(name):
        return list(agents[name].stretches) + [s for one in below[name] for s in branch(one)]

    goes_on = {name: union(branch(name)) for name in names}

    def holder(name, low, high, ids):
        """Who is the last to end of what is waited for. Nothing if it is a tool of its own."""
        some = []  # (when, an agent goes first, the first agent goes first, who)
        launched = {(agents[one].meta or {}).get("toolUseId") for one in below[name]}
        for id_ in ids:
            use = session.tools.get(id_)
            if use and use[0] == name and use[3] is not None and use[1] not in ("Agent", "Task", "Workflow") and id_ not in launched:
                some.append((use[3], 0, 0, None))
        for one in below[name]:
            call = (agents[one].meta or {}).get("toolUseId")
            if call is None or call in ids:
                ends = [e for b, e in agents[one].stretches if b < high and low < e <= high]
                if ends:
                    some.append((max(ends), 1, -names.index(one), one))
        return max(some, key=lambda s: s[:3])[3] if some else None

    waits = {name: [(low, high, holder(name, low, high, ids)) for low, high, ids in agents[name].waits()] for name in names}
    waits = {name: sorted((w for w in all_ if w[2] is not None), key=lambda w: w[0]) for name, all_ in waits.items()}
    edges = {t for a in session.agents for s in a.stretches for t in s} | {t for all_ in waits.values() for w in all_ for t in w[:2]}
    edges = sorted(t for t in edges if session.begin is not None and session.begin <= t <= session.end)
    out = []
    for b, e in zip(edges, edges[1:]):
        if not any(a.at_work(b, e) for a in session.agents):
            continue
        who = "main"
        while True:
            held = next((w[2] for w in waits[who] if w[0] <= b and e <= w[1]), None)
            if held is not None:
                who = held
                continue
            if agents[who].at_work(b, e):
                break
            some = [(next((s[1] for s in goes_on[one] if s[0] <= b and e <= s[1]), None), -names.index(one), one) for one in below[who]]
            some = [one for one in some if one[0] is not None]
            if not some:
                break
            who = max(some)[2]
        if out and out[-1][0] == who and out[-1][2] == b:
            out[-1][2] = e
        else:
            out.append([who, b, e])
    return [{"agent": who, "started": said(b), "ms": e - b} for who, b, e in out]


def day_of(at, zone):
    return datetime.datetime.fromtimestamp(at / 1000, zone).strftime("%Y-%m-%d")


def chosen(sessions, zone, project=None, since=None, until=None, limit=None):
    """The sessions that `list` answers with, the last to end first."""
    def on(session):
        if since is None and until is None:
            return True
        low, high = since or "0000", until or "9999"
        for agent in session.agents:
            for b, e in agent.stretches:
                if day_of(b, zone) <= high and low <= day_of(e, zone):
                    return True
        if not session.requests and session.begin is None:
            return session.known is not None and low <= day_of(session.known, zone) <= high
        return any(low <= day_of(one[1], zone) <= high for one in session.requests.values())

    out = [s for s in sessions if on(s) and (project is None or project.lower() in os.path.basename(s.cwd).lower())]
    out.sort(key=lambda s: s.name)
    times = lambda s: (s.known, s.known) if s.begin is None else (s.end, s.begin)
    out.sort(key=lambda s: (times(s)[0] is not None, times(s)), reverse=True)
    return out[:limit]


def by(sessions, prices, how, zone, since=None, until=None):
    groups = collections.OrderedDict()
    seen = set()
    for session in sorted(sessions, key=lambda s: ((s.known or 0) if s.end is None else s.end, s.name)):
        for id_, one in session.requests.items():
            if id_ in seen:
                continue
            seen.add(id_)
            day = day_of(one[1], zone)
            if not (since or "0000") <= day <= (until or "9999"):
                continue
            kind = "main" if one[0] == "main" else next((a.meta or {}).get("agentType") for a in session.agents if a.name == one[0])
            key = {"day": day, "project": os.path.basename(session.cwd), "model": one[2], "agent": kind}[how]
            groups.setdefault(key, [[], set()])
            groups[key][0].append(one)
            groups[key][1].add(session.name)
    out = {}
    for key, (requests, names) in groups.items():
        whole, known, lost = cost(prices, requests)
        out[str(key)] = {"sessions": len(names), "requests": len(requests), "tokens": add(requests), "cost_usd": whole, "cost_known_usd": known, "no_price": lost}
    return out


def main():
    folder, prices = sys.argv[1], tomllib.load(open(sys.argv[2], "rb"))
    zone = zoneinfo.ZoneInfo(os.environ.get("TZ") or "UTC")
    sessions = []
    for project in sorted(os.listdir(folder)):
        for file in sorted(os.listdir(os.path.join(folder, project))):
            if file.endswith(".jsonl"):
                sessions.append(Session(os.path.join(folder, project), file[: -len(".jsonl")]))
    rng = random.Random(len(sessions) + sum(len(s.requests) for s in sessions))
    days = sorted({day_of(one[1], zone) for s in sessions for one in s.requests.values()})
    asked = []
    for _ in range(6):
        words = {}
        if rng.random() < 0.5 and days:
            words["since"] = rng.choice(days)
        if rng.random() < 0.5 and days:
            words["until"] = rng.choice([one for one in days if one >= words.get("since", "")])
        if rng.random() < 0.4:
            words["project"] = rng.choice(["ZQNAME-SHOP", "shop", "api", "zqname-", "nothing-like-it"])
        if rng.random() < 0.4:
            words["limit"] = rng.randint(1, 4)
        some = chosen(sessions, zone, **words)
        how = rng.choice(["day", "project", "model", "agent"])
        asked.append({"words": words, "list": [s.name for s in some], "by": how,
                      "cost": by(some, prices, how, zone, words.get("since"), words.get("until"))})
    print(json.dumps({
        "asked": asked,
        "list": [row(s, prices) for s in chosen(sessions, zone)],
        "show": {s.name: show(s, prices) for s in sessions},
        "cost": {how: by(sessions, prices, how, zone) for how in ("day", "project", "model", "agent")},
    }))


if __name__ == "__main__":
    main()
