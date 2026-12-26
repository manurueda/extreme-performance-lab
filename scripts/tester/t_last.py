"""What was left to ask."""

from kit import *

part("copies of copies")
world = World()
one = File(T0).person(0).wrote(10, "m1", tokens=(1_000_000, 0, 0, 0, 0))
two, three = File(T0), File(T0)
two.lines = [*one.lines, *File(T0).person(100).wrote(110, "m2", tokens=(1_000_000, 0, 0, 0, 0)).lines]
three.lines = [*two.lines, *File(T0).person(200).wrote(210, "m3", tokens=(1_000_000, 0, 0, 0, 0)).lines]
one.person(300).wrote(310, "m4", tokens=(1_000_000, 0, 0, 0, 0))  # and the first one went on too
for id, file in (("1111", one), ("2222", two), ("3333", three)):
    world.session(f"{id}0000-0000-4000-8000-000000000001", file)
eq("each one", {r["session"][:4]: (r["requests"], r["cost_usd"]) for r in world.json("list")}, {"1111": (2, 8.0), "2222": (2, 8.0), "3333": (3, 12.0)})
eq("together", [(g["requests"], g["cost_usd"]) for g in world.json("cost", "--by", "model")], [(4, 16.0)])

part("prices from somewhere else")
world.session("44440000-0000-4000-8000-000000000001", File(T0).person(0).wrote(1, "o1", "a model with spaces", (1_000_000, 0, 0, 0, 0)))
done_ = subprocess.run(["bash", "-c", f"{PROGRAM} cost --by model --json --prices <(cat {world.lab}/prices.toml)"], capture_output=True, text=True, env=world.env())
print("  <(cat prices.toml):", done_.returncode, [(json.loads(l)["key"], json.loads(l)["cost_usd"]) for l in done_.stdout.splitlines()], done_.stderr.strip())

part("a disk without room for the page")
small = os.path.join(world.root, "small")
os.mkdir(small)
if subprocess.run(["sudo", "mount", "-t", "tmpfs", "-o", f"size=8k,uid={os.getuid()}", "tmpfs", small]).returncode == 0:
    code, out, err = world.ask("page", "1111", "--out", os.path.join(small, "p.html"))
    print("  ends with", code, err.strip(), "left behind:", os.listdir(small))
    subprocess.run(["sudo", "umount", small])

part("folders and files with odd names")
import shutil

world = World()
for name in ("-home-ana-two words", "-home-ana-new\nline", "-home-ana-ñ", ".hidden", "..."):
    world.session("aaaa1111-0000-4000-8000-000000000001", File(cwd="/home/ana/" + name).person(0).wrote(1, "m" + str(len(name))), os.path.join(world.projects, name))
with open(os.path.join(os.fsencode(world.projects), b"-home-\xff\xfe"), "wb") if False else open(os.devnull) as _:
    pass
os.makedirs(os.path.join(os.fsencode(world.projects), b"-home-\xff\xfe"))
shutil.copy(os.path.join(world.projects, ".hidden", "aaaa1111-0000-4000-8000-000000000001.jsonl"), os.path.join(os.fsencode(world.projects), b"-home-\xff\xfe", b"bbbb1111-0000-4000-8000-000000000001.jsonl"))
for name in ("my session.jsonl", "x.jsonl.bak", "._aaaa.jsonl", "UPPER.JSONL", "ñ.jsonl", "a" * 200 + ".jsonl"):
    world.write(os.path.join(world.project, name), File().person(0).wrote(1, "zz").text())
print("  sessions:", [r["session"][:8] for r in world.json("list")], world.ask("list")[2].strip())
done()
