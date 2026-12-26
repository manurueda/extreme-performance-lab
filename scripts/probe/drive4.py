#!/usr/bin/env python3
"""Another 439 sessions to compare number by number, 200 MB of short lines, and a session of three weeks ago that goes on today."""
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.argv = [sys.argv[0], sys.argv[1]]
import drive
import gen
from gen import HOUR, at
from drive import BASE, DATA, OUT, PRICES, ids, index, run
from hand import T, U, one, say, sid, use

FAST = os.path.join(os.getcwd(), "target", "release", "cc-past")
DAY = 24 * HOUR


def q01(w, S):
    """One of three weeks ago, 25 in between, and today somebody goes on with the first one in a new session."""
    old = S(1); m = old.main
    m.person(T("08:00:00")); say(m, T("08:10:00"), u=U(m, 0, 1_000_000, 0))
    for k in range(25):
        x = S(10 + k); x.main.person(T("12:00:00") + k * 16 * HOUR); say(x.main, T("12:01:00") + k * 16 * HOUR, u=U(m, 0, 50_000, 0))
    s = S(2)
    for when, _, o in m.lines:
        o = dict(o); o["sessionId"] = s.id; s.main.put(when, o)
    s.main.person(T("09:00:00") + 21 * DAY); say(s.main, T("09:30:00") + 21 * DAY, u=U(m, 0, 500_000, 0))


def short(root, mega=205):
    """One session of so many MB in short lines, almost all of them a request."""
    folder = os.path.join(root, "-home-ana-shop"); os.makedirs(folder, exist_ok=True)
    session = "70010000-0000-4000-a000-000000000070"
    began = at("2026-12-01T06:00:00")
    size, k = 0, 0
    with open(os.path.join(folder, session + ".jsonl"), "wb") as f:
        def put(o):
            nonlocal size
            b = json.dumps(o, separators=(",", ":")).encode() + b"\n"
            f.write(b); size += len(b)
        base = {"sessionId": session, "cwd": "/home/ana/shop", "isSidechain": False, "version": "2.1.358"}
        while size < mega * 1_000_000:
            when = gen.iso(began + k * 250)
            if k % 2000 == 0:
                put({"type": "user", "uuid": f"p{k}", "timestamp": when, **base, "promptSource": "typed", "message": {"role": "user", "content": "go on"}})
            put({"type": "assistant", "uuid": f"u{k}", "timestamp": when, **base, "message": {"id": f"msg_{k:024d}", "role": "assistant", "model": "claude-opus-5-6", "content": [{"type": "text", "text": "x" * 60}], "stop_reason": "end_turn", "usage": {"input_tokens": 3, "output_tokens": 10, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 20, "cache_creation": {"ephemeral_5m_input_tokens": 20, "ephemeral_1h_input_tokens": 0}}}})
            k += 1
    return size, k


def measured(tag, root, what):
    f = ["--from", root, "--prices", PRICES]
    for name, args in what.items():
        got = []
        for _ in range(3):
            p = subprocess.run(["/usr/bin/time", "-f", "%e s %M KiB", FAST, *args, *f], capture_output=True, text=True)
            got.append(p.stderr.strip().split("\n")[-1])
        index.append({"name": f"{tag}/{name}", "code": p.returncode, "best": got})
        print(tag, name, got, "code", p.returncode)


def shorts():
    root = os.path.join(DATA, "short")
    size, many = short(root)
    i = ids(root)[0]
    print("short:", round(size / 1e6, 1), "MB,", many, "requests")
    measured("short", root, {"list": ["list"], "cost-day": ["cost", "--by", "day"], "cost-agent": ["cost", "--by", "agent"], "show": ["show", i], "show-json": ["show", i, "--json"], "compare": ["compare", i, i], "page": ["page", i, "--out", os.path.join(BASE, "short.html")]})
    run("short/list.json", "list", "--from", root, "--prices", PRICES, "--json")
    run("short/show.txt", "show", i, "--from", root, "--prices", PRICES)
    print("page of the short one:", os.path.getsize(os.path.join(BASE, "short.html")), "bytes")


def years():
    root = os.path.join(DATA, "years")
    f = ["--from", root, "--prices", PRICES]
    env = {"TZ": "Europe/Madrid"}
    run("years/list.json", "list", *f, "--json", env=env)
    run("years/list.txt", "list", *f, env=env)
    for by in ("day", "project", "model", "agent"):
        run(f"years/cost-{by}.json", "cost", "--by", by, *f, "--json", env=env)
    run("years/cost-day-march.json", "cost", "--by", "day", *f, "--since", "2026-03-10", "--until", "2026-03-20", "--json", env=env)
    run("years/list-march.txt", "list", *f, "--since", "2026-03-10", "--until", "2026-03-20", env=env)
    for i in ids(root)[::4]:
        run(f"years/show/{i[:8]}.json", "show", i, *f, "--json", env=env)


def places():
    root = os.path.join(DATA, "last4", "q01")
    f = ["--from", root, "--prices", PRICES]
    run("q01/list.txt", "list", *f)
    run("q01/list-30.txt", "list", *f, "--limit", "30")
    run("q01/today.txt", "list", *f, "--since", "2026-12-20")
    run("q01/list.json", "list", *f, "--json")
    # Where Claude Code keeps them, with each way to say it, and nothing else said.
    home = os.path.join(BASE, "home"); other = os.path.join(BASE, "config")
    for where in (os.path.join(home, ".claude"), other):
        os.makedirs(where, exist_ok=True)
    os.symlink(root, os.path.join(home, ".claude", "projects")); os.symlink(os.path.join(DATA, "last4", "q02"), os.path.join(other, "projects"))
    run("where/home.txt", "list", "--prices", PRICES, "--limit", "2", env={"HOME": home, "CLAUDE_CONFIG_DIR": None})
    run("where/config.txt", "list", "--prices", PRICES, "--limit", "2", env={"HOME": home, "CLAUDE_CONFIG_DIR": other})
    run("where/config-empty.txt", "list", "--prices", PRICES, "--limit", "2", env={"HOME": home, "CLAUDE_CONFIG_DIR": ""})


def q02(w, S):
    s = S(7); s.main.person(T("10:00:00")); say(s.main, T("10:00:10"), u=U(s.main, 0, 1000, 0))


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, (name, build) in enumerate((("q01", q01), ("q02", q02)), 80):
        one(os.path.join(DATA, "last4"), n, name, build)
    for k in range(6):
        gen.daily(os.path.join(DATA, "years"), seed=500 + k, first=f"2026-{1 + 2 * k - (k > 4):02d}-05T07:00:00")
    for step in (places, years, shorts):
        try:
            step()
        except Exception as x:
            index.append({"name": "driver/" + step.__name__, "failed": repr(x)})
            print("the driver failed in", step.__name__, repr(x))
    json.dump(index, open(os.path.join(OUT, "index.json"), "w"), indent=1)
    print("asked", len(index))
