"""What a person would try: the odd files, the odd questions and the odd places. Expected answers are written by hand."""
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile

import check
import reference
import world
from check import PRICES, lines, run, say

DAY = 1764583200000  # 2025-12-01T10:00:00Z


def at(seconds):
    return world.stamp(DAY + int(seconds * 1000))


class Book:
    """A session written by hand."""

    def __init__(self, root, name="aaaa1111-0000-4000-8000-000000000001", cwd="/home/ana/shop", place=None):
        self.root, self.name, self.cwd = root, name, cwd
        self.place = os.path.join(root, place or world.folder_of(cwd))
        self.texts = {}
        self.metas = {}
        self.many = 0

    def raw(self, text, agent=None):
        self.texts.setdefault(agent, []).append(text)
        return self

    def line(self, kind, seconds, agent=None, **more):
        self.many += 1
        one = dict(type=kind, uuid="%s-%d" % (self.name[:8], self.many), timestamp=at(seconds), sessionId=self.name, cwd=self.cwd, isSidechain=bool(agent))
        one.update(more)
        return self.raw(json.dumps({key: value for key, value in one.items() if value is not ...}), agent)

    def says(self, seconds, agent=None, **more):
        fields = dict(promptSource="typed") if agent is None else {}
        fields.update(more)
        return self.line("user", seconds, agent, message=dict(role="user", content="SECRET question"), **fields)

    def answers(self, seconds, name, uses=(), agent=None, model="claude-opus-5-6", tokens=(10, 20, 0, 0, 0), text=False, **more):
        blocks = [dict(type="tool_use", id=id_, name=tool, input=dict(command="SECRET rm")) for id_, tool in uses] or [dict(type="text", text="SECRET answer")]
        usage = dict(input_tokens=tokens[0], output_tokens=tokens[1], cache_read_input_tokens=tokens[2],
                     cache_creation_input_tokens=tokens[3] + tokens[4],
                     cache_creation=dict(ephemeral_5m_input_tokens=tokens[3], ephemeral_1h_input_tokens=tokens[4]))
        return self.line("assistant", seconds, agent, message=dict(id=name, role="assistant", model=model, content=blocks, usage=usage), **more)

    def result(self, seconds, *uses, agent=None, failed=False):
        blocks = [dict(type="tool_result", tool_use_id=use, content="SECRET result", **(dict(is_error=True) if failed else {})) for use in uses]
        return self.line("user", seconds, agent, message=dict(role="user", content=blocks))

    def meta(self, agent, **fields):
        self.metas[agent] = fields
        self.texts.setdefault(agent, [])
        return self

    def write(self, end="\n"):
        os.makedirs(self.place, exist_ok=True)
        below = os.path.join(self.place, self.name, "subagents")
        for agent, texts in self.texts.items():
            path = os.path.join(self.place, self.name + ".jsonl")
            if agent:
                os.makedirs(below, exist_ok=True)
                path = os.path.join(below, "agent-%s.jsonl" % agent)
            open(path, "w").write("\n".join(texts) + (end if texts else ""))
        for agent, fields in self.metas.items():
            os.makedirs(below, exist_ok=True)
            text = fields.pop("raw") if "raw" in fields else json.dumps(fields)
            open(os.path.join(below, "agent-%s.meta.json" % agent), "w").write(text)
        return self


def fresh():
    return tempfile.mkdtemp()


def show(root, name="aaaa", *more, env=None):
    code, out, err = run("show", name, "--json", "--from", root, *more, env=env)
    return json.loads(out) if code == 0 else dict(code=code, err=err)


def path_of(one):
    zero = DAY
    return [(p["agent"], (reference.ms(p["started"]) - zero) / 1000, (reference.ms(p["started"]) - zero + p["ms"]) / 1000) for p in one["path"]]


