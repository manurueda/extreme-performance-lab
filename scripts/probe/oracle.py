"""Sessions at random, and their numbers worked out again from the words of the request, apart from the program."""

import collections
import itertools
import json
import random
import sys

from world import World, about, at, back, answer, line, notice, person, result, says, task, uses

DAY = 86_400_000
MODELS = ["claude-opus-5-6"] * 6 + ["claude-haiku-9"] * 3 + ["claude-new-1"]
PRICE = {"claude-opus-5-6": (4.0, 20.0, 0.2, 5.0, 8.0), "claude-haiku-9": (1, 2, 0, 1, 1)}


class Maker:
    """Makes up one session: the lines of each agent, in the order of the clock."""

    def __init__(self, seed, days=False, adrift=False):
        self.r = random.Random(seed)
        self.n = 0
        self.files = {}
        self.metas = {}
        self.days, self.adrift = days, adrift

    def name(self, what):
        self.n += 1
        return f"{what}{self.n}"

    def tokens(self):
        r = self.r
        return (r.randrange(200), r.randrange(500), r.randrange(9000), r.choice([0, r.randrange(300)]), r.choice([0, r.randrange(300)]))

    def says(self, ms, model):
        name, tokens = self.name("msg_"), self.tokens()
        lines = [(ms, says(ms, name, tokens=tokens, model=model))]
        if self.r.random() < 0.3:
            # The same answer in another line, that says something else about its tokens: the last one is right.
            lines.insert(0, (ms, says(ms, name, tokens=(1, 1, 1, 1, 1), model=model)))
        return lines

    def use(self, ms, tool, call, model, name=None):
        return ms, uses(ms, name or self.name("msg_"), tool, call, tokens=self.tokens(), model=model)

    def turn(self, t, lines, me, depth, model):
        """What an agent does after a message, from this moment on. Gives when it ends, and who goes on behind."""
        r, behind = self.r, []
        for _ in range(r.randrange(0, 5)):
            t += r.randrange(0, 4000)
            what = r.random()
            if what < 0.3:
                lines += self.says(t, model)
            elif what < 0.6 or depth >= 3:
                calls = [self.name("toolu_") for _ in range(r.choice([1, 1, 1, 2, 3]))]
                name = self.name("msg_")
                for call in calls:
                    lines.append(self.use(t, r.choice(["Bash", "Read", "mcp__a__b"]), call, model, name))
                ends = []
                for call in calls:
                    if r.random() < 0.05:
                        continue
                    end = t + r.randrange(1, 9000)
                    ends.append(end)
                    lines.append((end, result(end, call, r.random() < 0.2)))
                t = max(ends, default=t)
            elif what < 0.85:
                calls, ends = [], []
                name = self.name("msg_")
                for _ in range(r.choice([1, 2, 3])):
                    call = self.name("toolu_")
                    lines.append(self.use(t, r.choice(["Agent", "Agent", "Task"]), call, model, name))
                    end = self.child(t + r.randrange(0, 30), me, depth, call)
                    end += r.randrange(1, 40)
                    lines.append((end, result(end, call, r.random() < 0.1)))
                    ends.append(end)
                t = max(ends)
            else:
                call = self.name("toolu_")
                lines.append(self.use(t, "Agent", call, model))
                end = self.child(t + r.randrange(0, 30), me, depth, call)
                t += r.randrange(1, 60)
                # If it has ended sooner than the tool, that is not to go behind.
                t = min(t, max(end - 1, t - 1)) if end > t else t
                lines.append((t, result(t, call)))
                behind.append(end)
        t += r.randrange(1, 3000)
        lines += self.says(t, model)
        return t, behind

    def child(self, t, parent, depth, call):
        """An agent that begins then. Gives when it ends the first time."""
        r = self.r
        me = "".join(r.choice("0123456789abcdef") for _ in range(6)) + f"{self.n:04x}"
        self.n += 1
        lines = [(t, task(t))]
        model = r.choice(MODELS)
        end, behind = self.turn(t, lines, me, depth + 1, model)
        self.after(end, behind, lines, me, depth + 1, model)
        lines.sort(key=lambda one: one[0])
        self.files[me] = [one for _, one in lines]
        meta = about(call, r.choice(["Explore", "general-purpose", "mine"]), f"name {me}")
        if parent != "main":
            meta.update(parentAgentId=parent, spawnDepth=depth + 1)
        self.metas[me] = meta if r.random() < 0.9 else None
        first = self.stretches(self.files[me], False)
        return first[0][1] if first else t

    def after(self, t, behind, lines, me, depth, model):
        """Whoever went on behind ends, and it is told."""
        for end in sorted(behind):
            when = max(t, end) + self.r.randrange(1, 300)
            lines.append((when, notice(when)))
            t = when
            if self.r.random() < 0.8:
                t += self.r.randrange(1, 3000)
                lines += self.says(t, model)
        return t

    def session(self):
        r = self.r
        lines, t = [], r.randrange(0, 3 * DAY) if self.days else r.randrange(0, 60_000)
        model = r.choice(MODELS)
        if self.adrift and r.random() < 0.5:
            old = person(t)
            del old["promptSource"]
            lines.append((t, old))
            for _ in range(r.randrange(1, 3)):
                t += r.randrange(1, 5000)
                lines += self.says(t, model)
            t += r.randrange(1, DAY if self.days else 60_000)
        for _ in range(r.randrange(1, 5)):
            lines.append((t, person(t, r.choice(["typed", "queued", "sdk"]))))
            if r.random() < 0.15:
                t += r.randrange(1, 9000)
                continue
            begin = t
            t, behind = self.turn(t, lines, "main", 0, model)
            if r.random() < 0.3 and t - begin > 10:
                when = r.randrange(begin + 1, t)
                lines.append((when, person(when, "queued")))
            t = self.after(t, behind, lines, "main", 0, model)
            t += r.randrange(1, 60_000)
            if self.days and r.random() < 0.4:
                t += r.randrange(0, 2 * DAY)
        lines.sort(key=lambda one: one[0])
        self.files["main"] = [one for _, one in lines]
        return self

    @staticmethod
    def for_it(one, main, first):
        if one["type"] != "user":
            return False
        content = one["message"]["content"]
        if isinstance(content, list) and any(block["type"] == "tool_result" for block in content):
            return False
        source, origin = one.get("promptSource"), one.get("origin", {}).get("kind")
        told = source == "system" and origin == "task-notification"
        return (source in ("typed", "queued", "sdk") or told) if main else (first or told or one.get("isMeta") is True)

    @staticmethod
    def works(one):
        if one["type"] == "assistant":
            return True
        content = one.get("message", {}).get("content")
        return one["type"] == "user" and isinstance(content, list) and any(b["type"] == "tool_result" for b in content)

    @classmethod
    def stretches(cls, lines, main):
        found, begin, end, first = [], None, None, True
        for one in lines:
            if cls.for_it(one, main, first):
                if end is not None:
                    found.append((begin, end))
                begin, end, first = back(one["timestamp"]), None, False
            elif cls.works(one) and begin is not None:
                end = back(one["timestamp"])
        if end is not None:
            found.append((begin, end))
        return found


