import json, os, pathlib, re, subprocess, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

def title(text):
    print(f"\n#### {text}")

S, S2 = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1", "77ab0000-bbbb-4bbb-8bbb-0000000000e2"

title("CU a session without times next to another one")
w = World(tempfile.mkdtemp(prefix="w"))
w.session(S, [line("user", 0, message={"role": "user", "content": "go"}), says(60, "m1"), says(120, "m2")])
w.session(S2, [person(0), says(10, "n1")])
print(w.run("compare", S, S2)[1])

title("SB the first line of a fork that a person starts: a list with only a text")
w = World(tempfile.mkdtemp(prefix="w"))
w.session(S, [person(0), says(5, "m1"), notice(60), says(65, "m2")])
w.agent(S, "f1", [line("user", 10, isSidechain=True, message={"role": "user", "content": [{"type": "text", "text": "<fork-boilerplate>\nx\n</fork-boilerplate>\n\nYour directive: look"}]}), says(60, "f1a")], {k: v for k, v in about("fork", "goes on", "", isFork=True).items() if k != "toolUseId"})
one = w.json("show", S)[0]
print([(a["agent"], a["stretches"], a["working_ms"], a["path_ms"]) for a in one["by_agent"]], path(one), "expected f1 with 50 s")

title("NA an agent of the terminal that launches others behind: it stops, its notice wakes it up, and it goes on")
w = World(tempfile.mkdtemp(prefix="w"))
w.session(S, [person(0), uses(10, "m1", "ta", "Agent"), result(10.1, "ta"), says(12, "m2"), notice(200), says(205, "m3")])
w.agent(S, "a1", [task(10), uses(20, "a1a", "tc", "Agent"), result(20.1, "tc"), uses(21, "a1b", "td", "Agent"), result(21.1, "td"), says(25, "a1c"), {**notice(90), "isSidechain": True, "isMeta": True}, says(95, "a1d"), {**notice(180), "isSidechain": True, "isMeta": True}, says(199, "a1e")], about("general-purpose", "A", "ta"))
w.agent(S, "c1", [task(20), says(90, "c1a")], about("Explore", "C", "tc", parentAgentId="a1", spawnDepth=2))
w.agent(S, "d1", [task(21), says(180, "d1a")], about("Explore", "D", "td", parentAgentId="a1", spawnDepth=2))
one = w.json("show", S)[0]
print(path(one)); print("expected main 0+12 | a1 12+13 | d1 25+65 | a1 90+5 | d1 95+85 | a1 180+19 | main 200+5")
print([(a["agent"], a["stretches"], a["working_ms"], a["path_ms"]) for a in one["by_agent"]], one["at_once"])

def skill(s, name="ship", **more):
    """What a person types to run a skill, as Claude Code writes it: no promptSource, and behind it a line with the skill."""
    text = f"<command-message>{name}</command-message>\n<command-name>/{name}</command-name>\n<command-args>now</command-args>"
    first = line("user", s, origin={"kind": "human"}, turnOrigin="human", turnPosition={"promptIndex": 2, "turnIndex": 2}, message={"role": "user", "content": text}, **more)
    return [first, line("user", s + 0.001, isMeta=True, turnCompanion=True, message={"role": "user", "content": [{"type": "text", "text": "Base directory for this skill: x"}]})]

def told(name, lines):
    title(name)
    w = World(tempfile.mkdtemp(prefix="w"))
    w.session(S, lines)
    print(w.run("list")[1])
    one = w.json("show", S)[0]
    print({k: one[k] for k in ("rounds", "elapsed_ms", "working_ms", "waiting_ms", "requests", "untimed_requests")})

told("SK a person types a skill with a slash, an hour later (right: 2 rounds, 110 s worked, 59m 50s waited)",
     [person(0), says(10, "m1"), *skill(3600), uses(3610, "m2", "q1"), result(3650, "q1"), says(3700, "m3")])
told("SK2 and when the session begins with it (right: 1 round, 100 s)",
     [*skill(0), uses(10, "m2", "q1"), result(50, "q1"), says(100, "m3")])
told("SK3 a command that asks Claude nothing, between two messages (right: 2 rounds, 20 s worked)",
     [person(0), says(10, "m1"), line("user", 1800, origin={"kind": "human"}, message={"role": "user", "content": "<command-name>/model</command-name>\n<command-message>model</command-message>"}), line("user", 1801, message={"role": "user", "content": "<local-command-stdout>ok</local-command-stdout>"}), person(3600), says(3610, "m2")])
