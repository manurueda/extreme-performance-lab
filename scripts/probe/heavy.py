"""How long cc-past takes, and how much memory, with a lot of invented sessions. The program is the first word."""
import json
import os
import subprocess
import sys
import tempfile

from world import DAY, START, iso, prices_toml

PROGRAM = sys.argv[1]
MODELS = ["claude-opus-5-6", "claude-haiku-5-5", "claude-mystery-1"]


def line(session, at, request, model=MODELS[0], pad=0, agent=False):
    usage = {"input_tokens": 3, "output_tokens": 90, "cache_read_input_tokens": 50_000, "cache_creation_input_tokens": 700,
             "cache_creation": {"ephemeral_5m_input_tokens": 700, "ephemeral_1h_input_tokens": 0}}
    message = {"id": f"msg_{request:024}", "role": "assistant", "model": model, "usage": usage,
               "content": [{"type": "text", "text": "x" * pad}]}
    return json.dumps({"type": "assistant", "uuid": f"u{request}", "timestamp": iso(START + at), "sessionId": session,
                       "cwd": "/home/somebody/shop", "isSidechain": agent, "message": message}) + "\n"


def person(session, at):
    return json.dumps({"type": "user", "timestamp": iso(START + at), "sessionId": session, "cwd": "/home/somebody/shop",
                       "promptSource": "typed", "message": {"role": "user", "content": "said"}}) + "\n"


def measure(what, place, words):
    words = [PROGRAM] + words + ["--from", os.path.join(place, "projects"), "--prices", os.path.join(place, "prices.toml")]
    with open(os.path.join(place, "out"), "wb") as out, open(os.path.join(place, "err"), "wb") as err:
        began = os.times().elapsed
        child = subprocess.Popen(words, stdout=out, stderr=err)
        _, status, usage = os.wait4(child.pid, 0)
        took = os.times().elapsed - began
    print(f"  {what}: {took:.2f} s, {usage.ru_maxrss / 1024:.0f} MB, ended with {os.waitstatus_to_exitcode(status)}, "
          f"{os.path.getsize(os.path.join(place, 'out'))} bytes", flush=True)


def fresh():
    place = tempfile.mkdtemp()
    folder = os.path.join(place, "projects", "-home-somebody-shop")
    os.makedirs(folder)
    with open(os.path.join(place, "prices.toml"), "w") as file:
        file.write(prices_toml())
    return place, folder


def short_lines():
    place, folder = fresh()
    with open(os.path.join(folder, "aaaaaaaa.jsonl"), "w") as file:
        written = 0
        number = 0
        while written < 200_000_000:
            if number % 50 == 0:
                written += file.write(person("aaaaaaaa", number * 1000))
            written += file.write(line("aaaaaaaa", number * 1000 + 500, number, MODELS[number % 3], 150))
            number += 1
    print(f"== one session with {written / 1e6:.0f} MB in {number} short lines")
    for words in [["list"], ["show", "aaaaaaaa", "--json"], ["cost"], ["cost", "--by", "agent"], ["cost", "--by", "model", "--since", "2026-12-02"],
                  ["compare", "aaaaaaaa", "aaaaaaaa"]]:
        measure(" ".join(words), place, words)
    return place


def chain():
    place, folder = fresh()
    lines, sessions, number = [], 120, 0
    total = 0
    for at in range(sessions):
        id = f"{at:08x}"
        lines.append(person(id, at * DAY // 10))
        for one in range(40):
            lines.append(line(id, at * DAY // 10 + one * 20_000 + 500, number))
            lines.append(person(id, at * DAY // 10 + one * 20_000 + 10_000))
            number += 1
        with open(os.path.join(folder, id + ".jsonl"), "w") as file:
            total += file.write("".join(lines))
    print(f"== {sessions} sessions, each one goes on with the one before: {total / 1e6:.0f} MB")
    for words in [["list"], ["list", "--since", "2026-12-04"], ["cost"], ["cost", "--since", "2026-12-04", "--until", "2026-12-04"]]:
        measure(" ".join(words), place, words)


def closed():
    place, folder = fresh()
    sessions, agents = 300, 100
    for at in range(sessions):
        id = f"{at:08x}"
        with open(os.path.join(folder, id + ".jsonl"), "w") as file:
            file.write(person(id, at * 1000) + line(id, at * 1000 + 500, at))
        inside = os.path.join(folder, id, "subagents")
        os.makedirs(inside)
        for number in range(agents):
            path = os.path.join(inside, f"agent-{number:04x}.jsonl")
            open(path, "w").close()
            os.chmod(path, 0)
    print(f"== {sessions} sessions, each one with {agents} agents that cannot be read")
    for words in [["list", "--json"], ["list"], ["list", "--limit", "300"], ["cost"], ["cost", "--json"]]:
        measure(" ".join(words), place, words)


if __name__ == "__main__":
    for look in [short_lines, chain, closed]:
        look()