def first_example():
    root = fresh()
    book = Book(root).says(0).answers(5, "m1", [("t1", "Agent"), ("t2", "Agent")])
    book.result(21, "t1").result(51, "t2").answers(55, "m2").says(100).answers(103, "m3")
    book.says(6, "aa").answers(20, "a1", agent="aa").meta("aa", agentType="Explore", description="Look for A", toolUseId="t1")
    book.says(6, "bb").answers(10, "b1", [("t3", "Agent")], agent="bb").result(41, "t3", agent="bb").answers(50, "b2", agent="bb")
    book.meta("bb", agentType="general-purpose", description="Look for B", toolUseId="t2")
    book.says(11, "cc").answers(40, "c1", agent="cc").meta("cc", agentType="Plan", description="Look for C", toolUseId="t3", parentAgentId="bb", spawnDepth=2)
    book.write()
    one = show(root)
    say((one["elapsed_ms"], one["working_ms"], one["waiting_ms"]) == (103000, 58000, 45000), "example 1: times", one)
    say(one["at_once"] == dict(most=4, ms={"0": 45000, "1": 14000, "2": 10000, "3": 25000, "4": 9000}), "example 1: at once", one["at_once"])
    want = [("main", 0, 6), ("bb", 6, 11), ("cc", 11, 40), ("bb", 40, 50), ("main", 50, 55), ("main", 100, 103)]
    say(path_of(one) == want, "example 1: the path", path_of(one))
    say([(a["agent"], a["parent"], a["type"], a["name"], a["stretches"], a["working_ms"], a["tools"]) for a in one["by_agent"]] == [
        ("main", None, "main", None, 2, 58000, 2), ("aa", "main", "Explore", "Look for A", 1, 14000, 0),
        ("bb", "main", "general-purpose", "Look for B", 1, 44000, 1), ("cc", "bb", "Plan", "Look for C", 1, 29000, 0)], "example 1: agents", one["by_agent"])
    say([(r["n"], r["working_ms"], r["requests"]) for r in one["by_round"]] == [(1, 55000, 6), (2, 3000, 1)], "example 1: rounds", one["by_round"])
    tool = one["by_tool"][0]
    say((tool["tool"], tool["calls"], tool["failed"], tool["unfinished"], tool["total_ms"], tool["longest_ms"]) == ("Agent", 3, 0, 0, 93000, 46000), "example 1: tools", tool)
    return root


def second_example():
    root = fresh()
    book = Book(root).says(0).answers(5, "m1", [("t1", "Agent")]).result(5.1, "t1").answers(6, "m2", [("t2", "Agent")]).result(6.1, "t2").answers(10, "m3")
    notice = dict(promptSource="system", origin=dict(kind="task-notification"))
    book.says(60.5, **notice).answers(70, "m4").says(121, **notice).answers(130, "m5")
    book.says(6, "aa").answers(60, "a1", agent="aa").meta("aa", agentType="Explore", toolUseId="t1")
    book.says(7, "bb").answers(120, "b1", agent="bb").meta("bb", agentType="Explore", toolUseId="t2")
    book.write()
    one = show(root)
    want = [("main", 0, 10), ("bb", 10, 60.5), ("main", 60.5, 70), ("bb", 70, 120), ("main", 121, 130)]
    say(path_of(one) == want, "example 2: the path", path_of(one))
    say((one["rounds"], one["working_ms"], one["waiting_ms"]) == (1, 129000, 1000), "example 2: times", one)


