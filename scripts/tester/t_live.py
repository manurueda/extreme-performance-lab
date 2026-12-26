"""A session that goes on while somebody asks: how often a line that is being written is said to be broken.

    t_live.py PROGRAM
"""

import multiprocessing
import time

import kit
from kit import *

kit.PROGRAM = os.path.abspath(sys.argv[1])
A = "aaaa1111-0000-4000-8000-000000000001"


def writer(path, size, pause, stop):
    """One call to the system for each line, as Node does, and a new file now and then so that it never gets large."""
    n = 0
    while not stop.is_set():
        with open(path + ".new", "wb", buffering=0) as out:
            os.rename(path + ".new", path)
            out.write(File().person(0).text().encode())
            for _ in range(40):
                n += 1
                lines = File().wrote(n, f"m{n}", tokens=(1, 1, 0, 0, 0), tool=(f"t{n}", "Read")).result(n + 0.5, f"t{n}").lines
                out.write((lines[0] + "\n").encode())
                out.write((lines[1].replace(f"{SAID} result", "x" * size) + "\n").encode())
                time.sleep(pause)
                if stop.is_set():
                    break


part("whole lines, one after another, by somebody else")
for size, pause in ((5_000_000, 0.0), (5_000_000, 0.02), (500_000, 0.005), (5_000, 0.0)):
    world = World()
    path = world.session(A, File().person(0).text())
    stop = multiprocessing.Event()
    other = multiprocessing.Process(target=writer, args=(path, size, pause, stop))
    other.start()
    runs = wrong = 0
    said = ""
    until = time.time() + 25
    while time.time() < until:
        code, out, err = world.ask("list", "--json")
        runs += 1
        if json.loads(out)["broken_lines"]:
            wrong += 1
            said = err.strip()
    stop.set()
    other.join()
    print(f"  lines of {size:>9,} bytes, {pause * 1000:.0f} ms between them: {wrong} of {runs} answers say that a line is broken. {said}")
