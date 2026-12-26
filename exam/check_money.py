"""What it cost: by the table of prices, in groups, and one session next to another."""

import re

from check_list import FIELDS
from checks import PETITION, check
from examples import together, two_rounds
from page import Page
from reading import AMOUNT, says_money
from sessions import DAY, HAIKU, HOUR, OPUS, PRICES, short

FAST = "claude-opus-5-6-fast"
# How somebody may say that a cost is not known, or that there is more to it: in words, with a sign, or as `1.50+`.
UNKNOWN = re.compile(r"known|no price|without|priced|missing|incomplete|partial|at least|n/a|null|none|[?≥>—–]| - |\d\+", re.IGNORECASE)


@check(PETITION, "**`cc-past cost --by day|project|model|agent`** — el dinero y los tokens, sumados.")
def in_groups(ask):
    world = ask.world()
    # Requests of Opus (o) at 0.50 and of Haiku (h) at 0.13. The first session: main 2 o, an agent 3 h.
    one = short(world, "5f3c0a1b", 0, "shop", requests=2)
    some = one.agent("a1b2c3", "general-purpose", "Look for the slow test", "g1", model=HAIKU)
    some.task(5)
    for number in range(3):
        some.says(6 + number, f"a{number}", "text")
    # The second one: main 1 o, an agent 2 o, another one 1 h.
    two = short(world, "6a4d1b2c", HOUR, "shop", requests=1)
    for its, kind, model, requests in [("b2c3d4", "general-purpose", OPUS, 2), ("c3d4e5", "Explore", HAIKU, 1)]:
        some = two.agent(its, kind, "Read the old notes", "g1", model=model)
        some.task(HOUR + 5)
        for number in range(requests):
            some.says(HOUR + 6 + number, f"{its}-{number}", "text")
    # The third one: main 4 h.
    short(world, "7b5e2c3d", DAY, "blog", model=HAIKU, requests=4)
    world.write()
    # All of them have 13 requests: 5 o and 8 h, 5 x 0.50 + 8 x 0.13 = 3.54.
    expected = {
        "model": {
            OPUS: (5, 2.5, 2),  # 2 + 1 + 2, in two sessions
            HAIKU: (8, 1.04, 3),  # 3 + 1 + 4, in all three: 8 x 0.13
        },
        "project": {
            "shop": (9, 3.02, 2),  # 5 o and 4 h: 2.50 + 0.52
            "blog": (4, 0.52, 1),
        },
        "agent": {
            "main": (7, 2.02, 3),  # 3 o and 4 h: 1.50 + 0.52
            "general-purpose": (5, 1.39, 2),  # 3 h and 2 o: 0.39 + 1.00
            "Explore": (1, 0.13, 1),
        },
        "day": {
            "2026-12-01": (9, 3.02, 2),
            "2026-12-02": (4, 0.52, 1),
        },
    }
    for by, groups in expected.items():
        found = ask.cost(world, by)
        ask.same(f"the groups by {by}", sorted(groups), sorted(map(str, found)))
        for key, (requests, dollars, sessions) in groups.items():
            whole = {"by": by, "requests": requests, "cost_usd": dollars, "cost_known_usd": dollars}
            whole |= {"sessions": sessions, "no_price": [], "tokens": {"output": requests * 10_000, "cache_write_1h": requests * 10_000}}
            ask.fields(f"{by} {key}", whole, found.get(key))


