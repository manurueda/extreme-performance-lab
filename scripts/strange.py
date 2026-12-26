#!/usr/bin/env python3
"""Invented sessions that are strange, and whether every command says the same of each one.

    strange.py check FOLDER    writes them, asks everything and says what does not agree
    strange.py dump FOLDER     asks the same of those that are there, and prints a line for each answer
"""
import datetime
import hashlib
import html
import json
import math
import os
import re
import subprocess
import sys
from pathlib import Path

ZERO = datetime.datetime(2026, 12, 1, 10, 0, 0, tzinfo=datetime.timezone.utc)
OPUS, MYSTERY = "claude-opus-5-6", "claude-mystery-1"
PRICES = f"""
[{OPUS}]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0
"""


def stamp(at):
    when = ZERO + datetime.timedelta(milliseconds=round(at * 1000))
    return when.strftime("%Y-%m-%dT%H:%M:%S.") + f"{when.microsecond // 1000:03}Z"


class Writer:
    def __init__(self, path, project, session, agent=None):
        path.parent.mkdir(parents=True, exist_ok=True)
        self.path, self.project, self.session, self.agent, self.lines = path, project, session, agent, []
        self.model = OPUS

    def put(self, at, kind, **more):
        line = {"type": kind, "timestamp": stamp(at), "sessionId": self.session, "cwd": f"/home/ana/{self.project}",
                "isSidechain": self.agent is not None, "version": "2.1.358", **more}
        self.lines.append(json.dumps(line))
        self.path.write_text("\n".join(self.lines) + "\n")
        return self

    def user(self, at, content, **more):
        return self.put(at, "user", message={"role": "user", "content": content}, **more)

    def person(self, at):
        return self.user(at, "words", promptSource="typed")

    def order(self, at):
        return self.user(at, "words")

    def message(self, at):
        return self.user(at, "words", isMeta=True)

    def notice(self, at):
        return self.user(at, "<task-notification>x</task-notification>", promptSource="system",
                         origin={"kind": "task-notification"})

    def peer(self, at):
        return self.user(at, "words", isMeta=True, origin={"kind": "peer"})

    def stops(self, at):
        return self.user(at, [{"type": "text", "text": "[Request interrupted by user]"}])

    def answer(self, at, request, block, model=None, effort="medium"):
        usage = {"input_tokens": 10, "output_tokens": 100, "cache_read_input_tokens": 1000,
                 "cache_creation_input_tokens": 250,
                 "cache_creation": {"ephemeral_5m_input_tokens": 200, "ephemeral_1h_input_tokens": 50}}
        message = {"id": request, "role": "assistant", "model": model or self.model, "content": [block], "usage": usage}
        return self.put(at, "assistant", message=message, effort=effort)

    def says(self, at, request, **more):
        return self.answer(at, request, {"type": "text", "text": "words"}, **more)

    def calls(self, at, request, tool, call, **more):
        return self.answer(at, request, {"type": "tool_use", "id": call, "name": tool, "input": {}}, **more)

    def result(self, at, call, failed=False):
        block = {"type": "tool_result", "tool_use_id": call, "content": "words", **({"is_error": True} if failed else {})}
        return self.user(at, [block])


def about(name, kind, call=None, **more):
    said = {"agentType": kind, "description": name, "spawnDepth": 1, "model": OPUS, "effort": "medium", "finished": True}
    return {**said, **({"toolUseId": call} if call else {}), **more}


