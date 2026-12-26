"""Not for the repository. Questions of a reviewer to the program, with invented sessions."""

import json
import os
import pathlib
import resource
import shutil
import subprocess
import sys
import time

ROOT = pathlib.Path("target/ask").resolve()
shutil.rmtree(ROOT, ignore_errors=True)
START = 1796119200
PRICES = "[claude-opus-5-6]\ninput = 4\noutput = 20\ncache_read = 0.2\ncache_write_5m = 5\ncache_write_1h = 8\n"


def when(ms):
    return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(START + ms // 1000)) + ".%03dZ" % (ms % 1000)


def line(kind, ms, message, **more):
    return {"type": kind, "timestamp": when(ms), "cwd": "/home/ana/shop", "message": message, **more}


def person(ms, **more):
    return line("user", ms, {"content": "said-by-ana"}, promptSource="typed", **more)


def wrote(ms, id, blocks=(), model="claude-opus-5-6", **usage):
    usage = usage or {"input_tokens": 1000, "output_tokens": 100}
    return line("assistant", ms, {"id": id, "model": model, "content": list(blocks), "usage": usage})


def uses(id, name, **input):
    return {"type": "tool_use", "id": id, "name": name, "input": input}


def answered(ms, *ids):
    return line("user", ms, {"content": [{"type": "tool_result", "tool_use_id": id, "content": "said"} for id in ids]})


class World:
    def __init__(self, name, project="-home-ana-shop"):
        self.home = ROOT / name
        self.folder = self.home / ".claude/projects" / project
        self.folder.mkdir(parents=True)
        (self.home / "prices.toml").write_text(PRICES)

    def session(self, id, lines, folder=None):
        folder = folder or self.folder
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f"{id}.jsonl").write_text("".join(json.dumps(one) + "\n" for one in lines))

    def agent(self, session, id, lines, about=None):
        folder = self.folder / session / "subagents"
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f"agent-{id}.jsonl").write_text("".join(json.dumps(one) + "\n" for one in lines))
        if about is not None:
            (folder / f"agent-{id}.meta.json").write_text(json.dumps(about))

    def ask(self, *arguments, env=None):
        env = {"HOME": str(self.home), "TZ": "UTC", "CC_LAB_HOME": str(self.home), **(env or {})}
        return subprocess.run([PROGRAM, *arguments], env=env, cwd=self.home, capture_output=True, text=True)

    def json(self, *arguments):
        done = self.ask(*arguments, "--json")
        return [json.loads(one) for one in done.stdout.splitlines()]


PROGRAM = shutil.which("cc-past")


def title(text):
    print(f"\n#### {text}", flush=True)


def show(done, most=30):
    print(f"[ends with {done.returncode}]")
    for name, text in (("out", done.stdout), ("err", done.stderr)):
        for one in text.splitlines()[:most]:
            print(f"  {name}| {one}")


