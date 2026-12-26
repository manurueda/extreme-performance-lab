"""Who works and when: what begins a stretch, what does not, and what is said of several agents at once."""

from datetime import datetime

from checks import FORMAT, PETITION, check
from examples import behind, both_behind, crossed, inside, together
from sessions import HOUR, stamp


@check(PETITION, "El de la sesión es el tiempo en que trabaja al menos uno: lo que se solapa no se suma dos veces.")
def only_once(ask):
    world = ask.world()
    one = together(world.session())
    world.write()
    expected = {
        "elapsed_ms": 120_000,
        "working_ms": 90_000,  # the main one waits inside of its stretch: 0 to 70, and 100 to 120
        "waiting_ms": 30_000,
        "agents": 2,
        "rounds": 2,
        "requests": 6,  # m1, m2 and m3; a1 and a2; b1
        "cost_usd": 3.0,  # 6 x 0.50
    }
    found = ask.show(world, one)
    ask.fields("list", expected, ask.list(world)[0])
    ask.fields("show", expected, found)
    # And each one its own: 70 + 20, 40 - 10, and 60 - 10.
    ask.same("working_ms of each agent", {"main": 90_000, "a1b2c3": 30_000, "b2c3d4": 50_000}, of_each(found, "working_ms"))
    ask.same("stretches of each agent", {"main": 2, "a1b2c3": 1, "b2c3d4": 1}, of_each(found, "stretches"))


@check(FORMAT, "En segundo plano, el `tool_result` llega enseguida y, cuando el agente acaba, entra un aviso.")
def an_agent_behind(ask):
    world = ask.world()
    one = behind(world.session())
    world.write()
    found = ask.show(world, one)
    expected = {
        "ended": stamp(230),  # the last stretch is not of the main one
        "elapsed_ms": 230_000,
        "working_ms": 105_000,  # main 0 to 10, one 10 to 60, main 60 to 75 and 200 to 210, another 210 to 230: 75 + 30
        "waiting_ms": 125_000,  # from 75 to 200
        "rounds": 1,  # a notice is no message of the person
        "agents": 2,
        "requests": 8,  # m1 to m5, c1 and c2, and d1
    }
    ask.fields("show", expected, found)
    ask.same("stretches of each agent", {"main": 3, "c3d4e5": 1, "d4e5f6": 1}, of_each(found, "stretches"))
    # 10 + 15 + 10, 60 - 10, and 230 - 210.
    ask.same("working_ms of each agent", {"main": 35_000, "c3d4e5": 50_000, "d4e5f6": 20_000}, of_each(found, "working_ms"))


