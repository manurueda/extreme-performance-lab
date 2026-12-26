"""Not for the repository. The other ways in which the files of forks and of internal agents have been seen, with invented sessions."""

import json

from ask import World, answered, line, person, show, title, uses, wrote

CONTEXT = {"type": "fork-context-ref", "agentId": "af1"}
meta = lambda ms, text="said": line("user", ms, {"content": text}, isMeta=True)
words = lambda ms: line("user", ms, {"content": [{"type": "text", "text": "said"}]})
notice = lambda ms: line("user", ms, {"content": "said"}, promptSource="system", origin={"kind": "task-notification"})
born = lambda ms, *ids: line("user", ms, {"content": [{"type": "tool_result", "tool_use_id": id, "content": "said"} for id in ids] + [{"type": "text", "text": "said"}]})
about = {"agentType": "fork", "toolUseId": "t1", "isFork": True, "description": "Look for the slow test"}


def told(world, session="aaaa"):
    [one] = world.json("show", session)
    print({name: one[name] for name in ("elapsed_ms", "working_ms", "waiting_ms", "agents", "rounds", "requests", "cost_usd", "untimed_requests", "unread_files")}, "at once:", one["at_once"]["most"], one["at_once"]["ms"])
    for row in one["by_agent"]:
        print("  ", row["agent"], row["name"], "of", row["parent"], {name: row[name] for name in ("stretches", "started", "ended", "working_ms", "requests", "tools")})
    print("   path:", [(step["agent"], step["ms"]) for step in one["path"]], "| stderr:", world.ask("show", session).stderr.strip())
    page = world.ask("page", session, "--out", "page.html")
    if page.returncode:
        print("   the page:", page.returncode, page.stderr.strip())
    return one


# The main one: three rounds of an hour in all, and a compaction in the middle of the third one.
first = [person(0), wrote(600_000, "m1", [uses("b1", "Bash")]), answered(900_000, "b1"), wrote(1_200_000, "m2"),
         person(1_800_000), wrote(2_400_000, "m3", [uses("b2", "Bash")]), answered(3_000_000, "b2"), wrote(3_600_000, "m4"),
         person(4_000_000), wrote(4_200_000, "m5", [uses("b3", "Bash")]), answered(4_500_000, "b3")]
later = [line("user", 4_541_000, {"content": "said"}, isCompactSummary=True), wrote(4_600_000, "m6")]

title("nobody else: how it is without any copy")
world = World("alone")
world.session("aaaa", first + later)
told(world)

for name, prompt in (("a list", words(4_500_500)), ("a text", line("user", 4_500_500, {"content": "said"})), ("a text with isMeta", meta(4_500_500))):
    title(f"a compaction whose file is a copy of all that the main one did, what it has to do and its answer: {name}. It worked 39.5 s")
    world = World("compact-" + name.replace(" ", "-"))
    world.session("aaaa", first + later)
    world.agent("aaaa", "acompact-0123456789abcdef", [*first, prompt, wrote(4_540_000, "k1", output_tokens=5000)])
    told(world)

title("three compactions like that one, by the terminal")
world = World("compact-3")
world.session("aaaa", first + later)
for n in range(3):
    world.agent("aaaa", f"acompact-{n}", [*first, words(4_500_500 + n), wrote(4_540_000 + n, f"k{n}")])
told(world)
show(world.ask("show", "aaaa"), 60)

title("the compaction of another agent, whose file is a copy of its lines")
world = World("compact-other")
world.session("aaaa", [person(0), wrote(1000, "m1", [uses("t1", "Agent")]), answered(900_000, "t1"), wrote(901_000, "m2")])
mine = [person(1050), *(wrote(1000 + n * 60_000, f"o{n}") for n in range(1, 11))]
world.agent("aaaa", "b7", [*mine, wrote(890_000, "o11")], {"agentType": "Explore", "toolUseId": "t1", "description": "read the tests"})
world.agent("aaaa", "acompact-9", [*mine, words(610_000), wrote(640_000, "k1")])
told(world)

for name, text in (("a text", line("user", 100_050, {"content": "said"})), ("a list", words(100_050))):
    title(f"a fork of the person: a pointer, {name}, and its own work, with nobody who launched it. It worked 60 s")
    world = World("subtask-" + name.replace(" ", "-"))
    world.session("aaaa", [person(0), wrote(50_000, "m1"), person(200_000), wrote(210_000, "m2")])
    world.agent("aaaa", "af1", [CONTEXT, text, wrote(120_000, "k1", [uses("r1", "Read")]), answered(130_000, "r1"), wrote(160_050, "k2")],
                {"agentType": "fork", "isFork": True, "description": "Look for the slow test"})
    told(world)