def union(spans):
    merged = []
    for begin, end in sorted(span for span in spans if span[0] < span[1]):
        if merged and begin <= merged[-1][1]:
            merged[-1][1] = max(merged[-1][1], end)
        else:
            merged.append([begin, end])
    return merged


def money(by_model):
    known, missing = 0.0, []
    for model, tokens in by_model.items():
        if model in PRICE:
            known += sum(price * count for price, count in zip(PRICE[model], tokens)) / 1e6
        else:
            missing.append(model)
    return known, sorted(missing)


def spent(requests):
    by_model = collections.defaultdict(lambda: [0] * 5)
    for _, model, tokens in requests:
        by_model[model] = [a + b for a, b in zip(by_model[model], tokens)]
    known, missing = money(by_model)
    total = [sum(column) for column in zip(*by_model.values())] or [0] * 5
    names = ["input", "output", "cache_read", "cache_write_5m", "cache_write_1h"]
    return {
        "requests": len(requests), "tokens": dict(zip(names, total)),
        "cost_usd": None if missing else round(known, 7), "cost_known_usd": round(known, 7), "no_price": missing,
    }


def told(made, strict=False):
    """What the program should say of a session. `strict`: while an agent works and waits, only for those that it called."""
    files, metas = made.files, made.metas
    stretch = {who: Maker.stretches(lines, who == "main") for who, lines in files.items()}
    first = lambda who: min((back(one["timestamp"]) for one in files[who]), default=10**15)
    starts = lambda who: stretch[who][0][0] if stretch[who] else first(who)
    order = ["main", *sorted((who for who in files if who != "main"), key=lambda who: (starts(who), who))]
    # Requests, once each, for the first who has them.
    seen, requests = set(), {}
    for who in order:
        mine = collections.OrderedDict()
        for one in files[who]:
            if one["type"] == "assistant":
                message = one["message"]
                use = message["usage"]
                tokens = [
                    use["input_tokens"], use["output_tokens"], use["cache_read_input_tokens"],
                    use["cache_creation"]["ephemeral_5m_input_tokens"], use["cache_creation"]["ephemeral_1h_input_tokens"],
                ]
                when = mine[message["id"]][0] if message["id"] in mine else back(one["timestamp"])
                mine[message["id"]] = (when, message["model"], tokens)
        requests[who] = [value for name, value in mine.items() if name not in seen]
        seen |= set(mine)
    everything = [one for who in order for one in requests[who]]
    spans = [span for who in order for span in stretch[who]]
    begin, end = min((s[0] for s in spans), default=0), max((s[1] for s in spans), default=0)
    busy = union(spans)
    working = sum(b - a for a, b in busy)
    rounds = [back(one["timestamp"]) for one in files["main"] if one.get("promptSource") in ("typed", "queued", "sdk")]
    whole = {
        "elapsed_ms": end - begin, "working_ms": working, "waiting_ms": end - begin - working, "rounds": len(rounds),
        "agents": len(files) - 1, "broken_lines": 0, **spent(everything),
    }
    first_message = {who: next((n for n, one in enumerate(files[who]) if Maker.for_it(one, who == "main", True)), 10**9) for who in order}
    adrift = {who: any(one["type"] == "assistant" for one in files[who][: first_message[who]]) for who in order}
    untimed = {
        one["message"]["id"] for who in order for one in files[who][: first_message[who]] if one["type"] == "assistant"
    }
    whole["untimed_requests"] = len(untimed)
    known = bool(spans) or not any(adrift.values())
    if spans:
        whole.update(started=at(begin), ended=at(end))
    if not known:
        whole.update(elapsed_ms=None, working_ms=None, waiting_ms=None, rounds=None)

    # Tools.
    tools, launches = {}, collections.defaultdict(list)
    of_call = {meta["toolUseId"]: who for who, meta in metas.items() if meta}
    held = collections.defaultdict(list)
    used = collections.Counter()
    for who in order:
        opened, last, in_stretch, is_first = {}, None, False, True
        for one in files[who]:
            when = back(one["timestamp"])
            if Maker.for_it(one, who == "main", is_first):
                is_first, last = False, when
                in_stretch = True
                for launch in launches[who]:
                    launch[2] = min(launch[2], when) if launch[3] is None else launch[2]
                continue
            if not Maker.works(one):
                continue
            blocks = one["message"]["content"]
            if one["type"] == "user" and in_stretch and any(tool in ("Agent", "Task") for tool, *_ in opened.values()):
                held[who].append((last, when))
            for block in blocks:
                if block["type"] == "tool_use":
                    tool = tools.setdefault(block["name"], dict(calls=0, failed=0, unfinished=0, total_ms=0, longest_ms=0))
                    tool["calls"] += 1
                    tool["unfinished"] += 1
                    used[who] += 1
                    launch = None
                    if block["name"] in ("Agent", "Task"):
                        launch = [block["id"], when, float("inf"), None]
                        launches[who].append(launch)
                    opened[block["id"]] = (block["name"], when, launch)
                elif block["type"] == "tool_result":
                    name, begun, launch = opened.pop(block["tool_use_id"])
                    tool = tools[name]
                    tool["unfinished"] -= 1
                    tool["failed"] += bool(block.get("is_error"))
                    tool["total_ms"] += when - begun
                    tool["longest_ms"] = max(tool["longest_ms"], when - begun)
                    if launch:
                        launch[2] = launch[3] = when
            last = when

    # Who the end waited for, moment by moment.
    parent = {}
    for who in order[1:]:
        meta = metas[who]
        by_call = {launch[0]: user for user in order for launch in launches[user]}
        parent[who] = None if meta is None else meta.get("parentAgentId") or by_call.get(meta["toolUseId"]) or "main"
    children = collections.defaultdict(list)
    for who in order[1:]:
        children[parent[who] or "main"].append(who)
    active = {}

    def below(who):
        if who not in active:
            active[who] = union([*stretch[who], *(tuple(s) for child in children[who] for s in below(child))])
        return active[who]

    for who in order:
        below(who)
    inside = lambda spans, t: next((span for span in spans if span[0] <= t < span[1]), None)
    merged = {who: union(stretch[who]) for who in order}

    def waited(who, t):
        """Whom it waits for at this moment, while it works. Nothing if it does something."""
        if not inside(held[who], t):
            return None
        found = []
        for call, begun, over, _ in launches[who]:
            child = of_call.get(call)
            goes_on = child and merged[child] and over != float("inf") and merged[child][0][1] > over
            if begun <= t < over and not goes_on:
                found.append(child)
        return found or None

    def owner(t):
        who = "main"
        while True:
            works = inside(merged[who], t)
            waits = waited(who, t) if works else None
            if works and not waits:
                return who
            some = [child for child in children[who] if inside(active[child], t)]
            if strict and works:
                some = [child for child in some if child in waits]
            if not some:
                return who if works else None
            who = max(some, key=lambda child: (inside(active[child], t)[1], -order.index(child)))

    edges = {edge for who in order for span in [*merged[who], *active[who]] for edge in span}
    edges |= {edge for who in order for span in held[who] for edge in span}
    edges |= {edge for who in order for launch in launches[who] for edge in launch[1:3] if edge != float("inf")}
    edges = sorted(edges)
    path = []
    for a, b in zip(edges, edges[1:]):
        who = owner(a)
        if who is None:
            continue
        if path and path[-1][0] == who and path[-1][1] + path[-1][2] == a:
            path[-1][2] += b - a
        else:
            path.append([who, a, b - a])

    # How many at once.
    once = collections.Counter()
    marks = sorted({edge for who in order for span in merged[who] for edge in span} | {begin, end})
    for a, b in zip(marks, marks[1:]):
        once[sum(1 for who in order if inside(merged[who], a))] += b - a
    by_round = []
    for n, start in enumerate(rounds):
        stop = rounds[n + 1] if n + 1 < len(rounds) else max(end, start)
        inner = [one for one in everything if start <= one[0] and (n + 1 == len(rounds) or one[0] < stop)]
        by_round.append({
            "n": n + 1, "started": at(start), "ended": at(stop), "requests": len(inner),
            "working_ms": sum(max(0, min(b, stop) - max(a, start)) for a, b in busy), "cost_usd": spent(inner)["cost_usd"],
        })
    by_agent = []
    for who in order:
        some = stretch[who]
        by_agent.append({
            "agent": who, "parent": parent.get(who), "stretches": len(some),
            "working_ms": sum(b - a for a, b in merged[who]) if some or not adrift[who] else None,
            "started": at(some[0][0]) if some else None, "ended": at(some[-1][1]) if some else None,
            "tools": used[who], **{key: value for key, value in spent(requests[who]).items()},
        })
    return whole, {
        "by_round": by_round, "by_agent": by_agent, "by_tool": tools,
        "at_once": {str(key): value for key, value in sorted(once.items()) if value},
        "path": [{"agent": who, "started": at(a), "ms": ms} for who, a, ms in path],
    }, order, requests


