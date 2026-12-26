"""Random folders of invented sessions, and whether cc-past says the same whichever way somebody asks."""
import itertools
import json
import os
import random
import re
import sys
import tempfile
import time
from collections import Counter, defaultdict

from world import CHANGED, DAY, HAIKU, HOUR, KINDS, MYSTERY, OPUS, SONNET, START, World, cost, facts, iso, length, tokens

BY = ["day", "project", "model", "agent"]


def turns(log, rng, at, count, ids, calm=0.03):
    """Some turns of an agent, one after another. It gives back when it ended."""
    for _ in range(count):
        at += rng.choice([1, 60, 600, 3_600, 20_000]) * rng.randint(1, 1_000)
        if rng.random() < calm:
            # The clock goes back.
            at = max(-DAY, at - rng.randint(1, 30) * HOUR // 4)
        kind = rng.random()
        if kind < 0.7:
            log.person(at) if log.agent is None else log.message(at)
        elif kind < 0.9:
            log.notice(at)
        for _ in range(rng.choice([0, 1, 1, 2, 3])):
            at += rng.randint(1, 400_000)
            model = rng.choice([OPUS, OPUS, OPUS, SONNET, SONNET, HAIKU, HAIKU, MYSTERY] if ids["mystery"] else [OPUS, SONNET, HAIKU])
            size = rng.choice([0, 7, 1_000, 33_333, 50_000, 100_000])
            log.uses(model, [rng.randint(0, 9), rng.randint(0, 500), size, rng.choice([0, 50_000 - 9]), rng.randint(0, 9)])
            if rng.random() < 0.07:
                log.uses("<synthetic>", [0] * 5)
            ids["request"] += 1
            request = f"r{ids['request']}"
            if rng.random() < 0.05 and ids["request"] > 3 and log.model != "<synthetic>":
                # One that some other agent of the same session has too.
                request = ids["last"].get(log.session, request)
            first = [count // 2 for count in log.tokens]
            for piece in range(rng.randint(0, 2)):
                log.says(at, request, first)
                at += rng.randint(0, 5_000)
            if rng.random() < 0.3:
                call = f"c{ids['request']}"
                log.calls(at, request, rng.choice(["Bash", "Read"]), call)
                at += rng.randint(0, 90_000)
                if rng.random() < 0.9:
                    log.result(at, call)
            else:
                log.says(at, request)
            if log.model != "<synthetic>":
                ids["last"][log.session] = request
    return at


def world(place, seed):
    rng = random.Random(seed)
    ids = {"request": 0, "last": {}, "mystery": rng.random() < 0.6}
    one = World(place)
    ends = {}
    name = lambda: "".join(rng.choice("0123456789abcdef") for _ in range(8))
    projects = ["shop", "garden", "shop-api", "Weather"]
    for _ in range(rng.randint(1, 5)):
        if one.sessions and rng.random() < 0.55:
            olds = rng.sample(one.sessions, min(len(one.sessions), rng.choice([1, 1, 1, 2])))
            project = rng.choice([olds[0].project, rng.choice(projects)])
            new = one.resumed(olds, project, name(), same_cwd=rng.random() < 0.5)
            at = max(ends[old] for old in olds)
            ends[new] = at
            if rng.random() < 0.85:
                ends[new] = turns(new.main, rng, at + rng.randint(0, 2 * DAY) * rng.randint(0, 1), rng.randint(1, 3), ids)
            if rng.random() < 0.25:
                ends[olds[0]] = turns(olds[0].main, rng, ends[olds[0]] + rng.randint(0, DAY), rng.randint(1, 2), ids)
        else:
            project = rng.choice(projects)
            new = one.session(project, name())
            at = rng.randint(-DAY, 2 * DAY)
            ends[new] = turns(new.main, rng, at, rng.randint(1, 4), ids)
        first = new.main.lines[0]["_at"] - START if new.main.lines else 0
        for number in range(rng.choice([0, 0, 1, 2, 3])):
            kind = rng.choice(["Explore", "general-purpose", "shop-tester"])
            log = new.agent(f"a{number}{name()[:4]}", kind, known=rng.random() < 0.9)
            start = rng.randint(first, max(first, ends[new]))
            log.order(start)
            turns(log, rng, start, rng.randint(0, 2), ids)
    return one


def close(a, b):
    return abs(a - b) < 1e-9


def total_of(text):
    """The numbers of the line with the total: how many sessions, how long as it is written, and the cost as it is written."""
    line = next(line for line in text.splitlines() if re.match(r"- \d+ sessions?: ", line))
    found = re.match(r"- (\d+) sessions?: (.*?) of work, (of unknown cost|\$\d+\.\d+\+?)", line)
    return int(found[1]), found[2], found[3].replace("of unknown cost", "unknown")


def usd(value):
    return f"${value:.2f}" if value == 0 or abs(value) >= 1 else f"${value:.4f}"


def digits(value):
    places = 0 if value >= 99.95 else 1 if value >= 9.995 else 2 if value >= 0.9995 or value == 0 else 3
    text = f"{value:.{places}f}"
    return text.rstrip("0").rstrip(".") if "." in text else text


def say_time(ms):
    """As the rest of the lab says it."""
    half_up = lambda value: int(value + 0.5)
    if ms < 999.5:
        return f"{digits(ms)} ms"
    if ms < 59_950:
        return f"{digits(ms / 1000)} s"
    seconds = half_up(ms / 1000)
    if seconds < 3600:
        return f"{seconds // 60}m {seconds % 60:02}s"
    minutes = half_up(ms / 60_000)
    return f"{minutes // 60}h {minutes % 60:02}m"


def said(known, none, whole=True):
    if not none and whole:
        return usd(known)
    return usd(known) + "+" if known > 0 else "unknown"


class Looks:
    def __init__(self):
        self.seen, self.problems, self.examples = Counter(), Counter(), {}

    def check(self, right, what, more):
        self.seen[what] += 1
        if not right:
            self.problems[what] += 1
            self.examples.setdefault(what, more)

    def report(self):
        for what, many in sorted(self.seen.items()):
            print(f"  {what}: {many} looked at, {self.problems[what]} wrong")
        for what, more in self.examples.items():
            print(f"  FIRST of <{what}>: {more}")


PERIODS = [
    (None, None), ("2026-12-01", None), (None, "2026-12-01"), ("2026-12-02", None), (None, "2026-11-30"),
    ("2026-12-02", "2026-12-02"), ("2026-12-01T10:00", "2026-12-01T18:00"), ("2026-12-01", "2026-12-02"),
]


# As the variable TZ says them, and how far they are from UTC.
ZONES = [("UTC", 0), ("IST-5:30", 11 * HOUR // 2), ("COT5", -5 * HOUR)]


def edge(text, after, shift=0):
    if text is None:
        return None
    day = (int(text[8:10]) if text.startswith("2026-12") else int(text[8:10]) - 30) - 1
    at = START - 10 * HOUR + day * DAY - shift
    if "T" in text:
        return at + int(text[11:13]) * HOUR
    return at + DAY if after else at


def consistent(looks, seed, place):
    """Everything can be read, and what we know about it is worked out apart."""
    one = world(place, seed).write()
    every = facts(one)
    if not every:
        return
    one.zone, shift = ZONES[seed % len(ZONES)]
    whole = {by: one.json("cost", "--by", by) for by in BY}
    rows = one.json("list")
    for by, groups in whole.items():
        keys = [group["key"] for group in groups]
        looks.check(all(group["by"] == by for group in groups) and len(set(keys)) == len(keys), "each group is there once", (seed, by))
        order = sorted(keys, reverse=True) if by == "day" else \
            [group["key"] for group in sorted(groups, key=lambda group: (-group["cost_known_usd"], group["key"] is None, group["key"] or ""))]
        looks.check(keys == order, "the groups are in order", (seed, by, keys, order))

    # Each session, field by field.
    looks.check(sorted(row["session"] for row in rows) == sorted(two.one.id for two in every), "every session is there", seed)
    for row in rows:
        two = next(two for two in every if two.one.id == row["session"])
        known, none = cost(two.requests)
        work = length(two.spans)
        expected = {
            "project": two.project, "rounds": len(two.person), "agents": len(two.one.agents), "requests": len(two.requests),
            "tokens": dict(zip(KINDS, tokens(two.requests))), "no_price": none, "elapsed_ms": two.whole[1] - two.whole[0],
            "working_ms": work, "waiting_ms": two.whole[1] - two.whole[0] - work, "broken_lines": 0,
            "started": iso(two.whole[0]), "ended": iso(two.whole[1]), "unread_files": 0,
        }
        for field, value in expected.items():
            looks.check(row[field] == value, f"list {field}", (seed, row["session"], row[field], value))
        looks.check(close(row["cost_known_usd"], known) and (row["cost_usd"] is None) == bool(none)
                    and (row["cost_usd"] is None or row["cost_usd"] == row["cost_known_usd"]), "list cost", (seed, row, known))
        shown, = one.json("show", row["session"])
        looks.check({key: shown[key] for key in row} == row, "show begins with what list says", (seed, row["session"]))
        agents = shown["by_agent"]
        looks.check(sum(part["requests"] for part in agents) == row["requests"]
                    and close(sum(part["cost_known_usd"] for part in agents), known)
                    and [sum(part["tokens"][kind] for part in agents) for kind in KINDS] == tokens(two.requests),
                    "the agents add up to the session", (seed, row["session"]))
        for part, (id, kind, _) in zip(agents, two.parts):
            own = [request for request in two.requests if request[5] == id]
            each, lacks = cost(own)
            looks.check((part["agent"], part["type"], part["requests"], part["no_price"]) == (id, kind, len(own), lacks)
                        and close(part["cost_known_usd"], each) and (part["cost_usd"] is None) == bool(lacks),
                        "each agent has its own", (seed, row["session"], id))
            log = two.one.main if id == "main" else two.one.agents[id][1]
            about = None if id == "main" else two.one.agents[id][0]
            stretches = two.parts[[part_[0] for part_ in two.parts].index(id)][2][0]
            models = []
            for request in own:
                if request[2] not in models:
                    models.append(request[2])
            blocks = {block["id"] for line in log.lines if line["type"] == "assistant" for block in line["message"]["content"]
                      if block["type"] == "tool_use"}
            wrote = any(line["type"] == "assistant" for line in log.lines)
            expected = {
                "started": iso(stretches[0][0]) if stretches else None, "ended": iso(stretches[-1][1]) if stretches else None,
                "stretches": len(stretches), "working_ms": sum(end - begin for begin, end in stretches),
                "tokens": dict(zip(KINDS, tokens(own))), "models": models, "tools": len(blocks),
                "name": about["description"] if about else None, "parent": "main" if about else None,
                "effort": "medium" if wrote or about else None, "unread": False,
            }
            for field, value in expected.items():
                looks.check(part[field] == value, f"show, by_agent: {field}", (seed, row["session"], id, part[field], value))
        starts, top = [], -(10**18)
        for at in two.person:
            top = max(top, at)
            starts.append(top)
        before = [request for request in two.requests if not starts or request[1] < starts[0]]
        rounds = shown["by_round"]
        looks.check(len(rounds) == len(starts), "show, by_round: how many", (seed, row["session"]))
        for number, part in enumerate(rounds):
            begin = starts[number]
            end = starts[number + 1] if number + 1 < len(starts) else max(begin, two.whole[1])
            # One that is just at the edge is of the one that begins. If several begin at once, it is of the last one.
            mine = [request for request in two.requests if begin <= request[1]
                    and (number + 1 == len(starts) or request[1] < starts[number + 1])]
            known_, none_ = cost(mine)
            looks.check((part["n"], part["started"], part["ended"], part["requests"]) == (number + 1, iso(begin), iso(end), len(mine))
                        and part["working_ms"] == length(two.spans, begin, end) and close(part["cost_known_usd"], known_)
                        and part["no_price"] == none_ and (part["cost_usd"] is None) == bool(none_),
                        "show, by_round: each field", (seed, row["session"], part, iso(begin), iso(end), len(mine)))
        looks.check(sum(part["requests"] for part in rounds) + len(before) == row["requests"]
                    and close(sum(part["cost_known_usd"] for part in rounds) + cost(before)[0], known),
                    "the rounds add up to the session", (seed, row["session"]))

    # The sums, without any filter and with each one, and with two and three.
    filters = []
    for project, (since, until), limit in itertools.product([None, "shop", "WEATHER", "e"], PERIODS, [None, 1, 2]):
        filters.append((project, since, until, limit))
    rng = random.Random(seed)
    for project, since, until, limit in [filters[0]] + rng.sample(filters, 14):
        words = [word for option, value in [("--project", project), ("--since", since), ("--until", until), ("--limit", limit)]
                 if value is not None for word in (option, str(value))]
        low, high = edge(since, False, shift), edge(until, True, shift)
        inside = lambda at: (low is None or low <= at) and (high is None or at < high)
        left = [two for two in every if project is None or (two.project and project.lower() in two.project.lower())]
        if low is not None or high is not None:
            kept = []
            for two in left:
                if any(inside(request[1]) for request in two.own):
                    kept.append(two)
                    continue
                theirs = [span for from_ in two.copied for span in every[from_].spans]
                if two.copied:
                    if length(two.spans + theirs, low, high) > length(theirs, low, high):
                        kept.append(two)
                elif inside(two.whole[0]) or length(two.spans, low, high) > 0:
                    kept.append(two)
            left = kept
        left.sort(key=lambda two: two.one.id)
        left.sort(key=lambda two: (two.whole[0], two.whole[1]), reverse=True)
        if limit:
            left = left[:limit]
        listed = [row["session"] for row in one.json("list", *words)]
        looks.check(listed == [two.one.id for two in left], "which sessions a list has, and in which order",
                    (seed, words, listed, [two.one.id for two in left]))
        mine = [request for two in left for request in two.own if inside(request[1])]
        known, none = cost(mine)
        for by in BY:
            groups = one.json("cost", "--by", by, *words)
            looks.check(sum(group["requests"] for group in groups) == len(mine)
                        and [sum(group["tokens"][kind] for group in groups) for kind in KINDS] == tokens(mine)
                        and close(sum(group["cost_known_usd"] for group in groups), known)
                        and sorted({name for group in groups for name in group["no_price"]}) == none,
                        f"cost --by {by} with filters", (seed, words, sum(group["requests"] for group in groups), len(mine)))
            if by == "model":
                expected = {name: cost([request for request in mine if request[2] == name]) for name in {request[2] for request in mine}}
                looks.check({group["key"]: group["requests"] for group in groups}
                            == dict(Counter(request[2] for request in mine))
                            and all(close(group["cost_known_usd"], expected[group["key"]][0]) for group in groups),
                            "each model has its own", (seed, words))
            if by == "agent":
                looks.check({group["key"]: group["requests"] for group in groups} == dict(Counter(request[4] for request in mine)),
                            "each type has its own", (seed, words))
            if by == "project":
                many = Counter(two.project for two in left for request in two.own if inside(request[1]))
                sessions = Counter(two.project for two in left if any(inside(request[1]) for request in two.own))
                looks.check({group["key"]: (group["requests"], group["sessions"]) for group in groups}
                            == {key: (many[key], sessions[key]) for key in many}, "each project has its own", (seed, words))
            # All that a group says, whatever it is a group of.
            which = {"day": lambda two, request: iso(request[1] + shift)[:10], "project": lambda two, request: two.project,
                     "model": lambda two, request: request[2], "agent": lambda two, request: request[4]}[by]
            parts = {}
            for two in left:
                for request in two.own:
                    if inside(request[1]):
                        part = parts.setdefault(which(two, request), (set(), []))
                        part[0].add(two.place)
                        part[1].append(request)
            right = sorted(parts, key=str) == sorted((group["key"] for group in groups), key=str)
            for group in groups if right else []:
                many, some = parts[group["key"]]
                known_, none_ = cost(some)
                right = right and (group["sessions"], group["requests"], group["tokens"], group["no_price"], group["unread_files"]) \
                    == (len(many), len(some), dict(zip(KINDS, tokens(some))), none_, 0) and close(group["cost_known_usd"], known_) \
                    and group["cost_usd"] == (None if none_ else group["cost_known_usd"])
            looks.check(right, f"cost --by {by}: every field of every group", (seed, one.zone, words, groups[:2]))
        # The same in a terminal.
        code, text, err = one.run("list", *words, *([] if limit else ["--limit", "99"]))
        if left:
            count, worked, money = total_of(text)
            list_text = text
            looks.check(count == len(left) and money == said(known, none), "the total of a list in a terminal",
                        (seed, words, count, money, said(known, none)))
            _, text, _ = one.run("cost", *words)
            row = next(line for line in text.splitlines() if line.startswith("all "))
            looks.check(row.split()[-1] == said(known, none), "the total of a cost in a terminal", (seed, words, row))
            together = length([span for two in left for span in two.spans], low, high)
            if CHANGED:
                # What they copied from one that is not here is of that one, as its money is.
                here = {two.place for two in left}
                others = {place for two in left for place in two.copied if every[place].place not in here}
                others = [span for place in others for span in every[place].spans]
                together = length([span for two in left for span in two.spans] + others, low, high) - length(others, low, high)
            looks.check(worked == say_time(together), "the time of a total", (seed, words, worked, say_time(together)))
            column = sum(length(two.spans) for two in left), sum(len(two.requests) for two in left)
            below = [line for line in list_text.splitlines() if line.startswith("- ")]
            why = [line for line in below if line.startswith(("- less than the column", "- only of those days"))]
            looks.check(bool(why) == (column != (together, len(mine))), "why a total is not the sum of its column",
                        (seed, words, column, (together, len(mine)), why))
            gone = [request for two in left for request in two.requests if request not in two.own]
            shared = sum(length(two.spans, low, high) for two in left) > together or any(inside(request[1]) for request in gone)
            partly = any(length(two.spans, low, high) < length(two.spans) for two in left) \
                or any(not inside(request[1]) for two in left for request in two.requests)
            looks.check((any(line.startswith("- less than") for line in why), any(line.startswith("- only of") for line in why))
                        == (shared, partly), "each reason is said when it is one", (seed, words, why, shared, partly))
            lacks = sorted({name for two in left for name in cost(two.requests)[1]})
            marked = [line for line in list_text.splitlines()[1:] if line.startswith(tuple(two.one.id for two in left))
                      and (line.endswith("+") or line.endswith("unknown"))]
            looks.check(not marked or all(name in list_text.split("\n\n", 1)[1] for name in lacks),
                        "a row that is not whole says why", (seed, words, marked[:1], below))
        else:
            looks.check(code == 0 and text == "" and "is like that" in err or "is not like that" in err, "nothing is like that", (seed, words, err))

    # A day alone, or a project alone, is the row that it has among all.
    for row in whole["day"]:
        alone = one.json("cost", "--by", "day", "--since", row["key"], "--until", row["key"])
        looks.check(alone == [row], "a day alone is its row", (seed, row["key"], row["requests"], [two["requests"] for two in alone]))
    for row in whole["project"]:
        if sum(row["key"].lower() in other["key"].lower() for other in whole["project"]) == 1:
            alone = one.json("cost", "--by", "project", "--project", row["key"])
            looks.check(alone == [row], "a project alone is its row", (seed, row, alone))
    for by in ["model", "agent"]:
        parts = defaultdict(int)
        for row in whole["day"]:
            for part in one.json("cost", "--by", by, "--since", row["key"], "--until", row["key"]):
                parts[part["key"]] += part["requests"]
        looks.check(parts == {row["key"]: row["requests"] for row in whole[by]}, f"the days of each {by} add up", seed)

    for by in BY:
        hidden = one.json("cost", "--by", by, "--no-names")
        numbers = lambda groups: [(group["sessions"], group["requests"], group["cost_known_usd"]) for group in groups]
        looks.check(numbers(hidden) == numbers(whole[by]), "without names the numbers are the same", (seed, by))

    names = ["shop", "garden", "Weather", "Look", "tester"]
    for words in [["list"], ["cost", "--by", "project"], ["cost", "--by", "agent"], ["show", rows[0]["session"]],
                  ["compare", rows[0]["session"], rows[-1]["session"]]]:
        for how in [[], ["--json"]]:
            _, out, err = one.run(*words, "--no-names", *how)
            looks.check(not any(name in out + err for name in names), "without names there is none", (seed, words, how, out[:300]))

    # Two of them, one beside the other.
    if len(rows) > 1:
        a, b = rng.sample(rows, 2)
        both, = one.json("compare", a["session"], b["session"])
        looks.check(both["a"] == a and both["b"] == b, "compare has what list has", (seed, a["session"], b["session"]))
        for field, value in both["difference"].items():
            if field == "tokens":
                right = value == {kind: b["tokens"][kind] - a["tokens"][kind] for kind in KINDS}
            elif field == "cost_usd" and None in (a[field], b[field]):
                right = value is None
            else:
                right = close(value, b[field] - a[field])
            looks.check(right, "the difference is b less a", (seed, field, value, a[field], b[field]))


def looks_whole(looks, seed, place):
    """Some files cannot be read. A number without any mark has to be the same as when they could."""
    one = world(place, seed).write()
    rng = random.Random(seed)
    ways = [[], ["--since", "2026-12-02"], ["--until", "2026-12-01"], ["--since", "2026-12-02", "--until", "2026-12-02"]]
    truth = {(tuple(way), by): {row["key"]: row for row in one.json("cost", "--by", by, *way)} for way in ways for by in BY}
    listed = {row["session"]: row for row in one.json("list")}
    shown = {id: one.json("show", id)[0] for id in listed}
    terminal = {(name, tuple(way)): one.run(name, *way)[1] for name in ["list", "cost"] for way in ways}
    files = [(two, None) for two in one.sessions] + [(two, id) for two in one.sessions for id in two.agents]
    closed = rng.sample(files, min(len(files), rng.choice([1, 1, 2])))
    for two, id in closed:
        (two.main if id is None else two.agents[id][1]).closed = True
    one.write()
    what = [(two.id, id or "main") for two, id in closed]
    same = lambda row, true: true is not None and close(row["cost_known_usd"], true["cost_known_usd"]) and row["no_price"] == true["no_price"]
    for way in ways:
        for by in BY:
            code, out, err = one.run("cost", "--by", by, *way, "--json")
            said_so = "and nobody says anything" if "cannot be read" not in err else "and only the standard error says it"
            for row in map(json.loads, out.splitlines()):
                if row["cost_usd"] is not None and row["unread_files"] == 0:
                    before = truth[(tuple(way), by)].get(row["key"])
                    right = same(row, before)
                    looks.check(True, f"JSON of cost --by {by}", None)
                    if not right:
                        looks.check(False, f"JSON of cost --by {by}: a part looks whole, {said_so}",
                                    (seed, way, what, row["key"], row["cost_usd"], before and before["cost_known_usd"]))
    for row in one.json("list"):
        if row["cost_usd"] is not None and row["unread_files"] == 0:
            looks.check(same(row, listed.get(row["session"])), "JSON of list: a number without a mark is whole", (seed, what, row["session"]))
        now, = one.json("show", row["session"])
        for part, old in zip(now["by_round"], shown[row["session"]]["by_round"]):
            if part["cost_usd"] is not None and now["unread_files"]:
                looks.check(close(part["cost_usd"], old["cost_known_usd"]), "JSON of show, by_round: a number is whole",
                            (seed, what, row["session"], part["n"], part["cost_usd"], old["cost_known_usd"]))
                looks.check(part["cost_usd"] > 0 or old["cost_known_usd"] == 0, "JSON of show, by_round: a zero is a zero",
                            (seed, what, row["session"], part["n"], part["cost_usd"], old["cost_known_usd"]))
    for (name, way), before in terminal.items():
        code, now, err = one.run(name, *way)
        pick = (lambda text: total_of(text)[2]) if name == "list" else \
            (lambda text: next(line for line in text.splitlines() if line.startswith("all ")).split()[-1])
        silent = "cannot be read" not in now + err
        if now and before:
            money = pick(now)
            marked = money == "unknown" or money.endswith("+")
            looks.check(marked or money == pick(before).rstrip("+"), f"terminal, {name}: a total without a mark is whole",
                        (seed, way, what, money, pick(before), "nobody says anything" if silent else "it is said"))
        elif before:
            looks.check(not silent, f"terminal, {name}: nothing, and why", (seed, way, what, err))


def main():
    first, count, which = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
    looks = {which: Looks()}
    began = time.time()
    with tempfile.TemporaryDirectory() as folder:
        for seed in range(first, first + count):
            for name, look in [(which, {"consistent": consistent, "looks-whole": looks_whole}[which])]:
                try:
                    look(looks[name], seed, os.path.join(folder, "one"))
                except Exception as problem:
                    looks[name].check(False, f"it goes to the end ({type(problem).__name__})", (seed, str(problem)[:300]))
                finally:
                    # So that the next one can delete it.
                    os.system(f"chmod -R u+rwX '{folder}'")
    for name, look in looks.items():
        print(f"== {name}: {count} folders")
        look.report()
    print(f"in {time.time() - began:.0f} s")


if __name__ == "__main__":
    main()
