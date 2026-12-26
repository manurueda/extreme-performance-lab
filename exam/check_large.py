"""How long it takes with a file of 200 MB, and how much memory. Only the machine of GitHub says it, with `--release`."""

import functools
import json
import sys
from pathlib import Path

from asking import Answer, Asking, Wrong, end, start
from checks import PETITION, check
from sessions import said

SIZE, SECONDS, MEMORY = 200_000_000, 5, 200
# Starts a program and says how long it took and how much memory it had at most. It is another process, and a small one,
# because the system counts for a program also what the one that started it had.
WATCH = """
import json, os, sys, time
nowhere = os.open(os.devnull, os.O_WRONLY)
began = time.monotonic()
child = os.posix_spawnp(sys.argv[1], sys.argv[1:], os.environ, file_actions=[(os.POSIX_SPAWN_DUP2, nowhere, 1)])
_, status, used = os.wait4(child, 0)
took = time.monotonic() - began
# macOS says it in bytes, and Linux in KiB.
size = used.ru_maxrss / (1048576 if sys.platform == "darwin" else 1024)
print(json.dumps({"code": os.waitstatus_to_exitcode(status), "seconds": took, "mib": size}))
"""
ROUNDS, STEPS = 100, 260


@check(PETITION, "200 MB en menos de 5 segundos")
def fast(ask):
    seen, wrong = measured(ask.place)
    ask.wrong += wrong
    ask.note = ", ".join(f"{name} {its['seconds']:.2f} s" for name, its in seen.items())
    for name, its in seen.items():
        ask.true(f"less than {SECONDS} s for `{name}` with 200 MB", its["seconds"] < SECONDS, f"{its['seconds']:.2f} s")


@check(PETITION, "y con menos de 200 MB de memoria")
def small(ask):
    seen, wrong = measured(ask.place)
    ask.wrong += wrong
    ask.note = ", ".join(f"{name} {its['mib']:.0f} MiB" for name, its in seen.items())
    for name, its in seen.items():
        ask.true(f"less than {MEMORY} MiB for `{name}` with 200 MB", its["mib"] < MEMORY, f"{its['mib']:.0f} MiB")


@functools.cache
def measured(place):
    """What each command took, and what is wrong with its answers. It is asked once, for both checks."""
    ask = Asking(place)
    try:
        return measure(ask), ask.wrong
    except Wrong as wrong:
        return {}, [*ask.wrong, str(wrong)]


def measure(ask):
    """The best time of three and the most memory of each command."""
    # First whether this knows how to look: a program that keeps 100 MiB and sleeps for a moment.
    its = watch(ask, [sys.executable, "-I", "-S", "-c", "import time; kept = b'x' * (100 << 20); time.sleep(0.3)"])
    if not (100 < its["mib"] < 150 and 0.3 < its["seconds"] < 3):
        raise Wrong(f"the exam itself is wrong: a program with 100 MiB that takes 0.3 s has {its['mib']:.0f}, and takes {its['seconds']:.2f}")
    ask.good("--help", prices=False)
    world = ask.world()
    one = world.session()
    world.write()
    size = write_large(one, world.path(one))
    if not SIZE <= size < 1.01 * SIZE:
        raise Wrong(f"the exam itself is wrong: that file has {size} bytes")
    # Whoever is fast because it does not look is not fast. Each round has 260 requests with a tool and one more, a second
    # apart: 261 s and 261 requests. They begin 400 s one after another, and the last one ends at 99 x 400 + 261 s.
    expected = {
        "elapsed_ms": 39_861_000,
        "working_ms": 26_100_000,  # 100 x 261
        "waiting_ms": 13_761_000,
        "rounds": 100,
        "requests": 26_100,  # 100 x 261
        "broken_lines": 0,
        "cost_usd": 13_050.0,  # 26,100 x 0.50
    }
    found = ask.show(world, one, seconds=60)
    ask.fields("show", expected, found)
    ask.fields("list", expected, ask.list(world, seconds=60)[0])
    bash = next((its for its in found["by_tool"] if its["tool"] == "Bash"), {})
    ask.fields("Bash", {"calls": 26_000, "unfinished": 0, "total_ms": 13_000_000, "longest_ms": 500}, bash)
    if ask.wrong:
        raise Wrong("that is with 200 MB, so how long it took does not matter")
    page = ask.place.fresh("page") / "page.html"
    seen = {}
    for name, words in [
        ("list", ["list"]),
        ("show", ["show", one.id]),
        ("cost", ["cost", "--by", "day"]),
        ("page", ["page", one.id, "--out", page]),
    ]:
        whole = ["cc-past", *words, "--from", world.projects, "--prices", ask.place.prices]
        times = [watch(ask, whole) for _ in range(3)]
        if any(its["code"] for its in times):
            raise Wrong(f"`{name}` with 200 MB: expected that it ends with 0, got {[its['code'] for its in times]}")
        seen[name] = {"seconds": min(its["seconds"] for its in times), "mib": max(its["mib"] for its in times)}
    return seen


def watch(ask, words):
    """How a command ends, how long it takes and how much memory it has at most."""
    command = [sys.executable, "-I", "-S", "-c", WATCH, *map(str, words)]
    answer = Answer(words, *end(start(command, ask.place.here, ask.place.env), 60))
    if answer.code != 0:
        raise Wrong(f"with 200 MB, expected that `{Path(words[0]).name} {words[1]}` ends, but {answer.how}")
    return json.loads(answer.out)


def write_large(one, path):
    """A session as those of a long day: most lines are small, some results have kilobytes, and a few 5 MB."""
    main, size = one.main, 0
    code = "    let name = \"%s\";\n    if name.is_empty() { return Err(\"nothing — sin nombre\"); }\n" % said("result")
    with path.open("wb") as file:
        for number in range(ROUNDS):
            begins = number * 400
            main.typed(begins)
            for step in range(1, STEPS + 1):
                tool = f"b{number}-{step}"
                main.says(begins + step, f"m{number}-{step}", f"Bash:{tool}")
                # Twenty of 5 MB, one of each seven with 9 kB, and the others with little.
                place = number * STEPS + step
                text = code * (5_000_000 // len(code) if place % 1300 == 0 else 100 if place % 7 == 0 else 2)
                content = [{"type": "tool_result", "tool_use_id": one.tool(tool), "content": text}]
                main.line(begins + step + 0.5, "user", message={"role": "user", "content": content})
                size += pour(main, file)
            main.says(begins + STEPS + 1, f"m{number}", "text")
            size += pour(main, file)
        # What is missing is of a kind that counts for nothing.
        while size < SIZE:
            main.line(0, "attachment", attachment={"type": "file", "content": code * 1000})
            size += pour(main, file)
    return size


def pour(log, file):
    """Writes the lines that there are, and forgets them."""
    text = b"".join(line + b"\n" for line in log.lines)
    log.lines.clear()
    return file.write(text)


