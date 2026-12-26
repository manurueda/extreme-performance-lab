"""What is seldom, one thing after another."""

import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time

from say import DAY, H, S, shop, title
from size import fill
from world import BASE, Track, World, about, at

TMP = tempfile.gettempdir()
REPO = pathlib.Path(__file__).resolve().parents[2]


def old_version():
    title("A. A session whose lines do not say who wrote each message (without promptSource), next to a good one")
    world = World(TMP + "/old")
    shop(world)
    old = Track("aaaa0000-1", "/home/ana/shop")
    for number in range(3):
        old.add("user", number * 600 * S, message={"role": "user", "content": "go"})
        old.uses(number * 600 * S + 10 * S, f"o{number}", "Bash", f"b{number}", (100, 50_000, 0, 0, 0))
        old.result(number * 600 * S + 300 * S, f"b{number}")
        old.says(number * 600 * S + 310 * S, f"p{number}", (100, 50_000, 0, 0, 0))
    world.session(old)
    world.show("list")
    world.show("list", "--json", "--until", "2026-12-01")
    world.show("show", "aaaa")
    world.show("compare", "aaaa", "5f3c")
    world.show("page", "aaaa", "--out", world.root / "page.html")
    text = re.sub(r"<style>.*?</style>", "", (world.root / "page.html").read_text(), flags=re.S)
    print(re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", text)))


def halves():
    title("B. The last line, cut at each of its bytes: when is it a broken one?")
    world = World(TMP + "/halves")
    m = Track("half", "/home/ana/shop")
    m.person(0)
    m.says(10 * S, "m1")
    path = world.session(m)
    whole = path.read_bytes()
    line = ('{"type":"assistant","x":-1.5e-3,"y":[true,false,null,{"z":"a\\u00f1\\n\\"ñ😀"}],"n":0,"timestamp":"%s","message":{"id":"m2","model":"claude-opus-5-6",'
            '"content":[{"type":"text","text":"añ 😀 \\ud83d\\ude00"}],"usage":{"input_tokens":12,"output_tokens":3}}}' % at(20 * S)).encode()
    wrong = []
    for end in range(1, len(line)):
        path.write_bytes(whole + line[:end])
        one = world.json("list")[0]
        if one["broken_lines"] or one["requests"] != 1:
            wrong.append((end, line[max(0, end - 12) : end].decode(errors="replace"), one["broken_lines"], one["requests"]))
    print(f"{len(line) - 1} places, and it is called broken, or counted, in {len(wrong)}: {wrong[:12]}")
    path.write_bytes(whole + line)
    print("whole, without the end of the line:", {key: world.json("list")[0][key] for key in ("broken_lines", "requests")})


def clock_change():
    title("C. The day when the clock changes: Madrid, 25 October 2026, has 25 hours")
    world = World(TMP + "/clock")
    m = Track("change", "/home/ana/shop")
    first = 1_792_879_200_000 - BASE  # 2026-10-25T00:00 in Madrid is 22:00 of the 24th in UTC.
    print("the day begins at", at(first))
    for number, hours in enumerate((-0.5, 0.5, 23.5, 24.5, 25.5)):
        m.person(first + hours * H)
        m.says(first + hours * H + S, f"c{number}", (0, 50_000, 0, 0, 0))
    world.session(m)
    for one in world.json("cost", "--by", "day", zone="Europe/Madrid"):
        print("  ", one["key"], one["requests"])
    print("   only that day:", [(one["key"], one["requests"]) for one in world.json("cost", "--by", "day", "--since", "2026-10-25", "--until", "2026-10-25", zone="Europe/Madrid")])


def names():
    title("D. Every answer without names")
    world = World(TMP + "/names")
    m = Track("abcd0000-1", "/home/ana/zebra-secret")
    m.person(0, "quiet-horse")
    m.uses(5 * S, "m1", "Agent", "ta")
    m.uses(5 * S, "m1", "mcp__quagga__look", "tm")
    m.uses(5 * S, "m1", "Skill", "ts")
    m.result(6 * S, "tm")
    m.result(6 * S, "ts")
    m.result(40 * S, "ta")
    m.says(50 * S, "m2")
    world.session(m)
    a = Track("abcd0000-1", "/home/ana/zebra-secret", "aokapi-reviewer-0f")
    a.task(6 * S, "quiet-horse")
    a.uses(10 * S, "a1", "Agent", "tb")
    a.result(30 * S, "tb")
    a.says(39 * S, "a2")
    world.agent(a, about("okapi-reviewer", "Review the giraffe", "ta"))
    b = Track("abcd0000-1", "/home/ana/zebra-secret", "bb01")
    b.task(11 * S, "quiet-horse")
    b.says(29 * S, "b1")
    world.agent(b, about("plugin:tapir", "Count the lions", "tb", 2, parentAgentId="aokapi-reviewer-0f"))
    c = Track("abcd0000-1", "/home/ana/zebra-secret", "cc02")
    c.task(11 * S, "quiet-horse")
    world.agent(c, None)
    names = ["zebra", "quagga", "okapi", "giraffe", "tapir", "lions", "quiet-horse", "/home", "-home-ana", "ana"]
    page = world.root / "page.html"
    for more in ([], ["--no-names"]):
        found = {}
        for arguments in (["list"], ["list", "--json"], ["show", "abcd"], ["show", "abcd", "--json"], ["compare", "abcd", "abcd"], ["compare", "abcd", "abcd", "--json"],
                          *[["cost", "--by", by, *form] for by in ("day", "project", "model", "agent") for form in ([], ["--json"])],
                          ["page", "abcd", "--out", page]):
            done = world.run(*arguments, *more)
            text = done.stdout + done.stderr + (page.read_text() if arguments[0] == "page" else "")
            for name in names:
                if name in text:
                    found.setdefault(name, []).append(" ".join(map(str, arguments[:3])))
        print("with names:" if not more else "with --no-names:", {name: len(where) if not more else where for name, where in found.items()})
    world.show("show", "abcd", "--no-names")
    print({each["agent"]: (each["name"], each["type"], each["parent"]) for each in world.json("show", "abcd", "--no-names")[0]["by_agent"]})
    print([each["tool"] for each in world.json("show", "abcd", "--no-names")[0]["by_tool"]])


def begins():
    title("E. Sessions that begin in another way, and one where nobody answered")
    world = World(TMP + "/begins")
    peer = Track("peer", "/home/ana/shop")
    peer.peer(0)
    peer.says(30 * S, "p1", (0, 50_000, 0, 0, 0))
    peer.person(100 * S)
    peer.says(110 * S, "p2", (0, 50_000, 0, 0, 0))
    world.session(peer)
    quiet = Track("quiet", "/home/ana/shop")
    quiet.person(0)
    world.session(quiet)
    world.show("list")
    world.show("show", "peer")
    world.show("show", "quiet")


def daily():
    title("F. Three gigabytes of sessions, as somebody who uses it each day has")
    root = pathlib.Path(TMP + "/daily")
    shutil.rmtree(root, ignore_errors=True)
    world = World(root)
    folder = world.projects / "-home-ana-shop"
    fill(folder / "s00.jsonl", 200 << 20, 1500)
    for number in range(1, 15):
        shutil.copyfile(folder / "s00.jsonl", folder / f"s{number:02}.jsonl")
    small = Track("today", "/home/ana/shop")
    small.person(20 * DAY)
    small.says(20 * DAY + 5 * S, "t1")
    world.session(small)
    program = sys.argv[-1]
    env = {"HOME": str(world.root / "home"), "TZ": "UTC", "CC_LAB_HOME": str(world.root / "lab")}
    for cold in (True, False):
        for arguments in (["list", "--limit", "1"], ["list", "--since", "2026-12-20"], ["cost", "--by", "day", "--since", "2026-12-20"], ["show", "today"], ["show", "s07"]):
            if cold:
                subprocess.run("sync; echo 3 | sudo tee /proc/sys/vm/drop_caches > /dev/null", shell=True, check=False)
            began = time.perf_counter()
            subprocess.run([program, *arguments], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
            print(f"  {'cold' if cold else 'warm'} {' '.join(arguments):<45} {time.perf_counter() - began:6.2f} s", flush=True)
    shutil.rmtree(root)


if __name__ == "__main__":
    for name in sys.argv[1].split(","):
        globals()[name]()
