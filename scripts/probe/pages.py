"""Pages to look at, printed so that somebody can take them from the log."""

import base64
import gzip
import random
import sys
import tempfile

from fuzz_sim import Sim, put
from say import DAY, H, S, shop
from world import World

TMP = tempfile.gettempdir()


def out(name, path):
    data = base64.b64encode(gzip.compress(path.read_bytes(), 9)).decode()
    print(f"=====BEGIN {name}")
    for at in range(0, len(data), 150):
        print(data[at : at + 150])
    print(f"=====END {name}")


world = World(TMP + "/pages")
shop(world)
world.show("page", "5f3c", "--out", world.root / "small.html")
out("small.html", world.root / "small.html")
rng = random.Random(int(sys.argv[1]))
sim = Sim(rng, "c0ffee00-1111-4111-8111-000000000001", "/home/ana/shop", rounds=5, busy=0.62)
put(world, sim)
print(len(sim.agents), "agents")
world.show("page", "c0ff", "--out", world.root / "large.html")
out("large.html", world.root / "large.html")
world.show("page", "c0ff", "--no-names", "--out", world.root / "hidden.html")
text = (world.root / "hidden.html").read_text()
print("names in the page without names:", [word for word in ("shop", "Task ", "acme", "one__two", "/home") if word in text])
done = world.run("show", "c0ff")
print("\n".join(done.stdout.splitlines()[:70]))
print("widest line of show:", max(map(len, done.stdout.splitlines())), "and how many lines:", len(done.stdout.splitlines()))
