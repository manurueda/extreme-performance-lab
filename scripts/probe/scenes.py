"""One question at a time, about what one part expects from another."""

import json
import os
import subprocess
import time

from world import FEW, SHOP, World, about, answer, at, notice, person, result, says, task, uses, line

DAY = 86_400_000
S = 1000


def title(text):
    print(f"\n--- {text}")


def path_of(show):
    return [(one["agent"], one["started"][11:23], one["ms"]) for one in show["path"]]


def behind_and_in_front():
    title("one agent goes on behind while the main one waits for another that it called")
    world = World()
    world.session("S", [
        person(0), uses(1 * S, "m1", "Agent", "tb"), result(2 * S, "tb"), uses(5 * S, "m2", "Agent", "ta"),
        result(40 * S, "ta"), says(50 * S, "m3"), notice(100 * S), says(110 * S, "m4"),
    ])
    world.agent("S", "b0", about("tb", name="behind"), [task(1 * S), uses(3 * S, "b1", "Bash", "x"), result(99 * S, "x"), says(100 * S, "b2")])
    world.agent("S", "a0", about("ta", name="called"), [task(5 * S), says(40 * S, "a1")])
    show = world.json("show", "S")[0]
    print(path_of(show))
    print({one["agent"]: one["path_ms"] for one in show["by_agent"]})
    print(world.run("show", "S")[1].split("Who the end waited for")[1])


def a_little_later():
    title("the last line of an agent is 5 ms after the answer of the tool that called it")
    for late in (0, 5):
        world = World()
        world.session("S", [person(0), uses(5 * S, "m1", "Agent", "ta"), result(40 * S, "ta"), says(50 * S, "m2")])
        world.agent("S", "a0", about("ta"), [task(5 * S), says(20 * S, "a1"), says(40 * S + late, "a2")])
        print(late, path_of(world.json("show", "S")[0]))


def before_any_message():
    title("a session of an older version that goes on with this one: money of a day")
    world = World()
    old = person(0)
    del old["promptSource"]
    world.session("S", [old, says(5 * S, "m1"), person(DAY), says(DAY + 5 * S, "m2")])
    for more in ([], ["--since", "2026-12-01", "--until", "2026-12-01"], ["--since", "2026-12-02", "--until", "2026-12-02"]):
        code, out, err = world.run("cost", "--by", "day", "--json", *more)
        print(more, code, [(one["key"], one["requests"], one["cost_usd"]) for one in map(json.loads, out.splitlines())], err.strip())
    print("list", [len(world.json("list", "--since", day, "--until", day)) for day in ("2026-12-01", "2026-12-02")])


def in_no_time():
    title("a stretch that takes no time, on another day than the rest")
    world = World()
    world.session("S", [person(0), says(0, "m1"), person(DAY), says(DAY + 5 * S, "m2")])
    print("by day", [(one["key"], one["requests"]) for one in world.json("cost", "--by", "day")])
    print("only the first day", [(one["key"], one["requests"]) for one in world.json("cost", "--by", "day", "--until", "2026-12-01")])


def only_agents():
    title("only the agents are left")
    world = World()
    world.agent("S", "a0", about("ta"), [task(5 * S), says(20 * S, "a1")])
    for words in (["list", "--json"], ["show", "S", "--json"], ["show", "S"], ["cost", "--by", "agent", "--json"]):
        code, out, err = world.run(*words)
        print(words, code, out.strip()[:900], "|", err.strip())


def twice():
    title("a session with the same name in two folders")
    world = World()
    world.session("S", [person(0), says(5 * S, "m1")])
    time.sleep(0.02)
    world.session("S", [person(0), says(5 * S, "m1"), says(9 * S, "m2")], project="-home-ana-tea")
    print("list", [(one["session"], one["requests"]) for one in world.json("list")])
    print("show", [world.json("show", "S")[0][name] for name in ("requests", "project")], world.run("show", "S", "--json")[2].strip())
    print("cost", [(one["sessions"], one["requests"]) for one in world.json("cost", "--by", "project")])


def another_day():
    title("the last message is of another day and nothing came of it")
    world = World()
    world.session("S", [person(0), says(5 * S, "m1"), person(2 * DAY + 3 * 3600 * S)])
    show = world.json("show", "S")[0]
    print(show["by_round"][1]["started"], show["ended"])
    print("\n".join(world.run("show", "S")[1].split("Rounds")[1].splitlines()[:5]))


