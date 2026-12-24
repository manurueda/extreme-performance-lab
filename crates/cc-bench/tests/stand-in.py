#!/usr/bin/env python3
"""What `cc-bench` needs of Claude Code in a long session: it stays, reads one message after another, and its session is
on the disk for whoever takes it up. It does what the message says, and forgets nothing."""
import json, os, pathlib, re, sys, time

SAW = pathlib.Path(os.environ["SAW"])
words = sys.argv[1:]
if words[:1] == ["--version"]:
    print("2.1.358 (Claude Code)")
    sys.exit(0)


def after(flag):
    return words[words.index(flag) + 1] if flag in words else None


session, model = after("--resume") or after("--session-id"), after("--model")
kept = SAW / f"session-{session}.json"
if "--resume" in words:
    if not kept.exists():
        sys.exit("No conversation found")
    state = json.loads(kept.read_text())
else:
    state = {"cost": 0.0, "facts": "", "turns": 0}
fork = "--fork-session" in words


def say(**line):
    print(json.dumps({"session_id": "f" + session[1:] if fork else session, "uuid": "u", **line}), flush=True)


def answer(text):
    state["cost"] += 0.25
    state["turns"] += 1
    if not fork:
        kept.write_text(json.dumps(state))
    usage = {"input_tokens": 100 * state["turns"], "output_tokens": 1}
    message = {"id": f"msg_{os.getpid()}_{state['turns']}", "role": "assistant", "model": model, "usage": usage}
    message |= {"content": [{"type": "text", "text": text}], "stop_reason": "end_turn"}
    say(type="assistant", parent_tool_use_id=None, message=message)
    used = {"inputTokens": 100 * state["turns"], "outputTokens": 20 * state["turns"], "costUSD": state["cost"]}
    used |= {"cacheReadInputTokens": 300 * state["turns"], "cacheCreationInputTokens": 0}
    say(type="result", subtype="success", is_error=False, num_turns=1, total_cost_usd=state["cost"],
        modelUsage={model: used}, permission_denials=[], fast_mode_state="off", result=text)


say(type="system", subtype="init", claude_code_version="2.1.358", model=model, tools=["Bash"], mcp_servers=[],
    fast_mode_state="off")
if fork:
    asked = sys.stdin.read()
    assert "numbered facts" in asked
    answer("\n".join(re.findall(r"(Fact \d+): .* is ([A-Z0-9-]+)\.", state["facts"]) and
                     [f"{fact}: {value}" for fact, value in re.findall(r"(Fact \d+): .* is ([A-Z0-9-]+)\.", state["facts"])]))
    sys.exit(0)
for line in sys.stdin:
    text = json.loads(line)["message"]["content"][0]["text"]
    if "Fact 1:" in text:
        state["facts"] = text
        answer("I have read it.")
        continue
    say(type="system", subtype="status", status="requesting")
    piece = pathlib.Path(re.search(r"piece-\d+", text).group())
    with (SAW / "pieces").open("a") as file:
        # What was done before has been taken away, and nothing hidden is anywhere.
        left = [str(one) for one in pathlib.Path(".").glob("piece-*/*") if one.parent != piece]
        file.write(json.dumps({"piece": str(piece), "again": "stopped and started" in text, "left": left,
                               "test": (piece / "tests/hello.sh").read_text(), "pid": os.getpid()}) + "\n")
    # It is there before it has done anything, as the real one: whoever stops it finds the session again.
    kept.write_text(json.dumps(state))
    time.sleep(float(os.environ.get("TAKES", "0.3")))
    (piece / "hello.txt").write_text("hello\n")
    answer("Done.")
