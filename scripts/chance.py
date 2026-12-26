#!/usr/bin/env python3
"""Invented sessions made by chance, against a sum made apart from what was asked for, and every command against the others.

    chance.py FOLDER HOW_MANY SEED
"""
import json
import os
import random
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import strange
from strange import MYSTERY, OPUS, Place, about, agree, problems, stamp, uid, wrong

EACH = [10, 100, 1000, 200, 50]
PRICE = [4.0, 20.0, 0.2, 5.0, 8.0]
ONE = sum(tokens * price for tokens, price in zip(EACH, PRICE)) / 1e6
TOOLS = ["Bash", "Read", "Edit", "mcp__shop__send"]


class Agent:
    """What the file of an agent says, as the sum needs it: (moment, kind, more)."""

    def __init__(self, name, kind, main):
        self.name, self.kind, self.main = name, kind, main
        self.events, self.requests, self.calls = [], {}, {}
        self.person = []


def play(dice, writer, agent, begin, others, prefix):
    """Writes the lines of an agent, and remembers what they mean. Moments are in thousandths."""
    at = begin
    step = lambda: dice.choice([0, 1, 250, 1000, 5000, 60000, 400000])
    number = 0
    open_calls = []
    say = lambda what: agent.events.append((at, what))
    if agent.main:
        if dice.random() < 0.9:
            writer.person(at / 1000)
            agent.person.append(at)
            say("message")
    else:
        writer.order(at / 1000)
        say("message")
    for _ in range(dice.randrange(1, 14)):
        at += step()
        what = dice.random()
        if what < 0.35:
            number += 1
            request = f"{prefix}-{agent.name}-{number}"
            model = dice.choice([OPUS, OPUS, OPUS, MYSTERY]) if dice.random() < 0.3 else OPUS
            pieces = dice.randrange(1, 4)
            for piece in range(pieces):
                if piece:
                    at += dice.choice([0, 10, 1000])
                if dice.random() < 0.5:
                    call = f"call-{prefix}-{agent.name}-{number}-{piece}"
                    tool = dice.choice(TOOLS)
                    writer.calls(at / 1000, request, tool, call, model=model)
                    agent.calls[call] = [tool, at, None, False]
                    open_calls.append(call)
                else:
                    writer.says(at / 1000, request, model=model)
                agent.requests.setdefault(request, (at, model))
                say("work")
        elif what < 0.6 and open_calls:
            call = open_calls.pop(dice.randrange(len(open_calls)))
            failed = dice.random() < 0.2
            writer.result(at / 1000, call, failed)
            agent.calls[call][2:] = [at, failed]
            say("work")
        elif what < 0.7:
            writer.user(at / 1000, "words", isCompactSummary=True)
        elif what < 0.75 and agent.main:
            writer.user(at / 1000, "words", isMeta=True)
        elif what < 0.8:
            writer.says(at / 1000, f"{prefix}-synthetic", model="<synthetic>")
            say("work")
        elif what < 0.85:
            writer.put(at / 1000, "system", subtype="compact_boundary", content="words")
        elif agent.main:
            if dice.random() < 0.6:
                writer.person(at / 1000)
                agent.person.append(at)
            elif dice.random() < 0.5:
                writer.notice(at / 1000)
            else:
                writer.peer(at / 1000)
            say("message")
        else:
            writer.message(at / 1000)
            say("message")


def stretches(agent):
    done, now = [], None
    for at, what in agent.events:
        if what == "message":
            if now and now[1] is not None:
                done.append((now[0], now[1]))
            now = [at, None]
        else:
            now = now or [at, None]
            now[1] = at
    if now and now[1] is not None:
        done.append((now[0], now[1]))
    return done


def union(spans):
    done = []
    for begin, end in sorted(one for one in spans if one[0] < one[1]):
        if done and begin <= done[-1][1]:
            done[-1][1] = max(done[-1][1], end)
        else:
            done.append([begin, end])
    return done


def inside(work, begin, end):
    return sum(max(0, min(b, end) - max(a, begin)) for a, b in work)


