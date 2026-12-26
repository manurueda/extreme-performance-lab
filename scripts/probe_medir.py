#!/usr/bin/env python3
"""Invents large sessions of Claude Code and measures what each command of cc-past takes with them.

    medir.py PROGRAM PRICES FOLDER [--only large,agents,short,many] [--commands list,numbers,show,cost,page] [--times 3]

It writes the sessions in FOLDER, that has to be new, and starts the program with the disk cold (if `sudo -n` lets it) and
warm. For each command it says the seconds and the most memory that it had, and it ends with 1 if one takes more than
5 seconds or 200 MB, or if what `list` and `cost` say is not what is in the files. Nothing here is of anybody: all is made up.
"""

import argparse
import json
import os
import random
import subprocess
import sys
import time

MB = 1 << 20
MOST_SECONDS, MOST_BYTES = 5.0, 200 * MB
START = 1_796_119_200_000  # 2026-12-01T10:00:00.000Z
MODELS = ["claude-opus-5-6", "claude-sonnet-5-6"]
TOOLS = ["Bash", "Read", "Edit", "Grep", "Write", "mcp__browser__screenshot"]
# What was said: quotes, new lines, and letters that are not of English, as in any real file.
WORDS = 'let total = "año"; // qué\n\tif (a < b) { return \\"x\\"; }\n— 你好 🚀 the slow test of the cart '


def moment(ms):
    whole, part = divmod(START + ms, 1000)
    return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(whole)) + f".{part:03}Z"