class Place:
    def __init__(self, folder):
        self.folder = Path(folder)
        self.projects = self.folder / "projects"
        self.projects.mkdir(parents=True, exist_ok=True)
        (self.folder / "home").mkdir(exist_ok=True)
        (self.folder / "prices.toml").write_text(PRICES)
        self.program = os.environ.get("CC_PAST") or "cc-past"

    def main(self, project, session):
        return Writer(self.projects / f"-home-ana-{project}" / f"{session}.jsonl", project, session)

    def of(self, project, session):
        return self.projects / f"-home-ana-{project}" / session / "subagents"

    def agent(self, project, session, name, said=None, inside=""):
        folder = self.of(project, session) / inside
        writer = Writer(folder / f"agent-{name}.jsonl", project, session, name)
        folder.mkdir(parents=True, exist_ok=True)
        if said is not None:
            (folder / f"agent-{name}.meta.json").write_text(json.dumps(said))
        return writer

    def run(self, *words, prices=True):
        more = ["--prices", str(self.folder / "prices.toml")] if prices else []
        clean = {"HOME": str(self.folder / "home"), "TZ": "UTC", "PATH": os.environ["PATH"]}
        if "CC_PAST_BREAK" in os.environ:
            clean["CC_PAST_BREAK"] = os.environ["CC_PAST_BREAK"]
        words = [str(one) for one in words]
        done = subprocess.run([self.program, *words, "--from", str(self.projects), *more], capture_output=True, text=True,
                              env=clean, cwd=self.folder / "home", timeout=60)
        return done.returncode, done.stdout, done.stderr

    def json(self, *words, **more):
        code, out, _ = self.run(*words, "--json", **more)
        return [json.loads(line) for line in out.splitlines()] if code == 0 else None


def uid(n, tail=1):
    return f"{n:08x}-0000-4000-8000-{tail:012x}"


S = {
    "clock back between rounds": uid(0xA0000001),
    "clock a little back": uid(0xA0000002),
    "main cannot be read": uid(0xA0000003),
    "folder of agents cannot be read": uid(0xA0000004),
    "an agent cannot be read": uid(0xA0000005),
    "nested, nobody says the parent": uid(0xA0000006),
    "fork": uid(0xA0000007),
    "workflow": uid(0xA0000008),
    "no file beside": uid(0xA0000009),
    "old": uid(0xA000000A),
    "goes on with old": uid(0xA000000B),
    "nobody wrote": uid(0xA000000C),
    "only errors of the program": uid(0xA000000F),
    "order of the agents": uid(0xA0000010),
    "nobody worked": uid(0xA0000011),
    "the main file is gone": uid(0xA0000012),
    "stopped": uid(0xA0000013),
    "the person writes while it works": uid(0xA0000014),
    "days": uid(0xA0000015),
    "nobody knows the price": uid(0xA0000016),
    "the name cannot be read": uid(0xA0000017),
    "agent in the background": uid(0xA0000018),
    "work before the person": uid(0xA0000019),
    "unread agent of a model without price": uid(0xA000001A),
}
# Two that have the same ten letters, two with the same id, and one that somebody called.
S["same letters 1"], S["same letters 2"] = "b0000001-0100-4000-8000-000000000001", "b0000001-0200-4000-8000-000000000002"
S["twice"] = uid(0xC0000001)
S["called by somebody"] = "my-session"