def kinds_of_lines():
    """Every row of the table of what a `user` line can be."""
    root = fresh()
    book = Book(root)
    text = lambda words, **more: dict(message=dict(role="user", content=words), **more)
    book.says(0).answers(1, "m1")
    book.line("user", 10, **text([dict(type="text", text="SECRET"), dict(type="image", source={})], promptSource="queued")).answers(11, "m2")
    book.line("user", 20, **text("SECRET", promptSource="sdk")).answers(21, "m3")
    book.line("user", 30, **text("SECRET", promptSource="system", origin=dict(kind="task-notification"))).answers(31, "m4")
    book.line("user", 40, **text("SECRET", isMeta=True, origin=dict(kind="peer"))).answers(41, "m5")
    # None of these begins anything, so what comes after them is of the stretch from 40.
    book.line("user", 42, **text("SECRET reminder", isMeta=True))
    book.line("system", 43, subtype="compact_boundary", content="SECRET").line("user", 43, **text("SECRET summary", isCompactSummary=True))
    book.line("user", 44, **text("<command-name>/SECRET</command-name>")).line("user", 44, **text("<local-command-stdout>SECRET"))
    book.line("user", 44, **text("<local-command-caveat>SECRET")).line("user", 45, **text([dict(type="text", text="[Request interrupted by user]")]))
    book.answers(46, "m6")
    book.raw(json.dumps(dict(type="summary", summary="SECRET"))).raw(json.dumps(dict(type="ai-title", aiTitle="SECRET")))
    book.raw(json.dumps(dict(type="something-new", timestamp=at(5000), text="SECRET")))
    book.says(50)  # nobody answers
    book.says(60).answers(62, "m7", model="<synthetic>", isApiErrorMessage=True, tokens=(0, 0, 0, 0, 0))
    book.write()
    one = show(root)
    main = one["by_agent"][0]
    say((one["rounds"], main["stretches"], one["working_ms"], one["requests"], one["broken_lines"]) == (5, 6, 1000 * (1 + 1 + 1 + 1 + 6 + 2), 6, 0),
        "each kind of line", (one["rounds"], main["stretches"], one["working_ms"], one["requests"], one["broken_lines"]))
    say([(r["n"], r["working_ms"], r["requests"]) for r in one["by_round"]] == [(1, 1000, 1), (2, 1000, 1), (3, 8000, 4), (4, 0, 0), (5, 2000, 0)], "each kind of line: rounds", one["by_round"])
    say("<synthetic>" not in json.dumps(one), "nobody is called synthetic")


def old_versions():
    root = fresh()
    book = Book(root).says(0, promptSource=...).answers(3, "m1")
    book.line("user", 5, message=dict(role="user", content="<command-name>/model</command-name>"))
    book.line("user", 6, message=dict(role="user", content="<local-command-stdout>SECRET"))
    book.says(10, promptSource=...).answers(12, "m2").write()
    one = show(root)
    say((one.get("rounds"), one.get("working_ms")) == (2, 5000), "a file of an old version", one)


def copies_and_usage():
    root = fresh()
    first = Book(root, "aaaa1111-0000-4000-8000-000000000001").says(0).answers(5, "m1", tokens=(1, 1, 0, 0, 0)).answers(6, "m1", tokens=(100, 200, 300, 400, 500)).says(10).answers(12, "m2")
    first.write()
    second = Book(root, "bbbb2222-0000-4000-8000-000000000002")
    second.texts[None] = [text.replace(first.name, second.name) for text in first.texts[None]]
    second.says(1000).answers(1010, "m3", model="claude-haiku-5-5").write()
    prices = os.path.join(root, "..", os.path.basename(root) + ".toml")
    check.table(prices, PRICES)
    code, out, err = run("list", "--json", "--from", root, "--prices", prices)
    got = lines(out)
    say([(o["session"][:4], o["requests"], o["rounds"]) for o in got] == [("bbbb", 3, 3), ("aaaa", 2, 2)], "copies are whole in list", got)
    say(got[1]["tokens"] == dict(input=110, output=220, cache_read=300, cache_write_5m=400, cache_write_1h=500), "the last usage counts", got[1]["tokens"])
    want = (110 * 4 + 220 * 20 + 300 * 0.2 + 400 * 5 + 500 * 8) / 1e6
    say(abs(got[1]["cost_usd"] - want) < 1e-9, "cost", (got[1]["cost_usd"], want))
    code, out, err = run("cost", "--by", "model", "--json", "--from", root, "--prices", prices)
    got = {o["key"]: (o["sessions"], o["requests"]) for o in lines(out)}
    say(got == {"claude-opus-5-6": (1, 2), "claude-haiku-5-5": (1, 1)}, "copies count once in cost", got)
    code, out, err = run("cost", "--json", "--from", root)
    say(code == 0 and lines(out)[0]["cost_usd"] is None and lines(out)[0]["cost_known_usd"] == 0 and lines(out)[0]["no_price"] == ["claude-haiku-5-5", "claude-opus-5-6"],
        "without prices nothing is known", out)
    print("--- cost without prices\n" + "\n".join(run("cost", "--from", root)[1:]))


