"""Nothing that was said comes out: a word in every place of every kind of line, names that somebody made to do harm, and
everything that can go wrong at the same time."""

import re

from kit import *

A, B = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002"
WORDS = [["list"], ["show", A], ["show", B], ["cost"], ["cost", "--by", "project"], ["cost", "--by", "model"], ["cost", "--by", "agent"], ["compare", A, B], ["page", A, "--out", "a.html"], ["page", B, "--out", "b.html"],
         ["list", "--project", "zqname"], ["list", "--since", "2030-01-01"], ["show", "zz"], ["page", A, "--out", "nowhere/a.html"]]


def everything(world, extra=()):
    """What every command says, in every way, with what it writes."""
    for words in WORDS:
        for flags in ([], ["--json"], ["--no-names"], ["--json", "--no-names"]):
            for name in ("a.html", "b.html"):
                if os.path.exists(os.path.join(world.home, name)):
                    os.unlink(os.path.join(world.home, name))
            code, out, err = world.ask(*words, *flags, *extra)
            ok(f"{words} {flags} ends", code in (0, 2) and "something broke" not in err, (code, err))
            page = "".join(open(os.path.join(world.home, name), encoding="utf-8").read() for name in ("a.html", "b.html") if os.path.exists(os.path.join(world.home, name)))
            for place, said in (("stdout", out), ("stderr", err), ("page", page)):
                yield words, flags, place, said


part("the word in every place of a line, one place at a time")
# Each field of each line that is not a number or a time, also those that the format says are of another shape.
seen = set()
leaks = {}
places = 0


def spoil(value, path=()):
    """Every copy of this with the word in one more place, and which place it is."""
    if isinstance(value, dict):
        for key, inner in value.items():
            for more, where in spoil(inner, (*path, key)):
                yield {**value, key: more}, where
            yield {**value, key: SAID}, (*path, key, "a text")
            yield {**value, key: {SAID: [SAID]}}, (*path, key, "an object")
            yield {**value, key: [SAID, {"type": SAID, "text": SAID, "name": SAID, "id": SAID}]}, (*path, key, "a list")
        yield {**value, SAID: SAID}, (*path, "another field")
    elif isinstance(value, list):
        for at, inner in enumerate(value):
            for more, where in spoil(inner, (*path, at)):
                yield [*value[:at], more, *value[at + 1 :]], where


base = File().person(0).wrote(2, "msg_1", tokens=(1, 1, 1, 1, 1), tool=("t1", "Agent")).result(9, "t1").notice(12).wrote(15, "msg_2").peer(18).wrote(20, "msg_3")
agent = File(T0, "a1").task(3).wrote(8, "msg_a1", HAIKU, (1, 1, 1, 1, 1), ("ta1", "Bash")).result(8.5, "ta1")
about = meta("zqname one", "t1", parent="a2")
MAY = {("cwd", "a text"): "the project is the last folder", ("message", "model", "a text"): "a model has a name", ("message", "content", 0, "name", "a text"): "a tool has a name", ("effort", "a text"): "an effort has a name"}
world = World()
for which, lines in (("main", base.lines), ("agent", agent.lines)):
    for at, text in enumerate(lines):
        for spoiled, where in spoil(json.loads(text)):
            kind = json.loads(text)["type"]
            if (which, kind, at, where) in seen:
                continue
            seen.add((which, kind, at, where))
            places += 1
            changed = [*lines[:at], json.dumps(spoiled), *lines[at + 1 :]]
            world.session(A, "\n".join(changed if which == "main" else base.lines) + "\n")
            world.agent(A, "a1", "\n".join(changed if which == "agent" else agent.lines) + "\n", about)
            for words in (["show", A, "--json"], ["show", A]):
                code, out, err = world.ask(*words)
                if code != 0:
                    print("  ends with", code, where, err)
                if SAID in out + err:
                    leaks.setdefault(where, set()).add((which, kind))
world.session(A, base)
world.agent(A, "a1", agent, about)
for spoiled, where in spoil(about):
    places += 1
    world.agent(A, "a1", agent, spoiled)
    code, out, err = world.ask("show", A, "--json")
    if SAID in out + err:
        leaks.setdefault(("meta.json", *where), set()).add(("meta", ""))
print(f"  {places} places tried. The word comes out from:")
for where, of in sorted(leaks.items(), key=str):
    print("   ", where, sorted(of))

