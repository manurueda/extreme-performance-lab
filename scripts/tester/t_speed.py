"""How long it takes and how much memory, with the program that people would use, and 200 MB in shapes that nobody has measured.

    t_speed.py PROGRAM FOLDER [SHAPE...]
"""

import os
import shutil
import subprocess
import sys
import time

from kit import PRICES, T0, stamp

PROGRAM, FOLDER = os.path.abspath(sys.argv[1]), sys.argv[2]
SIZE = 200_000_000
SESSION = "5f3c0000-0000-4000-8000-0000000000e1"
COMMON = '"timestamp":"%s","sessionId":"' + SESSION + '","cwd":"/home/ana/shop","isSidechain":false,"version":"2.1.358"'
PERSON = '{"type":"user","uuid":"u-%d",' + COMMON + ',"promptSource":"typed","message":{"role":"user","content":"zqsaid"}}\n'
TASK = '{"type":"user","uuid":"u-%d",' + COMMON + ',"message":{"role":"user","content":"zqsaid"}}\n'
WROTE = ('{"type":"assistant","uuid":"a-%d",' + COMMON + ',"effort":"medium","message":{"id":"msg_01AbCdEfGhIjKlMnOpQr%s%d","role":"assistant","model":"claude-opus-5-6","content":[%s],"stop_reason":"tool_use",'
         '"usage":{"input_tokens":3,"output_tokens":200,"cache_read_input_tokens":50000,"cache_creation_input_tokens":700,"cache_creation":{"ephemeral_5m_input_tokens":0,"ephemeral_1h_input_tokens":700}}}}\n')
USE = '{"type":"tool_use","id":"toolu_01AbCdEfGhIjKlMn%s%d","name":"%s","input":{"command":"zqsaid"}}'
TEXT = '{"type":"text","text":"zqsaid"}'
RESULT = '{"type":"user","uuid":"r-%d",' + COMMON + ',"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_01AbCdEfGhIjKlMn%s%d","content":"%s"}]}}\n'


def turns(out, who, limit, begin, large="ok", step=2000, name="Bash", start=TASK):
    """Calls and their results, one after another, until so many bytes."""
    at, n, wrote = begin, 0, out.write(start % (0, stamp(begin)))
    while wrote < limit:
        n += 1
        wrote += out.write(WROTE % (n, stamp(at + 500), who, n, USE % (who, n, name)))
        wrote += out.write(RESULT % (n, stamp(at + 1500), who, n, large))
        at += step
    return at


def main_file(folder, id=SESSION):
    os.makedirs(folder, exist_ok=True)
    return open(os.path.join(folder, id + ".jsonl"), "w")


def agent_file(folder, name, parent=None, call=None):
    inside = os.path.join(folder, SESSION, "subagents")
    os.makedirs(inside, exist_ok=True)
    with open(os.path.join(inside, f"agent-{name}.meta.json"), "w") as out:
        out.write('{"agentType":"Explore","description":"Part %s"%s%s}' % (name, f',"parentAgentId":"{parent}"' if parent else "", f',"toolUseId":"{call}"' if call else ""))
    return open(os.path.join(inside, f"agent-{name}.jsonl"), "w")


