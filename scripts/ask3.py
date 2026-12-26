"""Not for the repository. Forks, workflows and pictures as public documents tell that they are written, with invented sessions."""

import json

from ask import World, answered, line, person, show, title, uses, wrote

notice = lambda ms: line("user", ms, {"content": "said"}, promptSource="system", origin={"kind": "task-notification"})
picture = lambda ms: line("user", ms, {"content": [{"type": "image", "source": {"type": "base64", "data": "said"}}]}, isMeta=True)
about = {"agentType": "fork", "toolUseId": "t1", "isFork": True, "description": "Look for the slow test"}


def told(world):
    [one] = world.json("show", "aaaa")
    print({name: one[name] for name in ("elapsed_ms", "working_ms", "waiting_ms", "agents", "requests", "cost_usd", "untimed_requests", "unread_files")})
    print([(row["agent"], row["type"], row["stretches"], row["working_ms"], row["requests"]) for row in one["by_agent"]], one["at_once"]["ms"])
    print("path:", [(step["agent"], step["ms"]) for step in one["path"]], "| stderr:", world.ask("show", "aaaa").stderr.strip())


main = [person(0), wrote(10_000, "m1", [uses("t1", "Agent")]), answered(10_300, "t1"), wrote(12_000, "m2"), notice(301_000), wrote(310_000, "m3")]


def fork(first, sees=False):
    begun = [{"type": "fork-context-ref", "agentId": "af1"}, wrote(10_000, "m1", [uses("t1", "Agent")]), first,
             wrote(20_000, "k1", [uses("r1", "Read")]), answered(60_000, "r1")]
    return begun + ([picture(59_999)] if sees else []) + [wrote(300_000, "k2")]


title("a fork that works for 290 s while the main one has nothing to do")
world = World("fork")
world.session("aaaa", main)
both = line("user", 10_290, {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "said"}, {"type": "text", "text": "said"}]})
world.agent("aaaa", "af1", fork(both), about)
told(world)
show(world.ask("list"), 5)

title("the same one, that reads a picture on its way")
world = World("picture")
world.session("aaaa", main)
world.agent("aaaa", "af1", fork(both, sees=True), about)
told(world)

title("what it would say if its first line were only a text")
world = World("text")
world.session("aaaa", main)
world.agent("aaaa", "af1", fork(line("user", 10_290, {"content": "said"})), about)
told(world)

title("an agent that reads three pictures")
world = World("pictures")
world.session("aaaa", main)
lines = [line("user", 10_290, {"content": "said"})]
for turn in range(1, 4):
    lines += [wrote(turn * 20_000, f"k{turn}", [uses(f"r{turn}", "Read")]), answered(turn * 20_000 + 500, f"r{turn}"), picture(turn * 20_000 + 499)]
world.agent("aaaa", "b1", [*lines, wrote(300_000, "k4")], {**about, "agentType": "Explore", "isFork": False})
told(world)

title("a fork that begins with a copy of all that the main one did before")
world = World("whole")
before = [person(0), wrote(50_000, "m0"), person(100_000)]
later = [wrote(110_000, "m1", [uses("t1", "Agent")]), answered(110_300, "t1"), wrote(112_000, "m2")]
born = line("user", 110_290, {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "said"}, {"type": "text", "text": "said"}]})
world.session("aaaa", before + later)
world.agent("aaaa", "af1", [*before, later[0], born, wrote(139_000, "k1")], about)
told(world)

title("a workflow with 40 agents")
world = World("workflow")
flow = [person(0), wrote(10_000, "m1", [uses("t1", "Workflow")]), answered(10_300, "t1"), wrote(12_000, "m2"), notice(301_000), wrote(310_000, "m3")]
world.session("aaaa", flow)
top = world.folder / "aaaa/subagents/workflows/wf_1"
top.mkdir(parents=True)
(top / "journal.jsonl").write_text('{"type":"started"}\n')
for n in range(40):
    lines = [line("user", 10_400, {"content": [{"type": "text", "text": "said"}]}), wrote(300_000, f"k{n}", input_tokens=1000, output_tokens=5000)]
    (top / f"agent-a{n}.jsonl").write_text("".join(json.dumps(one) + "\n" for one in lines))
    (top / f"agent-a{n}.meta.json").write_text('{"agentType":"workflow-subagent"}')
told(world)
show(world.ask("list"), 5)
