"""`cc-past show`: one session from inside, round by round, agent by agent and tool by tool."""

from checks import FORMAT, PETITION, check
from examples import crossed, inside, two_rounds
from sessions import HAIKU, OPUS, short, stamp, usage


@check(PETITION, "**Una vuelta** empieza con cada mensaje de la persona y llega hasta el siguiente.")
def round_by_round(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    main.says(20, "m1", "text")
    main.typed(60, "sdk")
    main.says(70, "m2", "Agent:g1")
    agent = one.agent("a1b2c3", "Explore", "Count the files", "g1", model=HAIKU)
    agent.task(70)
    agent.says(85, "a1", "text")
    agent.says(100, "a2", "text")
    main.result(100, "g1")
    main.says(110, "m3", "text")
    main.typed(200)
    main.says(230, "m4", "text")
    other = crossed(world.session("6a4d1b2c"))
    world.write()
    rounds = ask.show(world, one)["by_round"]
    if not ask.same("the number of rounds", 3, len(rounds)):
        return
    expected = [
        {"started": stamp(0), "working_ms": 20_000, "requests": 1, "cost_usd": 0.5},
        # Two of Opus and two of Haiku, of the agent: 2 x 0.50 + 2 x 0.13. And 60 to 110, not that and 70 to 100.
        {"started": stamp(60), "working_ms": 50_000, "requests": 4, "cost_usd": 1.26},
        {"started": stamp(200), "working_ms": 30_000, "requests": 1, "cost_usd": 0.5},
    ]
    # A round goes until the next message, and who says when its work ended is right too.
    ends = [(stamp(60), stamp(20)), (stamp(200), stamp(110)), (stamp(230),)]
    for place, (its, wanted, end) in enumerate(zip(rounds, expected, ends)):
        ask.fields(f"round {place + 1}", wanted, its)
        ask.true(f"{' or '.join(end)} as round {place + 1}.ended", its.get("ended") in end, its.get("ended"))
    numbers = [its.get("n") for its in rounds]
    ask.true("rounds one after another as n", [n - numbers[0] for n in numbers] == [0, 1, 2], numbers)
    # In the other one an agent goes on when the second round begins, at 20. The first one has somebody at work all of the
    # time, and the second one from 20 to 47.5 and from 47.6 to 55: 27.5 + 7.4.
    rounds = ask.show(world, other)["by_round"]
    ask.same("working_ms of rounds with an agent across them", [20_000, 34_900], [its.get("working_ms") for its in rounds])
    ask.same("the requests of both of them", 8, sum(its["requests"] for its in rounds))  # m1 to m5, a1 and a2, and b1
    ask.same("ended of the last round, that has two pieces", stamp(55), rounds[-1].get("ended"))


@check(PETITION, "`by_agent`: `agent` (`main` o su id), `name` (su descripción, o `null`), `type`, `parent` (`main`, un id o `null`), `effort`, `models`")
def agent_by_agent(ask):
    world = ask.world()
    one = world.session("5f3c0a1b")
    main = one.main
    main.typed(0)
    main.says(10, "m1", "Agent:g1")
    agent = one.agent("d4e5f6a7", "Explore", "Read the old notes", "g1", model=HAIKU, effort="high")
    agent.task(10)
    agent.says(12, "d1", "thinking", "Read:r1")
    agent.result(14, "r1")
    agent.says(20, "d2", "Grep:s1", model=OPUS)
    agent.result(22, "s1")
    agent.says(50, "d3", "text")
    main.result(50, "g1")
    main.says(60, "m2", "text")
    other = inside(world.session("6a4d1b2c"))
    world.write()
    found = agents(ask.show(world, one))
    ask.same("the agents", ["d4e5f6a7", "main"], sorted(found))
    its, whole = found.get("d4e5f6a7", {}), found.get("main", {})
    expected = {
        "name": "Read the old notes",
        "type": "Explore",
        "parent": "main",
        "effort": "high",
        "started": stamp(10),
        "ended": stamp(50),
        "stretches": 1,
        "working_ms": 40_000,
        "requests": 3,
        # 3 x 25,000; 3 x 10,000; 3 x 100,000; 3 x 20,000; 3 x 10,000
        "tokens": {"input": 75_000, "output": 30_000, "cache_read": 300_000, "cache_write_5m": 60_000, "cache_write_1h": 30_000},
        "cost_usd": 0.76,  # two of Haiku and one of Opus: 2 x 0.13 + 0.50
        "tools": 2,
    }
    ask.fields("the agent", expected, its)
    ask.same("models of the agent", [HAIKU, OPUS], sorted(its.get("models", [])))
    expected = {"parent": None, "effort": "medium", "models": [OPUS], "working_ms": 60_000, "requests": 2, "cost_usd": 1.0}
    ask.fields("the main one", expected, whole)
    parents = {key: its.get("parent") for key, its in agents(ask.show(world, other)).items()}
    ask.same("the parent of each", {"main": None, "a1b2c3": "main", "b2c3d4": "a1b2c3", "c3d4e5": "a1b2c3"}, parents)


@check(FORMAT, "Puede faltar el fichero, o cualquier campo.")
def agents_without_a_name(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    main.says(10, "m1", "Agent:g1", "Agent:g2", "Agent:g3", "Agent:g4")
    for place, its in enumerate(("a1b2c3", "b2c3d4", "c3d4e5", "d4e5f6")):
        agent = one.agent(its, "Explore", "Somebody", f"g{place + 1}")
        agent.task(10)
        agent.says(20 + 10 * place, f"a{place + 1}", "text")
        main.result(20 + 10 * place, f"g{place + 1}")
    main.says(60, "m2", "text")
    one.metas["a1b2c3"] = None
    one.metas["b2c3d4"] = b'{"agentType":"Explore","descr'
    one.metas["c3d4e5"] = b"{}"
    one.metas["d4e5f6"] = b'{"description":"Only a name"}'
    world.write()
    # The main one has two requests, and each of the others one.
    ask.fields("list", {"agents": 4, "working_ms": 60_000, "requests": 6}, ask.list(world)[0])
    found = agents(ask.show(world, one))
    names = {"a1b2c3": None, "b2c3d4": None, "c3d4e5": None, "d4e5f6": "Only a name"}
    ask.same("the name of each", names, {key: found.get(key, {}).get("name", "nothing") for key in names})
    times = {"a1b2c3": 10_000, "b2c3d4": 20_000, "c3d4e5": 30_000, "d4e5f6": 40_000}
    ask.same("working_ms of each", times, {key: found.get(key, {}).get("working_ms") for key in times})
    # How the group of those without a type is called, nobody has said. But they are in one.
    groups = ask.cost(world, "agent")
    ask.same("the requests of all kinds of agent", 6, sum(its["requests"] for its in groups.values()))


@check(PETITION, "**El tiempo de una herramienta** va de la línea con el `tool_use` a la línea con su `tool_result`. La que no tiene resultado no acabó: se cuenta aparte y no tiene tiempo.")
def tool_by_tool(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    main.says(10, "m1", "Bash:b1")
    main.result(15, "b1")
    main.says(20, "m2", "Bash:b2")
    main.result(50, "b2", failed=True)
    main.says(60, "m3", "Read:r1")
    main.says(61, "m3", "Grep:s1")
    main.result(70, "r1", "s1")
    main.says(75, "m4", "Agent:g1")
    agent = one.agent("a1b2c3", "Explore", "Ask outside", "g1")
    agent.task(75)
    agent.says(80, "a1", "WebFetch:w1")
    agent.result(92, "w1")
    agent.says(95, "a2", "text")
    main.result(95, "g1")
    main.says(100, "m5", "Bash:b3", "mcp__notes__find:n1")
    main.stop(101)
    main.typed(200)
    main.says(205, "m6", "text")
    world.write()
    found = {its.get("tool"): its for its in ask.show(world, one)["by_tool"]}
    for tool, failed, unfinished, total, longest in [
        ("Bash", 1, 1, 35_000, 30_000),  # 10 to 15 and 20 to 50, that failed. The third one never ended
        ("Read", 0, 0, 10_000, 10_000),  # 60 to 70
        ("Grep", 0, 0, 9_000, 9_000),  # 61 to 70: one line has both results
        ("Agent", 0, 0, 20_000, 20_000),  # 75 to 95
        ("WebFetch", 0, 0, 12_000, 12_000),  # 80 to 92, inside of the agent
    ]:
        its = {"failed": failed, "unfinished": unfinished, "total_ms": total, "longest_ms": longest}
        ask.fields(tool, its, found.get(tool))
    calls = {tool: its.get("calls") for tool, its in found.items()}
    ask.same("calls of Read, Grep, Agent and WebFetch", [1, 1, 1, 1], [calls.get(name) for name in ("Read", "Grep", "Agent", "WebFetch")])
    # Whether one that did not end is among the calls or next to them, nobody has said.
    ask.true("3 calls of Bash, or 2 and one that did not end", calls.get("Bash") in (3, 2), calls.get("Bash"))
    its = found.get("mcp__notes__find", {})
    ask.same("unfinished of the one that never ended", 1, its.get("unfinished"))
    ask.true("no time for the one that never ended", not its.get("total_ms") and not its.get("longest_ms"), its)


@check(PETITION, "La sesión se dice con su id o con el principio de su id.")
def by_how_it_begins(ask):
    world = ask.world()
    one = two_rounds(world.session("5f3c0a1b"))
    short(world, "7a7a7a7a", 0)
    second = short(world, "7a7a7a7b", 0, "blog")
    world.write()
    for said in (one.id, one.id[:13], "5f3c0a1b", "5f3c"):
        found = ask.one(ask.good("show", said, "--json", world=world), "show")
        ask.same(f"the session of `show {said}`", one.id, found.get("session"))
    found = ask.one(ask.good("show", "7a7a7a7b", "--json", world=world), "show")
    ask.same("the session of `show 7a7a7a7b`", second.id, found.get("session"))
    for said, why in [("7a7a7a7", "two of them begin like that"), ("deadbeef", "none begins like that")]:
        answer = ask.run("show", said, "--json", world=world)
        ask.true(f"`show {said}` ends with 2, because {why}", answer.code == 2, answer.how)
        ask.true("no session on standard output then", not answer.out.strip(), answer.out)
        ask.true("a word about it on standard error", answer.err.strip(), answer.err)


@check(PETITION, "cada `message.id` una sola vez, aunque ocupe varias líneas o esté en varios ficheros. Los mensajes con modelo `<synthetic>` no son peticiones.")
def each_request_once(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    main.says(5, "m1", "thinking")
    main.says(6, "m1", "text")
    main.says(10, "m1", "Agent:g1")
    agent = one.agent("a1b2c3", "general-purpose", "Go on from here", "g1")
    agent.task(10)
    agent.says(12, "m1", "text")
    agent.says(30, "a1", "text")
    main.result(30, "g1")
    main.fault(35)
    main.says(50, "m2", "text")
    world.write()
    expected = {
        "requests": 3,  # m1, that is in two files, a1 and m2
        "tokens": {"input": 75_000, "output": 30_000, "cache_read": 300_000, "cache_write_5m": 60_000, "cache_write_1h": 30_000},
        "cost_usd": 1.5,  # 3 x 0.50
        "cost_known_usd": 1.5,
        "no_price": [],  # what the program writes itself has no model that needs one
    }
    ask.fields("list", expected, ask.list(world)[0])
    ask.fields("show", expected, ask.show(world, one))
    groups = ask.cost(world, "model")
    ask.same("requests by model", {OPUS: 3}, {key: its.get("requests") for key, its in groups.items()})


@check(FORMAT, "todas con el mismo `message.id` y el mismo `usage`; si alguna vez difieren, vale el de la última.")
def the_tokens(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    # As they are while the answer goes on, and at its end.
    main.says(5, "m1", "thinking", uses=usage(output=1))
    main.says(6, "m1", "text", uses=usage(output=2))
    main.says(7, "m1", "Bash:b1", uses=usage(100_000, 10_000, 1_000_000, 100_000, 50_000))
    main.result(10, "b1")
    # Without the two inside, all that was written to the cache is of 5 minutes.
    plain = {"input_tokens": 50_000, "output_tokens": 40_000, "cache_creation_input_tokens": 200_000}
    main.says(20, "m2", "text", uses=plain)
    # The request of formato.md, that is a small one.
    little = world.session("6a4d1b2c")
    little.main.typed(0)
    little.main.says(10, "m1", "text", uses=usage(12, 340, 18_000, 400, 500))
    world.write()
    expected = {
        "requests": 2,
        "tokens": {
            "input": 150_000,  # 100,000 + 50,000
            "output": 50_000,  # 10,000 + 40,000
            "cache_read": 1_000_000,
            "cache_write_5m": 300_000,  # 100,000 + 200,000
            "cache_write_1h": 50_000,
        },
        # In dollars for a million: 0.15 x 4 + 0.05 x 20 + 1 x 0.2 + 0.3 x 5 + 0.05 x 8 = 0.6 + 1.0 + 0.2 + 1.5 + 0.4
        "cost_usd": 3.7,
        "cost_known_usd": 3.7,
    }
    found = {its["session"]: its for its in ask.list(world)}
    ask.fields("list", expected, found.get(one.id))
    ask.fields("show", expected, ask.show(world, one))
    expected = {"input": 12, "output": 340, "cache_read": 18_000, "cache_write_5m": 400, "cache_write_1h": 500}
    its = found.get(little.id, {})
    ask.fields("tokens of the small one", expected, its.get("tokens"))
    # 12 x 4 + 340 x 20 + 18,000 x 0.2 + 400 x 5 + 500 x 8 = 48 + 6,800 + 3,600 + 2,000 + 4,000 = 16,448 millionths. Less
    # than two cents is not two, and not nothing. A hundredth of a cent more or less is the same.
    cost = its.get("cost_usd")
    ask.true("0.016448 as cost_usd of the small one", type(cost) is float and abs(cost - 0.016448) <= 0.0001, cost)


def agents(found):
    return {its.get("agent"): its for its in found["by_agent"]}