def write(place):
    p = "clocks"
    place.main(p, S["clock back between rounds"]).person(0).says(300, "a1").person(-3600).says(-3300, "a2")
    (place.main(p, S["clock a little back"]).person(0).says(300, "b1").person(200).says(260, "b2").says(400, "b3")
     .person(500).says(520, "b4"))

    p = "closed"
    s = S["main cannot be read"]
    place.main(p, s).person(0).calls(10, "c1", "Agent", "call-1").result(60, "call-1").says(70, "c2")
    place.agent(p, s, "a1", about("First", "Explore", "call-1")).order(10).says(60, "c3")
    place.agent(p, s, "a2", about("Second", "general-purpose", "call-2")).order(20).says(90, "c4")
    os.chmod(place.main(p, s).path, 0)
    s = S["folder of agents cannot be read"]
    place.main(p, s).person(0).calls(10, "d1", "Agent", "call-1").result(60, "call-1").says(70, "d2")
    place.agent(p, s, "a1", about("First", "Explore", "call-1")).order(10).says(60, "d3")
    os.chmod(place.of(p, s), 0)
    s = S["an agent cannot be read"]
    (place.main(p, s).person(0).calls(10, "e1", "Agent", "call-1").calls(10, "e1", "Agent", "call-2").result(60, "call-1")
     .result(90, "call-2").says(100, "e2").person(200).result(230, "call-9").person(300).says(310, "e5"))
    place.agent(p, s, "a1", about("First", "Explore", "call-1")).order(10).says(60, "e3")
    lost = place.agent(p, s, "a2", about("Second", "shop-tester", "call-2")).order(10).says(90, "e4")
    os.chmod(lost.path, 0)
    s = S["unread agent of a model without price"]
    main = place.main(p, s)
    main.model = MYSTERY
    main.person(0).calls(10, "z1", "Agent", "call-1").result(60, "call-1").says(70, "z2")
    lost = place.agent(p, s, "a1", about("First", "Explore", "call-1")).order(10).says(60, "z3")
    os.chmod(lost.path, 0)

    p = "agents"
    s = S["nested, nobody says the parent"]
    place.main(p, s).person(0).calls(10, "f1", "Agent", "call-x").result(90, "call-x").says(100, "f2")
    (place.agent(p, s, "a1", about("Above", "general-purpose", "call-x")).order(10).calls(20, "f3", "Agent", "call-y")
     .result(80, "call-y").says(90, "f4"))
    place.agent(p, s, "b1", about("Below", "Explore", "call-y")).order(20).says(80, "f5")
    s = S["fork"]
    (place.main(p, s).person(0).says(9, "g1").calls(10, "g1", "Agent", "call-f").result(10.1, "call-f").says(12, "g2")
     .notice(95).says(105, "g3"))
    (place.agent(p, s, "f1", about("Go on", "fork", "call-f")).says(9, "g1").calls(10, "g1", "Agent", "call-f")
     .result(10.1, "call-f").order(10.1).calls(20, "g4", "Bash", "call-h").result(30, "call-h").says(95, "g5"))
    place.agent(p, s, "f2").says(9, "g1").calls(10, "g1", "Agent", "call-f").result(10.1, "call-f").order(10.1).says(50, "g6")
    s = S["workflow"]
    place.main(p, s).person(0).calls(1, "h1", "Workflow", "call-w").result(90, "call-w").says(91, "h2")
    flow = "workflows/wf_1"
    place.agent(p, s, "w1", about("Check", "workflow-subagent", "call-w"), flow).order(10).says(80, "h3")
    place.agent(p, s, "w2", None, flow).order(11).calls(12, "h4", "Bash", "call-1")
    place.agent(p, s, "w2").calls(12, "h4", "Bash", "call-1").result(30, "call-1").says(31, "h5")
    s = S["no file beside"]
    place.main(p, s).person(0).calls(10, "i1", "Agent", "call-1").result(60, "call-1").says(70, "i2")
    place.agent(p, s, "a1").order(10).says(60, "i3")
    s = S["order of the agents"]
    place.main(p, s).person(0).calls(5, "j1", "Agent", "call-1").calls(5, "j1", "Agent", "call-2").result(120, "call-1").says(130, "j2")
    place.agent(p, s, "a1", about("Asked first, works last", "Explore", "call-1")).order(10).message(100).says(110, "j3")
    place.agent(p, s, "b1", about("Asked later, works first", "Explore", "call-2")).order(50).says(60, "j4")
    s = S["agent in the background"]
    (place.main(p, s).person(0).calls(10, "k1", "Agent", "call-1").result(10.5, "call-1").says(12, "k2").notice(300)
     .says(310, "k3"))
    place.agent(p, s, "a1", about("Slow", "Explore", "call-1")).order(10).calls(11, "k4", "Bash", "call-2").says(300, "k5")
    s = S["the name cannot be read"]
    place.main(p, s).person(0).calls(10, "y1", "Agent", "call-1").result(60, "call-1").says(70, "y2")
    place.agent(p, s, "a1", about("First", "Explore", "call-1")).order(10).says(60, "y3")
    os.chmod(place.of(p, s) / "agent-a1.meta.json", 0)

    p = "again"
    s = S["old"]
    place.main(p, s).person(0).says(100, "l1").person(200).says(300, "l2")
    s = S["goes on with old"]
    (place.main(p, s).person(0).says(100, "l1").person(200).says(300, "l2").person(90000).calls(90010, "l3", "Agent", "call-1")
     .result(90100, "call-1").says(90110, "l4"))
    place.agent(p, s, "a1", about("Later", "Explore", "call-1")).order(90010).says(90100, "l5")

    p = "odd"
    place.main(p, S["nobody wrote"]).peer(0).says(100, "n1").notice(200).says(300, "n2")
    place.main("errors", S["only errors of the program"]).person(0).says(5, "x1", model="<synthetic>")
    s = S["nobody worked"]
    place.main(p, s).person(100)
    place.agent(p, s, "a1", about("Never", "Explore")).order(50)
    s = S["the main file is gone"]
    place.agent(p, s, "a1", about("Left", "Explore", "call-1")).order(10).says(60, "o3")
    s = S["stopped"]
    place.main(p, s).person(0).calls(10, "p1", "Bash", "call-1").stops(20).person(30).says(40, "p2")
    s = S["the person writes while it works"]
    (place.main(p, s).person(0).calls(10, "q1", "Bash", "call-1").person(20).result(50, "call-1").says(60, "q2")
     .person(100).person(101).says(110, "q3"))
    s = S["days"]
    place.main(p, s).person(50000).says(50600, "r1").person(51000).says(130000, "r2")
    s = S["nobody knows the price"]
    main = place.main(p, s)
    main.person(0).says(10, "s1").says(20, "s2", model=MYSTERY).person(30).says(40, "s3", model=MYSTERY)
    s = S["work before the person"]
    place.main(p, s).says(0, "t1").says(30, "t2").person(40).says(50, "t3")

    for number, s in enumerate(["same letters 1", "same letters 2"]):
        place.main("twins", S[s]).person(number * 1000).says(number * 1000 + 10, f"u{number}")
    lost = place.agent("twins", S["same letters 2"], "a1", about("Lost", "Explore")).order(1001).says(1005, "u9")
    os.chmod(lost.path, 0)
    place.main("one", S["twice"]).person(0).says(10, "v1")
    place.main("two", S["twice"]).person(0).says(10, "v2").person(20).says(40, "v3")
    place.main("named", S["called by somebody"]).person(0).says(10, "w1")