def same(a, b):
    if isinstance(a, float) or isinstance(b, float):
        return a is not None and b is not None and abs(a - b) < 2e-6
    return a == b


def differs(real, wanted, where):
    for key, value in wanted.items():
        if not same(real.get(key), value):
            yield f"{where}.{key}: says {real.get(key)!r} and should be {value!r}"


def check(seed, days, adrift, tally, strict_cases):
    world = World()
    made = Maker(seed, days, adrift).session()
    world.session("S", made.files["main"])
    for who, lines in made.files.items():
        if who != "main":
            world.agent("S", who, made.metas[who], lines)
    whole, detail, order, requests = told(made)
    bad = []
    show = world.json("show", "S")[0]
    listed = world.json("list")
    if len(listed) != 1:
        return [f"list has {len(listed)}"]
    bad += differs(listed[0], whole, "list")
    bad += differs(show, whole, "show")
    if [one["agent"] for one in show["by_agent"]] != order:
        bad.append(f"the agents are in another order: {[one['agent'] for one in show['by_agent']]} and not {order}")
    by = {one["agent"]: one for one in show["by_agent"]}
    for one in detail["by_agent"]:
        bad += differs(by[one["agent"]], one, one["agent"])
    if len(show["by_round"]) != len(detail["by_round"]):
        bad.append("another number of rounds")
    for real, one in zip(show["by_round"], detail["by_round"]):
        bad += differs(real, one, f"round {one['n']}")
    real = {one["tool"]: one for one in show["by_tool"]}
    if set(real) != set(detail["by_tool"]):
        bad.append(f"tools: {set(real)} and not {set(detail['by_tool'])}")
    for name, one in detail["by_tool"].items():
        bad += differs(real.get(name, {}), one, name)
    if show["at_once"]["ms"] != detail["at_once"]:
        bad.append(f"at once: {show['at_once']['ms']} and not {detail['at_once']}")
    if show["at_once"]["most"] != (max(map(int, detail["at_once"]), default=0) if whole["elapsed_ms"] is not None else None):
        bad.append(f"most at once: {show['at_once']['most']}")
    if show["path"] != detail["path"]:
        bad.append(f"path: {show['path']} and not {detail['path']}")
    strict = told(made, True)[1]["path"]
    if strict != detail["path"]:
        strict_cases.append(seed)
    # What everything adds up to.
    for name, of in [("path", show["working_ms"]), ("by_round", None)]:
        total = sum(one["ms" if name == "path" else "working_ms"] for one in show[name])
        if name == "path" and total != (of or 0):
            bad.append(f"{name} adds up to {total} and not to {of}")
    if sum(show["at_once"]["ms"].values()) != (show["elapsed_ms"] or 0):
        bad.append("at_once does not add up to the whole")
    if sum(one["requests"] for one in show["by_agent"]) != show["requests"]:
        bad.append("the requests of the agents do not add up")
    # Money by everything, and day by day.
    known = {}
    for what in ("day", "project", "model", "agent"):
        groups = world.json("cost", "--by", what)
        known[what] = (sum(g["requests"] for g in groups), round(sum(g["cost_known_usd"] for g in groups), 6))
    if len(set(known.values())) != 1 or known["day"][0] != whole["requests"]:
        bad.append(f"cost does not add up: {known} and {whole['requests']}")
    if days:
        days_of = {one["key"]: one for one in world.json("cost", "--by", "day")}
        for day, one in days_of.items():
            alone = world.json("cost", "--by", "day", "--since", day, "--until", day)
            if [other["requests"] for other in alone] != [one["requests"]]:
                bad.append(f"cost on {day}: {[o['requests'] for o in alone]} alone, and {one['requests']} with the rest")
    tally["seen"] += 1
    return bad


def main():
    how_many = int(sys.argv[1])
    for title, days, adrift in [("within an hour", False, False), ("over days", True, False), ("with requests before any message", True, True)]:
        tally, strict, wrong = collections.Counter(), [], collections.Counter()
        shown = 0
        for seed in range(how_many):
            try:
                bad = check(seed, days, adrift, tally, strict)
            except Exception as problem:
                bad = [f"{type(problem).__name__}: {problem}"]
            for one in bad:
                wrong[one.split(":")[0].split(" ")[0]] += 1
            if bad and shown < 4:
                shown += 1
                print(f"  seed {seed}: {len(bad)} differences")
                for one in bad[:4]:
                    print(f"    {one[:600]}")
        print(f"{title}: {how_many} sessions, {sum(wrong.values())} differences {dict(wrong)}; the path is another one if only"
              f" those that it called count in {len(strict)}: {strict[:10]}")


if __name__ == "__main__":
    main()
