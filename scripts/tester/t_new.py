"""Whether what was fixed brought something new. The old program says what is only the change that somebody wanted.

    t_new.py OLD NEW LAB
"""

import re
import shutil

import kit
from kit import *

OLD, NEW, LAB = (os.path.abspath(path) for path in sys.argv[1:4])
A, B = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002"
DAY = 86_400_000
kit.PROGRAM = NEW


def both(title, ask):
    print(f"  {title}")
    for name, program in (("old", OLD), ("now", NEW)):
        kit.PROGRAM = program
        try:
            said = ask()
        except (Exception, SystemExit) as problem:
            said = f"it broke: {problem!r}"
        print(f"    {name}  {said!r:.700}")
    kit.PROGRAM = NEW


def small(base, id, cwd="/home/ana/zqsaid/zqname-shop"):
    return File(base, cwd=cwd).person(0).wrote(60, f"{id}_1", tokens=(1000, 1000, 0, 0, 0))


part("the year in the list, when the last to end began in another year")
world = World()
first = small(moment("2026-12-30T10:00:00Z"), "old")
again = File()
again.lines, again.base = list(first.lines), moment("2027-01-20T09:00:00Z")
again.person(0).wrote(600, "today")
world.session("0d000000-0000-4000-8000-000000000001", first)
world.session("ffffffff-0000-4000-8000-000000000001", again)
for n in range(5):
    world.session(f"{n + 16:08x}-0000-4000-8000-000000000001", small(moment(f"2027-01-{n + 11:02}T10:00:00Z") + n * 3_600_000, f"m{n}"))
for name, program in (("old", OLD), ("now", NEW)):
    kit.PROGRAM = program
    look(name, world.ask("list"))
kit.PROGRAM = NEW


part("forks and workflows, by hand")
MAIN = [("person", 0), ("wrote", 5, "msg_1", ("t1", "Bash")), ("result", 8, "t1"), ("wrote", 10, "msg_2", None), ("wrote", 11, "msg_2", ("CALL", "Agent"))]
USED = (100, 10, 1000, 0, 0)


def begun(call="t2"):
    file = File().person(0).wrote(5, "msg_1", tokens=USED, tool=("t1", "Bash")).result(8, "t1")
    return file.wrote(10, "msg_2", tokens=USED).wrote(11, "msg_2", tokens=USED, tool=(call, "Agent"))


def fork(call="t2", copied=None, broken=0):
    """It begins with a copy of what whoever launched it knew, and the result of its call has what it has to do."""
    file = File(agent="f1")
    file.lines = [json.dumps({**json.loads(line), "agentId": "f1", "isSidechain": True}) for line in begun(call).lines[:copied]]
    file.lines[3:3] = [f"{SAID} broken"] * broken
    asked = [{"type": "tool_result", "tool_use_id": call, "content": [{"type": "text", "text": SAID}]}, {"type": "text", "text": f"{SAID} do this"}]
    file.put("user", 11.2, message={"role": "user", "content": asked})
    return file.wrote(15, "msg_f1", tokens=USED, tool=("tf1", "Read")).result(17, "tf1").wrote(40, "msg_f2", tokens=USED)


def of(row, id):
    return next(({k: one[k] for k in ("started", "ended", "stretches", "working_ms", "requests", "tools", "parent", "type")} for one in row["by_agent"] if one["agent"] == id), None)


def when(s):
    return stamp(T0 + round(s * 1000))


def steps(row):
    return [(one["agent"], round((moment(one["started"]) - T0) / 1000, 3), one["ms"]) for one in row["path"]]


def numbers(row):
    return {k: row[k] for k in ("requests", "agents", "elapsed_ms", "working_ms", "waiting_ms", "broken_lines", "unread_files", "untimed_requests")}