# How numbers are said, as `lab_core::say` does.
def digits(value):
    size = abs(value)
    places = 0 if size >= 99.95 else 1 if size >= 9.995 else 2 if size >= 0.9995 or size == 0 else 3
    text = f"{value:.{places}f}"
    return text.rstrip("0").rstrip(".") if "." in text else text


def took(ms):
    if ms < 999.5:
        return digits(ms) + " ms"
    if ms < 59950:
        return digits(ms / 1000) + " s"
    seconds = math.floor(ms / 1000 + 0.5)
    if seconds < 3600:
        return f"{seconds // 60}m {seconds % 60:02}s"
    minutes = math.floor(ms / 60000 + 0.5)
    return f"{minutes // 60}h {minutes % 60:02}m"


def usd(value):
    return f"${value:.2f}" if value == 0 or abs(value) >= 1 else f"${value:.4f}"


def count(value):
    return digits(value) if abs(value) < 999.5 else f"{value:,.0f}"


def money(one, whole):
    if one["cost_usd"] is not None and whole:
        return usd(one["cost_usd"])
    known = one.get("cost_known_usd", 0)
    return usd(known) + "+" if known > 0 else "unknown"


def moment(text):
    return datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%S.%fZ").replace(tzinfo=datetime.timezone.utc)


def read(tokens):
    return sum(tokens[one] for one in ["input", "cache_read", "cache_write_5m", "cache_write_1h"])


problems = []


def wrong(where, what):
    problems.append(f"{where}: {what}")


def row(text, cells):
    """Whether there is a line with exactly these cells, in this order."""
    wanted = [re.escape(str(one)) for one in cells if str(one) != ""]
    return re.search(r"(?m)^[ \-]*" + r"\s+".join(wanted) + r"\s*$", text) is not None


