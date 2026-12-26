"""The real Claude Code against cc-sim, and what cc-past says of the files that it leaves. Nobody pays, and everything that
is said comes from the scenarios below."""

import collections
import hashlib
import json
import os
import pathlib
import signal
import subprocess
import sys
import tempfile
import urllib.request

VERSION, SHA = "2.1.358", "b4867406bbf4053e627d466a46dde08b509962e4f0cd240deefc08ed440617d5"
ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
THREE = (ROOT / "crates/cc-sim/scenarios/three-agents.toml").read_text()

FULL = """
[[rule]]
name = "summarise"
when = { class = "compaction" }
answer = [{ text = "<analysis>x</analysis><summary>SUMMARY-WORD: two commands ran.</summary>" }]
usage = { input = 600, cache_read = 90000 }
first_event_ms = 400

[[rule]]
name = "one"
times = 1
when = { agent = "main", turn = 1 }
answer = [{ tool = "Bash", input = { command = "echo one", description = "a" } }]
usage = { input = 10, cache_write = 40000 }

[[rule]]
name = "two"
times = 1
when = { agent = "main", turn = 2 }
answer = [{ tool = "Bash", input = { command = "echo two", description = "b" } }]
usage = { input = 10, cache_read = 40000, cache_write = 56000 }

[[rule]]
name = "end"
when = { agent = "main" }
answer = [{ text = "Done." }]
usage = { input = 10, cache_write = 12000 }
"""

TALK = """
[[rule]]
name = "summarise"
when = { class = "compaction" }
answer = [{ text = "<summary>SUMMARY-WORD: they talked.</summary>" }]
usage = { input = 600, cache_read = 30000 }
first_event_ms = 400

[[rule]]
name = "talk"
when = { agent = "main" }
answer = [{ tokens = 40 }]
usage = { input = 10, cache_write = 30000 }
"""

NESTED = """
[[rule]]
name = "launch"
when = { agent = "main", turn = 1 }
answer = [{ tool = "Agent", input = { description = "x", prompt = "OUTER", subagent_type = "general-purpose", run_in_background = false } }]

[[rule]]
name = "the inner one works"
when = { agent = "sub", prompt = "INNER", turn = 1 }
answer = [{ tool = "Bash", input = { command = "sleep 0.3", description = "a" } }]
usage = { input = 7, cache_write = 700 }
first_event_ms = 200

[[rule]]
name = "the inner one ends"
when = { agent = "sub", prompt = "INNER" }
answer = [{ tokens = 30 }]
usage = { input = 8, cache_read = 700 }

[[rule]]
name = "the outer one launches"
when = { agent = "sub", prompt = "OUTER", turn = 1, has_tool = "Agent" }
answer = [{ tool = "Agent", input = { description = "y", prompt = "INNER", subagent_type = "general-purpose", run_in_background = BEHIND } }]
usage = { input = 9, cache_write = 900 }

[[rule]]
name = "the outer one ends"
when = { agent = "sub", prompt = "OUTER" }
answer = [{ tokens = 20 }]
usage = { input = 10, cache_read = 900 }

[[rule]]
name = "end"
when = { agent = "main" }
answer = [{ text = "Done." }]
"""

UNLUCKY = """
[[rule]]
name = "launch the broken one"
when = { agent = "main", turn = 1 }
answer = [{ tool = "Agent", input = { description = "x", prompt = "BROKEN", subagent_type = "general-purpose", run_in_background = false } }]

[[rule]]
name = "it breaks"
when = { agent = "sub", prompt = "BROKEN" }
fail = { http = { status = 400 } }

[[rule]]
name = "launch the slow one"
when = { agent = "main", turn = 2 }
answer = [{ tool = "Agent", input = { description = "y", prompt = "SLOW", subagent_type = "general-purpose", run_in_background = true } }]

[[rule]]
name = "it takes its time"
when = { agent = "sub", prompt = "SLOW" }
answer = [{ tokens = 30 }]
first_event_ms = 60000

[[rule]]
name = "wait a little"
when = { agent = "main", turn = 3 }
answer = [{ tool = "TaskStop", input = { task_id = { "$find" = "agentId: ([A-Za-z0-9_-]+)" } } }]
first_event_ms = 1500

[[rule]]
name = "end"
when = { agent = "main" }
answer = [{ text = "Done." }]
"""