title("a fork launched next to another tool: one line for each block, and both results in the line of its message. It worked 60 s")
world = World("both")
both = [wrote(10_000, "m1", [uses("t1", "Agent")]), wrote(10_001, "m1", [uses("t2", "Bash")])]
world.session("aaaa", [person(0), *both, answered(10_100, "t1"), answered(12_000, "t2"), wrote(13_000, "m2"), notice(80_000), wrote(90_000, "m3")])
world.agent("aaaa", "af1", [CONTEXT, *both, born(10_050, "t1", "t2"), wrote(30_000, "k1"), wrote(70_050, "k2")], about)
told(world)

title("a fork that has only the copied call: nothing of it is known yet")
world = World("early")
world.session("aaaa", [person(0), wrote(10_000, "m1", [uses("t1", "Agent")]), answered(10_300, "t1"), wrote(12_000, "m2")])
world.agent("aaaa", "af1", [CONTEXT, wrote(10_000, "m1", [uses("t1", "Agent")])], about)
told(world)

title("a fork, and what somebody else told it later. It worked 20 s and 30 s")
world = World("again")
world.session("aaaa", [person(0), wrote(10_000, "m1", [uses("t1", "Agent")]), answered(10_300, "t1"), wrote(12_000, "m2"), person(90_000),
                       wrote(100_000, "m3", [uses("t9", "SendMessage")]), answered(100_100, "t9"), wrote(101_000, "m4")])
world.agent("aaaa", "af1", [CONTEXT, wrote(10_000, "m1", [uses("t1", "Agent")]), born(10_050, "t1"), wrote(30_050, "k1"), meta(100_050), wrote(130_050, "k2")], about)
told(world)

title("a fork launched by an agent that was launched by the main one. They worked 100 s and 50 s")
world = World("nested")
world.session("aaaa", [person(0), wrote(1000, "m1", [uses("t0", "Agent")]), answered(110_000, "t0"), wrote(111_000, "m2")])
call = wrote(20_000, "o1", [uses("t1", "Agent")])
world.agent("aaaa", "b1", [person(1050), call, answered(80_000, "t1"), wrote(101_050, "o2")], {"agentType": "Explore", "toolUseId": "t0"})
world.agent("aaaa", "af1", [CONTEXT, call, born(20_050, "t1"), wrote(70_050, "k1")], {**about, "parentAgentId": "b1"})
told(world)

title("a workflow whose call is answered when it ends: the main one waited 300 s")
world = World("sync")
world.session("aaaa", [person(0), wrote(10_000, "m1", [uses("t1", "Workflow")]), answered(310_000, "t1"), wrote(312_000, "m2")])
top = world.folder / "aaaa/subagents/workflows/wf_1"
top.mkdir(parents=True)


def member(folder, id, lines, **more):
    (folder / f"agent-{id}.jsonl").write_text("".join(json.dumps(one) + "\n" for one in lines))
    (folder / f"agent-{id}.meta.json").write_text(json.dumps({"agentType": "workflow-subagent", **more}))


member(top, "a1", [words(10_500), wrote(200_000, "k1")])
member(top, "a2", [words(200_500), wrote(309_000, "k2")])
told(world)

title("the same workflow in two folders: the second one goes on with an agent, and has another one")
world = World("resumed")
world.session("aaaa", [person(0), wrote(10_000, "m1", [uses("t1", "Workflow")]), answered(10_100, "t1"), wrote(12_000, "m2"), person(400_000),
                       wrote(401_000, "m3", [uses("t2", "Workflow")]), answered(401_100, "t2"), wrote(402_000, "m4")])
for run, more in (("wf_1", []), ("wf_2", [meta(401_500), wrote(500_000, "k2")])):
    top = world.folder / f"aaaa/subagents/workflows/{run}"
    top.mkdir(parents=True)
    member(top, "a1", [words(10_500), wrote(200_000, "k1"), *more])
member(top, "a2", [words(401_200), wrote(450_000, "k3")])
told(world)

title("a folder of a workflow that is a link, and a file that is one")
world = World("links")
world.session("aaaa", [person(0), wrote(10_000, "m1", [uses("t1", "Workflow")]), answered(10_100, "t1"), wrote(12_000, "m2")])
real = world.home / "elsewhere"
real.mkdir()
member(real, "a1", [words(10_500), wrote(200_000, "k1")])
(world.folder / "aaaa/subagents/workflows").mkdir(parents=True)
(world.folder / "aaaa/subagents/workflows/wf_1").symlink_to(real)
(world.folder / "aaaa/subagents/agent-a2.jsonl").symlink_to(real / "agent-a1.jsonl")
told(world)