def html_rows(page, section):
    start = page.find(f'<section aria-labelledby="{section}">')
    if start < 0:
        return None
    part = page[start:page.find("</section>", start)]
    rows = []
    for one in re.findall(r"(?s)<tr[^>]*>(.*?)</tr>", part):
        cells = re.findall(r"(?s)<t[hd][^>]*>(.*?)</t[hd]>", one)
        rows.append([" ".join(html.unescape(re.sub(r"<[^>]+>", " ", cell)).split()) for cell in cells])
    return rows


def agree(place, name, session, listed, names):
    """What every command says of a session, against its JSON."""
    flags = [] if names else ["--no-names"]
    where = f"{name}{'' if names else ' (no names)'}"
    shown = place.json("show", session, *flags)
    if shown is None:
        return wrong(where, "show does not answer")
    shown = shown[0]
    for field, value in listed.items():
        if field not in ("session", "project", "no_price") and shown[field] != value:
            wrong(where, f"list says {field} {value}, and show {shown[field]}")
    if names and (shown["session"], shown["project"]) != (listed["session"], listed["project"]):
        wrong(where, "list and show call it another thing")
    whole = shown["unread_files"] == 0 or name == "the name cannot be read"
    rounds, agents, path = shown["by_round"], shown["by_agent"], shown["path"]
    checks = [
        ("elapsed = working + waiting", shown["elapsed_ms"], shown["working_ms"] + shown["waiting_ms"]),
        ("elapsed = ended - started", shown["elapsed_ms"],
         round((moment(shown["ended"]) - moment(shown["started"])).total_seconds() * 1000)),
        ("path", sum(one["ms"] for one in path), shown["working_ms"]),
        ("path_ms", sum(one["path_ms"] for one in agents), shown["working_ms"]),
        ("at once", sum(shown["at_once"]["ms"].values()), shown["elapsed_ms"]),
        ("at once, 0", shown["at_once"]["ms"].get("0"), shown["waiting_ms"]),
        ("most", shown["at_once"]["most"], shown["most_at_once"]),
        ("requests of the agents", sum(one["requests"] for one in agents), shown["requests"]),
        ("agents", len(agents) - 1, shown["agents"]),
        ("rounds", len(rounds), shown["rounds"]),
        ("tools", sum(one["tools"] for one in agents), sum(one["calls"] for one in shown["by_tool"])),
    ]
    for field in ["input", "output", "cache_read", "cache_write_5m", "cache_write_1h"]:
        checks.append((field, sum(one["tokens"][field] for one in agents), shown["tokens"][field]))
    for what, a, b in checks:
        if a != b:
            wrong(where, f"{what}: {a} and {b}")
    before = [one for one in ["working_ms", "requests"] if sum(r[one] for r in rounds) != shown[one]]
    if before:
        print(f"   {where}: of no round: {before}")
    known = sum(one["cost_known_usd"] for one in agents)
    if abs(known - shown["cost_known_usd"]) > 1e-9:
        wrong(where, f"cost of the agents: {known} and {shown['cost_known_usd']}")
    for a, b in zip(path, path[1:]):
        end = moment(a["started"]) + datetime.timedelta(milliseconds=a["ms"])
        if moment(b["started"]) < end:
            wrong(where, "the path goes back")

    # The terminal.
    _, text, _ = place.run("show", session, *flags)
    days = {moment(one).date() for one in [shown["started"], shown["ended"], *(one["started"] for one in rounds)]}
    days = {moment(one).date() for one in [shown["started"], shown["ended"]]} | {moment(one["started"]).date() for one in rounds}
    clock = (lambda at: moment(at).strftime("%m-%d %H:%M:%S")) if len(days) > 1 else (lambda at: moment(at).strftime("%H:%M:%S"))
    least = lambda one, number, say: ("unknown" if number == 0 else say(number) + "+") if one["unread"] else say(number)
    called = lambda one: "main" if one["number"] == 0 else (one["name"] or f"agent {one['agent']}") if names else f"agent {one['number']}"
    by_id = {one["agent"]: one for one in agents}
    said = [f"- elapsed: {took(shown['elapsed_ms'])}", f"- requests: {count(shown['requests'])}",
            f"- cost: {money(shown, whole)}"]
    for one in said:
        if one not in text.splitlines():
            wrong(where, f"show does not say `{one}`")
    for one in rounds:
        cells = [one["n"], clock(one["started"]), took(one["working_ms"]), took(one["waiting_ms"]) if one["waiting_ms"] else "",
                 count(one["requests"]), money(one, whole)]
        if not row(text, cells):
            wrong(where, f"show does not say round {cells}")
        if one["cost_usd"] == 0 and money(one, whole) == "unknown":
            print(f"   {where}: round {one['n']} has cost_usd {one['cost_usd']} in JSON, and is unknown in a terminal")
    for one in agents:
        parent = by_id.get(one["parent"])
        by = "" if one["number"] == 0 else "main" if parent and parent["number"] == 0 else parent["number"] if parent else (one["parent"] or "unknown")[:8]
        cells = [one["number"] or "", called(one), by, clock(one["started"])[:-3] if one["started"] else "",
                 least(one, one["working_ms"], took), took(one["path_ms"]) if one["path_ms"] else "",
                 least(one, read(one["tokens"]), count), least(one, one["tokens"]["output"], count), money(one, not one["unread"])]
        if not row(text, cells):
            wrong(where, f"show does not say agent {cells}")
    if shown["agents"] and len(path) <= 20:
        for one in path:
            who = by_id.get(one["agent"])
            if not row(text, [clock(one["started"]), took(one["ms"]), who["number"] or "", called(who)]):
                wrong(where, f"show does not say {one}")

    # The page.
    out = place.folder / "home" / "page.html"
    code, _, problem = place.run("page", session, "--out", out, *flags)
    if code != 0:
        return wrong(where, f"page: {problem}")
    page = out.read_text()
    tiles = dict(re.findall(r"<dt>(.*?)</dt><dd>(.*?)</dd>", page))
    expected = {"Elapsed": took(shown["elapsed_ms"]), "Working": took(shown["working_ms"]), "Cost": money(shown, whole),
                "Agents": count(shown["agents"]), "Rounds": count(shown["rounds"]), "Requests": count(shown["requests"]),
                "Waiting for the person": took(shown["waiting_ms"]) if shown["waiting_ms"] else "never"}
    for what, value in expected.items():
        if tiles.get(what) != value:
            wrong(where, f"the page says {what} {tiles.get(what)}, and JSON {value}")
    rows = html_rows(page, "agents") or []
    for one in agents:
        parent = by_id.get(one["parent"])
        by = "" if one["number"] == 0 else called(parent) if parent else f"agent {one['parent']}" if one["parent"] else "unknown"
        if one["background"]:
            by += " in the background"
        mine = [cells for cells in rows if cells and cells[0] == called(one) and cells[2] == by]
        expected = [least(one, one["working_ms"], took), took(one["path_ms"]) if one["path_ms"] else "no",
                    least(one, one["requests"], count), least(one, one["tools"], count), least(one, read(one["tokens"]), count),
                    least(one, one["tokens"]["output"], count), money(one, not one["unread"])]
        if not any(cells[5:] == expected for cells in mine):
            wrong(where, f"the page says of {called(one)}, by {by}: {mine}, and JSON {expected}")
    rows = html_rows(page, "rounds") or []
    for one in rounds:
        expected = [str(one["n"]), clock(one["started"]), took(one["working_ms"]),
                    took(one["waiting_ms"]) if one["waiting_ms"] else "no", count(one["requests"]), money(one, whole)]
        if expected not in rows:
            wrong(where, f"the page does not say round {expected}")
    rows = html_rows(page, "path") or []
    steps = [[clock(one["started"]), took(one["ms"]), called(by_id[one["agent"]])] for one in path]
    if [one for one in rows[1:] if "nobody" not in one[2]] != steps:
        wrong(where, f"the page says another path: {rows[1:]} and {steps}")
    waits = [one for one in rows[1:] if "nobody" in one[2]]
    if (shown["waiting_ms"] > 0) != bool(waits):
        wrong(where, f"waits: {shown['waiting_ms']} ms and {waits}")


