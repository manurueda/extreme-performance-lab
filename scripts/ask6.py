"""Not for the repository. An answer that is written again with zeros in its four numbers, as people have published, with invented sessions."""

from ask import World, person, title, wrote

title("an answer whose last line has zeros in its four numbers and keeps the part of the cache: what it cost, and what it would cost without that line")
real = dict(input_tokens=2, output_tokens=5175, cache_read_input_tokens=316685, cache_creation_input_tokens=977,
            cache_creation={"ephemeral_1h_input_tokens": 977, "ephemeral_5m_input_tokens": 0})
zeros = dict(input_tokens=0, output_tokens=0, cache_read_input_tokens=0, cache_creation_input_tokens=0, cache_creation=real["cache_creation"])
good, again = wrote(1000, "m1", **real), wrote(1000, "m1", **zeros)
for name, lines in (("only the real one", [good]), ("the zeros last", [good, again]), ("the zeros first", [again, good])):
    world = World("zeros-" + name.replace(" ", "-"))
    world.session("aaaa", [person(0), *lines, person(5000), wrote(6000, "m2")])
    [row] = world.json("list")
    print(f"{name:20}", row["requests"], row["tokens"], row["cost_usd"], world.ask("list").stderr.strip())

title("the same answer in two sessions, and in the second one with zeros: what both cost together")
for name, one, other in (("the copy ended last", 6000, 9000), ("the copy ended first", 9000, 6000)):
    world = World("zeros-two-" + name.replace(" ", "-"))
    world.session("aaaa", [person(0), good, person(5000), wrote(one, "m2")])
    world.session("bbbb", [person(0), again, person(5000), wrote(other, "m3")])
    print(f"{name:20}", [(row["session"], row["cost_usd"]) for row in world.json("list")], [(row["requests"], row["cost_usd"]) for row in world.json("cost")])
