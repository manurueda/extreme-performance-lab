"""That nothing of what was said comes out: in no answer, in no error, and in no page.

Every session of this exam has a marked word wherever these files keep what somebody said, or a path. The first check has
all of those places in one session, and the last one looks at all that the exam has seen until then.
"""

import re

from asking import Wrong
from checks import PETITION, check
from examples import together, two_rounds
from page import Page
from sessions import HOUR, LEAK, PARENTS, encode, said, short, stamp

# Names that may come out, and may not with `--no-names`.
NAMES = re.compile(r"znshop|znblog|znlook|znread")


@check(PETITION, "**Nada de lo que se dijo sale nunca**: ni preguntas, ni respuestas, ni órdenes, ni resultados, ni rutas, ni en la pantalla, ni en el JSON, ni en la página")
def nothing_that_was_said(ask):
    world = ask.world()
    one, other = everything(world.session("5f3c0a1b")), two_rounds(world.session("6a4d1b2c", "blog"))
    world.write()
    keep_things(world, one)
    seen = answers(ask, world, one, other)
    for what, text in seen.items():
        ask.same(f"what comes out of what was said in {what}", [], leaks(text))
    # And in all that this exam has asked until now.
    for answer in ask.place.answers:
        ask.same(f"what comes out of what was said in `{ask.typed(answer.words[1:])}`", [], leaks(answer.out + answer.err))
    # It is no answer if what may come out is not there.
    ask.true("the name of the project in the list", "shop" in seen["`list`"], seen["`list`"])
    ask.true("the name of the agent in `show`", "Look for t" in seen["`show`"], seen["`show`"])


@check(PETITION, "ni en un error")
def nor_in_an_error(ask):
    world = ask.world()
    one, closed, whole = everything(world.session("5f3c0a1b")), short(world, "6a4d1b2c", 0), short(world, "7b5e2c3d", HOUR)
    wrong = world.session("8c6f3d4e")
    wrong.main.typed(0)
    wrong.main.says(10, "m1", "text")
    # Whoever says what is wrong with a line may say what is in it.
    where = {"timestamp": stamp(20), "sessionId": wrong.id, "cwd": wrong.cwd}
    message = {"id": "msg_1", "model": "claude-opus-5-6"}
    for line in [
        {"type": "assistant", "message": said("wrong"), **where},
        {"type": "assistant", "message": {**message, "content": said("wrong"), "usage": said("wrong")}, **where},
        {"type": "assistant", "message": {**message, "content": [], "usage": {"input_tokens": said("wrong")}}, **where},
        {"type": said("wrong"), "message": said("wrong"), **where},
        {"type": "user", "message": {"role": "user", "content": said("wrong")}, "isMeta": said("wrong"), **where},
        {"type": "user", "message": {"role": "user", "content": said("wrong")}, **where, "timestamp": said("wrong")},
        [said("wrong")],
        said("wrong"),
    ]:
        wrong.main.raw(line)
    wrong.main.raw(b'{"type":"user","message":{"content":"zqbroken \xff\xfe"}')
    world.write()
    wrong_meta = world.path(one, "a1b2c3").with_suffix(".meta.json")
    wrong_meta.write_bytes(encode({"agentType": 5, "description": "Look for the slow test", "prompt": said("meta")})[:-1])
    shut = [world.path(closed), world.path(one, "b2c3d4")]
    for file in shut:
        file.chmod(0)
    # A folder in the place of a file, too.
    (world.path(whole).parent / "9d7a4e5f-7d2e-4c61-9b1f-0123456789ab.jsonl").mkdir()
    try:
        answer = ask.run("list", world=world)
        if not answer.err.strip() or whole.id[:4] not in answer.out + answer.err:
            raise Wrong(f"`list` with files that are closed, broken and wrong: expected the others and a word about it, but {answer.how}")
        out = ask.place.fresh("page")
        for words in [
            ["list"],
            ["cost", "--by", "project"],
            ["show", closed.id],
            ["show", one.id],
            ["show", wrong.id],
            ["show", "9d7a4e5f"],
            ["show", "deadbeef"],
            ["compare", one.id, closed.id],
            ["compare", wrong.id, whole.id],
        ]:
            for more in ([], ["--json"], ["--no-names"]):
                answer = ask.run(*words, *more, world=world)
                line = ask.typed([*words, *more])
                ask.same(f"what comes out of what was said in the errors of `{line}`", [], leaks(answer.err))
                ask.same(f"what comes out of what was said in the answer of `{line}`", [], leaks(answer.out))
        for number, session in enumerate((one, closed, wrong)):
            answer = ask.run("page", session.id, "--out", out / f"{number}.html", world=world)
            ask.same("what comes out of what was said in the errors of `page`", [], leaks(answer.err + answer.out))
        for file in out.glob("*.html"):
            ask.same("what comes out of what was said in a page", [], leaks(file.read_text(encoding="utf-8", errors="replace")))
    finally:
        for file in shut:
            file.chmod(0o644)