for call in ("t2", "call|2"):
    world = World()
    world.session(A, begun(call).result(41, call).wrote(45, "msg_3", tokens=USED))
    world.agent(A, "f1", fork(call), meta("zqname fork", call, "fork"))
    row = world.json("show", A)[0]
    eq(f"a fork ({call}): what it did", of(row, "f1"), {"started": when(11.2), "ended": when(40), "stretches": 1, "working_ms": 28_800, "requests": 2, "tools": 1, "parent": "main", "type": "fork"})
    eq(f"a fork ({call}): who the end waited for", steps(row), [("main", 0, 11_000), ("f1", 11, 30_000), ("main", 41, 4_000)])
    eq(f"a fork ({call}): the session", numbers(row), {"requests": 5, "agents": 1, "elapsed_ms": 45_000, "working_ms": 45_000, "waiting_ms": 0, "broken_lines": 0, "unread_files": 0, "untimed_requests": 0})
    eq(f"a fork ({call}): the main one", {k: of(row, "main")[k] for k in ("requests", "tools", "working_ms")}, {"requests": 3, "tools": 2, "working_ms": 45_000})
    eq(f"a fork ({call}): by its type", [(g["key"], g["requests"]) for g in world.json("cost", "--by", "agent")], [("main", 3), ("fork", 2)])
world.agent(A, "f1", fork(broken=2), meta("zqname fork", "t2", "fork"))
world.session(A, "\n".join([*begun().lines[:3], *[f"{SAID} broken"] * 2, *begun().lines[3:]]) + "\n" + File().result(41, "t2").wrote(45, "msg_3", tokens=USED).text())
print("  two broken lines that a fork has copied:", numbers(world.json("show", A)[0]), world.ask("list")[2].strip())
os.unlink(os.path.join(world.project, A, "subagents", "agent-f1.meta.json"))
row = world.json("show", A)[0]
print("  without the file that says its call:", numbers(row), of(row, "f1"), steps(row))
eq("a fork without its meta counts once", (row["requests"], sum(one["requests"] for one in row["by_agent"])), (5, 5))

inside = lambda world, id, file, about=None, folder="workflows/wf_1": [
    world.write(os.path.join(world.project, A, "subagents", folder, f"agent-{id}.jsonl"), file.text()),
    about and world.write(os.path.join(world.project, A, "subagents", folder, f"agent-{id}.meta.json"), json.dumps(about)),
]


def flow(world, ends, notice):
    main = begun().result(41, "t2").wrote(45, "msg_3", tokens=USED).wrote(50, "msg_4", tokens=USED, tool=("t3", "Workflow")).result(ends, "t3")
    main = main.wrote(52, "msg_5", tokens=USED).notice(91) if notice else main
    world.session(A, main.wrote(95, "msg_6", tokens=USED))
    world.agent(A, "f1", fork(), meta("zqname fork", "t2", "fork"))
    for id, start, end in (("w1", 51 if notice else 50.5, 80), ("w2", 51.5 if notice else 50.6, 90)):
        inside(world, id, File(agent=id).task(start).wrote(end, f"msg_{id}", tokens=USED), {"agentType": "workflow-subagent", "description": f"zqname {id}"})
    world.write(os.path.join(world.project, A, "subagents", "workflows", "wf_1", "journal.jsonl"), f'{{"type":"{SAID}"}}\nnot json\n')


world = World()
flow(world, 50.5, True)
row = world.json("show", A)[0]
eq("a workflow behind: who the end waited for", steps(row), [("main", 0, 11_000), ("f1", 11, 30_000), ("main", 41, 11_000), ("w2", 52, 38_000), ("main", 91, 4_000)])
eq("a workflow behind: the session", numbers(row), {"requests": 10, "agents": 3, "elapsed_ms": 95_000, "working_ms": 94_000, "waiting_ms": 1_000, "broken_lines": 0, "unread_files": 0, "untimed_requests": 0})
eq("a workflow behind: its agents", [(one["agent"], one["parent"], one["type"], one["name"]) for one in row["by_agent"]], [("main", None, "main", None), ("f1", "main", "fork", "zqname fork"), ("w1", "main", "workflow-subagent", "zqname w1"), ("w2", "main", "workflow-subagent", "zqname w2")])
look("show", world.ask("show", A))
flow(world, 90.2, False)
row = world.json("show", A)[0]
eq("a workflow in front: who the end waited for", steps(row), [("main", 0, 11_000), ("f1", 11, 30_000), ("main", 41, 9_000), ("w2", 50, 40_200), ("main", 90.2, 4_800)])


