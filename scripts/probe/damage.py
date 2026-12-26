"""Files that somebody has hurt: whatever is in them, the numbers add up, nothing private comes out and nobody falls over."""
import json
import os
import random
import shutil
import sys
import tempfile

import check
import reference
import world
from check import PRICES, lines, run, say

OTHERS = [None, 5, -1, 1.5, "x", "", [], {}, True, [None], {"a": {"b": []}}, "2026-12-01", "9" * 40]


def files(root):
    return sorted(os.path.join(folder, name) for folder, _, names in os.walk(root) for name in names)


def another_shape(value, rng):
    """The same with something else in one place."""
    if isinstance(value, dict) and value and rng.random() < 0.8:
        key = rng.choice(sorted(value))
        if rng.random() < 0.15:
            return {k: v for k, v in value.items() if k != key}
        return dict(value, **{key: another_shape(value[key], rng)})
    if isinstance(value, list) and value and rng.random() < 0.8:
        at = rng.randrange(len(value))
        return value[:at] + [another_shape(value[at], rng)] + value[at + 1:]
    return rng.choice(OTHERS)


def hurt(root, rng):
    for path in files(root):
        if path.endswith(".meta.json"):
            how = rng.random()
            if how < 0.15:
                os.remove(path)
            elif how < 0.25:
                open(path, "w").write("{SECRET broken")
            elif how < 0.5:
                meta = json.load(open(path))
                others = [name[6:-10] for name in os.listdir(os.path.dirname(path)) if name.endswith(".meta.json")]
                meta["parentAgentId"] = rng.choice(others + ["nobody", "main", "../SECRET", 7, ""])
                if rng.random() < 0.3:
                    meta.pop("toolUseId", None)
                open(path, "w").write(json.dumps(meta))
            continue
        if not path.endswith(".jsonl"):
            continue
        how = rng.random()
        if how < 0.06:
            os.remove(path)
            continue
        raw = open(path, "rb").read()
        texts = raw.split(b"\n")
        for _ in range(rng.randrange(0, 5)):
            at = rng.randrange(len(texts))
            what = rng.randrange(8)
            if what == 0:
                texts[at] = texts[at][:rng.randrange(len(texts[at]) + 1)]
            elif what == 1:
                texts[at] = b"\0" * 50
            elif what == 2:
                texts.insert(at, texts[at])
            elif what == 3:
                texts[at] = b"\xff\xfeSECRET"
            elif what == 4 and len(texts) > 1:
                other = rng.randrange(len(texts))
                texts[at], texts[other] = texts[other], texts[at]
            elif what == 5:
                texts[at] = b"[1, 2, \"SECRET\"]"
            else:
                try:
                    texts[at] = json.dumps(another_shape(json.loads(texts[at]), rng)).encode()
                except ValueError:
                    pass
        if rng.random() < 0.2:
            # From here on the clock is another one.
            shift, begins = rng.randrange(-7200, 7200) * 1000, rng.randrange(len(texts))
            for at in range(begins, len(texts)):
                try:
                    one = json.loads(texts[at])
                    one["timestamp"] = world.stamp(reference.ms(one["timestamp"]) + shift)
                    texts[at] = json.dumps(one).encode()
                except (ValueError, KeyError, TypeError):
                    pass
        text = b"\n".join(texts)
        if rng.random() < 0.1:
            text = text[:rng.randrange(len(text) + 1)]
        open(path, "wb").write(text)


