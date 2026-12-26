import json, os, pathlib, re, subprocess, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

def title(text):
    print(f"\n#### {text}")

S = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"

def suggested(s, **more):
    return line("user", s, promptSource="suggestion_accepted", origin={"kind": "human"}, message={"role": "user", "content": "run the tests"}, **more)

def woken(s, **more):
    return line("user", s, isMeta=True, promptSource="system", turnOrigin="scheduled", message={"role": "user", "content": "look again"}, **more)

def goes_on(s, **more):
    return line("user", s, isMeta=True, promptSource="system", origin={"kind": "auto-continuation"}, turnOrigin="auto_continuation", message={"role": "user", "content": "Continue"}, **more)

def told(name, lines):
    title(name)
    w = World(tempfile.mkdtemp(prefix="w"))
    w.session(S, lines)
    code, out, err = w.run("list"); print(out, err)
    one = w.json("show", S)[0]
    print({k: one[k] for k in ("rounds", "elapsed_ms", "working_ms", "waiting_ms", "requests") if k in one})

told("SG the person takes the prompt that Claude Code suggests, an hour later (right: 2 rounds, 20 s worked, 1 h waited)",
     [person(0), says(10, "m1"), suggested(3610), says(3620, "m2")])
told("SF and when it is the only message (right: 1 round, 10 s)", [suggested(0), says(10, "m1")])
told("LP a /loop every half an hour (right, if waking up is a message: 30 s worked)",
     [person(0), says(10, "m1"), woken(1800), says(1810, "m2"), woken(3600), says(3610, "m3")])
told("LM the limit of use ends, and it goes on by itself five hours later (right, if so: 20 s worked)",
     [person(0), says(10, "m1"), goes_on(18000), says(18010, "m2")])
