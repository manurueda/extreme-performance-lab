"""More questions, one at a time."""

import json
import re
import subprocess

from scenes import DAY, S, path_of, title
from world import World, about, answer, notice, person, result, says, task, uses, line, SHOP
import world as w


def moved_behind():
    title("the main one waits for an agent, and after a minute somebody sends it to the background")
    world = World()
    world.session("S", [person(0), uses(5 * S, "m1", "Agent", "ta"), result(65 * S, "ta"), says(70 * S, "m2"), notice(100 * S), says(110 * S, "m3")])
    world.agent("S", "a0", about("ta"), [task(5 * S), uses(6 * S, "a1", "Bash", "x"), result(99 * S, "x"), says(100 * S, "a2")])
    print(path_of(world.json("show", "S")[0]))


def half_letters():
    title("half of an emoji, as JSON.stringify writes it, in each place where there can be one")
    half = "cut here \\ud83d"
    for where in ("what a person says", "an answer", "the result of a tool", "the input of a tool", "the description of an agent"):
        world = World()
        mark = "HALF"
        lines = [person(0), says(5 * S, "m1"), uses(6 * S, "m2", "Bash", "x"), result(7 * S, "x"), says(8 * S, "m3")]
        if where == "what a person says":
            lines[0]["message"]["content"] = mark
        elif where == "an answer":
            lines[1]["message"]["content"][0]["text"] = mark
        elif where == "the result of a tool":
            lines[3]["message"]["content"][0]["content"] = mark
        elif where == "the input of a tool":
            lines[2]["message"]["content"][0]["input"]["command"] = mark
        path = world.session("S", lines)
        path.write_text(path.read_text().replace(mark, half))
        if where == "the description of an agent":
            world.agent("S", "a0", about("ta", name=mark), [task(5 * S), says(6 * S, "a1")])
            meta = path.parent / "S/subagents/agent-a0.meta.json"
            meta.write_text(meta.read_text().replace(mark, half))
        code, out, err = world.run("list", "--json")
        one = json.loads(out.splitlines()[0]) if out else {}
        print(f"{where}:", {name: one.get(name) for name in ("rounds", "requests", "working_ms", "broken_lines")}, err.strip())


def several_results():
    title("several results in one line")
    world = World()
    both = result(9 * S, "x")
    both["message"]["content"] += result(9 * S, "y", True)["message"]["content"]
    world.session("S", [person(0), uses(5 * S, "m1", "Bash", "x"), uses(5 * S, "m1", "Read", "y"), both, says(10 * S, "m2")])
    print([(one["tool"], one["calls"], one["failed"], one["unfinished"], one["total_ms"]) for one in world.json("show", "S")[0]["by_tool"]])


def beginning_of_two():
    title("a session in two folders, by the beginning of its name")
    world = World()
    for project in (SHOP, "-home-ana-tea"):
        world.session("5f3c0000-aaaa", [person(0), says(5 * S, "m1")], project=project)
    for name in ("5f3c", "5f3c0000-aaaa"):
        code, out, err = world.run("show", name, "--json")
        print(name, code, err.strip())


def names_in_the_documents():
    title("what the JSON has and what README.md says that it has")
    world = World()
    world.session("S", [person(0), uses(5 * S, "m1", "Agent", "ta"), result(20 * S, "ta"), says(30 * S, "m2")])
    world.agent("S", "a0", about("ta"), [task(5 * S), says(19 * S, "a1")])
    text = (w.pathlib.Path("crates/cc-past/README.md")).read_text().split("## What comes out with `--json`")[1].split("\n## ")[0]
    named = set(re.findall(r"`([a-z_0-9]+)`", text))
    show = world.json("show", "S")[0]
    seen = {"list": set(world.json("list")[0]), "cost": set(world.json("cost", "--by", "day")[0]), "compare": set(world.json("compare", "S", "S")[0])}
    seen["show"] = set(show)
    for part in ("by_round", "by_agent", "by_tool", "path"):
        seen[part] = set(show[part][0])
    seen["at_once"], seen["tokens"] = set(show["at_once"]), set(show["tokens"])
    for part, names in seen.items():
        print(part, "not in README:", sorted(names - named) or "none")
    print("only in README:", sorted(named - set().union(*seen.values())))


def told_twice():
    title("the same session goes on after a summary, with what it had kept written again in the same file")
    world = World()
    old = [person(0), uses(5 * S, "m1", "Bash", "x"), result(8 * S, "x"), says(10 * S, "m2")]
    world.session("S", [*old, *old, person(60 * S), says(70 * S, "m3")])
    one = world.json("show", "S")[0]
    print({name: one[name] for name in ("rounds", "requests", "working_ms", "elapsed_ms")}, one["by_agent"][0]["stretches"], one["by_tool"])


def more_at_once():
    title("the days of a round, in words")
    world = World()
    world.session("S", [person(0), says(5 * S, "m1"), person(2 * DAY + 3 * 3600 * S)])
    code, out, err = world.run("show", "S")
    print("\n".join(out.splitlines()[:3] + out.split("Rounds")[1].splitlines()[:5]))
    page = world.root / "page.html"
    world.run("page", "S", "--out", page)
    print(re.findall(r'<table id="rounds">.*?</table>', page.read_text(), re.DOTALL)[0][-220:])


def old_agents():
    title("the files of agents of an older version, next to the sessions")
    world = World()
    world.session("S", [person(0), says(5 * S, "m1")])
    world.session("agent-a0", [{**task(5 * S), "sessionId": "S"}, {**says(6 * S, "a1"), "sessionId": "S"}])
    code, out, err = world.run("list", "--json")
    print(code, [(one["session"], one["requests"], one["agents"]) for one in map(json.loads, out.splitlines())], "it says:", err.strip() or "nothing")


def another_source():
    title("a message of a person whose promptSource is none of those that we know, after an hour")
    for source in ("typed", "suggestion", None):
        world = World()
        later = person(3600 * S, source)
        if source is None:
            del later["promptSource"]
        world.session("S", [person(0), says(5 * S, "m1"), later, says(3610 * S, "m2")])
        code, out, err = world.run("list", "--json")
        one = json.loads(out)
        print(source, {name: one[name] for name in ("rounds", "working_ms", "waiting_ms")}, "it says:", err.strip() or "nothing")


def places_for_the_page():
    title("--from is somewhere else, and --out is in the folder of Claude Code of whoever asks")
    world = World()
    path = world.write("copy/-home-ana-shop/S.jsonl", "")
    path.write_text("".join(json.dumps(one) + "\n" for one in [person(0), says(5 * S, "m1")]))
    for out in (world.projects / "page.html", world.root / "copy/page.html", world.root / "copy/-home-ana-shop/S.jsonl"):
        code, said, err = world.run("page", "S", "--from", world.root / "copy", "--out", out)
        print(str(out).replace(str(world.root), ""), code, err.strip())


for scene in (old_agents, another_source, places_for_the_page, moved_behind, half_letters, several_results, beginning_of_two, names_in_the_documents, told_twice, more_at_once):
    try:
        scene()
    except Exception as problem:
        print(f"!! {scene.__name__}: {type(problem).__name__}: {problem}")
