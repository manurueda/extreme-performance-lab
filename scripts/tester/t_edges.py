"""What is empty, damaged, repeated, out of order, forbidden, or a link. And how the program ends each time."""

import shutil
import socket

from kit import *

A, B, C = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002", "cccc3333-0000-4000-8000-000000000003"


def small(base=T0, cwd="/home/ana/zqsaid/zqname-shop", id="msg"):
    return File(base, cwd=cwd).person(0).wrote(5, f"{id}_1", tokens=(100, 100, 0, 0, 0), tool=("t1", "Bash")).result(9, "t1").wrote(10, f"{id}_2", tokens=(1, 1, 0, 0, 0))


part("nothing at all")
world = World()
for words in (["list"], ["list", "--json"], ["cost"], ["cost", "--json"], ["show", "aaaa"], ["compare", "a", "b"], ["page", "a", "--out", "x.html"]):
    look("no session: " + " ".join(words), world.ask(*words))
shutil.rmtree(world.projects)
look("without projects", world.ask("list"))
shutil.rmtree(world.claude)
look("without a folder", world.ask("list"))
look("--from nothing", world.ask("list", "--from", ""))
look("--from a file", world.ask("list", "--from", os.path.join(world.lab, "prices.toml")))
look("no arguments", world.ask())
look("a command that is not there", world.ask("lst"))
look("show without a session", world.ask("show"))
look("page without --out", world.ask("page", "aaaa"))

part("sessions with nothing inside")
world = World()
world.session("00000000-0000-4000-8000-000000000000", "")
world.session("10000000-0000-4000-8000-000000000000", "\n\n \n")
world.session("20000000-0000-4000-8000-000000000000", '{"type":"summary","summary":"zqsaid","leafUuid":"x"}\n{"type":"mode","mode":"default"}\n')
world.session("30000000-0000-4000-8000-000000000000", File().person(0))
world.session("40000000-0000-4000-8000-000000000000", File().wrote(5, "m1", tokens=(1000, 0, 0, 0, 0)).wrote(6, "m2", tokens=(1000, 0, 0, 0, 0)))
world.session("50000000-0000-4000-8000-000000000000", File().person(0).wrote(0, "m3", tokens=(5, 5, 0, 0, 0)))
world.session("60000000-0000-4000-8000-000000000000", "not json\n" * 3 + '{"half')
look("list", world.ask("list"))
for row in world.json("list"):
    print("  ", json.dumps({k: row[k] for k in ("session", "project", "started", "ended", "elapsed_ms", "working_ms", "waiting_ms", "rounds", "requests", "cost_usd", "broken_lines", "untimed_requests")}))
for id in ("00", "30", "40", "50", "60"):
    look(f"show {id}", world.ask("show", id))
look("compare", world.ask("compare", "00", "50"))
for id in ("00", "30", "40", "50"):
    code, out, err = world.ask("page", id, "--out", "p.html")
    ok(f"page of {id}", code == 0, err)
look("cost --by agent", world.ask("cost", "--by", "agent"))
look("cost of a project that asked nothing", world.ask("cost", "--until", "2026-12-01", "--project", "nothing"))

part("whose file is it: links, folders, pipes, sockets and permissions")
world = World()
world.session(A, small())
world.agent(A, "a1", File(T0, "a1").task(6).wrote(8, "msg_a1", tokens=(7, 7, 0, 0, 0)), meta("zqname one", "t1"))
world.agent(A, "a2", File(T0, "a2").task(6).wrote(8, "msg_a2", tokens=(7, 7, 0, 0, 0)), meta("zqname two", "t1"))
world.agent(A, "a3", File(T0, "a3").task(6).wrote(8, "msg_a3", tokens=(7, 7, 0, 0, 0)), meta("zqname three", "t1"))
world.agent(A, "a4", File(T0, "a4").task(6).wrote(8, "msg_a4", tokens=(7, 7, 0, 0, 0)), '{"description": "zqsaid')
world.agent(A, "a5", File(T0, "a5").task(6).wrote(8, "msg_a5", tokens=(7, 7, 0, 0, 0)), "x" * ((1 << 20) + 5))
world.session(B, small(T0 + 100_000, id="b"))
inside = os.path.join(world.project, A, "subagents")
os.chmod(os.path.join(inside, "agent-a1.jsonl"), 0)
os.chmod(os.path.join(inside, "agent-a2.meta.json"), 0)
os.mkfifo(os.path.join(inside, "agent-f1.jsonl"))
os.mkdir(os.path.join(inside, "agent-d1.jsonl"))
os.symlink("/etc/passwd", os.path.join(inside, "agent-l1.jsonl"))
os.mkfifo(os.path.join(world.project, "ffff0000-0000-4000-8000-000000000000.jsonl"))
os.symlink(f"{A}.jsonl", os.path.join(world.project, f"{C}.jsonl"))
os.symlink("nowhere", os.path.join(world.projects, "-home-zqsaid-gone"))
os.symlink(world.project, os.path.join(world.projects, "-home-zqsaid-link"))
os.mkdir(os.path.join(world.projects, "-home-zqsaid-closed"))
os.chmod(os.path.join(world.projects, "-home-zqsaid-closed"), 0)
listener = socket.socket(socket.AF_UNIX)
os.chdir(world.project)
listener.bind("eeee0000-0000-4000-8000-000000000000.jsonl")
os.chdir("/")
open(os.path.join(world.projects, ".DS_Store"), "w").close()
open(os.path.join(world.project, "notes.txt"), "w").close()
look("list", world.ask("list"))
look("show", world.ask("show", "aaaa"))
print("   unread_files", world.json("show", "aaaa")[0]["unread_files"], [(a["agent"], a["name"], a["type"], a["parent"]) for a in world.json("show", "aaaa")[0]["by_agent"]])
look("show a link", world.ask("show", "cccc"))
look("show a pipe", world.ask("show", "ffff"))
look("cost", world.ask("cost", "--by", "agent"))
look("page", world.ask("page", "aaaa", "--out", "p.html"))
os.chmod(os.path.join(world.projects, "-home-zqsaid-closed"), 0o700)
os.chmod(inside, 0)
look("the folder of its agents is closed", world.ask("show", "aaaa"))
os.chmod(inside, 0o444)
look("the folder of its agents can only be listed", world.ask("list"))
os.chmod(inside, 0o700)
os.chmod(world.project, 0o444)
look("the folder of the project can only be listed", world.ask("list"))
os.chmod(world.project, 0o700)
os.chmod(world.projects, 0)
look("everything is closed", world.ask("list"))
os.chmod(world.projects, 0o700)

