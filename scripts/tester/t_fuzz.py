"""Files that make no sense, with the program that stops if a sum does not fit: it may never break. t_fuzz.py SEEDS [--more]

With `--more` there are forks, workflows, folders inside of folders, files with another name, and ids and names that nobody expects.
"""

import random
from concurrent.futures import ThreadPoolExecutor

from kit import *

A, B = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002"
FAR = ["-009999-01-02T02:00:00Z", "0000-01-01T00:00:00Z", "0001-01-01T00:00:00.001Z", "1900-01-01T00:00:00Z", "1969-12-31T23:59:59.999Z", "1970-01-01T00:00:00Z", "2026-10-25T00:59:59.999Z", "2026-10-25T01:00:00Z",
       "2262-04-11T23:47:16.854Z", "9999-12-30T21:59:59.999Z", "9999-12-31T23:59:59.999Z", "2026-12-01T10:00:00.123456789Z", "2026-12-01T10:00:00+14:00", "2016-12-31T23:59:60Z", "", "yesterday", None, 17, {}]
NUMBERS = [0, 1, -1, 10**9, 10**12, 2**63 - 1, 2**63, 2**64, -(2**63), 1e308, 1.5, "7", None, [], True]
NAMES = ["Bash", "Agent", "Task", "", "a" * 300, "/x", "?", "mcp__x__y", "\ud83d", None, 7]
MORE = "--more" in sys.argv
ODD = {'"t3"': f'"call|{SAID}"', '"t4"': f'"/home/{SAID}/4"', '"m5"': f'"gen {SAID}/1"', '"m6"': '"\\u00f1"', '"m7"': '"\\ud83d"', '"mcp__x__y"': '"Workflow"', f'"{NEXT}"': f'"C:/{SAID}/x"', '"/x"': f'"models/./{SAID}"'}


def strange(rng):
    """The lines of an agent, one after another and without sense."""
    out, base = [], rng.choice([0, T0, T0, -(10**13), 10**14])
    for n in range(rng.randrange(0, 40)):
        when = rng.choice(FAR) if rng.random() < 0.25 else None
        try:
            when = when if when is not None else stamp(base + rng.randrange(-(10**rng.randrange(1, 10)), 10 ** rng.randrange(1, 12)))
        except (OverflowError, ValueError):
            when = "2026-12-01T10:00:00Z"
        kind = rng.random()
        line = {"timestamp": when, "cwd": rng.choice(["/", "", "/home/ana/zqname", "//", "\\", "a", None, "/home/ana"])}
        if kind < 0.35:
            usage = {key: rng.choice(NUMBERS) for key in ("input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens") if rng.random() < 0.9}
            usage["cache_creation"] = rng.choice([None, {}, {"ephemeral_1h_input_tokens": rng.choice(NUMBERS)}, {"ephemeral_1h_input_tokens": rng.choice(NUMBERS), "ephemeral_5m_input_tokens": rng.choice(NUMBERS)}])
            blocks = [{"type": "tool_use", "id": f"t{rng.randrange(12)}", "name": rng.choice(NAMES)} for _ in range(rng.randrange(0, 3))]
            line |= {"type": "assistant", "effort": rng.choice(["low", None, 3, "x y"]), "message": {"id": rng.choice([f"m{rng.randrange(20)}", "", None, "x" * 200]), "model": rng.choice([OPUS, HAIKU, NEXT, "<synthetic>", None, "", "/x"]), "usage": rng.choice([usage, usage, usage, None, 7]), "content": rng.choice([blocks, blocks, blocks, None, "x", {}])}}
        elif kind < 0.6:
            line |= {"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": f"t{rng.randrange(12)}", "is_error": rng.choice([True, False, None, "true"])} for _ in range(rng.randrange(1, 3))]}}
        else:
            line |= {"type": "user", "message": {"content": rng.choice(["zqsaid", [], None, [{"type": "text", "text": "[Request interrupted by user]"}], [{"type": "image"}]])}, "promptSource": rng.choice(["typed", "queued", "sdk", "system", None, 5]),
                     "isMeta": rng.choice([True, False, None]), "isCompactSummary": rng.choice([True, None, None, None]), "origin": rng.choice([None, {"kind": "peer"}, {"kind": "task-notification"}, "peer"])}
        out.append(json.dumps(line))
        if rng.random() < 0.05:
            out.append(rng.choice(["", "{", "null", "[]", '"x"', "{}", '{"type":"assistant"}', '{"type":"user"}', "\0\0"]))
    return "\n".join(out) + rng.choice(["\n", "", "\n{", "\r\n"])


