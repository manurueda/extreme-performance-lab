"""Not for the repository. More questions of a reviewer to the program, with invented sessions."""

import sys

from ask import World, answered, person, show, title, uses, wrote

if "centuries" not in sys.argv:
    title("an agent in a folder inside of subagents")
    world = World("inside")
    world.session("aaaa", [person(0), wrote(1000, "m1", [uses("t1", "Agent")]), answered(9000, "t1"), wrote(9500, "m2")])
    world.agent("aaaa", "b1", [person(1050), wrote(8000, "k1")], {"agentType": "Explore", "description": "Read the tests", "toolUseId": "t1"})
    top = world.folder / "aaaa/subagents"
    (top / "deep/one").mkdir(parents=True)
    for one in list(top.glob("agent-b1.*")):
        one.rename(top / "deep/one" / one.name)
    [row] = world.json("list")
    print(row["agents"], row["requests"], row["unread_files"], repr(world.ask("list").stderr))

    title("a main one that works for three hours, and an agent that begins with a copy of all of it")
    world = World("copy")
    main = [person(0)] + [wrote(minute * 60_000, f"m{minute}") for minute in range(1, 181)]
    world.session("aaaa", [*main, wrote(181 * 60_000 + 30_000, "m181")])
    world.agent("aaaa", "acompact-1", [*main, person(180 * 60_000 + 1000), wrote(181 * 60_000, "k1")])
    [shown] = world.json("show", "aaaa")
    print([(one["agent"], one["started"], one["working_ms"], one["requests"]) for one in shown["by_agent"]], shown["at_once"], shown["working_ms"])
    show(world.ask("show", "aaaa"), 40)

    title("a project that cannot be looked at, and requests that come before any message")
    world = World("unseen")
    world.session("aaaa", [wrote(0, "m0"), person(1000), wrote(2000, "m1")])
    (world.home / ".claude/projects/-home-ana-other").symlink_to("/nowhere")
    for command in (["list"], ["cost"], ["show", "aaaa"], ["show", "zz"]):
        show(world.ask(*command), 3)

title("22 tools that took centuries: a sum that does not fit in a number")
world = World("centuries")
calls = [(f"t{tool}-{n}", f"tool{tool}") for tool in range(22) for n in range(8000)]
first, last = "-009999-01-02T01:59:59Z", "9999-12-30T21:59:59.999Z"
use = {"type": "assistant", "timestamp": first, "message": {"content": [{"type": "tool_use", "id": id, "name": name} for id, name in calls]}}
end = {"type": "user", "timestamp": last, "message": {"content": [{"type": "tool_result", "tool_use_id": id} for id, _ in calls]}}
start = {"type": "user", "timestamp": first, "promptSource": "typed", "message": {"content": "said"}}
world.session("aaaa", [start, use, end])
done = world.ask("show", "aaaa")
print(done.returncode, done.stderr, [one for one in done.stdout.splitlines() if "more" in one or "tool0 " in one])
print([one["total_ms"] for one in world.json("show", "aaaa")[0]["by_tool"]][:3])