def long_lines():
    title("a line of 5 MB, and one of 40 MB")
    world = World()
    big = answer(5 * S, "m1", {"type": "text", "text": "x" * 5_000_000})
    huge = answer(6 * S, "m2", {"type": "text", "text": "x" * 40_000_000})
    world.session("S", [person(0), big, huge, says(7 * S, "m3")])
    one = world.json("list")[0]
    print({name: one[name] for name in ("requests", "broken_lines", "working_ms")})


def who_has_enough():
    title("whoever reads has enough")
    world = World()
    for n in range(3000):
        world.session(f"s{n:05}", [person(n), says(n + 5, f"m{n}")])
    env = {**os.environ, "HOME": str(world.root / "home"), "CC_LAB_HOME": str(world.root / "lab")}
    done = subprocess.run(
        ["bash", "-c", "cc-past list --json --prices \"$0\" | head -1 > /dev/null; echo ${PIPESTATUS[@]}", str(world.prices)],
        env=env, capture_output=True, text=True)
    print(done.stdout.strip(), done.stderr.strip()[:200])


def the_door():
    title("cc-lab opens it")
    world = World()
    world.session("S", [person(0), says(5 * S, "m1")])
    world.write("lab/prices.toml", world.prices.read_text())
    other = world.root / "elsewhere"
    other.mkdir()
    for words in (["past", "list", "--json"], ["--json", "past", "list"], ["--lab", world.root / "lab", "past", "list", "--json"], ["past", "nothing"]):
        env = {"CC_LAB_HOME": ""} if "--lab" in words else {}
        code, out, err = world.run(*words, program="cc-lab", prices=False, env=env, cwd=other)
        print([str(word)[-12:] for word in words], code, out[:60].strip(), json.loads(out)["cost_usd"] if out.startswith("{") else "", err.strip()[:100])


def nothing_there():
    title("a computer without sessions")
    world = World()
    (world.projects).rmdir()
    print(world.run("list"))
    print(world.run("cost", "--by", "day"))


def other_launchers():
    title("an agent that another tool launched, and nobody says its parent")
    world = World()
    world.session("S", [person(0), uses(5 * S, "m1", "Skill", "ts"), result(40 * S, "ts"), says(50 * S, "m2")])
    world.agent("S", "a0", about("ts"), [task(5 * S), says(39 * S, "a1")])
    print(path_of(world.json("show", "S")[0]))
    world = World()
    world.session("S", [person(0), uses(5 * S, "m1", "Agent", "ta"), result(40 * S, "ta"), says(50 * S, "m2")])
    world.agent("S", "a0", about("ta"), [task(5 * S), uses(6 * S, "a1", "Agent", "tb"), result(30 * S, "tb"), says(39 * S, "a2")])
    deep = about("tb")
    deep.update(spawnDepth=2)
    world.agent("S", "b0", deep, [task(6 * S), says(29 * S, "b1")])
    show = world.json("show", "S")[0]
    print([(one["agent"], one["parent"]) for one in show["by_agent"]], path_of(show))


def a_notice_for_an_agent():
    title("an agent gets the notice that its own has ended")
    world = World()
    world.session("S", [person(0), uses(5 * S, "m1", "Agent", "ta"), result(6 * S, "ta"), says(7 * S, "m2"), notice(60 * S), says(61 * S, "m3")])
    world.agent("S", "a0", about("ta"), [
        task(5 * S), uses(8 * S, "a1", "Agent", "tb"), result(9 * S, "tb"), says(10 * S, "a2"), {**notice(50 * S), "isSidechain": True}, says(60 * S, "a3"),
    ])
    deep = about("tb")
    deep.update(spawnDepth=2, parentAgentId="a0")
    world.agent("S", "b0", deep, [task(8 * S), says(50 * S, "b1")])
    show = world.json("show", "S")[0]
    print([(one["agent"], one["stretches"], one["working_ms"]) for one in show["by_agent"]], path_of(show))


if __name__ == "__main__":
    for scene in (behind_and_in_front, a_little_later, before_any_message, in_no_time, only_agents, twice, another_day, long_lines,
                  who_has_enough, the_door, nothing_there, other_launchers, a_notice_for_an_agent):
        try:
            scene()
        except Exception as problem:
            print(f"!! {scene.__name__}: {type(problem).__name__}: {problem}")