def broken_files():
    root = fresh()
    book = Book(root).says(0).raw("{not json SECRET").raw("[1,2]").raw("").raw('"SECRET"').answers(5, "m1")
    book.line("assistant", 6, timestamp="SECRET", message=dict(id="m9", model="x", content=[], usage={}))
    book.raw('{"type":"assistant","timestamp":"%s","message":{"id":"half","SECRET' % at(9))
    book.write(end="")
    one = show(root)
    say((one["broken_lines"], one["requests"], one["working_ms"]) == (4, 1, 5000), "broken lines, and one that is being written", (one["broken_lines"], one["requests"], one["working_ms"]))
    root = fresh()
    Book(root).says(0).answers(5, "m1").raw("\0" * 300).write(end="")
    one = show(root)
    say(one["broken_lines"] == 0, "the end of a file that a crash left", one["broken_lines"])
    # The last line is whole, though it has no line break yet.
    root = fresh()
    Book(root).says(0).answers(5, "m1").answers(8, "m2").write(end="")
    one = show(root)
    say((one["broken_lines"], one["requests"], one["working_ms"]) == (0, 2, 8000), "a whole last line without its break", one)
    # Fields of another shape.
    root = fresh()
    book = Book(root).says(0).answers(1, "m1")
    for at_, more in enumerate([dict(message=None), dict(message=5), dict(message=dict(content=5, id=7, usage="x")), dict(message=dict(id="m2", model="claude-opus-5-6", content=[1, None, dict(type=5)], usage=dict(input_tokens="x", output_tokens=None))),
                                dict(cwd=[1], effort=dict(a=1), message=dict(id="m3", model="claude-opus-5-6", content=[], usage=None))]):
        book.line("assistant", 2 + at_, **more)
    book.line("user", 8, message=dict(content=[dict(type="tool_result", tool_use_id=9)])).line("user", 9, origin="x", promptSource=7, isMeta="yes", message=dict(content=None))
    book.meta("aa", raw="{SECRET").says(3, "aa").answers(4, "a1", agent="aa")
    book.meta("bb", agentType=5, description=["SECRET"], toolUseId={}, parentAgentId=3).says(3, "bb").answers(4, "b1", agent="bb")
    book.write()
    code, out, err = run("show", "aaaa", "--json", "--from", root)
    say(code == 0 and json.loads(out)["broken_lines"] == 0 and "SECRET" not in out + err, "fields of other shapes", (code, out[:300], err))


def clocks():
    root = fresh()
    Book(root).says(0).answers(10, "m1", [("t1", "Bash")]).result(-3600, "t1").answers(-3590, "m2").says(-3500).answers(-3480, "m3").write()
    one = show(root)
    numbers = [one[k] for k in ("elapsed_ms", "working_ms", "waiting_ms")] + [r["working_ms"] for r in one["by_round"]] + [t["total_ms"] for t in one["by_tool"]] + [p["ms"] for p in one["path"]]
    say(min(numbers) >= 0 and one["elapsed_ms"] == one["working_ms"] + one["waiting_ms"] and sum(p["ms"] for p in one["path"]) == one["working_ms"], "a clock that jumps back", one)