part("the same agent in two folders")
for title, second in (("a copy", File(agent="a1").task(3).wrote(8, "msg_a1", tokens=USED)),
                      ("a copy that goes on", File(agent="a1").task(3).wrote(8, "msg_a1", tokens=USED).later(20).wrote(30, "msg_a2", tokens=USED)),
                      ("another one", File(agent="a1").task(50).wrote(58, "msg_b1", tokens=USED))):
    world = World()
    world.session(A, File().person(0).wrote(2, "msg_1", tokens=USED, tool=("t1", "Workflow")).result(9, "t1"))
    inside(world, "a1", File(agent="a1").task(3).wrote(8, "msg_a1", tokens=USED), meta("zqname one"))
    inside(world, "a1", second, meta("zqname one"), "workflows/wf_2")
    row = world.json("show", A)[0]
    print(f"  {title}: requests {row['requests']}, agents {row['agents']}, unread {row['unread_files']}, stderr {world.ask('show', A)[2].strip()!r}")


part("forks, teams and workflows as people have published them")
# github.com/anthropics/claude-code/issues: 97978 and 118570 (forks), 98550 and 58434 (teams), 109279 and 118614 (workflows).
PART = (100, 4, 1000, 0, 0)


def published(call, others, only_text):
    """A line that says where it comes from, a copy of the last answer of whoever launched it, and what it has to do."""
    file = File(agent="f").raw(json.dumps({"type": "fork-context-ref", "agentId": "f", "parentSessionId": A, "parentLastUuid": SAID, "contextLength": 16}))
    file.wrote(11, "msg_2", tokens=PART, tool=(call, "Agent"), parentUuid=None)
    blocks = [{"type": "tool_result", "tool_use_id": id, "content": [{"type": "text", "text": SAID}]} for id in others]
    file.put("user", 12, message={"role": "user", "content": SAID if only_text else [*blocks, {"type": "text", "text": SAID}]})
    return file.wrote(15, f"msg_{call}", tokens=USED).wrote(20, f"msg_{call}_b", tokens=USED)


for only_text in (False, True):
    for known in (True, False):
        world = World()
        main = File().person(0).wrote(5, "msg_1", tokens=USED).wrote(10, "msg_2", tokens=USED, tool=("t1", "Agent")).wrote(11, "msg_2", tokens=USED, tool=("t2", "Agent"))
        world.session(A, main.result(11.5, "t1").result(11.5, "t2").wrote(13, "msg_3", tokens=USED).notice(21).wrote(25, "msg_4", tokens=USED))
        for id, call in (("a0000000000000001", "t1"), ("a0000000000000002", "t2")):
            about = {"agentType": "fork", "description": f"zqname {call}", "isFork": True, **({"toolUseId": call} if known else {})}
            world.agent(A, id, published(call, ["t1", "t2"], only_text), about)
        row = world.json("show", A)[0]
        title = f"two forks ({'only a text' if only_text else 'with results'}, {'with' if known else 'without'} its call)"
        eq(f"{title}: the session", (row["requests"], row["tokens"]["output"], row["agents"], row["unread_files"], row["broken_lines"]), (8, 80, 2, 0, 0))
        for id in ("a0000000000000001", "a0000000000000002"):
            eq(f"{title}: {id}", of(row, id), {"started": when(12), "ended": when(20), "stretches": 1, "working_ms": 8_000, "requests": 2, "tools": 0, "parent": "main", "type": "fork"})
world = World()
world.session(A, File().person(0).wrote(2, "msg_1", tokens=USED, tool=("t1", "Agent")).result(3, "t1").wrote(30, "msg_2", tokens=USED))
for n, name in enumerate(("with-dash", "with_line", "with.dot", "dise\u00f1o", "the shop", "x" * 120)):
    about = {"agentType": name, "name": name, "taskKind": "in_process_teammate", "model": OPUS}
    world.agent(A, f"a{name}-00000000000000a{n}", File(agent=name).task(4 + n).wrote(10 + n, f"msg_a{n}", tokens=USED), about)
