#!/usr/bin/env python3
"""Makes up a home with sessions of Claude Code. Everything in it is invented."""
import json
import pathlib
import sys
from datetime import datetime, timedelta, timezone

root = pathlib.Path(sys.argv[1])
projects = root / "home/.claude/projects"
BEGIN = datetime(2026, 12, 1, 10, 0, 0, tzinfo=timezone.utc)


def at(seconds):
    when = BEGIN + timedelta(seconds=seconds)
    return when.strftime("%Y-%m-%dT%H:%M:%S.") + f"{when.microsecond // 1000:03d}Z"


class Session:
    def __init__(self, project, session, cwd):
        self.project, self.session, self.cwd, self.n = project, session, cwd, 0

    def line(self, kind, seconds, **more):
        self.n += 1
        one = {"type": kind, "uuid": f"{self.session}-u{self.n}", "timestamp": at(seconds), "sessionId": self.session,
               "isSidechain": False, "version": "2.1.358"}
        if self.cwd:
            one["cwd"] = self.cwd
        one.update(more)
        return one

    def person(self, seconds, text="do it"):
        return self.line("user", seconds, promptSource="typed", message={"role": "user", "content": text})

    def task(self, seconds):
        return self.line("user", seconds, isSidechain=True, message={"role": "user", "content": "look there"})

    def answer(self, seconds, id, block, model="claude-opus-5-6", tokens=(1200, 900, 40000, 3000, 2000)):
        usage = {"input_tokens": tokens[0], "output_tokens": tokens[1], "cache_read_input_tokens": tokens[2],
                 "cache_creation_input_tokens": tokens[3] + tokens[4],
                 "cache_creation": {"ephemeral_5m_input_tokens": tokens[3], "ephemeral_1h_input_tokens": tokens[4]}}
        return self.line("assistant", seconds, effort="medium",
                         message={"id": id, "role": "assistant", "model": model, "content": [block], "usage": usage})

    def says(self, seconds, id, **more):
        return self.answer(seconds, id, {"type": "text", "text": "it is done"}, **more)

    def uses(self, seconds, id, tool, call, **more):
        return self.answer(seconds, id, {"type": "tool_use", "id": call, "name": tool, "input": {"command": "ls"}}, **more)

    def result(self, seconds, call, failed=False):
        block = {"type": "tool_result", "tool_use_id": call, "content": "a file"}
        if failed:
            block["is_error"] = True
        return self.line("user", seconds, message={"role": "user", "content": [block]})

    def write(self, lines, tail=""):
        path = projects / self.project / f"{self.session}.jsonl"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("".join(json.dumps(line) + "\n" for line in lines) + tail)

    def agent(self, id, lines, about=None):
        folder = projects / self.project / self.session / "subagents"
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f"agent-{id}.jsonl").write_text("".join(json.dumps(line) + "\n" for line in lines))
        if about:
            (folder / f"agent-{id}.meta.json").write_text(json.dumps(about))


def about(kind, what, call, **more):
    return {"agentType": kind, "description": what, "toolUseId": call, "spawnDepth": 1, "effort": "medium", **more}


DAY = 86400
SHOP, TEA = ("-home-ana-shop", "/home/ana/shop"), ("-home-ana-tea", "/home/ana/tea")

# One with three agents, one of them of somebody's own, and a tool of an MCP server.
one = Session(SHOP[0], "5f3c1111-aaaa-4aaa-8aaa-0000000000e1", SHOP[1])
first = [
    one.person(0),
    one.uses(5, "msg_1", "Agent", "toolu_a"),
    one.uses(6, "msg_1", "Agent", "toolu_b"),
    one.result(400, "toolu_a"),
    one.result(700, "toolu_b"),
    one.uses(705, "msg_2", "mcp__acme__look", "toolu_m"),
    one.result(730, "toolu_m"),
    one.uses(740, "msg_3", "Bash", "toolu_x"),
    one.result(900, "toolu_x", failed=True),
    one.says(910, "msg_4"),
    one.person(3000),
    one.says(3050, "msg_5"),
]
# Its person called it `mend-the-shop`, as with `/rename`.
one.write([{"type": "custom-title", "customTitle": "mend-the-shop", "sessionId": one.session}] + first)
one.agent("a1b2c3", [one.task(6), one.uses(20, "msg_a1", "Bash", "toolu_y"), one.result(100, "toolu_y"),
                     one.says(400, "msg_a2")], about("general-purpose", "Look for the slow test", "toolu_a"))
