"""Asks cc-past about invented sessions, and compares what it says with a second opinion."""
import json
import os
import random
import shutil
import subprocess
import sys
import tempfile
from datetime import datetime, timezone
from zoneinfo import ZoneInfo

import reference
import world

PRICES = {
    "claude-opus-5-6": dict(input=4.0, output=20.0, cache_read=0.2, cache_write_5m=5.0, cache_write_1h=8.0),
    "claude-haiku-5-5": dict(input=1, output=5, cache_read=0.1, cache_write_5m=1.25, cache_write_1h=2),
    "claude-sonnet-5-6": dict(input=3.0, output=15.0, cache_read=0.3, cache_write_5m=3.75),
}
bad = 0
good = 0


def table(path, prices):
    with open(path, "w") as out:
        for model, kinds in prices.items():
            out.write("[%s]\n" % model + "".join("%s = %s\n" % it for it in kinds.items()) + "\n")


def run(*said, env=None, home=None):
    all_ = dict(os.environ, TZ="UTC", HOME=home or "/nonexistent", CC_LAB_HOME="/nonexistent-lab")
    all_.pop("CLAUDE_CONFIG_DIR", None)
    all_.update(env or {})
    done = subprocess.run(["cc-past", *map(str, said)], capture_output=True, env=all_, timeout=120)
    return done.returncode, done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace")


def say(ok, what, more=""):
    global bad, good
    if ok:
        good += 1
    else:
        bad += 1
        if bad <= 40:
            print("WRONG", what, str(more)[:700])


def near(a, b):
    if isinstance(a, bool) or isinstance(b, bool):
        return a is b
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(a - b) <= 1e-6 * max(1.0, abs(a), abs(b))
    if isinstance(a, dict) and isinstance(b, dict):
        return all(key in b and near(a[key], b[key]) for key in a)
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(near(x, y) for x, y in zip(a, b))
    return a == b


def differs(want, got, at=""):
    """The first places where both say another thing."""
    if isinstance(want, dict) and isinstance(got, dict):
        return [one for key in want for one in (differs(want[key], got.get(key, "missing"), at + "." + key))][:4]
    if isinstance(want, list) and isinstance(got, list) and len(want) == len(got):
        return [one for n, (x, y) in enumerate(zip(want, got)) for one in differs(x, y, "%s[%d]" % (at, n))][:4]
    return [] if near(want, got) else ["%s: want %s, got %s" % (at, json.dumps(want)[:200], json.dumps(got)[:200])]


def lines(text):
    return [json.loads(line) for line in text.splitlines()]


