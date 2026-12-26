#!/usr/bin/env python3
"""The second turn: clocks, days, many rounds, Ctrl-C, and 200 MB as it will be used."""
import json
import os
import re
import signal
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.argv = [sys.argv[0], sys.argv[1]]
import drive
import gen
import hand
import more
from drive import BASE, DATA, OUT, PRICES, ids, index, picture, run

FAST = os.path.join(os.getcwd(), "target", "release", "cc-past")


def cases():
    root = os.path.join(DATA, "more")
    for h in sorted(os.listdir(root)):
        f = ["--from", os.path.join(root, h), "--prices", PRICES]
        for z in ("UTC", "Europe/Madrid", "America/New_York") if h in ("m01", "m08") else ("UTC",):
            env = {"TZ": z}
            tag = "" if z == "UTC" else "-" + z.split("/")[1]
            run(f"more/{h}/list{tag}.json", "list", *f, "--json", env=env)
            run(f"more/{h}/list{tag}.txt", "list", *f, env=env)
            for by in ("day", "project", "model", "agent"):
                run(f"more/{h}/cost-{by}{tag}.json", "cost", "--by", by, *f, "--json", env=env)
                run(f"more/{h}/cost-{by}{tag}.txt", "cost", "--by", by, *f, env=env)
        all_ids = ids(os.path.join(root, h))
        for i in all_ids:
            run(f"more/{h}/show-{i[:4]}.json", "show", i, *f, "--json")
            run(f"more/{h}/show-{i[:4]}.txt", "show", i, *f)
            run(f"more/{h}/show-{i[:4]}-nn.txt", "show", i, *f, "--no-names")
            os.makedirs(os.path.join(OUT, f"more/{h}"), exist_ok=True)
            run(f"more/{h}/page-{i[:4]}", "page", i, "--out", os.path.join(OUT, f"more/{h}/page-{i[:4]}.html"), *f)
            run(f"more/{h}/page-{i[:4]}-nn", "page", i, "--no-names", "--out", os.path.join(OUT, f"more/{h}/page-{i[:4]}-nn.html"), *f)
        for a, b in zip(all_ids, all_ids[1:]):
            run(f"more/{h}/compare-{a[:4]}-{b[:4]}.json", "compare", a, b, *f, "--json")
            run(f"more/{h}/compare-{a[:4]}-{b[:4]}.txt", "compare", a, b, *f)
    d = ["--from", os.path.join(root, "m01"), "--prices", PRICES]
    for z, a in (("Europe/Madrid", "2026-10-25"), ("America/New_York", "2026-11-01")):
        run(f"more/m01/one-{z.split('/')[1]}.json", "cost", "--by", "day", *d, "--since", a, "--until", a, "--json", env={"TZ": z})
        run(f"more/m01/one-{z.split('/')[1]}.txt", "list", *d, "--since", a, "--until", a, env={"TZ": z})
    d = ["--from", os.path.join(root, "m08"), "--prices", PRICES]
    for a in ("2026-12-01", "2026-12-02", "2026-12-03"):
        run(f"more/m08/one-{a}.txt", "list", *d, "--since", a, "--until", a)
        run(f"more/m08/one-{a}.json", "cost", "--by", "project", *d, "--since", a, "--until", a, "--json")
    d = ["--from", os.path.join(root, "m07"), "--prices", PRICES]
    for a in ("2026-12-01", "2026-12-02", "2026-12-03", "2026-12-04"):
        run(f"more/m07/one-{a}.txt", "list", *d, "--since", a, "--until", a)
        run(f"more/m07/until-{a}.txt", "list", *d, "--until", a)
        run(f"more/m07/since-{a}.txt", "list", *d, "--since", a)
        run(f"more/m07/one-{a}.json", "cost", "--by", "day", *d, "--since", a, "--until", a, "--json")
    for k in ("1", "2"):
        run(f"more/m07/limit-{k}.txt", "list", *d, "--limit", k)
        run(f"more/m07/limit-{k}.json", "cost", "--by", "project", *d, "--limit", k, "--json")
    # The folder of a project, or the one above, in the place of the one with all of them.
    p = os.path.join(DATA, "daily")
    run("more/from-project", "list", "--from", os.path.join(p, sorted(os.listdir(p))[0]), "--prices", PRICES)
    run("more/from-above", "list", "--from", DATA, "--prices", PRICES)


def fast():
    root = os.path.join(DATA, "heavy")
    size = sum(os.path.getsize(os.path.join(b, f)) for b, _, fs in os.walk(root) for f in fs)
    i = ids(root)[0]
    f = ["--from", root, "--prices", PRICES]
    for name, args in {"list": ["list"], "show": ["show", i], "show-json": ["show", i, "--json"], "cost": ["cost", "--by", "day"], "compare": ["compare", i, i], "page": ["page", i, "--out", os.path.join(OUT, "heavy.html")]}.items():
        best = []
        for _ in range(3):
            p = subprocess.run(["/usr/bin/time", "-f", "%e %M", FAST, *args, *f], capture_output=True, text=True)
            best.append(p.stderr.strip().split("\n")[-1])
        index.append({"name": "fast/" + name, "mega": round(size / 1e6, 1), "code": p.returncode, "seconds-and-KiB": best})
        print("fast", name, round(size / 1e6, 1), "MB:", best, "code", p.returncode)
    run("heavy/list.txt", "list", *f, prog=FAST)
    run("heavy/show.txt", "show", i, *f, prog=FAST)


def ctrl_c():
    f = ["--from", os.path.join(DATA, "heavy"), "--prices", PRICES]
    for name, args in {"list": ["list"], "cost-json": ["cost", "--json"], "page": ["page", ids(os.path.join(DATA, "heavy"))[0], "--out", os.path.join(BASE, "stopped.html")]}.items():
        for wait in (0.02, 0.2, 0.6):
            p = subprocess.Popen(["cc-past", *args, *f], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            time.sleep(wait)
            p.send_signal(signal.SIGINT)
            out, err = p.communicate(timeout=60)
            index.append({"name": f"ctrl-c/{name}-{wait}", "code": p.returncode, "out": out.decode()[:200], "err": err.decode()[:200], "left": [x for x in os.listdir(BASE) if "stopped" in x]})
            print("ctrl-c", name, wait, "code", p.returncode, len(out), err.decode()[:100].strip(), [x for x in os.listdir(BASE) if "stopped" in x])


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    gen.daily(os.path.join(DATA, "daily"))
    more.everything(os.path.join(DATA, "more"))
    more.heavy(os.path.join(DATA, "heavy"), 210)
    for step in (cases, fast, ctrl_c):
        began = time.time()
        try:
            step()
        except Exception as x:
            index.append({"name": "driver/" + step.__name__, "failed": repr(x)})
            print("the driver failed in", step.__name__, repr(x))
        print(step.__name__, round(time.time() - began, 1), "s")
    json.dump(index, open(os.path.join(OUT, "index.json"), "w"), indent=1)
    print("asked", len(index))
