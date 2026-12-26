import json, os, pathlib, re, subprocess, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

def fresh():
    return World(tempfile.mkdtemp(prefix="w"))

def title(text):
    print(f"\n#### {text}")

S = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"

def born_as_fork(s, calls, mine):
    """The first message of a fork that the tool launched: the results of the calls of its parent, and then what it has to do."""
    blocks = [{"type": "tool_result", "tool_use_id": c, "content": [{"type": "text", "text": "Fork started" if c == mine else "not yours"}]} for c in calls]
    return line("user", s, isSidechain=True, message={"role": "user", "content": blocks + [{"type": "text", "text": "<fork-boilerplate>\nyou are a fork\n</fork-boilerplate>\n\nYour directive: look"}]})

def copy_of(one):
    """The answer of the parent, which goes first in the file of the fork, with another name for the line and the same for the answer."""
    N[0] += 1
    return {**one, "uuid": f"u{N[0]}", "isSidechain": True}

def table(one):
    print("  agents ", [(a["agent"], a["name"], a["parent"], "stretches", a["stretches"], "worked", a["working_ms"], "waited", a["path_ms"], "requests", a["requests"], "untimed", a.get("untimed_requests"), "tools", a["tools"]) for a in one["by_agent"]])
    print("  tools  ", [(t["tool"], t["calls"], "never ended", t["unfinished"], t["total_ms"]) for t in one["by_tool"]])
    print("  whole  ", {k: one[k] for k in ("elapsed_ms", "working_ms", "waiting_ms", "requests")}, "|", path(one))

for name, answered in (("in front", 60), ("behind", 10.1)):
    title(f"FK a fork that the tool launches, {name}: it works from 10 to 60")
    w = fresh()
    ask = uses(10, "m1", "ta", "Agent")
    main = [person(0), ask, result(answered, "ta"), says(answered + 5, "m2")] + ([] if answered == 60 else [notice(60), says(65, "m3")])
    w.session(S, main)
    w.agent(S, "f1", [{"type": "fork-context-ref", "agentId": "f1", "parentSessionId": S, "parentLastUuid": main[0]["uuid"], "contextLength": 1}, copy_of(ask), born_as_fork(10.05, ["ta"], "ta"), uses(20, "f1a", "q1"), result(25, "q1"), says(60, "f1b")], about("fork", "goes on", "ta", isFork=True))
    table(w.json("show", S)[0])
    code, out, err = w.run("show", S)
    print(out[out.index("Agents: when"):out.index("Agents: what they cost")])
    print("  expected: f1 with one stretch of 50 s and 2 requests, Agent once, Bash once, and the end waited for it 50 s in front, or 44.9 s behind")

title("FK2 three forks at once, asked in one answer")
w = fresh()
ask = answer(10, "m1", use("ta", "Agent"), use("tb", "Agent"), use("tc", "Agent"))
w.session(S, [person(0), ask, result(10.1, "ta"), result(10.1, "tb"), result(10.1, "tc"), says(12, "m2"), notice(40), says(41, "m3"), notice(50), says(51, "m4"), notice(60), says(65, "m5")])
for i, c in enumerate("abc"):
    w.agent(S, f"f{c}", [copy_of(ask), born_as_fork(10.05, ["ta", "tb", "tc"], f"t{c}"), uses(20, f"f{c}1", f"q{c}"), result(25, f"q{c}"), says(40 + 10 * i, f"f{c}2")], about("fork", f"part {c}", f"t{c}", isFork=True))
one = w.json("show", S)[0]; table(one); print("  at once", one["at_once"])
print("  expected: Agent 3 times, Bash 3 times, the session at work all the time")

title("FN a fork that another agent launches: its file begins with a copy of the lines of that agent")
w = fresh()
w.session(S, [person(0), uses(10, "m1", "ta", "Agent"), result(200, "ta"), says(205, "m2")])
ask = uses(100, "a3", "tf", "Agent")
of_a = [task(10), uses(20, "a1", "q1"), result(40, "q1"), says(60, "a2"), ask]
w.agent(S, "b1", of_a + [result(180, "tf"), says(200, "a4")], about("general-purpose", "the parent", "ta"))
w.agent(S, "a9", [{**l, "agentId": "a9"} for l in of_a[:-1]] + [copy_of(ask), born_as_fork(100.05, ["tf"], "tf"), uses(120, "f1", "q2"), result(130, "q2"), says(180, "f2")], about("fork", "goes on", "tf", parentAgentId="b1", spawnDepth=2, isFork=True))
table(w.json("show", S)[0])
print("  expected: b1 has 4 requests and 190 s, a9 has 2 and 80 s; Bash twice, 30 s; Agent twice")
print("  cost by agent", [(o["key"], o["requests"]) for o in w.json("cost", "--by", "agent")], "expected general-purpose 4, fork 2, main 2")

