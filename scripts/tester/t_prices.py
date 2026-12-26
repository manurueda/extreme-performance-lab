"""Tables of prices, and dates, and numbers that nobody expects."""

from kit import *

A, B = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002"
FIVE = "input = 4\noutput = 20\ncache_read = 0.2\ncache_write_5m = 5\ncache_write_1h = 8\n"

part("tables of prices")
world = World(None)
world.session(A, File().person(0).wrote(2, "m1", tokens=(1_000_000, 0, 0, 0, 0)).wrote(3, "m2", "us.anthropic.claude-opus-5-6-v1:0", (1_000_000, 0, 0, 0, 0)))
tables = {
    "none": None,
    "empty": "",
    "only a comment": "# later\n",
    "right": f"[{OPUS}]\n{FIVE}",
    "a name with dots": f"[{OPUS}]\n{FIVE}[us.anthropic.claude-opus-5-6-v1:0]\n{FIVE}",
    "a name with dots, in quotes": f'[{OPUS}]\n{FIVE}["us.anthropic.claude-opus-5-6-v1:0"]\n{FIVE}',
    "a name with dots and without colons": f"[us.anthropic.claude]\n{FIVE}",
    "one is missing": f"[{OPUS}]\n{FIVE}".replace("output = 20\n", ""),
    "one more": f"[{OPUS}]\n{FIVE}web = 1\n",
    "below zero": f"[{OPUS}]\n{FIVE}".replace("= 4", "= -4"),
    "nan": f"[{OPUS}]\n{FIVE}".replace("= 4", "= nan"),
    "inf": f"[{OPUS}]\n{FIVE}".replace("= 4", "= inf"),
    "a text": f"[{OPUS}]\n{FIVE}".replace("= 4", '= "zqsaid"'),
    "with a dollar": f"[{OPUS}]\n{FIVE}".replace("= 4", "= $4"),
    "with a comma": f"[{OPUS}]\n{FIVE}".replace("= 4", "= 4,0"),
    "with _": f"[{OPUS}]\n{FIVE}".replace("= 4", "= 1_0"),
    "twice the same model": f"[{OPUS}]\n{FIVE}[{OPUS}]\n{FIVE}",
    "something at the top": f'currency = "zqsaid"\n[{OPUS}]\n{FIVE}',
    "of Windows": f"[{OPUS}]\n{FIVE}".replace("\n", "\r\n"),
    "with a mark at the beginning": f"\ufeff[{OPUS}]\n{FIVE}",
    "capital letters": f"[{OPUS.upper()}]\n{FIVE}",
    "zero": f"[{OPUS}]\n" + "".join(line.split("=")[0] + "= 0\n" for line in FIVE.splitlines()),
}
for name, text in tables.items():
    path = os.path.join(world.root, "table.toml")
    words = ["cost", "--by", "model", "--json"]
    if text is not None:
        world.write(path, text)
        words += ["--prices", path]
    code, out, err = world.ask(*words)
    groups = [json.loads(line) for line in out.splitlines()]
    print(f"  {name}: {code} {[(g['key'][:24], g['cost_usd'], g['cost_known_usd'], g['no_price']) for g in groups]}\n      {err.strip()}")
    ok(f"{name} says what is inside", SAID not in out + err)
world.write(os.path.join(world.lab, "prices.toml"), f"[{OPUS}]\n{FIVE}")
os.chmod(os.path.join(world.lab, "prices.toml"), 0)
look("the prices of the lab are closed", world.ask("list"))
os.unlink(os.path.join(world.lab, "prices.toml"))
os.mkdir(os.path.join(world.lab, "prices.toml"))
look("the prices of the lab are a folder", world.ask("list"))
os.rmdir(os.path.join(world.lab, "prices.toml"))
deep = os.path.join(world.root, "mylab", "a", "b")
os.makedirs(deep)
world.write(os.path.join(world.root, "mylab", "lab.toml"), "")
world.write(os.path.join(world.root, "mylab", "prices.toml"), f"[{OPUS}]\n{FIVE}")
code, out, err = world.ask("list", "--json", cwd=deep, CC_LAB_HOME=None)
print("  the lab above where I am:", json.loads(out)["cost_known_usd"], err.strip())
world.write(os.path.join(world.home, ".local/share/cc-lab/prices.toml"), f"[{OPUS}]\n{FIVE}")
code, out, err = world.ask("list", "--json", CC_LAB_HOME=None)
print("  the lab of the user:", json.loads(out)["cost_known_usd"], err.strip())
look("a lab that is not there", world.ask("list", "--lab", "/nowhere"))
code, out, err = world.ask("list", "--json", "--prices", "/dev/stdin")
print("  from the standard input, that is empty:", code, err.strip())

part("dates")
world = World()
world.session(A, File().person(0).wrote(2, "m1", tokens=(1, 1, 1, 1, 1)))
for since in ("2026-12-01", "2026-12-02", "2026-12-1", "20261201", "01/12/2026", "today", "yesterday", "2026-12-01T22:00:00", "2026-12-01 22:00", "2026-12-01T22:00:00Z", "2026-02-30", "2026-W49-2", "2026-335", "", "-1", "9999-12-31", "0001-01-01"):
    code, out, err = world.ask("list", f"--since={since}", "--json")
    print(f"  --since {since!r}: {code} {len(out.splitlines())} sessions {err.strip().splitlines()[:1]}")

part("numbers of another world")
world = World()
strange = File().person(0)
strange.wrote(1, "m1", tokens=(10**9, 10**9, 10**9, 10**9, 10**9))
strange.wrote(2, "m2", tokens=(10**15, -5, 0, 0, 0))
for n in range(3, 40):
    strange.wrote(n, f"m{n}", tokens=(10**9, 10**9, 10**9, 10**9, 10**9))
world.session(A, strange)
look("list", world.ask("list"))
look("show", world.ask("show", A))
look("cost", world.ask("cost", "--by", "model"))
old = File(-62_135_596_800_000).person(0)
old.lines[0] = old.lines[0].replace(json.loads(old.lines[0])["timestamp"], "0001-01-01T00:00:00.000Z")
old.put("assistant", None, timestamp="9999-12-30T23:59:59.999Z", message={"id": "o1", "model": OPUS, "content": [], "usage": {"input_tokens": 1}})
world.session(B, old)
look("ten thousand years", world.ask("show", B))
code, out, err = world.ask("page", B, "--out", "p.html", TZ="America/New_York")
print("  its page:", code, err.strip().splitlines()[-1:])
done()