@check(PETITION, "**El día** es el de la zona horaria del ordenador.")
def the_day_of_here(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    # 14:58 to 14:59 and 15:01 to 15:02, by UTC. In Tokyo it is nine hours later: 23:59, and 00:02 of the day after.
    main.typed(5 * HOUR - 120)
    main.says(5 * HOUR - 60, "m1", "text")
    main.typed(5 * HOUR + 60)
    main.says(5 * HOUR + 90, "m2", "text")
    main.says(5 * HOUR + 120, "m3", "text")
    # And one that began at 16:00 by UTC. In Tokyo it was one in the morning of the day after.
    short(world, "6a4d1b2c", 6 * HOUR)
    world.write()
    for zone, expected in [
        ("Asia/Tokyo", {"2026-12-01": 1, "2026-12-02": 3}),
        ("UTC", {"2026-12-01": 4}),
        ("America/Los_Angeles", {"2026-12-01": 4}),
    ]:
        found = ask.cost(world, "day", env={"TZ": zone})
        ask.same(f"requests by day in {zone}", expected, {key: its.get("requests") for key, its in found.items()})
    # A date is of the same clock. Whether the first one, that was working at midnight, is of that day too, nobody says.
    for zone, expected in [("Asia/Tokyo", True), ("UTC", False)]:
        found = [its["session"][:8] for its in ask.list(world, "--since", "2026-12-02", env={"TZ": zone}, codes=(0, 1))]
        ask.same(f"whether the second session is there since 2026-12-02 in {zone}", expected, "6a4d1b2c" in found)


@check(PETITION, "Una sesión retomada copia líneas de otra: lo que está en dos sitios se cuenta una vez al sumar.")
def taken_up_again(ask):
    world = ask.world()
    old, new = world.session("5f3c0a1b"), world.session("8e7d6c5b")
    old.main.typed(0)
    old.main.says(10, "m1", "text")
    old.main.says(20, "m2", "text")
    old.main.typed(100)
    old.main.says(110, "m3", "text")
    # The same lines with another session in them, and then its own ones, a day later.
    new.main.lines = [line.replace(old.id.encode(), new.id.encode()) for line in old.main.lines]
    new.main.typed(DAY)
    new.main.says(DAY + 10, "n1", "text")
    new.main.says(DAY + 20, "n2", "text")
    world.write()
    for by, key in [("model", OPUS), ("project", "shop"), ("agent", "main")]:
        # m1, m2 and m3 once, n1 and n2: 5 x 0.50.
        whole = {"requests": 5, "cost_usd": 2.5, "sessions": 2, "tokens": {"input": 125_000}}
        ask.fields(f"{by} {key}", whole, ask.cost(world, by).get(key))
    found = {key: its.get("requests") for key, its in ask.cost(world, "day").items()}
    ask.same("requests by day", {"2026-12-01": 3, "2026-12-02": 2}, found)


@check(PETITION, "De un modelo sin precio no se sabe el coste, y se dice; nunca es cero.")
def without_a_price(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    main.says(10, "m1", "text")
    # Its name begins like that of one with a price. The table says it whole, so this is another one.
    main.says(20, "m2", "text", model=FAST)
    main.says(30, "m3", "text")
    main.typed(100)
    main.says(110, "m4", "text")
    world.write()
    expected = {"requests": 4, "cost_usd": None, "cost_known_usd": 1.5, "no_price": [FAST]}  # 3 x 0.50 are known
    ask.fields("list", expected, ask.list(world)[0])
    found = ask.show(world, one)
    ask.fields("show", expected, found)
    ask.same("cost_usd of the round with that model", None, found["by_round"][0].get("cost_usd", "nothing"))
    ask.dollars("cost_usd of the round without it", 0.5, found["by_round"][1].get("cost_usd"))
    ask.same("cost_usd of the agent", None, found["by_agent"][0].get("cost_usd", "nothing"))
    groups = ask.cost(world, "model")
    ask.fields(OPUS, {"requests": 3, "cost_usd": 1.5, "no_price": []}, groups.get(OPUS))
    ask.fields(FAST, {"requests": 1, "cost_usd": None, "cost_known_usd": 0.0, "no_price": [FAST]}, groups.get(FAST))
    ask.fields("the day", expected, ask.cost(world, "day").get("2026-12-01"))
    # And for people: no zero in its place, and not what is known as if it were all.
    text = ask.good("cost", "--by", "model", world=world).out
    for line in text.splitlines():
        if FAST in line and not UNKNOWN.search(line):
            nothing = any((sign or rest) and not int(whole + rest) for sign, whole, rest in AMOUNT.findall(line))
            ask.true(f"no zero as the cost of {FAST}", not nothing, line)
    ask.true(f"{FAST} in `cost` for people", FAST in text, text)
    page = Page(ask.page(world, one)).text()
    for where, text in [("list", said(ask, "list", world=world)), ("show", said(ask, "show", one.id, world=world)), ("page", page)]:
        ask.true(f"a word in `{where}` that the cost is not known", FAST in text or UNKNOWN.search(text), text)


@check(PETITION, "Sin `--prices`, se usa `prices.toml` del laboratorio, si está.")
def the_prices_of_the_lab(ask):
    world = ask.world()
    short(world, "5f3c0a1b", 0)
    world.write()
    lab, empty = ask.place.fresh("lab"), ask.place.fresh("lab")
    for folder in (lab, empty):
        (folder / "lab.toml").write_text("")
        (folder / "below").mkdir()
    # Twice as dear as the ones that the exam says elsewhere: one request is 1.00 and not 0.50. And without a point where
    # there is nothing behind it, as somebody writes them: `output = 40`.
    double = "\n".join(
        f"{line.split(' = ')[0]} = {2 * float(line.split(' = ')[1]):g}" if " = " in line else line for line in PRICES.splitlines()
    )
    (lab / "prices.toml").write_text(double)
    # Some programs of the lab want `--lab` before the command.
    after = ask.run("list", "--lab", lab, "--json", world=world, prices=False).code == 0
    words = ["list", "--lab", lab, "--json"] if after else ["--lab", lab, "list", "--json"]
    found = ask.good(*words, world=world, prices=False).objects()[0]
    ask.dollars("cost_usd with --lab", 1.0, found.get("cost_usd"))
    found = ask.good(*words, world=world).objects()[0]
    ask.dollars("cost_usd with --prices, whatever the lab says", 0.5, found.get("cost_usd"))
    for what, more in [
        ("with CC_LAB_HOME", {"env": {"CC_LAB_HOME": str(lab)}}),
        ("from a folder inside of the lab", {"here": lab / "below"}),
    ]:
        found = ask.list(world, prices=False, **more)[0]
        ask.dollars(f"cost_usd {what}", 1.0, found.get("cost_usd"))
    for what, more in [("without a lab", {}), ("in a lab without prices", {"here": empty / "below"})]:
        found = ask.list(world, prices=False, **more)[0]
        ask.fields(f"list {what}", {"cost_usd": None, "cost_known_usd": 0.0, "no_price": [OPUS]}, found)


@check(PETITION, "**`compare`**: `a` y `b`, con los campos de `list`, y `difference`, con `b - a` de cada número.")
def side_by_side(ask):
    world = ask.world()
    one, other, odd = two_rounds(world.session("5f3c0a1b")), together(world.session("6a4d1b2c")), world.session("7b5e2c3d")
    odd.main.typed(0)
    odd.main.says(10, "m1", "text", model=FAST)
    world.write()
    listed = {its["session"]: its for its in ask.list(world)}
    # That two sessions differ may be a no: architecture.md lets it end with 1.
    found = ask.one(ask.good("compare", one.id, other.id[:8], "--json", world=world, codes=(0, 1)), "compare")
    for name, session in [("a", one), ("b", other)]:
        its, wanted = found.get(name) or {}, listed[session.id]
        for field in FIELDS:
            ask.same(f"{name}.{field}, as `list` says it", wanted.get(field), its.get(field, "nothing"))
    expected = {
        "elapsed_ms": -40_000,  # 120 - 160
        "working_ms": -10_000,  # 90 - 100
        "waiting_ms": -30_000,  # 30 - 60
        "rounds": 0,  # 2 - 2
        "agents": 2,  # 2 - 0
        "requests": 2,  # 6 - 4
        "broken_lines": 0,
        "cost_usd": 1.0,  # 3.00 - 2.00
        "cost_known_usd": 1.0,
        # Those of two requests.
        "tokens": {"input": 50_000, "output": 20_000, "cache_read": 200_000, "cache_write_5m": 40_000, "cache_write_1h": 20_000},
    }
    ask.fields("difference", expected, found.get("difference"))
    found = ask.one(ask.good("compare", one.id, odd.id, "--json", world=world, codes=(0, 1)), "compare")
    its = (found.get("difference") or {}).get("cost_usd")
    ask.true("no number as the difference with a cost that nobody knows", its is None, its)
    text = ask.good("compare", one.id, other.id, world=world, codes=(0, 1)).out
    for dollars in (2.0, 3.0):
        ask.true(f"{dollars:.2f} dollars in what `compare` says for people", says_money(text, dollars), text)
    ask.true("the difference for people, 1.00 dollars or 50 %", says_money(text, 1.0) or re.search(r"\b50(\.0+)?\s?%", text), text)


def said(ask, *words, **more):
    """All that somebody reads after typing this."""
    answer = ask.good(*words, **more)
    return answer.out + answer.err
