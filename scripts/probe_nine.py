import json, os, pathlib, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

S = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"

print("\n#### OA the main one goes on writing its answer until 15, when the agent that it called at 10 works already")
w = World(tempfile.mkdtemp(prefix="w"))
w.session(S, [person(0), answer(10, "m1", use("ta", "Agent")), answer(15, "m1", {"type": "text", "text": "x"}), result(60, "ta"), says(70, "m2")])
w.agent(S, "a1", [task(10), says(60, "a1a")], about("Explore", "A", "ta"))
print(path(w.json("show", S)[0]), "| expected main 0+15 | a1 15+45 | main 60+10")

print("\n#### OB two agents in one answer, the second one asked 5 s later, and a command after them")
w = World(tempfile.mkdtemp(prefix="w"))
w.session(S, [person(0), answer(10, "m1", use("ta", "Agent")), answer(15, "m1", use("tb", "Agent")), answer(20, "m1", use("tc")), result(25, "tc"), result(40, "tb"), result(60, "ta"), says(70, "m2")])
w.agent(S, "a1", [task(10), says(60, "a1a")], about("Explore", "A", "ta"))
w.agent(S, "b1", [task(15), says(40, "b1a")], about("Explore", "B", "tb"))
print(path(w.json("show", S)[0]), "| expected main 0+20 | a1 20+40 | main 60+10")