def nobody_can_read():
    root = fresh()
    Book(root).says(0).answers(5, "m1").says(1, "aa").answers(2, "a1", agent="aa").says(1, "bb").answers(3, "b1", agent="bb").write()
    Book(root, "bbbb2222-0000-4000-8000-000000000002", cwd="/home/ana/other").says(0).answers(5, "n1").write()
    Book(root, "cccc3333-0000-4000-8000-000000000003", cwd="/home/ana/third").says(0).answers(5, "o1").write()
    below = os.path.join(root, "-home-ana-shop", "aaaa1111-0000-4000-8000-000000000001", "subagents", "agent-aa.jsonl")
    os.chmod(below, 0)
    os.chmod(os.path.join(root, "-home-ana-other", "bbbb2222-0000-4000-8000-000000000002.jsonl"), 0)
    os.chmod(os.path.join(root, "-home-ana-third"), 0)
    code, out, err = run("list", "--json", "--from", root)
    print("--- what cannot be read\n" + err)
    say(code == 0 and [o["session"][:4] for o in lines(out)] == ["aaaa"] and err.count("cc-past:") >= 3 and "home-ana" not in err and root not in err, "files that cannot be read", (code, out, err))
    code, out, err = run("show", "bbbb", "--from", root)
    say(code == 2 and root not in err, "a session that cannot be read", (code, out, err))
    os.chmod(os.path.join(root, "-home-ana-third"), 0o755)


