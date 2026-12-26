"""As fuzz.py, with what is seldom: sessions that go on with others, tools that never end, errors, interruptions, messages of
other sessions, agents of which nobody says anything, results that come together."""

import collections
import copy
import json
import random
import sys
import tempfile
import time
import tomllib

import reference
from fuzz import differ
from fuzz_sim import Sim, known, put
from world import BASE, PRICES, Track, World


def spice(rng, sim):
    for track in [sim.main, *sim.agents]:
        main, out = track.agent is None, []
        launches = {block["id"] for line in track.lines if line["type"] == "assistant" for block in line["message"]["content"]
                    if block["type"] == "tool_use" and block["name"] == "Agent"}
        for place, line in enumerate(track.lines):
            chance, now = rng.random(), reference.moment(line["timestamp"]) - BASE
            after = track.lines[place + 1 :][:1]
            if chance > 0.91 and after and reference.moment(after[0]["timestamp"]) - BASE <= now + 1:
                chance = 0.5  # There is no room for one more.
            calls = [block["tool_use_id"] for block in reference.results(line)]
            if calls and chance < 0.04 and not set(calls) & launches:
                continue  # It never ended.
            if calls and chance < 0.25 and out and reference.results(out[-1]) and not set(calls) & launches:
                out[-1]["message"]["content"] += line["message"]["content"]  # Several come in one line.
                continue
            out.append(line)
            extra = Track(sim.sid, sim.cwd, track.agent)
            if chance > 0.97:
                extra.says(now + 1, f"err_{rng.random()}", (0, 0, 0, 0, 0), model="<synthetic>", isApiErrorMessage=True)
            elif chance > 0.95 and main:
                extra.add("user", now + 1, message={"role": "user", "content": [{"type": "text", "text": "[Request interrupted by user]"}]})
            elif chance > 0.93 and (main or len(out) > 1):
                extra.peer(now + 1, meta=rng.random() < 0.7)
            elif chance > 0.91:
                plain = extra.says(now + 1, f"old_{rng.random()}")
                plain["message"]["usage"] = {"input_tokens": 3, "output_tokens": 4, "cache_creation_input_tokens": 700}
            out += extra.lines
        track.lines = out
    for name in list(sim.about):
        chance = rng.random()
        if chance < 0.08:
            sim.about[name] = None
        elif chance < 0.2:
            sim.about[name].pop(rng.choice(["description", "agentType", "effort", "finished"]))


def goes_on(rng, old, number):
    """Another session, that begins with a copy of a part of this one."""
    new = copy.copy(old)
    new.sid = f"{rng.getrandbits(32):08x}-{number:04x}"
    new.cwd = rng.choice([old.cwd, "/home/ana/tea"])
    keep = rng.randint(2, len(old.main.lines))
    new.main = Track(new.sid, new.cwd)
    new.main.lines = [{**line, "sessionId": new.sid} for line in old.main.lines[:keep]]
    new.agents, new.about, new.parent, new.waits = [], {}, {}, collections.defaultdict(list)
    more = Sim(rng, new.sid, new.cwd, start=number * 40_000_000 + 50_000_000, rounds=rng.randint(int(new.cwd != old.cwd), 2))
    new.main.lines += more.main.lines
    new.agents, new.about, new.parent = more.agents, more.about, more.parent
    return new


def main():
    prices = tomllib.loads(PRICES)
    seconds, began, worlds = float(sys.argv[1]), time.time(), 0
    wrong, seen, first = collections.Counter(), collections.Counter(), {}

    def note(what, problems):
        seen[what] += 1
        if problems:
            wrong[what] += 1
            first.setdefault(what, (seed, problems[:4]))

    while time.time() - began < seconds:
        seed = 1_000_000 + worlds
        worlds += 1
        rng = random.Random(seed)
        world = World(tempfile.gettempdir() + "/fuzz2")
        sims = []
        for number in range(rng.randint(1, 4)):
            if sims and rng.random() < 0.6:
                sim = goes_on(rng, rng.choice(sims), number)
            else:
                sim = Sim(rng, f"{rng.getrandbits(32):08x}-{number:04x}", "/home/ana/shop", start=number * 40_000_000, rounds=rng.randint(1, 3))
                spice(rng, sim)
            sims.append(sim)
            put(world, sim)
        want = {sim.sid: known(sim, prices) for sim in sims}
        got = world.json("list")
        note("how many", [] if sorted(one["session"] for one in got) == sorted(want) else [str(len(got))])
        for one in got:
            its = want[one["session"]].list()
            if its["started"] is None:
                del its["started"], its["ended"]  # The program says when somebody wrote, and that is good to know.
            note("list", differ(its, one))
        for sim in sims:
            all, one = want[sim.sid].show(), world.json("show", sim.sid)[0]
            for name, key in (("by_agent", "agent"), ("by_tool", "tool")):
                a, b = ({each[key]: each for each in side[name]} for side in (all, one))
                for each in b.values():
                    if "models" in each:
                        each["models"] = sorted(each["models"])
                for each in a.values():
                    # Without a file that says it, nobody knows who launched it.
                    each.pop("parent", None)
                note(name, differ(a, b))
            note("by_round", differ(all["by_round"], one["by_round"]))
            note("at_once", differ(all["at_once"], one["at_once"]))
            note("path adds up", [] if sum(step["ms"] for step in one["path"]) == all["working_ms"] else ["it does not"])
        order = [one["session"] for one in got]
        newest = sorted(want, key=lambda sid: want[sid].end or 0, reverse=True)
        note("the first of list is the one where somebody worked last", [] if order[0] == newest[0] else [f"{order[0]} and not {newest[0]}"])
        for by in ("day", "project", "model", "agent"):
            cost = {one["key"]: one for one in world.json("cost", "--by", by)}
            note(f"cost by {by}", differ(reference.bill(list(want.values()), by, prices), cost))
        for limit in range(1, len(sims)):
            chosen = [want[one["session"]] for one in world.json("list", "--limit", limit)]
            cost = {one["key"]: one for one in world.json("cost", "--by", "model", "--limit", limit)}
            note("cost --limit is the sum of what list --limit says, each request once", differ(reference.bill([], "model", prices, chosen=chosen), cost))
        for project in ("shop", "tea"):
            chosen = [want[one["session"]] for one in world.json("list", "--project", project)]
            if chosen:
                cost = {one["key"]: one for one in world.json("cost", "--by", "model", "--project", project)}
                note("cost --project is the sum of what list --project says, each request once", differ(reference.bill([], "model", prices, chosen=chosen), cost))
    print(f"{worlds} worlds in {time.time() - began:.0f} s")
    for what in sorted(seen):
        print(f"  {what}: {seen[what] - wrong[what]} of {seen[what]}" + (f"; seed {first[what][0]}: " + json.dumps(first[what][1])[:700] if what in first else ""))


main()
