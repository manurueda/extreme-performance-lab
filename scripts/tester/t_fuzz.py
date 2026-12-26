"""Files that make no sense, with the program that stops if a sum does not fit: it may never break. t_fuzz.py SEEDS"""

import random
from concurrent.futures import ThreadPoolExecutor

from kit import *

A, B = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002"
FAR = ["-009999-01-02T02:00:00Z", "0000-01-01T00:00:00Z", "0001-01-01T00:00:00.001Z", "1900-01-01T00:00:00Z", "1969-12-31T23:59:59.999Z", "1970-01-01T00:00:00Z", "2026-10-25T00:59:59.999Z", "2026-10-25T01:00:00Z",
       "2262-04-11T23:47:16.854Z", "9999-12-30T21:59:59.999Z", "9999-12-31T23:59:59.999Z", "2026-12-01T10:00:00.123456789Z", "2026-12-01T10:00:00+14:00", "2016-12-31T23:59:60Z", "", "yesterday", None, 17, {}]
NUMBERS = [0, 1, -1, 10**9, 10**12, 2**63 - 1, 2**63, 2**64, -(2**63), 1e308, 1.5, "7", None, [], True]
NAMES = ["Bash", "Agent", "Task", "", "a" * 300, "/x", "?", "mcp__x__y", "\ud83d", None, 7]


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


def one(seed):
    rng, said = random.Random(seed), []
    world = World()
    for id in (A, B):
        world.session(id, strange(rng))
        ids = [f"a{n}" for n in range(rng.randrange(0, 6))]
        for agent in ids:
            about = {"agentType": rng.choice(["Explore", None, 5, "x y"]), "description": rng.choice(["zqname", "", None, 7, "\ud83d"]), "toolUseId": rng.choice([f"t{rng.randrange(12)}", None]), "parentAgentId": rng.choice([*ids, "gone", None, "main", 3])}
            world.agent(id, agent, strange(rng), rng.choice([about, about, about, None, "{", "[]"]))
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
        if SAID in out + err:
            said.append((seed, zone, words, "what was said"))
        if "--json" in words:
            for line in out.splitlines():
                row = json.loads(line)
                if words[0] in ("list", "show"):
                    if None in (row["elapsed_ms"], row["working_ms"], row["waiting_ms"]) or row["elapsed_ms"] != row["working_ms"] + row["waiting_ms"] or min(row["elapsed_ms"], row["working_ms"], row["waiting_ms"]) < 0:
                        said.append((seed, words, "times", row["elapsed_ms"], row["working_ms"], row["waiting_ms"]))
                if words[0] == "show" and (sum(p["ms"] for p in row["path"]) != row["working_ms"] or sum(row["at_once"]["ms"].values()) != row["elapsed_ms"]):
                    said.append((seed, words, "it does not add up"))
    return said


def main():
    first, last = map(int, sys.argv[1].split(".."))
    with ThreadPoolExecutor(6) as pool:
        all_ = [line for some in pool.map(one, range(first, last)) for line in some]
    print(f"  {last - first} pairs of sessions without sense, 12 questions of each: {len(all_)} wrong")
    for line in all_[:25]:
        print("   ", line)


main()
