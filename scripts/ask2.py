"""Not for the repository. More questions of a reviewer to the program, with invented sessions."""

import json

from ask import World, answered, person, show, title, uses, wrote

title("words of every day in what an agent is called")
world = World("words")
world.session("aaaa", [person(0), wrote(1000, "m1", [uses(f"t{n}", "Agent") for n in range(5)]), answered(9000, *(f"t{n}" for n in range(5))), wrote(9500, "m2")])
for n, said in enumerate(["Write basic documentation", "Add basic validation tests", "Count tokens: per-model totals", "Look for the slow test", "Read /srv/clients/acme/plan.md"]):
    world.agent("aaaa", f"b{n}", [person(1050 + n), wrote(8000, f"k{n}")], {"agentType": "Explore", "description": said, "toolUseId": f"t{n}"})
print([one["name"] for one in world.json("show", "aaaa")[0]["by_agent"]])

title("an agent whose file has another kind of name, and one that is a skill in an agent")
world = World("team")
world.session("aaaa", [person(0), wrote(1000, "m1", [uses("t1", "Agent")]), answered(9000, "t1"), wrote(9500, "m2")])
world.agent("aaaa", "ana@team", [person(1050), wrote(8000, "k1")], {"agentType": "Explore", "description": "Read the tests", "toolUseId": "t1"})
[row] = world.json("list")
print(row["agents"], row["requests"], row["unread_files"], repr(world.ask("list").stderr))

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
