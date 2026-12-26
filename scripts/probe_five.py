import json, os, pathlib, re, subprocess, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

def title(text):
    print(f"\n#### {text}")

S = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"
S2 = "77ab0000-bbbb-4bbb-8bbb-0000000000e2"

title("OV a session of an older version, whose lines do not say who wrote each message")
w = World(tempfile.mkdtemp(prefix="w"))
old = [line("user", 0, message={"role": "user", "content": "go"})]
for i in range(1, 60):
    old += [uses(i * 60, f"m{i}", f"t{i}", tokens=usage(100, 2000, 90000, 500, 0)), result(i * 60 + 30, f"t{i}")]
w.session(S, old)
w.session(S2, [person(0), says(10, "n1")])
code, out, err = w.run("list"); print(out, err)
code, out, err = w.run("show", S); print(out[:900], err)

title("WF as Claude Code does it today: two agents behind, and a web-fetch in front meanwhile")
w = World(tempfile.mkdtemp(prefix="w"))
w.session(S, [person(0), uses(5, "m1", "tx", "Agent"), result(5.02, "tx"), uses(7, "m2", "ty", "Agent"), result(7.02, "ty"),
              uses(10, "m3", "tb", "Agent"), result(70, "tb"), says(90, "m4"), notice(300), says(310, "m5"), notice(600), says(640, "m6")])
w.agent(S, "a1", [task(5), says(300, "x1")], about("general-purpose", "Mend the till", "tx"))
w.agent(S, "b2", [task(7), says(600, "y1")], about("general-purpose", "Look for the slow test", "ty"))
w.agent(S, "c3", [task(10), says(70, "b1")], about("web-fetch", "Read the notes of the version", "tb"))
code, out, err = w.run("show", S)
print(out[out.index("Agents: when they worked"):out.index("Agents: what they cost")])
print(out[out.index("Who the end waited for"):], path(w.json("show", S)[0]))
