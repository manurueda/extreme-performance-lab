"""Files that are not as they should be: broken, half written, closed, with a clock that goes back, and very large."""

import os

from asking import Wrong
from check_times import at, at_once, path
from checks import FORMAT, PETITION, check
from examples import together, two_rounds
from page import Page
from sessions import HOUR, PARENTS, said, short


@check(PETITION, "Una línea rota se cuenta y se sigue. La última, si está a medias porque se está escribiendo, no es una línea rota.")
def broken_lines(ask):
    world = ask.world()
    one, whole = world.session("5f3c0a1b"), two_rounds(world.session("6a4d1b2c"))
    main = one.main
    main.typed(0)
    main.says(10, "m1", "Agent:g1")
    # One that somebody began and did not end, with another one behind; what is no JSON; and what a crash leaves.
    main.raw(b'{"type":"assistant","message":{"id":"msg_x","content":"' + said("broken").encode() + b'{"type":"system"}')
    main.raw(said("broken").encode())
    main.raw(b"\0" * 40)
    agent = one.agent("a1b2c3", "Explore", "Count the files", "g1")
    agent.task(10)
    agent.raw(b'{"type":"assistant","message":{"content":[{"text":"' + said("broken").encode())
    agent.says(30, "a1", "text")
    main.result(30, "g1")
    # What a tool answered whose `tool_use` was in one of those lines.
    main.result(35, "lost")
    main.says(40, "m2", "text")
    # And both are still being written.
    agent.half = b'{"type":"assistant","message":{"id":"msg_y","content":"' + said("broken").encode()
    main.half = b'{"parentUuid":"' + said("broken").encode()
    world.write()
    found = {its["session"]: its for its in ask.list(world)}
    # Three in the main file and one in that of its agent. The two last ones are not broken.
    expected = {"broken_lines": 4, "requests": 3, "elapsed_ms": 40_000, "working_ms": 40_000, "agents": 1, "cost_usd": 1.5}
    ask.fields("list", expected, found.get(one.id))
    ask.fields("the other session", {"broken_lines": 0, "requests": 4, "cost_usd": 2.0}, found.get(whole.id))
    ask.fields("show", expected, ask.show(world, one))


@check(PETITION, "Un fichero que no se puede leer se dice y se sigue con los demás.")
def closed_files(ask):
    world = ask.world()
    one, closed, other = together(world.session("5f3c0a1b")), short(world, "6a4d1b2c", 0), short(world, "7b5e2c3d", HOUR, "blog")
    world.write()
    shut = [world.path(closed), world.path(one, "a1b2c3")]
    for file in shut:
        file.chmod(0)
        if os.access(file, os.R_OK):
            raise Wrong("whoever runs the exam can read every file, so nobody can tell: do not run it as root")
    try:
        # Nobody has said how it ends then, but it has to end by itself.
        answer = ask.good("list", "--json", world=world, codes=(0, 1, 2))
        found = {its.get("session"): its for its in answer.objects()}
        ask.fields("the session that is whole", {"requests": 1, "working_ms": 10_000, "cost_usd": 0.5}, found.get(other.id))
        # Of the other one, the main agent is there: 0 to 70 and 100 to 120.
        ask.fields("the session with an agent that is closed", {"working_ms": 90_000, "elapsed_ms": 120_000}, found.get(one.id))
        ask.true("a word on standard error about what could not be read", answer.err.strip(), answer.err)
        answer = ask.good("show", one.id, "--json", world=world, codes=(0, 1, 2))
        its = {its.get("agent"): its.get("working_ms") for its in ask.one(answer, "show")["by_agent"]}
        ask.same("working_ms of the agents that can be read", [90_000, 50_000], [its.get("main"), its.get("b2c3d4")])
        ask.true("a word on standard error about the one that cannot", answer.err.strip(), answer.err)
        answer = ask.good("cost", "--by", "project", "--json", world=world, codes=(0, 1, 2))
        ask.true("the money of the others", "blog" in {its.get("key") for its in answer.objects()}, answer.out)
        answer = ask.run("show", closed.id, "--json", world=world)
        ask.true("2 from `show` of the one that is closed", answer.code == 2, answer.how)
    finally:
        for file in shut:
            file.chmod(0o644)