AGAIN = """
[[rule]]
name = "launch"
when = { agent = "main", turn = 1 }
answer = [{ tool = "Agent", input = { description = "x", prompt = "OUTER", subagent_type = "general-purpose", run_in_background = false } }]

[[rule]]
name = "say more to it"
when = { agent = "main", turn = 2 }
answer = [{ tool = "SendMessage", input = { to = { "$find" = "agentId: ([A-Za-z0-9_-]+)" }, summary = "more", message = "MORE" } }]

[[rule]]
name = "the agent"
when = { agent = "sub" }
answer = [{ tokens = 30 }]
usage = { input = 7, cache_write = 700 }
first_event_ms = 300

[[rule]]
name = "end"
when = { agent = "main" }
answer = [{ text = "Done." }]
"""


BOTH = """
[[rule]]
name = "launch one behind"
when = { agent = "main", turn = 1 }
answer = [{ tool = "Agent", input = { description = "behind", prompt = "BEHIND", subagent_type = "general-purpose", run_in_background = true } }]

[[rule]]
name = "call another"
when = { agent = "main", turn = 2 }
answer = [{ tool = "Agent", input = { description = "in front", prompt = "FRONT", subagent_type = "general-purpose", run_in_background = false } }]

[[rule]]
name = "the one behind"
when = { agent = "sub", prompt = "BEHIND" }
answer = [{ tokens = 30 }]
first_event_ms = 4000

[[rule]]
name = "the one in front"
when = { agent = "sub", prompt = "FRONT" }
answer = [{ tokens = 30 }]
first_event_ms = 1500

[[rule]]
name = "end"
when = { agent = "main" }
answer = [{ text = "Done." }]
"""


def get(address):
    with urllib.request.urlopen(address, timeout=120) as answer:
        return answer.read()


def claude():
    path = pathlib.Path(tempfile.mkdtemp()) / "claude"
    body = get(f"https://downloads.claude.ai/claude-code-releases/{VERSION}/linux-x64/claude")
    assert hashlib.sha256(body).hexdigest() == SHA, "that is another program"
    path.write_bytes(body)
    path.chmod(0o755)
    return path


def shape(value, name=""):
    """What a line has, without what it says."""
    if name in ("input", "toolUseResult", "attachment", "snapshot", "data", "tools", "deferred"):
        return "…"
    if isinstance(value, dict):
        return {key: shape(one, key) for key, one in value.items()}
    if isinstance(value, list):
        return [shape(one, name) for one in value]
    return value


def brief(value):
    """What is there, cut short."""
    if isinstance(value, str):
        return value if len(value) < 60 else value[:40] + f"… ({len(value)})"
    if isinstance(value, dict):
        return {key: brief(one) for key, one in list(value.items())[:40]}
    if isinstance(value, list):
        return [brief(one) for one in value[:3]] + ([f"… ({len(value)})"] if len(value) > 3 else [])
    return value


def one_line(line):
    keep = ["type", "subtype", "promptSource", "origin", "isMeta", "isCompactSummary", "isSidechain", "isApiErrorMessage", "agentId", "effort"]
    said = {key: line[key] for key in keep if key in line}
    said["at"] = line.get("timestamp", "-")[11:23]
    message = line.get("message")
    if isinstance(message, dict):
        content = message.get("content")
        said["id"], said["model"] = message.get("id", "")[-6:], message.get("model")
        if isinstance(content, str):
            said["text"] = content[:60]
        else:
            said["blocks"] = [
                one.get("type") + ":" + str(one.get("name") or one.get("tool_use_id", one.get("text", "")))[:40] for one in content or []
            ]
        if "usage" in message:
            use = message["usage"]
            said["usage"] = [use.get(key) for key in ("input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens")]
    if line.get("type") == "attachment":
        said["attachment"] = line["attachment"].get("type")
    return said


