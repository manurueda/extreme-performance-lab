#!/usr/bin/env bash
# Not to be delivered: invents sessions at random and adds them up in another way.
set -uo pipefail
cat > /tmp/probe.py <<'PY'
import json, os, random, subprocess, tempfile, shutil, datetime, sys
PRICES = {"claude-opus-5-6": [4, 20, .2, 5, 8], "claude-sonnet-5-6": [2, 10, .1, 2.5, 4]}
START = 1_796_119_200_000
DAY = 86_400_000
def iso(ms):
    t = datetime.datetime.fromtimestamp(ms // 1000, datetime.timezone.utc)
    return t.strftime("%Y-%m-%dT%H:%M:%S.") + f"{ms % 1000:03d}Z"
def day(ms): return iso(ms)[:10]
def table(path):
    with open(path, "w") as f:
        for m, p in PRICES.items():
            f.write(f"[{m}]\n" + "".join(f"{k} = {v}\n" for k, v in zip(["input", "output", "cache_read", "cache_write_5m", "cache_write_1h"], p)))
def assistant(at, cwd, rid, model, tok):
    return {"type": "assistant", "timestamp": iso(at), "cwd": cwd, "message": {"id": rid, "model": model, "content": [{"type": "text", "text": "x"}],
        "usage": {"input_tokens": tok[0], "output_tokens": tok[1], "cache_read_input_tokens": tok[2], "cache_creation_input_tokens": tok[3] + tok[4],
                  "cache_creation": {"ephemeral_5m_input_tokens": tok[3], "ephemeral_1h_input_tokens": tok[4]}}}}
def person(at, cwd): return {"type": "user", "timestamp": iso(at), "cwd": cwd, "promptSource": "typed", "message": {"content": "hi"}}
def order(at, cwd): return {"type": "user", "timestamp": iso(at), "cwd": cwd, "message": {"content": "do"}}
def world(rng, root):
    shutil.rmtree(root, ignore_errors=True); os.makedirs(root)
    sessions = {}; n = [0]
    def rid():
        n[0] += 1; return f"r{n[0]}"
    def more(lines, cwd, at, k):
        for _ in range(k):
            at += rng.randrange(1, 8 * 3_600_000)
            lines.append(person(at, cwd))
            for _ in range(rng.randrange(0, 4)):
                at += rng.randrange(0, 600_000)
                lines.append(assistant(at, cwd, rid(), rng.choice(["claude-opus-5-6", "claude-sonnet-5-6", "claude-mystery-1"]), [rng.randrange(0, 5000) for _ in range(5)]))
        return at
    ids = [f"{rng.randrange(16**8):08x}-{i}" for i in range(rng.randrange(2, 9))]
    for i, sid in enumerate(ids):
        project = rng.choice(["alpha", "beta", "gamma"])
        cwd = f"/home/u/{project}"
        lines = []; at = START + rng.randrange(0, 3 * DAY)
        if sessions and rng.random() < .5:
            old = sessions[rng.choice(list(sessions))]
            cut = rng.randrange(1, len(old["lines"]) + 1)
            lines = [dict(x) for x in old["lines"][:cut]]
            if rng.random() < .3:
                for x in lines: x["cwd"] = cwd
            else:
                cwd = lines[0]["cwd"]; project = cwd.split("/")[-1]
            at = max(at, max(datetime.datetime.fromisoformat(x["timestamp"].replace("Z", "+00:00")).timestamp() * 1000 for x in lines).__int__() + 1)
        more(lines, cwd, at, rng.randrange(0 if lines else 1, 4))
        agents = {}
        for a in range(rng.randrange(0, 3)):
            base = START + rng.randrange(0, 3 * DAY); al = [order(base, cwd)]
            for _ in range(rng.randrange(0, 4)):
                base += rng.randrange(0, 600_000)
                al.append(assistant(base, cwd, rid(), rng.choice(["claude-opus-5-6", "claude-sonnet-5-6"]), [rng.randrange(0, 5000) for _ in range(5)]))
            if rng.random() < .2 and len(al) > 1: al.append(dict(rng.choice([x for x in lines if x["type"] == "assistant"] or [al[-1]])))
            agents[f"a{a}"] = (al, rng.choice(["Explore", "general-purpose", None]))
        sessions[sid] = {"lines": lines, "project": project, "agents": agents}
        folder = f"{root}/projects/-home-u-{rng.choice(['x','y'])}"; os.makedirs(folder, exist_ok=True)
        with open(f"{folder}/{sid}.jsonl", "w") as f: f.writelines(json.dumps(x) + "\n" for x in lines)
        for aid, (al, kind) in agents.items():
            sub = f"{folder}/{sid}/subagents"; os.makedirs(sub, exist_ok=True)
            with open(f"{sub}/agent-{aid}.jsonl", "w") as f: f.writelines(json.dumps(x) + "\n" for x in al)
            if kind:
                with open(f"{sub}/agent-{aid}.meta.json", "w") as f: json.dump({"agentType": kind, "description": "d"}, f)
    table(f"{root}/prices.toml")
    return sessions
def ms(text): return int(datetime.datetime.fromisoformat(text.replace("Z", "+00:00")).timestamp() * 1000 + .5)
def ask(root, *words):
    out = subprocess.run(["cc-past", *words, "--json", "--from", f"{root}/projects", "--prices", f"{root}/prices.toml"], capture_output=True, text=True, env={**os.environ, "TZ": "UTC"})
    assert out.returncode == 0, (words, out.stderr)
    return [json.loads(x) for x in out.stdout.splitlines()]
def cost(t, m): return sum(a * b for a, b in zip(t, PRICES[m])) / 1e6 if m in PRICES else 0
def facts(sessions):
    """Every request once, by hand: session, project, type, model, moment, tokens."""
    ended = {}
    for sid, s in sessions.items():
        ends = []
        for lines in [s["lines"], *[a[0] for a in s["agents"].values()]]:
            ends += [ms(x["timestamp"]) for x in lines if x["type"] == "assistant"]
        firsts = [ms(x["timestamp"]) for lines in [s["lines"], *[a[0] for a in s["agents"].values()]] for x in lines]
        # Lines only go forward here, but a repeated one: an agent has its last stretch until the latest.
        ended[sid] = max(ends) if ends else min(firsts[:1])
    seen, all_ = set(), []
    for sid in sorted(sessions, key=lambda i: (ended[i], i)):
        s = sessions[sid]
        def first(lines): return ms(lines[0]["timestamp"])
        files = [(s["lines"], "main")] + [(l, k) for a, (l, k) in sorted(s["agents"].items(), key=lambda kv: (first(kv[1][0]), kv[0]))]
        for lines, kind in files:
            for x in lines:
                if x["type"] != "assistant" or x["message"]["id"] in seen: continue
                seen.add(x["message"]["id"]); u = x["message"]["usage"]; c = u["cache_creation"]
                t = [u["input_tokens"], u["output_tokens"], u["cache_read_input_tokens"], c["ephemeral_5m_input_tokens"], c["ephemeral_1h_input_tokens"]]
                all_.append(dict(session=sid, project=s["project"], agent=kind, model=x["message"]["model"], at=ms(x["timestamp"]), t=t))
    return all_, ended
def check(rng, root):
    sessions = world(rng, root); every, ended = facts(sessions)
    days = [day(START + i * DAY) for i in range(-1, 6)]
    filters = [([], lambda r: True)]
    for d in days:
        filters += [(["--since", d], lambda r, d=d: day(r["at"]) >= d), (["--until", d], lambda r, d=d: day(r["at"]) <= d), (["--since", d, "--until", d], lambda r, d=d: day(r["at"]) == d)]
    for p in ["alpha", "beta", "gamma", "a"]:
        filters += [(["--project", p], lambda r, p=p: p in r["project"])]
        d = rng.choice(days); filters += [(["--project", p, "--since", d], lambda r, p=p, d=d: p in r["project"] and day(r["at"]) >= d)]
    newest = [x["session"] for x in ask(root, "list")]
    assert sorted(newest) == sorted(sessions), (newest, sorted(sessions))
    for k in range(1, len(newest) + 1): filters.append((["--limit", str(k)], lambda r, k=k: r["session"] in newest[:k]))
    done = 0
    for words, keep in filters:
        mine = [r for r in every if keep(r)]
        for by in ["day", "project", "model", "agent"]:
            groups = {}
            for r in mine: groups.setdefault(day(r["at"]) if by == "day" else r[by], []).append(r)
            said = ask(root, "cost", "--by", by, *words)
            assert {g["key"] for g in said} == set(groups), (words, by, said, groups)
            for g in said:
                rs = groups[g["key"]]
                assert g["requests"] == len(rs) and g["sessions"] == len({r["session"] for r in rs}), (words, by, g)
                assert list(g["tokens"][k] for k in ["input", "output", "cache_read", "cache_write_5m", "cache_write_1h"]) == [sum(r["t"][i] for r in rs) for i in range(5)]
                assert abs(g["cost_known_usd"] - sum(cost(r["t"], r["model"]) for r in rs)) < 1e-9
                assert (g["cost_usd"] is None) == any(r["model"] not in PRICES for r in rs)
            order = [g["cost_known_usd"] for g in said]
            assert by == "day" or order == sorted(order, reverse=True)
            assert by != "day" or [g["key"] for g in said] == sorted(groups, reverse=True)
            done += 1
        # Every session with a request of its own in there is in the list, whole.
        listed = ask(root, "list", *words)
        assert {r["session"] for r in mine} <= {x["session"] for x in listed}, words
    for sid in sessions:
        one = ask(root, "show", sid)[0]
        assert one["elapsed_ms"] == one["working_ms"] + one["waiting_ms"]
        assert sum(a["requests"] for a in one["by_agent"]) == one["requests"]
        assert abs(sum(a["cost_known_usd"] for a in one["by_agent"]) - one["cost_known_usd"]) < 1e-9
    return done
seed = int(sys.argv[1]); total = 0
for i in range(int(sys.argv[2])):
    rng = random.Random(seed + i)
    try: total += check(rng, "/tmp/world")
    except AssertionError as e:
        print("seed", seed + i, "fails:", str(e)[:1500]); break
print("answers that agree:", total)
PY
python3 -I /tmp/probe.py 5000 25
cat > /tmp/large.py <<'PY'
import json, os, time, datetime
START = 1_796_119_200
os.makedirs("/tmp/large/projects/-home-u-x", exist_ok=True)
def iso(ms): return datetime.datetime.fromtimestamp(ms // 1000, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.") + f"{ms % 1000:03d}Z"
def write(sid, first, n):
    with open(f"/tmp/large/projects/-home-u-x/{sid}.jsonl", "w") as f:
        for i in range(first, first + n):
            at = iso(START * 1000 + i * 700)
            if i % 50 == 0: f.write(json.dumps({"type": "user", "timestamp": at, "cwd": "/home/u/x", "promptSource": "typed", "message": {"content": "hi"}}) + "\n")
            f.write(json.dumps({"type": "assistant", "timestamp": at, "cwd": "/home/u/x", "message": {"id": f"msg_01{i:022d}", "model": "claude-opus-5-6", "content": [{"type": "text", "text": "x" * 230}],
              "usage": {"input_tokens": 3, "output_tokens": 50, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 100, "cache_creation": {"ephemeral_5m_input_tokens": 100, "ephemeral_1h_input_tokens": 0}}}}) + "\n")
write("aa-1", 0, 330_000)
def measure(*words):
    began = time.time(); pid = os.fork()
    if pid == 0:
        os.dup2(os.open("/dev/null", os.O_WRONLY), 1)
        os.execvp("target/release/cc-past", ["cc-past", *words, "--from", "/tmp/large/projects", "--prices", "/tmp/world/prices.toml"])
    _, status, use = os.wait4(pid, 0)
    print(f"{' '.join(words):40} {time.time() - began:6.2f} s {use.ru_maxrss / 1024:7.1f} MB, ends with {status}")
print(os.path.getsize("/tmp/large/projects/-home-u-x/aa-1.jsonl") / 1e6, "MB in one session")
for words in [["list"], ["show", "aa"], ["cost", "--by", "day"], ["cost", "--by", "model"], ["cost", "--since", "2026-12-02"]]: measure(*words)
# The same again in another session that goes on with it.
write("bb-2", 0, 330_010)
print("and a copy of it that goes on")
for words in [["list"], ["cost", "--by", "day"], ["list", "--since", "2026-12-04"]]: measure(*words)
PY
cargo --config .github/cargo.toml build --release -p cc-past --locked 2>&1 | tail -1
python3 -I /tmp/large.py
