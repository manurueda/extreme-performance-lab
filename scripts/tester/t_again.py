"""What made each fault come out, asked again: once to the program that had it, and once to the one of now.

    t_again.py OLD NEW
"""

import shutil
import socket
import threading
import time
import unicodedata

import kit
from kit import *

OLD, NEW = (os.path.abspath(path) for path in sys.argv[1:3])
A, B = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002"
DAY = 86_400_000
README = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../crates/cc-past/README.md"), encoding="utf-8").read()
rows, ONLY = [], os.environ.get("ZQ_ONLY", "").split()


def again(number, title, ask, wanted):
    """`ask` gives what the program says now. `wanted` is that answer, or something that says whether it is fine."""
    if ONLY and number not in ONLY:
        return
    said = []
    for program in (OLD, NEW):
        kit.PROGRAM = program
        try:
            said.append(ask())
        except (Exception, SystemExit) as problem:
            said.append(f"it broke: {problem!r}")
    fine = [wanted(one) if callable(wanted) else near(one, wanted) for one in said]
    state = "fixed" if fine[1] and not fine[0] else "NOT FIXED" if not fine[1] else "fine, and the old one was too"
    rows.append((number, state))
    print(f"\n[{number}] {title}: {state}\n    old  {said[0]!r:.900}\n    now  {said[1]!r:.900}")
    if not callable(wanted):
        print(f"    want {wanted!r:.900}")


near = kit.near


def small(base, id, cwd="/home/ana/zqsaid/zqname-shop"):
    return File(base, cwd=cwd).person(0).wrote(60, f"{id}_1", tokens=(1000, 1000, 0, 0, 0))