SEEDS = iter(range(101, 1000))


def begin(scenario, work):
    """Each one with its own seed: with the same one, the answers of two sessions would have the same names."""
    out = pathlib.Path(tempfile.mkdtemp())
    if "seed =" not in scenario:
        scenario = f"seed = {next(SEEDS)}\n{scenario}"
    (out / "scenario.toml").write_text(scenario)
    sim = subprocess.Popen(
        ["cc-sim", "serve", "--scenario", out / "scenario.toml", "--set", f"dir={work}", "--events", out / "events.jsonl", "--json"],
        stdout=subprocess.PIPE, text=True)
    return out, sim, json.loads(sim.stdout.readline())["url"]


def look(home, out, show=True):
    events = [json.loads(one) for one in (out / "events.jsonl").read_text().splitlines()]
    truth = [one for one in events if one["kind"] == "request_finished"]
    sessions = sorted({one.get("session_id") for one in events if one.get("session_id")})
    projects = home / ".claude/projects"
    files = sorted(path for path in projects.rglob("*") if path.is_file())
    for path in files:
        print("FILE", path.relative_to(projects))
        if path.suffix == ".json":
            print("   ", json.dumps(shape(json.loads(path.read_text()))))
        elif path.suffix == ".record":
            for line in path.read_text(errors="replace").splitlines()[:4]:
                try:
                    print("    record:", json.dumps(brief(json.loads(line)))[:1500])
                except ValueError:
                    print("    record, and no JSON:", line[:200])
        elif path.suffix == ".jsonl" and show:
            for line in path.read_text().splitlines():
                line = json.loads(line)
                if line.get("type") == "cost-state" or line.get("subtype") == "compact_boundary":
                    print("    whole:", json.dumps(brief(line))[:1200])
                elif line.get("type") in ("user", "assistant", "system", "attachment", "progress", "summary") or "message" in line:
                    print("   ", json.dumps(one_line(line)))
                else:
                    print("    other:", line.get("type"), sorted(line)[:8])
    ask = lambda *words: subprocess.run(
        ["cc-past", *words, "--from", str(projects), "--prices", str(ROOT / "crates/cc-past/prices.toml")],
        env={"PATH": os.environ["PATH"], "HOME": str(home), "TZ": "UTC"}, capture_output=True, text=True)
    listed = ask("list", "--json")
    print("list:", listed.stderr.strip())
    for line in listed.stdout.splitlines():
        one = json.loads(line)
        print("   ", {key: one[key] for key in ("session", "rounds", "agents", "requests", "elapsed_ms", "working_ms", "waiting_ms", "tokens", "cost_usd", "broken_lines")})
    real = collections.Counter()
    for one in truth:
        real["requests"] += 1
        for key in ("input", "output", "cache_read", "cache_write"):
            real[key] += one["usage"][key]
        real["of " + str(one.get("agent_id") or "main")] += 1
    print("the provider says:", dict(real), "sessions", len(sessions))
    seen = {one["request_id"] for one in truth}
    # What each file has that the provider answered, and what it never got into a file.
    ids = set()
    for path in files:
        if path.suffix == ".jsonl":
            for line in path.read_text().splitlines():
                line = json.loads(line)
                if line.get("type") == "assistant":
                    ids.add(line.get("requestId") or line["message"]["id"])
    print("requests in no file:", [(one.get("query_source") or one.get("agent_id") or "main", one["usage"]) for one in truth if one["request_id"] not in ids][:6])
    for line in listed.stdout.splitlines()[:1]:
        one = json.loads(ask("show", json.loads(line)["session"], "--json").stdout)
        print("agents:", [(a["agent"], a["name"], a["type"], a["parent"], a["effort"], a["stretches"], a["working_ms"], a["requests"], a["path_ms"]) for a in one["by_agent"]])
        print("rounds:", [(r["n"], r["started"][11:23], r["ended"][11:23], r["working_ms"], r["requests"]) for r in one["by_round"]])
        print("tools:", [(t["tool"], t["calls"], t["failed"], t["unfinished"], t["total_ms"]) for t in one["by_tool"]])
        print("at once:", one["at_once"], "path:", [(p["agent"], p["started"][17:23], p["ms"]) for p in one["path"]])
    return sessions


