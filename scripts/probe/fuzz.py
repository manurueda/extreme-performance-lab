"""Many sessions that are made up at random, and each number of cc-past next to that of reference.py."""

import bisect
import collections
import json
import random
import sys
import tempfile
import time
import tomllib

import reference
from fuzz_sim import Sim, known, put
from world import PRICES, World


def differ(want, got, path=""):
    """What `want` has and `got` does not say in the same way."""
    if isinstance(want, dict):
        if not isinstance(got, dict):
            return [f"{path}: {got!r} is no object"]
        return [one for key, value in want.items() for one in
                (differ(value, got[key], f"{path}.{key}") if key in got else [f"{path}.{key} is missing"])]
    if isinstance(want, float) and isinstance(got, (int, float)):
        return [] if abs(want - got) < 2e-9 * max(1, abs(want)) + 2e-9 else [f"{path}: {got} and not {want}"]
    if isinstance(want, list):
        if not isinstance(got, list) or len(want) != len(got):
            return [f"{path}: {got!r} and not {want!r}"]
        return [one for place, pair in enumerate(zip(want, got)) for one in differ(*pair, f"{path}[{place}]")]
    return [] if want == got else [f"{path}: {got!r} and not {want!r}"]


def path(sim, session, only_waited):
    """Who the end waited for. While somebody is stopped by those that it called: the last one of all that work below it, or
    only of those that it is stopped by."""
    stretches = {agent.name: sorted(agent.stretches) for agent in session.agents}
    children = collections.defaultdict(list)
    for child, parent in sim.parent.items():
        children[parent].append(child)

    def below(name):
        return stretches[name] + [span for child in children[name] for span in below(child)]

    active = {name: reference.union(below(name)) for name in stretches}

    def during(spans, t):
        place = bisect.bisect_right(spans, t, key=lambda span: span[0]) - 1
        return spans[place] if place >= 0 and t < spans[place][1] else None

    def whose(name, t):
        works = during(stretches[name], t)
        wait = next((wait for wait in sim.waits[name] if wait[0] <= t < wait[1]), None)
        if works and not wait:
            return name
        chosen = wait[2] if wait and only_waited else children[name]
        ends = [(during(active[child], t)[1], child) for child in chosen if during(active[child], t)]
        if not ends:
            return name if works else None
        return whose(max(ends)[1], t)

    edges = {edge for spans in [*stretches.values(), *active.values()] for span in spans for edge in span}
    edges |= {edge for waits in sim.waits.values() for wait in waits for edge in wait[:2]}
    edges, out = sorted(edges), []
    for begin, end in zip(edges, edges[1:]):
        agent = whose("main", begin)
        if agent is None:
            continue
        if out and out[-1][0] == agent and out[-1][1] + out[-1][2] == begin:
            out[-1][2] += end - begin
        else:
            out.append([agent, begin, end - begin])
    return [{"agent": agent, "started": reference.said(begin), "ms": ms} for agent, begin, ms in out]


def main():
    prices = tomllib.loads(PRICES)
    seconds, began, worlds = float(sys.argv[1]), time.time(), 0
    wrong, seen = collections.Counter(), collections.Counter()
    first = {}
    while time.time() - began < seconds:
        seed = worlds
        worlds += 1
        rng = random.Random(seed)
        world = World(tempfile.gettempdir() + "/fuzz")
        sims = []
        for number in range(rng.randint(1, 4)):
            cwd = rng.choice(["/home/ana/shop", "/home/ana/tea", "/srv/ana/shop"])
            sid = f"{rng.getrandbits(32):08x}-{number:04x}"
            sim = Sim(rng, sid, cwd, start=number * 40_000_000 + rng.randint(0, 9_000_000), rounds=rng.randint(1, 4))
            if rng.random() < 0.7:
                sim.noise()
            sims.append(sim)
            put(world, sim)
        want = {sim.sid: known(sim, prices) for sim in sims}

        def note(what, problems):
            seen[what] += 1
            if problems:
                wrong[what] += 1
                first.setdefault(what, (seed, problems[:4]))

        got = world.json("list")
        order = [one["session"] for one in got]
        note("order of list", [] if order == sorted(want, key=lambda sid: want[sid].begin, reverse=True) else [str(order)])
        for one in got:
            note("list", differ(want[one["session"]].list(), one))
        for sim in sims:
            its = want[sim.sid]
            one = world.json("show", sim.sid)[0]
            all = its.show()
            for name in ("by_agent", "by_tool"):
                key = {"by_agent": "agent", "by_tool": "tool"}[name]
                a, b = ({each[key]: each for each in side[name]} for side in (all, one))
                for each in b.values():
                    if "models" in each:
                        each["models"] = sorted(each["models"])
                note(name, differ(a, b) + ([] if len(b) == len(one[name]) else ["twice"]))
            note("by_round", differ(all["by_round"], one["by_round"]))
            note("at_once", differ(all["at_once"], one["at_once"]) + differ(one["at_once"]["ms"], all["at_once"]["ms"]))
            steps = one["path"]
            note("path adds up", [] if sum(step["ms"] for step in steps) == all["working_ms"] else ["it does not"])
            note("path, the last of all that work", differ(path(sim, its, False), steps))
            note("path, the last of those that it waits for", differ(path(sim, its, True), steps))
            note("path_ms", [] if sum(each["path_ms"] for each in one["by_agent"]) == all["working_ms"] else ["it does not add up"])
        for zone in ("UTC", "America/New_York", "Asia/Tokyo"):
            for by in ("day", "project", "model", "agent"):
                got = {one["key"]: one for one in world.json("cost", "--by", by, zone=zone)}
                all = reference.bill(list(want.values()), by, prices, zone)
                note(f"cost by {by}", differ(all, got) + [f"{key} is not one" for key in got if key not in all])
        if len(sims) > 1:
            a, b = sims[0].sid, sims[1].sid
            one = world.json("compare", a, b)[0]
            a, b = want[a].list(), want[b].list()
            more = {key: b[key] - a[key] for key in a if isinstance(a[key], (int, float)) and isinstance(b[key], (int, float))}
            more["tokens"] = {key: b["tokens"][key] - a["tokens"][key] for key in a["tokens"]}
            note("compare", differ({"a": a, "b": b, "difference": more}, one))
    print(f"{worlds} worlds in {time.time() - began:.0f} s")
    for what in sorted(seen):
        print(f"  {what}: {seen[what] - wrong[what]} of {seen[what]} are the same" + (f"; seed {first[what][0]}: " + json.dumps(first[what][1])[:900] if what in first else ""))


if __name__ == "__main__":
    main()
