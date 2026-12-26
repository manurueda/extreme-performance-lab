#!/usr/bin/env python3
"""Shapes of 200 MB that nobody has measured yet: limits_large.py PROGRAM FOLDER [SHAPE...].

It is not part of what is delivered. All is made up. For each shape and each command it says the seconds and the most memory,
and whether the requests and the tokens are those that were written.
"""

import json
import os
import shutil
import signal
import subprocess
import sys
import time

PROGRAM, FOLDER = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
MB = 1 << 20
SIZE = 200 * MB
ID = "5f3c2a1b-0000-4000-8000-0000000000e1"
START = 1_796_119_200_000
PRICES = "[claude-opus-5-6]\ninput = 4.0\noutput = 20.0\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n"
USAGE = '"usage":{"input_tokens":12,"output_tokens":100,"cache_read_input_tokens":18000,"cache_creation_input_tokens":900,"cache_creation":{"ephemeral_5m_input_tokens":400,"ephemeral_1h_input_tokens":500}}'
SECONDS = {}


def moment(ms):
    whole, part = divmod(START + ms, 1000)
    if whole not in SECONDS:
        if len(SECONDS) > 100_000:
            SECONDS.clear()
        SECONDS[whole] = time.strftime("%Y-%m-%dT%H:%M:%S.", time.gmtime(whole))
    return f"{SECONDS[whole]}{part:03}Z"


def person(ms, said="and now this other thing, if you can", cwd=True):
    where = '"cwd":"/home/ana/shop",' if cwd else ""
    return f'{{"type":"user","timestamp":"{moment(ms)}",{where}"sessionId":"{ID}","promptSource":"typed","message":{{"role":"user","content":"{said}"}}}}\n'


def answer(ms, id, block='{"type":"text","text":"it is done"}', model="claude-opus-5-6", cwd=True):
    where = '"cwd":"/home/ana/shop",' if cwd else ""
    return f'{{"type":"assistant","timestamp":"{moment(ms)}",{where}"sessionId":"{ID}","effort":"medium","message":{{"id":"msg_{id:024x}","role":"assistant","model":"{model}","content":[{block}],{USAGE}}}}}\n'


def result(ms, call, said="ok"):
    return f'{{"type":"user","timestamp":"{moment(ms)}","cwd":"/home/ana/shop","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_{call:024x}","content":"{said}"}}]}}}}\n'


def use(call, name="Bash"):
    return f'{{"type":"tool_use","id":"toolu_{call:024x}","name":"{name}","input":{{}}}}'


class Shape:
    """Where a shape is written, and what there is in it."""

    def __init__(self, name):
        self.folder = f"{FOLDER}/{name}"
        self.project = f"{self.folder}/projects/-home-ana-shop"
        self.requests, self.sessions, self.first, self.once = 0, 1, ID, None
        os.makedirs(f"{self.project}/{ID}/subagents")

    def main(self, session=ID):
        return open(f"{self.project}/{session}.jsonl", "w", 1 << 20)

    def agent(self, id, launch=None, parent=None):
        name = f"{self.project}/{ID}/subagents/agent-a{id:06x}"
        with open(f"{name}.meta.json", "w") as file:
            about = {"agentType": "Explore", "description": f"Look for case {id}"}
            if launch is not None:
                about["toolUseId"] = f"toolu_{launch:024x}"
            if parent is not None:
                about["parentAgentId"] = f"a{parent:06x}"
            json.dump(about, file)
        return open(f"{name}.jsonl", "w", 1 << 16)


def rounds(shape):
    """A person who writes a short thing, and a short answer, all the time."""
    with shape.main() as file:
        turn = size = 0
        while size < SIZE:
            size += file.write(person(turn * 9_000) + answer(turn * 9_000 + 5_000, turn))
            turn += 1
        shape.requests = turn


def far(shape):
    """A person who writes a short thing every hour, for thirty years."""
    with shape.main() as file:
        turn = size = 0
        while size < SIZE:
            size += file.write(person(turn * 3_600_000) + answer(turn * 3_600_000 + 5_000, turn))
            turn += 1
        shape.requests = turn


def clock(shape):
    """Four lines, of 1970, of 2026 and of the year 9999."""
    with shape.main() as file:
        file.write(answer(0, 1).replace(moment(0), "1970-01-01T00:00:00.000Z") + person(0) + answer(5_000, 2) + answer(0, 3).replace(moment(0), "9999-12-30T00:00:00.000Z"))
        shape.requests = 3


def small(shape):
    """A session of everyday, for how long it takes to begin."""
    with shape.main() as file:
        for turn in range(40):
            file.write(person(turn * 60_000) + answer(turn * 60_000 + 5_000, turn))
        shape.requests = 40


