"""Large invented sessions: big.py FOLDER MEGABYTES AGENTS [SESSIONS]"""
import json
import os
import random
import sys

from world import stamp

root, megabytes, agents = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
sessions = int(sys.argv[4]) if len(sys.argv) > 4 else 1
rng = random.Random(7)
words = ["fn main() {\n", "\tlet x = \"SECRET\";\n", "€ and \\ and é\n", "    return a + b;\n", "// nothing\n", "error[E0308]: mismatched types\n", "</div>\n"]
block = "".join(rng.choice(words) for _ in range(400))


def text(size):
    return (block * (size // len(block) + 1))[:size]


def file(path, session, agent, target, when):
    size, n = 0, 0
    with open(path, "w", encoding="utf-8") as out:
        def line(kind, **more):
            nonlocal size
            one = dict(type=kind, uuid="%s-%s-%d" % (session[:8], agent, n), timestamp=stamp(when), sessionId=session, cwd="/home/ana/shop", isSidechain=bool(agent), version="2.1.358", gitBranch="main")
            one.update(more)
            written = json.dumps(one, ensure_ascii=False, separators=(",", ":")) + "\n"
            out.write(written)
            size += len(written.encode())
        line("user", promptSource="typed", message=dict(role="user", content="SECRET"))
        while size < target:
            n += 1
            when += rng.randrange(500, 5000)
            if n % 50 == 0:
                when += 600000
                line("user", promptSource="typed", isMeta=bool(agent), message=dict(role="user", content="SECRET"))
            use = "toolu_%s_%s_%d" % (session[:8], agent, n)
            usage = dict(input_tokens=5, output_tokens=300, cache_read_input_tokens=50000, cache_creation_input_tokens=100, cache_creation=dict(ephemeral_5m_input_tokens=100, ephemeral_1h_input_tokens=0), service_tier="standard")
            for piece in (dict(type="thinking", thinking=text(600), signature="A" * 400), dict(type="text", text=text(300)), dict(type="tool_use", id=use, name=rng.choice(["Bash", "Read", "Edit"]), input=dict(command=text(200)))):
                line("assistant", effort="high", message=dict(id="msg_%s_%s_%d" % (session[:8], agent, n), role="assistant", model="claude-opus-5-6", content=[piece], usage=usage))
            when += rng.randrange(5, 3000)
            big = text(5_000_000 if rng.random() < 0.0008 else rng.choice([500, 2000, 8000, 30000]))
            line("user", toolUseResult=dict(stdout=big, stderr=""), message=dict(role="user", content=[dict(type="tool_result", tool_use_id=use, content=big)]))
            if n % 20 == 0:
                line("file-history-snapshot", snapshot=dict(files={"/home/ana/%d" % k: "x" * 40 for k in range(200)}))
    return when


for at in range(sessions):
    session = "%08x-0000-4000-8000-%012d" % (0xabc00000 + at, at)
    place = os.path.join(root, "-home-ana-shop")
    os.makedirs(os.path.join(place, session, "subagents"), exist_ok=True)
    each = megabytes * 1_000_000 // (agents + 1)
    begin = 1764583200000 + at * 86400000
    file(os.path.join(place, session + ".jsonl"), session, "", each, begin)
    for agent in range(agents):
        name = "a%07x" % agent
        path = os.path.join(place, session, "subagents", "agent-" + name)
        file(path + ".jsonl", session, name, each, begin + agent * 1000)
        open(path + ".meta.json", "w").write(json.dumps(dict(agentType="general-purpose", description="Part %d of the work" % agent, toolUseId="none%d" % agent)))