one.agent("b2c3d4", [one.task(6), one.uses(30, "msg_b1", "Read", "toolu_z"), one.result(40, "toolu_z"),
                     one.says(700, "msg_b2")], about("acme-fixer", "Mend the till", "toolu_b"))

# One with an agent of a model with two prices.
two = Session(SHOP[0], "77ab2222-bbbb-4bbb-8bbb-0000000000e2", SHOP[1])
two.write([two.person(2 * DAY), two.uses(2 * DAY + 5, "msg_21", "Agent", "toolu_c"), two.result(2 * DAY + 90, "toolu_c"),
           two.says(2 * DAY + 100, "msg_22")])
two.agent("c3d4e5", [two.task(2 * DAY + 5), two.says(2 * DAY + 90, "msg_c1", model="claude-haiku-5-5")],
          about("Explore", "Read the old notes", "toolu_c"))

# One that goes on with the first one, four days later, and copies its lines.
three = Session(SHOP[0], "c0de3333-cccc-4ccc-8ccc-0000000000e3", SHOP[1])
three.write([{**line, "sessionId": three.session} for line in first]
            + [three.person(4 * DAY), three.says(4 * DAY + 60, "msg_31")])

# One of an older version, that does not say who wrote each message.
old = Session(TEA[0], "01d04444-dddd-4ddd-8ddd-0000000000e4", TEA[1])
old.write([old.line("user", DAY, message={"role": "user", "content": "go"}), old.says(DAY + 300, "msg_41"),
           old.says(DAY + 900, "msg_42")])

# One where nobody says the folder.
lost = Session("-odd", "0dd05555-eeee-4eee-8eee-0000000000e5", None)
lost.write([lost.person(3 * DAY), lost.uses(3 * DAY + 5, "msg_51", "Bash", "toolu_never")])

# One with a line that is broken and with half of the last one.
broken = Session(TEA[0], "bad06666-ffff-4fff-8fff-0000000000e6", TEA[1])
broken.write([broken.person(5 * DAY), broken.says(5 * DAY + 45, "msg_61")], '{"type": oh no\n{"type":"assistant","mess')

# One that somebody opened and left.
nothing = Session(TEA[0], "e0777777-7777-4777-8777-0000000000e7", TEA[1])
nothing.write([{"type": "mode", "mode": "normal", "sessionId": nothing.session}])

# One of which only the file of an agent is left.
gone = Session(SHOP[0], "feed8888-8888-4888-8888-0000000000e8", SHOP[1])
gone.agent("d4e5f6", [gone.task(6 * DAY), gone.says(6 * DAY + 50, "msg_81")], about("general-purpose", "Count the cups", "toolu_d"))

# One that did not fit any more, and was summed up.
summed = Session(TEA[0], "5a1e9999-9999-4999-8999-0000000000e9", TEA[1])
summed.write([summed.person(7 * DAY), summed.says(7 * DAY + 30, "msg_91"),
              summed.line("system", 7 * DAY + 40, subtype="compact_boundary"),
              summed.line("user", 7 * DAY + 60, isCompactSummary=True, message={"role": "user", "content": "it was said"}),
              summed.says(7 * DAY + 90, "msg_92")])

# One with an agent that somebody has called by a name, and an answer of a model whose name cannot be one.
named = Session(SHOP[0], "b0bb1010-aaaa-4aaa-8aaa-0000000000ea", SHOP[1])
named.write([named.person(8 * DAY), named.uses(8 * DAY + 5, "msg_a1x", "Agent", "toolu_e"), named.result(8 * DAY + 60, "toolu_e"),
             named.says(8 * DAY + 70, "msg_a2x", model="two words /home/ana")])
named.agent("mender-acme-1f2e", [named.task(8 * DAY + 5), named.says(8 * DAY + 55, "msg_a3x")],
            about("acme-fixer", "Mend the till again", "toolu_e"))

# A subagent of a very old version, next to the sessions.
(projects / TEA[0] / "agent-0ld1.jsonl").write_text("{}\n")