def questions():
    root = fresh()
    Book(root).says(0).answers(5, "m1").write()
    Book(root, "aaaa9999-0000-4000-8000-000000000002").says(100).answers(105, "n1").write()
    for ask, code_ in [(["show", "aaaa"], 2), (["show", "aaaa1"], 0), (["show", ""], 2), (["show", "zzzz"], 2), (["show"], 2), (["compare", "aaaa1"], 2), (["compare", "aaaa1", "aaaa9"], 0),
                       (["cost", "--by", "week"], 2), (["list", "--since", "SECRETday"], 2), (["list", "--since", "2025-13-45"], 2), (["list", "--limit", "0"], None), (["list", "--limit", "-1"], 2), (["list", "--limit", "x"], 2),
                       (["list", "--since", "2025-12-02", "--until", "2025-12-01"], None), (["page", "aaaa1"], 2), ([], 2), (["--help"], 0), (["--version"], 0), (["list", "--project", "nobody"], 0)]:
        code, out, err = run(*ask, *(["--from", root] if ask and not ask[0].startswith("--") else []))
        say(code_ is None or code == code_, "exit code", (ask, code, code_, out[:200], err[:300]))
        if code == 2:
            say(out == "" and err != "" and root not in err, "an error is on standard error", (ask, out, err))
        if ask in (["show", "aaaa"], ["show", "zzzz"], ["list", "--since", "2025-13-45"], ["list", "--project", "nobody"], ["list", "--since", "2025-12-02", "--until", "2025-12-01"], ["show", ""]):
            print("---", ask, code, "\n" + out + err)
    for ask in (["--json", "list", "--from", root], ["--from", root, "list", "--json"], ["list", "--json", "--from", root]):
        code, out, err = run(*ask)
        say(code == 0 and len(lines(out)) == 2, "options before or after", (ask, code, err))
    code, out, err = run("list", "--from", os.path.join(root, "SECRETnowhere"))
    say(code == 2 and "SECRET" not in err, "a folder that is not there", (code, err))
    print("--- a folder that is not there\n" + err)
    empty = fresh()
    code, out, err = run("list", "--from", empty)
    say(code == 0 and out == "" and err != "", "an empty folder", (code, out, err))
    print("--- an empty folder\n" + err)
    # What somebody types by mistake is not repeated if it is a path.
    secret = "/home/ana/SECRET/page.html"
    for ask in (["show", "--zzz" + secret, "aaaa1"], ["show", "aaaa1", "--zzz=" + secret], ["page", "aaaa1", "--out" + secret], ["page", "aaaa1", "--ouT=" + secret], ["show", "aaaa1", secret], ["show", "--fro=" + secret, "aaaa1"], [secret], ["list", secret], ["list", "--limit", secret],
                ["list", "--limit=" + secret], ["cost", "--by", secret], ["cost", "--by=" + secret], ["list", "--since", secret], ["list", "--until=" + secret], ["show", secret], ["show", "aaaa1", "-" + secret],
                ["compare", "aaaa1", secret], ["list", "--from", secret], ["list", "--prices", secret], ["list", "--lab", secret], ["list", "--from", root, "--from" , secret], ["--" + secret], ["-x" + secret, "list"],
                ["page", "aaaa1", "--from", root, "--out", "/nowhere/SECRET/page.html"], ["page", "aaaa1", "--from", root, "--out", "/proc/SECRET/page.html"], ["page", "aaaa1", "--from", root, "--out", root + "/../SECRET/\0"]):
        try:
            code, out, err = run(*ask)
        except ValueError:
            continue
        say((code == 2 or ask[0] == "list" and code == 0) and "SECRET" not in out + err and "/home" not in err, "no path of what somebody typed", (ask, code, out[:300], err[:600]))
    for ask in (["page", "--out" + secret, "aaaa1"], ["page", "aaaa1", "--out" + secret], ["show", "-" + secret], ["show", secret]):
        print("--- with SECRET in it:", *ask, "\n" + run(*ask)[2].strip())
    for ask in (["lst"], ["list", "--limt", "3"], ["list", "--json", "--by", "day"], ["show", "aaaa1", "--limit", "3"], ["page", "aaaa1", "--json", "--out", "x.html"], ["cost", "--by", "week"]):
        print("---", *ask, "\n" + run(*ask, "--from", root)[2].strip())
    # The usual folder: that of CLAUDE_CONFIG_DIR, or the one at home.
    home = fresh()
    shutil.copytree(root, os.path.join(home, ".claude", "projects"))
    print("--- the folder above, and that of one project")
    for from_ in (home, os.path.join(home, ".claude"), os.path.join(root, "-home-ana-shop")):
        print(run("list", "--from", from_))
    code, out, err = run("list", "--json", home=home)
    say(code == 0 and len(lines(out)) == 2, "the folder at home", (code, err))
    code, out, err = run("list", "--json", env=dict(CLAUDE_CONFIG_DIR=os.path.join(home, ".claude")))
    say(code == 0 and len(lines(out)) == 2, "the folder of CLAUDE_CONFIG_DIR", (code, err))
    code, out, err = run("list")
    say(code == 2, "no folder at all", (code, out, err))
    print("--- no folder at all\n" + err)
    done = subprocess.run("cc-past list --json --from %s | head -c 1 > /dev/null; echo ${PIPESTATUS[0]}" % root, shell=True, executable="/bin/bash", capture_output=True, env=dict(os.environ, TZ="UTC"))
    say(done.stdout.strip() == b"0" and b"panic" not in done.stderr, "a closed pipe", (done.stdout, done.stderr))