title("PL a plan that somebody accepts, and that begins a session: its first line says no promptSource")
w = fresh()
w.session(S, [line("user", 0, origin={"kind": "auto-continuation"}, turnOrigin="auto_continuation", planContent="x", message={"role": "user", "content": "Implement the following plan:\n\nx"}), uses(5, "m1", "q1"), result(9, "q1"), says(20, "m2")])
print(w.run("list")[1])

title("GR one behind and one in front, asked at once, whose answers are written together when the one in front ends")
w = fresh()
w.session(S, [person(0), answer(10, "m1", use("tx", "Agent"), use("tb", "Agent")), result(70, "tb"), result(70.001, "tx"), says(75, "m3"), notice(300), says(310, "m4")])
w.agent(S, "x1", [task(10), says(300, "x1a")], about("general-purpose", "behind", "tx"))
w.agent(S, "b2", [task(10), says(69.9, "b2a")], about("Explore", "in front", "tb"))
print("  ", path(w.json("show", S)[0]), "| nobody can know which one it was from these files alone")

title("WT an agent in front, inside of which one works behind; the first one says nothing more and answers when that one ends")
w = fresh()
w.session(S, [person(0), uses(10, "m1", "ta", "Agent"), result(95, "ta"), says(100, "m2")])
w.agent(S, "a1", [task(10), uses(20, "a1a", "tc", "Agent"), result(20.1, "tc"), says(70, "a1b")], about("general-purpose", "A", "ta"))
w.agent(S, "c1", [task(20), says(94.9, "c1a")], about("Explore", "C", "tc", parentAgentId="a1", spawnDepth=2))
print("  ", path(w.json("show", S)[0]), "| the main one waits for A until 95, and A for C from 70 on")

title("WA the same, and the notice of C makes A say something before it answers")
w = fresh()
w.session(S, [person(0), uses(10, "m1", "ta", "Agent"), result(100, "ta"), says(105, "m2")])
w.agent(S, "a1", [task(10), uses(20, "a1a", "tc", "Agent"), result(20.1, "tc"), says(70, "a1b"), {**notice(95), "isSidechain": True}, says(100, "a1c")], about("general-purpose", "A", "ta"))
w.agent(S, "c1", [task(20), says(94.9, "c1a")], about("Explore", "C", "tc", parentAgentId="a1", spawnDepth=2))
print("  ", path(w.json("show", S)[0]), "expected main 0+10 | a1 10+60 | c1 70+24.9 | a1 95+5 | main 100+5")

title("QK short ones: in front for 8 s, behind for 8 s, and one that is born 30 s after its call")
w = fresh()
w.session(S, [person(0), uses(10, "m1", "ta", "Agent"), result(18, "ta"), uses(20, "m2", "tb", "Agent"), result(20.02, "tb"), says(22, "m3"), notice(28), uses(30, "m4", "tc", "Agent"), result(70, "tc"), says(72, "m5")])
w.agent(S, "a1", [task(10), says(18, "a1a")], about("Explore", "A", "ta"))
w.agent(S, "b1", [task(20), says(28, "b1a")], about("Explore", "B", "tb"))
w.agent(S, "c1", [task(60), says(70, "c1a")], about("Explore", "C", "tc"))
print("  ", path(w.json("show", S)[0]), "expected main 0+10 | a1 10+8 | main 18+4 | b1 22+6 | main 28+.. (from the notice) | c1 60+10 | main 70+2")

title("UP the page of a session without times")
w = fresh()
w.session(S, [line("user", 0, message={"role": "user", "content": "go"}), says(60, "m1"), says(120, "m2")])
code, out, err = w.run("page", S, "--out", "/tmp/untimed.html")
text = pathlib.Path("/tmp/untimed.html").read_text()
print(code, out.strip(), err.strip(), "| sections:", re.findall(r"<h2>(.*?)</h2>", text), "| zeros of time:", text.count("0 ms"))
