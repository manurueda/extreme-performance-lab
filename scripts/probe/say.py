"""What somebody sees who uses cc-past, with sessions that are made up."""

import json
import os
import pathlib
import random
import re
import subprocess
import sys
import tempfile

from world import PRICES, Track, World, about

TMP = tempfile.gettempdir()
REPO = pathlib.Path(__file__).resolve().parents[2]
S = 1000
H = 3600 * S
DAY = 24 * H


def title(text):
    print(f"\n######## {text}")


def shop(world, sid="5f3c0000-aaaa-4aaa-8aaa-0000000000e1", cwd="/home/ana/shop", start=0):
    """The main one launches two and waits for both, the second one launches another."""
    m = Track(sid, cwd)
    m.person(start, "find the slow test")
    m.says(start + 5 * S, "m1" + sid, (100, 2000, 30000, 4000, 5000))
    m.uses(start + 10 * S, "m1" + sid, "Agent", "ta" + sid, (100, 2000, 30000, 4000, 5000))
    m.uses(start + 10 * S, "m1" + sid, "Agent", "tb" + sid, (100, 2000, 30000, 4000, 5000))
    m.result(start + 40 * S, "ta" + sid)
    m.result(start + 70 * S, "tb" + sid)
    m.uses(start + 75 * S, "m2" + sid, "Bash", "tx" + sid, (100, 2000, 30000, 4000, 5000))
    m.result(start + 85 * S, "tx" + sid, failed=True)
    m.says(start + 90 * S, "m3" + sid, (100, 2000, 30000, 4000, 5000))
    m.person(start + 200 * S, "thanks")
    m.says(start + 210 * S, "m4" + sid, (100, 2000, 30000, 4000, 5000))
    world.session(m)
    a = Track(sid, cwd, "a1")
    a.task(start + 10 * S)
    a.uses(start + 12 * S, "a1" + sid, "Bash", "ty" + sid)
    a.result(start + 20 * S, "ty" + sid)
    a.says(start + 40 * S, "a2" + sid)
    world.agent(a, about("general-purpose", "Look for the slow test", "ta" + sid))
    b = Track(sid, cwd, "b2", model="claude-haiku-9")
    b.task(start + 10 * S)
    b.uses(start + 15 * S, "b1" + sid, "Agent", "tc" + sid)
    b.result(start + 50 * S, "tc" + sid)
    b.says(start + 70 * S, "b2" + sid)
    world.agent(b, about("Explore", "Read the old notes", "tb" + sid))
    c = Track(sid, cwd, "c3")
    c.task(start + 20 * S)
    c.says(start + 50 * S, "c1" + sid)
    world.agent(c, about("Explore", "Count the tests", "tc" + sid, 2, parentAgentId="b2"))
    return m


def looks():
    title("1. What each command looks like")
    world = World(TMP + "/looks")
    shop(world)
    shop(world, "77ab0000-bbbb-4bbb-8bbb-0000000000e2", "/home/ana/tea", DAY + 3 * H)
    for arguments in (["list"], ["show", "5f3c"], ["cost", "--by", "day"], ["cost", "--by", "project"], ["cost", "--by", "model"],
                      ["cost", "--by", "agent"], ["compare", "5f3c", "77ab"], ["list", "--no-names"], ["show", "77ab", "--no-names"]):
        world.show(*arguments)
    world.show("list", "--json", "--limit", 1)
    world.show("page", "5f3c", "--out", world.root / "page.html")
    world.show("--help")
    world.show("cost", "--help")


def behind():
    title("2. The main one is stopped by an agent (b2, 10-30 s) while another one works behind until later (a1, 5-100 s)")
    world = World(TMP + "/behind")
    m = Track("behind", "/home/ana/shop")
    m.person(0)
    m.uses(5 * S, "m1", "Agent", "ta")
    m.result(6 * S, "ta")
    m.uses(10 * S, "m2", "Agent", "tb")
    m.result(30 * S, "tb")
    m.says(35 * S, "m3")
    m.notice(100 * S)
    m.says(110 * S, "m4")
    world.session(m)
    a = Track("behind", "/home/ana/shop", "a1")
    a.task(5 * S)
    a.says(100 * S, "a1")
    world.agent(a, about("Explore", "Behind", "ta"))
    b = Track("behind", "/home/ana/shop", "b2")
    b.task(10 * S)
    b.says(30 * S, "b1")
    world.agent(b, about("Explore", "Waited for", "tb"))
    one = world.json("show", "behind")[0]
    print(json.dumps(one["path"]))
    print({each["agent"]: each["path_ms"] for each in one["by_agent"]})
    world.show("show", "behind")