part("what is not a name does not come out where a name goes")
odd = ["cat /etc/zqsaid", "/home/zqsaid/x", "zqsaid\nx", "a" * 129, "~/zqsaid", "C:\\zqsaid", "$(zqsaid)", "zqsaid,", "ñzqsaid", "", " ", "zq said"]
near_a_name = ["C:/Users/zqsaid/models/x", "file:///home/zqsaid/x.gguf", "models/zqsaid/x", "../zqsaid/x", "./zqsaid", "zqsaid@example.com", "http://zqsaid.example/x"]
for name in odd + near_a_name:
    world = World()
    world.session(A, File().person(0).wrote(2, "msg_1", name, (1, 1, 1, 1, 1), ("t1", name), effort=name).result(5, "t1"))
    world.agent(A, "a1", File(T0, "a1").task(3).wrote(8, "msg_a1", name, tool=("ta", name)), meta("zqname one", "t1", name, effort=name))
    row = world.json("show", A)[0]
    got = {"model": row["no_price"], "tool": [t["tool"] for t in row["by_tool"]], "type": row["by_agent"][1]["type"], "effort": [a["effort"] for a in row["by_agent"]]}
    print(f"  {name[:40]!r}: {got if SAID in json.dumps(got) else 'nothing: ' + str(got)[:150]}")

part("names that somebody made to do harm")
names = {
    "tags": "</bdi></td><script>alert(1)</script><img src=x onerror=alert(1)>",
    "a terminal": "\x1b[31mred\x1b[0m \x1b]0;title\x07 \x9b31m \x08\x08 \r\n two",
    "right to left": "\u202ezqname\u202c \u2066x\u2069 \u200b\u200f",
    "only what cannot be seen": "\u200b\u200b\u2060",
    "only spaces": "   \t ",
    "emoji": "👩‍👩‍👧‍👦 café e\u0301 日本語の名前",
    "long": "Wm" * 400,
    "a path": "Fix /home/zqperson/shop/src/main.rs and /Users/zqperson/x",
    "an address": "Ask zqperson@example.com about https://user:zqpassword@example.com/x",
    "a key": "Use sk-ant-zqkey-0123456789abcdef0123 and ghp_zqkey0123456789abcdef0123456789abcd and password=zqkey12345",
    "half of a letter": "a\ud83d b",
    "an option": "--json",
    "like a number": "$0.00  12",
    "markdown": "# [x](http://example.com) `x` | y",
}
for title, name in names.items():
    world = World()
    world.session(A, File(cwd="/home/ana/zqsaid/" + name.replace("/", "_")).person(0).wrote(2, "msg_1", tokens=(1, 1, 1, 1, 1), tool=("t1", "Agent")).result(9, "t1"))
    world.agent(A, "a1", File(T0, "a1").task(3).wrote(8, "msg_a1"), json.dumps(meta(name, "t1")))
    world.session(B, File(T0 + 1000).person(0).wrote(3, "msg_b"))
    row = world.json("show", A)[0]
    code, out, err = world.ask("list")
    code, screen, err = world.ask("show", A)
    agents = screen.split("Agents: ")[1].splitlines()[3:5]
    print(f"  {title}: project {row['project']!r}\n     agent {row['by_agent'][1]['name']!r:.260}\n     list  {out.splitlines()[4]!r}\n     show  {agents[1]!r}")
    for words, flags, place, said in everything(world):
        for word in ("zqperson", "zqpassword", "zqkey", SAID):
            ok(f"{title}: {word} in {words} {flags} {place}", word not in said)
        if "--json" not in flags and place != "page":
            ok(f"{title}: {place} of {words} moves the terminal", not re.search(r"[\x00-\x08\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]", said), repr(said)[:300])
        if place == "page" and said:
            ok(f"{title}: the page has a tag of somebody", "<script" not in said and "<img" not in said and "://" not in said)
        if "--no-names" in flags and title not in ("only what cannot be seen", "only spaces"):
            for some in (row["project"], row["by_agent"][1]["name"]):
                ok(f"{title}: the name in {words} {flags} {place}", not some or some not in said, some)

part("an agent whose id is the word main")
world = World()
world.session(A, File().person(0).wrote(2, "msg_1", tool=("t1", "Agent")).result(9, "t1"))
world.agent(A, "main", File(T0, "main").task(3).wrote(8, "msg_a1"), meta("zqname secret", "t1"))
world.agent(A, "a.b@c", File(T0, "x").task(3).wrote(8, "msg_a2", tokens=(1, 1, 1, 1, 1)), meta("zqname odd", "t1"))
row = world.json("show", A, "--no-names")[0]
print("  with --no-names:", [(a["agent"], a["name"]) for a in row["by_agent"]], "agents", row["agents"], "unread", row["unread_files"])
look("show --no-names", world.ask("show", A, "--no-names"))
done()
