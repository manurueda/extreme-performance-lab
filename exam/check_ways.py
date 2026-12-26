"""How a program of the lab behaves: what it ends with, what goes where, and what it leaves behind."""

import os
import select
import signal
import subprocess
import time

from asking import PATIENCE, Wrong, look, start
from checks import ARCHITECTURE, PETITION, check
from examples import inside, together, two_rounds
from sessions import HOUR, short

COMMANDS = ("list", "show", "cost", "compare", "page")


@check(ARCHITECTURE, "2 if it could not (wrong arguments, a file that is not there)")
def how_it_ends(ask):
    world = ask.world()
    one = two_rounds(world.session())
    world.write()
    nowhere = ask.place.fresh("nothing") / "nowhere"
    for words, more in [
        (["nothing-like-that"], {}),
        (["show"], {"world": world}),
        (["compare", one.id], {"world": world}),
        (["cost", "--by", "colour"], {"world": world}),
        (["list", "--since", "not-a-date"], {"world": world}),
        (["list", "--limit", "many"], {"world": world}),
        (["list", "--from", nowhere], {}),
        (["list", "--from", nowhere, "--json"], {}),
        (["list"], {"world": world, "prices": nowhere}),
        (["show", "deadbeef"], {"world": world}),
        (["compare", one.id, "deadbeef"], {"world": world}),
        (["page", "deadbeef", "--out", nowhere.parent / "page.html"], {"world": world}),
    ]:
        answer, line = ask.run(*words, **more), ask.typed(words)
        ask.true(f"2 from `{line}`", answer.code == 2, answer.how)
        ask.true(f"nothing on standard output from `{line}`", not answer.out.strip(), answer.out)
        ask.true(f"the reason on standard error from `{line}`", answer.err.strip(), answer.err)
    ask.same("the files after a page that could not be", [], os.listdir(nowhere.parent))
    text = ask.good("--help", prices=False).out
    ask.same("the commands that --help names", list(COMMANDS), [name for name in COMMANDS if name in text])


@check(ARCHITECTURE, "**Standard output is the answer** and standard error is for whoever watches. With `--json` the answer is JSON, one object for each line.")
def what_goes_where(ask):
    world = ask.world()
    # A name can have anything. On a screen it is only text. And whoever cuts a long one does not cut a letter in two: these
    # have letters of three and of four bytes.
    one = together(world.session("5f3c0a1b"))
    for its, name in [("e5f6a7", "Red \x1b[31mletters\x07 here"), ("f6a7b8", "a" + "🔍🧪🧭🧹" * 20)]:
        agent = one.agent(its, "Explore", name, f"tool-of-{its}")
        agent.task(10)
        agent.says(12, its, "text")
    other = two_rounds(world.session("6a4d1b2c", "検索ページ" * 16))
    world.write()
    for words, objects in [
        (["list"], 2),
        (["show", one.id], 1),
        (["cost", "--by", "agent"], 3),  # main, general-purpose and Explore
        (["compare", one.id, other.id], 1),
    ]:
        codes = (0, 1) if words[0] == "compare" else (0,)
        found = ask.good(*words, "--json", world=world, codes=codes).objects()
        ask.same(f"the objects of `{words[0]} --json`", objects, len(found))
        text = ask.good(*words, world=world, codes=codes).out
        ask.true(f"an answer of `{words[0]}` for people", text.strip(), text)
        for sign, name in [("\x1b", "an escape code"), ("\x07", "a bell")]:
            ask.true(f"not {name} in what `{words[0]}` says for people", sign not in text, repr(text[max(0, text.find(sign) - 20) :][:60]))
    names = {its["agent"]: its["name"] for its in ask.show(world, one)["by_agent"]}
    ask.true("the name of that agent", "letters" in str(names.get("e5f6a7")), names.get("e5f6a7"))
    ask.page(world, one)