def totals(place, names):
    flags = [] if names else ["--no-names"]
    listed = place.json("list", *flags)
    _, text, _ = place.run("list", "--limit", "100", *flags)
    total = re.search(r"(?m)^- \d+ sessions?: (.*?) of work, (.*?)(\. And.*)?$", text)
    print(f"   list{' (no names)' if not names else ''}: {total.group(0) if total else 'NO TOTAL'}")
    for by in ["day", "project", "model", "agent"]:
        groups = place.json("cost", "--by", by, *flags)
        known, requests = sum(one["cost_known_usd"] for one in groups), sum(one["requests"] for one in groups)
        _, said, _ = place.run("cost", "--by", by, *flags)
        whole = re.search(r"(?m)^all\s+(.*)$", said).group(1).split("  ")
        whole = [one.strip() for one in whole if one.strip()]
        print(f"   cost by {by}: {len(groups)} groups, {requests} requests, {usd(known)}; all: {whole}")
        if whole[1] != count(requests) or whole[-1].rstrip("+") != usd(known):
            wrong(f"cost by {by}", f"the groups say {requests} and {usd(known)}, and all {whole}")
        if total and total.group(2) != whole[-1]:
            wrong(f"cost by {by}", f"list says {total.group(2)}, and cost {whole[-1]}")
        for one in groups:
            key = one["key"] if one["key"] is not None else "unknown"
            key = f"project {key}" if by == "project" and not names and one["key"] else key
            cells = [key, one["sessions"], count(one["requests"]), count(read(one["tokens"])), count(one["tokens"]["output"])]
            if not any(row(said, [*cells, money(one, whole)]) for whole in (True, False)):
                wrong(f"cost by {by}", f"does not say {cells}")