@check(PETITION, "Un mensaje que no provoca nada no es un tramo.")
def nothing_comes_of_it(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    main.typed(30)
    main.says(40, "m1", "text")
    main.notice(100)
    main.typed(200)
    main.says(220, "m2", "text")
    main.typed(300)
    world.write()
    found = ask.show(world, one)
    expected = {
        "elapsed_ms": 190_000,  # from 30, where the first stretch begins, to 220
        "working_ms": 30_000,  # 30 to 40, and 200 to 220
        "waiting_ms": 160_000,
        "rounds": 4,  # the person wrote at 0, 30, 200 and 300
    }
    ask.fields("show", expected, found)
    ask.same("stretches of each agent", {"main": 2}, of_each(found, "stretches"))
    ask.same("working_ms of each round", [0, 10_000, 20_000, 0], [its.get("working_ms") for its in found["by_round"]])


@check(FORMAT, "Resumen de lo anterior, cuando la conversación no cabe | `isCompactSummary` verdadero")
def a_summary(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    main.says(10, "m1", "text")
    main.summary(20)
    main.says(50, "m2", "text")
    # This one says who wrote it, and it is a summary all the same.
    main.summary(60, promptSource="typed")
    main.says(90, "m3", "Agent:g1")
    # Those of another agent get full too.
    agent = one.agent("a1b2c3", "general-purpose", "Read all of it", "g1")
    agent.task(90)
    agent.says(100, "a1", "text")
    agent.summary(110)
    agent.says(130, "a2", "text")
    main.result(130, "g1")
    main.says(140, "m4", "text")
    world.write()
    found = ask.show(world, one)
    # One stretch, from 0 to 140. If the summaries were messages: 10 + 30 + 80. And 40 of the agent, not 10 + 20.
    ask.fields("show", {"elapsed_ms": 140_000, "working_ms": 140_000, "waiting_ms": 0, "rounds": 1, "requests": 6}, found)
    ask.same("stretches of each agent", {"main": 1, "a1b2c3": 1}, of_each(found, "stretches"))
    ask.same("working_ms of each agent", {"main": 140_000, "a1b2c3": 40_000}, of_each(found, "working_ms"))


@check(FORMAT, "Órdenes con barra, recordatorios y lo que imprimen")
def messages_for_nobody(ask):
    world = ask.world()
    one, stopped = world.session("5f3c0a1b"), world.session("6a4d1b2c")
    main = one.main
    main.typed(0)
    main.says(10, "m1", "text")
    main.slash(40)
    main.typed(100)
    main.reminder(110)
    main.reminder(111, promptSource="typed")
    main.slash(115)
    main.says(130, "m2", "text")
    main.slash(500)
    # In the other one the person interrupts, and one of the tools still answers. The second time an agent is at work, and
    # its file says it too.
    main = stopped.main
    main.typed(0)
    main.says(5, "m1", "Bash:b1", "Read:r1")
    main.stop(8)
    main.result(12, "b1", failed=True)
    main.typed(60)
    main.says(62, "m2", "Agent:g1")
    agent = stopped.agent("a1b2c3", "Explore", "Count the files", "g1")
    agent.task(62)
    agent.says(64, "a1", "Bash:b2")
    agent.stop(66)
    agent.result(69, "b2", failed=True)
    main.result(70, "g1", failed=True)
    main.stop(75)
    world.write()
    found = ask.show(world, one)
    # 0 to 10, and 100 to 130. If what comes at 110 or at 115 were a message, the second stretch would be shorter.
    expected = {"elapsed_ms": 130_000, "working_ms": 40_000, "waiting_ms": 90_000, "rounds": 2, "requests": 2}
    ask.fields("show, with commands and reminders,", expected, found)
    ask.same("stretches with commands and reminders", {"main": 2}, of_each(found, "stretches"))
    found = ask.show(world, stopped)
    # 0 to 12, and 60 to 70. If the interruption began something, 5 + 4 + 10.
    expected = {"elapsed_ms": 70_000, "working_ms": 22_000, "waiting_ms": 48_000, "rounds": 2}
    ask.fields("show, with an interruption,", expected, found)
    ask.same("stretches with an interruption", {"main": 2, "a1b2c3": 1}, of_each(found, "stretches"))
    ask.same("working_ms with an interruption", {"main": 22_000, "a1b2c3": 7000}, of_each(found, "working_ms"))  # 62 to 69


@check(PETITION, "un mensaje de otro agente")
def messages_of_others(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    main.says(10, "m1", "Agent:g1")
    agent = one.agent("d4e5f6", "general-purpose", "Keep an eye on it", "g1")
    agent.task(10)
    agent.says(40, "d1", "text")
    main.result(40, "g1")
    main.says(50, "m2", "text")
    # Another session writes to the main agent, and again while it works. Two hours later it asks its own one for more.
    main.peer(100)
    main.says(120, "m3", "text")
    main.peer(125)
    main.says(130, "m6", "text")
    main.typed(2 * HOUR)
    main.says(2 * HOUR + 10, "m4", "SendMessage:s1")
    main.result(2 * HOUR + 10, "s1")
    agent.told(2 * HOUR + 10)
    agent.says(2 * HOUR + 30, "d2", "text")
    main.notice(2 * HOUR + 30)
    main.says(2 * HOUR + 40, "m5", "text")
    world.write()
    found = ask.show(world, one)
    expected = {
        "elapsed_ms": 7_240_000,
        # 0 to 50; 100 to 120 and 125 to 130, because the second message begins another stretch; and 7200 to 7240, first
        # main, then the agent, then main: 50 + 20 + 5 + 40.
        "working_ms": 115_000,
        "waiting_ms": 7_125_000,
        "rounds": 2,  # what another session writes is not of the person
        "agents": 1,
    }
    ask.fields("show", expected, found)
    # main: 0 to 50, 100 to 120, 125 to 130, 7200 to 7210 and 7230 to 7240. The agent: 10 to 40, and 7210 to 7230.
    ask.same("stretches of each agent", {"main": 5, "d4e5f6": 2}, of_each(found, "stretches"))
    ask.same("working_ms of each agent", {"main": 95_000, "d4e5f6": 50_000}, of_each(found, "working_ms"))
    ask.same("ended of the agent", stamp(2 * HOUR + 30), of_each(found, "ended").get("d4e5f6"))


@check(PETITION, "`at_once`: `most` y `ms`, con cuánto tiempo trabajaron exactamente 0, 1, 2… agentes")
def how_many_at_once(ask):
    world = ask.world()
    one = crossed(world.session("5f3c0a1b"))
    other = together(world.session("6a4d1b2c"))
    world.write()
    # In seconds: main 0 to 8, 20 to 44 and 47.6 to 55; one agent 5.1 to 47.5; the other one 25.3 to 39.9.
    # Nobody: 47.5 to 47.6. One: 0 to 5.1, 8 to 20, 44 to 47.5 and 47.6 to 55: 5.1 + 12 + 3.5 + 7.4.
    # Two: 5.1 to 8, 20 to 25.3 and 39.9 to 44: 2.9 + 5.3 + 4.1. Three: 25.3 to 39.9.
    found = ask.show(world, one)
    ask.same("the time with so many at once", {"0": 100, "1": 28_000, "2": 12_300, "3": 14_600}, at_once(found))
    ask.same("most at once", 3, found["at_once"].get("most"))
    ask.fields("show", {"elapsed_ms": 55_000, "working_ms": 54_900, "waiting_ms": 100}, found)
    # Nobody: 70 to 100. One: 0 to 10, 60 to 70 and 100 to 120. Two: 40 to 60. Three: 10 to 40.
    found = ask.show(world, other)
    ask.same("the time with so many at once", {"0": 30_000, "1": 40_000, "2": 20_000, "3": 30_000}, at_once(found))
    ask.same("most at once", 3, found["at_once"].get("most"))


@check(PETITION, "el tiempo que trabajó la sesión, repartido sin huecos ni solapes entre los agentes. Cuando el principal espera a varios, ese rato es del último en acabar; y así también dentro de ellos.")
def whom_the_end_waited_for(ask):
    world = ask.world()
    several, nested, late = world.session("5f3c0a1b"), world.session("6a4d1b2c"), world.session("7b5e2c3d")
    together(several)
    inside(nested)
    behind(late)
    one, both = crossed(world.session("8c6f3d4e")), both_behind(world.session("9d7a4e5f"))
    world.write()
    # Of two at once, the one that ends at 60 and not the one that ends at 40.
    expected = "main 0-10, b2c3d4 10-60, main 60-70, main 100-120"
    ask.same("the path with two at once", expected, path(ask.show(world, several)))
    # And inside of another one the same: until 50 and not until 35.
    expected = "main 0-10, a1b2c3 10-20, b2c3d4 20-50, a1b2c3 50-60, main 60-70"
    ask.same("the path with two inside of another", expected, path(ask.show(world, nested)))
    # When the main one has ended, there is one alone.
    expected = "main 0-10, c3d4e5 10-60, main 60-75, main 200-210, d4e5f6 210-230"
    ask.same("the path with one behind", expected, path(ask.show(world, late)))
    # And when there are two, it waits for the one that ends at 60, and that one for its own until 50. Whoever works for the
    # other one is not there.
    expected = "main 0-10, a1b2c3 10-20, c3d4e5 20-50, a1b2c3 50-60, main 60-70"
    ask.same("the path with two behind", expected, path(ask.show(world, both)))
    # With all of it at once nobody has said whose each moment is, but there is somebody in each one, and only one.
    found = ask.show(world, one)
    pieces = [(at(its["started"]), at(its["started"]) + its["ms"], its["agent"]) for its in found["path"]]
    ask.same("the sum of the path", 54_900, sum(end - begin for begin, end, _ in pieces))  # what the session worked
    ask.true("pieces in order", pieces == sorted(pieces), found["path"])
    holes = [after[0] - before[1] for before, after in zip(pieces, pieces[1:])]
    # Everybody rests once, from 47.5 to 47.6.
    ask.same("the time between one piece and the next, where there is any", [100], [hole for hole in holes if hole])
    # When each one worked, in ms. Half a second for whoever counts from the tool that launches somebody.
    works = {
        "main": [(0, 8_000), (20_000, 44_000), (47_600, 55_000)],
        "a1b2c3": [(5_100, 47_500)],
        "b2c3d4": [(25_300, 39_900)],
    }
    for begin, end, agent in pieces:
        fits = any(first - 500 <= begin and end <= last + 500 for first, last in works.get(agent, []))
        ask.true(f"a piece of {agent} while it works", fits, f"{begin} to {end} ms")


def of_each(found, field):
    return {its.get("agent"): its.get(field) for its in found["by_agent"]}


def at_once(found):
    """How long with so many, without those that never were."""
    return {many: ms for many, ms in sorted(found["at_once"]["ms"].items()) if ms}


def at(moment):
    """How many milliseconds after the beginning a date is."""
    begun = datetime.strptime(stamp(0), "%Y-%m-%dT%H:%M:%S.%fZ")
    return round((datetime.strptime(moment, "%Y-%m-%dT%H:%M:%S.%fZ") - begun).total_seconds() * 1000)


def path(found):
    """The path of an answer, in seconds: `main 0-10, a1b2c3 10-60`. Two pieces of the same agent, one right after the
    other, are one, and what takes nothing is none."""
    pieces = []
    for its in found["path"]:
        begin = at(its["started"])
        if pieces and pieces[-1][0] == its["agent"] and pieces[-1][2] == begin:
            pieces[-1][2] += its["ms"]
        elif its["ms"]:
            pieces.append([its["agent"], begin, begin + its["ms"]])
    return ", ".join(f"{agent} {begin / 1000:g}-{end / 1000:g}" for agent, begin, end in pieces)