def holds(root, prices, seed):
    code, out, err = run("list", "--json", "--from", root, "--prices", prices)
    say(code == 0 and "panick" not in err and "SECRET" not in out + err, "hurt: list", (seed, code, err[:600]))
    listed = lines(out)
    for one in listed:
        say(one["elapsed_ms"] == one["working_ms"] + one["waiting_ms"] and min(one["elapsed_ms"], one["working_ms"], one["waiting_ms"]) >= 0, "hurt: the sums of list", (seed, one))
        code, out, err = run("show", one["session"], "--json", "--from", root, "--prices", prices)
        say(code == 0 and "panick" not in err and "SECRET" not in out + err, "hurt: show", (seed, code, err[:600]))
        if code:
            continue
        got = json.loads(out)
        say(all(got[key] == one[key] for key in one), "hurt: show and list say the same", (seed, one["session"]))
        say(sum(got["at_once"]["ms"].values()) == got["elapsed_ms"], "hurt: at once", (seed, one["session"], got["at_once"], got["elapsed_ms"]))
        keys = sorted(map(int, got["at_once"]["ms"]))
        say(keys == list(range(got["at_once"]["most"] + 1)), "hurt: at once has no holes", (seed, keys))
        say(sum(piece["ms"] for piece in got["path"]) == got["working_ms"], "hurt: the path is the work", (seed, one["session"], sum(piece["ms"] for piece in got["path"]), got["working_ms"]))
        spans = {agent["agent"]: [(reference.ms(s["started"]), reference.ms(s["ended"])) for s in agent["spans"]] for agent in got["by_agent"]}
        before = None
        for piece in got["path"]:
            start = reference.ms(piece["started"])
            end = start + piece["ms"]
            say(any(a <= start and end <= b for a, b in spans[piece["agent"]]), "hurt: a piece inside of a stretch", (seed, one["session"], piece))
            say(before is None or before <= start, "hurt: pieces in order", (seed, one["session"], piece))
            before = end
        say(sum(agent["requests"] for agent in got["by_agent"]) == got["requests"], "hurt: requests of agents", (seed, one["session"]))
        say(sum(agent["tools"] for agent in got["by_agent"]) == sum(tool["calls"] for tool in got["by_tool"]), "hurt: tools of agents", (seed, one["session"]))
        say(len(got["by_round"]) == got["rounds"] and len(got["by_agent"]) == got["agents"] + 1, "hurt: how many", (seed, one["session"]))
        say(all(r["working_ms"] >= 0 and r["started"] <= r["ended"] for r in got["by_round"]), "hurt: rounds", (seed, one["session"]))
        say(sum(r["working_ms"] for r in got["by_round"]) <= got["working_ms"] and sum(r["requests"] for r in got["by_round"]) <= got["requests"], "hurt: rounds are parts", (seed, one["session"]))
        say(all(t["longest_ms"] <= t["total_ms"] and t["unfinished"] + t["failed"] <= t["calls"] for t in got["by_tool"]), "hurt: tools", (seed, one["session"]))
    sums = set()
    for by in ("day", "project", "model", "agent"):
        code, out, err = run("cost", "--by", by, "--json", "--from", root, "--prices", prices)
        say(code == 0 and "panick" not in err and "SECRET" not in out + err, "hurt: cost", (seed, by, code, err[:600]))
        groups = lines(out)
        sums.add((sum(g["requests"] for g in groups), tuple(sum(g["tokens"][k] for g in groups) for k in reference.KINDS)))
    say(len(sums) <= 1, "hurt: cost is the same in every way", (seed, sums))
    # And in every other command, as text.
    for ask in [["list"], ["cost"], ["compare", listed[0]["session"], listed[-1]["session"]] if listed else ["list"]] + [["show", one["session"]] for one in listed[:2]]:
        code, out, err = run(*ask, "--from", root, "--prices", prices)
        say(code == 0 and "panick" not in err and "SECRET" not in out + err, "hurt: as text", (seed, ask, code, err[:600]))
    if listed:
        page = os.path.join(root, "..", "page-%d.html" % seed)
        code, out, err = run("page", listed[0]["session"], "--from", root, "--prices", prices, "--out", page)
        say(code == 0 and "panick" not in err and "SECRET" not in out + err + open(page, encoding="utf-8").read(), "hurt: page", (seed, code, err[:600]))


def main():
    many = int(sys.argv[1]) if len(sys.argv) > 1 else 60
    top = tempfile.mkdtemp()
    prices = os.path.join(top, "prices.toml")
    check.table(prices, PRICES)
    for seed in range(1000, 1000 + many):
        root = os.path.join(top, "w%d" % seed)
        world.make(root, seed, sessions=4)
        hurt(root, random.Random(seed))
        try:
            holds(root, prices, seed)
        except Exception as problem:
            say(False, "a step fell over", (seed, repr(problem)[:600]))
        shutil.rmtree(root)
    print("%d right, %d wrong" % (check.good, check.bad))


if __name__ == "__main__":
    main()
