"""A session as Claude Code would leave it, made up at random, and what really happened in it."""

import collections

import reference
from world import BASE, Track, about

THINK = {"type": "thinking", "thinking": "hm", "signature": "x"}


class Sim:
    """A session as Claude Code would leave it, and what really happened in it."""

    def __init__(self, rng, sid, cwd, start=0, rounds=3, busy=0.45):
        self.rng, self.sid, self.cwd, self.busy = rng, sid, cwd, busy
        self.agents, self.waits, self.parent, self.asked, self.called = [], collections.defaultdict(list), {}, 0, 0
        self.main = Track(sid, cwd)
        self.about = {}
        t = start
        for _ in range(rounds):
            if rng.random() < 0.15:
                # Somebody who writes and gets no answer.
                self.main.person(t, "wait", source=rng.choice(["typed", "queued", "sdk"]))
                t += rng.randint(500, 5000)
            self.main.person(t, "go", source=rng.choice(["typed", "typed", "queued", "sdk"]), listed=rng.random() < 0.3)
            t = self.run("main", self.main, t, 0) + rng.randint(1000, 900_000)
        self.main.lines.sort(key=lambda line: line["timestamp"])

    def tokens(self):
        r = self.rng
        return (r.randint(0, 50), r.randint(1, 4000), r.randint(0, 200_000), r.randint(0, 9000), r.choice([0, 0, 500, 7000]))

    def run(self, name, track, t, depth):
        end, left = self.stretch(name, track, t, depth)
        if depth == 0 and left and self.rng.random() < 0.3:
            left.append((end + self.rng.randint(100, 30_000), None))
        while left:
            left.sort(key=lambda one: one[0])
            when, child = left.pop(0)
            begin = max(when + self.rng.randint(1, 9), end + self.rng.randint(1, 9))
            if child is None:
                track.person(begin, "and this")
            else:
                track.notice(begin)
            end, more = self.stretch(name, track, begin, depth)
            left += more
        return end

    def stretch(self, name, track, t, depth):
        r, behind = self.rng, []
        steps = r.randint(1, 4 if depth == 0 else 3)
        for step in range(steps):
            t += r.randint(300, 9000)
            self.asked += 1
            mid, tokens = f"msg_{self.sid}_{self.asked}", self.tokens()
            if r.random() < 0.4:
                track.says(t, mid, tokens, THINK)
                t += r.randint(1, 900)
            if step == steps - 1:
                track.says(t, mid, tokens)
                break
            calls, last = [], t
            for _ in range(r.choice([1, 1, 2, 3])):
                last = t
                self.called += 1
                call = f"toolu_{self.sid}_{self.called}"
                if depth < 3 and r.random() < self.busy / (depth + 1):
                    track.uses(t, mid, "Agent", call, tokens)
                    hides = r.random() < 0.4
                    child, ends = self.launch(name, call, t + r.randint(2, 40), depth + 1)
                    if hides:
                        behind.append((ends, child))
                        calls.append([t + r.randint(3, 60), call, None])
                    else:
                        calls.append([ends + r.randint(1, 20), call, child])
                else:
                    track.uses(t, mid, r.choice(["Bash", "Read", "Edit", "mcp__one__two"]), call, tokens)
                    calls.append([t + r.randint(20, 40_000), call, None])
                t += r.randint(1, 30)
            now = last
            calls = sorted([max(done, last + 1), call, child] for done, call, child in calls)
            for place, (done, call, _) in enumerate(calls):
                waited = {child for _, _, child in calls[place:] if child}
                if waited:
                    self.waits[name].append((BASE + now, BASE + done, waited))
                track.result(done, call, failed=r.random() < 0.1)
                now = done
            t = now
        return t, behind

    def launch(self, parent, call, t, depth):
        name = f"{len(self.about) + 0xa000:x}{self.rng.randint(0, 0xffff):04x}"
        track = Track(self.sid, self.cwd, name, model=self.rng.choice(["claude-opus-5-6", "claude-opus-5-6", "claude-haiku-9", "claude-new-1"]),
                      effort=self.rng.choice(["low", "medium", "high"]))
        more = {} if parent == "main" else {"parentAgentId": parent}
        self.about[name] = about(self.rng.choice(["Explore", "general-purpose", "acme"]), f"Task {len(self.about)}", call, depth, **more)
        self.parent[name] = parent
        place = len(self.agents)
        self.agents.append(None)
        track.task(t)
        ends = self.run(name, track, t, depth)
        if self.rng.random() < 0.1:
            ends += self.rng.randint(60_000, 3_600_000)
            track.more(ends)
            ends = self.run(name, track, ends, depth)
        track.lines.sort(key=lambda line: line["timestamp"])
        self.agents[place] = track
        return name, ends

    def noise(self):
        """Lines that count for nothing."""
        for track in [self.main, *self.agents]:
            r, out = self.rng, []
            main = track.agent is None
            for line in track.lines:
                out.append(line)
                now = reference.moment(line["timestamp"]) - BASE
                chance = r.random()
                extra = Track(self.sid, self.cwd, track.agent)
                if chance < 0.05:
                    out.append({"type": "file-history-snapshot", "snapshot": {"x": 1}})
                elif chance < 0.08:
                    extra.add("attachment", now, attachment={"content": "a file"})
                elif chance < 0.11:
                    extra.add("system", now, subtype="turn_duration", durationMs=5)
                elif chance < 0.14 and main:
                    extra.add("user", now, isMeta=True, message={"role": "user", "content": "a reminder"})
                elif chance < 0.16:
                    extra.add("system", now, subtype="compact_boundary")
                    extra.add("user", now, isCompactSummary=True, message={"role": "user", "content": "before this"})
                elif chance < 0.18:
                    extra.add("user", now, message={"role": "user", "content": "<command-name>/model</command-name>"})
                elif chance < 0.20:
                    extra.add("user", now, message={"role": "user", "content": "<local-command-stdout>ok</local-command-stdout>"})
                out += extra.lines
            # The first line of a subagent is its task: nothing goes before it.
            track.lines = out


def put(world, sim):
    world.session(sim.main)
    for track in sim.agents:
        world.agent(track, sim.about[track.agent])


def known(sim, prices):
    others = [(track.agent, sim.about[track.agent], track.lines) for track in sim.agents]
    return reference.Session(sim.sid, sim.cwd.rsplit("/", 1)[1], sim.main.lines, others, prices)
