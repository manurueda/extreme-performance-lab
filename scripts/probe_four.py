import json, os, pathlib, re, subprocess, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

def fresh():
    return World(tempfile.mkdtemp(prefix="w"))

def title(text):
    print(f"\n#### {text}")

S = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"
S2 = "77ab0000-bbbb-4bbb-8bbb-0000000000e2"
S3 = "88ab0000-cccc-4ccc-8ccc-0000000000e3"
day = 86400

title("BP whoever reads goes away: cc-past list | head -1, with two thousand sessions")
w = fresh()
for i in range(2000):
    w.session(f"{i:08x}-0000-4000-8000-000000000000", [person(i * 60), says(i * 60 + 10, f"m{i}")])
env = {"HOME": str(w.root / "home"), "TZ": "UTC", "CC_LAB_HOME": str(w.root / "lab"), "PATH": os.environ["PATH"]}
for more in ("", "--json"):
    out = subprocess.run(["bash", "-c", f"cc-past list {more} --prices {w.root}/prices.toml | head -1; echo ${{PIPESTATUS[@]}}"], env=env, capture_output=True)
    print(out.stdout.decode()[-200:], "stderr:", out.stderr.decode())

title("FD a session of tea that goes on with one of shop, asked from inside of the folder of its project")
w = fresh()
w.session(S, [person(0), says(10, "m1"), {**person(100), "cwd": "/home/ana/tea"}, {**says(110, "m2"), "cwd": "/home/ana/tea"}], project="-home-ana-tea")
env = {"HOME": str(w.root / "home"), "TZ": "UTC", "CC_LAB_HOME": str(w.root / "lab"), "PATH": os.environ["PATH"]}
for where in (str(w.projects), str(w.projects / "-home-ana-tea"), "."):
    out = subprocess.run(["cc-past", "list", "--json", "--from", where], env=env, cwd=w.projects / "-home-ana-tea", capture_output=True)
    print("--from", "." if where == "." else where.split("/")[-1], "->", [json.loads(l)["project"] for l in out.stdout.decode().splitlines()], "expected tea")

title("OW the page inside of ~/.claude, when --from is another folder, and by a path that is not absolute")
w = fresh()
w.session(S, [person(0), says(10, "m1")])
other = w.root / "other"; other.mkdir()
(other / f"{S}.jsonl").write_bytes((w.projects / f"-home-ana-shop/{S}.jsonl").read_bytes())
for out in (str(w.root / "home/.claude/p.html"), "../home/.claude/projects/p.html", "p.html", "./new/p.html"):
    code, said, err = w.run("page", S, "--from", str(other), "--out", out)
    print(out.replace(str(w.root), "ROOT"), "->", code, said.strip(), err.strip())
print("in .claude:", sorted(p.name for p in (w.root / "home/.claude").iterdir()), "in the lab:", sorted(p.name for p in (w.root / "lab").iterdir()))

title("PR thirteen agents that nobody may read")
w = fresh()
w.session(S, [person(0), says(10, "m1")])
for i in range(13):
    w.agent(S, f"a{i:03x}", [task(1), says(5, f"a{i}")]).chmod(0)
code, out, err = w.run("list")
print(code, out, err)

title("MD a session of three days, with agents in front")
w = fresh()
lines = []
for d in range(3):
    s = d * day
    lines += [person(s), uses(s + 20, f"m{d}a", f"t{d}", "Agent"), result(s + 200, f"t{d}"), says(s + 260, f"m{d}b"), person(s + 3000), uses(s + 3010, f"m{d}c", f"b{d}"), result(s + 3100, f"b{d}"), says(s + 3150, f"m{d}d")]
    w.agent(S, f"a{d}", [task(s + 20), uses(s + 60, f"k{d}", f"r{d}", "Read"), result(s + 70, f"r{d}"), says(s + 200, f"k{d}b")], about("Explore", ["Look for the slow test", "Read the notes", "Mend the till"][d], f"t{d}"))
w.session(S, lines)
print(w.run("show", S)[1])
print(w.run("page", S, "--out", "/tmp/days.html")[1:])
text = pathlib.Path("/tmp/days.html").read_text()
print(re.findall(r'<div class="axis".*?</div>', text))
for id in ("rounds", "path", "stretches"):
    print(id, re.sub(r"<[^>]+>", " ", re.search(rf'<table id="{id}">.*?</table>', text, re.S).group(0)).replace("\n", " | ")[:700])

title("CD CLAUDE_CONFIG_DIR, and no HOME")
w = fresh()
w.session(S, [person(0), says(10, "m1")])
moved = w.root / "moved/projects/-home-ana-tea"; moved.mkdir(parents=True)
(moved / f"{S2}.jsonl").write_bytes((w.projects / f"-home-ana-shop/{S}.jsonl").read_bytes())
print([o["session"][:4] for o in w.json("list", env={"CLAUDE_CONFIG_DIR": str(w.root / "moved")})], "expected 77ab")
print(w.run("list", env={"HOME": ""}))
