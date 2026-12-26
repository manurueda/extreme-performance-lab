"""Worlds for the second look: the same session in two projects, an agent whose session is gone, and models with odd names. Not
for the repository."""
import pathlib, runpy, sys

it = runpy.run_path(str(pathlib.Path(__file__).with_name("world.py")))
w = pathlib.Path(sys.argv[1])
person, wrote, says, task, meta, text = (it[name] for name in ("person", "wrote", "says", "task", "meta", "text"))

twice = it["example"](w / "twice")
other = "-home-ana-xyzzy-said-another"
twice.session(it["SESSION"], text([person(0, "/home/ana/xyzzy-said/another"), wrote(4_000, "msg_z1", it["OPUS"], [10, 100, 0, 0, 0], [says()], cwd="/home/ana/xyzzy-said/another")]), other)

gone = it["World"](w / "gone")
gone.session("11110000-0000-4000-8000-000000000001", text([person(0), wrote(4_000, "msg_g1", it["OPUS"], [10, 100, 0, 0, 0], [says()])]))
gone.agent("22220000-0000-4000-8000-000000000001", "a1", meta("Explore", "Look", "toolu_1", "low"), text([task(1_000), wrote(5_000, "msg_g2", it["OPUS"], [10, 100, 0, 0, 0], [says()])]))

named = it["World"](w / "named")
names = ["/models/llama", "./llama", "C:/models/llama", "model-1.5", "provider/model-1", "us.anthropic.claude-opus-5-6-v1:0",
         "claude-opus-5-6[1m]", "a model with spaces", "model+tools", "claude-opus-5-6@20261101", "m" * 129, "file:///models/llama"]
lines = []
for at, name in enumerate(names):
    lines += [person(at * 10_000), wrote(at * 10_000 + 4_000, f"msg_n{at}", name, [10, 100, 0, 0, 0], [says()])]
named.session("33330000-0000-4000-8000-000000000001", text(lines))