def more(rng, world, id, ids, main):
    """Forks, folders and names, where the files of the agents already are."""
    inside = os.path.join(world.project, id, "subagents")
    for agent in ids:
        path = os.path.join(inside, f"agent-{agent}.jsonl")
        if rng.random() < 0.4:
            # It begins with a copy of the main one, and the result of its call has what it has to do.
            call = f"t{rng.randrange(12)}"
            asked = [{"type": "tool_result", "tool_use_id": call, "is_error": rng.choice([None, True])}, {"type": "text", "text": SAID}]
            begins = json.dumps({"type": "user", "timestamp": stamp(T0 + rng.randrange(10**6)), "message": {"content": asked[: rng.choice([1, 2, 2])]}})
            copied = main.split("\n")[: rng.randrange(0, 20)]
            world.write(path, "\n".join([*copied, *[begins] * rng.choice([1, 1, 2]), strange(rng)]))
            if rng.random() < 0.8:
                world.write(path.replace(".jsonl", ".meta.json"), json.dumps({"agentType": "fork", "description": "zqname", "toolUseId": call}))
        if rng.random() < 0.4:
            folder = os.path.join(inside, *rng.choice([["workflows", "wf_1"], ["workflows", "wf_2"], [SAID, SAID, SAID]]))
            os.makedirs(folder, exist_ok=True)
            for name in (path, path.replace(".jsonl", ".meta.json")):
                if os.path.exists(name):
                    os.rename(name, os.path.join(folder, os.path.basename(name)))
        if rng.random() < 0.1:
            world.write(os.path.join(inside, f"agent-{SAID} {agent}.jsonl"), strange(rng))
    for where, _, files in os.walk(os.path.join(world.project)):
        for name in files:
            path = os.path.join(where, name)
            text = open(path, encoding="utf-8").read()
            for old, new in ODD.items():
                text = text.replace(old, new)
            world.write(path, text)


def adds_up(row):
    """What the whole session has is what its agents have."""
    agents, tools = row["by_agent"], row["by_tool"]
    yield sum(one["requests"] for one in agents) == row["requests"], "requests"
    yield all(sum(one["tokens"][kind] for one in agents) == row["tokens"][kind] for kind in row["tokens"]), "tokens"
    yield sum(one["tools"] for one in agents) == sum(one["calls"] for one in tools), "tools"
    yield sum(one["working_ms"] for one in agents) >= row["working_ms"], "worked"
    yield all(0 <= one["working_ms"] for one in agents), "less than nothing"
    yield len(agents) == row["agents"] + 1, "agents"
    yield len({one["agent"] for one in agents}) == len(agents), "the same agent twice"
    yield {one["agent"] for one in row["path"]} <= {one["agent"] for one in agents}, "who is in the path"


def one(seed):
    rng, said = random.Random(seed), []
    world = World()
    for id in (A, B):
        main = strange(rng)
        world.session(id, main)
        ids = [f"a{n}" for n in range(rng.randrange(0, 6))]
        for agent in ids:
            about = {"agentType": rng.choice(["Explore", None, 5, "x y"]), "description": rng.choice(["zqname", "", None, 7, "\ud83d"]), "toolUseId": rng.choice([f"t{rng.randrange(12)}", None]), "parentAgentId": rng.choice([*ids, "gone", None, "main", 3])}
            world.agent(id, agent, strange(rng), rng.choice([about, about, about, None, "{", "[]"]))
        if MORE:
            more(rng, world, id, ids, main)
    zone = rng.choice(["UTC", "Europe/Madrid", "America/New_York", "Asia/Kathmandu", "Pacific/Apia", "Africa/Monrovia", "<+14>-14", "Pacific/Kiritimati"])
    for words in (["list"], ["list", "--json"], ["show", A], ["show", A, "--json"], ["show", B, "--no-names"], ["cost", "--by", rng.choice(["day", "project", "model", "agent"])], ["cost", "--json", "--since", "0001-01-01", "--until", "9999-12-31"],
                  ["compare", A, B], ["compare", A, B, "--json"], ["page", A, "--out", "a.html"], ["page", B, "--out", "b.html"], ["list", "--since", "2026-12-01"]):
        try:
            code, out, err = world.ask(*words, TZ=zone, timeout=20)
        except subprocess.TimeoutExpired:
            said.append((seed, zone, words, "it does not end"))
            continue
        if code != 0 or "something broke" in err:
            said.append((seed, zone, words, code, err.strip()[:200]))
        page = open(os.path.join(world.home, words[-1]), encoding="utf-8").read() if words[0] == "page" and code == 0 else ""
        if SAID in out + err + page:
            said.append((seed, zone, words, "what was said"))
        if "--json" in words:
            for line in out.splitlines():
                row = json.loads(line)
                if words[0] in ("list", "show"):
                    if None in (row["elapsed_ms"], row["working_ms"], row["waiting_ms"]) or row["elapsed_ms"] != row["working_ms"] + row["waiting_ms"] or min(row["elapsed_ms"], row["working_ms"], row["waiting_ms"]) < 0:
                        said.append((seed, words, "times", row["elapsed_ms"], row["working_ms"], row["waiting_ms"]))
                if words[0] == "show" and (sum(p["ms"] for p in row["path"]) != row["working_ms"] or sum(row["at_once"]["ms"].values()) != row["elapsed_ms"]):
                    said.append((seed, words, "it does not add up"))
                if words[0] == "show":
                    said += [(seed, words, "it does not add up:", what) for fine, what in adds_up(row) if not fine]
    return said


def main():
    first, last = map(int, sys.argv[1].split(".."))
    with ThreadPoolExecutor(6) as pool:
        all_ = [line for some in pool.map(one, range(first, last)) for line in some]
    print(f"  {last - first} pairs of sessions without sense, 12 questions of each: {len(all_)} wrong")
    for line in all_[:25]:
        print("   ", line)


if __name__ == "__main__":
    main()
