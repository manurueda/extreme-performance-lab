"""Invented sessions, as Claude Code would leave them: agents inside of agents, in front and in the background, notices,
messages that come later, sessions that are taken up again, and lines that are not what they should be."""
import json
import os
import random
import re
from datetime import datetime, timezone

MODELS = ["claude-opus-5-6", "claude-haiku-5-5", "claude-sonnet-5-6", "some-model-of-nobody"]
TYPES = ["general-purpose", "Explore", "Plan", "acme-deployer"]
TOOLS = ["Bash", "Read", "Edit", "Grep", "mcp__acmecorp__search"]


class World:
    def __init__(self, root, seed, secret="SECRET"):
        self.root, self.rng, self.secret = root, random.Random(seed), secret
        self.count = 0
        os.makedirs(root, exist_ok=True)

    def new(self, what):
        self.count += 1
        return "%s_%05d" % (what, self.count)

    def said(self):
        self.count += 1
        return "%s%d said by somebody" % (self.secret, self.count)


def stamp(when):
    return datetime.fromtimestamp(when // 1000, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S") + ".%03dZ" % (when % 1000)


class Talk:
    """The file of one agent while it is written."""

    def __init__(self, world, session, cwd, agent=None, model=None):
        self.world, self.session, self.cwd, self.agent = world, session, cwd, agent
        self.lines, self.children = [], []
        self.model = model or world.rng.choice(MODELS[:3])
        self.first = True

    def line(self, kind, when, **fields):
        one = dict(type=kind, uuid=self.world.new("u"), timestamp=stamp(when), sessionId=self.session, cwd=self.cwd,
                   isSidechain=self.agent is not None)
        if self.agent:
            one["agentId"] = self.agent
        one.update(fields)
        self.lines.append(one)
        return one

    def person(self, when, source="typed"):
        content = self.world.said()
        if self.world.rng.random() < 0.3:
            content = [dict(type="text", text=content), dict(type="image", source=dict(type="base64", data=self.world.said()))]
        self.line("user", when, promptSource=source, message=dict(role="user", content=content))

    def errand(self, when):
        fields = {} if self.first else dict(isMeta=True)
        self.first = False
        self.line("user", when, message=dict(role="user", content=self.world.said()), **fields)

    def notice(self, when):
        self.line("user", when, promptSource="system", origin=dict(kind="task-notification"),
                  message=dict(role="user", content="<task-notification>" + self.world.said()))

    def peer(self, when):
        self.line("user", when, isMeta=True, origin=dict(kind="peer"), message=dict(role="user", content=self.world.said()))

    def noise(self, when):
        world, rng = self.world, self.world.rng
        which = rng.randrange(9)
        if which == 0:
            self.lines.append(dict(type="custom-title", customTitle=world.said(), sessionId=self.session))
        elif which == 1:
            self.line("system", when, subtype="compact_boundary", content=world.said())
            self.line("user", when, isCompactSummary=True, message=dict(role="user", content=world.said()))
        elif which == 2 and not self.agent:
            self.line("user", when, isMeta=True, message=dict(role="user", content=world.said()))
        elif which == 3:
            self.line("user", when, message=dict(role="user", content="<command-name>/%s</command-name>" % world.said()))
        elif which == 4:
            self.line("user", when, message=dict(role="user", content=[dict(type="text", text="[Request interrupted by user] " + world.said())]))
        elif which == 5:
            self.lines.append("{broken " + world.said())
        elif which == 6:
            self.lines.append(dict(type="last-prompt", lastPrompt=world.said()))
        elif which == 7:
            self.lines.append(dict(type="queue-operation", operation="enqueue", timestamp=stamp(when), content=world.said()))
        else:
            self.lines.append("")

    def answer(self, when, uses, last=False):
        """One answer of the model, one line for each block. Gives the time of its last line."""
        world, rng = self.world, self.world.rng
        name, blocks = world.new("msg"), []
        if rng.random() < 0.4:
            blocks.append(dict(type="thinking", thinking=world.said(), signature="x"))
        if rng.random() < 0.6 or not uses:
            blocks.append(dict(type="text", text=world.said()))
        blocks += [dict(type="tool_use", id=id_, name=tool, input=dict(command=world.said(), file_path="/home/ana/" + world.said()))
                   for id_, tool in uses]
        five, hour = rng.choice([(0, 0), (400, 0), (0, 700), (300, 500)])
        usage = dict(input_tokens=rng.randrange(2000), output_tokens=rng.randrange(5000),
                     cache_read_input_tokens=rng.randrange(100000), cache_creation_input_tokens=five + hour)
        if rng.random() < 0.8:
            usage["cache_creation"] = dict(ephemeral_5m_input_tokens=five, ephemeral_1h_input_tokens=hour)
        starts = []
        for at, block in enumerate(blocks):
            now = dict(usage)
            if at + 1 < len(blocks) and rng.random() < 0.2:
                now["output_tokens"] = 1
            self.line("assistant", when, effort=rng.choice(["low", "medium", "high"]),
                      message=dict(id=name, role="assistant", model=self.model, content=[block], usage=now))
            starts.append(when)
            when += rng.randrange(0, 1500)
        return starts[-1]

    def result(self, when, uses):
        rng = self.world.rng
        blocks = []
        for use in uses:
            block = dict(type="tool_result", tool_use_id=use, content=self.world.said())
            if rng.random() < 0.15:
                block["is_error"] = True
            blocks.append(block)
        self.line("user", when, toolUseResult=dict(stdout=self.world.said(), filePath="/home/ana/" + self.world.said()),
                  message=dict(role="user", content=blocks))


class Life:
    """A session that goes on: who launches whom, and when each one ends."""

    def __init__(self, world, folder, session, cwd, begin, noisy=True, deepest=3):
        self.world, self.folder, self.session, self.cwd = world, folder, session, cwd
        self.noisy, self.deepest = noisy, deepest
        self.agents, self.metas = {}, {}
        self.main = Talk(world, session, cwd)
        self.now = begin

    def launch(self, use, parent, when, depth, background):
        world, rng = self.world, self.world.rng
        agent = "a" + "%08x" % rng.randrange(1 << 32)
        talk = self.agents[agent] = Talk(world, self.session, self.cwd, agent)
        meta = dict(agentType=rng.choice(TYPES), description="Agent %s does a thing" % agent, toolUseId=use, spawnDepth=depth, finished=True)
        if parent.agent:
            meta["parentAgentId"] = parent.agent
        if rng.random() < 0.3:
            meta["effort"] = "max"
        self.metas[agent] = meta
        talk.errand(when)
        return agent, self.turns(talk, when, depth)

    def turns(self, talk, when, depth):
        """The whole errand of an agent: its turns, and those after each notice. Gives when it ends."""
        rng = self.world.rng
        waiting = []
        when = self.turn(talk, when, depth, waiting)
        while waiting:
            waiting.sort()
            ends = waiting.pop(0)
            when = max(when, ends) + rng.randrange(1, 900)
            talk.notice(when)
            when = self.turn(talk, when, depth, waiting)
        return when

    def turn(self, talk, when, depth, waiting):
        rng = self.world.rng
        for _ in range(rng.randrange(0, 4)):
            when += rng.randrange(200, 20000)
            uses, does = [], []
            for _ in range(rng.choice([1, 1, 1, 2, 3])):
                use = self.world.new("toolu")
                if depth < self.deepest and rng.random() < (0.5 if depth == 0 else 0.25):
                    does.append((use, "back" if rng.random() < 0.4 else "front"))
                    uses.append((use, "Agent"))
                else:
                    does.append((use, "own"))
                    uses.append((use, rng.choice(TOOLS)))
            when = self.world_answer(talk, when, uses)
            ends = []
            for use, how in does:
                if how == "own":
                    ends.append((when + rng.randrange(5, 60000), use))
                    continue
                agent, end = self.launch(use, talk, when + rng.randrange(1, 400), depth + 1, how == "back")
                talk.children.append(agent)
                if how == "back":
                    ends.append((when + rng.randrange(1, 300), use))
                    waiting.append(end)
                else:
                    ends.append((end + rng.randrange(1, 300), use))
            for end, use in sorted(ends):
                when = max(when, end)
                talk.result(when, [use])
            if self.noisy and rng.random() < 0.1:
                talk.noise(when)
        when += rng.randrange(200, 15000)
        return self.world_answer(talk, when, [])

    def world_answer(self, talk, when, uses):
        return talk.answer(when, uses)

    def rounds(self, many):
        rng = self.world.rng
        for _ in range(many):
            self.now += rng.choice([rng.randrange(1000, 60000), rng.randrange(60000, 4 * 3600 * 1000)])
            how = rng.random()
            if how < 0.85:
                self.main.person(self.now, rng.choice(["typed", "typed", "queued", "sdk"]))
            else:
                self.main.peer(self.now)
            if rng.random() < 0.08:
                continue
            self.now = self.turns(self.main, self.now, 0)
            if self.noisy and rng.random() < 0.3:
                self.main.noise(self.now)
            old = [agent for agent in self.agents if rng.random() < 0.1]
            for agent in old[:1]:
                # Somebody writes to an agent that had already ended, and hears of it when it ends again.
                self.now += rng.randrange(1000, 100000)
                self.agents[agent].errand(self.now)
                end = self.turns(self.agents[agent], self.now, self.deepest)
                self.now = max(self.now, end) + rng.randrange(1, 500)
                self.main.notice(self.now)
                self.now = self.turn(self.main, self.now, self.deepest, [])

    def write(self, half=False):
        os.makedirs(self.folder, exist_ok=True)
        dump(os.path.join(self.folder, self.session + ".jsonl"), self.main.lines, half)
        below = os.path.join(self.folder, self.session, "subagents")
        if self.agents:
            os.makedirs(below, exist_ok=True)
            os.makedirs(os.path.join(self.folder, self.session, "tool-results"), exist_ok=True)
            open(os.path.join(self.folder, self.session, "tool-results", "x.txt"), "w").write(self.world.said())
        for agent, talk in self.agents.items():
            dump(os.path.join(below, "agent-%s.jsonl" % agent), talk.lines, False)
            meta = self.metas.get(agent)
            if meta is not None:
                open(os.path.join(below, "agent-%s.meta.json" % agent), "w").write(json.dumps(meta))


def dump(path, lines, half):
    with open(path, "w", encoding="utf-8") as out:
        for line in lines:
            out.write((line if isinstance(line, str) else json.dumps(line, ensure_ascii=False, separators=(",", ":"))) + "\n")
        if half:
            out.write('{"type":"assistant","uuid":"half","timestamp":"2026-12-0')


def folder_of(cwd):
    return re.sub(r"[^A-Za-z0-9]", "-", cwd)


def make(root, seed, sessions=6, noisy=True):
    """A folder with several sessions of a few projects, some of which go on in another one."""
    world = World(root, seed)
    rng = world.rng
    lives = []
    for at in range(sessions):
        cwd = rng.choice(["/home/ana/shop", "/home/ana/shop-api", "/srv/work/Garden", "/home/ana/my.site"])
        begin = 1764547200000 + rng.randrange(0, 6 * 24 * 3600 * 1000)
        name = "%08x-%04x-4%03x-8%03x-%012x" % (rng.randrange(1 << 32), rng.randrange(1 << 16), rng.randrange(1 << 12),
                                                 rng.randrange(1 << 12), rng.randrange(1 << 48))
        old = rng.choice(lives) if lives and rng.random() < 0.3 else None
        if old:
            cwd, begin = old.cwd, old.now + rng.randrange(1000, 10 ** 8)
        life = Life(world, os.path.join(root, folder_of(cwd)), name, cwd, begin, noisy)
        if old:
            for line in old.main.lines:
                if isinstance(line, dict):
                    copy = dict(line)
                    if "sessionId" in copy:
                        copy["sessionId"] = name
                    life.main.lines.append(copy)
        life.rounds(rng.randrange(1, 6))
        life.write(half=rng.random() < 0.3)
        lives.append(life)
    return lives