row = world.json("show", A)[0]
print("  a team:", [(one["agent"][:20], one["type"], one["requests"]) for one in row["by_agent"]], "unread", row["unread_files"], "of 6")
print("\n".join("  ! " + line for line in world.ask("show", A)[2].splitlines()))
world = World()
world.session(A, File().person(0).wrote(2, "msg_1", tokens=USED, tool=("t1", "Workflow")).result(9, "t1"))
inside(world, "a0123456789abcdef", File(agent="w").task(3).wrote(8, "msg_w1", tokens=USED), {"agentType": "workflow-subagent"}, "workflows/wf_1a2b3c4d-5e6")
world.session(B, File().person(100).wrote(102, "msg_9", tokens=USED, tool=("t9", "Workflow")).result(103, "t9"))
os.makedirs(os.path.join(world.project, B, "subagents", "workflows"))
os.symlink(os.path.join(world.project, A, "subagents", "workflows", "wf_1a2b3c4d-5e6"), os.path.join(world.project, B, "subagents", "workflows", "wf_1a2b3c4d-5e6"))
for id in (A, B):
    row = world.json("show", id)[0]
    print(f"  a workflow that another session goes on with, {id[:4]}: requests {row['requests']}, agents {row['agents']}, unread {row['unread_files']}, stderr {world.ask('show', id)[2].strip()!r}")
eq("all of it, once", sum(group["requests"] for group in world.json("cost")), 3)


part("an agent that is no fork, with a call of its own that is called like the one that launched it")
world = World()
world.session(A, File().person(0).wrote(2, "msg_1", tokens=USED, tool=("call_1", "Agent")).result(60, "call_1").wrote(61, "msg_2", tokens=USED))
own = File(agent="a1").task(3).wrote(10, "msg_a1", tokens=USED, tool=("call_0", "Read")).result(12, "call_0").wrote(20, "msg_a2", tokens=USED, tool=("call_1", "Read")).result(22, "call_1")
world.agent(A, "a1", own.wrote(59, "msg_a3", tokens=USED), meta("zqname one", "call_1"))
both("requests of the session and of the agent, stretches and time", lambda: (world.json("show", A)[0]["requests"], *[of(world.json("show", A)[0], "a1")[k] for k in ("requests", "stretches", "working_ms")]))


part("two answers that nobody has asked for yet")
world = World()
world.session(A, small(T0, "m"))
world.session(B, small(T0 + 5000, "b").raw("broken"))
both("a session next to itself", lambda: world.ask("compare", A, A))
both("a page in JSON", lambda: world.ask("page", A, "--out", "p.html", "--json"))


part("folders inside of folders, links, and names that nobody may see")
world = World()
world.session(A, File().person(0).wrote(2, "msg_1", tokens=USED, tool=("t1", "Workflow")).result(9, "t1"))
deep = "/".join(["zqsaid"] * 130)
inside(world, "a1", File(agent="a1").task(3).wrote(8, "msg_a1", tokens=USED), None, "/".join(["zqsaid"] * 128))
inside(world, "a2", File(agent="a2").task(3).wrote(8, "msg_a2", tokens=USED), None, deep)
inside(world, "a3", File(agent="a3").task(3).wrote(8, "msg_a3", tokens=USED), None, "closed-zqsaid")
folder = os.path.join(world.project, A, "subagents")
os.chmod(os.path.join(folder, "closed-zqsaid"), 0)
os.symlink("/etc", os.path.join(folder, "link-zqsaid"))
os.symlink("/etc/passwd", os.path.join(folder, "agent-zqsaid.jsonl"))
os.symlink("/etc/passwd", os.path.join(folder, "agent-a9.meta.json"))
for name in ("agent-zqsaid name.jsonl", "agent-.jsonl", "agent-main.jsonl", "agent-zqsaid\n\x1b[31m.jsonl", "agent-\u202ezqsaid.jsonl", "notes-zqsaid.jsonl", "agent-zqsaid.txt"):
    world.write(os.path.join(folder, name), File(agent="x").task(3).wrote(8, "msg_x", tokens=USED).text())
