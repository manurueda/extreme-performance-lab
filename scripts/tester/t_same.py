"""The old program and the one of now about the same sessions: only what somebody wanted to change may be another thing.

    t_same.py OLD NEW KIND SEED..SEED        KIND: whole, small, odd, or strange
"""

import re
from concurrent.futures import ThreadPoolExecutor

from kit import *
from t_fuzz import strange
import random

HERE = os.path.dirname(os.path.abspath(__file__))
OLD, NEW = (os.path.abspath(path) for path in sys.argv[1:3])
KIND = sys.argv[3]
A, B = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002"


def known(text):
    """Without what is another thing on purpose."""
    text = re.sub(r"<style>.*?</style>", "", text, flags=re.S)
    text = re.sub(r"\bfiles? could not be read: what they have is missing", "file or folder could not be read: what it had is missing", text)
    text = re.sub(r"\bfiles? or folders? could not be read: what (it|they) had is missing", "file or folder could not be read: what it had is missing", text)
    text = re.sub("the second one less the first( one)?", "the second less the first", text.replace("files or folders", "files"))
    return re.sub(r"[ \t]+", " ", text)


def plain(text):
    """For an agent: no result of the call that launched it, no list that says that it is of the program, and no id that is
    not one. Those three are read in another way now, and `t_new.py` looks at them."""
    out = []
    for line in text.split("\n"):
        try:
            value = json.loads(line)
            content = value["message"]["content"]
            if value.get("isMeta") and not isinstance(content, str):
                value["isMeta"] = None
                line = json.dumps(value)
        except (ValueError, TypeError, KeyError, AttributeError):
            pass
        out.append(re.sub(r'"t(\d+)"', r'"u\1"', line))
    return "\n".join(out)


def files(world, seed):
    if KIND != "strange":
        folder = os.path.join(world.root, "projects")
        flags = [] if KIND == "whole" else [f"--{KIND}"]
        subprocess.run([sys.executable, os.path.join(HERE, "oracle", "gen.py"), folder, str(seed), *flags], check=True)
        return folder
    rng = random.Random(seed)
    text = lambda: strange(rng).replace('"' + "x" * 200 + '"', '"m20"')
    for id in (A, B):
        world.session(id, text())
        ids = [f"a{n}" for n in range(rng.randrange(0, 8))]
        for agent in ids:
            about = {"agentType": rng.choice(["Explore", None, 5, "x y"]), "description": rng.choice(["zqname", "", None, 7, "\ud83d"]), "toolUseId": rng.choice([f"t{rng.randrange(12)}", None]), "parentAgentId": rng.choice([*ids, "gone", None, "main", 3])}
            world.agent(id, agent, plain(text()), rng.choice([about, about, about, None, "{", "[]"]))
    return world.projects


def one(seed):
    world, said, asked = World(), [], 0
    folder = files(world, seed)
    zone = random.Random(seed).choice(["UTC", "Europe/Madrid", "America/New_York", "Asia/Kathmandu", "Pacific/Apia"])
    prices = os.path.join(HERE, "oracle", "prices.toml")

    def ask(*words):
        nonlocal asked
        asked += 1
        out = []
        for program in (OLD, NEW):
            done = subprocess.run([program, *words, "--from", folder, "--prices", prices], capture_output=True, env=world.env(TZ=zone), cwd=world.home, timeout=60, stdin=subprocess.DEVNULL)
            out.append((done.returncode, done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace")))
        if out[0][0] != out[1][0] or "something broke" in out[1][2]:
            said.append((seed, words, "ends", out[0][0], out[1][0], out[1][2][:200]))
        return out

    def same(what, old, new):
        if not near(old, new):
            if isinstance(old, str):
                at = next((n for n, (a, b) in enumerate(zip(old, new)) if a != b), min(len(old), len(new)))
                old, new = old[max(0, at - 60) : at + 80], new[max(0, at - 60) : at + 80]
            said.append((seed, zone, what, str(old)[:400], str(new)[:400]))

    old, new = ([json.loads(line) for line in text.splitlines()] for _, text, _ in ask("list", "--json"))
    by = lambda rows: sorted(rows, key=lambda row: row["session"])
    same("list", by(old), by(new))
    order = [(row["ended"] or "", row["started"] or "") for row in new]
    if order != sorted(order, reverse=True):
        said.append((seed, "the list has another order", order))
    for how in ("day", "project", "model", "agent"):
        (_, old, _), (_, now, _) = ask("cost", "--by", how, "--json")
        same(f"cost by {how}", *([json.loads(line) for line in text.splitlines()] for text in (old, now)))
        (_, old, _), (_, now, _) = ask("cost", "--by", how)
        same(f"cost by {how}, in a terminal", known(old), known(now))
    for row in new:
        id = row["session"]
        (_, old, _), (_, now, _) = ask("show", id, "--json")
        old, now = json.loads(old), json.loads(now)
        moved = False
        for before, after in zip(old["by_agent"], now["by_agent"]):
            a, b = before.pop("working_ms"), after.pop("working_ms")
            moved |= a != b
            if b < a:
                said.append((seed, id, "an agent worked less than before", a, b))
        same(f"show {id}", old, now)
        if moved:
            continue
        (_, old, _), (_, now, _) = ask("show", id)
        same(f"show {id}, in a terminal", known(old), known(now))
        pages = []
        for program in (OLD, NEW):
            page = os.path.join(world.root, "page.html")
            subprocess.run([program, "page", id, "--out", page, "--from", folder, "--prices", prices], capture_output=True, env=world.env(TZ=zone), cwd=world.home, timeout=60, check=True)
            pages.append(known(open(page, encoding="utf-8").read()))
        same(f"page {id}", *pages)
        asked += 1
    if len(new) > 1:
        a, b = new[0]["session"], new[1]["session"]
        (_, old, _), (_, now, _) = ask("compare", a, b)
        same("compare, in a terminal", known(old), known(now))
        (_, old, _), (_, now, _) = ask("compare", a, b, "--json")
        same("compare", json.loads(old), json.loads(now))
    return said, len(new), asked


def main():
    first, last = map(int, sys.argv[4].split(".."))
    with ThreadPoolExecutor(4) as pool:
        all_ = list(pool.map(one, range(first, last)))
    wrong = [line for said, _, _ in all_ for line in said]
    print(f"  {KIND}: {sum(n for _, n, _ in all_)} sessions, {sum(n for _, _, n in all_)} questions to both: {len(wrong)} answers that are another thing")
    seen = {}
    for line in wrong:
        what = re.sub(r"\b[ab]{4}[0-9a-f-]+\b", "ID", str(line[1] if len(line) != 5 or line[2] == "ends" else line[2]))
        seen.setdefault(what, []).append(line)
    for what, lines in seen.items():
        print(f"    {what}: {len(lines)}")
        for line in lines[:4]:
            print("      ", line)


main()