def check(place):
    write(place)
    ids = {session: name for name, session in S.items()}
    for names in (True, False):
        print(f"-- {'with' if names else 'without'} names")
        listed = place.json("list", *([] if names else ["--no-names"]))
        code, out, said = place.run("list")
        by_place = place.json("list")
        for one, real in zip(listed, by_place):
            name = ids.get(real["session"], "?")
            if name == "twice" and real["project"] == "one":
                continue
            agree(place, name, real["session"], one, names)
        totals(place, names)
        missing = [name for session, name in ids.items() if session not in {one["session"] for one in by_place}]
        print("   not in the list:", missing)
        flags = [] if names else ["--no-names"]
        some = [S["an agent cannot be read"], S["fork"], S["nobody knows the price"], S["goes on with old"]]
        for a in some:
            for b in some:
                one = place.json("compare", a, b, *flags)[0]
                for side, session in [("a", a), ("b", b)]:
                    whole = place.json("show", session, *flags)[0]
                    for field, value in one[side].items():
                        if whole[field] != value:
                            wrong("compare", f"{field} of {ids[session]}: {value}, and show {whole[field]}")
                for field, value in one["difference"].items():
                    if field == "tokens":
                        continue
                    left, right = one["a"][field], one["b"][field]
                    expected = None if None in (left, right) else right - left
                    if value != expected and not (isinstance(value, float) and abs(value - expected) < 1e-9):
                        print(f"   compare {ids[a]} with {ids[b]}: difference.{field} is {value}, and b - a is {expected}")
    print("-- problems:", len(problems))
    for one in problems:
        print("  !!", one)