# 1 ------------------------------------------------------------------------------------------------------------------
def halves():
    """Half of a line, and the other half 2 ms later."""
    world, wrong = World(), 0
    for turn in range(300):
        line = File().wrote(5, "m2", tokens=(1, 1, 0, 0, 0)).text().replace(SAID, "x" * 200_000, 1).encode()
        path = world.session(A, File().person(0).wrote(1, "m1").text().encode())
        out = open(path, "ab", buffering=0)

        def work():
            for _ in range(12):
                out.write(line[: len(line) // 2])
                time.sleep(0.002)
                out.write(line[len(line) // 2 :])

        thread = threading.Thread(target=work)
        thread.start()
        row = world.json("list")[0]
        thread.join()
        out.close()
        wrong += row["broken_lines"] > 0
    return f"{wrong} of 300"


def large():
    """The file ends with the first half of a line of 40 MB, and the rest comes a moment later."""
    world, wrong, seen = World(), 0, set()
    start = File().person(0).wrote(1, "m1", tokens=(1, 1, 0, 0, 0), tool=("t1", "Read")).text()
    last = File().result(5, "t1").text().rstrip("\n").replace(f"{SAID} result", "x" * 40_000_000)
    after = File().wrote(6, "m2", tokens=(1, 1, 0, 0, 0)).text()
    for turn in range(40):
        path = world.session(A, start + last[: len(last) // 2])
        rest = (last[len(last) // 2 :] + "\n" + after).encode()
        out = open(path, "ab", buffering=0)

        def finish():
            time.sleep(0.002 * turn)
            out.write(rest)

        thread = threading.Thread(target=finish)
        thread.start()
        row = world.json("list")[0]
        thread.join()
        out.close()
        wrong += row["broken_lines"] > 0
        seen.add(row["requests"])
    quiet = world.json("list")[0]
    return f"{wrong} of 40", (quiet["broken_lines"], quiet["requests"])


again("1", "a line that somebody writes in two halves is broken", halves, "0 of 300")
again("1", "a large line that ends while it is read is broken", large, ("0 of 40", (0, 2)))


# 2 ------------------------------------------------------------------------------------------------------------------
def closed():
    world, now = World(), T0 + 40 * DAY
    old = small(T0, "old")
    world.session("0d000000-0000-4000-8000-000000000001", old)
    for n in range(25):
        world.session(f"{n + 16:08x}-0000-4000-8000-000000000001", small(now - (25 - n) * 3_600_000, f"m{n}"))
    more = File(T0)
    more.lines, more.base = list(old.lines), now
    more.person(0).wrote(1800, "today_1", tokens=(1_000_000, 0, 0, 0, 0))
    world.session("ffffffff-0000-4000-8000-000000000001", more)
    at = next(n for n, r in enumerate(world.json("list")) if r["session"].startswith("ffffffff")) + 1
    return at, "ffffffff" in world.ask("list")[1], world.json("list", "--limit", "1")[0]["session"][:8], [g["cost_usd"] for g in world.json("cost", "--limit", "1", "--by", "project")]


again("2", "the place of the one just closed, whether the screen has it, and what --limit 1 answers", closed, (1, True, "ffffffff", [4.024]))


# 3 ------------------------------------------------------------------------------------------------------------------
def back():
    world = World()
    world.session(A, File().person(0).wrote(600, "m1").person(360).wrote(960, "m2"))
    one = world.json("show", A)[0]
    return one["by_agent"][0]["stretches"], one["by_agent"][0]["working_ms"], one["working_ms"]


again("3", "two stretches of 600 s, with the clock 300 s back in between", back, (2, 1_200_000, 960_000))


# 4 ------------------------------------------------------------------------------------------------------------------
def accent():
    world = World()
    for n, form in enumerate(("NFC", "NFD")):
        world.session(f"{n}{n}{n}{n}0000-0000-4000-8000-000000000001", small(T0 + n, form, "/home/ana/" + unicodedata.normalize(form, "zqname-café")))
    found = [len(world.ask("list", "--json", "--project", unicodedata.normalize(form, word))[1].splitlines()) for form in ("NFC", "NFD") for word in ("café", "CAFÉ")]
    return found, [g["sessions"] for g in world.json("cost", "--by", "project")], sorted({r["project"] for r in world.json("list", "--no-names")})


again("4", "--project café, written in two ways, with and without capital letters; the groups; the numbers of --no-names", accent, ([2, 2, 2, 2], [2], ["project 1"]))


# 6 ------------------------------------------------------------------------------------------------------------------
def ids():
    found = {}
    for id in ("msg_01AbC", "gen-17/abc", "resp_YWJj=", "a+b", "call|1", "with a space", "ñ", "\ud83d", "x" * 128, "x" * 129):
        world = World()
        world.session(A, File().person(0).wrote(5, id, tokens=(1000, 1000, 0, 0, 0), tool=(id, "Bash")).result(9, id).text().replace("\ud83d", "\\ud83d"))
        row = world.json("show", A)[0]
        found[id[:12] if len(id) < 128 else len(id)] = (row["requests"], round(row["cost_usd"], 6), sum(t["calls"] for t in row["by_tool"]), sum(t["unfinished"] for t in row["by_tool"]))
    return found


again("6", "requests, cost, calls and calls without an end, with ids that nobody expects", ids, lambda said: isinstance(said, dict) and set(said.values()) == {(1, 0.024, 1, 0)})


# 7 ------------------------------------------------------------------------------------------------------------------
def clocks():
    world = World()
    world.session(A, small(moment("2026-07-01T10:00:00Z"), "a"))
    world.session(B, small(moment("2026-12-01T10:00:00Z"), "b"))
    return {words[0]: max(len(line) for line in world.ask(*words, TZ=zone)[1].splitlines()) for zone in ("America/New_York", "Asia/Tehran", "Australia/Lord_Howe") for words in (["compare", A, B], ["list"])}


again("7", "the widest line with two clocks", clocks, lambda said: isinstance(said, dict) and max(said.values()) <= 80)


# 8 and 9 ------------------------------------------------------------------------------------------------------------
def strangers():
    world = World()
    world.session(A, small(T0, "m"))
    agent = lambda id: File(T0, id).task(3).wrote(8, f"msg_{id}", tokens=(1_000_000, 0, 0, 0, 0))
    for id in ("a1b2c3", "side_question-1a2b", "researcher@team", "a.b", "con espacio", "x" * 129):
        world.agent(A, id, agent(id), meta("zqname", None))
    world.write(os.path.join(world.project, A, "subagents", "more", "agent-a9.jsonl"), agent("a9").text())
    row = world.json("show", A)[0]
    said = world.ask("show", A)
    return row["agents"], row["unread_files"], said[2].count("name that is not of Claude Code"), "\nnot read" in said[1], round(row["cost_usd"], 6)


def main_too():
    world = World()
    world.session(A, File().person(0).wrote(2, "msg_1", tool=("t1", "Agent")).result(9, "t1"))
    world.agent(A, "main", File(T0, "main").task(3).wrote(8, "msg_a1"), meta("zqname secret", "t1"))
    row, said = world.json("show", A, "--no-names")[0], world.ask("show", A, "--no-names")
    return any("zqname" in text for text in (json.dumps(row), *said[1:])), row["unread_files"], said[2].strip()


again("8", "7 files of agents: how many it reads, how many it says that it does not, notices, whether the screen says it, and the cost", strangers, (3, 4, 4, True, 12.024))
again("9", "with --no-names, a name of an agent called main comes out", main_too, lambda said: said[:2] == (False, 1) and "not of Claude Code" in said[2])


# 10 -----------------------------------------------------------------------------------------------------------------
def paths():
    found = {}
    for name in ("C:/Users/zqsaid/models/x", "file:///home/zqsaid/x.gguf", "../zqsaid/x", "./zqsaid", "http://zqsaid.example/x", ".zqsaid", "a/./zqsaid", "a/../zqsaid"):
        world = World()
        world.session(A, File().person(0).wrote(2, "msg_1", name, (1, 1, 1, 1, 1), ("t1", name), effort=name).result(5, "t1"))
        world.agent(A, "a1", File(T0, "a1").task(3).wrote(8, "msg_a1", name, tool=("ta", name)), meta("zqname one", "t1", name, effort=name))
        said = [*world.ask("show", A), *world.ask("show", A, "--json"), *world.ask("cost", "--by", "model"), *world.ask("cost", "--by", "agent", "--json")]
        found[name] = any(isinstance(one, str) and SAID in one for one in said)
    return found


again("10", "paths that come out as the name of something", paths, lambda said: isinstance(said, dict) and not any(said.values()))


# 11 -----------------------------------------------------------------------------------------------------------------
def places():
    world, found = World(), []
    world.session(A, small(T0, "m"))
    copy = os.path.join(world.root, "backup")
    shutil.copytree(world.claude, copy)
    one = os.path.join(copy, "projects", os.path.basename(world.project))
    for to, start, env in ((copy + "/projects/p.html", one, {}), (copy + "/projects/p.html", one + "/", {}), (world.claude + "/projects/p.html", None, {"CLAUDE_CONFIG_DIR": copy}), (world.claude + "/p.html", None, {"CLAUDE_CONFIG_DIR": copy})):
        code, out, err = world.ask("page", "aaaa", "--out", to, *(["--from", start] if start else []), **env)
        found.append((code, os.path.exists(to)))
        if os.path.exists(to):
            os.unlink(to)
    code, out, err = world.ask("page", "aaaa", "--out", "../p.html", "--from", ".", cwd=one)
    return [*found, (code, os.path.exists(copy + "/projects/p.html"))]


again("11", "pages among the conversations: how it ends and whether it is there", places, [(2, False)] * 5)


# 12 -----------------------------------------------------------------------------------------------------------------
def filters():
    world = World()
    world.session(A, small(T0, "a", "/home/ana/zqname-good"))
    world.session(B, small(T0 - DAY, "b", "/home/ana/zqname-bad").raw("broken").raw("broken too"))
    return [world.ask(*words)[2] for words in (["list", "--project", "good"], ["cost", "--project", "good"], ["list", "--limit", "1"], ["cost", "--limit", "1"], ["list", "--since", "2026-12-01"])], world.ask("list")[2]


again("12", "what it says of the sessions that a filter leaves out, and without a filter", filters, ([""] * 5, "cc-past: 2 lines are broken, and what they had is not counted\n"))


# 13 -----------------------------------------------------------------------------------------------------------------
def hours():
    world = World()
    world.session(A, small(T0, "a"))
    return [(world.ask(command, f"{flag}={when}", "--json")[0]) for command in ("list", "cost") for flag in ("--since", "--until") for when in ("2026-12-01T22:00:00", "2026-12-01 22:00", "2026-12-01T22:00:00Z")], world.ask("list", "--since=2026-12-01", "--until=2026-12-01", "--json")[0]


again("13", "a day with an hour: how it ends, and with only the day", hours, ([2] * 12, 0))


# 14 -----------------------------------------------------------------------------------------------------------------
def errors():
    world = World()
    world.session(A, small(T0, "a"))
    os.mkfifo(os.path.join(world.project, "ffff0000-0000-4000-8000-000000000000.jsonl"))
    listener, here = socket.socket(socket.AF_UNIX), os.getcwd()
    os.chdir(world.project)
    listener.bind("eeee0000-0000-4000-8000-000000000000.jsonl")
    os.chdir(here)
    said = [world.ask("page", "aaaa", "--out", "new/p.html"), world.ask("show", "ffff"), world.ask("show", "eeee"), world.ask("list", "--since", "today")]
    return [(code, next(iter(err.strip().splitlines()), "").replace(world.root, "…")) for code, out, err in said]


again("14", "errors that say what to do: a folder that is not there, a pipe, a socket, and a day in words", errors, lambda said: isinstance(said, list) and all(code == 2 and "invalid input" not in text and "uncategorized" not in text and "four digit" not in text and "cc-past: the page: entity" not in text for code, text in said))


# 15 -----------------------------------------------------------------------------------------------------------------
def twice():
    world, other = World(), None
    world.session(A, small(T0, "m"))
    other = os.path.join(world.projects, "-home-ana-other")
    world.session(A, small(T0, "z", "/home/ana/zqname-other").person(70).wrote(80, "z_2"), other)
    notes = [world.ask(*words)[2].count("2 projects have the session") for words in (["show", "aaaa"], ["compare", A, "aaaa"], ["page", A, "--out", "p.html"])]
    return notes, [r["project"] for r in world.json("show", A, "--from", other)], [r["project"] for r in world.json("show", A, "--from", world.project)], world.ask("show", "aaaa", "--from", other)[2]


again("15", "a session in two folders: whether it says so, and the one of each folder with --from", twice, ([1, 1, 1], ["zqname-other"], ["zqname-shop"], ""))


# 16 and 17 --------------------------------------------------------------------------------------------------------
def names():
    world = World()
    world.session(A, small(T0, "m", "/home/ana/zqname" + "x" * 300))
    return len(world.json("list")[0]["project"]), "names have up to 200 letters" in README, "Names are whole there" in README


def quotes():
    world = World(None)
    world.session(A, File().person(0).wrote(2, "m1", "us.anthropic.claude-opus-5-6-v1:0", (1_000_000, 0, 0, 0, 0)))
    five = "input = 4\noutput = 20\ncache_read = 0.2\ncache_write_5m = 5\ncache_write_1h = 8\n"
    table = lambda name, file: ["--prices", world.write(os.path.join(world.root, file), f"[{name}]\n{five}")]
    without, within = world.ask("list", *table("us.anthropic.claude-opus-5-6-v1:0", "a.toml")), world.json("list", *table('"us.anthropic.claude-opus-5-6-v1:0"', "b.toml"))
    return without[0], "in quotes" in without[2], within[0]["cost_usd"]


def lab():
    """The place that the README says, for who has no lab: a folder with only that file."""
    found = []
    for env, folder in (({}, "home/.local/share/cc-lab"), ({"XDG_DATA_HOME": "{root}/data"}, "data/cc-lab")):
        world = World(None)
        world.session(A, small(T0, "m"))
        world.write(os.path.join(world.root, folder, "prices.toml"), PRICES)
        env = {key: value.replace("{root}", world.root) for key, value in env.items()}
        found.append(world.json("list", CC_LAB_HOME=None, **env)[0]["cost_usd"])
    return found, all(words in README for words in ("`~/.local/share/cc-lab` on Linux", "`cc-lab` in `XDG_DATA_HOME`", "`~/Library/Application Support/cc-lab` on a Mac", "goes in quotes"))


again("16", "the letters of a long name in JSON, and what the README says", names, (200, True, False))
again("17", "a name with dots without quotes: how it ends, whether it says so, and with them", quotes, (2, True, 4.0))
again("17", "the places of the lab that the README says", lab, ([0.024, 0.024], True))


# 18 -----------------------------------------------------------------------------------------------------------------
def unseen():
    world, name = World(), "\u200b\u200b\u2060"
    world.session(A, File(cwd="/home/ana/" + name).person(0).wrote(2, "m1", tool=("t1", "Agent")).result(9, "t1"))
    world.agent(A, "a1", File(T0, "a1").task(3).wrote(8, "x1"), meta(name, "t1"))
    row = world.json("show", A)[0]
    screen = world.ask("show", A)[1]
    return row["project"], row["by_agent"][1]["name"], [line.split()[0] for line in screen.split("Agents: ")[1].splitlines()[3:5]], world.ask("list")[1].splitlines()[3].split()[3]


again("18", "names of letters that nobody can see", unseen, (None, None, ["main", "a1"], "unknown"))

print("\n" + ", ".join(f"{number}: {state}" for number, state in rows))
