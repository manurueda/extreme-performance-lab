"""A second opinion about cc-past, written from what was asked and not from its code.

It reads the same folder in the slowest and plainest way, and says what `list`, `show` and `cost` should answer.
"""
import json
import os
import re
from collections import defaultdict
from datetime import datetime, timezone

MARKS = ("<command-name>", "<command-message>", "<command-args>", "<local-command-stdout>", "<local-command-stderr>",
         "<local-command-caveat>", "<bash-input>", "<bash-stdout>", "<bash-stderr>", "<task-notification>")
KINDS = ("input", "output", "cache_read", "cache_write_5m", "cache_write_1h")


def ms(text):
    if not isinstance(text, str):
        return None
    try:
        when = datetime.fromisoformat(text.replace("Z", "+00:00"))
    except ValueError:
        return None
    if when.tzinfo is None:
        return None
    return int(round(when.timestamp() * 1000))


def iso(when):
    return datetime.fromtimestamp(when // 1000, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S") + ".%03dZ" % (when % 1000)


def first_text(content):
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        for block in content:
            if isinstance(block, dict) and block.get("type") == "text" and isinstance(block.get("text"), str):
                return block["text"]
    return None


def results(content):
    if not isinstance(content, list):
        return []
    return [block for block in content if isinstance(block, dict) and block.get("type") == "tool_result"]


class File:
    """What one file says: of the main agent or of a subagent."""

    def __init__(self, path, main):
        self.main = main
        self.broken = 0
        self.stretches = []
        self.messages = []  # (time, kind) with kind person, notice or agent
        self.requests = {}
        self.uses = {}
        self.effort = None
        self.cwds = []
        raw = open(path, "rb").read()
        lines = raw.split(b"\n")
        open_ = None
        sourced = False
        for at, line in enumerate(lines):
            if not line.strip():
                continue
            try:
                one = json.loads(line.decode("utf-8"))
            except (ValueError, UnicodeDecodeError):
                if at != len(lines) - 1:
                    self.broken += 1
                continue
            if not isinstance(one, dict):
                self.broken += 1
                continue
            kind = one.get("type")
            if kind not in ("assistant", "user"):
                continue
            when = ms(one.get("timestamp"))
            if when is None:
                self.broken += 1
                continue
            if isinstance(one.get("cwd"), str) and one["cwd"]:
                self.cwds.append(one["cwd"])
            message = one.get("message") if isinstance(one.get("message"), dict) else {}
            content = message.get("content")
            if one.get("promptSource") is not None:
                sourced = True
            if kind == "assistant":
                if isinstance(one.get("effort"), str):
                    self.effort = one["effort"]
                self.answer(one, message, content, when)
                own = True
            else:
                own = bool(results(content))
                for result in results(content):
                    use = self.uses.get(result.get("tool_use_id"))
                    if use and use["end"] is None:
                        use["end"] = when
                        use["failed"] = result.get("is_error") is True
            if own:
                if open_ is None:
                    open_ = [when, when]
                    self.messages.append((when, "agent"))
                    self.stretches.append(open_)
                elif open_[1] is None:
                    open_[1] = max(open_[0], when)
                    self.stretches.append(open_)
                else:
                    open_[1] = max(open_[1], when)
                continue
            what = self.message(one, content, sourced)
            if what:
                self.messages.append((when, what))
                open_ = [when, None]

    def message(self, one, content, sourced):
        text = first_text(content)
        if one.get("isCompactSummary") is True:
            return None
        if text is not None and text.startswith("[Request interrupted"):
            return None
        origin = one.get("origin") if isinstance(one.get("origin"), dict) else {}
        source = one.get("promptSource")
        if source == "system" and origin.get("kind") == "task-notification":
            return "notice"
        if not self.main:
            if text is None or text.startswith(MARKS):
                return None
            return "agent"
        if origin.get("kind") == "peer":
            return "agent"
        if one.get("isMeta") is True:
            return None
        if source in ("typed", "queued", "sdk"):
            return "person"
        if source is None and not sourced and text is not None and not text.startswith(MARKS):
            return "person"
        return None

    def answer(self, one, message, content, when):
        model = message.get("model")
        for block in content if isinstance(content, list) else []:
            if isinstance(block, dict) and block.get("type") == "tool_use" and isinstance(block.get("id"), str):
                self.uses.setdefault(block["id"], dict(name=block.get("name"), start=when, end=None, failed=False))
        if model == "<synthetic>":
            return
        name = message.get("id") or one.get("uuid")
        usage = message.get("usage") if isinstance(message.get("usage"), dict) else {}
        number = lambda key, of=usage: of.get(key) if isinstance(of.get(key), int) else 0
        split = usage.get("cache_creation")
        if isinstance(split, dict):
            five, hour = number("ephemeral_5m_input_tokens", split), number("ephemeral_1h_input_tokens", split)
        else:
            five, hour = number("cache_creation_input_tokens"), 0
        tokens = (number("input_tokens"), number("output_tokens"), number("cache_read_input_tokens"), five, hour)
        request = self.requests.setdefault(name, dict(when=when, model=model))
        request["tokens"], request["model"] = tokens, model


def union(spans):
    merged = []
    for start, end in sorted(spans):
        if merged and start <= merged[-1][1]:
            merged[-1][1] = max(merged[-1][1], end)
        else:
            merged.append([start, end])
    return merged


def length(spans, low=None, high=None):
    total = 0
    for start, end in spans:
        start = start if low is None else max(start, low)
        end = end if high is None else min(end, high)
        total += max(0, end - start)
    return total


class Session:
    def __init__(self, folder, name):
        self.name, self.files, self.meta = name, {}, {}
        self.folder = os.path.basename(folder)
        main = os.path.join(folder, name + ".jsonl")
        self.has_main = os.path.exists(main)
        if self.has_main:
            self.files["main"] = File(main, True)
        below = os.path.join(folder, name, "subagents")
        for one in sorted(os.listdir(below)) if os.path.isdir(below) else []:
            if one.startswith("agent-") and one.endswith(".jsonl"):
                agent = one[len("agent-"):-len(".jsonl")]
                self.files[agent] = File(os.path.join(below, one), False)
                try:
                    self.meta[agent] = json.load(open(os.path.join(below, "agent-" + agent + ".meta.json")))
                except (OSError, ValueError):
                    self.meta[agent] = None
        self.spans = [tuple(span) for file in self.files.values() for span in file.stretches]
        if not self.spans:
            return
        self.started, self.ended = min(s for s, _ in self.spans), max(e for _, e in self.spans)
        self.busy = union(self.spans)
        self.own()

    def agents(self):
        return [agent for agent in self.files if agent != "main"]

    def began(self, agent):
        spans = self.files[agent].stretches
        return (min(s for s, _ in spans) if spans else float("inf"), agent)

    def own(self):
        """Who has each request: the main agent, or whoever began first. And each use of a tool."""
        order = (["main"] if "main" in self.files else []) + sorted(self.agents(), key=self.began)
        self.order = order
        self.requests, self.uses = {}, {}
        for agent in order:
            for name, request in self.files[agent].requests.items():
                if name not in self.requests:
                    self.requests[name] = dict(request, agent=agent)
            for name, use in self.files[agent].uses.items():
                if name not in self.uses:
                    self.uses[name] = dict(use, agent=agent)

    @property
    def project(self):
        cwds = self.files["main"].cwds if self.has_main else []
        if not cwds:
            cwds = [cwd for agent in self.agents() for cwd in self.files[agent].cwds]
        if not cwds:
            return None
        for cwd in cwds:
            if re.sub(r"[^A-Za-z0-9]", "-", cwd) == self.folder:
                break
        else:
            cwd = cwds[0]
        return cwd.rstrip("/").rsplit("/", 1)[-1] or None

    @property
    def rounds(self):
        return [when for when, kind in self.files["main"].messages if kind == "person"] if self.has_main else []

    def kind(self, agent):
        return "main" if agent == "main" else (self.meta.get(agent) or {}).get("agentType")

    def parent(self, agent):
        meta = self.meta.get(agent)
        return None if meta is None else meta.get("parentAgentId", "main")

    def summary(self, prices):
        return dict(
            session=self.name, project=self.project, started=iso(self.started), ended=iso(self.ended),
            elapsed_ms=self.ended - self.started, working_ms=length(self.busy),
            waiting_ms=self.ended - self.started - length(self.busy), rounds=len(self.rounds),
            agents=len(self.agents()), broken_lines=sum(file.broken for file in self.files.values()),
            **bill(self.requests.values(), prices))

    def show(self, prices):
        answer = self.summary(prices)
        rounds = self.rounds
        answer["by_round"] = []
        for at, start in enumerate(rounds):
            end = rounds[at + 1] if at + 1 < len(rounds) else max(self.ended, start)
            last = at + 1 == len(rounds)
            inside = [r for r in self.requests.values() if start <= r["when"] and (last or r["when"] < end)]
            money = bill(inside, prices)
            answer["by_round"].append(dict(n=at + 1, started=iso(start), ended=iso(end),
                                           working_ms=length(self.busy, start, end), requests=money["requests"],
                                           cost_usd=money["cost_usd"]))
        answer["by_agent"] = []
        for agent in self.order:
            file, meta = self.files[agent], self.meta.get(agent) or {}
            spans = file.stretches
            mine = [r for r in self.requests.values() if r["agent"] == agent]
            models = []
            for request in file.requests.values():
                if request["model"] not in models:
                    models.append(request["model"])
            money = bill(mine, prices)
            answer["by_agent"].append(dict(
                agent=agent, name=meta.get("description"), type=self.kind(agent),
                parent=None if agent == "main" else self.parent(agent), effort=meta.get("effort") or file.effort,
                models=models, started=iso(min(s for s, _ in spans)) if spans else None,
                ended=iso(max(e for _, e in spans)) if spans else None, stretches=len(spans), working_ms=length(spans),
                requests=money["requests"], tokens=money["tokens"], cost_usd=money["cost_usd"],
                tools=sum(use["agent"] == agent for use in self.uses.values())))
        tools = {}
        for use in self.uses.values():
            tool = tools.setdefault(use["name"], dict(tool=use["name"], calls=0, failed=0, unfinished=0, total_ms=0, longest_ms=0))
            tool["calls"] += 1
            tool["failed"] += use["failed"]
            if use["end"] is None:
                tool["unfinished"] += 1
            else:
                took = max(0, use["end"] - use["start"])
                tool["total_ms"] += took
                tool["longest_ms"] = max(tool["longest_ms"], took)
        answer["by_tool"] = list(tools.values())
        answer["at_once"] = self.at_once()
        answer["path"] = self.path()
        return answer

    def at_once(self):
        edges = defaultdict(int)
        for file in self.files.values():
            for start, end in union(file.stretches):
                edges[start] += 1
                edges[end] -= 1
        ms_, now, before = defaultdict(int), 0, None
        for when in sorted(edges):
            if before is not None:
                ms_[now] += when - before
            now += edges[when]
            before = when
        most = max([n for n, took in ms_.items() if took > 0] or [0])
        return dict(most=most, ms={str(n): ms_.get(n, 0) for n in range(most + 1)})

    def path(self):
        everybody = list(self.files) if self.has_main else ["main"] + list(self.files)
        spans = {a: self.files[a].stretches if a in self.files else [] for a in everybody}
        children = defaultdict(list)
        for agent in self.agents():
            above, seen = self.parent(agent), {agent}
            up = above
            while up not in (None, "main") and up in self.files and up not in seen:
                seen.add(up)
                up = self.parent(up)
            children["main" if above is None or above not in self.files or up in seen else above].append(agent)
        launched = {(self.meta.get(a) or {}).get("toolUseId"): a for a in self.agents()}
        launched.pop(None, None)
        unknown = [a for a in self.agents() if not (self.meta.get(a) or {}).get("toolUseId")]
        errands = {}
        for agent in self.agents():
            file = self.files[agent]
            begins = [when for when, kind in file.messages if kind == "agent"]
            errands[agent] = []
            for at, start in enumerate(begins):
                end = begins[at + 1] if at + 1 < len(begins) else float("inf")
                inside = [e for s, e in file.stretches if start <= s < end]
                if inside:
                    errands[agent].append((start, max(inside)))
        calls = defaultdict(list)
        for name, use in self.uses.items():
            for_ = [launched[name]] if name in launched else []
            if not for_ and use["name"] in ("Agent", "Task") and unknown:
                for_ = unknown
            calls[use["agent"]].append((use["start"], use["end"] if use["end"] is not None else float("inf"), for_))
        cuts = {when for list_ in spans.values() for span in list_ for when in span}
        cuts |= {when for list_ in errands.values() for span in list_ for when in span}
        cuts |= {when for list_ in calls.values() for call in list_ for when in call[:2] if when != float("inf")}
        cuts = sorted(cuts)

        def owner(when):
            working = {a for a in everybody if any(s <= when < e for s, e in spans[a])}
            if not working:
                return None
            errand = lambda a: next((e for s, e in errands[a] if s <= when < e), None)
            below = lambda a: a in working or any(below(c) for c in children[a])
            agent = "main"
            while True:
                here = agent in working
                now = [call for call in calls[agent] if call[0] <= when < call[1]]
                if here:
                    if not any(call[2] for call in now):
                        return agent
                    may = {a for call in now for a in call[2]}
                else:
                    may = set(children[agent])
                may = [a for a in may if errand(a) is not None and below(a)]
                if not may:
                    return agent if here else max(working)
                best = min(may, key=lambda a: (-errand(a),) + self.began(a))
                if here and any(not call[2] and call[1] > errand(best) for call in now):
                    return agent
                agent = best

        pieces = []
        for start, end in zip(cuts, cuts[1:]):
            who = owner(start)
            if who is None:
                continue
            if pieces and pieces[-1][0] == who and pieces[-1][2] == start:
                pieces[-1][2] = end
            else:
                pieces.append([who, start, end])
        return [dict(agent=who, started=iso(start), ms=end - start) for who, start, end in pieces]


def bill(requests, prices):
    requests = list(requests)
    by_model = defaultdict(lambda: [0] * 5)
    for request in requests:
        for at, many in enumerate(request["tokens"]):
            by_model[request["model"]][at] += many
    known, missing = 0.0, []
    for model, tokens in by_model.items():
        price = prices.get(model)
        if price is None or any(many and kind not in price for kind, many in zip(KINDS, tokens)):
            missing.append(model)
        else:
            known += sum(many * price.get(kind, 0) for kind, many in zip(KINDS, tokens)) / 1e6
    total = [sum(tokens[at] for tokens in by_model.values()) for at in range(5)]
    return dict(requests=len(requests), tokens=dict(zip(KINDS, total)), cost_usd=None if missing else known,
                cost_known_usd=known, no_price=sorted(missing, key=str))


def sessions(root):
    found = []
    for place in sorted(os.listdir(root)):
        folder = os.path.join(root, place)
        if not os.path.isdir(folder):
            continue
        names = {one[:-6] for one in os.listdir(folder) if one.endswith(".jsonl")}
        names |= {one for one in os.listdir(folder) if os.path.isdir(os.path.join(folder, one, "subagents"))}
        for name in sorted(names):
            session = Session(folder, name)
            if session.spans:
                found.append(session)
    found.sort(key=lambda s: (-s.started, -s.ended, s.name))
    return found


def chosen(all_, project=None, since=None, until=None, limit=None):
    def worked(session):
        """Whether somebody worked in it from `since` to before `until`."""
        return any((since is None or end >= since) and (until is None or start < until) for start, end in session.spans)

    some = [s for s in all_ if (project is None or project.lower() in (s.project or "").lower()) and worked(s)]
    return some[:limit] if limit else some


def cost(all_, by, prices, zone, since=None, until=None, **filters):
    # A request that several sessions have belongs to the one that ended first, whatever is asked.
    seen, groups = set(), defaultdict(list)
    some = chosen(all_, since=since, until=until, **filters)
    for session in sorted(all_, key=lambda s: (s.ended, s.name)):
        for name, request in session.requests.items():
            if name in seen:
                continue
            seen.add(name)
            if session not in some:
                continue
            if (since is not None and request["when"] < since) or (until is not None and request["when"] >= until):
                continue
            key = dict(day=lambda: datetime.fromtimestamp(request["when"] / 1000, zone).strftime("%Y-%m-%d"),
                       project=lambda: session.project, model=lambda: request["model"],
                       agent=lambda: session.kind(request["agent"]))[by]()
            groups[key].append((session.name, request))
    return {key: dict(by=by, key=key, sessions=len({name for name, _ in some}), **bill([r for _, r in some], prices))
            for key, some in groups.items()}