def compare_world(root, prices_path, seed):
    rng = random.Random(seed)
    truth = reference.sessions(root)
    code, out, err = run("list", "--json", "--from", root, "--prices", prices_path)
    say(code == 0, "list ends with 0", (seed, code, err))
    want = [session.summary(PRICES) for session in truth]
    got = lines(out)
    say([s["session"] for s in want] == [s["session"] for s in got], "list has the sessions in order",
        (seed, [s["session"][:8] for s in want], [s["session"][:8] for s in got]))
    said = {one["session"]: one for one in got}
    for one in want:
        wrong = differs(one, said.get(one["session"], {}))
        say(not wrong, "list", (seed, one["session"][:8], wrong))
    for session in truth:
        code, out, err = run("show", session.name[:13], "--json", "--from", root, "--prices", prices_path)
        say(code == 0, "show ends with 0", (seed, code, err))
        if code:
            continue
        got = json.loads(out)
        want = session.show(PRICES)
        say(set(t["tool"] for t in want["by_tool"]) == set(t["tool"] for t in got["by_tool"]), "tools", seed)
        order = {t["tool"]: t for t in got["by_tool"]}
        want["by_tool"] = [order and t for t in want["by_tool"]]
        got["by_tool"] = [order.get(t["tool"], {}) for t in want["by_tool"]]
        wrong = differs(want, got)
        say(not wrong, "show", (seed, session.name[:8], wrong))
        say(sum(p["ms"] for p in got["path"]) == got["working_ms"], "the path is the work", (seed, session.name[:8]))
        say(sum(got["at_once"]["ms"].values()) == got["elapsed_ms"], "at once is all the time", (seed, session.name[:8]))
    for zone in ("UTC", "Asia/Tokyo", "America/New_York"):
        for by in ("day", "project", "model", "agent"):
            filters, told = {}, []
            if rng.random() < 0.4:
                filters["project"] = rng.choice(["shop", "SHOP", "garden", "site", "nobody"])
                told += ["--project", filters["project"]]
            if rng.random() < 0.4:
                day = rng.randrange(1, 9)
                filters["since"] = int(datetime(2025, 12, day, tzinfo=ZoneInfo(zone)).timestamp() * 1000)
                told += ["--since", "2025-12-%02d" % day]
            if rng.random() < 0.4:
                day = rng.randrange(1, 9)
                filters["until"] = int(datetime(2025, 12, day + 1, tzinfo=ZoneInfo(zone)).timestamp() * 1000)
                told += ["--until", "2025-12-%02d" % day]
            if rng.random() < 0.3:
                filters["limit"] = rng.randrange(1, 4)
                told += ["--limit", filters["limit"]]
            code, out, err = run("cost", "--by", by, "--json", "--from", root, "--prices", prices_path, *told, env=dict(TZ=zone))
            want = reference.cost(truth, by, PRICES, ZoneInfo(zone), **filters)
            got = {one["key"]: one for one in lines(out)}
            say(code == 0 and set(want) == set(got), "the groups of cost", (seed, by, zone, told, code, err, sorted(map(str, want)), sorted(map(str, got))))
            for key, one in want.items():
                wrong = differs(one, got.get(key, {}))
                say(not wrong, "cost", (seed, by, zone, told, key, wrong))
            code, out, err = run("list", "--json", "--from", root, *told, env=dict(TZ=zone))
            want = [s.name for s in reference.chosen(truth, **filters)]
            say(want == [one["session"] for one in lines(out)], "list with filters", (seed, zone, told, len(want), len(lines(out))))
    if len(truth) >= 2:
        a, b = rng.sample(truth, 2)
        code, out, err = run("compare", a.name, b.name, "--json", "--from", root, "--prices", prices_path)
        got = json.loads(out)
        x, y = a.summary(PRICES), b.summary(PRICES)
        less = {key: y[key] - x[key] for key in ("elapsed_ms", "working_ms", "waiting_ms", "rounds", "agents", "requests", "cost_known_usd")}
        less["tokens"] = {key: y["tokens"][key] - x["tokens"][key] for key in x["tokens"]}
        less["cost_usd"] = None if None in (x["cost_usd"], y["cost_usd"]) else y["cost_usd"] - x["cost_usd"]
        wrong = differs(dict(a=x, b=y, difference=less), got)
        say(not wrong, "compare", (seed, wrong))


def everything_said(root, prices_path, truth, more=()):
    """All that every command says about this folder."""
    said = []
    page = os.path.join(tempfile.mkdtemp(), "page.html")
    asks = [["list"], ["cost"], ["cost", "--by", "project"], ["cost", "--by", "agent"], ["cost", "--by", "model"]]
    for session in truth:
        asks += [["show", session.name], ["page", session.name, "--out", page]]
    if len(truth) > 1:
        asks.append(["compare", truth[0].name, truth[1].name])
    asks += [["show", "nobody"], ["show", "/home/ana"], ["list", "--project", "nobody"]]
    for ask in asks:
        for json_ in ([], ["--json"]) if ask[0] != "page" else ([],):
            code, out, err = run(*ask, *json_, *more, "--from", root, "--prices", prices_path)
            said.append((ask, out + err))
            if ask[0] == "page" and code == 0:
                said.append((ask, open(page, encoding="utf-8").read()))
    return said


def main():
    many = int(sys.argv[1]) if len(sys.argv) > 1 else 40
    top = tempfile.mkdtemp()
    prices_path = os.path.join(top, "prices.toml")
    table(prices_path, PRICES)
    for seed in range(many):
        root = os.path.join(top, "w%d" % seed)
        world.make(root, seed, sessions=5, noisy=seed % 4 != 0)
        compare_world(root, prices_path, seed)
        if seed < 6:
            truth = reference.sessions(root)
            for ask, text in everything_said(root, prices_path, truth):
                for secret in ("SECRET", "/home/ana", "/srv/work", "home-ana", "srv-work", top):
                    say(secret not in text, "nothing private", (seed, ask, secret, text[max(0, text.find(secret) - 80):text.find(secret) + 60]))
            for ask, text in everything_said(root, prices_path, truth, ["--no-names"]):
                for secret in ("SECRET", "shop", "Garden", "my.site", "does a thing", "acme"):
                    say(secret not in text, "no names", (seed, ask, secret, text[max(0, text.find(secret) - 80):text.find(secret) + 60]))
        shutil.rmtree(root)
    print("%d right, %d wrong" % (good, bad))


if __name__ == "__main__":
    main()