def typed(shape):
    """Only what a person writes."""
    with shape.main() as file:
        turn = size = 0
        while size < SIZE:
            size += file.write(person(turn * 9_000))
            turn += 1
        file.write(answer(turn * 9_000, 1))
        shape.requests = 1


def pairs(shape):
    """A call and its result, all the time."""
    with shape.main() as file:
        file.write(person(0))
        turn = size = 0
        while size < SIZE:
            size += file.write(answer(turn * 900, turn, use(turn)) + result(turn * 900 + 300, turn))
            turn += 1
        shape.requests = turn


def agents(shape, count):
    """Many agents at once, and the main one that launched them."""
    each = SIZE // count
    with shape.main() as file:
        file.write(person(0))
        for number in range(count):
            file.write(answer(1_000 + number * 10, number, use(number, "Agent")))
        for number in range(count):
            with shape.agent(number, number) as one:
                size = one.write(result(1_000 + number * 10, 1 << 40).replace("tool_result", "text"))
                turn = 0
                while size < each:
                    turn += 1
                    size += one.write(answer(2_000 + number * 10 + turn * 700, (number + 1 << 32) + turn, use((number + 1 << 32) + turn)))
                shape.requests += turn
            file.write(result(3_000 + number * 10 + turn * 700, number))
        file.write(answer(10_000_000, 1 << 60))
        shape.requests += count + 1


def agents2000(shape):
    """2,000 agents of 100 KB."""
    agents(shape, 2_000)


def agents20000(shape):
    """20,000 agents of 10 KB."""
    agents(shape, 20_000)


def crowd(shape):
    """1,000 agents in the background that work in short pieces while the person goes on writing."""
    with shape.main() as file:
        file.write(person(0))
        for number in range(1_000):
            file.write(answer(1_000 + number, number, use(number, "Agent")) + result(1_100 + number, number))
        for turn in range(60_000):
            file.write(person(10_000 + turn * 5_000) + answer(12_000 + turn * 5_000, (1 << 40) + turn))
        shape.requests = 61_000
    for number in range(1_000):
        with shape.agent(number, number) as one:
            one.write(result(1_050 + number, 1 << 40).replace("tool_result", "text"))
            for turn in range(130):
                one.write(answer(2_000 + number + turn * 2_300_000, (number + 1 << 32) + turn))
                one.write(f'{{"type":"user","isMeta":true,"timestamp":"{moment(3_000 + number + turn * 2_300_000)}","message":{{"content":"go on"}}}}\n')
            shape.requests += 130


