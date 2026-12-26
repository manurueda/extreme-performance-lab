import json, pathlib, subprocess, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

def fresh():
    return World(tempfile.mkdtemp(prefix="w"))

def title(text):
    print(f"\n#### {text}")

S = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"
S2 = "77ab0000-bbbb-4bbb-8bbb-0000000000e2"

title("P1 one agent behind (X 5-200) and, meanwhile, one that the main one waits for (B 10-70)")
w = fresh()
w.session(S, [person(0), uses(5, "m1", "tx", "Agent"), result(6, "tx"), uses(10, "m2", "tb", "Agent"), result(70, "tb"), says(75, "m3"), notice(200), says(210, "m4")])
w.agent(S, "aaa1", [task(5), uses(100, "x1", "q1"), result(150, "q1"), says(200, "x2")], about("Explore", "X behind", "tx"))
w.agent(S, "bbb2", [task(10), says(70, "b1")], about("Explore", "B in front", "tb"))
print("path      ", path(w.json("show", S)[0]))
print("the wait of 10-70 is for B: main 0+10 | bbb2 10+60 | main 70+5 | aaa1 75+125 | main 200+10")

title("P1b the same, and the end does not wait for X at all: the person goes on, and X ends last")
w = fresh()
w.session(S, [person(0), uses(5, "m1", "tx", "Agent"), result(6, "tx"), uses(10, "m2", "tb", "Agent"), result(70, "tb"), says(75, "m3"), person(80), says(130, "m4")])
w.agent(S, "aaa1", [task(5), says(100, "x2")], about("Explore", "X behind", "tx"))
w.agent(S, "bbb2", [task(10), says(70, "b1")], about("Explore", "B in front", "tb"))
print("path      ", path(w.json("show", S)[0]))
print("expected   main 0+10 | bbb2 10+60 | main 70+5 | aaa1 75+5 | main 80+50")

title("P2 the main one waits for A (10-40) and B (10-70); A leaves C behind (20-100)")
w = fresh()
w.session(S, [person(0), answer(10, "m1", use("ta", "Agent")), answer(10, "m1", use("tb", "Agent")), result(40, "ta"), result(70, "tb"), says(120, "m2")])
w.agent(S, "aaa1", [task(10), uses(20, "a1", "tc", "Agent"), result(21, "tc"), says(40, "a2")], about("Explore", "A", "ta"))
w.agent(S, "bbb2", [task(10), says(70, "b1")], about("Explore", "B", "tb"))
w.agent(S, "ccc3", [task(20), says(100, "c1")], about("Explore", "C", "tc", parentAgentId="aaa1", spawnDepth=2))
print("path      ", path(w.json("show", S)[0]))
print("expected   main 0+10 | bbb2 10+60 | main 70+50")

title("P3 inside of an agent: it waits for D (20-60) while E (15-90) goes on behind it")
w = fresh()
w.session(S, [person(0), uses(10, "m1", "ta", "Agent"), result(100, "ta"), says(110, "m2")])
w.agent(S, "aaa1", [task(10), uses(15, "a1", "te", "Agent"), result(16, "te"), uses(20, "a2", "td", "Agent"), result(60, "td"), says(100, "a3")], about("Explore", "A", "ta"))
w.agent(S, "ddd4", [task(20), says(60, "d1")], about("Explore", "D", "td", parentAgentId="aaa1", spawnDepth=2))
w.agent(S, "eee5", [task(15), says(90, "e1")], about("Explore", "E", "te", parentAgentId="aaa1", spawnDepth=2))
print("path      ", path(w.json("show", S)[0]))
print("expected   main 0+10 | aaa1 10+10 | ddd4 20+40 | aaa1 60+40 | main 100+10")

title("P4 an agent whose last line is written 3 ms after the answer of the tool in the main file")
w = fresh()
w.session(S, [person(0), uses(10, "m1", "ta", "Agent"), result(70, "ta"), says(80, "m2")])
w.agent(S, "aaa1", [task(10), says(70.003, "a1")], about("Explore", "A", "ta"))
print("path      ", path(w.json("show", S)[0]))
print("expected   main 0+10 | aaa1 10+60 | main 70+10")

title("P5 an agent in front that gets more work later (SendMessage), hours after")
w = fresh()
w.session(S, [person(0), uses(10, "m1", "ta", "Agent"), result(70, "ta"), says(80, "m2"), person(1000), uses(1005, "m3", "ts", "SendMessage"), result(1006, "ts"), says(1010, "m4"), notice(1100), says(1105, "m5")])
w.agent(S, "aaa1", [task(10), says(70, "a1"), task(1006, isMeta=True), says(1100, "a2")], about("Explore", "A", "ta"))
one = w.json("show", S)[0]
print("path      ", path(one))
print("stretches ", one["by_agent"][1]["stretches"], one["by_agent"][1]["working_ms"])

title("P6 five agents launched at once in front, each of another length, and one never answers (killed)")
w = fresh()
w.session(S, [person(0)] + [answer(10, "m1", use(f"t{i}", "Agent")) for i in range(5)] + [result(20 + 10 * i, f"t{i}") for i in range(4)] + [person(100), says(110, "m2")])
for i in range(5):
    w.agent(S, f"a{i}", [task(10), says(20 + 10 * i if i < 4 else 90, f"a{i}x")], about("Explore", f"n{i}", f"t{i}"))
one = w.json("show", S)[0]
print("path      ", path(one)); print("at once   ", one["at_once"], "tools", one["by_tool"])

