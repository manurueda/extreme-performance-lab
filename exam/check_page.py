"""`cc-past page`: what is in the file, for somebody with a phone, without a network and without JavaScript."""

import re

from asking import Asking, Wrong
from checks import PETITION, check
from page import Page
from reading import says_moment, says_money, says_time

SLOW, BOLD, TRICK = "Look for the slow test", "Fix <b>bold</b> & co", "End </script><img src=x>"


@check(PETITION, "La página es un solo fichero, no pide nada a la red, se lee en claro y en oscuro, en un teléfono")
def by_itself(ask):
    page = the_page(ask)
    ask.same("what the page asks from others", [], page.asks)
    schemes = re.search(r"prefers-color-scheme\s*:\s*(dark|light)|light-dark\(|color-scheme\s*:[^;}]*\bdark\b", page.css)
    metas = " ".join(one.get("content", "") for one in page.metas if one.get("name", "").lower() == "color-scheme")
    ask.true("a light side and a dark one in its style", schemes or "dark" in metas, "a style that says nothing of either")
    sizes = " ".join(one.get("content", "") for one in page.metas if one.get("name", "").lower() == "viewport")
    ask.true("width=device-width as its viewport", "width=device-width" in sizes.replace(" ", ""), sizes or "nothing")


@check(PETITION, "arriba los números, después una línea de tiempo con una fila por agente y, debajo, la misma información en una tabla")
def in_its_order(ask):
    page = the_page(ask)
    one_of_the_tables(ask, page, order)


def order(ask, page, table):
    # The timeline is before the table. If a script draws it, the names are in the script.
    rows = [page.last(name, table.place) for name in (SLOW, BOLD)]
    if None not in rows:
        drawn = [place for place in page.drawn if place < table.place]
        ask.true("something drawn for each of the four agents, before the table", len(drawn) >= 4, f"{len(drawn)} shapes")
    else:
        ask.true("a row for each agent in the timeline, before the table", SLOW in page.js, "no names there")
    top = page.text(before=min(place or table.place for place in rows))
    # The main agent: 0 to 110 and 290 to 325. The others work inside of that.
    for what, ms in [("elapsed", 325_000), ("working", 145_000), ("waiting", 180_000)]:
        ask.true(f"{ms // 1000} s {what} above the timeline", says_time(top, ms), top)
    ask.true("4.50 dollars above the timeline", says_money(top, 4.5), top)  # 9 requests x 0.50


@check(PETITION, "y sin JavaScript, y lo que dice el dibujo está también en la tabla")
def the_same_in_the_table(ask):
    page = the_page(ask)
    one_of_the_tables(ask, page, what_it_says)
    # A name is only text, whatever it has.
    text = page.text()
    for name in (SLOW, BOLD, TRICK, "shop"):
        ask.true(f"{name!r} in the page, letter by letter", name in text, "another thing, or nothing")


def what_it_says(ask, page, table):
    ask.true("the main agent in the table", any(re.search(r"\bmain\b", cell, re.IGNORECASE) for row in table.rows for cell, _ in row), table.rows)
    slow, bold = table.about(SLOW), table.about(BOLD)
    # One worked from 10 to 40 and from 300 to 320, and the other one from 10 to 100.
    ask.true(f"when {SLOW!r} began, at 10 s", says_moment(slow, 10), slow)
    ask.true(f"when {BOLD!r} began, at 10 s", says_moment(bold, 10), bold)
    ask.true(f"90 s for {BOLD!r}", says_time(bold, 90_000), bold)
    each = says_time(slow, 30_000) and says_time(slow, 20_000)
    ask.true(f"50 s for {SLOW!r}, or 30 and 20", says_time(slow, 50_000) or each, slow)
    # The drawing shows that it worked twice, and so does the table: how often, or when the second time was.
    twice = re.search(r"(?<![\w.,:])2(?![\w.,:])", slow) or says_moment(slow, 300)
    ask.true(f"that {SLOW!r} worked twice, or when the second time was", twice, slow)


def one_of_the_tables(ask, page, looks):
    """A page can have more tables with the agents, such as one of whom the end waited for. One that is right is enough."""
    wrong = []
    for table in page.tables_of([SLOW, BOLD]):
        with_it = Asking(ask.place)
        looks(with_it, page, table)
        wrong.append(with_it.wrong)
    if ask.true("a table with all the agents, also without JavaScript", wrong, f"{len(page.tables)} tables without them"):
        ask.wrong += min(wrong, key=len)


def the_page(ask):
    """The page of a session with two agents at once, one of them called again later, and a third one with a bad name."""
    world = ask.world()
    one = world.session()
    main = one.main
    main.typed(0)
    main.says(10, "m1", "Agent:g1", "Agent:g2", "Agent:g3")
    slow = one.agent("a1b2c3", "general-purpose", SLOW, "g1")
    bold = one.agent("b2c3d4", "Explore", BOLD, "g2")
    trick = one.agent("c3d4e5", "Explore", TRICK, "g3")
    for agent in (slow, bold, trick):
        agent.task(10)
    trick.says(30, "c1", "text")
    main.result(30, "g3")
    slow.says(40, "a1", "text")
    main.result(40, "g1")
    bold.says(100, "b1", "text")
    main.result(100, "g2")
    main.says(110, "m2", "text")
    main.typed(290)
    main.says(300, "m3", "SendMessage:s1")
    main.result(300, "s1")
    slow.told(300)
    slow.says(310, "a2", "text")
    slow.says(320, "a3", "text")
    main.says(325, "m4", "text")
    world.write()
    text = ask.page(world, one)
    if "<" not in text:
        raise Wrong(f"`page --out` leaves something that is no page: {text[:80]!r}")
    return Page(text)