def main():
    # 1. An agent whose id is the word for the main one.
    title("agent-main.jsonl with --no-names, and whose time it is")
    world = World("main")
    world.session("aaaa", [person(0), wrote(1000, "m1", [uses("t1", "Agent")]), answered(1100, "t1"), wrote(2000, "m2")])
    about = {"agentType": "Explore", "description": "Secret name of the client", "toolUseId": "t1"}
    world.agent("aaaa", "main", [person(1050), wrote(9000, "m3")], about)
    world.agent("aaaa", "b2", [person(1060), wrote(5000, "m4")], {**about, "description": "Another secret"})
    [shown] = world.json("show", "aaaa", "--no-names")
    print([(one["agent"], one["name"], one["parent"], one["working_ms"]) for one in shown["by_agent"]], shown["path"])
    show(world.ask("show", "aaaa", "--no-names"), 60)
    world.ask("page", "aaaa", "--no-names", "--out", "page.html")
    print("the page has the name:", "Secret name of the client" in (world.home / "page.html").read_text())

    # 2. What Claude Code itself puts in the file of an agent: a list, with isMeta (a PDF that was read, a skill).
    title("isMeta with a list in the file of an agent: how many stretches")
    world = World("meta")
    world.session("aaaa", [person(0), wrote(1000, "m1", [uses("t1", "Agent")]), answered(60000, "t1"), wrote(61000, "m2")])
    document = line("user", 20010, {"content": [{"type": "document", "source": {"type": "base64", "data": "said"}}]}, isMeta=True)
    image = line("user", 40010, {"content": [{"type": "image", "source": {"type": "base64", "data": "said"}}]}, isMeta=True)
    lines = [person(1050), wrote(10000, "m3", [uses("r1", "Read"), uses("r2", "Bash")]), answered(20000, "r1"), document,
             answered(40000, "r2"), image, wrote(59000, "m4")]
    world.agent("aaaa", "b2", lines, about)
    [shown] = world.json("show", "aaaa")
    print([(one["agent"], one["stretches"], one["working_ms"]) for one in shown["by_agent"]])
    # In the main one it is nothing, as it should be.
    world.session("bbbb", [person(0), *lines[1:]])
    [shown] = world.json("show", "bbbb")
    print([(one["agent"], one["stretches"], one["working_ms"]) for one in shown["by_agent"]])

    # 3. Ids that do not look like the ones of Anthropic.
    title("message ids with other letters: is their cost said to be missing?")
    world = World("ids")
    world.session("aaaa", [person(0), wrote(1000, "gen/1+a="), wrote(2000, "x" * 129), wrote(3000, "msg_1"), wrote(4000, "msg 2")])
    [row] = world.json("list")
    print({name: row[name] for name in ("requests", "cost_usd", "cost_known_usd", "untimed_requests", "no_price")})
    show(world.ask("list"))

    # 4. A folder of Claude Code without `projects`.
    title("~/.claude without projects, and with its history")
    world = World("history")
    shutil.rmtree(world.home / ".claude/projects")
    (world.home / ".claude/history.jsonl").write_text('{"display":"said-by-ana","timestamp":1796119200000,"project":"/home/ana/shop"}\n' * 3)
    (world.home / ".claude/todos").mkdir()
    show(world.ask("list"))
    show(world.ask("show", "history"), 12)

    # 5. More sessions than a screen shows.
    title("25 sessions: list, list --json, and an id that needs more than 8 letters")
    world = World("many")
    for n in range(25):
        world.session(f"5f3c0000-0000-4000-8000-{n:012}", [person(n * 1000), wrote(n * 1000 + 500, f"m{n}")])
    print(len(world.json("list")), "in JSON;", len([one for one in world.ask("list").stdout.splitlines() if "5f3c0000" in one]), "rows and a hint")
    show(world.ask("list", "--limit", "2"))

    # 6. The same session in two folders.
    title("the same id in two folders")
    world = World("twice")
    lines = [person(0), wrote(1000, "m1"), person(5000), wrote(6000, "m2")]
    world.session("aaaa", lines)
    world.session("aaaa", [*lines, person(9000), wrote(9500, "m3")], world.home / ".claude/projects/-home-ana-shop-web")
    show(world.ask("list"))
    show(world.ask("cost", "--by", "project"))
    print([(one["rounds"], one["requests"]) for one in world.json("show", "aaaa")])

    # 7. An agent that begins with a copy of what the main one had.
    title("an agent whose file begins with a copy of the main one")
    world = World("fork")
    main = [person(0), wrote(50000, "m1"), person(100000), wrote(110000, "m2", [uses("t1", "Agent")]), answered(140000, "t1"), wrote(141000, "m3")]
    world.session("aaaa", main)
    world.agent("aaaa", "b2", [*main[:3], person(110050), wrote(139000, "m4")], about)
    [shown] = world.json("show", "aaaa")
    print([(one["agent"], one["started"], one["working_ms"], one["requests"]) for one in shown["by_agent"]], shown["at_once"], shown["path"])

    # 8. Names of others in a terminal.
    title("names in Chinese, with a zero width and with a tab")
    world = World("wide")
    world.session("aaaa", [{**person(0), "cwd": "/srv/" + "商店" * 20}, wrote(1000, "m1", [uses("t1", "Agent")]), answered(9000, "t1"), wrote(9500, "m2")])
    world.agent("aaaa", "b2", [person(1050), wrote(8000, "m3")], {**about, "description": "看一看\t所有的测试\u200b" * 6})
    show(world.ask("list"))
    show(world.ask("show", "aaaa"), 60)

    # 9. Where the page may go.
    title("where the page can be written")
    world = World("out")
    world.session("aaaa", [person(0), wrote(1000, "m1")])
    (world.home / "link.html").symlink_to(world.folder / "aaaa.jsonl")
    before = (world.folder / "aaaa.jsonl").read_text()
    for out in ("", ".", "..", "/", "x/", "link.html", ".claude/x.html", ".claude/projects/../../y.html", "n" * 251 + ".html"):
        done = world.ask("page", "aaaa", "--out", out)
        print(f"{out[:40]!r}: {done.returncode} {done.stderr.splitlines()[:1]}")
    print("untouched:", (world.folder / "aaaa.jsonl").read_text() == before, sorted(one.name[:20] for one in world.home.iterdir()))
    backup = world.home / "backup/projects/-home-ana-shop"
    shutil.copytree(world.folder, backup)
    for source in (backup, backup.parent, backup.parent.parent):
        done = world.ask("page", "aaaa", "--from", str(source), "--out", str(backup.parent / "x.html"))
        print("from", source.relative_to(world.home), "to backup/projects/x.html:", done.returncode, done.stderr.splitlines()[:1])

    # 10. Prices that nobody can read, and a session without requests.
    title("cost of sessions that asked for nothing, and a file of prices without permission")
    world = World("nothing")
    world.session("aaaa", [person(0)])
    show(world.ask("cost"))
    show(world.ask("list"))


    def measured(world, *arguments):
        """Seconds and megabytes, of another process that starts nothing else."""
        code = "import os,resource,subprocess,sys,time;b=time.monotonic();d=subprocess.run(sys.argv[1:],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE);" \
               "print(round(time.monotonic()-b,2),'s',resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss//1024,'MB, ends with',d.returncode,d.stderr.decode()[:200].replace(chr(10),' / '))"
        env = {"HOME": str(world.home), "TZ": "UTC", "CC_LAB_HOME": str(world.home)}
        done = subprocess.run([sys.executable, "-I", "-c", code, PROGRAM, *arguments], env=env, cwd=world.home, capture_output=True, text=True)
        return done.stdout.strip() or done.stderr[-300:]


    # 11. Files that somebody made to do harm. This program is not optimised: only the memory counts.
    title("memory with files made to do harm (debug build)")


    def harm(name, write):
        world = World(name)
        path = world.folder / "aaaa.jsonl"
        with open(path, "w") as out:
            out.write(json.dumps(person(0)) + "\n")
            write(out)
        print(f"{name}: {path.stat().st_size / 1e6:.0f} MB, list: {measured(world, 'list')}", flush=True)
        path.unlink()


    def shortest(out):
        piece = '{"type":"assistant"}\n' * 50_000
        for _ in range(20):
            out.write(piece)


    def blocks(out):
        for part in range(5):
            content = ",".join('{"type":"tool_use","id":"%x","name":"a"}' % (part * 100_000 + n) for n in range(100_000))
            out.write('{"type":"assistant","message":{"content":[' + content + "]}}\n")


    def names(out):
        for part in range(3):
            content = ",".join('{"type":"tool_use","id":"%x","name":"%0100x"}' % (part * 50_000 + n, part * 50_000 + n) for n in range(50_000))
            out.write('{"type":"assistant","message":{"content":[' + content + "]}}\n")


    def deep(out):
        half = 31 << 20
        out.write('{"type":"assistant","message":' + "[" * half + "]" * half + "}\n")


    def requests(out):
        for part in range(12):
            out.write("".join('{"type":"assistant","message":{"id":"%x","model":"a"}}\n' % (part * 20_000 + n) for n in range(20_000)))


    for name, write in (("shortest", shortest), ("blocks", blocks), ("names", names), ("deep", deep), ("requests", requests)):
        harm(name, write)

    title("1 000 sessions of 20 KB")
    world = World("small")
    for n in range(1000):
        folder = world.home / f".claude/projects/-home-ana-p{n % 40}"
        lines = [{**person(n * 100_000), "cwd": f"/home/ana/p{n % 40}"}]
        for turn in range(20):
            lines += [wrote(n * 100_000 + turn * 1000 + 500, f"m{n}-{turn}", [uses(f"t{n}-{turn}", "Bash", command="x" * 300)]), answered(n * 100_000 + turn * 1000 + 900, f"t{n}-{turn}")]
        world.session(f"{n:08x}-0000-4000-8000-000000000000", lines, folder)
    print("list:", measured(world, "list"), "| cost:", measured(world, "cost", "--by", "agent"), "| show:", measured(world, "show", "00000001"))


if __name__ == "__main__":
    main()