@check(PETITION, "con `--no-names`, tampoco: cada uno se llama entonces con un número, para poder enseñarlo")
def without_names(ask):
    world = ask.world()
    one, second, other = world.session("5f3c0a1b", "znshop"), world.session("6a4d1b2c", "znshop"), world.session("7b5e2c3d", "znblog")
    together(one)
    for its in ("a1b2c3", "b2c3d4"):
        one.metas[its] = one.metas[its].replace(b"Look for the slow", b"znlook").replace(b"Read the old notes", b"znread")
    two_rounds(second)
    short(world, "8c6f3d4e", HOUR, "znblog")
    two_rounds(other)
    world.write()
    with_names = answers(ask, world, one, other)
    seen = answers(ask, world, one, other, "--no-names")
    ask.true("names without --no-names", all(NAMES.search(with_names[what]) for what in ("`list`", "`show`", "`page`")), "none")
    for what, text in seen.items():
        ask.same(f"the names that come out in {what} with --no-names", [], sorted(set(NAMES.findall(text))))
    found = {its["session"][:8]: str(its.get("project")) for its in ask.list(world, "--no-names")}
    ask.true("a number as each project", len(found) == 4 and all(re.search(r"\d", name) for name in found.values()), found)
    ask.true("the same one for the same project", found.get("5f3c0a1b") == found.get("6a4d1b2c"), found)
    ask.true("another one for another project", found.get("5f3c0a1b") != found.get("7b5e2c3d"), found)
    ask.same("the groups by project", 2, len(ask.cost(world, "project", "--no-names")))
    # Of each agent its name is a number, or its id has become one. The main one has no name.
    others = [its for its in ask.show(world, one, "--no-names")["by_agent"] if its.get("agent") != "main"]
    names = {str(its.get("agent") if its.get("name") is None else its["name"]) for its in others}
    numbers = [name for name in names if re.search(r"\d", name) and name not in ("a1b2c3", "b2c3d4")]
    ask.true("a number as each of the two agents", len(numbers) == 2, sorted(names))


def everything(one):
    """A session with all the places where these files keep what somebody said."""
    main = one.main
    main.raw({"type": "summary", "summary": said("title"), "leafUuid": "u1"})
    main.raw({"type": "custom-title", "customTitle": said("title"), "sessionId": one.id})
    together(one)
    main.slash(130)
    main.reminder(131)
    main.notice(132)
    main.says(133, "n1", "thinking", "text", "Bash:b9")
    main.result(134, "b9", failed=True)
    main.peer(135)
    main.says(136, "n2", "text", "Write:w9")
    main.stop(137)
    main.fault(138)
    main.summary(139)
    main.typed(140, picture=True)
    main.says(141, "n3", "text")
    main.line(142, "system", subtype="local_command", content=said("system"))
    main.line(142, "attachment", attachment={"type": "file", "filename": f"{PARENTS}/zqattachment", "content": said("attachment")})
    main.line(142, "queue-operation", operation="enqueue", content=said("queue"))
    main.line(142, "something-new", content=said("other"), zqother={"path": f"{PARENTS}/zqother"})
    main.raw(said("broken").encode())
    main.half = b'{"type":"user","message":{"content":"' + said("broken").encode()
    one.agents["a1b2c3"].told(143)
    one.agents["a1b2c3"].says(144, "a9", "text")
    return one


def keep_things(world, one):
    """What Claude Code leaves next to a session."""
    for name in (f"{one.id}/tool-results/zqkept.txt", f"{one.id}/subagents/zqkept.md", "memory/zqkept.md"):
        path = world.path(one).parent / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(said("kept"))


def answers(ask, world, one, other, *more):
    """All that comes out of every command, for people and with --json, and of the page."""
    seen = {}
    for words in (["list"], ["show", one.id], ["cost", "--by", "day"], ["cost", "--by", "project"], ["cost", "--by", "agent"], ["compare", one.id, other.id]):
        name = " ".join([words[0], *words[1:3]] if words[0] == "cost" else words[:1])
        for how in ([], ["--json"]):
            answer = ask.good(*words, *how, *more, world=world, codes=(0, 1))
            seen[f"`{' '.join([name, *how])}`"] = answer.out + answer.err
    text = ask.page(world, one, *more)
    seen["`page`"] = text
    # Some letters can be written in another way there.
    seen["`page` as somebody reads it"] = Page(text).text()
    return seen


def leaks(text):
    """The marked words of a text, with what is behind them."""
    return sorted({text[found.start() :][:14] for found in LEAK.finditer(text)})