@check(ARCHITECTURE, "and 130 after Ctrl-C")
def somebody_has_enough(ask):
    world = ask.world()
    # Each one is a line of some 500 bytes, and what nobody reads has room for 65,536 before whoever writes has to wait.
    for number in range(400):
        short(world, f"{number:08x}", number * 60)
    world.write()
    words = ["cc-past", "list", "--json", "--limit", "100000", "--from", str(world.projects), "--prices", str(ask.place.prices)]
    # Nobody reads what it says, so it is still there when somebody presses Ctrl-C.
    process = begin(ask, words)
    try:
        time.sleep(0.5)
        if process.poll() is not None:
            raise Wrong(f"`list` of 400 sessions ended with {process.returncode} before anybody read what it said")
        process.send_signal(signal.SIGINT)
        time.sleep(0.5)
        _, err = process.communicate(timeout=PATIENCE)
        # Without a hand of its own on the signal, the system ends it, and a shell says 130 of that.
        ask.true("130 after Ctrl-C", process.returncode in (130, -signal.SIGINT), f"{process.returncode} {err.decode()[:100]}")
    except subprocess.TimeoutExpired:
        ask.true("130 after Ctrl-C", False, "it goes on")
    finally:
        process.kill()
        process.communicate()
    # And whoever only wants the first line, as `| head -1`.
    process = begin(ask, words)
    try:
        ask.true("a line to read", process.stdout.readline().strip(), "nothing")
        process.stdout.close()
        said = process.communicate(timeout=PATIENCE)[1].decode(errors="replace")
        code = process.returncode
        broken = code in (101, -signal.SIGABRT) or "panicked" in said or "Traceback" in said
        ask.true("a quiet end when nobody reads any more", not broken, f"it ends with {code} and says: {said[:120]}")
    except subprocess.TimeoutExpired:
        ask.true("an end when nobody reads any more", False, "it goes on")
    finally:
        process.kill()
        process.communicate()


def begin(ask, words):
    """Starts it, and waits until it has begun to say something."""
    try:
        process = start(words, ask.place.here, ask.place.env)
    except FileNotFoundError:
        raise Wrong("there is no cc-past in the PATH") from None
    if not select.select([process.stdout], [], [], PATIENCE)[0]:
        process.kill()
        process.communicate()
        raise Wrong(f"`list` of 400 sessions says nothing in {PATIENCE} s")
    return process


@check(PETITION, "Solo lee. No cambia, ni crea, ni borra nada en la carpeta de Claude Code.")
def it_only_reads(ask):
    world = ask.world()
    one, other = together(world.session("5f3c0a1b")), inside(world.session("6a4d1b2c"))
    closed = short(world, "7b5e2c3d", HOUR, "blog")
    one.main.half = b'{"type":"assi'
    world.write()
    world.path(closed).chmod(0)
    before = look(world.projects)
    for words in [["list"], ["show", one.id], ["cost", "--by", "day"], ["compare", one.id, other.id], ["show", closed.id]]:
        ask.run(*words, world=world)
        ask.run(*words, "--json", world=world)
    ask.page(world, one)
    ask.same("what changed in the folder of the sessions", [], changed(before, look(world.projects)))
    ask.same("the commands of this exam that changed something in such a folder", [], ask.place.touched)
    # It writes only inside of the lab, and the one of whoever has none is in one of these.
    home = [name for name in look(ask.place.home) if name not in (".", ".local") and not name.startswith((".local/share", "Library"))]
    ask.same("what this exam left in the home until now", [], home)
    ask.same("what it left in the folder where it was started", ["."], list(look(ask.place.here)))
    # All of this was a question about what there is, so nobody had to start Claude Code again.
    ask.true("that this exam never saw it start `claude`", not ask.place.launched.exists(), "it did")
    # And it works where nobody may write.
    expected = ask.good("list", "--json", world=world, codes=(0, 1, 2)).out
    folders = [world.projects, *(path for path in world.projects.rglob("*") if path.is_dir())]
    for folder in folders:
        folder.chmod(0o555)
    try:
        found = ask.good("list", "--json", world=world, codes=(0, 1, 2)).out
        ask.true("the same list from a folder where nobody may write", expected.strip() and found == expected, found)
    finally:
        for folder in folders:
            folder.chmod(0o755)
        world.path(closed).chmod(0o644)


def changed(before, after):
    """What is new, what is gone, and what is not as it was."""
    return sorted(name for name in before.keys() | after.keys() if before.get(name) != after.get(name))


