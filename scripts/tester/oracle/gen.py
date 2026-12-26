#!/usr/bin/env python3
"""Invents folders like the one of Claude Code, with everything that formato.md tells of, from a seed.

    gen.py OUT SEED [--sessions N] [--small]

Every private text has the word `zqprivate` in it, every name that may be shown `zqname`, so that whoever looks for a leak
only has to look for them.
"""

import json
import os
import random
import sys

MODELS = ["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5", "claude-unpriced-1"]
TOOLS = ["Bash", "Read", "Edit", "Grep", "WebFetch", "mcp__things__find"] + [f"mcp__zqserver_with_a_long_name__find_the_part_{n}" for n in range(int(os.environ.get("ZQ_TOOLS", 0)))]
EFFORTS = ["low", "medium", "high", "max", None]


def stamp(ms):
    import datetime

    whole = datetime.datetime(1970, 1, 1) + datetime.timedelta(milliseconds=ms)
    return whole.strftime("%Y-%m-%dT%H:%M:%S.") + f"{ms % 1000:03d}Z"


class Agent:
    def __init__(self, sim, name, depth, parent=None):
        self.sim, self.name, self.depth, self.parent = sim, name, depth, parent
        self.lines = []
        self.pending = []  # (when it ends, child)
        self.children = []
        self.model = sim.rng.choice(MODELS[:3] if sim.rng.random() < 0.9 else MODELS)
        self.effort = sim.rng.choice(EFFORTS)
        self.busy_until = 0
        self.kids_done = []

    def put(self, at, line):
        cwd = self.sim.cwd if at is None or at < self.sim.moved else self.sim.cwd + "/zqprivatesub"
        base = {"uuid": self.sim.uid("u"), "sessionId": self.sim.session, "cwd": cwd, "version": "2.1.358"}
        if at is not None:
            base["timestamp"] = self.sim.clock(at)
        base["isSidechain"] = self.parent is not None
        if self.parent is not None:
            base["agentId"] = self.name
        base.update(line)
        self.lines.append(json.dumps(base, ensure_ascii=False))
        if self.sim.rng.random() < self.sim.noise:
            self.sim.noise_line(self, at)


def blocks(line):
    message = line.get("message")
    content = message.get("content") if isinstance(message, dict) else None
    return content if isinstance(content, list) else []


