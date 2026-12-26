"""Pages for somebody to look at: pages.py FOLDER."""

from kit import *

TO = os.path.abspath(sys.argv[1])
os.makedirs(TO, exist_ok=True)
HERE = os.path.dirname(os.path.abspath(__file__))
A = "aaaa1111-0000-4000-8000-000000000001"


def write(world, session, name, *more, **env):
    code, out, err = world.ask("page", session, "--out", os.path.join(TO, name), *more, **env)
    print(f"  {name}: {code} {err.strip().splitlines()[-2:-1] or err}")


# The largest of some invented ones: 150 agents and 40 rounds.
world = World()
folder = os.path.join(world.root, "large")
subprocess.run([sys.executable, os.path.join(HERE, "oracle", "gen.py"), folder, "11", "--sessions", "3"], check=True, env={**os.environ, "ZQ_AGENTS": "150", "ZQ_ROUNDS": "40", "ZQ_TOOLS": "30"})
rows = world.json("list", "--from", folder)
most = max(rows, key=lambda row: row["agents"])
print("  the large one:", {k: most[k] for k in ("agents", "rounds", "requests", "elapsed_ms", "working_ms")})
write(world, most["session"], "large.html", "--from", folder, TZ="Europe/Madrid")
write(world, most["session"], "large-numbers.html", "--from", folder, "--no-names", TZ="Europe/Madrid")

# Names of every kind, and numbers that take a lot of room.
world = World()
names = ["Wm" * 100, "Look for every place where the price of a product is rounded before the taxes are added and say why", "אבג דהו 123 קוד", "日本語の名前はとても長いので二行になります", "</bdi><script>alert(1)</script>", "x", "👩‍👩‍👧‍👦 café"]
main = File(cwd="/home/ana/zqsaid/" + "the-shop-of-the-company-with-a-very-long-name-that-nobody-can-read")
main.person(0)
for n, name in enumerate(names):
    main.wrote(2 + n * 0.1, "msg_1", tokens=(10**9, 10**9, 10**9, 10**9, 10**9), tool=(f"t{n}", "Agent"))
for n, name in enumerate(names):
    main.result(40_000 + n * 1000, f"t{n}")
    world.agent(A, f"a{n}", File(T0, f"a{n}").task(3 + n).wrote(39_999 + n * 1000, f"msg_a{n}", "a-model-with-a-name-that-is-also-quite-long-20261201", (10**9, 10**9, 10**9, 10**9, 10**9)), meta(name, f"t{n}", "a-type-of-agent-with-a-long-name", parent=f"a{n - 1}" if n in (2, 3, 4, 5) else None))
main.wrote(50_000, "msg_2")
world.session(A, main)
write(world, A, "names.html")

# A session of three weeks, that goes on for a while each day, and one that never stops.
days = File(cwd="/home/ana/zqsaid/zqname-shop")
for day in range(21):
    for n in range(4):
        at = day * 86_400 + n * 1800
        days.person(at).wrote(at + 60, f"d{day}-{n}", tokens=(100, 100, 1000, 0, 0), tool=(f"td{day}-{n}", "Bash")).result(at + 400, f"td{day}-{n}").wrote(at + 420, f"e{day}-{n}", tokens=(1, 1, 1, 1, 1))
world = World()
world.session(A, days)
write(world, A, "weeks.html", TZ="America/New_York")
world = World()
world.session(A, File().person(0).wrote(0.4, "m1", tokens=(1, 1, 1, 1, 1)))
write(world, A, "short.html")
world = World(None)
world.session(A, File().wrote(5, "m1", tokens=(1, 1, 1, 1, 1)))
write(world, A, "nothing.html")