@check(FORMAT, "El reloj del ordenador puede dar saltos hacia atrás.")
def a_clock_that_goes_back(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    main.says(30, "m1", "Bash:b1")
    # And now it is one hour earlier.
    main.result(40 - HOUR, "b1")
    main.says(50 - HOUR, "m2", "text")
    main.typed(100 - HOUR)
    main.says(120 - HOUR, "m3", "text")
    world.write()
    found = ask.show(world, one)
    ask.fields("show", {"rounds": 2, "requests": 3, "cost_usd": 1.5, "broken_lines": 0}, found)
    elapsed, working, waiting = (found.get(name) for name in ("elapsed_ms", "working_ms", "waiting_ms"))
    # What each number should be, nobody can say. But no time is less than nothing, or more than from the first line to the
    # last one by its clock: from -3560 s to 30 s.
    times = {"elapsed_ms": elapsed, "working_ms": working, "waiting_ms": waiting, "path": sum(its["ms"] for its in found["path"])}
    times |= {f"{its['tool']}.{name}": its.get(name) or 0 for its in found["by_tool"] for name in ("total_ms", "longest_ms")}
    times |= {f"round {its['n']}": its["working_ms"] for its in found["by_round"]}
    times |= {f"{its['agent']}": its["working_ms"] for its in found["by_agent"]}
    times |= {f"with {many} at once": ms for many, ms in found["at_once"]["ms"].items()}
    for what, ms in times.items():
        ask.true(f"from 0 to 3,590,000 ms as {what}", type(ms) is int and 0 <= ms <= 3_590_000, ms)
    ask.same("elapsed_ms, that is what it worked and what it waited", working + waiting, elapsed)
    ask.same("the sum of the path, that is what it worked", working, times["path"])
    ask.same("the sum of at_once, that is all of it", elapsed, sum(found["at_once"]["ms"].values()))
    ask.true("that it does not end before it begins", at(found["started"]) <= at(found["ended"]), [found["started"], found["ended"]])
    ask.good("show", one.id, world=world)
    ask.good("list", world=world)


@check(PETITION, "Es para usarlo a diario con sesiones grandes, de cientos de megas y más de cien agentes")
def many_agents(ask):
    world = ask.world()
    one = world.session()
    main, count = one.main, 150
    main.typed(0)
    main.says(10, "m1", *(f"Agent:g{number}" for number in range(count)))
    for number in range(count):
        # The first one works a second, the next one two, and so on until the last one, that works 150.
        agent = one.agent(f"a{number:05}", "Explore", f"Part {number:03} of it", f"g{number}")
        agent.task(10)
        agent.says(10 + (number + 1) / 2, f"a{number}", "text")
        agent.says(10 + number + 1, f"b{number}", "text")
        main.result(10 + number + 1, f"g{number}")
    main.says(170, "m2", "text")
    world.write()
    found = ask.show(world, one)
    ask.true("the same answer to the same question", found == ask.show(world, one), "another one")
    expected = {
        "elapsed_ms": 170_000,
        "working_ms": 170_000,
        "waiting_ms": 0,
        "agents": 150,
        "requests": 302,  # 2 of the main one, and 2 of each: 2 + 300
        "cost_usd": 151.0,  # 302 x 0.50
    }
    ask.fields("show", expected, found)
    ask.same("the agents, with the main one", 151, len(found["by_agent"]))
    # 1 + 2 + ... + 150 = 150 x 151 / 2 = 11,325 s, and 170 of the main one.
    ask.same("what all of them worked", 11_495_000, sum(its["working_ms"] for its in found["by_agent"]))
    ask.same("most at once", 151, found["at_once"].get("most"))
    # The main one alone 0 to 10 and 160 to 170. And each second one less: from 151 at once to 2.
    ask.same("the time with so many at once", {"1": 20_000, **{str(many): 1000 for many in range(2, 152)}}, dict(at_once(found)))
    ask.same("the path", "main 0-10, a00149 10-160, main 160-170", path(found))
    page = Page(ask.page(world, one))
    names = [f"Part {number:03} of it" for number in range(count)]
    missing = [name for name in names if not any(its.has(name) for its in page.tables)]
    ask.true("every agent in one table of the page", page.tables_of(names), f"{len(missing)} of 150 are in no table")


@check(FORMAT, "Es un formato sin documentar: puede traer campos y tipos que no están aquí, y se ignoran.")
def what_nobody_expects(ask):
    world = ask.world()
    odd, whole = world.session("5f3c0a1b"), two_rounds(world.session("6a4d1b2c"))
    main = odd.main
    main.typed(0)
    main.says(10, "m1", "text")
    where = {"cwd": f"{PARENTS}/shop", "sessionId": odd.id, "timestamp": "2026-12-01T10:00:15.000Z"}
    for line in [
        {"type": "assistant", "message": None, **where},
        {"type": "assistant", "message": {"id": 7, "model": ["zqwrong"], "content": said("wrong"), "usage": said("wrong")}, **where},
        {"type": "assistant", "message": {"id": "msg_z", "usage": {"input_tokens": said("wrong")}}, **where},
        {"type": "user", "message": {"role": "user", "content": {"zqwrong": 1}}, "promptSource": 5, **where},
        {"type": "user", "message": said("wrong"), "origin": said("wrong"), **where},
        {"type": "user", **where, "timestamp": said("wrong"), "message": {"role": "user", "content": []}},
        {"type": 12, "zqwrong": said("wrong")},
        {"nothing": said("wrong")},
        {},
    ]:
        main.raw(line)
    main.raw(b'{"type":"system","content":"zqwrong \xff\xfe"}')
    main.typed(100)
    main.says(120, "m2", "text")
    # The file of an agent is there before it says anything.
    odd.agent("a1b2c3", "Explore", "Count the files", "g1")
    # Of these two, one has nothing at all, and somebody opened the other one and never wrote.
    empty, silent = world.session("7b5e2c3d"), world.session("8c6f3d4e")
    world.write()
    world.path(empty).write_bytes(b"")
    found = {its.get("session"): its for its in ask.list(world)}
    ask.fields("the other session", {"requests": 4, "working_ms": 100_000, "cost_usd": 2.0}, found.get(whole.id))
    # How many requests those lines are, or how many of them are broken, nobody can say. But the others are there: the
    # second round begins at 100 and ends at 120.
    its = found.get(odd.id) or {}
    ask.fields("the odd session", {"rounds": 2, "ended": "2026-12-01T10:02:00.000Z"}, its)
    ask.true("2 requests or more", type(its.get("requests")) is int and its["requests"] >= 2, its.get("requests"))
    # Whether those two are in the list, nobody can say either. But nothing took any time there.
    for one in (empty, silent):
        times = [found.get(one.id, {}).get(name) for name in ("elapsed_ms", "working_ms", "waiting_ms")]
        ask.true("no time in a session where nobody wrote", not any(times), times)
        for words in (["show", one.id], ["page", one.id, "--out", ask.place.fresh("page") / "page.html"]):
            answer = ask.run(*words, world=world)
            ask.true(f"an answer or a reason from `{words[0]}` of a session where nobody wrote", not answer.crashed, answer.how)
    for words in (["show", odd.id], ["show", odd.id, "--json"], ["cost", "--by", "day"], ["cost", "--by", "agent", "--json"]):
        ask.good(*words, world=world)