class Sim:
    odd = False

    def __init__(self, rng, base, project, noise=0.08, small=False):
        self.rng, self.base, self.noise, self.small = rng, base, noise, small
        self.count = 0
        self.most = rng.choice([0, 3, 8, 8, 25]) if not small else rng.choice([0, 2, 4, 6])
        self.most = int(os.environ.get("ZQ_AGENTS", self.most))
        self.session = "%08x-%04x-4%03x-a%03x-%012x" % (
            rng.getrandbits(32), rng.getrandbits(16), rng.getrandbits(12), rng.getrandbits(12), rng.getrandbits(48))
        self.cwd = project
        self.agents = []
        self.told = 0
        self.moved = base + rng.randint(1, 4_000_000) if rng.random() < 0.3 else float("inf")
        self.back = (base + rng.randint(1, 600_000), rng.choice([50, 3_000, 90_000, 4_000_000])) if rng.random() < 0.25 else None

    def clock(self, at):
        """What the computer says that it is. Somebody can have set it back."""
        return stamp(at - self.back[1] if self.back and at >= self.back[0] else at)

    def uid(self, what):
        self.count += 1
        return f"{what}_{self.session[:8]}_{self.count}"

    def private(self):
        words = ["alpha", "beta", "gamma \u00e9\u00e8 \U0001f600", "delta\\n", "\"quoted\"", "</script>", "\u202e", "x" * self.rng.randint(0, 60)]
        return f"zqprivate{self.rng.getrandbits(20)} " + " ".join(self.rng.sample(words, 3))

    def usage(self):
        r = self.rng
        five, hour = r.randint(0, 2000), r.randint(0, 3000)
        usage = {"input_tokens": r.randint(0, 50), "output_tokens": r.randint(1, 3000),
                 "cache_read_input_tokens": r.randint(0, 90000), "cache_creation_input_tokens": five + hour}
        if r.random() < 0.8:
            usage["cache_creation"] = {"ephemeral_5m_input_tokens": five, "ephemeral_1h_input_tokens": hour}
        usage["service_tier"] = "standard"
        return usage

    # ---- lines -------------------------------------------------------------------------------------------------
    def noise_line(self, agent, at):
        r = self.rng
        kind = r.randrange(16)
        text = self.private()
        put = lambda line: agent.lines.append(json.dumps(line, ensure_ascii=False))
        when = {"timestamp": self.clock(at + r.randint(0, 5))} if at is not None else {}
        if kind == 0:
            put({"type": "custom-title", "customTitle": text, "sessionId": self.session})
        elif kind == 1:
            put({"type": "ai-title", "aiTitle": text, "sessionId": self.session})
        elif kind == 2:
            put({"type": "last-prompt", "lastPrompt": text})
        elif kind == 3:
            put({"type": "file-history-snapshot", "snapshot": {"trackedFileBackups": {text: 1}, "timestamp": "2020-01-01T00:00:00.000Z"}})
        elif kind == 4:
            put({"type": "summary", "summary": text, "leafUuid": "x"})
        elif kind == 5:
            put({"type": "system", "subtype": "turn_duration", "durationMs": 5, "content": text, **when})
        elif kind == 6:
            put({"type": "attachment", "attachment": {"type": "queued_command", "prompt": text}, **when})
        elif kind == 7:
            put({"type": "queue-operation", "operation": "enqueue", "content": text, **when})
        elif kind == 8 and agent.parent is None:
            put({"type": "user", "isMeta": True, "message": {"role": "user", "content": f"<system-reminder>{text}</system-reminder>"},
                 "uuid": self.uid("u"), "cwd": self.cwd, **when})
        elif kind == 9 and agent.parent is None:
            tag = r.choice(["<command-name>", "<local-command-stdout>", "<local-command-caveat>"])
            put({"type": "user", "message": {"role": "user", "content": f"{tag}{text}"}, "uuid": self.uid("u"), "cwd": self.cwd, **when})
        elif kind == 10:
            agent.lines.append('{"type":"assistant","message":{"id":"msg_x","content":"' + "zqprivate broken")  # cut
            self.broken += 1
        elif kind == 11:
            agent.lines.append("")
        elif kind == 12:
            put({"type": "zq-never-seen", "payload": [1, {"deep": text}], **when})
        elif kind == 13:
            agent.lines.append("not json zqprivate at all")
            self.broken += 1
        elif kind == 14:
            put({"type": "assistant", "isApiErrorMessage": True, "uuid": self.uid("u"), "cwd": self.cwd, **when,
                 "message": {"id": self.uid("syn"), "role": "assistant", "model": "<synthetic>",
                             "content": [{"type": "text", "text": text}],
                             "usage": {"input_tokens": 0, "output_tokens": 0, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0}}})
        else:
            put({"type": "mode", "mode": "default", "note": text})

    def message(self, agent, at, blocks):
        """An answer of the model, one line for each block, from `at` on. Gives when each line was written."""
        r = self.rng
        id_, usage = self.uid("msg"), self.usage()
        model = agent.model if r.random() < 0.95 else r.choice(MODELS)
        times = []
        for n, block in enumerate(blocks):
            at += r.randint(1, 900)
            shown = dict(usage)
            if n < len(blocks) - 1 and r.random() < 0.2:
                shown["output_tokens"] = r.randint(0, usage["output_tokens"])  # the last one counts
            line = {"type": "assistant", "message": {"id": id_, "role": "assistant", "model": model, "type": "message",
                                                      "content": [block], "stop_reason": None, "usage": shown}}
            if agent.effort:
                line["effort"] = agent.effort
            agent.put(at, line)
            times.append(at)
        return times

    def result(self, agent, at, ids, failed=False):
        r = self.rng
        blocks = []
        for id_ in ids:
            block = {"type": "tool_result", "tool_use_id": id_, "content": self.private() if r.random() < 0.5 else [{"type": "text", "text": self.private()}]}
            if failed:
                block["is_error"] = True
            elif r.random() < 0.3:
                block["is_error"] = False
            blocks.append(block)
        agent.put(at, {"type": "user", "message": {"role": "user", "content": blocks}, "toolUseResult": {"stdout": self.private()}})

    # ---- somebody works ------------------------------------------------------------------------------------------
    def turn(self, agent, at):
        """Works from `at` on, and gives when it stopped."""
        r = self.rng
        for _ in range(r.randint(0 if r.random() < 0.05 else 1, 3 if self.small else 5)):
            what = r.random()
            if what < 0.3:
                at = self.message(agent, at, [{"type": r.choice(["text", "thinking"]), "text": self.private()} for _ in range(r.randint(1, 3))])[-1]
            elif what < 0.7 or agent.depth >= 3:
                at = self.tools(agent, at)
            elif what < 0.85:
                at = self.launch(agent, at, background=False)
            elif what < 0.95:
                at = self.launch(agent, at, background=True)
            elif agent.kids_done and self.told < 6:
                self.told += 1
                at = self.tell(agent, at)
        if r.random() < 0.8:
            at = self.message(agent, at, [{"type": "text", "text": self.private()}])[-1]
        elif r.random() < 0.1:
            agent.put(at + 10, {"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": "[Request interrupted by user]"}]}})
        return at

    def tools(self, agent, at):
        r = self.rng
        ids = [self.uid("toolu") for _ in range(r.choice([1, 1, 1, 2, 3]))]
        names = [r.choice(TOOLS) for _ in ids]
        times = self.message(agent, at, [{"type": "tool_use", "id": i, "name": n, "input": {"command": self.private(), "file_path": "/home/zqprivate/x"}} for i, n in zip(ids, names)])
        if r.random() < 0.03:
            return times[-1]  # nobody answers
        ends = sorted((t + r.randint(1, 30000), i) for t, i in zip(times, ids))
        if len(ids) > 1 and r.random() < 0.3:
            at = max(e for e, _ in ends)
            self.result(agent, at, [i for _, i in ends], failed=r.random() < 0.2)
            return at
        for end, i in ends:
            end = max(end, times[-1] + 1)
            self.result(agent, end, [i], failed=r.random() < 0.2)
            at = max(at, end)
        return at

    def launch(self, agent, at, background):
        r = self.rng
        many = min(r.choice([1, 2, 3, 5]), self.most - len(self.agents))
        if many <= 0:
            return self.tools(agent, at)
        ids = [self.uid("toolu") for _ in range(many)]
        times = self.message(agent, at, [{"type": "tool_use", "id": i, "name": "Agent", "input": {"prompt": self.private(), "description": "zqname"}} for i in ids])
        ends = []
        for t, i in zip(times, ids):
            child = Agent(self, "a%015x" % r.getrandbits(60), agent.depth + 1, agent)
            child.use = i
            agent.children.append(child)
            self.agents.append(child)
            begin = t + r.randint(1, 500)
            child.put(begin, {"type": "user", "message": {"role": "user", "content": self.private()}})
            end = self.finish(child, self.turn(child, begin))
            ends.append((end, i, child))
        if background:
            at = max(times[-1], times[-1]) + r.randint(1, 50)
            for _, i, child in ends:
                self.result(agent, at, [i])
                at += r.randint(1, 20)
            agent.pending += [(end, child) for end, _, child in ends]
            return at
        for end, i, child in sorted(ends, key=lambda one: one[0]):
            end = max(end + r.randint(1, 100), at, times[-1] + 1)
            self.result(agent, end, [i], failed=r.random() < 0.1)
            at = end
            agent.kids_done.append(child)
        return at

    def tell(self, agent, at):
        """A message for a child that had finished. It goes on in the same file."""
        r = self.rng
        child = r.choice(agent.kids_done)
        i = self.uid("toolu")
        at = self.message(agent, at, [{"type": "tool_use", "id": i, "name": "SendMessage", "input": {"message": self.private()}}])[-1]
        at += r.randint(1, 30)
        self.result(agent, at, [i])
        begin = max(at, child.busy_until + 1)
        child.put(begin, {"type": "user", "isMeta": True, "message": {"role": "user", "content": self.private()}})
        end = self.finish(child, self.turn(child, begin))
        agent.kids_done.remove(child)
        agent.pending.append((end, child))
        return at

    def finish(self, agent, at):
        """Waits for what it launched behind it, and works each time that something ends."""
        while agent.pending:
            agent.pending.sort(key=lambda one: one[0])
            end, child = agent.pending.pop(0)
            agent.kids_done.append(child)
            at = max(at, end) + self.rng.randint(1, 200)
            self.notice(agent, at)
            at = self.turn(agent, at)
        agent.busy_until = at
        return at

    def notice(self, agent, at):
        line = {"type": "user", "promptSource": "system", "origin": {"kind": "task-notification"},
                "message": {"role": "user", "content": f"<task-notification>{self.private()}</task-notification>"}}
        if agent.parent is not None:
            line["isMeta"] = True
        agent.put(at, line)

    def run(self, rounds):
        r = self.rng
        self.broken = 0
        main = self.main = Agent(self, "main", 0)
        at = self.base
        for n in range(rounds):
            if n and r.random() < 0.1:
                main.put(at, {"type": "user", "isMeta": True, "origin": {"kind": "peer"}, "promptSource": "system", "message": {"role": "user", "content": self.private()}})
            else:
                content = self.private() if r.random() < 0.7 else [{"type": "text", "text": self.private()}, {"type": "image", "source": {"data": "zqprivate"}}]
                main.put(at, {"type": "user", "promptSource": r.choice(["typed", "queued", "sdk"]), "message": {"role": "user", "content": content}})
            if r.random() < 0.07:
                at += r.randint(1000, 100000)
                continue  # it provokes nothing
            at = self.turn(main, at)
            if r.random() < 0.05:
                main.put(at + 5, {"type": "system", "subtype": "compact_boundary", "content": "zqprivate"})
                main.put(at + 6, {"type": "user", "isCompactSummary": True, "message": {"role": "user", "content": self.private()}})
            while main.pending:
                main.pending.sort(key=lambda one: one[0])
                end, child = main.pending[0]
                if end > at + 1000 and r.random() < 0.3:
                    break  # the person writes before
                main.pending.pop(0)
                main.kids_done.append(child)
                at = max(at, end) + r.randint(1, 200)
                self.notice(main, at)
                at = self.turn(main, at)
            at += r.choice([r.randint(10, 3000), r.randint(3000, 200000), r.randint(200000, 9000000)])
        main.busy_until = at

    def strange(self, agent):
        """The lines of an agent, in bytes, with shapes that nobody has seen and that the plan says how to read."""
        r, out, end = self.rng, [], b"\r\n" if self.rng.random() < 0.15 else b"\n"

        def put(line):
            said = json.dumps(line, ensure_ascii=False)
            if r.random() < 0.02 and "zqprivate" in said:
                said = said.replace("zqprivate", "zqprivate\\ud83d", 1)  # half a letter: JSON, and no text
            if r.random() < 0.02:
                said = '{"uuid":"twice",' + said[1:]
            if r.random() < 0.01:
                said = '{"deep":' + "[" * 300 + "]" * 300 + "," + said[1:]
            out.append(said.encode())

        for n, text in enumerate(agent.lines):
            try:
                line = json.loads(text)
            except ValueError:
                out.append(text.encode())
                continue
            kind, message = line.get("type"), line.get("message")
            if n > 1 and kind in ("assistant", "user") and "timestamp" in line:
                what = r.random()
                if what < 0.02:
                    del line["timestamp"]
                elif what < 0.03:
                    line["timestamp"] = r.choice([None, 17, "yesterday", {"at": 1}])
                elif what < 0.05:
                    line["timestamp"] = line["timestamp"][:-5] + "Z"
                elif what < 0.06:
                    line["timestamp"] = line["timestamp"][:-1] + "+00:00"
            if kind == "assistant" and isinstance(message, dict) and isinstance(message.get("usage"), dict) and message.get("model") != "<synthetic>":
                what = r.random()
                if what < 0.03:
                    message["usage"][r.choice(["input_tokens", "output_tokens", "cache_read_input_tokens"])] = r.choice([-5, 7_000_000_000, -(10**15)])
                elif what < 0.05:
                    message["usage"]["cache_creation"] = {"ephemeral_1h_input_tokens": r.randint(0, 5000)}
                elif what < 0.06:
                    message["usage"]["cache_creation"] = r.choice([None, "zqprivate", 5])
                put(line)
                if r.random() < 0.03:
                    other = json.loads(json.dumps(line))
                    other["message"]["usage"] = r.choice([None, "zqprivate"])
                    other["message"]["content"] = r.choice([None, "zqprivate", 5, [None, 3, "zqprivate"]])
                    put(other)
                elif r.random() < 0.02:
                    put({**line, "message": r.choice(["zqprivate", None, 7, ["zqprivate"]])})
                continue
            put(line)
            if kind == "user" and any(isinstance(b, dict) and b.get("type") == "tool_result" for b in blocks(line)) and r.random() < 0.05:
                for block in blocks(line):
                    block["is_error"] = not block.get("is_error")
                put(line)
            if r.random() < 0.01:
                out.append(r.choice([b'"zqprivate"', b"7", b"null", b'["zqprivate"]', b"  "]))  # JSON, and not an object
            if r.random() < 0.01:
                out.append(b'{"type":"assistant","message":{"id":"zq","model":"zqprivate\xff\xfe"}}')
                self.broken += 1
        return end.join(out) + end

    def write(self, folder):
        os.makedirs(folder, exist_ok=True)
        half = ""
        if self.rng.random() < 0.3:
            half = '{"type":"user","message":{"content":"zqprivate half'
        with open(os.path.join(folder, self.session + ".jsonl"), "wb") as out:
            out.write((self.strange(self.main) if self.odd else ("\n".join(self.main.lines) + "\n").encode()) + half.encode())
        if self.agents or self.rng.random() < 0.2:
            inside = os.path.join(folder, self.session, "subagents")
            os.makedirs(inside, exist_ok=True)
            other = os.path.join(folder, self.session, "tool-results")
            os.makedirs(other, exist_ok=True)
            with open(os.path.join(other, "toolu_1.txt"), "w") as out:
                out.write("zqprivate")
            for agent in self.agents:
                with open(os.path.join(inside, f"agent-{agent.name}.jsonl"), "wb") as out:
                    out.write(self.strange(agent) if self.odd else ("\n".join(agent.lines) + "\n").encode())
                if self.rng.random() < 0.06:
                    continue  # no meta
                meta = {"agentType": self.rng.choice(["general-purpose", "Explore", "zqtype"]), "description": f"zqname {agent.name[:6]} <b>&\u202e",
                        "toolUseId": agent.use, "spawnDepth": agent.depth, "model": agent.model, "finished": True}
                if agent.effort:
                    meta["effort"] = agent.effort
                if agent.parent.parent is not None:
                    meta["parentAgentId"] = agent.parent.name
                if self.odd and self.rng.random() < 0.25:
                    meta["parentAgentId"] = self.rng.choice([self.rng.choice(self.agents).name, agent.name, "nobody", "main"])
                for key in list(meta):
                    if self.rng.random() < 0.03:
                        del meta[key]
                with open(os.path.join(inside, f"agent-{agent.name}.meta.json"), "w") as out:
                    out.write(json.dumps(meta))