part("the folder that somebody says")
world = World()
world.session(A, small())
world.agent(A, "a1", File(T0, "a1").task(6).wrote(8, "msg_a1", tokens=(7, 7, 0, 0, 0)), meta("zqname one", "t1"))
other = os.path.join(world.projects, "-home-ana-other")
world.session(B, small(T0 + 5000, "/home/ana/zqname-other", "b"), other)
link = os.path.join(world.root, "link")
os.symlink(world.projects, link)
for name, folder in {"claude": world.claude, "projects": world.projects, "one project": world.project, "a link": link, "ends with /": world.claude + "/", "relative": "../home/.claude"}.items():
    code, out, err = world.ask("list", "--json", "--from", folder)
    print(f"  {name}: {code} {[json.loads(line)['session'][:4] for line in out.splitlines()]} {err.strip()}")
code, out, err = world.ask("list", "--json", CLAUDE_CONFIG_DIR=world.claude, HOME="/nowhere")
eq("CLAUDE_CONFIG_DIR", len(out.splitlines()), 2)
code, out, err = world.ask("list", "--json", CLAUDE_CONFIG_DIR="")
eq("CLAUDE_CONFIG_DIR empty", len(out.splitlines()), 2)
look("without HOME", world.ask("list", HOME=None))
os.chmod(os.path.join(world.project, A), 0)
look("from the folder of one project, with the folder of a session closed", world.ask("list", "--from", world.project))
os.chmod(os.path.join(world.project, A), 0o700)

part("the same session in two folders")
world = World()
world.session(A, small())
world.session(A, small(T0, "/home/ana/zqname-other", "z").person(60).wrote(70, "z_3", tokens=(1_000_000, 0, 0, 0, 0)), os.path.join(world.projects, "-home-ana-other"))
look("list", world.ask("list"))
code, out, err = world.ask("show", A)
print("\n".join("  | " + line for line in out.splitlines()[:9]), "\n  !", err)
look("compare", world.ask("compare", A, "aaaa"))

part("which session it is")
world = World()
for n in range(12):
    world.session(f"5f3c{n:04x}-0000-4000-8000-{n:012x}", small(T0 + n * 1000, id=f"m{n}"))
world.session("5f3c0000-0000-4000-8000-000000000000-more", small(T0 - 1000, id="more"))
for said in ("5f3c", "5f3c0000-0000-4000-8000-000000000000", "5F3C0001", "", " ", "zz", "5f3c0001-0000-4000-8000-000000000001.jsonl", "*", "../x", "\x1b[31mred"):
    code, out, err = world.ask("show", said)
    print(f"  {said!r}: {code} {out.splitlines()[:1]} {err.strip()}")
look("ids that are nearly alike", world.ask("list", "--limit", "3"))

part("one after another, twice, and the other way round")
world = World()
twice = small()
twice.lines = twice.lines + twice.lines
world.session(A, twice)
row = world.json("show", A)[0]
print("  every line twice:", {k: row[k] for k in ("rounds", "requests", "working_ms", "elapsed_ms", "cost_usd")}, "stretches", row["by_agent"][0]["stretches"], "tools", row["by_agent"][0]["tools"])
back = small()
back.lines = back.lines[::-1]
world.session(B, back)
row = world.json("show", B)[0]
print("  backwards:", {k: row[k] for k in ("rounds", "requests", "working_ms", "elapsed_ms", "untimed_requests")}, row["by_tool"])
file = File().person(0).result(9, "t1").wrote(5, "m1", tool=("t1", "Bash")).wrote(10, "m2")
world.session(C, file)
row = world.json("show", C)[0]
print("  the result is before its call:", row["by_tool"], row["working_ms"])

part("the end of a file")
for name, text, want in (
    ("half of a line", small().text() + '{"type":"assistant","message":{"content":"zqsaid', (0, 2)),
    ("half of a line with its end", small().text() + '{"type":"assistant","message":{"content":"zqsaid\n', (1, 2)),
    ("whole without its end", small().text()[:-1], (0, 2)),
    ("zeros", small().text() + "\0" * 5000, (0, 2)),
    ("zeros and more lines", small().text() + "\0" * 5000 + small(T0 + 60_000, id="z").text(), (1, 4)),
    ("half of a letter", small().text().encode() + '{"a":"ñ'.encode()[:-1], (0, 2)),
    ("two lines that became one", small().text() + small(T0 + 60_000, id="y").text().replace("\n", "", 1), (1, 3)),
    ("lines of Windows", small().text("\r\n"), (0, 2)),
    ("with a mark at the beginning", b"\xef\xbb\xbf" + small().text().encode(), (1, 2)),
):
    world = World()
    world.session(A, text)
    row = world.json("list")[0]
    eq(name, (row["broken_lines"], row["requests"]), want)
done()
