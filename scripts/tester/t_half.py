"""An agent of a workflow that somebody wakes after its run goes on in another file: what it did is half in each.

    t_half.py OLD NEW

`subagents/workflows/wf_…/agent-ID.jsonl` has the run, and `subagents/agent-ID.jsonl` what came after it. Neither is a copy
of the other: github.com/anthropics/claude-code/issues/93797 (its comment of 3 November 2026), claim PATH-017 of
github.com/wdhwg001/csift, and `locators.ts` of github.com/Crazytieguy/alignment-hive.
"""

import kit
from kit import *

OLD, NEW = (os.path.abspath(path) for path in sys.argv[1:3])
A = "aaaa1111-0000-4000-8000-000000000001"
W = "a0123456789abcdef"
ASKED = (100_000, 0, 0, 0, 0)  # $0.4


def run(many=40):
    file = File(agent=W).task(3.5)
    for n in range(many):
        file.wrote(4 + n, f"msg_w{n}", tokens=ASKED, tool=(f"w{n}", "Read")).result(4.5 + n, f"w{n}")
    return file.wrote(60, "msg_last", tokens=ASKED)


def after(start=171):
    return File(agent=W).put("user", start, isMeta=True, message={"role": "user", "content": SAID}).wrote(start + 9, "msg_c1", tokens=ASKED)


def world_of(files, wake=True):
    world = World()
    main = File().person(0).wrote(2, "msg_1", tokens=ASKED, tool=("t1", "Workflow")).result(3, "t1").wrote(3.2, "msg_2", tokens=ASKED).notice(61).wrote(63, "msg_3", tokens=ASKED)
    if wake:
        main.person(168).wrote(170, "msg_4", tokens=ASKED, tool=("t2", "SendMessage")).result(170.5, "t2").wrote(171, "msg_5", tokens=ASKED).notice(181).wrote(183, "msg_6", tokens=ASKED)
    world.session(A, main)
    for folder, file in files.items():
        world.write(os.path.join(world.project, A, "subagents", folder, f"agent-{W}.jsonl"), file.text())
        world.write(os.path.join(world.project, A, "subagents", folder, f"agent-{W}.meta.json"), json.dumps({"agentType": "workflow-subagent" if folder else "general-purpose", "description": "zqname one"}))
    return world


def said(world):
    row = world.json("show", A)[0]
    agent = next((one for one in row["by_agent"] if one["agent"] == W), {})
    return {**{k: row[k] for k in ("requests", "cost_usd", "agents", "working_ms", "waiting_ms", "unread_files")},
            "the agent": {k: agent.get(k) for k in ("type", "started", "ended", "stretches", "working_ms", "requests", "tools")},
            "cost": round(sum(group["cost_usd"] or 0 for group in world.json("cost")), 6), "stderr": world.ask("show", A)[2].strip(),
            "page": world.ask("page", A, "--out", "p.html")[2].strip()}


part("an agent of a workflow, and the same one woken when its run has ended")
flow = "workflows/wf_1a2b3c4d-5e6"
for title, files, wake in (("only its run", {flow: run()}, False), ("its run, and what came after it", {flow: run(), "": after()}, True),
                           ("two runs with the same agent, and each has its own work", {flow: run(), "workflows/wf_2": after()}, True)):
    print(f"\n  {title}")
    for name, program in (("old", OLD), ("now", NEW)):
        kit.PROGRAM = program
        print(f"    {name}  {json.dumps(said(world_of(files, wake)))}")
kit.PROGRAM = NEW
world = world_of({flow: run(), "": after()})
row = world.json("show", A)[0]
eq("its run and what came after it: the requests of the session", row["requests"], 6 + 41 + 1)
near_cost = round(48 * 0.4, 6)
eq("its cost", row["cost_usd"], near_cost)
ok("or somebody hears that a file is missing", row["requests"] == 48 or (row["unread_files"] == 1 and world.ask("show", A)[2].strip() != ""), json.dumps({k: row[k] for k in ("requests", "unread_files")}))
look("show", world.ask("show", A))
done()
