#!/usr/bin/env python3
"""The last turn: the usual 20 rows with a session that goes on at the edge, odd names, and 200 MB of everyday sessions."""
import json
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.argv = [sys.argv[0], sys.argv[1]]
import drive
import gen
from gen import HOME, HOUR, MIN, at
from drive import BASE, DATA, OUT, PRICES, ids, index, run
from hand import T, U, one, say, sid, use

FAST = os.path.join(os.getcwd(), "target", "release", "cc-past")


def p01(w, S):
    """19 sessions, then one that goes on with an older one, and that one."""
    old = S(1); m = old.main
    m.person(T("08:00:00")); say(m, T("08:10:00"), u=U(m, 0, 1_000_000, 0))
    s = S(2)
    for when, _, o in m.lines:
        o = dict(o); o["sessionId"] = s.id; s.main.put(when, o)
    s.main.person(T("08:00:00") + 26 * HOUR); say(s.main, T("08:05:00") + 26 * HOUR, u=U(m, 0, 50_000, 0))
    for k in range(19):
        x = S(10 + k); x.main.person(T("12:00:00") + k * HOUR); say(x.main, T("12:01:00") + k * HOUR, u=U(m, 0, 50_000, 0))


def p02(w, S):
    """Names of tools, of a model and of an effort with something that was said in them."""
    s = S(); m = s.main
    m.person(T("10:00:00"))
    for k, n in enumerate(["please read zq990021 for me", "zq990022", "mcp__zq990023__x y", "Bash\nrm -rf zq990024", "/home/zq990025/run.sh"]):
        ident, b = m.tool("Bash"); b["name"] = n
        m.answer([T("10:00:05") + k * 1000], [b], U(m, 0, 1000, 0)); m.result(T("10:00:05") + k * 1000 + 500, [ident], failed=[ident])
    say(m, T("10:00:30"))


def p03(w, S):
    """Nothing says where it was."""
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"), u=U(m, 0, 1000, 0))
    for _, _, o in m.lines:
        del o["cwd"]


def p04(w, S):
    """An answer that does not say how many tokens it had."""
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"), u=U(m, 0, 1000, 0)); say(m, T("10:00:20"), u=U(m, 0, 1000, 0))
    del m.lines[-1][2]["message"]["usage"]


def p05(w, S):
    """A command that the person types, and says that it was typed; and one that nobody says how it was written."""
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"), u=U(m, 0, 1000, 0))
    o = m.base("user", T("10:01:00")); o["promptSource"] = "typed"; o["message"] = {"role": "user", "content": "<command-name>/review</command-name> " + w.secret("x")}
    m.put(T("10:01:00"), o); say(m, T("10:01:10"), u=U(m, 0, 1000, 0))
    o = m.base("user", T("10:02:00")); o["message"] = {"role": "user", "content": "<command-name>/clear</command-name> " + w.secret("x")}
    m.put(T("10:02:00"), o)
    o = m.base("user", T("10:03:00")); o["message"] = {"role": "user", "content": w.secret("a text of nobody knows whom")}
    m.put(T("10:03:00"), o); say(m, T("10:03:10"), u=U(m, 0, 1000, 0))


def p06(w, S):
    """Goes on in another folder: the copy says the old one and the rest the new one."""
    a = S(1); a.main.person(T("10:00:00")); say(a.main, T("10:00:10"), u=U(a.main, 0, 1000, 0))
    b = S(2, f"{HOME}/zq900002/other-pj02")
    for when, _, o in a.main.lines:
        o = dict(o); o["sessionId"] = b.id; b.main.put(when, o)
    b.main.person(T("11:00:00")); say(b.main, T("11:00:10"), u=U(b.main, 0, 5000, 0))


CASES = {"p01": p01, "p02": p02, "p03": p03, "p04": p04, "p05": p05, "p06": p06}


def cases():
    root = os.path.join(DATA, "last")
    for h in sorted(CASES):
        f = ["--from", os.path.join(root, h), "--prices", PRICES]
        run(f"last/{h}/list.txt", "list", *f)
        run(f"last/{h}/list.json", "list", *f, "--json")
        for by in ("day", "project", "model", "agent"):
            run(f"last/{h}/cost-{by}.txt", "cost", "--by", by, *f)
        for i in ids(os.path.join(root, h))[:3]:
            run(f"last/{h}/show-{i[:4]}.txt", "show", i, *f)
            run(f"last/{h}/show-{i[:4]}.json", "show", i, *f, "--json")
            run(f"last/{h}/show-{i[:4]}-nn.txt", "show", i, *f, "--no-names")
            run(f"last/{h}/page-{i[:4]}", "page", i, *f, "--out", os.path.join(OUT, f"last/{h}/page-{i[:4]}.html"))
    f = ["--from", os.path.join(root, "p01"), "--prices", PRICES]
    run("last/p01/limit-20.json", "list", *f, "--limit", "20", "--json")
    run("last/p01/limit-21.txt", "list", *f, "--limit", "21")
    run("last/p01/cost-limit-20.txt", "cost", "--by", "project", *f, "--limit", "20")
    f = ["--from", os.path.join(root, "p06"), "--prices", PRICES]
    for p in ("shop", "other"):
        run(f"last/p06/list-{p}.txt", "list", *f, "--project", p)
        run(f"last/p06/cost-{p}.txt", "cost", "--by", "project", *f, "--project", p)


def everyday():
    root = os.path.join(DATA, "years")
    size = sum(os.path.getsize(os.path.join(b, f)) for b, _, fs in os.walk(root) for f in fs)
    some = ids(root)
    f = ["--from", root, "--prices", PRICES]
    print("everyday:", round(size / 1e6, 1), "MB,", len(some), "sessions")
    for name, args in {"list": ["list"], "list-json": ["list", "--json"], "cost-day": ["cost", "--by", "day"], "cost-agent": ["cost", "--by", "agent"], "show": ["show", some[5]], "show-nn": ["show", some[5], "--no-names"],
                       "compare": ["compare", some[5], some[6]], "page": ["page", some[5], "--out", os.path.join(OUT, "years.html")]}.items():
        best = []
        for _ in range(3):
            p = subprocess.run(["/usr/bin/time", "-f", "%e s %M KiB", FAST, *args, *f], capture_output=True, text=True)
            best.append(p.stderr.strip().split("\n")[-1])
        index.append({"name": "everyday/" + name, "mega": round(size / 1e6, 1), "code": p.returncode, "best": best})
        print("everyday", name, best, "code", p.returncode)


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for n, (name, build) in enumerate(sorted(CASES.items()), 60):
        one(os.path.join(DATA, "last"), n, name, build)
    for k in range(6):
        gen.daily(os.path.join(DATA, "years"), seed=500 + k, first=f"2026-{1 + 2 * k - (k > 4):02d}-05T07:00:00")
    for step in (cases, everyday):
        try:
            step()
        except Exception as x:
            index.append({"name": "driver/" + step.__name__, "failed": repr(x)})
            print("the driver failed in", step.__name__, repr(x))
    json.dump(index, open(os.path.join(OUT, "index.json"), "w"), indent=1)
    print("asked", len(index))