def model_of(agents):
    """What was asked for, worked out in the slowest way."""
    others = sorted(agents[1:], key=lambda one: (not one.events, one.events[0][0] if one.events else 0, one.name))
    agents = [agents[0], *others]
    each = [stretches(one) for one in agents]
    spans = [one for some in each for one in some]
    if not spans:
        return None
    first, last = min(one[0] for one in spans), max(one[1] for one in spans)
    work = union(spans)
    working = sum(b - a for a, b in work)
    seen, whose = {}, defaultdict(list)
    for one in agents:
        for request, (at, model) in one.requests.items():
            if request not in seen:
                seen[request] = (at, model)
                whose[one.name].append((at, model))
    dear = lambda some: (None if any(model != OPUS for _, model in some) else ONE * len(some), ONE * sum(model == OPUS for _, model in some))
    edges = sorted({edge for one in spans for edge in one} | {first, last})
    at_once = defaultdict(int)
    for begin, end in zip(edges, edges[1:]):
        at_once[sum(a <= begin and end <= b for a, b in spans)] += end - begin
    rounds = []
    person = agents[0].person
    for place, begin in enumerate(person):
        end = person[place + 1] if place + 1 < len(person) else max(last, begin)
        mine = [(at, model) for at, model in seen.values()
                if begin <= at and (place + 1 == len(person) or at < end)]
        rounds.append((begin, end, inside(work, begin, end), len(mine), dear(mine)[0]))
    tools = defaultdict(lambda: [0, 0, 0, 0, 0])
    for one in agents:
        for tool, begin, done, failed in one.calls.values():
            some = tools[tool]
            some[0] += 1
            if done is None:
                some[2] += 1
            else:
                some[1] += failed
                some[3] += done - begin
                some[4] = max(some[4], done - begin)
    return {
        "started": first, "ended": last, "elapsed_ms": last - first, "working_ms": working,
        "waiting_ms": last - first - working, "rounds": len(person), "agents": len(agents) - 1, "requests": len(seen),
        "cost": dear(list(seen.values())), "at_once": dict(at_once), "by_round": rounds, "tools": dict(tools),
        "by_agent": [(one.name, some, whose[one.name], dear(whose[one.name]), len(one.calls)) for one, some in zip(agents, each)],
        "most": max([n for n, ms in at_once.items() if ms] + [1]),
    }


def same(a, b):
    return (a is None) == (b is None) and (a is None or abs(a - b) < 1e-9)


def compare(name, model, shown):
    def must(what, said, expected):
        if said != expected:
            wrong(name, f"{what}: it says {said}, and the sum made apart {expected}")
    must("started", shown["started"], stamp(model["started"] / 1000))
    must("ended", shown["ended"], stamp(model["ended"] / 1000))
    for field in ["elapsed_ms", "working_ms", "waiting_ms", "rounds", "agents", "requests"]:
        must(field, shown[field], model[field])
    must("most", shown["most_at_once"], model["most"])
    must("at_once", {int(n): ms for n, ms in shown["at_once"]["ms"].items() if ms}, {n: ms for n, ms in model["at_once"].items() if ms})
    if not same(shown["cost_usd"], model["cost"][0]) or not same(shown["cost_known_usd"], model["cost"][1]):
        wrong(name, f"cost {shown['cost_usd']} {shown['cost_known_usd']}, and {model['cost']}")
    for said, one in zip(shown["by_round"], model["by_round"]):
        must(f"round {said['n']}", [said["started"], said["ended"], said["working_ms"], said["requests"]],
             [stamp(one[0] / 1000), stamp(one[1] / 1000), one[2], one[3]])
        if not same(said["cost_usd"], one[4]):
            wrong(name, f"cost of round {said['n']}: {said['cost_usd']} and {one[4]}")
    must("agents", [one["agent"] for one in shown["by_agent"]], [one[0] for one in model["by_agent"]])
    for said, (who, some, requests, cost, calls) in zip(shown["by_agent"], model["by_agent"]):
        must(who, [said["stretches"], said["working_ms"], said["requests"], said["tools"]],
             [len(some), sum(b - a for a, b in some), len(requests), calls])
        must(f"{who} when", [said["started"], said["ended"]],
             [stamp(some[0][0] / 1000), stamp(some[-1][1] / 1000)] if some else [None, None])
        if not same(said["cost_usd"], cost[0]) or not same(said["cost_known_usd"], cost[1]):
            wrong(name, f"cost of {who}: {said['cost_usd']} and {cost}")
    must("tools", {one["tool"]: [one[field] for field in ["calls", "failed", "unfinished", "total_ms", "longest_ms"]]
                   for one in shown["by_tool"]}, model["tools"])
    # The path is in the stretches of whom it says, and covers what somebody worked.
    where = {one[0]: one[1] for one in model["by_agent"]}
    pieces = []
    for piece in shown["path"]:
        begin = round((strange.moment(piece["started"]) - strange.ZERO).total_seconds() * 1000)
        pieces.append((begin, begin + piece["ms"]))
        if not any(a <= begin and begin + piece["ms"] <= b for a, b in [tuple(one) for one in union(where[piece["agent"]])]):
            wrong(name, f"{piece} is not in the work of {piece['agent']}")
    must("the path", [tuple(one) for one in union(pieces)], [tuple(one) for one in union([s for one in model["by_agent"] for s in one[1]])])