def play(program, name, scenario, says=None, more=(), home=None, work=None, show=True, first="Do what the scenario says."):
    print(f"\n=== {name}", flush=True)
    home = home or pathlib.Path(tempfile.mkdtemp()).resolve()
    work = work or pathlib.Path(tempfile.mkdtemp(prefix="shop-")).resolve()
    out, sim, url = begin(scenario, work)
    words = [program, "-p", "--model", "claude-opus-5-6", "--output-format", "stream-json", "--verbose", "--permission-mode", "bypassPermissions", *more]
    given = None
    if says is None:
        words.insert(2, first)
    else:
        words += ["--input-format", "stream-json"]
        given = "".join(json.dumps({"type": "user", "message": {"role": "user", "content": one}}) + "\n" for one in says)
    env = {
        "PATH": os.environ["PATH"], "HOME": str(home), "ANTHROPIC_BASE_URL": url, "ANTHROPIC_API_KEY": "cc-sim",
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_AUTOUPDATER": "1", "CLAUDE_CODE_DISABLE_FAST_MODE": "1",
        "CLAUDE_CODE_GATEWAY_HINT_HEADERS": "1", "TZ": "UTC",
    }
    if name == "full":
        env["CLAUDE_CODE_AUTO_COMPACT_WINDOW"] = "100000"
    if "CLAUDE_CODE_FORK_SUBAGENT" in os.environ:
        env["CLAUDE_CODE_FORK_SUBAGENT"] = "1"
    done = subprocess.run(words, cwd=work, env=env, input=given, capture_output=True, text=True, timeout=150)
    sim.send_signal(signal.SIGTERM)
    report = json.loads(sim.stdout.read().splitlines()[-1])
    sim.wait(timeout=20)
    print("claude ended with", done.returncode, "| the scenario:", {k: v for k, v in report.items() if k != "rules"}, done.stderr[:300])
    sessions = look(home, out, show)
    return home, work, sessions


def main():
    program = claude()
    for part in sys.argv[1:] or ["three", "nested", "behind", "unlucky", "again", "full", "talk", "resumed"]:
        try:
            if part == "three":
                play(program, "three", THREE)
            elif part == "nested":
                play(program, "nested", NESTED.replace("BEHIND", "false"))
            elif part == "behind":
                play(program, "behind", NESTED.replace("BEHIND", "true"))
            elif part == "unlucky":
                play(program, "unlucky", UNLUCKY)
            elif part == "again":
                play(program, "again", AGAIN)
            elif part == "full":
                play(program, "full", FULL)
            elif part == "talk":
                play(program, "talk", TALK, says=["Do what the scenario says.", "And more.", "/compact", "And the rest."])
            elif part == "both":
                play(program, "both", BOTH)
            elif part == "resumed":
                home, work, sessions = play(program, "before", TALK, show=False)
                play(program, "resumed", TALK, more=["--resume", sessions[0]], home=home, work=work, show=False, first="Go on.")
                play(program, "forked", TALK, more=["--resume", sessions[0], "--fork-session"], home=home, work=work, first="Another way.")
        except Exception as problem:
            print(f"!! {part}: {type(problem).__name__}: {problem}")


if __name__ == "__main__":
    main()
