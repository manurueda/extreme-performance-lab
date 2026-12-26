"""What people read: a session of an afternoon with twelve agents, and its page."""
import base64, gzip, pathlib, random, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

random.seed(7)
w = World(tempfile.mkdtemp(prefix="w"))
S = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"
S2 = "77ab0000-bbbb-4bbb-8bbb-0000000000e2"

def build(session, agents, start, rounds=4, project="shop"):
    main, t, n = [], start, 0
    here = f"/home/ana/{project}"
    folder = f"-home-ana-{project}"
    for r in range(rounds):
        main.append(person(t, cwd=here)); t += random.uniform(4, 20)
        for k in range(random.randint(2, 5)):
            n += 1
            main.append(uses(t, f"{session[:4]}m{n}", f"{session[:4]}q{n}", random.choice(["Bash", "Read", "Edit", "Grep", "mcp__acme__look"]), cwd=here, tokens=usage(random.randint(1, 50), random.randint(50, 4000), random.randint(10000, 200000), random.randint(0, 5000), random.randint(0, 9000))))
            t += random.uniform(0.2, 40)
            main.append(result(t, f"{session[:4]}q{n}", bad=random.random() < 0.1, cwd=here)); t += random.uniform(2, 15)
        few = agents // rounds + (1 if r < agents % rounds else 0)
        ends = []
        for k in range(few):
            n += 1
            call = f"{session[:4]}t{n}"
            id = f"{random.getrandbits(64):016x}"
            main.append(uses(t, f"{session[:4]}m{n}", call, "Agent", cwd=here, tokens=usage(5, 400, 90000, 0, 2000)))
            s, u = t + 0.1, t + random.uniform(20, 400)
            lines, a, j = [task(s, cwd=here)], s, 0
            while a < u - 5:
                a += random.uniform(2, 12); j += 1
                lines.append(uses(a, f"{id}{j}", f"{id}q{j}", random.choice(["Bash", "Read", "Grep"]), cwd=here, model=random.choice(["claude-opus-5-6", "claude-opus-5-6", "claude-haiku-9"]), tokens=usage(3, random.randint(20, 900), random.randint(5000, 80000), random.randint(0, 3000), 0)))
                a += random.uniform(0.1, 10)
                lines.append(result(a, f"{id}q{j}", cwd=here))
            lines.append(says(u + 6, f"{id}z", cwd=here))
            kind = random.choice(["general-purpose", "Explore", "acme-reviewer"])
            w.agent(session, id, lines, about(kind, random.choice(["Look for the slow test", "Read the old notes", "Mend the till", "Check the links of the documents and say which ones lead nowhere", "Count"]), call), project=folder)
            ends.append((u + 6.05, call))
        for e, call in sorted(ends):
            main.append(result(e, call, cwd=here)); t = max(t, e)
        t += random.uniform(3, 20); n += 1
        main.append(says(t, f"{session[:4]}m{n}", cwd=here, tokens=usage(5, 900, 120000, 0, 1500)))
        t += random.uniform(30, 4000)
    w.session(session, main, project=folder)

build(S, 12, 0)
build(S2, 3, 90000, project="tea-house")
build("0a1b0000-cccc-4ccc-8ccc-0000000000e3", 0, 3 * 86400, rounds=2)
def show(*words, **more):
    code, out, err = w.run(*words, **more)
    print(f"\n$ cc-past {' '.join(words)}\n{out}{err}[{code}]")
show("list")
show("list", prices=False)
show("show", "5f3c")
show("cost", "--by", "day"); show("cost", "--by", "project"); show("cost", "--by", "model"); show("cost", "--by", "agent")
show("cost", "--by", "agent", "--no-names")
show("compare", "5f3c", "77ab")
show("list", "--no-names")
code, out, err = w.run("show", "5f3c", "--no-names")
print("\n".join(out.splitlines()[20:60]))
page = w.root / "page.html"
print(w.run("page", "5f3c", "--out", str(page)), page.stat().st_size, oct(page.stat().st_mode))
print("PAGE12 " + base64.b64encode(gzip.compress(page.read_bytes(), 9)).decode())
B = "ab120000-dddd-4ddd-8ddd-0000000000e4"
build(B, 130, 5 * 86400, rounds=9)
print(w.run("page", "ab12", "--out", str(page)), page.stat().st_size)
print("PAGE130 " + base64.b64encode(gzip.compress(page.read_bytes(), 9)).decode())
