#!/usr/bin/env python3
"""Files that nobody has by accident, and what cc-past takes with each one: raros.py PROGRAM PRICES FOLDER.

There is no limit that anybody asked for here. It has to end, and to say what it could not read. Ends with 1 if it does not.
"""

import importlib.util
import os
import sys

here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("medir", os.path.join(here, "medir.py"))
medir = importlib.util.module_from_spec(spec)
spec.loader.exec_module(medir)

MB = 1 << 20
GOOD = b'{"type":"assistant","timestamp":"2026-12-01T10:00:00.000Z","message":{"id":"m1","model":"claude-opus-5-6","content":[%s]}}\n'


def sparse(file):
    file.truncate(1 << 40)


def noise(file):
    for _ in range(200):
        file.write(os.urandom(MB))


def blank(file):
    file.write(b"\n" * (200 * MB))


def small(file):
    file.write(b"{}\n" * (200 * MB // 3))


def alone(file):
    file.write(b'{"type":"' + b"a" * (200 * MB))


def deep(file):
    for _ in range(6):
        file.write(b'{"message":' + b"[" * (15 * MB) + b"]" * (15 * MB) + b"}\n")


def blocks(file):
    for _ in range(6):
        file.write(GOOD % b",".join([b"{}"] * (10 * MB)))


def calls(file):
    file.write(GOOD % b",".join([b'{"type":"tool_use"}'] * (31 * MB // 20)))


def names(file):
    for turn in range(200_000):
        file.write(GOOD % (b'{"type":"tool_use","id":"c%d","name":"tool number %d of somebody"}' % (turn, turn)))


def slashes(file):
    file.write(b'{"type":"summary","cwd":"%s"}\n' % (b"/ " * (15 * MB)) * 6)


def works(file):
    file.write(GOOD % b"" + b'{"type":"assistant"}\n' * (200 * MB // 21))


def main():
    program, prices, folder = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), sys.argv[3]
    print(f"{'file':8} {'s':>7} {'most MB':>8}  what it says")
    for make in (sparse, noise, blank, small, alone, deep, blocks, calls, names, slashes, works):
        project = os.path.join(folder, make.__name__, "-x")
        os.makedirs(project)
        with open(os.path.join(project, "aaaa.jsonl"), "wb") as file:
            make(file)
        words = [program, "list", "--json", "--from", os.path.dirname(project), "--prices", prices]
        seconds, most, said, aside = medir.run(words, False)
        print(f"{make.__name__:8} {seconds:7.2f} {most / MB:8.0f}  {aside[:120]} {said.strip()[-260:]}")
        sys.stdout.flush()
        os.remove(os.path.join(project, "aaaa.jsonl"))


if __name__ == "__main__":
    main()
