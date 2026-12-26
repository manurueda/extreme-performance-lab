#!/usr/bin/env python3
"""Uses cc-past by hand: sessions that are made up here, and what should come out worked out apart (probe_ref.py)."""

import base64
import builtins
import collections
import copy
import functools
import gzip
import html.parser
import json
import multiprocessing
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
import traceback

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from probe_ref import *  # noqa: E402,F403

BIN = os.environ.get("CC_PAST", "cc-past")
TOP = tempfile.mkdtemp(prefix="zqtmp")
ZONES = ["UTC", "Europe/Madrid", "America/New_York", "Asia/Kolkata", "Pacific/Auckland"]
WRONG, SEEN = collections.OrderedDict(), collections.Counter()
DATE = re.compile(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$")


def wrong(kind, text):
    """Something that is not as expected. Of each kind only the first ones are said."""
    WRONG.setdefault(kind, []).append(text)


def lab():
    folder = os.path.join(TOP, "lab")
    os.makedirs(folder, exist_ok=True)
    for name, text in (("lab.toml", ""), ("prices.toml", prices_toml())):
        with open(os.path.join(folder, name), "w") as file:
            file.write(text)
    return folder


def run(*args, home=None, zone="UTC", cwd=None, env=None, clean=True, bin=None, timeout=120):
    use = {"PATH": os.environ["PATH"], "HOME": home or TOP, "TZ": zone, "CC_LAB_HOME": LAB}
    use.update(env or {})
    use = {k: v for k, v in use.items() if v is not None}
    try:
        done = subprocess.run([bin or BIN, *args], capture_output=True, env=use, cwd=cwd or TOP, timeout=timeout)
    except subprocess.TimeoutExpired:
        wrong("hangs", f"{args}: nothing after {timeout} s")
        return 124, "", ""
    out, err = done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace")
    SEEN["runs"] += 1
    if "panicked" in err or done.returncode not in (0, 2):
        wrong("crash", f"{args}: {done.returncode} {err[:600]}")
    if clean:
        for bad in (SAID, PATHS, "zqtmp", ".claude/", "\x1b"):
            if bad in out or bad in err:
                at = (out + err).index(bad)
                wrong("PRIVATE", f"{args}: {bad!r} in ...{(out + err)[max(0, at - 80):at + 80]!r}")
        if "--no-names" in args and NAMED in out + err:
            at = (out + err).index(NAMED)
            wrong("NAMES", f"{args}: ...{(out + err)[max(0, at - 80):at + 80]!r}")
    return done.returncode, out, err


def rows(*args, **more):
    code, out, err = run(*args, "--json", **more)
    if code:
        wrong("code", f"{args}: {code} {err[:300]}")
    try:
        return [json.loads(line) for line in out.splitlines()]
    except ValueError:
        wrong("JSON", f"{args}: {out[:300]}")
        return []


def alike(got, want):
    if isinstance(want, float) and not isinstance(got, bool) and isinstance(got, (int, float)):
        return abs(got - want) <= 2e-9 + 1e-12 * abs(want)
    if isinstance(want, dict) and isinstance(got, dict):
        return all(key in got and alike(got[key], want[key]) for key in want)
    if isinstance(want, list) and isinstance(got, list):
        return len(got) == len(want) and all(alike(a, b) for a, b in zip(got, want))
    return type(got) is type(want) and got == want


def same(kind, where, got, want):
    SEEN[kind] += 1
    for key, value in want.items():
        if key not in got:
            wrong(kind, f"{where}: {key} is not there")
        elif not alike(got[key], value):
            wrong(kind, f"{where}: {key} is {json.dumps(got[key])[:300]} and not {json.dumps(value)[:300]}")


def shape(where, one):
    """Times are whole numbers, and dates are written in one way."""
    for key, value in one.items():
        if key.endswith("_ms") or key == "ms":
            for number in value.values() if isinstance(value, dict) else [value]:
                if number is not None and (type(number) is not int or (number < 0 and "difference" not in where)):
                    wrong("shape", f"{where}: {key} is {number!r}")
        if key in ("started", "ended") and value is not None and not DATE.match(value):
            wrong("shape", f"{where}: {key} is {value!r}")
        if isinstance(value, dict):
            shape(f"{where}.{key}", value)
        if isinstance(value, list):
            for inner in value:
                if isinstance(inner, dict):
                    shape(f"{where}.{key}", inner)


# ---------------------------------------------------------------------------------------------- many at random


def show_is_right(where, one, got):
    """All that `show` says of a session, against what was worked out."""
    shape(where, got)
    same("show", where, got, one.list())
    want = one.rounds()
    if len(want) != len(got["by_round"]):
        wrong("by_round", f"{where}: {len(got['by_round'])} rounds and not {len(want)}")
    for a, b in zip(got["by_round"], want):
        same("by_round", f"{where} round {b['n']}", a, b)
    want, have = one.by_agent(), {agent["agent"]: agent for agent in got["by_agent"]}
    if set(want) != set(have) or len(have) != len(got["by_agent"]) or got["by_agent"][0]["agent"] != "main":
        wrong("by_agent", f"{where}: {list(have)} and not {list(want)}")
    for name in set(want) & set(have):
        have[name]["models"] = sorted(have[name]["models"])
        same("by_agent", f"{where} agent {name}", have[name], want[name])
    want, have = one.by_tool(), {tool["tool"]: tool for tool in got["by_tool"]}
    if set(want) != set(have) or len(have) != len(got["by_tool"]):
        wrong("by_tool", f"{where}: {list(have)} and not {list(want)}")
    for name in set(want) & set(have):
        same("by_tool", f"{where} tool {name}", have[name], want[name])
    same("at_once", where, got["at_once"], one.at_once())
    want, tied = one.path()
    SEEN["path"] += 1
    have = [{"agent": step["agent"], "started": step["started"], "ms": step["ms"]} for step in got["path"]]
    if have != want and not tied:
        first = next((at for at, (a, b) in enumerate(zip(have, want)) if a != b), min(len(have), len(want)))
        wrong("path", f"{where}: piece {first}: {have[first:first + 3]} and not {want[first:first + 3]}")
    end = None
    for step in have:
        begin = ms_of(step["started"])
        if step["ms"] <= 0 or (end is not None and begin < end):
            wrong("path", f"{where}: a piece on top of another one, or empty: {step}")
        end = begin + step["ms"]
    if sum(step["ms"] for step in have) != got["working_ms"]:
        wrong("path", f"{where}: the path is not what it worked")


def midnight(day, zone, more=0):
    day = dt.date.fromisoformat(day) + dt.timedelta(days=more)
    return ms_of(dt.datetime(day.year, day.month, day.day, tzinfo=ZoneInfo(zone)).astimezone(dt.timezone.utc).isoformat())


def fuzz(seed, page_too):
    rng = random.Random(seed)
    zone = rng.choice(ZONES)
    home = os.path.join(TOP, f"home{seed}")
    projects = os.path.join(home, ".claude", "projects")
    folders = [f"/home/{PATHS}/{NAMED}-shop", f"/home/{PATHS}/{NAMED}-Tea", "/srv/plain", f"/home/{PATHS}/{NAMED} año.v2"]
    prices = list(PRICES) + (["claude-nobody-1"] if rng.random() < 0.3 else [])
    all = []
    for _ in range(rng.randint(3, 9)):
        sid = f"{rng.getrandbits(32):08x}-{rng.getrandbits(16):04x}-4{rng.getrandbits(12):03x}-8{rng.getrandbits(12):03x}-{rng.getrandbits(48):012x}"
        one = Session(rng, sid, rng.choice(folders), rng.sample(prices, rng.randint(1, len(prices))), rng.randint(0, 10))
        begin = ms_of("2026-10-20T00:00:00.000Z") + rng.randint(0, 40 * 86_400_000)
        one.live(begin, rng.randint(1, 5))
        all.append(one)
        while rng.random() < 0.25:
            new = f"{rng.getrandbits(32):08x}-{rng.getrandbits(16):04x}-4000-8000-{rng.getrandbits(48):012x}"
            old = rng.choice(all)
            if Expected(old).begin is not None:
                more = old.go_on(new, rng.randint(1000, 200_000_000), rng.randint(1, 3))
                # One in which nothing was asked is as old as the one that it copies, and any order is good.
                if len(Expected(more).agents[0]["requests"]) > len(Expected(old).agents[0]["requests"]):
                    all.append(more)
    all = [one for one in all if Expected(one).begin is not None]
    for one in all:
        one.write(projects)
    all = newest_first([Expected(one) for one in all])
    where = f"seed {seed}"
    how = {"home": home, "zone": zone}

    got = rows("list", **how)
    if [one["session"] for one in got] != [one.session.sid for one in all]:
        wrong("order", f"{where}: {[one['session'][:4] for one in got]} and not {[one.session.sid[:4] for one in all]}")
    have = {one["session"]: one for one in got}
    for one in all:
        if one.session.sid in have:
            shape(where, have[one.session.sid])
            same("list", f"{where} {one.session.sid[:8]}", have[one.session.sid], one.list())
    for one in all:
        [got] = rows("show", one.session.sid[: rng.choice([8, 12, 36])], **how) or [None]
        if got:
            show_is_right(f"{where} {one.session.sid[:8]}", one, got)
            if rng.random() < 0.2 and rows("show", one.session.sid, **how) != [got]:
                wrong("again", f"{where} {one.session.sid[:8]}: another answer to the same question")

    def bills(chosen, arguments, span):
        for by in ("day", "project", "model", "agent"):
            got = rows("cost", "--by", by, *arguments, **how)
            want = bill(chosen, by, zone, *span)
            keys = [group["key"] for group in got]
            if len(set(keys)) != len(keys) or set(keys) != set(want):
                wrong("cost", f"{where} {by} {arguments}: {keys} and not {list(want)}")
            if by == "day" and keys != sorted(keys):
                wrong("cost", f"{where}: the days are not in order: {keys}")
            for group in got:
                if group["key"] in want:
                    same("cost", f"{where} {by} {group['key']} {arguments}", group, want[group["key"]])

    bills(all, [], (0, 1 << 62))
    times = [request["at"] for one in all for request in one.requests()]
    for _ in range(3):
        a, b = sorted(rng.sample(times, 2)) if len(times) > 1 else (times[0], times[0] + 5000)
        arguments, span = [], [0, 1 << 62]
        if rng.random() < 0.7:
            if rng.random() < 0.6:
                arguments += ["--since", day_of(a, zone)]
                span[0] = midnight(day_of(a, zone), zone)
            else:
                arguments += ["--since", iso(a - 1)]
                span[0] = a - 1
        if rng.random() < 0.7:
            if rng.random() < 0.6:
                arguments += ["--until", day_of(b, zone)]
                span[1] = midnight(day_of(b, zone), zone, 1)
            else:
                arguments += ["--until", iso(b + 1)]
                span[1] = b + 2
        chosen = [one for one in all if one.worked_in(*span)]
        if rng.random() < 0.5:
            text = rng.choice(["shop", "SHOP", "tea", "AÑO", "plain", NAMED[2:]])
            arguments += ["--project", text]
            chosen = [one for one in chosen if text.lower() in one.project.lower()]
        if rng.random() < 0.4:
            limit = rng.randint(1, 5)
            arguments += ["--limit", str(limit)]
            chosen = chosen[:limit]
        got = [one["session"] for one in rows("list", *arguments, **how)]
        if got != [one.session.sid for one in chosen]:
            wrong("filters", f"{where} {arguments}: {[g[:4] for g in got]} and not {[o.session.sid[:4] for o in chosen]}")
        SEEN["filters"] += 1
        bills(chosen, arguments, span)

    if len(all) > 1:
        a, b = rng.sample(all, 2)
        [got] = rows("compare", a.session.sid, b.session.sid, **how) or [None]
        same("compare", where, got["a"], a.list())
        same("compare", where, got["b"], b.list())
        x, y = a.list(), b.list()
        more = {key: y[key] - x[key] for key in x if type(x[key]) in (int, float) and type(y[key]) in (int, float)}
        more["tokens"] = {key: y["tokens"][key] - x["tokens"][key] for key in KINDS}
        if x["cost_usd"] is None or y["cost_usd"] is None:
            more["cost_usd"] = None
        same("compare", where, got["difference"], more)
    one = rng.choice(all)
    for more in ([], ["--no-names"]):
        for arguments in (["list"], ["show", one.session.sid], ["cost", "--by", rng.choice(["day", "project", "model", "agent"])],
                          ["compare", all[0].session.sid, one.session.sid]):
            for kind in ([], ["--json"]):
                code, out, err = run(*arguments, *more, *kind, **how)
                if code or not out:
                    wrong("code", f"{where} {arguments} {more}: {code} {err[:300]}")
    if page_too:
        out = os.path.join(TOP, f"page{seed}.html")
        code, _, err = run("page", one.session.sid, "--out", out, **how)
        if code:
            wrong("page", f"{where}: {code} {err[:300]}")
        else:
            with open(out) as file:
                page_is_right(where, one, file.read(), rows("show", one.session.sid, **how)[0])
        code, _, err = run("page", one.session.sid, "--no-names", "--out", out, **how)
        with open(out) as file:
            if NAMED in file.read():
                wrong("NAMES", f"{where}: the page has names")
    shutil.rmtree(home)


# ---------------------------------------------------------------------------------------------- the page


class Tables(html.parser.HTMLParser):
    """The tables of a page, its drawing, and what is open at its end."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.tables, self.lanes, self.open, self.table, self.cell, self.wrong = {}, [], [], None, None, []
        self.tags = collections.Counter()

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        self.tags[tag] += 1
        if tag not in ("meta", "link", "path", "br"):
            self.open.append(tag)
        if tag == "table":
            self.table = self.tables[attrs.get("id")] = []
        if tag == "tr":
            self.table.append([])
        if tag in ("td", "th"):
            self.cell = ""
        if tag == "div" and attrs.get("class") == "lane":
            self.lanes.append({})
        if tag == "path" and self.lanes and "behind" not in self.lanes[-1] and attrs.get("class") in ("worked", "waited"):
            self.lanes[-1][attrs["class"]] = attrs["d"]
        for name in attrs:
            if name.startswith("on") or name in ("src", "style", "srcset"):
                self.wrong.append(f"{tag} {name}")

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        if tag in self.open and self.open[-1] == tag:
            self.open.pop()

    def handle_endtag(self, tag):
        if not self.open or self.open.pop() != tag:
            self.wrong.append(f"{tag} ends and is not the last one that is open")
        if tag in ("td", "th"):
            self.table[-1].append(self.cell)
            self.cell = None

    def handle_data(self, data):
        if self.cell is not None:
            self.cell += data


def page_is_right(where, one, text, show):
    SEEN["page"] += 1
    for bad in (SAID, PATHS, "zqtmp", "<script", "http:", "https:", "url(", "@import", "\x1b"):
        if bad in text:
            wrong("page", f"{where}: {bad} is there")
    page = Tables()
    page.feed(text)
    page.close()
    if page.open or page.wrong:
        wrong("page", f"{where}: open {page.open} wrong {page.wrong[:5]}")
    if len(page.lanes) != len(one.agents):
        wrong("page", f"{where}: {len(page.lanes)} lines for {len(one.agents)} agents")
    first = text.index("<dl"), text.index('id="timeline"'), text.index("<table")
    if list(first) != sorted(first):
        wrong("page", f"{where}: the numbers, the drawing and the tables are in another order")
    want = sum(len(union(agent["stretches"])) for agent in one.agents)
    if len(page.tables.get("stretches", [])) - 1 != want:
        wrong("page", f"{where}: {len(page.tables.get('stretches', [])) - 1} stretches in the table and not {want}")
    if len(page.tables["path"]) - 1 != len(show["path"]) or len(page.tables["agents"]) - 1 != len(one.agents):
        wrong("page", f"{where}: the path or the agents are not whole")
    if len(page.tables.get("rounds", [0])) - 1 != len(show["by_round"]):
        wrong("page", f"{where}: the rounds are not whole")
    # What the end waited for is inside of what was worked, and both are in the drawing.
    bar = re.compile(r"M(\d+) 3H(\d+)V17H(\d+)Z")
    for lane, agent in zip(page.lanes, show["by_agent"]):
        worked = [(int(a), int(b)) for a, b, _ in bar.findall(lane["worked"])]
        waited = [(int(a), int(b)) for a, b, _ in bar.findall(lane["waited"])]
        if not worked or bool(waited) != bool(agent["path_ms"]):
            wrong("page", f"{where}: a line without what it says: {lane}")
        for a, b in waited:
            if not any(x - 16 <= a and b <= y + 16 for x, y in union(worked)):
                wrong("page", f"{where}: {a} to {b} was waited for and not worked: {worked}")


# ---------------------------------------------------------------------------------------------- by hand


def world(name):
    home = os.path.join(TOP, name)
    projects = os.path.join(home, ".claude", "projects")
    os.makedirs(projects, exist_ok=True)
    return home, projects


def text_of(words):
    return {"type": "text", "text": f"{SAID} {words}"}


def tool(name, call, **more):
    return {"type": "tool_use", "id": call, "name": name, "input": {"prompt": SAID, **more}}


OPUS, SONNET, HAIKU = PRICES
SHOP = f"/home/{PATHS}/shop"


def new(sid, cwd=SHOP):
    return Session(random.Random(1), sid, cwd, [OPUS])


def by_hand():
    """A session whose numbers I have worked out on paper, on both sides of midnight in Madrid."""
    home, projects = world("hand")
    zero = ms_of("2026-11-29T22:59:50.000Z")
    s = new("aaaa1111-0000-4000-8000-000000000001")
    at = lambda seconds: zero + round(seconds * 1000)
    s.main = [
        s.person(at(0), "typed"),
        s.answer(at(4), "m1", OPUS, (10, 5, 20_000, 1000, 2000), {"type": "thinking", "thinking": SAID}, effort="high"),
        s.answer(at(6), "m1", OPUS, (10, 5, 20_000, 1000, 2000), tool("Agent", "tA"), effort="high"),
        s.answer(at(6.5), "m1", OPUS, (10, 5, 20_000, 1000, 2000), tool("Agent", "tB"), effort="high"),
        s.answer(at(6.7), "m1", OPUS, (10, 500, 20_000, 1000, 2000), tool("Bash", "tC"), effort="high"),
        s.results(at(9.7), [("tC", True)]),
        s.results(at(36), [("tA", False)]),
        s.results(at(66.5), [("tB", False)]),
        s.answer(at(70), "m2", OPUS, (5, 100, 30_000, 700, 0), text_of("done"), effort="high"),
        s.person(at(1000), "queued"),
        s.answer(at(1010), "m3", SONNET, (50_000, 1000, 0, 0, 0), text_of("done"), effort="high"),
        s.person(at(1500), "sdk"),
        s.stopped(at(1501)),
    ]
    say = lambda t, mid, block, agent: s.answer(at(t), mid, HAIKU, (100, 10, 0, 0, 0), block, agent, "low")
    meta = lambda kind, name, call, depth=1, **more: {
        "agentType": kind, "description": name, "toolUseId": call, "spawnDepth": depth, "effort": "low", **more}
    s.agents = {
        "a1": {"meta": meta("Explore", "Look for it", "tA"), "lines": [
            s.task(at(6.1), "a1"), say(10.1, "a1m1", tool("Read", "tR"), "a1"), s.results(at(10.6), [("tR", False)], "a1"),
            say(35.9, "a1m2", text_of("x"), "a1")]},
        "b2": {"meta": meta("general-purpose", "Change it", "tB"), "lines": [
            s.task(at(6.6), "b2"), say(20, "b2m1", tool("Agent", "tD"), "b2"), s.results(at(50), [("tD", False)], "b2"),
            say(66.4, "b2m2", text_of("x"), "b2")]},
        "d4": {"meta": meta("Explore", "Count", "tD", 2, parentAgentId="b2"), "lines": [
            s.task(at(20.1), "d4"), say(49.9, "d4m1", text_of("x"), "d4")]},
    }
    s.write(projects, spoil=False)
    how = {"home": home, "zone": "Europe/Madrid"}
    [got] = rows("show", "aaaa", **how)
    # 80 s of work in 1010 s. m1: 0.00004+0.01+0.004+0.005+0.016. m2: 0.00002+0.002+0.006+0.0035. m3: 0.1+0.01.
    # Each one of Haiku: 0.0001+0.00005, and there are five.
    m1, m2, m3, h = 0.03504, 0.01152, 0.11, 0.00015
    same("hand", "whole", got, {
        "session": s.sid, "project": "shop", "started": "2026-11-29T22:59:50.000Z", "ended": "2026-11-29T23:16:40.000Z",
        "elapsed_ms": 1_010_000, "working_ms": 80_000, "waiting_ms": 930_000, "rounds": 3, "agents": 3, "requests": 8,
        "tokens": {"input": 50_515, "output": 1650, "cache_read": 50_000, "cache_write_5m": 1700, "cache_write_1h": 2000},
        "cost_usd": m1 + m2 + m3 + 5 * h, "cost_known_usd": m1 + m2 + m3 + 5 * h, "no_price": [], "broken_lines": 0,
        "path": [{"agent": who, "started": iso(at(begin)), "ms": round(ms)} for who, begin, ms in (
            ("main", 0, 6700), ("b2", 6.7, 13_400), ("d4", 20.1, 29_800), ("b2", 49.9, 16_500), ("main", 66.4, 3600),
            ("main", 1000, 10_000))],
        "by_round": [
            {"n": 1, "started": iso(at(0)), "ended": iso(at(1000)), "working_ms": 70_000, "requests": 7, "cost_usd": m1 + m2 + 5 * h},
            {"n": 2, "started": iso(at(1000)), "ended": iso(at(1500)), "working_ms": 10_000, "requests": 1, "cost_usd": m3},
            {"n": 3, "started": iso(at(1500)), "ended": iso(at(1500)), "working_ms": 0, "requests": 0, "cost_usd": 0.0}],
        "by_tool": [
            {"tool": "Agent", "calls": 3, "failed": 0, "unfinished": 0, "total_ms": 30_000 + 60_000 + 30_000, "longest_ms": 60_000},
            {"tool": "Bash", "calls": 1, "failed": 1, "unfinished": 0, "total_ms": 3000, "longest_ms": 3000},
            {"tool": "Read", "calls": 1, "failed": 0, "unfinished": 0, "total_ms": 500, "longest_ms": 500}],
    })
    same("hand", "agents", {a["agent"]: a for a in got["by_agent"]}, {
        "main": {"type": "main", "name": None, "parent": None, "effort": "high", "stretches": 2, "working_ms": 80_000, "requests": 3, "tools": 3},
        "a1": {"type": "Explore", "name": "Look for it", "parent": "main", "effort": "low", "stretches": 1, "working_ms": 29_800, "requests": 2, "tools": 1},
        "b2": {"type": "general-purpose", "name": "Change it", "parent": "main", "stretches": 1, "working_ms": 59_800, "requests": 2, "tools": 1},
        "d4": {"type": "Explore", "name": "Count", "parent": "b2", "stretches": 1, "working_ms": 29_800, "requests": 1, "tools": 0}})
    # At once, piece by piece: main; a1 and main; b2 too; d4 too; without a1; without d4; main; nobody; main.
    pieces = {1: 6100 + 3600 + 10_000, 2: 500 + 16_500, 3: 13_500 + 14_000, 4: 15_800}
    same("hand", "at once", got["at_once"], {"most": 4, "ms": {"0": 930_000, **{str(n): ms for n, ms in pieces.items()}}})
    days = rows("cost", "--by", "day", **how)
    # Midnight in Madrid is at second 10: m1 begins at 4 s, and all the rest is of the day after.
    same("hand", "days", {d["key"]: d for d in days}, {
        "2026-11-29": {"sessions": 1, "requests": 1, "cost_usd": m1},
        "2026-11-30": {"sessions": 1, "requests": 7, "cost_usd": m2 + m3 + 5 * h}})
    same("hand", "agents", {d["key"]: d for d in rows("cost", "--by", "agent", **how)}, {
        "main": {"requests": 3, "cost_usd": m1 + m2 + m3}, "Explore": {"requests": 3, "cost_usd": 3 * h},
        "general-purpose": {"requests": 2, "cost_usd": 2 * h}})
    return home


def ways_to_wait():
    """Who the end waited for, when it can be worked out by hand."""

    def ask(name, main, agents, want, **more):
        home, projects = world(f"wait-{name}")
        s = new("bbbb1111-0000-4000-8000-000000000002")
        t0 = ms_of("2026-11-01T10:00:00.000Z")
        at = lambda seconds: t0 + round(seconds * 1000)
        lines = {None: s.main}
        for agent, (call, parent) in agents.items():
            meta = {"agentType": "Explore", "description": agent, "toolUseId": call, "spawnDepth": 2 if parent else 1}
            if parent:
                meta["parentAgentId"] = parent
            s.agents[agent] = {"meta": meta, "lines": []}
            lines[agent] = s.agents[agent]["lines"]
        for n, (who, seconds, what, *rest) in enumerate(main):
            make = {
                "person": lambda: s.person(at(seconds), "typed"), "task": lambda: s.task(at(seconds), who),
                "says": lambda: s.answer(at(seconds), f"m{n}", OPUS, (1, 1, 0, 0, 0), text_of("x"), who),
                "uses": lambda: s.answer(at(seconds), f"m{n}", OPUS, (1, 1, 0, 0, 0), tool(rest[0], rest[1], run_in_background=len(rest) > 2), who),
                "result": lambda: s.results(at(seconds), [(call, False) for call in rest], who),
                "notice": lambda: s.notice(at(seconds), who), "later": lambda: s.later(at(seconds), who),
                "stopped": lambda: s.stopped(at(seconds), who),
            }[what]
            lines[who].append(make())
        s.write(projects, spoil=False)
        [got] = rows("show", "bbbb", home=home)
        have = [(step["agent"], (ms_of(step["started"]) - t0) / 1000, step["ms"] / 1000) for step in got["path"]]
        SEEN["waits"] += 1
        if have != [(who, float(begin), float(long)) for who, begin, long in want]:
            wrong("waits", f"{name}: {have} and not {want}")
        for key, value in more.items():
            if got[key] != value:
                wrong("waits", f"{name}: {key} is {got[key]} and not {value}")
        return got

    ask("one after another", [
        (None, 0, "person"), (None, 5, "uses", "Agent", "a"), ("a1", 5, "task"), ("a1", 20, "says"), (None, 20, "result", "a"),
        (None, 25, "uses", "Agent", "b"), ("b1", 25, "task"), ("b1", 60, "says"), (None, 60, "result", "b"), (None, 62, "says"),
    ], {"a1": ("a", None), "b1": ("b", None)},
        [("main", 0, 5), ("a1", 5, 15), ("main", 20, 5), ("b1", 25, 35), ("main", 60, 2)], working_ms=62_000)
    ask("two inside of one", [
        (None, 0, "person"), (None, 5, "uses", "Agent", "a"), ("a1", 5, "task"), ("a1", 8, "uses", "Agent", "c"),
        ("a1", 8, "uses", "Agent", "d"), ("c1", 8, "task"), ("d1", 8, "task"), ("d1", 30, "says"), ("c1", 40, "says"),
        ("a1", 30, "result", "d"), ("a1", 40, "result", "c"), ("a1", 45, "says"), (None, 45, "result", "a"), (None, 50, "says"),
    ], {"a1": ("a", None), "c1": ("c", "a1"), "d1": ("d", "a1")},
        [("main", 0, 5), ("a1", 5, 3), ("c1", 8, 32), ("a1", 40, 5), ("main", 45, 5)], working_ms=50_000)
    ask("behind, and the main one does nothing", [
        (None, 0, "person"), (None, 5, "uses", "Agent", "a", "behind"), ("a1", 5, "task"), (None, 5.05, "result", "a"), (None, 7, "says"),
        ("a1", 30, "says"), (None, 30.1, "notice"), (None, 35, "says"),
    ], {"a1": ("a", None)}, [("main", 0, 7), ("a1", 7, 23), ("main", 30.1, 4.9)], working_ms=34_900, waiting_ms=100)
    ask("a tool of the main one ends after the agent", [
        (None, 0, "person"), (None, 5, "uses", "Agent", "a"), (None, 5, "uses", "Bash", "x"), ("a1", 5, "task"), ("a1", 20, "says"),
        (None, 20, "result", "a"), (None, 40, "result", "x"), (None, 41, "says"),
    ], {"a1": ("a", None)}, [("main", 0, 5), ("a1", 5, 15), ("main", 20, 21)], working_ms=41_000)
    ask("one that works again hours later", [
        (None, 0, "person"), (None, 5, "uses", "Agent", "a"), ("a1", 5, "task"), ("a1", 20, "says"), (None, 20, "result", "a"),
        (None, 22, "says"), (None, 7200, "person"), (None, 7205, "uses", "SendMessage", "m"), (None, 7205.1, "result", "m"),
        ("a1", 7205.1, "later"), (None, 7206, "says"), ("a1", 7230, "says"), (None, 7230, "notice"), (None, 7240, "says"),
    ], {"a1": ("a", None)},
        [("main", 0, 5), ("a1", 5, 15), ("main", 20, 2), ("main", 7200, 6), ("a1", 7206, 24), ("main", 7230, 10)],
        working_ms=62_000, rounds=2)
    ask("nobody answers what it launched", [
        (None, 0, "person"), (None, 5, "uses", "Agent", "a"), ("a1", 5, "task"), ("a1", 20, "says"), (None, 21, "stopped"),
        (None, 50, "person"), (None, 55, "says"),
    ], {"a1": ("a", None)}, [("main", 0, 5), ("a1", 5, 15), ("main", 50, 5)], working_ms=25_000)


def odd_things():
    """What can be odd in the files, one thing at once."""
    t0 = ms_of("2026-11-01T10:00:00.000Z")
    at = lambda seconds: t0 + round(seconds * 1000)

    def ask(name, change, want, agents=None, **more):
        home, projects = world(f"odd-{name}")
        s = new("cccc1111-0000-4000-8000-000000000003")
        say = lambda t, mid, agent=None: s.answer(at(t), mid, OPUS, (10, 1, 0, 0, 0), text_of("x"), agent)
        s.main = [s.person(at(0), "typed"), say(10, "m1"), *change(s, say), say(110, "m2")]
        s.agents = agents(s, say) if agents else {}
        s.write(projects, spoil=False)
        [got] = rows("show", "cccc", home=home) or [None]
        SEEN["odd"] += 1
        have = {key: got[key] for key in want if key in got}
        have.update({key: got["by_agent"][0][key] for key in ("stretches",) if key in want})
        if have != want:
            wrong("odd", f"{name}: {have} and not {want}")
        return got

    user = lambda s, t, text, **more: s.base("user", at(t), message={"role": "user", "content": text}, **more)
    goes_on = {"rounds": 1, "working_ms": 110_000, "stretches": 1}
    begins = {"rounds": 2, "working_ms": 20_000, "stretches": 2}
    other = {"rounds": 1, "working_ms": 20_000, "stretches": 2}
    ask("typed command", lambda s, say: [user(s, 100, "<command-name>/x</command-name>", promptSource="typed")], begins)
    ask("command", lambda s, say: [user(s, 100, "<command-name>/x</command-name>")], goes_on)
    ask("caveat", lambda s, say: [user(s, 100, "<local-command-caveat>x</local-command-caveat>")], goes_on)
    ask("stdout", lambda s, say: [user(s, 100, "<local-command-stdout>x</local-command-stdout>")], goes_on)
    ask("meta typed", lambda s, say: [user(s, 100, "x", promptSource="typed", isMeta=True)], goes_on)
    ask("interrupted typed", lambda s, say: [user(s, 100, [{"type": "text", "text": "[Request interrupted by user]"}], promptSource="typed")], goes_on)
    ask("typed text that says that", lambda s, say: [user(s, 100, "[Request interrupted by user] why?", promptSource="typed")], begins)
    ask("image alone", lambda s, say: [user(s, 100, [{"type": "image", "source": {}}], promptSource="typed")], begins)
    ask("notice", lambda s, say: [s.notice(at(100))], other)
    ask("peer", lambda s, say: [s.peer(at(100))], other)
    ask("peer without meta", lambda s, say: [user(s, 100, "x", origin={"kind": "peer"})], other)
    ask("compact", lambda s, say: [s.base("system", at(99), subtype="compact_boundary"), user(s, 100, "x", isCompactSummary=True)], goes_on)
    ask("synthetic", lambda s, say: [s.person(at(100)), s.synthetic(at(105))], {"rounds": 2, "working_ms": 20_000, "requests": 2, "no_price": []})
    ask("two messages at once", lambda s, say: [s.person(at(100)), s.person(at(101))], {"rounds": 3, "working_ms": 19_000, "stretches": 2})
    got = ask("a tool that goes on", lambda s, say: [s.answer(at(11), "m1", OPUS, (10, 1, 0, 0, 0), tool("Bash", "x")), s.person(at(100))],
              {"rounds": 2, "working_ms": 21_000, "stretches": 2})
    same("odd", "a tool that goes on", got["by_tool"][0], {"tool": "Bash", "calls": 1, "unfinished": 1, "failed": 0, "total_ms": 0})
    got = ask("two results in a line", lambda s, say: [
        s.answer(at(11), "m1", OPUS, (10, 1, 0, 0, 0), tool("Bash", "x")), s.answer(at(12), "m1", OPUS, (10, 1, 0, 0, 0), tool("Bash", "y")),
        s.results(at(20), [("x", True), ("y", False)])], {"working_ms": 110_000, "requests": 2})
    same("odd", "two results in a line", got["by_tool"][0], {"calls": 2, "failed": 1, "unfinished": 0, "total_ms": 17_000, "longest_ms": 9000})
    got = ask("a result in the middle of an answer", lambda s, say: [
        s.answer(at(11), "m1", OPUS, (10, 1, 0, 0, 0), tool("Bash", "x")), s.results(at(12), [("x", False)]),
        s.answer(at(13), "m1", OPUS, (10, 77, 0, 0, 0), tool("Read", "y")), s.results(at(20), [("y", False)])],
        {"working_ms": 110_000, "requests": 2, "stretches": 1})
    same("odd", "a result in the middle", got, {"tokens": {"input": 20, "output": 78}})
    same("odd", "a result in the middle", {one["tool"]: one["total_ms"] for one in got["by_tool"]}, {"Bash": 1000, "Read": 7000})
    got = ask("the clock goes back", lambda s, say: [s.person(at(100)), say(105, "m1b"), s.answer(at(60), "m1c", OPUS, (10, 1, 0, 0, 0), text_of("x")), s.person(at(108))],
              {"rounds": 3, "elapsed_ms": 110_000})
    if got["working_ms"] + got["waiting_ms"] != got["elapsed_ms"] or sum(p["ms"] for p in got["path"]) != got["working_ms"] \
            or sum(got["at_once"]["ms"].values()) != got["elapsed_ms"] or sum(r["working_ms"] for r in got["by_round"]) != got["working_ms"]:
        wrong("odd", f"the clock goes back: {json.dumps(got)[:900]}")
    print("# the clock goes back", json.dumps({k: got[k] for k in ("elapsed_ms", "working_ms", "waiting_ms", "by_round", "path")}))
    # The same request in two subagents, and in the main one: once, in the first.
    twice = lambda s, say: {
        "a1": {"meta": None, "lines": [s.task(at(20), "a1"), say(30, "same", "a1"), say(31, "m1", "a1")]},
        "a2": {"meta": None, "lines": [s.task(at(21), "a2"), say(30, "same", "a2"), say(40, "own", "a2")]}}
    got = ask("a request in many files", lambda s, say: [], {"requests": 4, "agents": 2}, twice)
    same("odd", "a request in many files", {a["agent"]: a["requests"] for a in got["by_agent"]}, {"main": 2, "a1": 1, "a2": 1})
    # A person writes while Claude works: as Claude Code 2.1.358 leaves it, if this is so.
    queued = lambda s, say: [
        s.answer(at(11), "m1", OPUS, (10, 1, 0, 0, 0), tool("Bash", "x")), s.results(at(50), [("x", False)]),
        s.base("attachment", at(30), attachment={"type": "queued_command", "prompt": SAID, "commandMode": "prompt"})]
    got = ask("queued attachment", queued, {"working_ms": 110_000})
    print("# a line `attachment` of a message in the queue:", json.dumps({k: got[k] for k in ("rounds", "working_ms")}))
    # Lines of an old version.
    home, projects = world("odd-old")
    s = new("cccc2222-0000-4000-8000-000000000003")
    s.main = [user(s, 0, f"{SAID} go"), s.answer(at(10), "m1", OPUS, (10, 1, 0, 0, 0), text_of("x")), user(s, 100, f"{SAID} more"),
              s.answer(at(110), "m2", OPUS, (10, 1, 0, 0, 0), text_of("x"))]
    s.write(projects, spoil=False)
    print("# lines of an old version", json.dumps(rows("list", home=home)))
    print(run("list", home=home)[1])


def dump(name, text):
    packed = base64.b64encode(gzip.compress(text.encode(), 9)).decode()
    for at in range(0, len(packed), 900):
        print(f"DUMP {name} {packed[at:at + 900]}")


def said(title, *args, **more):
    code, out, err = run(*args, **more)
    print(f"\n$ cc-past {' '.join(args)}    # {title}\n{out}", end="")
    if err:
        print("".join(f"  stderr| {line}\n" for line in err.splitlines()), end="")
    print(f"  = {code}, the widest line has {max(map(len, out.splitlines()), default=0)}")
    return code, out, err


LAB = lab()


# ---------------------------------------------------------------------------------------------- what is damaged


def damage(rng, lines):
    """What can happen to a file: the clock goes back, lines are lost, are there twice, or say something else."""
    lines = [copy.deepcopy(line) for line in lines]
    how = rng.random()
    if how < 0.4 and len(lines) > 3:
        at, back = rng.randrange(1, len(lines)), rng.choice([500, 60_000, 7_200_000])
        for line in lines[at:]:
            if "timestamp" in line:
                line["timestamp"] = iso(ms_of(line["timestamp"]) - back)
    if rng.random() < 0.4:
        lines = [line for line in lines if rng.random() > 0.07] or lines[:1]
    if rng.random() < 0.3:
        lines = [line for line in lines for _ in range(1 + (rng.random() < 0.1))]
    if rng.random() < 0.3 and len(lines) > 2:
        at = rng.randrange(len(lines) - 1)
        lines[at], lines[at + 1] = lines[at + 1], lines[at]
    odd = [None, 7, -7.5, 1e300, True, "", [], {}, [None, 7, "x", {}], {"type": 5}, "2026-10-20T10:00:00+05:00", "-1", SAID + " two words",
           "0001-01-01T00:00:00Z", "9999-12-31T23:59:59.999Z", 18446744073709551615, "\ud83d"]
    for _ in range(rng.choice([0, 0, 1, 3, 8])):
        line = rng.choice(lines)
        place = rng.choice([line, line.get("message") if isinstance(line.get("message"), dict) else line])
        if isinstance(place.get("usage"), dict) and rng.random() < 0.5:
            place = place["usage"]
        elif isinstance(place.get("content"), list) and rng.random() < 0.4:
            place = rng.choice([one for one in place["content"] if isinstance(one, dict)] or [place])
        # The folder where it worked and the effort are said as they are: that is tried apart.
        keys = [key for key in place if key not in ("cwd", "effort", "agentType", "description")]
        if keys:
            place[rng.choice(keys)] = rng.choice(odd)
    return lines


def chaos(seed):
    """Whatever is in the files, what comes out agrees with itself, and nothing that was said is in it."""
    rng = random.Random(1_000_000 + seed)
    home, projects = world(f"chaos{seed}")
    how = {"home": home, "zone": rng.choice(ZONES)}
    ids = []
    for _ in range(3):
        sid = f"{rng.getrandbits(32):08x}-0000-4000-8000-{rng.getrandbits(48):012x}"
        one = Session(rng, sid, rng.choice([f"/home/{PATHS}/{NAMED}-shop", "/", f"C:\\{PATHS}\\{NAMED}-win"]), list(PRICES), 6)
        one.live(ms_of("2026-10-20T00:00:00.000Z") + rng.randint(0, 86_400_000), rng.randint(1, 4))
        one.main = damage(rng, one.main)
        for about in one.agents.values():
            about["lines"] = damage(rng, about["lines"])
            if about["meta"] and rng.random() < 0.2:
                about["meta"][rng.choice(["toolUseId", "spawnDepth", "parentAgentId"])] = rng.choice([None, 7, [], "a" * 16])
        one.write(projects)
        ids.append(sid)
    where = f"chaos {seed}"
    all = {one["session"]: one for one in rows("list", **how)}
    known = lambda one, *names: builtins.all(one[name] is not None for name in names)
    for sid in ids:
        [got] = rows("show", sid, **how) or [None]
        if got is None:
            continue
        SEEN["chaos"] += 1
        shape(where, got)
        bad = []
        if sid in all and any(got[key] != value for key, value in all[sid].items()):
            bad.append("list and show do not say the same")
        if known(got, "elapsed_ms", "working_ms", "waiting_ms"):
            if got["elapsed_ms"] != got["working_ms"] + got["waiting_ms"]:
                bad.append("elapsed is not working and waiting")
            if sum(step["ms"] for step in got["path"]) != got["working_ms"]:
                bad.append("the path is not what it worked")
            if sum(got["at_once"]["ms"].values()) != got["elapsed_ms"]:
                bad.append("at_once is not elapsed")
            if len(got["by_round"]) != got["rounds"]:
                bad.append("rounds")
            if sum(one["working_ms"] for one in got["by_round"]) > got["working_ms"]:
                bad.append("the rounds worked for longer than the session")
            if sum(one["path_ms"] or 0 for one in got["by_agent"]) != got["working_ms"]:
                bad.append("path_ms is not what it worked")
            ended = None
            for step in got["path"]:
                begin = ms_of(step["started"])
                if ended is not None and begin < ended:
                    bad.append("the path is on top of itself")
                ended = begin + step["ms"]
        for key in ("requests",):
            if sum(one[key] for one in got["by_agent"]) != got[key]:
                bad.append(f"{key} of the agents")
        for kind in KINDS:
            if got["tokens"][kind] < 1 << 60 and sum(one["tokens"][kind] for one in got["by_agent"]) != got["tokens"][kind]:
                bad.append(f"tokens {kind}")
        if any(one["ms"] <= 0 for one in got["path"]):
            bad.append("an empty piece")
        if bad:
            wrong("chaos", f"{where} {sid[:8]}: {bad}")
    sums = {}
    for by in ("day", "project", "model", "agent"):
        groups = rows("cost", "--by", by, **how)
        sums[by] = (sum(one["requests"] for one in groups), sum(one["tokens"]["output"] for one in groups))
    if len(set(sums.values())) > 1 and max(one[1] for one in sums.values()) < 1 << 60:
        wrong("chaos", f"{where}: {sums}")
    out = os.path.join(TOP, f"chaos{seed}.html")
    run("compare", ids[0], ids[1], **how)
    code, _, _ = run("page", ids[2], "--out", out, **how)
    if code == 0:
        with open(out) as file:
            text = file.read()
        if SAID in text or PATHS in text:
            wrong("PRIVATE", f"{where}: the page")
    for name in (["list"], ["show", ids[0]], ["cost", "--by", "agent"]):
        run(*name, "--no-names", **how)
        run(*name, "--no-names", "--json", **how)
    shutil.rmtree(home)


def together(work, all, workers=4):
    """Does it with all of them, several at once, and puts together what was wrong."""
    with multiprocessing.get_context("fork").Pool(workers) as pool:
        for bad, seen in pool.imap_unordered(functools.partial(alone, work), all):
            for kind, texts in bad.items():
                WRONG.setdefault(kind, []).extend(texts)
            SEEN.update(seen)


def alone(work, one):
    WRONG.clear()
    SEEN.clear()
    try:
        {"fuzz": lambda: fuzz(one, one % 3 == 0), "chaos": lambda: chaos(one)}[work]()
    except Exception:
        wrong("probe", f"{work} {one}: {traceback.format_exc()[-900:]}")
    return dict(WRONG), collections.Counter(SEEN)


# ---------------------------------------------------------------------------------------------- what is not a session


def broken_things():
    """Files that are not as they should: what the answer says, and what it says of them."""
    t0 = ms_of("2026-11-01T10:00:00.000Z")
    line = lambda s, at, mid: json.dumps(s.answer(t0 + at, mid, OPUS, (10, 1, 0, 0, 0), text_of("x")))

    def one(name, spoil, **want):
        home, projects = world(f"broken-{name}".replace(" ", "-"))
        s = new("dddd1111-0000-4000-8000-000000000004")
        whole = [json.dumps(s.person(t0, "typed")), line(s, 5000, "m1"), line(s, 9000, "m2")]
        folder = os.path.join(projects, munge(s.cwd))
        os.makedirs(folder)
        with open(os.path.join(folder, s.sid + ".jsonl"), "wb") as file:
            file.write(spoil(whole))
        got = rows("list", home=home)
        SEEN["broken"] += 1
        have = {key: got[0][key] for key in want} if got else {}
        if have != want:
            wrong("broken", f"{name}: {have} and not {want}")

    lines = lambda all, end="\n": ("\n".join(all) + end).encode()
    fine = {"broken_lines": 0, "requests": 2, "working_ms": 9000}
    one("whole", lambda all: lines(all), **fine)
    one("no end of line", lambda all: lines(all, ""), **fine)
    one("half at the end", lambda all: lines(all) + all[1].encode()[:200], **fine)
    one("half in an accent", lambda all: lines(all) + '{"type":"user","x":"añ'.encode()[:-1], **fine)
    one("half with an end of line", lambda all: lines(all) + all[1].encode()[:200] + b"\n", **{**fine, "broken_lines": 1})
    one("half in the middle", lambda all: lines([all[0], all[1], all[1][:100], all[2]]), **{**fine, "broken_lines": 1})
    one("two in one line", lambda all: (all[0] + "\n" + all[1][:100] + all[2] + "\n").encode(), broken_lines=1, requests=0)
    one("empty lines", lambda all: lines([all[0], "", "   ", all[1], "\t", all[2], ""]), **fine)
    one("windows", lambda all: "\r\n".join(all + [""]).encode(), **fine)
    one("mark of utf-8", lambda all: b"\xef\xbb\xbf" + lines(all), requests=2)
    one("not utf-8", lambda all: lines(all[:2]) + b'{"type":"system","content":"\xff\xfe"}\n' + lines(all[2:]), requests=2, working_ms=9000)
    one("zeros at the end", lambda all: lines(all) + b"\0" * 5000, requests=2, working_ms=9000)
    one("zeros in the middle", lambda all: lines(all[:2]) + b"\0" * 5000 + b"\n" + lines(all[2:]), **{**fine, "broken_lines": 1})
    one("half an emoji", lambda all: lines([all[0], all[1].replace("zqsaid", "\\ud83d zqsaid"), all[2]]), **fine)
    one("others", lambda all: lines([all[0], "[1]", all[1], "null", '"x"', "7", all[2]]), **{**fine, "broken_lines": 4})

    home, projects = world(f"files-{PATHS}")
    shop = os.path.join(projects, munge(SHOP))
    for number in range(1, 4):
        s = Session(random.Random(number + 40), f"eeee{number}111-0000-4000-8000-00000000000{number}", SHOP, [OPUS])
        s.live(t0 + number * 86_400_000, 2)
        s.write(projects, spoil=False)
    touch = lambda path, text=b"": (os.makedirs(os.path.dirname(path), exist_ok=True), open(path, "wb").write(text))
    touch(os.path.join(shop, "empty.jsonl"))
    touch(os.path.join(shop, "noise.jsonl"), b'{"type":"summary","summary":"zqsaid"}\n{"type":"mode","mode":"zqsaid"}\n')
    os.makedirs(os.path.join(shop, "folder.jsonl"))
    os.mkfifo(os.path.join(shop, "pipe.jsonl"))
    os.symlink(os.path.join(shop, "nowhere.jsonl"), os.path.join(shop, "link.jsonl"))
    os.symlink(projects, os.path.join(shop, "around"))
    touch(os.path.join(shop, "closed.jsonl"), json.dumps(s.person(t0, "typed")).encode())
    os.chmod(os.path.join(shop, "closed.jsonl"), 0)
    touch(os.path.join(shop, "agent-old1.jsonl"), json.dumps(s.task(t0, "old1")).encode())
    touch(os.path.join(shop, "memory", "MEMORY.md"), b"zqsaid")
    touch(os.path.join(projects, ".DS_Store"), b"x")
    touch(os.path.join(projects, "history.jsonl.bak"), b"x")
    closed = os.path.join(projects, f"-home-{PATHS}-closed")
    os.makedirs(closed)
    os.chmod(closed, 0)
    only = os.path.join(shop, "ffff1111-0000-4000-8000-000000000009", "subagents")
    a = new("ffff1111-0000-4000-8000-000000000009")
    touch(os.path.join(only, "agent-x9.jsonl"), "\n".join(json.dumps(x) for x in [
        a.task(t0, "x9"), a.answer(t0 + 5000, "mx", OPUS, (10, 1, 0, 0, 0), text_of("x"), "x9")]).encode())
    # One whose agents are odd.
    odd = new("ffff2222-0000-4000-8000-000000000010")
    odd.main = [odd.person(t0, "typed"), odd.answer(t0 + 5000, "mo", OPUS, (10, 1, 0, 0, 0), text_of("x"))]
    task = [odd.task(t0 + 100, "y"), odd.answer(t0 + 900, "", OPUS, (10, 1, 0, 0, 0), text_of("x"), "y")]
    for name, meta in (("y1", None), ("y2", "{oh"), ("y3", "[]"), ("y4", '{"agentType":7,"description":[],"effort":{}}'), ("y5", "")):
        for number, x in enumerate(task):
            if "message" in x and "id" in x["message"]:
                x["message"]["id"] = f"m{name}"
        odd.agents[name] = {"lines": copy.deepcopy(task), "meta": None}
    odd.write(projects, spoil=False)
    inside = os.path.join(shop, odd.sid, "subagents")
    for name, meta in (("y2", "{oh"), ("y3", "[]"), ("y4", '{"agentType":7,"description":[],"effort":{}}'), ("y5", "")):
        touch(os.path.join(inside, f"agent-{name}.meta.json"), meta.encode())
    os.chmod(os.path.join(inside, "agent-y1.jsonl"), 0)
    os.mkfifo(os.path.join(inside, "agent-y6.jsonl"))
    touch(os.path.join(inside, "agent-y7.jsonl"))
    said("files that are not as they should", "list", home=home, timeout=20)
    said("the same", "cost", "--by", "agent", home=home, timeout=20)
    said("one whose agents are odd", "show", "ffff2", home=home, timeout=20)
    said("of which only an agent is left", "show", "ffff1", home=home, timeout=20)
    said("of which only an agent is left", "show", "ffff1", "--json", home=home, timeout=20)
    said("one that cannot be read", "show", "closed", home=home, timeout=20)
    said("one that is empty", "show", "empty", home=home, timeout=20)
    said("one that is empty, as a page", "page", "empty", "--out", "empty.html", home=home, timeout=20)
    said("one that is no session", "show", "noise", home=home, timeout=20)
    os.chmod(closed, 0o700)


def real_prices():
    """Every model of the file of prices that is delivered, with requests at both sides of what is long."""
    repo = os.getcwd()
    with open(os.path.join(repo, "prices.toml"), "rb") as file:
        table = tomllib.load(file)
    home, projects = world("prices")
    s, at = new("acac1111-0000-4000-8000-000000000005"), ms_of("2026-11-01T10:00:00.000Z")
    s.main, want = [s.person(at, "typed")], {}
    for model, price in table.items():
        want[model] = 0.0
        for tokens in ((10_000, 1000, 50_000, 3000, 7000), (100_000, 500, 0, 0, 0), (1, 900, 90_000, 5000, 5000), (0, 200_000, 100_000, 0, 0)):
            at += 1000
            s.main.append(s.answer(at, s.id("m"), model, tokens, text_of("x")))
            long = tokens[0] + tokens[2] + tokens[3] + tokens[4] > 100_000
            of = price["long"] if long and "long" in price else price
            want[model] += sum(of[kind] * n for kind, n in zip(KINDS, tokens)) / 1e6
    s.write(projects, spoil=False)
    how = {"home": home, "cwd": repo, "env": {"CC_LAB_HOME": None}}
    got = {one["key"]: one for one in rows("cost", "--by", "model", **how)}
    if set(got) != set(want):
        wrong("prices", f"{set(got) ^ set(want)}")
    for model, dollars in want.items():
        same("prices", model, got[model], {"cost_usd": dollars, "cost_known_usd": dollars, "no_price": [], "requests": 4})
    same("prices", "all", rows("list", **how)[0], {"cost_usd": sum(want.values())})
    print("# models with a price:", len(want), "of which long:", [model for model in table if "long" in table[model]])


def twice_there():
    """The same session in two folders, and one agent that begins with what another one did."""
    t0 = ms_of("2026-11-01T10:00:00.000Z")
    home, projects = world("twice")
    s = new("abab1111-0000-4000-8000-000000000005")
    s.main = [s.person(t0, "typed"), s.answer(t0 + 5000, "m1", OPUS, (10, 1, 0, 0, 0), text_of("x"))]
    s.write(projects, spoil=False)
    s.cwd = f"/home/{PATHS}/shop/tree"
    s.write(projects, spoil=False)
    said("a session that is in two folders", "list", home=home)
    said("a session that is in two folders", "show", "abab", home=home)
    said("a session that is in two folders", "cost", "--by", "project", home=home)
    print("# in JSON:", [(one["session"][:8], one["project"], one["requests"]) for one in rows("list", home=home)],
          [(one["key"], one["sessions"], one["requests"]) for one in rows("cost", "--by", "project", home=home)])

    home, projects = world("fork")
    s = new("abab2222-0000-4000-8000-000000000006")
    say = lambda t, mid, block, agent=None: s.answer(t0 + t, mid, OPUS, (10, 1, 0, 0, 0), block, agent)
    s.main = [s.person(t0, "typed"), say(1000, "m1", tool("Agent", "tA")), say(1100, "m1", tool("Agent", "tB")),
              s.results(t0 + 60_000, [("tA", False)]), s.results(t0 + 61_000, [("tB", False)]), say(62_000, "m2", text_of("x"))]
    first = [s.task(t0 + 1050, "f1"), say(5000, "f1m1", tool("Bash", "tX"), "f1"), s.results(t0 + 9000, [("tX", False)], "f1"),
             say(10_000, "f1m2", text_of("x"), "f1")]
    # The second one begins with a copy of what the first one had done, with the same names, and goes on.
    second = copy.deepcopy(first) + [s.later(t0 + 20_000, "f2"), say(30_000, "f2m1", tool("Bash", "tY"), "f2"),
                                     s.results(t0 + 40_000, [("tY", False)], "f2"), say(59_000, "f2m2", text_of("x"), "f2")]
    s.agents = {"f1": {"lines": first, "meta": {"agentType": "Explore", "description": "one", "toolUseId": "tA"}},
                "f2": {"lines": second, "meta": {"agentType": "Explore", "description": "the other", "toolUseId": "tB"}}}
    s.write(projects, spoil=False)
    [got] = rows("show", "abab2", home=home)
    print("\n# an agent that begins with the lines of another agent: requests must be 6, Bash 2 calls, 14 s")
    print(json.dumps({key: got[key] for key in ("requests", "by_tool", "working_ms", "path")}))
    print(json.dumps([{key: one[key] for key in ("agent", "working_ms", "requests", "tools", "stretches", "started")} for one in got["by_agent"]]))
    bash = next(one for one in got["by_tool"] if one["tool"] == "Bash")
    if (got["requests"], bash["calls"], bash["total_ms"]) != (6, 2, 14_000):
        wrong("copy of another agent", f"{got['requests']} requests, {bash}")
    # The same, if it is the copy of an agent that launched it, as those are born: with the answer that did it.
    home, projects = world("fork-of-an-agent")
    s = new("abab3333-0000-4000-8000-000000000006")
    s.main = [s.person(t0, "typed"), say(1000, "m1", tool("Agent", "tA")), s.results(t0 + 60_000, [("tA", False)]), say(62_000, "m2", text_of("x"))]
    launch = say(5000, "f1m1", tool("Agent", "tF"), "f1")
    first = [s.task(t0 + 1050, "f1"), launch, s.results(t0 + 41_000, [("tF", False)], "f1"), say(50_000, "f1m2", text_of("x"), "f1")]
    born = s.results(t0 + 5010, [("tF", False)], "f2")
    born["message"]["content"].append({"type": "text", "text": f"{SAID} your task"})
    second = [{**copy.deepcopy(launch), "uuid": "another", "agentId": "f2"}, born, say(20_000, "f2m1", tool("Bash", "tY"), "f2"),
              s.results(t0 + 30_000, [("tY", False)], "f2"), say(40_000, "f2m2", text_of("x"), "f2")]
    s.agents = {"f1": {"lines": first, "meta": {"agentType": "general-purpose", "description": "one", "toolUseId": "tA"}},
                "f2": {"lines": second, "meta": {"agentType": "fork", "description": "the other", "toolUseId": "tF", "parentAgentId": "f1", "spawnDepth": 2}}}
    s.write(projects, spoil=False)
    [got] = rows("show", "abab3", home=home)
    same("copy of an agent that launched it", "f2", got, {"requests": 6, "working_ms": 62_000})
    same("copy of an agent that launched it", "f2", {one["agent"]: one for one in got["by_agent"]}, {
        "main": {"requests": 2, "tools": 1}, "f1": {"requests": 2, "tools": 1, "working_ms": 48_950},
        "f2": {"requests": 2, "tools": 1, "working_ms": 34_990, "stretches": 1, "started": iso(t0 + 5010), "parent": "f1"}})
    same("copy of an agent that launched it", "tools", {one["tool"]: one for one in got["by_tool"]}, {
        "Agent": {"calls": 2, "unfinished": 0}, "Bash": {"calls": 1, "total_ms": 10_000}})


def odd_names():
    """Names that are not as somebody expects: they do no harm, and what they say of the format does not get out."""
    t0 = ms_of("2026-11-01T10:00:00.000Z")
    home, projects = world("names")
    s = new("cdcd1111-0000-4000-8000-000000000007", cwd="/home/ana/\x1b[31mred\x1b[0m\u202eevil\r\nx <script>alert(1)</script> & 'q'")
    say = lambda t, mid, block, agent=None, **more: s.answer(t0 + t, mid, OPUS, (10, 1, 0, 0, 0), block, agent, **more)
    s.main = [s.person(t0, "typed"), say(1000, "m1", tool("Agent", "tA"), effort="high"), s.results(t0 + 5000, [("tA", False)]),
              say(6000, "m2", tool("rm -rf zqsaid", "tZ")), s.results(t0 + 7000, [("tZ", True)]), say(8000, "m3", tool("Bash", "tE"))]
    s.agents = {"zq-\x1b[31m": {"lines": [s.task(t0 + 1100, "q"), say(4000, "q1", text_of("x"), "q")], "meta": {
        "agentType": "<b>type</b>\x07\n2", "description": "a\x1b]0;title\x07 \u202e very\n\nlong " + "name " * 60, "toolUseId": "tA",
        "effort": "zqsaid effort", "parentAgentId": None}},
        "ab12": {"lines": [s.task(t0 + 1200, "ab12"), say(3000, "q2", text_of("x"), "ab12")], "meta": {
            "agentType": "Explore", "description": "fine", "effort": "low", "parentAgentId": "zqsaid parent", "spawnDepth": 2}}}
    s.write(projects, spoil=False)
    wide = [("cdcd2222", "/home/ana/商店-測試"), ("cdcd3333", "/home/ana/🚀rocket"), ("cdcd4444", "/home/ana/an\u0303o"),
            ("cdcd5555", "/"), ("cdcd6666", "/home/ana/" + "x" * 90)]
    for sid, cwd in wide:
        s2 = new(f"{sid}-0000-4000-8000-000000000008", cwd=cwd)
        s2.main = [s2.person(t0, "typed"), s2.answer(t0 + 5000, sid, OPUS, (10, 1, 0, 0, 0), text_of("x"))]
        s2.write(projects, spoil=False)
    for args in (["list"], ["show", "cdcd1"], ["cost", "--by", "project"]):
        code, out, err = run(*args, home=home, clean=False)
        print(f"\n# odd names: {args}\n{out}{err}")
        if any(ord(one) < 32 and one != "\n" for one in out + err) or "\u202e" in out:
            wrong("names", f"{args}: a sign that moves the terminal is there")
        if "rm -rf" in out:
            wrong("names", f"{args}: what cannot be a name is there")
        if SAID in out:
            print("# what the file that is next to an agent says of its effort comes out as it is")
    [got] = rows("show", "cdcd1", home=home, clean=False)
    print(json.dumps({key: got[key] for key in ("project", "by_tool")}), json.dumps(got["by_agent"][1:]))
    print("# without names:", json.dumps([{key: one[key] for key in ("agent", "name", "type", "parent", "effort")} for one in
                                          rows("show", "cdcd1", "--no-names", home=home, clean=False)[0]["by_agent"]]))
    out = os.path.join(TOP, "odd.html")
    run("page", "cdcd1", "--out", out, home=home, clean=False)
    with open(out) as file:
        text = file.read()
    if "<script" in text or "<b>" in text or "\x1b" in text or "\u202e" in text:
        wrong("names", "the page has what it should not")
    dump("odd", text)


# ---------------------------------------------------------------------------------------------- as a person uses it

JOBS = ["Look for the slow test", "Write the tests of the cart", "Review the change", "Find who uses the old API",
        "Fix the date picker", "Read the docs of the payments", "Measure how long it takes to start", "Count the queries of the page",
        "Rename the module and everything that uses it, in all the packages and in their documents", "Look for the leak",
        "Update the schema", "Check the links"]


def dress(s, kinds=("general-purpose", "Explore", "code-reviewer", "Plan")):
    """Names that somebody could give."""
    for number, about in enumerate(s.agents.values()):
        if about["meta"] and "description" in about["meta"]:
            about["meta"]["description"] = JOBS[number % len(JOBS)]
        if about["meta"] and "agentType" in about["meta"]:
            about["meta"]["agentType"] = kinds[number % len(kinds)]
    return s


def demo(home, projects):
    day = ms_of("2026-12-20T08:15:00.000Z")
    make = lambda seed, sid, cwd, models, most, at, rounds: Session(random.Random(seed), sid, cwd, models, most)
    all = []
    first = Session(random.Random(42), "5f3c8a10-0000-4000-8000-0000000000a1", "/home/ana/shop", [OPUS, SONNET], 12)
    first.live(day, 5)
    all.append(first)
    all.append(first.go_on("5f3c9b20-0000-4000-8000-0000000000a2", 80_000_000, 2))
    blog = Session(random.Random(3), "77ab0c30-0000-4000-8000-0000000000a3", "/home/ana/blog", ["claude-nobody-1", HAIKU], 0)
    blog.live(day + 2 * 86_400_000, 2)
    all.append(blog)
    api = Session(random.Random(29), "c01d0c40-0000-4000-8000-0000000000a4", "/home/ana/api", [SONNET], 3)
    api.live(day + 4 * 86_400_000, 3)
    all.append(api)
    for s in all:
        dress(s).write(projects, spoil=False)
    return all


def by_eye():
    home, projects = world("demo")
    all = demo(home, projects)
    before = snapshot(os.path.join(home, ".claude"))
    how = {"home": home, "zone": "Europe/Madrid"}
    said("", "list", **how)
    said("", "list", "--project", "SHOP", "--since", "2026-12-21", "--until", "2026-12-21", "--limit", "1", **how)
    said("", "show", "5f3c8", **how)
    for by in ("day", "project", "model", "agent"):
        said("", "cost", "--by", by, **how)
    said("", "compare", "5f3c8", "5f3c9", **how)
    said("", "compare", "5f3c8", "77ab", **how)
    said("", "page", "5f3c8", "--out", "session.html", **how)
    said("", "page", "5f3c8", "--out", "session.html", "--json", **how)
    said("", "list", "--no-names", **how)
    said("", "show", "5f3c9", "--no-names", **how)
    said("", "list", "--json", "--limit", "1", **how)
    said("", "show", "c01d", "--json", **how)
    said("", "cost", "--by", "agent", "--json", "--no-names", **how)
    for name, sid in (("shop", "5f3c8"), ("api", "c01d"), ("blog", "77ab")):
        out = os.path.join(TOP, f"{name}.html")
        run("page", sid, "--out", out, **how)
        with open(out) as file:
            dump(name, file.read())
    if snapshot(os.path.join(home, ".claude")) != before:
        wrong("writes", "something changed in the folder of Claude Code")
    env = {"PATH": os.environ["PATH"], "HOME": home, "CC_LAB_HOME": LAB, "TZ": "Europe/Madrid", "TERM": "xterm-256color"}
    seen = subprocess.run(["script", "-qec", f"stty cols 100; '{BIN}' list", "/dev/null"], capture_output=True, text=True, env=env, cwd=TOP)
    plain = run("list", **how)[1]
    print("\n# in a terminal it says", "the same" if seen.stdout.replace("\r\n", "\n") == plain else repr(seen.stdout[:1500]))
    return home


def snapshot(folder):
    out = []
    for place, folders, files in os.walk(folder):
        for name in folders + files:
            about = os.lstat(os.path.join(place, name))
            out.append((os.path.relpath(os.path.join(place, name), folder), about.st_size, about.st_mtime_ns, about.st_ctime_ns, about.st_mode))
    return sorted(out)


def arguments(home):
    """Each way to ask something wrong, or in another way."""
    how = {"home": home, "zone": "Europe/Madrid"}
    projects = os.path.join(home, ".claude", "projects")
    before = snapshot(os.path.join(home, ".claude"))

    def ask(want, *args, **more):
        code, out, err = run(*args, **{**how, **more})
        SEEN["arguments"] += 1
        first = lambda text: text.strip().replace(TOP, "TOP")[:420]
        print(f"[{code}{'' if want in (code, None) else f' AND NOT {want}'}] cc-past {' '.join(args).replace(TOP, 'TOP')}"
              + (f"\n    out| {len(out.splitlines())} lines: {first(out.splitlines()[0])[:150]}" if out else "")
              + "".join(f"\n    err| {line}" for line in first(err).splitlines()))
        if want is not None and code != want:
            wrong("exit", f"{args}: {code} and not {want}")
        if code == 2 and out:
            wrong("exit", f"{args}: there is an answer and an error")
        return out, err

    print("\n# what is asked wrong")
    ask(2)
    for args in (["week"], ["show"], ["show", ""], ["show", "zz"], ["show", "5f3c"], ["show", "5f3c8", "77ab"], ["cost"], ["cost", "--by", "week"],
                 ["cost", "--by", "day", "--limit", "0"], ["list", "--since", "yesterday"], ["list", "--since", "2026-13-01"],
                 ["list", "--since", "2026-12-21", "--until", "2026-12-20"], ["list", "--limit", "0"], ["list", "--limit", "x"], ["list", "--limit", "-1"],
                 ["compare", "5f3c8"], ["compare", "5f3c", "77ab"], ["page", "5f3c8"], ["show", "5f3c8", "--limit", "1"], ["show", "5f3c8*"]):
        ask(2, *args)
    toml = os.path.join(TOP, PATHS, "p.toml")
    os.makedirs(os.path.dirname(toml), exist_ok=True)
    for text in (f"{SAID} = [", f'["{OPUS}"]\ninput = 1\n', f'["{OPUS}"]\n{SAID} = 1\n', f'["{OPUS}"]\ninput = -1\noutput = 1\ncache_read = 1\ncache_write_5m = 1\ncache_write_1h = 1\n',
                 f'["{OPUS}"]\ninput = "{SAID}"\n', "\0"):
        with open(toml, "w") as file:
            file.write(text)
        ask(2, "list", "--prices", toml)
    for path in (os.path.join(TOP, PATHS, "none.toml"), TOP, "/dev/null"):
        ask(2, "list", "--prices", path)
    with open(toml, "w") as file:
        file.write("")
    ask(0, "list", "--prices", toml)
    for path in (os.path.join(TOP, PATHS, "none"), toml, "/dev/null", ""):
        ask(2, "list", "--from", path)
    empty = os.path.join(TOP, "empty")
    os.makedirs(os.path.join(empty, ".claude", "projects"), exist_ok=True)
    nothing = os.path.join(TOP, "nothing")
    os.makedirs(nothing, exist_ok=True)
    print("\n# where there are no sessions")
    for args in (["list"], ["list", "--json"], ["cost", "--by", "day"], ["cost", "--by", "day", "--json"]):
        ask(0, *args, home=nothing)
        ask(0, *args, home=empty)
    ask(2, "show", "5f3c", home=nothing)
    ask(2, "compare", "5f3c", "5f3c", home=nothing)
    ask(0, "list", "--project", "zebra")
    ask(0, "cost", "--by", "day", "--since", "2030-01-01")
    print("\n# the same, said in other ways")
    [whole] = {run("list", "--json", **how)[1]}
    for path in (os.path.join(home, ".claude"), projects, projects + "/", os.path.join(home, ".claude", "projects", "..", "projects")):
        out, _ = ask(0, "list", "--json", "--from", path, home=nothing)
        if out != whole:
            wrong("from", path)
    ask(0, "list", "--from", os.path.join(projects, "-home-ana-shop"), home=nothing)
    ask(0, "list", "--from", ".", home=nothing, cwd=projects)
    ask(0, "list", home=nothing, env={"CLAUDE_CONFIG_DIR": os.path.join(home, ".claude")})
    ask(0, "--json", "--from", projects, "list", home=nothing)
    ask(0, "list", home=home, env={"CC_LAB_HOME": None})
    ask(0, "list", home=home, env={"CC_LAB_HOME": None}, cwd=LAB)
    ask(0, "list", home=home, env={"CC_LAB_HOME": os.path.join(TOP, "nolab")})
    ask(0, "list", "--lab", LAB, home=home, env={"CC_LAB_HOME": None})
    ask(0, "compare", "5f3c8", "5f3c8")
    ask(0, "list", "--since", "2026-12-22T00:00:00+01:00", "--until", "2026-12-25")
    ask(0, "list", zone="Nowhere/City")
    print("\n# where the page can go")
    pages = os.path.join(TOP, "pages")
    os.makedirs(pages, exist_ok=True)
    os.symlink(projects, os.path.join(pages, "in"))
    os.symlink(os.path.join(projects, "x.html"), os.path.join(pages, "link.html"))
    os.makedirs(os.path.join(pages, "closed"))
    os.chmod(os.path.join(pages, "closed"), 0o500)
    page = lambda want, out, **more: ask(want, "page", "5f3c8", "--out", out, **more)
    page(0, os.path.join(pages, "a.html"))
    page(0, os.path.join(pages, "a.html"))
    page(0, "b.html", cwd=pages)
    page(0, "../c.html", cwd=pages)
    page(None, os.path.join(pages, "link.html"))
    page(None, "a/", cwd=pages)
    for out in (pages, os.path.join(TOP, PATHS, "none", "a.html"), projects + "/a.html", os.path.join(home, ".claude", "a.html"),
                os.path.join(pages, "in", "a.html"), os.path.join(pages, "in", "..", "a.html"), os.path.join(pages, "closed", "a.html"), "/dev/null",
                "/dev/stdout", "", ".", ".."):
        page(2, out, cwd=pages)
    print(sorted(os.listdir(pages)), oct(os.stat(os.path.join(pages, "a.html")).st_mode))
    if snapshot(os.path.join(home, ".claude")) != before:
        wrong("writes", "something changed in the folder of Claude Code")
    print("\n# whoever reads goes away, or cannot keep it")
    done = subprocess.run(["bash", "-c", f"'{BIN}' show 5f3c8 | head -1; echo \"${{PIPESTATUS[0]}}\"; '{BIN}' show 5f3c8 > /dev/full; echo $?; '{BIN}' list 2>&- | wc -l; '{BIN}' list >&-; echo $?"],
                          capture_output=True, text=True, env={"PATH": os.environ["PATH"], "HOME": home, "CC_LAB_HOME": LAB}, cwd=TOP)
    print(done.stdout, done.stderr)


def helps():
    for args in (["--version"], ["--help"], ["list", "--help"], ["show", "--help"], ["cost", "--help"], ["compare", "--help"], ["page", "--help"], []):
        said("", *args)


# ---------------------------------------------------------------------------------------------- how fast

MEASURE = """
import os, subprocess, sys, time
begin = time.monotonic()
with open(os.devnull if sys.argv[1] == "-" else sys.argv[1], "wb") as out:
    child = subprocess.Popen(sys.argv[2:], stdout=out)
    _, status, use = os.wait4(child.pid, 0)
print(f"{time.monotonic() - begin:.2f} s, {use.ru_maxrss / 1024:.0f} MB, {use.ru_utime + use.ru_stime:.2f} s of processor, code {os.waitstatus_to_exitcode(status)}")
"""


def fast():
    release = os.environ["CC_PAST_RELEASE"]
    print(f"\n# how fast: {os.cpu_count()} processors")
    t0 = ms_of("2026-11-01T10:00:00.000Z")

    def lines(s, agent, at, how_many, large, small):
        """Rounds of a question, an answer that uses a tool and its result, of about this size."""
        out = []
        out.append(json.dumps(s.task(at, agent) if agent else s.person(at, "typed")))
        big, little = "x" * large, "y" * small
        for n in range(how_many):
            at += 1000
            mid, call = s.id("msg"), s.id("toolu")
            answer = s.answer(at, mid, OPUS, (10, 100, 20_000, 500, 100), tool("Bash", call), agent, "high")
            answer["message"]["content"][0]["input"] = {"command": little}
            out.append(json.dumps(answer))
            result = s.results(at + 400, [(call, False)], agent)
            result["message"]["content"][0]["content"] = big
            result["toolUseResult"] = {}
            out.append(json.dumps(result))
            if not agent and n % 50 == 49:
                at += 5000
                out.append(json.dumps(s.answer(at, s.id("msg"), OPUS, (10, 100, 20_000, 500, 100), text_of("x"))))
                at += 60_000
                out.append(json.dumps(s.person(at, "typed")))
        at += 1000
        out.append(json.dumps(s.answer(at, s.id("msg"), OPUS, (10, 100, 20_000, 500, 100), text_of("x"), agent, "high")))
        return out, at

    def put(projects, sid, main, agents=()):
        s = Session(random.Random(5), sid, "/home/ana/shop", [OPUS])
        whole, end = lines(s, None, t0, *main)
        folder = os.path.join(projects, munge(s.cwd))
        inside = os.path.join(folder, sid, "subagents")
        os.makedirs(inside if agents else folder, exist_ok=True)
        with open(os.path.join(folder, sid + ".jsonl"), "w") as file:
            file.write("\n".join(whole) + "\n")
        for n, one in enumerate(agents):
            name = f"a{n:016x}"
            text, _ = lines(s, name, t0 + 2000 + 700 * n, *one)
            with open(os.path.join(inside, f"agent-{name}.jsonl"), "w") as file:
                file.write("\n".join(text) + "\n")
            with open(os.path.join(inside, f"agent-{name}.meta.json"), "w") as file:
                json.dump({"agentType": "Explore", "description": JOBS[n % 12], "toolUseId": f"none{n}", "spawnDepth": 1}, file)

    def weigh(folder):
        return sum(os.path.getsize(os.path.join(place, name)) for place, _, files in os.walk(folder) for name in files) / 1e6

    def one(name, build, page=None):
        home, projects = world("fast")
        build(projects)
        print(f"FAST {name}: {weigh(home):.0f} MB")
        ids = sorted(x[:-6] for x in os.listdir(os.path.join(projects, "-home-ana-shop")) if x.endswith(".jsonl"))
        env = {"PATH": os.environ["PATH"], "HOME": home, "CC_LAB_HOME": LAB, "TZ": "UTC"}
        if os.path.exists("/proc/sys/vm/drop_caches"):
            subprocess.run("sync; echo 3 | sudo -n tee /proc/sys/vm/drop_caches > /dev/null", shell=True, check=False)
        html = os.path.join(TOP, "fast.html")
        for title, args in (("list, nothing in memory", ["list"]), ("list", ["list"]), ("show", ["show", ids[0]]), ("cost", ["cost", "--by", "day"]),
                            ("page", ["page", ids[0], "--out", html])):
            done = subprocess.run([sys.executable, "-c", MEASURE, "-", release, *args], capture_output=True, text=True, env=env, cwd=TOP)
            print(f"FAST   {title}: {done.stdout.strip()} {done.stderr.strip()[:200]}")
        print(f"FAST   the page has {os.path.getsize(html) / 1e6:.2f} MB")
        if page:
            with open(html) as file:
                dump(page, file.read())
            code, out, _ = run("show", ids[0], home=home, bin=release)
            print("\n".join(out.splitlines()[:40]))
        shutil.rmtree(home)

    long = "aaaaaaaa-0000-4000-8000-000000000001"
    if os.environ.get("SMALL"):
        one("a small one", lambda p: put(p, long, (60, 500, 10), [(5, 50, 30)] * 3), page="large")
        return
    one("lines of 5 MB in one session", lambda p: put(p, long, (40, 5_000_000, 10)))
    one("small lines in one session", lambda p: put(p, long, (120_000, 150, 50)))
    one("150 agents", lambda p: put(p, long, (20, 5000, 50), [(60, 21_000, 300)] * 150), page="large")
    one("150 agents, 30 of them with a line of 5 MB, and the main one with 10",
        lambda p: put(p, long, (10, 5_000_000, 50), [(1, 5_000_000, 50)] * 30 + [(5, 300, 50)] * 120))
    one("50 agents, each with a line of 3.9 MB", lambda p: put(p, long, (5, 300, 50), [(1, 3_900_000, 50)] * 50))

    def tiny(projects):
        folder = os.path.join(projects, "-home-ana-shop")
        os.makedirs(folder)
        with open(os.path.join(folder, long + ".jsonl"), "w") as file:
            file.write('{"type":"user","uuid":"u","timestamp":"2026-11-01T10:00:00.000Z","cwd":"/home/ana/shop","promptSource":"typed",'
                       '"message":{"role":"user","content":"x"}}\n')
            for n in range(1_000_000):
                file.write('{"type":"assistant","uuid":"%036d","timestamp":"%s","message":{"id":"msg_%024d","model":"claude-opus-5-6",'
                           '"usage":{"input_tokens":1,"output_tokens":1}}}\n' % (n, iso(t0 + n * 10), n))

    one("a million answers, each one in a line as short as it can be", tiny)
    one("8 sessions with lines of 5 MB", lambda p: [put(p, f"aaaaaaa{n}-0000-4000-8000-000000000001", (5, 5_000_000, 50)) for n in range(8)])
    one("2000 sessions", lambda p: [put(p, f"{n:08x}-0000-4000-8000-000000000001", (20, 4000, 200)) for n in range(2000)])


def newcomer(home):
    """The first minutes of the README, in its order."""
    fresh = os.path.join(TOP, "fresh")
    shutil.copytree(os.path.join(home, ".claude"), os.path.join(fresh, ".claude"))
    script = """
set -u; cd "$HOME"
try() { echo; echo "\\$ $*"; "$@"; echo "  = $?"; }
try cc-past list
try cc-lab init ~/lab
try ls ~/lab
export CC_LAB_HOME=~/lab
try cc-past list
try cc-past list --project shop --since 2026-12-01 --until 2026-12-07 --limit 10
try cc-past show 5f3c
try cc-past cost --by day
try cc-past cost --by model
try cc-past compare 5f3c 77ab
try cc-past page 5f3c8 --out session.html
try cc-past page 5f3c8 --no-names --out shown.html
try cc-past list --lab ~/lab
try cc-past list --prices ~/lab/prices.toml
try cc-lab doctor
ls -la ~ ~/lab
grep -c . ~/lab/prices.toml
"""
    done = subprocess.run(["bash", "-c", script], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                          env={"PATH": os.environ["PATH"], "HOME": fresh, "TZ": "Europe/Madrid"})
    print("\n# as somebody new\n" + done.stdout.replace(TOP, "TOP"))
    with open(os.path.join(fresh, "shown.html")) as file:
        text = file.read()
    for word in ["shop", *JOBS, "code-reviewer"]:
        if word in text:
            wrong("NAMES", f"the page that is to be shown says {word}")


def main():
    clock = time.monotonic()

    def part(name, work, *args):
        nonlocal clock
        print(f"\n######## {name}")
        try:
            return work(*args)
        except Exception:
            wrong("probe", f"{name}: {traceback.format_exc()[-1500:]}")
        finally:
            print(f"######## {name}: {time.monotonic() - clock:.0f} s", flush=True)
            clock = time.monotonic()

    seeds = int(os.environ.get("SEEDS", "120"))
    part("by hand", by_hand)
    part("ways to wait", ways_to_wait)
    part("odd things", odd_things)
    part("broken things", broken_things)
    part("real prices", real_prices)
    part("twice there", twice_there)
    part("odd names", odd_names)
    part("helps", helps)
    home = part("by eye", by_eye)
    part("arguments", arguments, home)
    part("as somebody new", newcomer, home)
    part("many at random", together, "fuzz", range(seeds))
    part("damaged", together, "chaos", range(seeds))
    if os.environ.get("CC_PAST_RELEASE"):
        part("how fast", fast)
    print("\n######## what was looked at:", dict(SEEN))
    print("######## what was wrong:", {kind: len(texts) for kind, texts in WRONG.items()})
    for kind, texts in WRONG.items():
        for text in texts[:8]:
            print(f"WRONG {kind}: {text}")
    subprocess.run(["chmod", "-R", "u+rwx", TOP], check=False)
    shutil.rmtree(TOP, ignore_errors=True)


if __name__ == "__main__":
    main()
