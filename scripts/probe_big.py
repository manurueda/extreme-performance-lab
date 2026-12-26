"""Large invented sessions, and what cc-past takes with them: seconds and memory."""
import json, os, pathlib, random, subprocess, sys, tempfile, time
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *

random.seed(3)
BIN = str(pathlib.Path("target/release/cc-past").resolve())
CODE = "".join(random.choice(['    let total = items.iter().map(|one| one.size).sum::<u64>();\n', 'if name == "main" { return Err("no such thing \\"there\\"".into()); }\n', "\tprintf(\"%s\\n\", argv[1]); // ñandú and a tab\t\n", "| a | b | c |\n", "error[E0308]: mismatched types --> src/lib.rs:12:5\n"]) for _ in range(4000))

def words(size):
    at = random.randrange(0, 1000)
    text = CODE[at:]
    while len(text) < size:
        text += CODE
    return text[:size]

def write(path, size, prefix, start, big=0, agent=False):
    """A file of this size, with so many lines of 5 MB."""
    path.parent.mkdir(parents=True, exist_ok=True)
    done, n, t = 0, 0, start
    with open(path, "w", encoding="utf-8") as out:
        def put(one):
            nonlocal done
            text = json.dumps(one, ensure_ascii=False) + "\n"
            out.write(text); done += len(text)
        put(task(t) if agent else person(t))
        while done < size:
            n += 1; t += random.uniform(0.5, 8)
            call = f"{prefix}t{n}"
            one = answer(t, f"{prefix}m{n}", {"type": "tool_use", "id": call, "name": random.choice(["Bash", "Read", "Edit"]), "input": {"command": words(random.choice([80, 300, 3000]))}}, tokens=usage(3, 400, 90000, 700, 0))
            put(one); t += random.uniform(0.1, 20)
            much = 5_000_000 if big and n % 7 == 0 else random.choice([200, 2000, 9000, 40000])
            if much == 5_000_000: big -= 1
            text = words(much)
            back = result(t, call); back["message"]["content"][0]["content"] = text; back["toolUseResult"] = {"stdout": text[: much // 2]}
            put(back)
            if not agent and n % 40 == 0:
                t += 300; put(person(t))
        put(says(t + 1, f"{prefix}z"))
    return done, n

def world():
    return World(tempfile.mkdtemp(prefix="big", dir=os.environ.get("RUNNER_TEMP")))

def measure(w, *arguments):
    env = {"HOME": str(w.root / "home"), "TZ": "UTC", "CC_LAB_HOME": str(w.root / "lab"), "PATH": os.environ["PATH"]}
    best = None
    for _ in range(3):
        out = subprocess.run(["/usr/bin/time", "-f", "%e %M %U", BIN, *arguments, "--prices", str(w.root / "prices.toml")], env=env, capture_output=True)
        said = out.stderr.decode().strip().splitlines()[-1].split()
        one = (float(said[0]), int(said[1]) / 1024, float(said[2]))
        best = max(best, one) if best else one
    print(f"   {' '.join(arguments)[:70]:70} worst of 3: {best[0]:.2f} s, {best[1]:.0f} MB, {best[2]:.2f} s of processor, {len(out.stdout) / 1e3:.0f} kB said, exit {out.returncode}", flush=True)

S, S2 = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1", "77ab0000-bbbb-4bbb-8bbb-0000000000e2"
MB = 1_000_000
print("processors", os.cpu_count())
w = world(); f = w.projects / f"-home-ana-shop/{S}.jsonl"
print("one file of 200 MB, with 12 lines of 5 MB:", write(f, 200 * MB, "a", 0, big=12))
for c in (["list"], ["show", "5f3c"], ["show", "5f3c", "--json"], ["cost", "--by", "day"], ["page", "5f3c", "--out", str(w.root / "p.html")]): measure(w, *c)
print("   page", (w.root / "p.html").stat().st_size)

w = world(); f = w.projects / f"-home-ana-shop/{S}.jsonl"
write(f, 50 * MB, "a", 0, big=3)
for i in range(150):
    write(w.projects / f"-home-ana-shop/{S}/subagents/agent-{i:016x}.jsonl", MB if i else 6 * MB, f"b{i}", 10 + i, big=1 if i < 12 else 0, agent=True)
    (w.projects / f"-home-ana-shop/{S}/subagents/agent-{i:016x}.meta.json").write_text(json.dumps(about("Explore", f"part {i}", f"x{i}")))
print("one session of 50 MB and 150 agents of 1 MB, 12 of them with a line of 5 MB:")
for c in (["list"], ["show", "5f3c"], ["cost", "--by", "agent"], ["page", "5f3c", "--out", str(w.root / "p.html")]): measure(w, *c)
print("   page", (w.root / "p.html").stat().st_size)

w = world(); f = w.projects / f"-home-ana-shop/{S}.jsonl"
write(f, 5 * MB, "a", 0)
for i in range(8):
    path = w.projects / f"-home-ana-shop/{S}/subagents/agent-{i:016x}.jsonl"
    path.parent.mkdir(parents=True, exist_ok=True)
    text = words(20 * MB)
    path.write_text(json.dumps(task(1)) + "\n" + json.dumps({**result(2, "x"), "toolUseResult": text}) + "\n" + json.dumps(says(3, f"c{i}")) + "\n")
print("eight agents, each with one line of 20 MB:")
measure(w, "list")

w = world()
for i in range(1000):
    write(w.projects / f"-home-ana-p{i % 20}/{i:08x}-0000-4000-8000-000000000000.jsonl", MB, f"d{i}", i * 3600)
print("a thousand sessions of 1 MB:")
for c in (["list"], ["list", "--limit", "5"], ["list", "--since", "2027-01-10"], ["cost", "--by", "project"], ["show", "00000005"]): measure(w, *c)