def main(folder, many, seed):
    dice = random.Random(seed)
    place = Place(folder)
    models, sessions = {}, []
    for number in range(many):
        session, project = uid(0xD0000000 + number), dice.choice(["shop", "garden", "weather"])
        begin = dice.choice([0, 40_000_000]) + number * 7_000 + dice.choice([0, 0, 50_000_000])
        main_writer = place.main(project, session)
        agents = [Agent("main", "main", True)]
        play(dice, main_writer, agents[0], begin, None, f"r{number}")
        for one in range(dice.choice([0, 0, 1, 2, 5])):
            name = f"{dice.randrange(16**6):06x}"
            kind = dice.choice(["Explore", "general-purpose", "shop-tester"])
            calls = [(call, some, other) for other in agents for call, some in other.calls.items()]
            call, some, other = dice.choice(calls) if calls and dice.random() < 0.7 else (None, None, agents[0])
            more = {} if other.main else {"parentAgentId": other.name}
            said = about(f"Agent {name}", kind, call, **more) if dice.random() < 0.85 else None
            agent = Agent(name, kind if said else None, False)
            writer = place.agent(project, session, name, said)
            play(dice, writer, agent, (some[1] if some else begin) + dice.choice([0, 5, 900, 20_000]), None, f"r{number}")
            agents.append(agent)
        sessions.append((session, project, agents))
        models[session] = model_of(agents)
    listed = {one["session"]: one for one in place.json("list")}
    for session, project, agents in sessions:
        model = models[session]
        if model is None:
            if session in listed and listed[session]["working_ms"]:
                wrong(session, "nobody worked, and it says that somebody did")
            continue
        if session not in listed:
            wrong(session, "it is not in the list")
            continue
        shown = place.json("show", session)[0]
        compare(session[:8], model, shown)
        agree(place, session[:8], session, listed[session], True)
        if dice.random() < 0.2:
            agree(place, session[:8], session, place.json("list", "--no-names")[[*listed].index(session)], False)
    # The money, in groups.
    for by in ["day", "project", "model", "agent"]:
        groups = defaultdict(lambda: [set(), 0, 0.0])
        for session, project, agents in sessions:
            for one in agents:
                for at, model in one.requests.values():
                    day = (strange.ZERO + strange.datetime.timedelta(milliseconds=at)).strftime("%Y-%m-%d")
                    key = {"day": day, "project": project, "model": model, "agent": one.kind}[by]
                    groups[key][0].add(session)
                    groups[key][1] += 1
                    groups[key][2] += ONE if model == OPUS else 0
        said = {one["key"]: [one["sessions"], one["requests"]] for one in place.json("cost", "--by", by)}
        expected = {key: [len(some[0]), some[1]] for key, some in groups.items()}
        if said != expected:
            wrong(f"cost by {by}", f"{said}, and the sum made apart {expected}")
    print(f"-- {many} sessions by chance ({sum(1 for one in models.values() if one)} with work), {len(problems)} problems")
    for one in problems[:40]:
        print("  !!", one)


if __name__ == "__main__":
    main(sys.argv[1], int(sys.argv[2]), int(sys.argv[3]))
