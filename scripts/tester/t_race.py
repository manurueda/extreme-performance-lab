"""Files that somebody is writing while the program reads them."""

import threading
import time

from kit import *

A = "aaaa1111-0000-4000-8000-000000000001"

part("a large line that ends while the program is reading")
# The file ends with the first half of a line, and the other half comes a moment later. Nothing of it is broken.
world = World()
start = File().person(0).wrote(1, "m1", tokens=(1, 1, 0, 0, 0), tool=("t1", "Read")).text()
last = File().result(5, "t1").text().rstrip("\n").replace(f"{SAID} result", "x" * 40_000_000)
after = File().wrote(6, "m2", tokens=(1, 1, 0, 0, 0)).text()
found = {}
for turn in range(40):
    wait = 0.002 * turn
    path = world.session(A, start + last[: len(last) // 2])
    rest = (last[len(last) // 2 :] + "\n" + after).encode()
    out = open(path, "ab", buffering=0)

    def finish():
        time.sleep(wait)
        out.write(rest)

    thread = threading.Thread(target=finish)
    thread.start()
    row = world.json("list")[0]
    thread.join()
    out.close()
    found.setdefault((row["broken_lines"], row["requests"]), []).append(round(wait * 1000))
for (broken, requests), waits in sorted(found.items()):
    print(f"  {broken} broken lines and {requests} requests: {len(waits)} of 40 times, when the rest came after {waits} ms")
quiet = world.json("list")[0]
print("  once nobody writes:", quiet["broken_lines"], "broken,", quiet["requests"], "requests")
ok("a line that is being written is not broken", not any(broken for broken, _ in found), "but it was")

part("somebody who writes all the time, as Claude Code does: a whole line each time")
for size in (2_000, 200_000, 3_000_000):
    world = World()
    path = world.session(A, File().person(0).text())
    stop, wrote = threading.Event(), [0]

    def work():
        n = 0
        with open(path, "ab", buffering=0) as out:
            while not stop.is_set() and out.tell() < 400_000_000:
                n += 1
                lines = File().wrote(n, f"m{n}", tokens=(1, 1, 0, 0, 0), tool=(f"t{n}", "Read")).result(n + 0.5, f"t{n}").lines
                out.write((lines[0] + "\n").encode())
                out.write((lines[1].replace(f"{SAID} result", "x" * size) + "\n").encode())
                wrote[0] = n
                time.sleep(0.001)

    thread = threading.Thread(target=work)
    thread.start()
    runs = wrong = 0
    until = time.time() + 12
    before = 0
    while time.time() < until:
        code, out, err = world.ask("list", "--json")
        row = json.loads(out)
        runs += 1
        wrong += row["broken_lines"] > 0
        ok("the requests only grow", row["requests"] >= before, (before, row["requests"]))
        before = row["requests"]
    stop.set()
    thread.join()
    print(f"  results of {size:>9,} bytes: {runs} times asked, {wrong} times it says that a line is broken; {wrote[0]} lines of each, and at the end {world.json('list')[0]['broken_lines']} broken")

part("sessions that go while it is reading")
world = World()
for n in range(300):
    world.session(f"{n:08x}-0000-4000-8000-000000000001", File(T0 + n * 1000).person(0).wrote(1, f"m{n}").text() + ("x" * 200_000 + "\n"))
import shutil

thread = threading.Thread(target=lambda: (time.sleep(0.02), shutil.rmtree(world.project)))
thread.start()
said = world.ask("list")
thread.join()
print("  ends with", said[0], "and", len(said[1].splitlines()), "lines")
print("\n".join("  ! " + line for line in said[2].splitlines()[-4:]))
done()