def coded(path):
    return "".join(c if c.isalnum() else "-" for c in path)


def resumed(sim, rng, noise):
    """Another session that begins with a copy of this one, and goes on."""
    other = Sim(rng, sim.main.busy_until + rng.randint(1000, 10**7), sim.cwd, noise, sim.small)
    other.run(rng.randint(1, 3))
    lines = []
    keep = rng.randint(1, len(sim.main.lines))
    for line in sim.main.lines[:keep]:
        try:
            value = json.loads(line)
        except ValueError:
            continue
        if "sessionId" in value:
            value["sessionId"] = other.session
        lines.append(json.dumps(value, ensure_ascii=False))
    other.main.lines = lines + other.main.lines
    return other


def main():
    out, seed = sys.argv[1], int(sys.argv[2])
    many = int(sys.argv[sys.argv.index("--sessions") + 1]) if "--sessions" in sys.argv else 4
    small = "--small" in sys.argv
    Sim.odd = "--odd" in sys.argv
    rng = random.Random(seed)
    projects = ["/home/zqprivate/zqname-shop", "/home/zqprivate-zqname/shop", "/work/zqprivate/zqname-app", "/home/zqprivate/zqname-shop/zqname-api"]
    base = int(os.environ.get("ZQ_BASE", 1_796_119_200_000))
    for _ in range(many):
        project = rng.choice(projects)
        noise = rng.choice([0.0, 0.05, 0.2])
        sim = Sim(rng, base + rng.randint(0, 12 * 86_400_000), project, noise, small)
        sim.run(int(os.environ.get("ZQ_ROUNDS", rng.randint(1, 3 if small else 6))))
        folder = os.path.join(out, coded(project))
        sim.write(folder)
        if rng.random() < 0.3:
            resumed(sim, rng, noise).write(folder)


if __name__ == "__main__":
    main()
