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

