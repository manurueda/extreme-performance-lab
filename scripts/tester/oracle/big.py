#!/usr/bin/env python3
"""Invents one session of so many megabytes, to measure: big.py OUT MB [AGENTS]. Half is in the main file, with some lines of 5 MB."""

import json
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gen import stamp

out, size = sys.argv[1], int(sys.argv[2]) * 1_000_000
many = int(sys.argv[3]) if len(sys.argv) > 3 else 150
rng = random.Random(7)
words = ["fn main() {", "error[E0308]: mismatched types", "    let x = y.unwrap();\\n", "\u00e9", "\"quoted\"", "/home/zqprivate/shop/src/lib.rs:12", "\t", "0123456789" * 6]
chunk = " ".join(rng.choice(words) for _ in range(20000))
session = "5f3c0000-0000-4000-8000-0000000000e1"
folder = os.path.join(out, "-home-ana-shop")
inside = os.path.join(folder, session, "subagents")
os.makedirs(inside, exist_ok=True)
base = 1_796_119_200_000


def text(length):
    at = rng.randrange(0, len(chunk) - 1000)
    piece = chunk[at:] + chunk
    while len(piece) < length:
        piece += chunk
    return piece[:length]


def fill(path, limit, agent, begin):
    at, wrote, n = begin, 0, 0
    with open(path, "w") as file:
        def put(line, when):
            nonlocal wrote
            whole = {"uuid": f"u-{agent}-{n}-{wrote}", "timestamp": stamp(when), "sessionId": session, "cwd": "/home/ana/shop", "isSidechain": agent != "main", **line}
            said = json.dumps(whole, ensure_ascii=False) + "\n"
            file.write(said)
            wrote += len(said.encode())
        first = {"type": "user", "message": {"role": "user", "content": text(2000)}}
        put({**first, "promptSource": "typed"} if agent == "main" else first, at)
        while wrote < limit:
            n += 1
            id_, usage = f"msg-{agent}-{n}", {"input_tokens": 3, "output_tokens": 200, "cache_read_input_tokens": 50000, "cache_creation_input_tokens": 700, "cache_creation": {"ephemeral_5m_input_tokens": 0, "ephemeral_1h_input_tokens": 700}}
            message = lambda block: {"type": "assistant", "effort": "medium", "message": {"id": id_, "role": "assistant", "model": "claude-opus-5-6", "content": [block], "stop_reason": "tool_use", "usage": usage}}
            put(message({"type": "thinking", "thinking": text(400), "signature": "x" * 300}), at + 900)
            put(message({"type": "tool_use", "id": f"toolu-{agent}-{n}", "name": rng.choice(["Bash", "Read", "Edit"]), "input": {"command": text(300)}}), at + 1500)
            large = 5_000_000 if agent == "main" and n % 400 == 0 else rng.choice([200, 2000, 2000, 9000, 30000])
            result = text(large)
            put({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": f"toolu-{agent}-{n}", "content": result}]}, "toolUseResult": {"stdout": result}}, at + 4000)
            at += 5000
    return at


fill(os.path.join(folder, session + ".jsonl"), size // 2 if many else size, "main", base)
for number in range(many):
    name = f"a{number:015x}"
    fill(os.path.join(inside, f"agent-{name}.jsonl"), size // 2 // many, name, base + 10_000 + number * 700)
    with open(os.path.join(inside, f"agent-{name}.meta.json"), "w") as file:
        json.dump({"agentType": "general-purpose", "description": f"Part {number}", "toolUseId": f"toolu-main-{number + 1}", "spawnDepth": 1, "model": "claude-opus-5-6", "effort": "medium", "finished": True}, file)