def deep(shape):
    """An agent that launches another one that launches another one, 5,000 times, and all of them wait."""
    count = 5_000
    with shape.main() as file:
        file.write(person(0) + answer(10, 1, use(0, "Agent")) + result(9_000_000, 0) + answer(9_000_100, 2))
    shape.requests = 2
    pad = "x" * (SIZE // count - 2_500)
    for number in range(count):
        with shape.agent(number, number, number - 1 if number else None) as one:
            one.write(f'{{"type":"user","timestamp":"{moment(20 + number * 10)}","message":{{"content":"{pad}"}}}}\n')
            one.write(answer(25 + number * 10, (1 << 32) + number, use(number + 1, "Agent")) + result(8_999_000 - number * 10, number + 1) + answer(8_999_005 - number * 10, (1 << 40) + number))
            shape.requests += 2


def sessions(shape, count):
    """Many small sessions."""
    os.rmdir(f"{shape.project}/{ID}/subagents")
    os.rmdir(f"{shape.project}/{ID}")
    each = SIZE // count
    for number in range(count):
        id = f"{number * 2654435761 % (1 << 32):08x}-0000-4000-8000-{number:012x}"
        shape.first = id
        with open(f"{shape.project}/{id}.jsonl", "w") as file:
            size, turn = file.write(person(number * 60_000)), 0
            while size < each:
                turn += 1
                size += file.write(answer(number * 60_000 + turn * 500, (number + 1 << 32) + turn))
            shape.requests += turn
    shape.sessions = count


def sessions5000(shape):
    """5,000 sessions of 40 KB."""
    sessions(shape, 5_000)


def sessions40000(shape):
    """40,000 sessions of 5 KB."""
    sessions(shape, 40_000)


def chain(shape):
    """A session of 5 MB that somebody goes on with 40 times: each one has a copy of all of the one before."""
    os.rmdir(f"{shape.project}/{ID}/subagents")
    os.rmdir(f"{shape.project}/{ID}")
    text, turn = [], 0
    for number in range(40):
        for _ in range(260):
            text.append(person(turn * 9_000) + answer(turn * 9_000 + 5_000, turn))
            turn += 1
        shape.first = f"{number:08x}-0000-4000-8000-000000000001"
        with open(f"{shape.project}/{shape.first}.jsonl", "w") as file:
            file.writelines(text)
    # The first one has 260 requests, the second one 520, and so on. Together they are only those of the last one.
    shape.sessions, shape.requests, shape.once = 40, 260 * 40 * 41 // 2, turn


def lines(shape, files, each, length):
    """Lines of so many bytes in several files that are read at once."""
    said = "it is long " * (length // 11)
    for number in range(files):
        with shape.main() if number == 0 else shape.agent(number) as file:
            file.write(person(0) if number == 0 else f'{{"type":"user","timestamp":"{moment(number)}","message":{{"content":"go"}}}}\n')
            for turn in range(each):
                call = (number << 32) + turn
                file.write(answer(100 + turn * 100, call, use(call)) + result(150 + turn * 100, call, said))
            shape.requests += each


def lines5(shape):
    """8 files with 5 lines of 5 MB each."""
    lines(shape, 8, 5, 5 * MB)


def lines25(shape):
    """8 files with a line of 25 MB each."""
    lines(shape, 8, 1, 25 * MB)


def lines31(shape):
    """8 files with a line of 31 MB each."""
    lines(shape, 8, 1, 31 * MB)


def names(shape):
    """Short lines with names that have more than 100 letters."""
    model, tool = "arn:aws:bedrock:us-east-1:123456789012:application-inference-profile/" + "m" * 40, "mcp__" + "t" * 110
    with shape.main() as file:
        turn = size = 0
        while size < SIZE:
            size += file.write(answer(turn * 900, turn, use(turn, tool), model))
            turn += 1
        shape.requests = turn


def models(shape):
    """60,000 requests, each one of a model of its own: 30 MB."""
    with shape.main() as file:
        for turn in range(60_000):
            file.write(answer(turn * 900, turn, model=f"model-{turn}"))
    shape.requests = 60_000


def nowhere(shape):
    """Short lines that never say in which folder it was."""
    with shape.main() as file:
        turn = size = 0
        while size < SIZE:
            size += file.write(answer(turn * 900, turn, cwd=False))
            turn += 1
        shape.requests = turn


def quotes(shape):
    """Results that are all quotes and new lines, as code is when it goes inside of JSON."""
    said = '\\"\\n' * (MB // 4)
    with shape.main() as file:
        for turn in range(SIZE // MB):
            file.write(answer(turn * 900, turn, use(turn)) + result(turn * 900 + 300, turn, said))
        shape.requests = SIZE // MB


def words(shape):
    """What a tool answered, as a list of numbers and short words."""
    said = ",".join('{"a":1,"b":[true,null,"x"]}' for _ in range(MB // 28))
    with shape.main() as file:
        for turn in range(SIZE // MB):
            file.write(answer(turn * 900, turn, use(turn)))
            file.write(f'{{"type":"user","timestamp":"{moment(turn * 900 + 300)}","toolUseResult":[{said}],"message":{{"content":[{{"type":"tool_result","tool_use_id":"toolu_{turn:024x}"}}]}}}}\n')
        shape.requests = SIZE // MB


def snapshots(shape):
    """Lines that count for nothing, and have a time and a folder."""
    with shape.main() as file:
        file.write(answer(0, 1))
        line = f'{{"type":"system","timestamp":"{moment(5)}","cwd":"/home/ana/shop","content":"a"}}\n'
        file.write(line * (SIZE // len(line)))
        shape.requests = 1


def letters(shape):
    """Lines of 1 MB of bytes that are no letter."""
    with shape.main() as file:
        file.write(answer(0, 1))
        shape.requests = 1
    with open(f"{shape.project}/{ID}.jsonl", "ab") as file:
        for _ in range(SIZE // MB):
            file.write(b'{"type":"user","message":{"content":"' + b"\xff" * MB + b'"}}\n')


def blank(shape):
    """Only new lines."""
    with shape.main() as file:
        file.write(answer(0, 1))
        for _ in range(SIZE // MB):
            file.write("\n" * MB)
        shape.requests = 1


def around(shape):
    """A small session among 200,000 files that are not of anybody."""
    with shape.main() as file:
        file.write(answer(0, 1))
        shape.requests = 1
    os.makedirs(f"{shape.project}/{ID}/tool-results")
    for number in range(100_000):
        open(f"{shape.project}/{ID}/tool-results/toolu_{number}.txt", "w").close()
        open(f"{shape.project}/{ID}/subagents/x{number}.txt", "w").close()


def closed(shape):
    """10,000 sessions that cannot be read."""
    sessions(shape, 10_000)
    for name in os.listdir(shape.project):
        os.chmod(f"{shape.project}/{name}", 0)
    shape.requests, shape.sessions = 0, 0


ALONE = """
import os, sys, time
began = time.monotonic()
_, status, used = os.wait4(os.posix_spawn(sys.argv[1], sys.argv[1:], os.environ), 0)
seconds = time.monotonic() - began
most = used.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
print(f"\\n[{os.waitstatus_to_exitcode(status)}, {seconds}, {most}]", file=sys.stderr)
"""


def run(words, most=60):
    """What it says, how it ended, the seconds and the most memory. A small process starts it, for Linux counts the memory
    of whoever starts a program as if it were of the program."""
    with open(f"{FOLDER}/said", "wb") as said:
        env = {"PATH": "/usr/bin:/bin", "HOME": f"{FOLDER}/home", "TZ": "Europe/Madrid"}
        small = subprocess.Popen([sys.executable, "-I", "-S", "-c", ALONE, *words], stdout=said, stderr=subprocess.PIPE, env=env, start_new_session=True)
        try:
            _, aside = small.communicate(timeout=most)
        except subprocess.TimeoutExpired:
            os.killpg(small.pid, signal.SIGKILL)
            small.communicate()
            return None, most, 0, ""
    *aside, last = aside.decode(errors="replace").strip().splitlines()
    code, seconds, memory = json.loads(last)
    return code, seconds, memory, " ".join(aside).strip()


SHAPES = (small, clock, rounds, far, typed, pairs, agents2000, agents20000, crowd, deep, sessions5000, sessions40000, chain, lines5, lines25, lines31, names, models, nowhere, quotes, words, snapshots, letters, blank, around, closed)


def main():
    os.makedirs(FOLDER, exist_ok=True)
    with open(f"{FOLDER}/prices.toml", "w") as file:
        file.write(PRICES)
    print(f"{os.cpu_count()} processors")
    asked = sys.argv[3:]
    for make in SHAPES:
        if asked and make.__name__ not in asked:
            continue
        shape = Shape(make.__name__)
        since = time.monotonic()
        make(shape)
        took = time.monotonic() - since
        size = sum(os.path.getsize(os.path.join(path, name)) for path, _, names in os.walk(shape.folder) for name in names)
        print(f"{make.__name__}: {make.__doc__.strip()} {size / MB:.0f} MB, {shape.requests} requests (made in {took:.0f} s)")
        base = ["--from", f"{shape.folder}/projects", "--prices", f"{FOLDER}/prices.toml"]
        page = f"{FOLDER}/page.html"
        orders = [["list", "--json"], ["list", "--no-names"], ["cost", "--json"], ["show", shape.first], ["show", shape.first, "--json"], ["page", shape.first, "--out", page]]
        if make in (small, rounds, pairs, agents2000, sessions5000, sessions40000, chain):
            orders += [["show", shape.first, "--no-names"], ["compare", shape.first, shape.first], ["cost", "--by", "project", "--since", "2026-12-02"]]
        for words in orders:
            code, seconds, memory, aside = run([PROGRAM, *words, *base])
            said = os.path.getsize(f"{FOLDER}/said")
            notes = []
            if code is None:
                notes.append("IT DOES NOT END")
            elif code != 0 and shape.requests:
                notes.append(f"ENDS WITH {code}")
            if code is not None and (seconds > 5 or memory > 200 * MB):
                notes.append("TOO MUCH")
            if words[:2] in (["list", "--json"], ["cost", "--json"]) and code == 0:
                with open(f"{FOLDER}/said") as file:
                    rows = [json.loads(line) for line in file]
                found = sum(one["requests"] for one in rows)
                right = shape.once if shape.once and words[0] == "cost" else shape.requests
                if found != right or sum(one["tokens"]["output"] for one in rows) != 100 * right:
                    notes.append(f"SAYS {found} REQUESTS")
                if words[0] == "list" and len(rows) != shape.sessions:
                    notes.append(f"SAYS {len(rows)} SESSIONS")
            if words[0] == "page" and code == 0:
                notes.append(f"the page has {os.path.getsize(page) / MB:.1f} MB")
            print(f"  {' '.join(one for one in words[:4] if one not in (page, shape.first)):42} {seconds:7.2f} s {memory / MB:6.0f} MB, says {said / MB:.1f} MB {', '.join(notes)} {aside[:100]}")
            sys.stdout.flush()
        shutil.rmtree(shape.folder)


if __name__ == "__main__":
    main()