def resumed():
    title("3. A session that goes on with another one: old (day 1, 10:00), other (day 1, 15:00), new (goes on with old on day 3)")
    world = World(TMP + "/resumed")
    old = Track("old", "/home/ana/shop")
    old.person(0)
    old.says(10 * S, "o1", (0, 100_000, 0, 0, 0))
    old.says(20 * S, "o2", (0, 100_000, 0, 0, 0))
    world.session(old)
    other = Track("other", "/home/ana/tea")
    other.person(5 * H)
    other.says(5 * H + 10 * S, "x1", (0, 50_000, 0, 0, 0))
    world.session(other)
    new = Track("new", "/home/ana/shop")
    new.lines = [{**line, "sessionId": "new"} for line in old.lines]
    new.person(2 * DAY)
    new.says(2 * DAY + 10 * S, "n1", (0, 50_000, 0, 0, 0))
    world.session(new)
    for arguments in (["list"], ["list", "--limit", 1], ["cost", "--by", "project"], ["cost", "--by", "project", "--project", "shop"],
                      ["cost", "--by", "project", "--limit", 1], ["cost", "--by", "project", "--limit", 2], ["cost", "--by", "day"],
                      ["list", "--since", "2026-12-03"], ["cost", "--by", "project", "--since", "2026-12-03"]):
        world.show(*arguments)


def first_time():
    title("4. The first time, in the repository, which is a lab, with the prices where they come")
    world = World(TMP + "/first", prices=None)
    shop(world)
    env = {"PATH": os.environ["PATH"], "HOME": str(world.root / "home"), "TZ": "UTC"}

    def here(*words, home=None, cwd=REPO):
        done = subprocess.run(words, cwd=cwd, env={**env, "HOME": str(home or env["HOME"])}, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        print(f"\n$ {' '.join(map(str, words))}\n{done.stdout}[code {done.returncode}]")

    here("cc-lab", "init", ".")
    here("cc-past", "list")
    here("cc-past", "list", "--prices", "crates/cc-past/prices.toml")
    here("cc-past", "list", cwd="/")
    title("5. A computer where Claude Code has left nothing")
    nobody = pathlib.Path(TMP + "/nobody")
    nobody.mkdir(exist_ok=True)
    here("cc-past", "list", home=nobody)
    here("cc-past", "cost", "--by", "day", home=nobody)
    subprocess.run(["git", "status", "--short"], cwd=REPO)


def wrong():
    title("6. What is wrong, and what is said of it")
    world = World(TMP + "/wrong")
    shop(world)
    broken = Track("dddd0000-1", "/home/ana/shop")
    broken.person(0)
    broken.says(5 * S, "w1")
    path = world.session(broken)
    path.write_text(path.read_text() + '{"type": "user", "quiet-horse": \n[1]\n' + '{"type":"assistant","message":{"quiet-horse')
    closed = Track("cccc0000-1", "/home/ana/shop")
    closed.person(0)
    world.session(closed).chmod(0)
    for arguments in (["list"], ["cost", "--by", "project"], ["show", "dddd"], ["show", "cccc"], ["show", "nobody"], ["show", "/home/quiet-horse"],
                      ["list", "--from", "/home/quiet-horse"], ["list", "--prices", "/home/quiet-horse"], ["list", "--since", "yesterday"],
                      ["list", "--limit", "0"], ["cost"], ["list", "--project", "nothing"], ["compare", "5f3c"], ["page", "5f3c"],
                      ["page", "5f3c", "--out", "/home/quiet-horse/page.html"], ["page", "5f3c", "--out", world.projects / "page.html"]):
        world.show(*arguments)


def dates():
    title("7. Days, and what goes over midnight")
    world = World(TMP + "/dates")
    long = Track("long", "/home/ana/shop")
    long.person(13 * H + 50 * 60 * S)  # 23:50 in UTC
    long.says(13 * H + 55 * 60 * S, "l1", (0, 100_000, 0, 0, 0))
    long.says(14 * H + 5 * 60 * S, "l2", (0, 100_000, 0, 0, 0))
    world.session(long)
    for arguments in (["list"], ["list", "--since", "2026-12-02"], ["list", "--until", "2026-12-01"], ["cost", "--by", "day"],
                      ["cost", "--by", "project", "--since", "2026-12-02"], ["cost", "--by", "day", "--until", "2026-12-01"]):
        world.show(*arguments)
    print(world.run("list", zone="America/Los_Angeles").stdout)


def documents():
    title("8. The commands of the documents")
    done = subprocess.run([sys.executable, "scripts/check_commands.py"], cwd=REPO, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    print("\n".join(line for line in done.stdout.splitlines() if "cc-past" in line) or "check_commands.py: nothing wrong with cc-past")
    done = subprocess.run(["timeout", "240", sys.executable, "scripts/first_minutes.py"], cwd=REPO, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    lines = done.stdout.splitlines()
    print("\n".join(line for line in lines if re.search("cc-past|WRONG|commands in", line)))
    print(f"first_minutes.py: code {done.returncode}")


if __name__ == "__main__":
    for name in sys.argv[1:]:
        globals()[name]()