with open(os.path.join(os.fsencode(folder), b"agent-zqsaid\xff.jsonl"), "wb") as out:
    out.write(b"{}\n")
code, out, err = world.ask("show", A)
print("  ends with", code, "\n" + "\n".join("  ! " + line for line in err.splitlines()))
row = world.json("show", A)[0]
print("  ", numbers(row), [one["agent"] for one in row["by_agent"]])
said = "".join(text for words in (["show", A], ["show", A, "--json"], ["list"], ["cost"], ["page", A, "--out", "p.html"], ["show", A, "--no-names"]) for text in world.ask(*words)[1:]) + open(os.path.join(world.home, "p.html")).read()
# The link has a name that could be an id, and an id is always said.
ok("no name of a file comes out", SAID not in said.replace("the agent zqsaid of the session", ""), re.findall(r".{60}zqsaid.{20}", said)[:3])
os.chmod(os.path.join(folder, "closed-zqsaid"), 0o700)


part("what a fork, a workflow and an odd id can say")
world = World()
odd = f"{SAID} call|\u00f1"
main = begun(odd).result(41, odd).wrote(45, f"{SAID} request", tokens=USED).wrote(46, f"/home/{SAID}", tokens=USED, tool=(f"../{SAID}", "Workflow")).result(47, f"../{SAID}")
world.session(A, main)
world.agent(A, "f1", fork(odd), meta("zqname fork", odd, "fork"))
inside(world, "w1", File(agent="w1").task(46.5).wrote(50, f"w {SAID}", tokens=USED, tool=(f"u {SAID}", "Read")).result(51, f"u {SAID}"), meta("zqname w1", f"../{SAID}", "workflow-subagent"))
world.session(B, small(T0 + 5000, "b"))
wrong = []
for words in (["list"], ["show", A], ["cost", "--by", "agent"], ["cost", "--by", "model"], ["compare", A, B], ["page", A, "--out", "p.html"], ["show", "f1"], ["show", odd]):
    for flags in ([], ["--json"], ["--no-names"], ["--json", "--no-names"]):
        code, out, err = world.ask(*words, *flags)
        page = open(os.path.join(world.home, "p.html")).read() if words[0] == "page" and "--json" not in flags else ""
        if words[1:] != [odd] and SAID in out + err + page or "--no-names" in flags and "zqname" in out + err + page:
            wrong.append((words, flags, re.findall(r".{40}zq\w+.{20}", out + err + page)[:2]))
ok("nothing of it comes out", not wrong, wrong[:4])
row = world.json("show", A)[0]
eq("odd ids: how many", (row["requests"], sum(t["calls"] for t in row["by_tool"]), sum(t["unfinished"] for t in row["by_tool"]), of(row, "f1")["requests"]), (7, 5, 0, 2))
print("   who the end waited for:", steps(row))


part("lists that are no message, and a picture next to a task")
world = World()
world.session(A, begun().result(60, "t2").wrote(61, "msg_3", tokens=USED))
picture = [{"type": "image", "source": {"data": SAID}}]
agent = File(agent="a1").user(12, [{"type": "text", "text": SAID}, *picture]).wrote(15, "msg_a1", tokens=USED, tool=("ta1", "Read")).result(16, "ta1")
agent.user(16, picture, isMeta=True).wrote(20, "msg_a2", tokens=USED).later(40).wrote(45, "msg_a3", tokens=USED).user(46, [{"type": "text", "text": f"[Request interrupted by {SAID}"}])
world.agent(A, "a1", agent, meta("zqname one", "t2"))
eq("its stretches", of(world.json("show", A)[0], "a1"), {"started": when(12), "ended": when(45), "stretches": 2, "working_ms": 13_000, "requests": 3, "tools": 1, "parent": "main", "type": "general-purpose"})


