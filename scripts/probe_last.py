import json, os, pathlib, re, subprocess, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

def fresh():
    return World(tempfile.mkdtemp(prefix="w"))

def title(text):
    print(f"\n#### {text}")

S = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"
S2 = "77ab0000-bbbb-4bbb-8bbb-0000000000e2"
S3 = "88ab0000-cccc-4ccc-8ccc-0000000000e3"
day = 86400

title("T1 the day of 25 hours of Madrid, 2026-10-25, with a request in each hour from the midnight there on")
w = fresh()
begin = -37 * day - 12 * 3600   # 2026-10-24T22:00Z, which is midnight in Madrid
lines = []
for h in range(0, 27):
    lines += [person(begin + h * 3600 + 60), says(begin + h * 3600 + 70, f"h{h}")]
w.session(S, lines)
print([(o["key"], o["requests"]) for o in w.json("cost", "--by", "day", tz="Europe/Madrid")], "expected 25 and 2")
print([(o["key"], o["requests"]) for o in w.json("cost", "--by", "day", "--since", "2026-10-25", "--until", "2026-10-25", tz="Europe/Madrid")], "expected 25")

title("B1 are the numbers of a large file right, or is it only fast")
from probe_write import write
w = fresh()
f = w.projects / f"-home-ana-shop/{S}.jsonl"
size, n = write(f, 60_000_000, "a", 0, big=3)
text = f.read_text().splitlines()
one = w.json("show", S)[0]
print("requests", one["requests"], "expected", n + 1, "tools", sum(t["calls"] for t in one["by_tool"]), "expected", n, "broken", one["broken_lines"], "lines", len(text), "rounds", one["rounds"], "output", one["tokens"]["output"], "expected", 400 * n + 1)

title("Z2 a stretch that begins and ends in the same moment, alone in its session: the page")
w = fresh()
w.session(S, [person(0), says(0, "m1")])
print(w.run("page", S, "--out", str(w.root / "p.html"))[0], "NaN in the page:", "NaN" in (w.root / "p.html").read_text(), re.findall(r'd="[^"]*NaN[^"]*"', (w.root / "p.html").read_text()))

title("K1 broken lines: who says them")
w = fresh()
w.raw(f"-home-ana-shop/{S}.jsonl", json.dumps(person(0)) + "\n{broken\n{broken\n" + json.dumps(says(5, "m1")) + "\n")
for words in (["list"], ["show", S], ["cost", "--by", "day"], ["compare", S, S]):
    code, out, err = w.run(*words)
    print(words[0], "says it:", "broken" in out + err)

title("F1 the beginning of a name that only one session has, and that session is in two folders")
w = fresh()
w.session(S, [person(0), says(10, "m1")])
w.session(S, [person(0), says(10, "m1"), person(20), says(30, "m2")], project="-home-ana-tea")
print(w.run("show", "5f3c")[2])
print(w.run("list")[1])

title("X1 names with what a terminal, a table or a page would obey")
w = fresh()
bad = "\u001b[31mred\u001b[0m\nnew <script>alert(1)</script> \u202eabc | x"
w.session(S, [{**l, "cwd": "/home/ana/sh\u001b[31mop"} for l in [person(0), uses(10, "m1", "ta", "Agent"), result(60, "ta"), says(70, "m2")]])
w.agent(S, "aaa1", [task(10), says(60, "a1")], about("Explore", bad, "ta"))
code, out, err = w.run("show", S)
print([l for l in out.splitlines() if "red" in l], "\\x1b" if "\x1b" in out else "no escapes")
w.run("page", S, "--out", str(w.root / "p.html"))
print("<script>" in (w.root / "p.html").read_text())

title("P10 an agent and a command at once: the agent ends at 40, the command at 60, and the other way round")
for ends in ((40, 60), (60, 40)):
    w = fresh()
    a, b = ends
    first, second = sorted([(a, "ta"), (b, "tb")])
    w.session(S, [person(0), answer(10, "m1", use("ta", "Agent"), use("tb", "Bash")), result(*first), result(*second), says(70, "m2")])
    w.agent(S, "aaa1", [task(10), says(a, "a1")], about("Explore", "A", "ta"))
    print(ends, path(w.json("show", S)[0]))

title("P11 what is most usual: two behind, and then one in front that ends before them")
w = fresh()
w.session(S, [person(0), uses(5, "m1", "tx", "Agent"), result(5.1, "tx"), uses(7, "m2", "ty", "Agent"), result(7.1, "ty"),
              uses(10, "m3", "tb", "Agent"), result(250, "tb"), says(260, "m4"), notice(300), says(305, "m5"), notice(400), says(410, "m6")])
w.agent(S, "xxx1", [task(5), says(300, "x1")], about("Explore", "behind one", "tx"))
w.agent(S, "yyy2", [task(7), says(400, "y1")], about("Explore", "behind two", "ty"))
w.agent(S, "bbb3", [task(10), says(250, "b1")], about("Explore", "in front", "tb"))
one = w.json("show", S)[0]
print("path    ", path(one))
print("expected main 0+10 | bbb3 10+240 | main 250+10 | yyy2 260+40 | main 300+5 | yyy2 305+95 | main 400+10")
print(w.run("show", S)[1].split("Who the end waited for")[1])

title("Q1 the same question to a session of another person of the lab: a folder without `projects`, and an empty one")
w = fresh()
print(w.run("list", "--from", str(w.root / "lab")))
print(w.run("list", "--from", str(w.root / "home/.claude")))
print(w.run("show", "x", "--from", str(w.root / "home/.claude")))
