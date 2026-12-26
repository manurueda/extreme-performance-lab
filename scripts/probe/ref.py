#!/usr/bin/env python3
"""What the numbers of cc-past have to be, worked out from what was asked and from how the files are, and from nothing
of cc-past. It is slow and simple on purpose."""
import json
import os
import tomllib
from collections import OrderedDict, defaultdict
from datetime import datetime, timezone
from fractions import Fraction
from zoneinfo import ZoneInfo

KINDS = ("input", "output", "cache_read", "cache_write_5m", "cache_write_1h")


def ms(text):
    d = datetime.fromisoformat(text.replace("Z", "+00:00"))
    whole = d.replace(microsecond=0)
    return int(whole.timestamp()) * 1000 + d.microsecond // 1000


def iso(n):
    s, m = divmod(n, 1000)
    return datetime.fromtimestamp(s, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S") + f".{m:03d}Z"


def rows(path):
    raw = open(path, "rb").read()
    parts = raw.split(b"\n")
    last = parts.pop()
    good, broken = [], 0
    for p in parts:
        if not p.strip():
            continue
        try:
            o = json.loads(p.decode("utf-8"))
            assert isinstance(o, dict)
            good.append(o)
        except Exception:
            broken += 1
    if last.strip():
        try:
            o = json.loads(last.decode("utf-8"))
            if isinstance(o, dict):
                good.append(o)
        except Exception:
            pass
    return good, broken


def texts(content):
    if isinstance(content, str):
        return [content]
    if isinstance(content, list):
        return [b.get("text", "") for b in content if isinstance(b, dict) and b.get("type") == "text"]
    return []


def what(o, main, first_user):
    """'work', 'person', 'message' or None."""
    if o.get("type") == "assistant":
        return "work"
    if o.get("type") != "user":
        return None
    content = (o.get("message") or {}).get("content")
    if isinstance(content, list) and any(isinstance(b, dict) and b.get("type") == "tool_result" for b in content):
        return "work"
    if o.get("isCompactSummary"):
        return None
    if any(t.startswith("[Request interrupted") for t in texts(content)):
        return None
    origin = (o.get("origin") or {}).get("kind")
    if main:
        if origin == "peer":
            return "message"
        if o.get("isMeta"):
            return None
        if o.get("promptSource") == "system" and origin == "task-notification":
            return "message"
        if o.get("promptSource") in ("typed", "queued", "sdk"):
            return "person"
        return None
    if first_user:
        return "message"
    if o.get("isMeta") or origin in ("peer", "task-notification"):
        return "message"
    return None


class Agent:
    def __init__(self, ident, path, main):
        self.id = ident
        self.main = main
        self.stretches = []
        self.people = []
        self.requests = OrderedDict()  # id -> dict(model, usage, first, last)
        self.uses = OrderedDict()  # id -> (name, when)
        self.results = {}  # id -> (when, failed)
        self.cwds = []
        self.efforts = []
        lines, self.broken = rows(path)
        start = end = None
        seen_user = False
        for o in lines:
            k = what(o, main, not seen_user)
            if o.get("type") == "user":
                seen_user = True
            if o.get("cwd"):
                self.cwds.append(o["cwd"])
            if k is None:
                continue
            t = ms(o["timestamp"])
            if k in ("person", "message"):
                if start is not None and end is not None:
                    self.stretches.append((start, end))
                start, end = t, None
                if k == "person":
                    self.people.append(t)
                continue
            end = t
            m = o["message"]
            if o["type"] == "assistant":
                if m.get("model") != "<synthetic>":
                    u = m["usage"]
                    five, hour = 0, 0
                    if "cache_creation" in u:
                        five = u["cache_creation"].get("ephemeral_5m_input_tokens", 0)
                        hour = u["cache_creation"].get("ephemeral_1h_input_tokens", 0)
                    else:
                        five = u.get("cache_creation_input_tokens", 0)
                    r = self.requests.setdefault(m["id"], {"first": t})
                    r.update(model=m["model"], last=t, tokens=dict(zip(KINDS, (u["input_tokens"], u["output_tokens"], u["cache_read_input_tokens"], five, hour))))
                    if o.get("effort"):
                        self.efforts.append(o["effort"])
                for b in m["content"]:
                    if b.get("type") == "tool_use":
                        self.uses.setdefault(b["id"], (b["name"], t))
            else:
                for b in m["content"]:
                    if b.get("type") == "tool_result":
                        self.results.setdefault(b["tool_use_id"], (t, bool(b.get("is_error"))))
        if start is not None and end is not None:
            self.stretches.append((start, end))

    @property
    def working(self):
        return sum(max(0, b - a) for a, b in self.stretches)


def union(spans):
    out = []
    for a, b in sorted(s for s in spans if s[1] > s[0]):
        if out and a <= out[-1][1]:
            out[-1][1] = max(out[-1][1], b)
        else:
            out.append([a, b])
    return out


def clip(spans, lo, hi):
    return sum(max(0, min(b, hi) - max(a, lo)) for a, b in spans)


class Prices:
    def __init__(self, path):
        self.t = {}
        if path:
            for name, p in tomllib.load(open(path, "rb")).items():
                self.t[name] = p

    def of(self, r):
        p = self.t.get(r["model"])
        if p is None:
            return None
        k = r["tokens"]
        if "long" in p and k["input"] + k["cache_read"] + k["cache_write_5m"] + k["cache_write_1h"] > p["long"]["over"]:
            p = p["long"]
        return sum(Fraction(str(p[x])) * k[x] for x in KINDS) / 1_000_000


def money(requests, prices):
    known, none = Fraction(0), set()
    for r in requests:
        c = prices.of(r)
        if c is None:
            none.add(r["model"])
        else:
            known += c
    return (None if none else float(known)), float(known), sorted(none)


def tokens(requests):
    return {k: sum(r["tokens"][k] for r in requests) for k in KINDS}


class Session:
    def __init__(self, folder, ident):
        self.id = ident
        self.main = Agent("main", os.path.join(folder, ident + ".jsonl"), True)
        self.subs = []
        subs = os.path.join(folder, ident, "subagents")
        if os.path.isdir(subs):
            for f in sorted(os.listdir(subs)):
                if f.startswith("agent-") and f.endswith(".jsonl"):
                    a = Agent(f[len("agent-") : -len(".jsonl")], os.path.join(subs, f), False)
                    a.meta = None
                    meta = os.path.join(subs, f[: -len(".jsonl")] + ".meta.json")
                    if os.path.exists(meta):
                        try:
                            a.meta = json.load(open(meta))
                        except Exception:
                            a.meta = None
                    self.subs.append(a)
        self.agents = [self.main, *self.subs]

    @property
    def requests(self):
        out = OrderedDict()
        for a in self.agents:
            for k, v in a.requests.items():
                out.setdefault(k, v)
        return out

    def spans(self):
        return [s for a in self.agents for s in a.stretches]

    def project(self):
        for a in self.agents:
            if a.cwds:
                return a.cwds[0].rstrip("/").split("/")[-1]
        return None

    def list(self, prices):
        spans = self.spans()
        started = min((a for a, _ in spans), default=None)
        ended = max((b for _, b in spans), default=None)
        elapsed = ended - started if spans else 0
        working = sum(b - a for a, b in union(spans))
        rq = list(self.requests.values())
        cost, known, none = money(rq, prices)
        return {
            "session": self.id,
            "project": self.project(),
            "started": iso(started) if spans else None,
            "ended": iso(ended) if spans else None,
            "elapsed_ms": elapsed,
            "working_ms": working,
            "waiting_ms": elapsed - working,
            "rounds": len(self.main.people),
            "agents": len(self.subs),
            "requests": len(rq),
            "tokens": tokens(rq),
            "cost_usd": cost,
            "cost_known_usd": known,
            "no_price": none,
            "broken_lines": sum(a.broken for a in self.agents),
        }

    def by_round(self, prices):
        spans = union(self.spans())
        people = self.main.people
        out = []
        for i, t in enumerate(people):
            nxt = people[i + 1] if i + 1 < len(people) else None
            hi = nxt if nxt is not None else 1 << 60
            first = [r for r in self.requests.values() if t <= r["first"] < hi]
            last = [r for r in self.requests.values() if t <= r["last"] < hi]
            out.append({"n": i + 1, "started": iso(t), "next": iso(nxt) if nxt else None, "working_ms": clip(spans, t, hi),
                        "requests": (len(first), len(last)), "cost_usd": (money(first, prices)[0], money(last, prices)[0])})
        return out

    def by_agent(self, prices):
        out = []
        for a in self.agents:
            rq = list(a.requests.values())
            meta = getattr(a, "meta", None)
            out.append({
                "agent": a.id,
                "name": (meta or {}).get("description") if a is not self.main else None,
                "type": (meta or {}).get("agentType") if a is not self.main else "main",
                "parent": None if a is self.main else ((meta or {}).get("parentAgentId") or "main") if meta is not None else None,
                "effort": (meta or {}).get("effort") or (a.efforts[-1] if a.efforts else None),
                "models": sorted({r["model"] for r in rq}),
                "started": iso(a.stretches[0][0]) if a.stretches else None,
                "ended": iso(a.stretches[-1][1]) if a.stretches else None,
                "stretches": len(a.stretches),
                "working_ms": a.working,
                "requests": len(rq),
                "tokens": tokens(rq),
                "cost_usd": money(rq, prices)[0],
                "tools": len(a.uses),
            })
        return out

    def by_tool(self):
        t = defaultdict(lambda: {"calls": 0, "failed": 0, "unfinished": 0, "total_ms": 0, "longest_ms": 0})
        for a in self.agents:
            for ident, (name, when) in a.uses.items():
                x = t[name]
                x["calls"] += 1
                if ident in a.results:
                    end, failed = a.results[ident]
                    x["failed"] += failed
                    x["total_ms"] += max(0, end - when)
                    x["longest_ms"] = max(x["longest_ms"], end - when)
                else:
                    x["unfinished"] += 1
        return {k: dict(v) for k, v in t.items()}

    def at_once(self):
        ev = []
        for a in self.agents:
            for x, y in union(a.stretches):
                ev += [(x, 1), (y, -1)]
        ev.sort()
        out = defaultdict(int)
        level, prev, most = 0, None, 0
        for t, d in ev:
            if prev is not None and t > prev:
                out[level] += t - prev
                most = max(most, level)
            level += d
            prev = t
        return {"most": most, "ms": {str(k): v for k, v in sorted(out.items())}}


def sessions(root):
    out = []
    for d in sorted(os.listdir(root)):
        p = os.path.join(root, d)
        if os.path.isdir(p):
            for f in sorted(os.listdir(p)):
                if f.endswith(".jsonl"):
                    out.append(Session(p, f[: -len(".jsonl")]))
    return out


def cost(ss, by, prices, zone="UTC", days=None):
    """Every request once, wherever it is. `days`: only requests of these days."""
    z = ZoneInfo(zone)
    seen, groups, who = set(), defaultdict(list), defaultdict(set)
    first = lambda s: min((a for a, _ in s.spans()), default=1 << 60)
    for s in sorted(ss, key=first):
        for a in s.agents:
            for ident, r in a.requests.items():
                day = datetime.fromtimestamp(r["last"] // 1000, z).strftime("%Y-%m-%d")
                if by == "day":
                    key = day
                elif by == "project":
                    key = s.project()
                elif by == "model":
                    key = r["model"]
                else:
                    key = "main" if a is s.main else ((a.meta or {}).get("agentType"))
                if days and not (days[0] <= day <= days[1]):
                    continue
                who[key].add(s.id)
                if ident in seen:
                    continue
                seen.add(ident)
                groups[key].append(r)
    out = {}
    for k, rq in groups.items():
        c, known, none = money(rq, prices)
        out[k] = {"by": by, "key": k, "sessions": len(who[k]), "requests": len(rq), "tokens": tokens(rq), "cost_usd": c, "cost_known_usd": known, "no_price": none}
    return out


if __name__ == "__main__":
    import sys
    pr = Prices(sys.argv[2] if len(sys.argv) > 2 else None)
    for s in sessions(sys.argv[1]):
        print(json.dumps(s.list(pr)))
