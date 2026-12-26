import json, pathlib, subprocess, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

def fresh():
    return World(tempfile.mkdtemp(prefix="w"))

def title(text):
    print(f"\n#### {text}")

S = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"
S2 = "77ab0000-bbbb-4bbb-8bbb-0000000000e2"
day = 86400

title("P7 an agent in front that somebody sends behind after two minutes (the tool answers at 130, the agent ends at 300)")
w = fresh()
w.session(S, [person(0), uses(10, "m1", "ta", "Agent"), result(130, "ta"), says(135, "m2"), notice(300), says(310, "m3")])
w.agent(S, "aaa1", [task(10), says(300, "a1")], about("Explore", "A", "ta"))
print("path      ", path(w.json("show", S)[0]))
print("expected   main 0+10 | aaa1 10+120 | main 130+5 | aaa1 135+165 | main 300+10")

title("P8 somebody presses Escape at 60: the tool answers with a mistake, and the last line of the agent is 5 ms later")
w = fresh()
stopped = line("user", 60.001, message={"role": "user", "content": [{"type": "text", "text": "[Request interrupted by user for tool use]"}]})
w.session(S, [person(0), uses(10, "m1", "ta", "Agent"), result(60, "ta", bad=True), stopped, person(100), says(110, "m2")])
w.agent(S, "aaa1", [task(10), uses(20, "a1", "q1"), result(60.005, "q1", bad=True)], about("Explore", "A", "ta"))
print("path      ", path(w.json("show", S)[0]))
print("expected   main 0+10 | aaa1 10+50 | main 100+10")

title("P9 four in front at once, and one of them has left something behind that never ends")
w = fresh()
w.session(S, [person(0)] + [answer(10, "m1", use(f"t{i}", "Agent")) for i in range(4)] + [result(100 + i * 100, f"t{i}") for i in range(4)] + [says(410, "m2")])
for i in range(4):
    lines = [task(10)]
    if i == 0:
        lines += [uses(20, "z1", "tz", "Agent"), result(21, "tz")]
    w.agent(S, f"a{i}", lines + [says(100 + i * 100, f"a{i}x")], about("Explore", f"n{i}", f"t{i}"))
w.agent(S, "bbbb", [task(20), says(5000, "b1")], about("Explore", "watch", "tz", parentAgentId="a0", spawnDepth=2))
one = w.json("show", S)[0]
print("path      ", path(one))
print("waited    ", {a["name"] or "main": a["path_ms"] for a in one["by_agent"]})
print("expected   the last one in front (a3, until 400) has 10-400")

title("N1 the files of agents in folders inside of subagents/, a session of which only the agents are left, the same session in two folders, and old agents next to the sessions")
w = fresh()
w.session(S, [person(0), says(10, "m1")])
w.raw(f"-home-ana-shop/{S}/subagents/workflows/one/agent-aaa1.jsonl", "".join(json.dumps(l) + "\n" for l in [task(1), says(9, "a1")]))
w.raw(f"-home-ana-shop/{S2}/subagents/agent-bbb1.jsonl", "".join(json.dumps(l) + "\n" for l in [task(1), says(9, "b1")]))
w.raw("-home-ana-shop/agent-ccc1.jsonl", "".join(json.dumps(l) + "\n" for l in [task(1), says(9, "c1")]))
w.session(S, [person(0), says(10, "m1"), says(20, "m9")], project="-home-ana-tea")
print([(o["session"][:4], o["project"], o["agents"], o["requests"]) for o in w.json("list")])
print("show", [(o["session"][:4], o["requests"]) for o in w.json("show", S)])
print("cost", [(o["key"], o["requests"]) for o in w.json("cost", "--by", "agent")])

title("T1 a day of 25 hours, and what is asked on it")
w = fresh()
base = 0
lines = []
for h in range(0, 27):
    s = -37 * day + 14 * 3600 + h * 3600   # from 2026-10-25T00:00Z on, when Madrid changes its clock
    lines += [person(s), says(s + 10, f"h{h}")]
w.session(S, lines)
print([(o["key"], o["requests"]) for o in w.json("cost", "--by", "day", tz="Europe/Madrid")])
print([(o["key"], o["requests"]) for o in w.json("cost", "--by", "day", "--since", "2026-10-25", "--until", "2026-10-25", tz="Europe/Madrid")], "expected 25 on the 25th")

title("R1 rounds: messages of the person while others work, and what adds up")
w = fresh()
w.session(S, [notice(0), says(5, "m0"), person(10), uses(12, "m1", "ta", "Agent"), result(13, "ta"), says(15, "m2"), person(50, isMeta=...), says(55, "m3"), person(60), person(61), says(70, "m4")])
w.agent(S, "aaa1", [task(12)] + [says(12 + 5 * i, f"a{i}") for i in range(1, 15)], about("Explore", "A", "ta"))
one = w.json("show", S)[0]
print("rounds", [(r["n"], clock(r["started"]), clock(r["ended"]), r["working_ms"], r["requests"]) for r in one["by_round"]], "whole", one["requests"], one["working_ms"], one["rounds"])

title("V1 a live session: the last line is there in part, and an agent has begun and said nothing")
w = fresh()
text = "".join(json.dumps(l) + "\n" for l in [person(0), uses(10, "m1", "ta", "Agent")]) + json.dumps(says(20, "m2"))[:150]
w.raw(f"-home-ana-shop/{S}.jsonl", text)
w.agent(S, "aaa1", [task(10)], about("Explore", "A", "ta"))
one = w.json("show", S)[0]
print({k: one[k] for k in ("broken_lines", "requests", "working_ms", "elapsed_ms", "agents")}, one["by_agent"][1]["started"], one["by_agent"][1]["stretches"], one["by_tool"], one["at_once"], path(one))

title("Z1 a secret in each text of each line: which ones get out")
import re
w = fresh()
n = [0]
def mark(value, at=""):
    if isinstance(value, dict): return {k: mark(v, f"{at}.{k}") for k, v in value.items()}
    if isinstance(value, list): return [mark(v, at) for v in value]
    if isinstance(value, str) and not at.endswith((".type", ".timestamp", ".promptSource", ".origin.kind")): return "secret" + re.sub(r"\W", "_", at)
    return value
lines = [person(0), uses(5, "m1", "t1", "Bash"), result(9, "t1"), says(12, "m2")]
marked = [mark(l) for l in lines]
marked[2]["message"]["content"][0]["tool_use_id"] = marked[1]["message"]["content"][0]["id"]
w.session(S, marked)
kid = [mark(l) for l in [task(5), uses(6, "a1", "t2", "Read"), says(8, "a2")]]
w.agent(S, "aaa1", kid, mark({"agentType": "x", "description": "x", "toolUseId": "x", "spawnDepth": 2, "parentAgentId": "x", "model": "x", "effort": "x", "name": "x", "prompt": "x", "worktreePath": "x"}))
for more in ([], ["--no-names"]):
    out = ""
    for words in (["list"], ["show", S], ["cost", "--by", "project"], ["cost", "--by", "model"], ["cost", "--by", "agent"], ["cost", "--by", "day"], ["compare", S, S], ["page", S, "--out", str(w.root / "p.html")]):
        for j in ([], ["--json"]):
            code, o, e = w.run(*words, *more, *j); out += o + e
    out += (w.root / "p.html").read_text()
    print(more, sorted(set(re.findall(r"secret\w*", out))))

title("H1 what --help says")
print(w.run("--help", prices=False)[1])
print(w.run("list", "--help", prices=False)[1])
