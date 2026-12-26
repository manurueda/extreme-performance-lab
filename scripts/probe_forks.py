"""How long it takes when many agents have an answer of the main one in their files, as forks do, and the main file is large."""
import json, os, pathlib, random, subprocess, sys, tempfile
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from probe_world import *
from probe_write import words

random.seed(5)
BIN = str(pathlib.Path("target/release/cc-past").resolve())
MB = 1_000_000
S = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1"

def measure(w, *arguments):
    env = {"HOME": str(w.root / "home"), "TZ": "UTC", "CC_LAB_HOME": str(w.root / "lab"), "PATH": os.environ["PATH"]}
    best = None
    for _ in range(3):
        out = subprocess.run(["/usr/bin/time", "-f", "%e %M %U", BIN, *arguments, "--prices", str(w.root / "prices.toml")], env=env, capture_output=True)
        said = out.stderr.decode().strip().splitlines()[-1].split()
        one = (float(said[0]), int(said[1]) / 1024, float(said[2]))
        best = max(best, one) if best else one
    print(f"   {' '.join(arguments)[:60]:60} worst of 3: {best[0]:.2f} s, {best[1]:.0f} MB, {best[2]:.2f} s of processor, exit {out.returncode}", flush=True)

for size, forks, copied in ((200, 0, False), (200, 150, False), (50, 150, True)):
    w = World(tempfile.mkdtemp(prefix="big", dir=os.environ.get("RUNNER_TEMP")))
    path = w.projects / f"-home-ana-shop/{S}.jsonl"
    path.parent.mkdir(parents=True, exist_ok=True)
    asks, done, lines, t = [], 0, 0, 0.0
    first = []
    with open(path, "w", encoding="utf-8") as out:
        def put(one):
            global done, lines
            one["uuid"] = f"{random.getrandbits(128):032x}"[:8] + f"-0000-4000-8000-{lines:012x}"
            text = json.dumps(one, ensure_ascii=False) + "\n"
            out.write(text); done += len(text); lines += 1
            if len(first) < 3000: first.append(text)
        put(person(t))
        n = 0
        while done < size * MB:
            n += 1; t += 3
            if len(asks) < forks and n % 5 == 0:
                call = f"t{n}"
                ask = answer(t, f"m{n}", use(call, "Agent")); put(ask); asks.append((t, call, ask))
                put(result(t + 0.1, call))
            else:
                put(answer(t, f"m{n}", {"type": "tool_use", "id": f"t{n}", "name": "Bash", "input": {"command": words(1500)}}, tokens=usage(3, 400, 90000, 700, 0)))
                put(result(t + 1, f"t{n}")); 
        put(says(t + 1, "mz"))
    for i, (s, call, ask) in enumerate(asks):
        own = [{**ask, "uuid": f"own-{i}-0", "isSidechain": True}, line("user", s + 0.05, isSidechain=True, uuid=f"own-{i}-1", message={"role": "user", "content": [{"type": "tool_result", "tool_use_id": call, "content": "x"}, {"type": "text", "text": "go"}]})]
        for k in range(200):
            own += [{**uses(s + 1 + k, f"f{i}-{k}", f"q{i}-{k}"), "uuid": f"own-{i}-{k}-a"}, {**result(s + 1.5 + k, f"q{i}-{k}"), "uuid": f"own-{i}-{k}-b"}]
        text = "".join(json.dumps(one) + "\n" for one in own)
        agent = w.projects / f"-home-ana-shop/{S}/subagents/agent-{i:016x}.jsonl"
        agent.parent.mkdir(parents=True, exist_ok=True)
        agent.write_text(("".join(first) if copied else "") + text)
        (agent.parent / f"agent-{i:016x}.meta.json").write_text(json.dumps(about("fork", f"part {i}", call)))
    print(f"a main file of {done / MB:.0f} MB with {lines} lines, and {forks} forks{', each with a copy of its first 3000 lines' if copied else ''}:")
    for c in (["list"], ["show", "5f3c"]): measure(w, *c)