def every(place):
    ids = [one for one in S.values()]
    for flags in [[], ["--json"], ["--no-names"], ["--no-names", "--json"]]:
        yield ["list", *flags]
        yield ["list", "--limit", "100", *flags]
        yield ["list", "--limit", "3", *flags]
        yield ["list", "--since", "2026-12-02", *flags]
        yield ["list", "--until", "2026-12-01", *flags]
        yield ["list", "--project", "AGAIN", *flags]
        yield ["list", "--project", "nothing", *flags]
        for by in ["day", "project", "model", "agent"]:
            yield ["cost", "--by", by, *flags]
        yield ["cost", "--since", "2026-12-02", *flags]
        yield ["cost", "--project", "closed", "--by", "project", *flags]
        for one in ids:
            yield ["show", one, *flags]
        yield ["show", "a000000", *flags]
        yield ["show", "b0000001", *flags]
        for a, b in zip(ids, ids[1:] + ids[:1]):
            yield ["compare", a, b, *flags]
        yield ["compare", ids[4], ids[4], *flags]
        for one in ids:
            yield ["page", one, "--out", str(place.folder / "home" / "page.html"), *flags]


def dump(place):
    for words in every(place):
        code, out, said = place.run(*words)
        if words[0] == "page" and code == 0:
            out += (place.folder / "home" / "page.html").read_text()
        said = out + "\0" + said
        words = [one for one in words if "/" not in one]
        print(hashlib.sha256(said.encode()).hexdigest()[:12], code, " ".join(words))


def say(place):
    """The answers themselves, for a person."""
    def show(*words, only=None, **more):
        code, out, said = place.run(*words, **more)
        print("$ cc-past", *[one for one in words if "/" not in one], f"   [{code}]")
        if only and code == 0:
            shown = json.loads(out)
            out = "".join(f"{one}: {json.dumps(shown[one])}\n" for one in only)
        print("".join(f"    {one}\n" for one in out.splitlines()) + "".join(f"  2> {one}\n" for one in said.splitlines()))

    rounds = ["started", "ended", "elapsed_ms", "working_ms", "waiting_ms", "requests", "cost_usd", "by_round"]
    for name in ["clock back between rounds", "clock a little back"]:
        show("show", S[name])
        show("show", S[name], "--json", only=rounds)
    for name in ["main cannot be read", "folder of agents cannot be read", "an agent cannot be read", "the main file is gone"]:
        show("show", S[name])
        show("show", S[name], "--json", only=[*rounds, "unread_files", "by_agent"])
    for name in ["nested, nobody says the parent", "order of the agents"]:
        show("show", S[name])
        show("show", S[name], "--json", only=["by_agent", "path"])
    show("show", S["nobody worked"], "--json", only=rounds)
    show("show", S["nobody worked"])
    print("-- what cannot be read, and days in which nothing else happened")
    for words in [["cost"], ["cost", "--json"], ["list"]]:
        show(*words, "--project", "closed", "--since", "2026-12-02")
        show(*words, "--since", "2026-12-02")
    show("cost", "--project", "errors", "--json")
    show("cost", "--project", "errors")
    show("list", "--project", "errors", "--json")
    show("list", "--project", "twins")
    show("list", "--project", "closed")
    show("cost", "--project", "closed", "--by", "agent")
    show("cost", "--project", "closed", "--by", "agent", "--json")
    one = S["an agent cannot be read"]
    show("compare", one, one)
    show("compare", one, S["fork"], "--json")
    show("compare", one, S["fork"])
    show("show", "b0000001")
    show("show", S["twice"][:8])
    show("list", "--limit", "5", prices=False)
    show("list", "--no-names", "--limit", "40")
    out = place.folder / "home" / "page.html"
    for name in ["main cannot be read", "folder of agents cannot be read", "an agent cannot be read", "clock back between rounds"]:
        place.run("page", S[name], "--out", out)
        page = out.read_text()
        print("page of", name)
        for one in re.findall(r"(?s)<p[^>]*>(.*?)</p>", page):
            print("    ", " ".join(html.unescape(re.sub(r"<[^>]+>", " ", one)).split())[:260])
        for one in html_rows(page, "rounds") or []:
            print("     round:", one)


if __name__ == "__main__":
    here = Place(sys.argv[2])
    {"check": check, "dump": dump, "say": say}[sys.argv[1]](here)