def tiny(folder):
    with main_file(folder) as out:
        turns(out, "m", SIZE // 4, T0, start=PERSON)
    for n in range(150):
        with agent_file(folder, f"a{n:03}") as out:
            turns(out, f"a{n:03}", SIZE * 3 // 4 // 150, T0 + 1000 + n * 7)


def talk(folder):
    """A person who writes all the time: a round for each answer."""
    with main_file(folder) as out:
        wrote = n = 0
        while wrote < SIZE:
            n += 1
            wrote += out.write(PERSON % (n, stamp(T0 + n * 3000)))
            wrote += out.write(WROTE % (n, stamp(T0 + n * 3000 + 900), "m", n, TEXT))


def lines_of_50(folder):
    with main_file(folder) as out:
        out.write(PERSON % (0, stamp(T0)))
        for n in range(1, 5):
            out.write(WROTE % (n, stamp(T0 + n * 5000), "m", n, USE % ("m", n, "Bash")))
            out.write(RESULT % (n, stamp(T0 + n * 5000 + 900), "m", n, "x" * (SIZE // 4)))


def one_line(folder):
    with main_file(folder) as out:
        out.write(PERSON % (0, stamp(T0)))
        out.write(RESULT % (1, stamp(T0 + 900), "m", 1, "x" * SIZE))
        out.write(WROTE % (2, stamp(T0 + 5000), "m", 2, TEXT))


def lines_of_60_quoted(folder):
    r"""What was said has a \n or a \" every few letters."""
    with main_file(folder) as out:
        out.write(PERSON % (0, stamp(T0)))
        for n in range(1, 5):
            out.write(WROTE % (n, stamp(T0 + n * 5000), "m", n, USE % ("m", n, "Bash")))
            out.write(RESULT % (n, stamp(T0 + n * 5000 + 900), "m", n, 'a\\n\\"' * (SIZE // 4 // 5)))


def sessions(folder):
    for n in range(2000):
        with main_file(folder, f"{n:08x}-0000-4000-8000-0000000000e1") as out:
            turns(out, f"s{n:04}", SIZE // 2000, T0 + n * 60_000, "x" * 3000, start=PERSON)


def agents(folder):
    with main_file(folder) as out:
        turns(out, "m", SIZE // 10, T0, "x" * 3000, start=PERSON)
    for n in range(1000):
        with agent_file(folder, f"a{n:04}") as out:
            turns(out, f"a{n:04}", SIZE * 9 // 10 // 1000, T0 + 1000 + n * 777, "x" * 3000)


def chain(folder):
    """150 agents, each one launched by the one before."""
    with main_file(folder) as out:
        turns(out, "m", SIZE // 10, T0, "x" * 300, start=PERSON)
    for n in range(150):
        with agent_file(folder, f"a{n:04}", f"a{n - 1:04}" if n else None, f"toolu_01AbCdEfGhIjKlMn{f'a{n - 1:04}' if n else 'm'}1") as out:
            turns(out, f"a{n:04}", SIZE * 9 // 10 // 150, T0 + 1000 + n * 777, "x" * 300)


def messages(folder):
    """150 agents that get a message all the time, each one at another moment: as many stretches as there can be."""
    with main_file(folder) as out:
        turns(out, "m", SIZE // 10, T0, start=PERSON)
    for one in range(150):
        with agent_file(folder, f"a{one:03}") as out:
            wrote, n = out.write(TASK % (0, stamp(T0 + one))), 0
            while wrote < SIZE * 9 // 10 // 150:
                n += 1
                at = T0 + n * 2000 + one * 13
                wrote += out.write(WROTE % (n, stamp(at + 700 + one), f"a{one:03}", n, TEXT))
                wrote += out.write(TASK.replace('"message"', '"isMeta":true,"message"') % (n, stamp(at + 1500)))


def rounds(folder):
    """The same, in 20 MB."""
    global SIZE
    SIZE //= 10
    talk(folder)
    SIZE *= 10


SHAPES = {"tiny": tiny, "talk, 20 MB": rounds, "talk": talk, "50 MB lines": lines_of_50, "50 MB, quoted": lines_of_60_quoted, "one line": one_line, "2000 sessions": sessions, "1000 agents": agents, "chain": chain, "messages": messages}


ALONE = """
import os, sys, time
to = [(os.POSIX_SPAWN_OPEN, 1, "/dev/null", os.O_WRONLY, 0o644), (os.POSIX_SPAWN_OPEN, 2, "/dev/null", os.O_WRONLY, 0o644)]
began = time.monotonic()
child = os.posix_spawn(sys.argv[1], sys.argv[1:], os.environ, file_actions=to)
_, status, used = os.wait4(child, 0)
print(time.monotonic() - began, used.ru_maxrss, os.waitstatus_to_exitcode(status))
"""


def run(words):
    """By a small process of its own: the most memory of a child counts what whoever started it had."""
    said = subprocess.run([sys.executable, "-I", "-c", ALONE, PROGRAM, *words], capture_output=True, text=True, check=True).stdout.split()
    return float(said[0]), int(said[1]) * (1024 if sys.platform == "linux" else 1) / 1e6, int(said[2])


def main():
    os.makedirs(FOLDER, exist_ok=True)
    prices = os.path.join(FOLDER, "prices.toml")
    with open(prices, "w") as out:
        out.write(PRICES)
    page = os.path.join(FOLDER, "page.html")
    for name in sys.argv[3:] or SHAPES:
        folder = os.path.join(FOLDER, "projects")
        SHAPES[name](os.path.join(folder, "-home-ana-shop"))
        size = sum(os.path.getsize(os.path.join(where, file)) for where, _, files in os.walk(folder) for file in files)
        lines = subprocess.run(["bash", "-c", f"find {folder} -name '*.jsonl' -print0 | xargs -0 cat | wc -l"], capture_output=True, text=True).stdout.strip()
        print(f"{name}: {size / 1e6:.0f} MB, {int(lines):,} lines", flush=True)
        session = SESSION if name != "2000 sessions" else "00000000-0000-4000-8000-0000000000e1"
        for words in (["list"], ["show", session], ["show", session, "--json"], ["cost", "--by", "agent"], ["page", session, "--out", page]):
            subprocess.run(["bash", "-c", "sync; echo 3 | sudo -n tee /proc/sys/vm/drop_caches > /dev/null 2>&1"])
            all_ = [run([*words, "--from", folder, "--prices", prices]) for _ in range(3)]
            over = "   OVER" if any(s >= 5 or m >= 200 for s, m, _ in all_) else ""
            more = f"   the page has {os.path.getsize(page) / 1e6:.1f} MB" if words[0] == "page" and os.path.exists(page) else ""
            print(f"   {words[0] + (' --json' if '--json' in words else ''):12} without anything in memory {all_[0][0]:5.2f} s, then {all_[1][0]:5.2f} {all_[2][0]:5.2f} s   {max(m for _, m, _ in all_):4.0f} MB   code {all_[0][2]}{over}{more}", flush=True)
            if words[0] == "page" and os.path.exists(page):
                os.unlink(page)
        shutil.rmtree(folder)


main()