def price_tables():
    root = fresh()
    book = Book(root).says(0).answers(5, "m1", tokens=(1000000, 100000, 0, 0, 0)).write()
    top = fresh()
    lab = fresh()
    def ask(text, *more, env=None):
        path = os.path.join(top, "p.toml")
        open(path, "w").write(text)
        return run("list", "--json", "--from", root, "--prices", path, *more, env=env)
    code, out, err = ask("[claude-opus-5-6]\ninput = 4\n")
    say(code == 0 and lines(out)[0]["cost_usd"] is None and lines(out)[0]["no_price"] == ["claude-opus-5-6"], "a table without a price that is needed", (code, out, err))
    code, out, err = ask("[claude-opus-5-6]\ninput = 4\noutput = 20\n")
    say(code == 0 and lines(out)[0]["cost_usd"] == 6, "whole numbers are prices", (code, out, err))
    for text in ("[claude-opus-5-6]\ninput = -4\n", "[claude-opus-5-6]\ninput = \"SECRET\"\n", "[claude-opus-5-6]\ninputs = 4\n", "[claude-opus-5-6]\ninput = nan\n", "SECRET = [\n", "claude-opus-5-6 = 5\n",
                 "[claude-opus-5-6]\ninput = inf\n", open(os.path.join(book.place, book.name + ".jsonl")).read()):
        code, out, err = ask(text)
        say(code == 2 and out == "" and "SECRET" not in err and top not in err, "a broken table of prices", (text[:60], code, out[:100], err))
        print("--- prices:", text[:40].replace("\n", " "), "\n" + err.strip())
    code, out, err = run("list", "--from", root, "--prices", os.path.join(top, "nowhere.toml"))
    say(code == 2 and top not in err, "a table that is not there", (code, err))
    open(os.path.join(lab, "lab.toml"), "w").write("")
    check.table(os.path.join(lab, "prices.toml"), PRICES)
    for told in (dict(more=["--lab", lab]), dict(env=dict(CC_LAB_HOME=lab))):
        code, out, err = run("list", "--json", "--from", root, *told.get("more", []), env=told.get("env"))
        say(code == 0 and lines(out)[0]["cost_usd"] == 6, "the prices of the lab", (told, code, out, err))
    open(os.path.join(lab, "prices.toml"), "w").write("[x]\ny = 1\n")
    code, out, err = run("list", "--json", "--from", root, "--lab", lab)
    say(code == 2 and lab not in err, "a broken table of the lab", (code, err))


def tree(root):
    all_ = {}
    for folder, folders, files in os.walk(root):
        for one in folders + files:
            path = os.path.join(folder, one)
            what = os.lstat(path)
            all_[path] = (what.st_mode, what.st_size, what.st_mtime_ns, hashlib.sha256(open(path, "rb").read()).hexdigest() if os.path.isfile(path) else None)
    return all_


def only_reads(root):
    before = tree(root)
    top = fresh()
    link = os.path.join(top, "link")
    os.symlink(root, link)
    inside = os.path.join(root, "-home-ana-shop")
    for out_ in (os.path.join(root, "page.html"), os.path.join(inside, "page.html"), os.path.join(link, "page.html"), os.path.join(root, "new", "page.html"), os.path.join(top, "..", os.path.basename(root), "page.html"),
                 os.path.join(inside, "aaaa1111-0000-4000-8000-000000000001.jsonl")):
        code, out, err = run("page", "aaaa", "--from", root, "--out", out_)
        say(code == 2 and root not in err, "no page inside of what is read", (out_.replace(root, "ROOT"), code, out, err))
        code, out, err = run("page", "aaaa", "--from", link, "--out", out_)
        say(code == 2, "no page inside of what is read, through a link", (out_.replace(root, "ROOT"), code, out, err))
    print("--- a page inside of what is read\n" + err)
    page = os.path.join(top, "page.html")
    code, out, err = run("page", "aaaa", "--from", root, "--out", page)
    print("--- a page\n" + out + err)
    say(code == 0 and os.path.getsize(page) > 1000 and os.listdir(top).count("page.html") == 1 and len(os.listdir(top)) == 2, "a page", (code, out, err, os.listdir(top)))
    code, out, err = run("page", "aaaa", "--from", root, "--out", page)
    say(code == 0, "a page in place of the old one", (code, err))
    code, out, err = run("page", "aaaa", "--from", root, "--out", top)
    say(code == 2 and top not in err, "a folder is not a page", (code, out, err))
    done = subprocess.run(["cc-past", "page", "aaaa", "--from", root, "--out", "here.html"], cwd=top, capture_output=True, env=dict(os.environ, TZ="UTC", HOME="/nonexistent"))
    say(done.returncode == 0 and os.path.exists(os.path.join(top, "here.html")), "a page in this folder", (done.returncode, done.stderr))
    for ask in (["list"], ["list", "--json"], ["show", "aaaa"], ["show", "aaaa", "--json"], ["cost"], ["cost", "--by", "agent"], ["compare", "aaaa", "aaaa"]):
        run(*ask, "--from", root)
    say(tree(root) == before, "nothing changes in what is read", "")