for title, more in (("of a person", {"origin": {"kind": "human"}}), ("of a mod", {"origin": {"kind": "plugin", "name": SAID}}), ("of nobody", {})):
    for shape, content in (("a text", SAID), ("a list", [{"type": "text", "text": SAID}, *picture])):
        world.agent(A, "a1", File(agent="a1").task(12).wrote(15, "msg_a1", tokens=USED).user(3615, content, isMeta=True, **more).wrote(3620, "msg_a2", tokens=USED), meta("zqname one", "t2"))
        both(f"an agent that ended and an hour later gets a message {title}, {shape}: stretches and time", lambda: [of(world.json("show", A)[0], "a1")[k] for k in ("stretches", "working_ms")])


part("rounds that begin at the same moment, and requests before the first one")
world = World()
world.session(A, File().wrote(-5, "m0", tokens=USED).person(0).person(0).wrote(0, "m1", tokens=USED).wrote(4, "m2", tokens=USED).person(10).person(10).person(10).wrote(10, "m3", tokens=USED).wrote(20, "m4", tokens=USED).person(5).wrote(7, "m5", tokens=USED))
both("round by round: n, start, end, worked, requests", lambda: [(r["n"], r["started"][14:-1], r["ended"][14:-1], r["working_ms"], r["requests"]) for r in world.json("show", A)[0]["by_round"]])


part("where the conversations are")
world = World()
disk = os.path.join(world.root, "disk")
world.session(A, small(T0, "m"))
shutil.move(world.projects, disk)
os.symlink(disk, world.projects)
print("  `projects` goes to another disk:", len(world.json("list")), "session")
for to in (os.path.join(disk, "p.html"), os.path.join(disk, os.path.basename(world.project), "p.html"), world.claude + "/p.html", world.projects + "/p.html", world.claude + "/../p.html"):
    code, out, err = world.ask("page", "aaaa", "--out", to)
    print(f"    page in {to.replace(world.root, '…')}: {code}, written: {os.path.exists(to)}")
os.unlink(world.projects)
world.write(os.path.join(world.claude, "history.jsonl"), f'{{"display":"{SAID}","timestamp":1796119200000,"project":"/home/ana/{SAID}"}}\n')
both("no `projects`, and a history", lambda: (world.ask("list"), world.ask("list", "--from", world.claude)))
both("an empty `projects`", lambda: (os.makedirs(world.projects, exist_ok=True), world.ask("list"))[1])


part("a disk that is full")
world, long = World(), File().person(0)
for n in range(3000):
    long.wrote(n + 1, f"m{n}", tokens=USED, tool=(f"t{n}", "Bash")).result(n + 1.5, f"t{n}")
    if n % 5 == 4:
        long.person(n + 1.7)
world.session(A, long)
world.session(B, small(T0, "b"))
tight = os.path.join(world.root, "tight")
os.makedirs(tight)
if subprocess.run(["sudo", "-n", "mount", "-t", "tmpfs", "-o", "size=64k,mode=777", "tmpfs", tight], capture_output=True).returncode == 0:
    page = os.path.join(tight, "p.html")
    first = world.ask("page", B, "--out", page)
    was = open(page).read() if os.path.exists(page) else None
    code, out, err = world.ask("page", A, "--out", page)
    print("  a page of", len(was or ""), "letters, and one that does not fit:", first[0], code, err.strip().splitlines()[-1:])
    ok("the page that was there is still there, and nothing else", was and os.listdir(tight) == ["p.html"] and open(page).read() == was, os.listdir(tight))
    subprocess.run(["sudo", "-n", "umount", tight], check=True)
else:
    print("  nobody can make one here")


part("the same from cc-lab")
code, out, err = world.ask("list", "--json")
beside = subprocess.run([LAB, "past", "list", "--json"], capture_output=True, text=True, env=world.env(), cwd=world.home)
eq("cc-lab past", (beside.returncode, beside.stdout, beside.stderr), (code, out, err))
beside = subprocess.run([LAB, "past", "show", "nobody"], capture_output=True, text=True, env=world.env(), cwd=world.home)
print("  a session that is not there:", beside.returncode, beside.stderr.strip())
done()
