"""What cc-past should answer, written only from the words of the request, and slowly. Nothing of the program is used."""

import calendar
import collections
import datetime
import zoneinfo

TYPED = ("typed", "queued", "sdk")
COMMANDS = ("<command-name>", "<local-command-stdout>", "<local-command-caveat>")
KEYS = ("input", "output", "cache_read", "cache_write_5m", "cache_write_1h")


def moment(text):
    when = datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%S.%fZ")
    return calendar.timegm(when.timetuple()) * 1000 + when.microsecond // 1000


def said(ms):
    when = datetime.datetime.fromtimestamp(ms // 1000, datetime.timezone.utc)
    return when.strftime("%Y-%m-%dT%H:%M:%S") + ".%03dZ" % (ms % 1000)


def content(line):
    return line.get("message", {}).get("content")


def results(line):
    return [one for one in content(line) or [] if isinstance(one, dict) and one.get("type") == "tool_result"] \
        if isinstance(content(line), list) else []


def words(line):
    it = content(line)
    if isinstance(it, str):
        return it
    return next((one["text"] for one in it or [] if one.get("type") == "text"), None)


def message(line, main, born):
    """Whether this begins a stretch: `person`, `other` or nothing."""
    if line["type"] != "user" or results(line) or line.get("isCompactSummary"):
        return None
    if isinstance(content(line), list) and (words(line) or "").startswith("[Request interrupted"):
        return None
    source, kind = line.get("promptSource"), line.get("origin", {}).get("kind")
    if kind == "peer":
        return "other"
    if main:
        if line.get("isMeta"):
            return None
        if source in TYPED:
            return "person"
        return "other" if source == "system" and kind == "task-notification" else None
    if source == "system" and kind == "task-notification":
        return "other"
    if words(line) is None:
        return None
    return "other" if not born or line.get("isMeta") else None


class Agent:
    def __init__(self, name, about, lines, main):
        self.name, self.about, self.main = name, about, main
        self.stretches, self.rounds, self.requests, self.tools = [], [], {}, collections.OrderedDict()
        self.effort, begin, last, born = None, None, None, False
        for line in lines:
            if line["type"] not in ("assistant", "user"):
                continue
            now = moment(line["timestamp"])
            kind = message(line, main, born)
            if kind:
                if begin is not None and last is not None:
                    self.stretches.append((begin, last))
                begin, last, born = now, None, True
                if kind == "person":
                    self.rounds.append(now)
            elif line["type"] == "assistant" or results(line):
                if begin is not None:
                    last = now
            if line["type"] == "assistant":
                self.effort = line.get("effort") or self.effort
                body = line["message"]
                if body["model"] != "<synthetic>":
                    one = self.requests.setdefault(body["id"], {"at": now})
                    one.update(model=body["model"], usage=body["usage"])
                for block in body["content"]:
                    if block["type"] == "tool_use":
                        self.tools.setdefault(block["id"], {"tool": block["name"], "begin": now, "end": None, "failed": False})
            for block in results(line):
                call = self.tools.get(block["tool_use_id"])
                if call and call["end"] is None:
                    call["end"], call["failed"] = now, bool(block.get("is_error"))
        if begin is not None and last is not None:
            self.stretches.append((begin, last))


def union(spans):
    out = []
    for begin, end in sorted(span for span in spans if span[0] < span[1]):
        if out and begin <= out[-1][1]:
            out[-1][1] = max(out[-1][1], end)
        else:
            out.append([begin, end])
    return out


def covered(spans):
    return sum(end - begin for begin, end in union(spans))


def inside(spans, begin, end):
    return sum(max(0, min(b, end) - max(a, begin)) for a, b in union(spans))


def tokens(usages):
    all = dict.fromkeys(KEYS, 0)
    for usage in usages:
        made = usage.get("cache_creation")
        five = made["ephemeral_5m_input_tokens"] if made else usage.get("cache_creation_input_tokens", 0)
        hour = made["ephemeral_1h_input_tokens"] if made else 0
        for key, value in zip(KEYS, (usage.get("input_tokens", 0), usage.get("output_tokens", 0),
                                     usage.get("cache_read_input_tokens", 0), five, hour)):
            all[key] += value
    return all


def cost(requests, prices):
    known, missing = 0.0, set()
    for one in requests:
        price = prices.get(one["model"])
        if price is None:
            missing.add(one["model"])
            continue
        known += sum(price[key] * value for key, value in tokens([one["usage"]]).items()) / 1e6
    return {"cost_usd": None if missing else known, "cost_known_usd": known, "no_price": sorted(missing)}


class Session:
    def __init__(self, name, project, main, others, prices, broken=0):
        """`others` are (id, about or nothing, lines)."""
        self.name, self.project, self.prices, self.broken = name, project, prices, broken
        agents = [Agent(name, about, lines, False) for name, about, lines in others]
        agents.sort(key=lambda one: (one.stretches[0][0] if one.stretches else float("inf"), one.name))
        self.agents = [Agent("main", None, main, True), *agents]
        seen = set()
        for agent in self.agents:
            agent.own = {key: one for key, one in agent.requests.items() if key not in seen}
            seen |= set(agent.requests)
        self.spans = [span for agent in self.agents for span in agent.stretches]
        self.begin = min((span[0] for span in self.spans), default=None)
        self.end = max((span[1] for span in self.spans), default=None)

    def requests(self):
        return [one for agent in self.agents for one in agent.own.values()]

    def list(self):
        elapsed = self.end - self.begin if self.spans else 0
        working = covered(self.spans)
        asked = self.requests()
        return {
            "session": self.name, "project": self.project,
            "started": said(self.begin) if self.spans else None, "ended": said(self.end) if self.spans else None,
            "elapsed_ms": elapsed, "working_ms": working, "waiting_ms": elapsed - working,
            "rounds": len(self.agents[0].rounds), "agents": len(self.agents) - 1, "requests": len(asked),
            "tokens": tokens(one["usage"] for one in asked), **cost(asked, self.prices), "broken_lines": self.broken,
        }

    def show(self):
        rounds = self.agents[0].rounds
        by_round = []
        for number, begin in enumerate(rounds):
            end = rounds[number + 1] if number + 1 < len(rounds) else max(self.end or begin, begin)
            last = number + 1 == len(rounds)
            asked = [one for one in self.requests() if begin <= one["at"] and (last or one["at"] < end)]
            by_round.append({"n": number + 1, "started": said(begin), "ended": said(end),
                             "working_ms": inside(self.spans, begin, end), "requests": len(asked), **cost(asked, self.prices)})
        by_agent = []
        for agent in self.agents:
            its = list(agent.own.values())
            about = agent.about or {}
            parent = None
            if not agent.main and agent.about is not None:
                parent = about.get("parentAgentId") or "main"
            by_agent.append({
                "agent": agent.name, "name": about.get("description"),
                "type": "main" if agent.main else about.get("agentType"), "parent": parent,
                "effort": agent.effort or about.get("effort"), "models": sorted({one["model"] for one in its}),
                "started": said(agent.stretches[0][0]) if agent.stretches else None,
                "ended": said(agent.stretches[-1][1]) if agent.stretches else None,
                "stretches": len(agent.stretches), "working_ms": sum(end - begin for begin, end in agent.stretches),
                "requests": len(its), "tokens": tokens(one["usage"] for one in its), **cost(its, self.prices),
                "tools": len(agent.tools),
            })
        tools = {}
        for agent in self.agents:
            for call in agent.tools.values():
                one = tools.setdefault(call["tool"], {"tool": call["tool"], "calls": 0, "failed": 0, "unfinished": 0,
                                                      "total_ms": 0, "longest_ms": 0})
                one["calls"] += 1
                one["failed"] += call["failed"]
                if call["end"] is None:
                    one["unfinished"] += 1
                else:
                    one["total_ms"] += call["end"] - call["begin"]
                    one["longest_ms"] = max(one["longest_ms"], call["end"] - call["begin"])
        edges = sorted({edge for span in self.spans for edge in span})
        at_once = collections.Counter()
        for begin, end in zip(edges, edges[1:]):
            at_once[str(sum(a <= begin and end <= b for a, b in self.spans))] += end - begin
        return {**self.list(), "by_round": by_round, "by_agent": by_agent, "by_tool": sorted(tools.values(), key=lambda one: one["tool"]),
                "at_once": {"most": max(map(int, at_once), default=0), "ms": dict(at_once)}}


def bill(sessions, by, prices, zone="UTC", chosen=None, first="older"):
    """The sum of these sessions (`chosen` ones, or all). What is in two of them counts once, in the older one of those that are asked for."""
    groups, seen = {}, set()
    where = zoneinfo.ZoneInfo(zone)
    order = sorted(chosen if chosen is not None else sessions, key=lambda one: (one.begin or 0, one.end or 0))
    for session in order:
        for agent in session.agents:
            for key, one in agent.own.items():
                if key in seen:
                    continue
                seen.add(key)
                group = {
                    "day": lambda: datetime.datetime.fromtimestamp(one["at"] / 1000, where).strftime("%Y-%m-%d"),
                    "project": lambda: session.project,
                    "model": lambda: one["model"],
                    "agent": lambda: "main" if agent.main else (agent.about or {}).get("agentType") or "unknown",
                }[by]()
                put = groups.setdefault(group, {"sessions": set(), "requests": []})
                put["sessions"].add(session.name)
                put["requests"].append(one)
    return {key: {"by": by, "key": key, "sessions": len(one["sessions"]), "requests": len(one["requests"]),
                  "tokens": tokens(each["usage"] for each in one["requests"]), **cost(one["requests"], prices)}
            for key, one in groups.items()}