def odd_names():
    root = fresh()
    book = Book(root, cwd="/home/ana/we\u001b[31mird\u202eproject").says(0).answers(5, "m1", [("t1", "Ba\nsh\u001b[2J")]).result(6, "t1")
    book.says(1, "aa").answers(2, "a1", agent="aa").meta("aa", agentType="x</script><b>", description="<img src=x onerror=alert(1)> & \"q\" \u202e\u001b[31m\nnext", toolUseId="t9")
    book.write()
    for ask in (["list"], ["show", "aaaa"], ["cost", "--by", "project"], ["cost", "--by", "agent"]):
        code, out, err = run(*ask, "--from", root)
        say(code == 0 and "\u001b" not in out and "\u202e" not in out, "names cannot move the terminal", (ask, code, repr(out)[:500], err))
    page = os.path.join(fresh(), "p.html")
    code, out, err = run("page", "aaaa", "--from", root, "--out", page)
    text = open(page).read()
    say("<img" not in text and "</script><b>" not in text and "\u202e" not in text and "\u001b" not in text, "names are only text in the page")
    say("<script" not in text and "http" not in text.replace("http-equiv", "") and "style=" not in text and "src=" not in text.replace("&lt;img src=x", ""), "nothing from outside in the page",
        [text[max(0, text.find(w) - 60):text.find(w) + 60] for w in ("<script", "http", "style=") if w in text])


def twice():
    root = fresh()
    Book(root).says(0).answers(5, "m1").write()
    Book(root, cwd="/home/ana/moved").says(0).answers(5, "m1").says(10).answers(12, "m2").write()
    code, out, err = run("show", "aaaa", "--json", "--from", root)
    print("--- the same id twice\n" + err)
    say(code == 0 and json.loads(out)["requests"] == 2, "the same id in two folders", (code, out[:200], err))
    code, out, err = run("cost", "--json", "--from", root)
    say(sum(o["requests"] for o in lines(out)) == 2, "the same id in two folders counts once", out)


def only_agents():
    root = fresh()
    book = Book(root).says(0, "aa").answers(5, "a1", agent="aa").meta("aa", agentType="Explore", description="Alone")
    book.write()
    code, out, err = run("list", "--json", "--from", root)
    say(code == 0 and [(o["agents"], o["working_ms"], o["rounds"]) for o in lines(out)] == [(1, 5000, 0)], "a session of which only an agent is left", (code, out, err))
    run_ = run("show", "aaaa", "--from", root)
    say(run_[0] == 0, "and it can be shown", run_)


def main():
    root = first_example()
    if "library" in sys.argv:
        for step in (second_example, kinds_of_lines, old_versions, copies_and_usage, broken_files, clocks, nobody_can_read, twice, only_agents):
            try:
                step()
            except Exception as problem:
                say(False, "a step fell over", (step.__name__, repr(problem)[:600]))
        print("%d right, %d wrong" % (check.good, check.bad))
        return
    for step in (second_example, kinds_of_lines, old_versions, copies_and_usage, broken_files, clocks, nobody_can_read, questions, price_tables, lambda: only_reads(root), odd_names, twice, only_agents):
        try:
            step()
        except Exception as problem:  # one that fails does not hide the others
            say(False, "a step fell over", (getattr(step, "__name__", "?"), repr(problem)[:600]))
    print("%d right, %d wrong" % (check.good, check.bad))


if __name__ == "__main__":
    main()
