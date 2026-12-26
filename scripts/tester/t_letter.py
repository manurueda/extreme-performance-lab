"""The words of the request, one by one, where the clock goes back or somebody writes in the middle."""

from kit import *

A = "aaaa1111-0000-4000-8000-000000000001"


def shown(file, *agents):
    world = World()
    world.session(A, file)
    for id, lines, about in agents:
        world.agent(A, id, lines, about)
    return world.json("show", A)[0]


part("`working_ms` of an agent is the sum of its stretches")
# It works from 0 to 600. Somebody sets the clock 300 s back. It works for 600 s more, that the clock calls 360 to 960.
one = shown(File().person(0).wrote(600, "m1").person(360).wrote(960, "m2"))
main = one["by_agent"][0]
print("  two stretches of 600 s:", {"stretches": main["stretches"], "working_ms": main["working_ms"]}, "session", {k: one[k] for k in ("elapsed_ms", "working_ms", "waiting_ms")})
eq("the sum of its stretches", main["working_ms"], 1_200_000)
eq("of the session, nothing twice", one["working_ms"], 960_000)

part("a stretch ends with the last line before the next message")
one = shown(File().person(0).wrote(20, "m1", tool=("t1", "Bash")).result(15, "t1").wrote(18, "m2"))
print("  M0 W20 A15 W18:", one["working_ms"], one["ended"])

part("the time of a tool when the clock goes back")
one = shown(File().person(0).wrote(20, "m1", tool=("t1", "Bash")).result(15, "t1").wrote(30, "m2"))
print("  asked at 20 and answered at 15:", one["by_tool"])

part("an agent that somebody sent behind while the main one waited for it")
one = shown(File().person(0).wrote(5, "m1", tool=("t1", "Agent")).result(20, "t1").wrote(22, "m2").notice(61).wrote(65, "m3"),
            ("a1", File(T0, "a1").task(5.1).wrote(60, "x1"), meta("zqname a", "t1")))
print("  main waited from 5 to 20, and the agent went on until 60:", [(p["agent"], (moment(p["started"]) - T0) / 1000, p["ms"] / 1000) for p in one["path"]])

part("an agent that was stopped and has no result")
one = shown(File().person(0).wrote(5, "m1", tool=("t1", "Agent")).user(20, [{"type": "text", "text": "[Request interrupted by user for tool use]"}]).person(30).wrote(33, "m2"),
            ("a1", File(T0, "a1").task(5.1).wrote(19, "x1"), meta("zqname a", "t1")))
print("  main asked at 5 and nobody answered, the agent worked until 19:", [(p["agent"], (moment(p["started"]) - T0) / 1000, p["ms"] / 1000) for p in one["path"]], one["working_ms"], one["by_tool"])

part("half of a line, and the other half 2 ms later")
import threading
import time

world = World()
wrong = 0
for turn in range(300):
    line = File().wrote(5, "m2", tokens=(1, 1, 0, 0, 0)).text().replace(SAID, "x" * 200_000, 1).encode()
    path = world.session(A, File().person(0).wrote(1, "m1").text().encode() + b"")
    out = open(path, "ab", buffering=0)

    def work():
        for _ in range(12):
            out.write(line[: len(line) // 2])
            time.sleep(0.002)
            out.write(line[len(line) // 2 :])

    thread = threading.Thread(target=work)
    thread.start()
    row = world.json("list")[0]
    thread.join()
    out.close()
    wrong += row["broken_lines"] > 0
print(f"  {wrong} of 300 answers say that a line is broken")
done()
