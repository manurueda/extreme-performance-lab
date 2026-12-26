"""`cc-past list`: which sessions there are, and how each one was."""

import re

from asking import Wrong
from checks import FORMAT, PETITION, check
from examples import together, two_rounds
from reading import FIRST_DAY, says_money, says_time, says_tokens
from sessions import DAY, HOUR, PARENTS, World, encode, said, short, stamp, usage

WHOLE = ("elapsed_ms", "working_ms", "waiting_ms", "rounds", "agents", "requests", "broken_lines")
FIELDS = ("session", "project", "started", "ended", *WHOLE, "tokens", "cost_usd", "cost_known_usd", "no_price")
TOKENS = ("input", "output", "cache_read", "cache_write_5m", "cache_write_1h")
MOMENT = re.compile(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z")


@check(PETITION, "Un objeto por línea. Los tiempos son enteros en milisegundos y las fechas, en UTC, como `2026-12-01T10:00:00.000Z`.")
def every_field(ask):
    world = ask.world()
    whole = two_rounds(world.session("5f3c0a1b"))
    short(world, "0b6d41c8", DAY, "blog")
    world.write()
    first = ask.good("list", "--json", world=world)
    sessions = first.objects()
    ask.same("the sessions that there are", 2, len(sessions))
    for one in sessions:
        for name in WHOLE:
            ask.true(f"a whole number as {name}", type(one.get(name)) is int, one.get(name, "nothing"))
        for name in TOKENS:
            its = (one.get("tokens") or {}).get(name, "nothing")
            ask.true(f"a whole number as tokens.{name}", type(its) is int, its)
        for name in ("started", "ended"):
            its = one.get(name, "nothing")
            ask.true(f"a date with milliseconds and a Z as {name}", MOMENT.fullmatch(str(its)), its)
        for name in ("session", "project"):
            ask.true(f"a text as {name}", isinstance(one.get(name), str), one.get(name, "nothing"))
        for name in ("cost_usd", "cost_known_usd"):
            ask.true(f"a number as {name}", type(one.get(name)) in (int, float), one.get(name, "nothing"))
        ask.same("no_price", [], one.get("no_price", "nothing"))
    listed = next((one for one in sessions if one.get("session") == whole.id), {})
    found = ask.show(world, whole)
    for name in FIELDS:
        ask.same(f"{name} of `show`, as `list` says it", listed.get(name), found.get(name, "nothing"))
    again = ask.good("list", "--json", world=world)
    ask.true("the same answer to the same question", first.out == again.out, "another one")


@check(PETITION, "**`elapsed_ms`** va del primer tramo al final del último, y **`waiting_ms`** es lo que queda: `elapsed_ms - working_ms`.")
def the_time_of_a_session(ask):
    world = ask.world()
    one = two_rounds(world.session())
    world.write()
    expected = {
        "session": one.id,
        "project": "shop",
        "started": stamp(0),
        "ended": stamp(160),
        "elapsed_ms": 160_000,  # from 0 to 160 s
        "working_ms": 100_000,  # from 0 to 40, and from 100 to 160: 40 + 60
        "waiting_ms": 60_000,  # 160 - 100
        "rounds": 2,
        "agents": 0,
        "requests": 4,  # m1 has two lines, and m2, m3 and m4 one
        "broken_lines": 0,
        "cost_usd": 2.0,  # 4 x 0.50
    }
    ask.fields("list", expected, ask.list(world)[0])
    ask.fields("show", expected, ask.show(world, one))


@check(PETITION, "mis sesiones, de la más nueva a la más vieja")
def newest_first(ask):
    world = five_days(ask)
    newest = ["5a55a2b3", "3f44a2b3", "7d33a2b3", "1c22a2b3", "9e11a2b3"]  # days 9, 7, 5, 3 and 1
    ask.same("the order of the list", newest, starts(ask.list(world)))
    ask.same("the list with --limit 2", newest[:2], starts(ask.list(world, "--limit", "2")))
    text = ask.good("list", world=world).out
    ask.same("the order of the list for people", newest, sorted(newest, key=lambda start: text.find(start[:4])))


@check(PETITION, "Con `--project TEXTO`, `--since FECHA`, `--until FECHA` y `--limit N`.")
def only_some(ask):
    world = five_days(ask)
    # No session is of the day of `--until`, because nobody has said whether that day counts.
    for words, expected in [
        (["--project", "blog"], ["3f44a2b3", "1c22a2b3"]),  # days 7 and 3
        (["--project", "lo"], ["3f44a2b3", "1c22a2b3"]),  # a part of the name: only `blog` has it
        (["--since", "2026-12-03"], ["5a55a2b3", "3f44a2b3", "7d33a2b3", "1c22a2b3"]),  # days 9, 7, 5 and 3
        (["--until", "2026-12-06"], ["7d33a2b3", "1c22a2b3", "9e11a2b3"]),  # days 5, 3 and 1
        (["--since", "2026-12-04", "--until", "2026-12-08"], ["3f44a2b3", "7d33a2b3"]),  # days 7 and 5
        (["--since", "2026-12-02", "--until", "2026-12-08", "--project", "shop"], ["7d33a2b3"]),  # day 5
        (["--limit", "1", "--project", "shop"], ["7d33a2b3"]),  # the newest of those, and not the newest if it is one
        (["--limit", "1", "--until", "2026-12-06"], ["7d33a2b3"]),
    ]:
        ask.same(f"the list with {' '.join(words)}", expected, starts(ask.list(world, *words)))
    nobody = ask.good("list", "--json", "--project", "nobody-has-this", world=world, codes=(0, 1))
    ask.same("a list of nothing", [], nobody.objects())
    # And `cost` has the same ones.
    found = ask.cost(world, "project", "--since", "2026-12-04", "--until", "2026-12-08")
    ask.same("the projects between two dates", ["blog", "shop"], sorted(found))  # days 7 and 5
    ask.same("the requests of `shop` between them", 1, found.get("shop", {}).get("requests"))  # the one of day 1 is out
    found = ask.cost(world, "model", "--project", "blog")
    ask.same("the requests of `blog`", [2], [one.get("requests") for one in found.values()])  # days 3 and 7, one each
    # The newest one is also the dearest and the first by its name, so whoever counts groups in place of sessions says
    # the same.
    world = ask.world()
    short(world, "1c22a2b3", 0, "shop", requests=1)
    short(world, "9e11a2b3", DAY, "blog", requests=3)
    world.write()
    found = ask.cost(world, "project", "--limit", "1")
    ask.same("the requests with --limit 1", {"blog": 3}, {key: one.get("requests") for key, one in found.items()})


@check(FORMAT, "El nombre de la carpeta no dice bien la ruta (`/home/ana/shop` y `/home/ana-shop` dan la misma): el proyecto sale del campo `cwd` de las líneas.")
def the_project(ask):
    world = ask.world()
    # Two places whose folder has the same name, and one that JSON does not write as it is.
    one, other = world.session("5f3c0a1b", "ana/shop"), world.session("6a4d1b2c", "ana-shop")
    third = world.session("7b5e2c3d", 'añil "tienda"')
    for place, session in enumerate((one, other, third)):
        session.main.typed(place * HOUR)
        session.main.says(place * HOUR + 10, "m1", "text")
    world.write()
    if one.folder != other.folder:
        raise Wrong("the exam itself is wrong: those folders should be the same")
    expected = {one.id: "shop", other.id: "ana-shop", third.id: 'añil "tienda"'}
    ask.same("the projects", expected, {its.get("session"): its.get("project") for its in ask.list(world)})


@check(PETITION, "de dónde se leen; si no se dice, la de Claude Code de este ordenador")
def the_folder_of_this_computer(ask):
    home = ask.place.fresh("another-home")
    world = World(home / ".claude")
    one = two_rounds(world.session())
    world.write()
    found = ask.list(None, env={"HOME": str(home)})
    ask.same("the sessions of ~/.claude/projects", [one.id], [its.get("session") for its in found])
    # And with --from only those of there.
    other = ask.world()
    short(other, "0b6d41c8", 0)
    found = ask.list(other.write(), env={"HOME": str(home)})
    ask.same("the sessions of --from", ["0b6d41c8"], starts(found))
    # Where Claude Code has never been, there is nothing to say, or it could not. That is no reason to crash.
    answer = ask.run("list", env={"HOME": str(ask.place.fresh("empty-home"))})
    ask.true("a quiet end where there is no ~/.claude", not answer.crashed, answer.how)


@check(FORMAT, "no cuentan para nada de lo que se pide")
def what_does_not_count(ask):
    world = ask.world()
    one = world.session()
    main = one.main
    # What says nothing of the time has times from before and after.
    main.line(-HOUR, "system", subtype="local_command", content=said("system"))
    main.line(-HOUR, "something-new", nobody={"knows": [said("other")]})
    two_rounds(one)
    # What a tool gets and gives can look like a line.
    fake = {"id": "msg_fake", "role": "assistant", "model": "claude-fake-1", "content": [], "usage": usage()}
    line = {"type": "assistant", "timestamp": stamp(HOUR), "sessionId": one.id, "message": fake}
    block = {"type": "tool_use", "id": one.tool("w1"), "name": "Write", "input": line}
    message = {**fake, "id": one.message("m4"), "model": "claude-opus-5-6", "content": [block], "new": {"a": None}}
    main.line(160, "assistant", effort="medium", message=message, another=[1, {"b": 2}])
    answer = {"type": "tool_result", "tool_use_id": one.tool("w1"), "content": encode(line).decode()}
    main.line(160, "user", message={"role": "user", "content": [answer]}, toolUseResult=line)
    main.line(HOUR, "system", subtype="turn_duration", durationMs=5)
    main.line(HOUR, "attachment", attachment={"type": "file", "filename": f"{PARENTS}/zqattachment", "content": said("attachment")})
    main.line(HOUR, "queue-operation", operation="enqueue", content=said("queue"))
    world.write()
    # And other files, next to those that count.
    folder = world.path(one).parent
    extra = {
        f"{one.id}/tool-results/zqkept.txt": said("kept").encode(),
        f"{one.id}/tool-results/toolu_02.jsonl": encode(line),
        f"{one.id}/subagents/notes.txt": said("kept").encode(),
        "memory/MEMORY.md": said("kept").encode(),
        "sessions-index.json": encode({"entries": [{"firstPrompt": said("ask"), "fullPath": f"{PARENTS}/zqkept"}]}),
    }
    for name, content in extra.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
    found = ask.list(world)
    ask.same("the sessions", [one.id], [its.get("session") for its in found])
    # All as if nothing of that were there: see `the_time_of_a_session`.
    expected = {"started": stamp(0), "ended": stamp(160), "elapsed_ms": 160_000, "working_ms": 100_000, "rounds": 2}
    expected |= {"agents": 0, "requests": 4, "broken_lines": 0, "cost_usd": 2.0, "no_price": []}
    ask.fields("list", expected, found[0])


@check(PETITION, "de qué proyecto, cuándo, cuánto duró, cuánto de eso trabajó Claude y cuánto me esperó a mí, cuántos agentes hubo y cuánto costó")
def for_people(ask):
    world = ask.world()
    one = together(world.session())
    world.write()
    text = ask.good("list", world=world).out
    ask.true("the project in the list for people", "shop" in text, text)
    ask.true("when it was, on December 1 at 10:00, in the list for people", FIRST_DAY.search(text), text)
    for what, ms in [("elapsed", 120_000), ("working", 90_000), ("waiting", 30_000)]:  # see `only_once` in check_times
        ask.true(f"{ms // 1000} s {what} in the list for people", says_time(text, ms), text)
    ask.true("3.00 dollars in the list for people", says_money(text, 3.0), text)  # 6 requests x 0.50
    # Whoever wants to see one has to know how it is called.
    known = next((one.id[:size] for size in range(len(one.id), 3, -1) if one.id[:size] in text), None)
    if ask.true("the id of the session, or how it begins, in the list for people", known, text):
        text = ask.good("show", known, world=world).out
        for name in ("Look for the slow test", "Read the old notes", "Agent", "Read"):
            ask.true(f"{name!r} in what `show` says for people", name[:10] in text, text)
        for what, ms, requests in [("the first agent", 30_000, 2), ("the second one", 50_000, 1), ("the main one", 90_000, 3)]:
            ask.true(f"{ms // 1000} s of {what} in what `show` says for people", says_time(text, ms), text)
            ask.true(f"{requests / 2:.2f} dollars of {what} in what `show` says for people", says_money(text, requests / 2), text)
            ask.true(f"tokens of {what} in what `show` says for people", says_tokens(text, requests), text)
    text = ask.good("cost", "--by", "agent", world=world).out
    for name, requests in [("main", 3), ("general-purpose", 2), ("Explore", 1)]:  # each one x 0.50
        row = "\n".join(line for line in text.splitlines() if name in line)
        ask.true(f"{requests / 2:.2f} dollars next to {name}", says_money(row, requests / 2), text)
        ask.true(f"the tokens next to {name}", says_tokens(row, requests), text)


def five_days(ask):
    """Sessions at noon of days 1, 3, 5, 7 and 9, each with one request. Their files changed in the opposite order."""
    world = ask.world()
    for start, day, project in [
        ("9e11a2b3", 1, "shop"),
        ("1c22a2b3", 3, "blog"),
        ("7d33a2b3", 5, "shop"),
        ("3f44a2b3", 7, "blog"),
        ("5a55a2b3", 9, "añil tienda"),
    ]:
        short(world, start, (day - 1) * DAY + 2 * HOUR, project)
    return world.write()


def starts(sessions):
    return [str(one.get("session"))[:8] for one in sessions]