title("C1 a session of an older version that goes on in the new one: the first day has no messages, the second one has")
w = fresh()
day = 86400
old = [line("user", 0, message={"role": "user", "content": "go"}), says(5, "o1"), says(9, "o2")]
w.session(S, old + [person(day), says(day + 10, "n1")])
for words in (["cost", "--by", "day"], ["cost", "--by", "day", "--since", "2026-12-01", "--until", "2026-12-01"], ["cost", "--by", "day", "--until", "2026-12-01"], ["cost", "--by", "day", "--since", "2026-12-02"], ["list", "--until", "2026-12-01"], ["list"]):
    print(" ".join(words), "->", [(o.get("key") or o["started"], o["requests"], o["cost_usd"]) for o in w.json(*words)])

title("E1 half an emoji (a lone surrogate) in what a person wrote, in an answer and in the result of a tool")
w = fresh()
text = "".join(json.dumps(l) + "\n" for l in [person(0, "hello \ud83d"), says(10, "m1"), answer(20, "m2", {"type": "text", "text": "half \ud83d"}), uses(30, "m3", "t1"), line("user", 40, message={"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "x \ud83d"}]}), says(50, "m4")])
w.raw(f"-home-ana-shop/{S}.jsonl", text)
one = w.json("list")[0]
print({k: one[k] for k in ("broken_lines", "rounds", "requests", "working_ms")}, "expected 0 broken, 1 round, 4 requests, 50000 ms")
json.loads(text.splitlines()[0]); print("and python reads that line")

title("E2 the same key twice, a huge number, 200 levels")
w = fresh()
rows = [json.dumps(person(0)), json.dumps(says(10, "m1")), '{"type":"system","type":"system"}', '{"type":"system","n":1e999}', '{"type":"system","n":' + "[" * 200 + "]" * 200 + "}", '{"type":"assistant","timestamp":"%s","message":{"id":"m2","model":"claude-opus-5-6","content":[{"type":"tool_use","id":"q","name":"Bash","input":%s}],"usage":{"input_tokens":5}}}' % (at(20), "[" * 200 + "]" * 200)]
w.raw(f"-home-ana-shop/{S}.jsonl", "\n".join(rows) + "\n")
one = w.json("list")[0]
print({k: one[k] for k in ("broken_lines", "rounds", "requests", "working_ms")}, "expected 0, 1, 2, 20000")

title("E3 a file that ends in zeros, as after the power goes, and one cut in the middle of a letter")
w = fresh()
rows = json.dumps(person(0)) + "\n" + json.dumps(says(10, "m1")) + "\n"
w.raw(f"-home-ana-shop/{S}.jsonl", rows.encode() + b"\0" * 4096)
w.raw(f"-home-ana-shop/{S2}.jsonl", rows.encode() + '{"type":"user","message":{"content":"añ'.encode()[:-1])
print([(o["session"][:4], o["broken_lines"]) for o in w.json("list")], "expected 1 (or 0) and 0")

title("D1 an agent whose file begins with a copy of the lines of the main one")
w = fresh()
main = [person(0), uses(5, "m1", "t1"), result(25, "t1"), uses(30, "m2", "ta", "Agent"), result(60, "ta"), says(65, "m3")]
w.session(S, main)
copy = [{**l, "isSidechain": True, "agentId": "aaa1"} for l in main[:3]]
w.agent(S, "aaa1", copy + [task(30, isMeta=True), says(60, "a1")], about("fork", "goes on", "ta"))
one = w.json("show", S)[0]
print("tools", [(t["tool"], t["calls"], t["total_ms"]) for t in one["by_tool"]], "expected Bash 1 20000, Agent 1 30000")
print("requests", one["requests"], "agents", [(a["agent"], a["started"], a["working_ms"], a["requests"], a["tools"]) for a in one["by_agent"]])

title("L1 the session that somebody opened today goes on with one of a month ago")
w = fresh()
old = [person(0), says(10, "o1")]
w.session("aaaa-old", old)
w.session("bbbb-between", [person(20 * day), says(20 * day + 5, "b1")])
w.session("cccc-today", old + [person(30 * day), says(30 * day + 5, "c1")])
print("list          ", [(o["session"], o["started"], o["ended"]) for o in w.json("list")])
print("list --limit 1", [o["session"] for o in w.json("list", "--limit", "1")])
print("list --since 2026-12-01 --until 2026-12-01", [o["session"] for o in w.json("list", "--since", "2026-12-01", "--until", "2026-12-01")])
print("cost --by project --limit 1", [(o["sessions"], o["requests"]) for o in w.json("cost", "--by", "project", "--limit", "1")])

title("M1 a machine where nobody has used Claude Code, without anything said")
import os
code = subprocess.run(["cc-past", "list"], capture_output=True)
print("exit", code.returncode, code.stdout.decode(), code.stderr.decode())
print("in", os.path.expanduser("~/.claude"), os.path.exists(os.path.expanduser("~/.claude/projects")))

title("W1 what somebody can type wrong")
w = fresh()
w.session(S, [person(0), says(10, "m1")])
for words in ([], ["show"], ["show", "zz"], ["show", S, "--from", "/nowhere/secret"], ["list", "--since", "ayer"], ["cost"], ["page", S], ["page", S, "--out", "/nowhere/secret/x.html"], ["list", "--project", "nothing"], ["compare", S, S], ["show", S.upper()], ["list", "--limit", "-1"], ["cost", "--by", "tool"]):
    code, out, err = w.run(*words, prices=bool(words))
    print(f"$ cc-past {' '.join(words)}\n[{code}] {out.strip()[:700]}\n{err.strip()[:600]}")