class Text:
    """Pieces of a long invented text, already written as JSON, of about so many bytes."""

    def __init__(self, seed):
        self.random = random.Random(seed)
        self.pool = json.dumps(WORDS * 400, ensure_ascii=False)[1:-1]
        # A piece begins where no escape is cut: after a space that has no bar before it.
        self.starts = [at + 1 for at in range(1, len(self.pool) // 2) if self.pool[at] == " " and self.pool[at - 1] != "\\"]

    def of(self, size):
        if size > len(self.pool) // 4:
            text = self.pool * (size // len(self.pool) + 1)
        else:
            text = self.pool[self.random.choice(self.starts):]
        text = text[:size]
        return text[: text.rfind(" ")] if " " in text else "a" * size


class Session:
    """The lines of one agent, and what there is in them."""

    def __init__(self, path, session, agent=None, project="shop", brief=False):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        self.file = open(path, "w", encoding="utf-8")
        self.session, self.agent, self.project = session, agent, project
        self.lines = self.requests = self.output = 0
        self.ms, self.turn, self.brief = 0, 0, brief

    def line(self, kind, more):
        self.lines += 1
        self.ms += 200
        side = "true" if self.agent else "false"
        whose = f',"agentId":"{self.agent}"' if self.agent else ""
        rest = "" if self.brief else f',"parentUuid":"{self.lines - 1:012x}","version":"2.1.358","gitBranch":"main"'
        self.file.write(
            f'{{"isSidechain":{side}{whose},"type":"{kind}",{more},'
            f'"uuid":"{self.session[:8]}-{self.lines:012x}","timestamp":"{moment(self.ms)}",'
            f'"cwd":"/home/ana/work/{self.project}","sessionId":"{self.session}"{rest}}}\n'
        )

    def person(self, text):
        self.line("user", f'"promptSource":"typed","message":{{"role":"user","content":"{text}"}}')

    def order(self, text):
        self.line("user", f'"message":{{"role":"user","content":"{text}"}}')

    def answer(self, request, block, model=0, new=True):
        output = 100 + self.lines % 400
        self.requests += new
        if new:
            self.output += output
            self.last = output
        usage = (
            f'{{"input_tokens":12,"output_tokens":{self.last},"cache_read_input_tokens":18000,'
            '"cache_creation_input_tokens":900,"cache_creation":{"ephemeral_5m_input_tokens":400,"ephemeral_1h_input_tokens":500}}'
        )
        self.line(
            "assistant",
            f'"effort":"medium","message":{{"id":"{request}","role":"assistant","model":"{MODELS[model]}",'
            f'"content":[{block}],"stop_reason":"tool_use","usage":{usage}}}',
        )

    def result(self, call, text):
        self.line(
            "user",
            f'"message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{call}","content":"{text}"}}]}},'
            f'"toolUseResult":{{"stdout":"{text[: len(text) // 4].rstrip(chr(92))}","interrupted":false}}',
        )

    def size(self):
        return self.file.tell()

    def close(self):
        self.file.close()


def work(one, text, until, low, high, longest=()):
    """Rounds of a person, an answer in three lines and its result, until the file is so large."""
    longest, left = until // (len(longest) + 1), list(longest)
    size, spread = one.size(), longest
    while size < until:
        one.turn += 1
        turn = one.turn
        request, call = f"msg_{one.session[:6]}{one.agent or 'main'}{turn:014x}", f"toolu_{one.agent or 'main'}{turn:016x}"
        if one.agent is None and turn % 25 == 1:
            one.person(text.of(200))
            one.ms += 60_000
        lengths = [text.random.randint(low, high) for _ in range(3)]
        one.answer(request, f'{{"type":"thinking","thinking":"{text.of(lengths[0])}","signature":"{"c2ln" * 60}"}}')
        one.answer(request, f'{{"type":"text","text":"{text.of(lengths[1] // 4)}"}}', new=False)
        tool = TOOLS[turn % len(TOOLS)]
        block = f'{{"type":"tool_use","id":"{call}","name":"{tool}","input":{{"command":"{text.of(lengths[1])}"}}}}'
        one.answer(request, block, new=False)
        if left and size > spread:
            lengths[2], spread = left.pop(), spread + longest
        one.result(call, text.of(lengths[2]))
        size = one.size()


def large(projects):
    """A session of 200 MB, with lines of 2 to 20 KB and ten of 5 MB."""
    one = Session(f"{projects}/-home-ana-work-shop/aaaa0001-0000-4000-8000-000000000001.jsonl", "aaaa0001-0000-4000-8000-000000000001")
    work(one, Text(1), 200 * MB, 2_000, 16_000, longest=[4 * MB] * 10)
    one.close()
    return [one], 0


def agents(projects):
    """50 MB, and 150 agents of 1 MB, of which three out of ten go in the background."""
    id = "bbbb0002-0000-4000-8000-000000000002"
    folder = f"{projects}/-home-ana-work-weather"
    main, text = Session(f"{folder}/{id}.jsonl", id, project="weather"), Text(2)
    all_of_them = [main]
    main.person(text.of(300))
    launched = 0
    while main.size() < 50 * MB or launched < 150:
        work(main, text, main.size() + 330_000, 500, 6_000)
        if launched == 150:
            continue
        launched += 1
        name, call = f"a{launched:06x}", f"toolu_launch{launched:04}"
        block = f'{{"type":"tool_use","id":"{call}","name":"Agent","input":{{"prompt":"{text.of(900)}"}}}}'
        main.answer(f"msg_launch{launched}", block)
        began = main.ms
        parent = f',"parentAgentId":"a{launched // 2:06x}"' if launched % 5 == 0 else ""
        with open_beside(folder, id, name) as beside:
            beside.write(
                f'{{"agentType":"{"Explore" if launched % 3 else "general-purpose"}","description":"Look for case {launched}",'
                f'"toolUseId":"{call}","spawnDepth":1{parent}}}'
            )
        one = Session(f"{folder}/{id}/subagents/agent-{name}.jsonl", id, name, project="weather")
        one.ms = began
        one.order(text.of(900))
        work(one, text, MB, 500, 6_000)
        one.close()
        all_of_them.append(one)
        if launched % 10 < 7:
            main.ms = one.ms
        main.result(call, text.of(500))
    main.close()
    return all_of_them, 150


def open_beside(folder, session, name):
    path = f"{folder}/{session}/subagents"
    os.makedirs(path, exist_ok=True)
    return open(f"{path}/agent-{name}.meta.json", "w", encoding="utf-8")


def short(projects):
    """200 MB in lines of 600 bytes, each one with its own request, and one out of three with a call."""
    id = "cccc0003-0000-4000-8000-000000000003"
    one, text = Session(f"{projects}/-home-ana-work-garden/{id}.jsonl", id, project="garden", brief=True), Text(3)
    one.person("go")
    while one.lines % 1000 or one.size() < 200 * MB:
        call = one.lines % 3 == 0
        block = f'{{"type":"text","text":"{text.of(60)}"}}'
        if call:
            block = f'{{"type":"tool_use","id":"toolu_{one.lines:024x}","name":"{TOOLS[one.lines % 6]}","input":{{}}}}'
        one.answer(f"msg_{one.lines:024x}", block)
    one.close()
    return [one], 0


def many(projects):
    """2 GB in 400 sessions of 40 projects, and one out of ten goes on with the one before."""
    text, all_of_them = Text(4), []
    for number in range(400):
        id = f"{number * 7919 % 65536:04x}{number:04x}-0000-4000-8000-000000000004"
        name = f"work-{number % 40}"
        one = Session(f"{projects}/-home-ana-{name}/{id}.jsonl", id, project=name)
        one.ms = number * 3_600_000
        work(one, text, 5 * MB, 500, 8_000)
        one.close()
        all_of_them.append(one)
    return all_of_them, 0


KINDS = {"large": large, "agents": agents, "short": short, "many": many}


def run(words, cold):
    """Seconds, bytes at most, what it answers, and what it says aside."""
    if cold:
        subprocess.run(["sudo", "-n", "sh", "-c", "sync; echo 3 > /proc/sys/vm/drop_caches"], check=True)
    # Linux counts the memory of whoever starts a program as if it were of the program, and this one has a lot. So a small
    # one starts it: what we measure is never less than its 10 MB.
    small = subprocess.run([sys.executable, "-I", "-S", "-c", ALONE, *words], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    *aside, last = small.stderr.decode(errors="replace").strip().splitlines()
    code, seconds, most = json.loads(last)
    if code != 0:
        sys.exit(f"{words[1:]} ended with {code}")
    return seconds, most, small.stdout.decode(), " ".join(aside).strip()


ALONE = """
import os, sys, time
began = time.monotonic()
_, status, used = os.wait4(os.posix_spawn(sys.argv[1], sys.argv[1:], os.environ), 0)
seconds = time.monotonic() - began
most = used.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
print(f"\\n[{os.waitstatus_to_exitcode(status)}, {seconds}, {most}]", file=sys.stderr)
"""


def can_be_cold():
    return sys.platform == "linux" and subprocess.run(["sudo", "-n", "true"], capture_output=True).returncode == 0


def main():
    options = argparse.ArgumentParser()
    options.add_argument("program")
    options.add_argument("prices")
    options.add_argument("folder")
    options.add_argument("--only", default="large,agents,short")
    options.add_argument("--commands", default="list,numbers,show,cost,page")
    options.add_argument("--times", type=int, default=3)
    options = options.parse_args()
    program, good, cold = os.path.abspath(options.program), True, can_be_cold()
    print(f"{os.cpu_count()} processors, {'the disk cold and warm' if cold else 'only with the disk warm'}")
    print(f"{'files':8} {'command':8} {'cold s':>8} {'warm s':>8} {'most MB':>8}")
    for kind in options.only.split(","):
        projects = os.path.join(os.path.abspath(options.folder), kind)
        os.makedirs(projects)
        files, launched = KINDS[kind](projects)
        size = sum(os.path.getsize(os.path.join(path, name)) for path, _, names in os.walk(projects) for name in names)
        sessions = len({one.session for one in files})
        requests, output = sum(one.requests for one in files), sum(one.output for one in files)
        lines = sum(one.lines for one in files)
        print(f"{kind}: {size / MB:.0f} MB, {lines} lines, {sessions} sessions, {launched} agents, {requests} requests")
        page = os.path.join(os.path.abspath(options.folder), f"{kind}.html")
        first = files[0].session
        for command in options.commands.split(","):
            words = {
                "list": ["list", "--json"],
                "numbers": ["list", "--json", "--no-names"],
                "show": ["show", first, "--json"],
                "cost": ["cost", "--by", "day", "--json"],
                "page": ["page", first, "--out", page],
            }[command]
            words = [program, *words, "--from", projects, "--prices", os.path.abspath(options.prices)]
            chilled = run(words, True) if cold else None
            warm = [run(words, False) for _ in range(options.times)]
            seconds = [one[0] for one in warm]
            most = max(one[1] for one in [*warm, *([chilled] if chilled else [])])
            slowest = max(*seconds, chilled[0] if chilled else 0)
            # What nobody asked a limit for is only measured.
            passes = kind == "many" or (slowest < MOST_SECONDS and most < MOST_BYTES)
            said = [json.loads(line) for line in warm[0][2].splitlines()] if command in ("list", "cost") else []
            if command in ("list", "cost"):
                found = sum(one["requests"] for one in said), sum(one["tokens"]["output"] for one in said)
                if found != (requests, output):
                    print(f"  {command} says {found} requests and tokens, and there are {(requests, output)}")
                    passes = False
            if command == "list" and len(said) != sessions:
                print(f"  list says {len(said)} sessions, and there are {sessions}")
                passes = False
            if command == "list" and sum(one["agents"] for one in said) != launched:
                print(f"  list says {sum(one['agents'] for one in said)} agents, and there are {launched}")
                passes = False
            if command == "list" and any(one["broken_lines"] or one["unread_files"] for one in said):
                print("  list says that something is broken")
                passes = False
            good &= passes
            frozen = f"{chilled[0]:8.2f}" if chilled else f"{'-':>8}"
            print(f"{kind:8} {command:8} {frozen} {sorted(seconds)[len(seconds) // 2]:8.2f} {most / MB:8.0f} {'' if passes else '  TOO MUCH'}")
            sys.stdout.flush()
    sys.exit(0 if good else 1)


if __name__ == "__main__":
    main()
