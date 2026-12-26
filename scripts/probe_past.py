#!/usr/bin/env python3
"""Invents sessions of Claude Code for the documents of cc-past. Nothing here is of anybody. It goes before the end."""

import json
import os
import sys

SAID = "zq7secret"


class Agent:
    """The lines of one agent. Moments are `HH:MM:SS` of the day of the session, in UTC, or a whole moment."""

    def __init__(self, path, session, project, day, model, agent=None, grow=2_600, begin=21_000, hour=False, out=620):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        self.file = open(path, "a", encoding="utf-8")
        self.session, self.project, self.day, self.model, self.agent = session, project, day, model, agent
        self.context, self.grow, self.begin, self.hour, self.out = 0, grow, begin, hour, out
        self.count = 0

    def at(self, moment):
        return moment if "T" in moment else f"{self.day}T{moment}.000Z"

    def put(self, moment, kind, **more):
        self.count += 1
        line = {
            "type": kind, "uuid": f"{self.session[:8]}-{self.agent or 'main'}-{self.count}", "timestamp": self.at(moment),
            "sessionId": self.session, "version": "2.1.358", "cwd": f"/home/ana/{SAID}/{self.project}",
            "gitBranch": SAID, "isSidechain": self.agent is not None,
        }
        if self.agent:
            line["agentId"] = self.agent
        line.update(more)
        self.file.write(json.dumps(line) + "\n")
        self.file.flush()

    def raw(self, text):
        self.file.write(text)
        self.file.flush()

    def person(self, moment, text=SAID):
        self.put(moment, "user", promptSource="typed", message={"role": "user", "content": text})

    def order(self, moment):
        self.put(moment, "user", message={"role": "user", "content": SAID})

    def usage(self):
        fresh = self.begin if not self.context else self.grow
        five, hour = (0, fresh) if self.hour else (fresh, 0)
        usage = {
            "input_tokens": 4, "output_tokens": self.out + 37 * (self.count % 11), "cache_read_input_tokens": self.context,
            "cache_creation_input_tokens": fresh,
            "cache_creation": {"ephemeral_5m_input_tokens": five, "ephemeral_1h_input_tokens": hour},
        }
        self.context += fresh
        return usage

    def request(self, moment, blocks, model=None, usage=None):
        """One answer, with a line for each of its blocks, as Claude Code writes them."""
        self.asked = getattr(self, "asked", 0) + 1
        name, usage = f"msg_{self.session[:8]}{self.agent or 'main'}{self.asked:06}", usage or self.usage()
        for block in blocks:
            message = {"id": name, "role": "assistant", "model": model or self.model, "content": [block], "usage": usage}
            self.put(moment, "assistant", effort="medium", message=message)

    def says(self, moment, **more):
        self.request(moment, [{"type": "text", "text": SAID}], **more)

    def step(self, asked, came, tool, fails=False, **more):
        """A call of a tool, and its result. Without `came`, nothing comes of it."""
        self.calls = getattr(self, "calls", 0) + 1
        call = f"toolu_{self.session[:8]}{self.agent or 'main'}{self.calls:06}"
        input = {"command": SAID, "file_path": f"/home/ana/{SAID}/notes.txt"}
        self.request(asked, [{"type": "tool_use", "id": call, "name": tool, "input": input}], **more)
        if came:
            self.result(came, call, fails)

    def result(self, moment, call, fails=False):
        block = {"type": "tool_result", "tool_use_id": call, "content": SAID}
        if fails:
            block["is_error"] = True
        self.put(moment, "user", message={"role": "user", "content": [block]}, toolUseResult={"stdout": SAID})

    def launch(self, moment, whom):
        """Launches several agents in the same answer: the call of each, and when its result came."""
        blocks = [{"type": "tool_use", "id": call, "name": "Agent", "input": {"prompt": SAID}} for call, _ in whom]
        self.request(moment, blocks)
        for call, came in sorted((one for one in whom if one[1]), key=lambda one: one[1]):
            self.result(came, call)


class Session:
    def __init__(self, projects, project, id, day, home="-home-ana"):
        self.folder, self.project, self.id, self.day = f"{projects}/{home}-{project}", project, id, day

    def main(self, model="claude-opus-5-6", **more):
        return Agent(f"{self.folder}/{self.id}.jsonl", self.id, self.project, self.day, model, hour=True, **more)

    def agent(self, id, name, kind, call, model, parent=None, **more):
        folder = f"{self.folder}/{self.id}/subagents"
        os.makedirs(folder, exist_ok=True)
        about = {"agentType": kind, "description": name, "toolUseId": call, "spawnDepth": 1}
        if parent:
            about["parentAgentId"] = parent
        with open(f"{folder}/agent-{id}.meta.json", "w", encoding="utf-8") as file:
            json.dump(about, file)
        return Agent(f"{folder}/agent-{id}.jsonl", self.id, self.project, self.day, model, agent=id, **more)


def clock(seconds):
    return f"{seconds // 3600:02}:{seconds // 60 % 60:02}:{seconds % 60:02}"


def seconds(moment):
    hours, minutes, rest = moment.split(":")
    return int(hours) * 3600 + int(minutes) * 60 + int(rest)


def busy(agent, begin, end, tools, takes):
    """Asks again and again from one moment to another, each time with one of these tools, and says something at the end."""
    at, turn, last = seconds(begin), 0, seconds(end)
    agent.order(begin)
    while True:
        at += 6 + 3 * (turn % 3)
        long = takes[turn % len(takes)]
        if at + long >= last - 4:
            break
        agent.step(clock(at), clock(at + long), tools[turn % len(tools)])
        at, turn = at + long, turn + 1
    agent.says(end)


def example(projects):
    """The three sessions of the README."""
    one = Session(projects, "shop", "71f5e0c2-3b1d-4c58-8a07-5d2e9c4f1b36", "2026-12-01")
    main = one.main()
    main.person("09:12:20")
    at = seconds("09:12:31")
    for turn, (tool, long) in enumerate([("Read", 1), ("Grep", 2), ("Read", 1), ("Edit", 1), ("Bash", 214), ("Read", 1),
                                         ("Edit", 1), ("Bash", 208), ("Edit", 1), ("Bash", 219)]):
        main.step(clock(at), clock(at + long), tool, fails=turn in (4, 7))
        at += long + 14 + 5 * (turn % 4)
    main.says(clock(at))
    main.person("09:38:02")
    at = seconds("09:38:15")
    for tool, long in [("Read", 1), ("Edit", 1), ("Bash", 203)]:
        main.step(clock(at), clock(at + long), tool)
        at += long + 19
    main.says(clock(at))

    two = Session(projects, "shop", "5f3c2a1b-7d10-4e55-9a41-0c6b5f2d8e01", "2026-12-01")
    main = two.main()
    main.person("11:41:05")
    main.step("11:41:14", "11:41:15", "Read")
    main.step("11:41:26", "11:41:28", "Grep")
    main.launch("11:42:10", [("toolu_a1", "11:44:52"), ("toolu_a2", "11:53:41")])
    main.step("11:54:05", "11:54:06", "Edit")
    main.step("11:54:20", "11:57:02", "Bash", fails=True)
    main.step("11:57:30", "11:57:31", "Edit")
    main.step("11:57:44", "12:00:19", "Bash")
    main.says("12:00:40")
    main.person("12:09:12")
    main.launch("12:09:30", [("toolu_a3", "12:13:48")])
    main.step("12:14:10", "12:14:11", "Edit")
    main.step("12:14:25", "12:17:01", "Bash")
    main.says("12:17:20")
    first = two.agent("a1c4e7", "Find the tests of the cart", "Explore", "toolu_a1", "claude-haiku-5-5", grow=3_900, out=240)
    busy(first, "11:42:11", "11:44:51", ["Grep", "Read", "Read"], [1, 1, 2])
    other = two.agent("b2d5f8", "Write the discount", "general-purpose", "toolu_a2", "claude-sonnet-5-6", out=900)
    busy(other, "11:42:11", "11:53:40", ["Read", "Edit", "Bash"], [1, 1, 74])
    last = two.agent("c3e6a9", "Look for mistakes", "code-reviewer", "toolu_a3", "claude-opus-5-6", grow=4_100)
    busy(last, "12:09:31", "12:13:47", ["Read", "Grep", "Bash"], [1, 2, 31])

    three = Session(projects, "notes", "c04d91aa-52f7-4b0e-b6c3-71a8d9e2f045", "2026-12-02")
    main = three.main("claude-sonnet-5-6")
    main.person("16:20:08")
    main.step("16:20:15", "16:20:16", "Read")
    main.step("16:20:40", "16:20:41", "Edit")
    main.says("16:21:02")


def many(projects, count=25):
    """Small sessions, one each hour, of two projects."""
    for number in range(count):
        one = Session(projects, ["shop", "garden"][number % 2], f"{number:02x}aa0000-0000-4000-8000-{number:012}", f"2026-11-{1 + number:02}")
        main = one.main()
        main.person("10:00:00")
        main.step("10:00:10", "10:00:12", "Read")
        main.says("10:01:00")


def odd(projects):
    """What does not happen every day."""
    # One that goes on with another one, the day after: its file begins with a copy of all the lines of the first.
    first = Session(projects, "shop", "aa110000-0000-4000-8000-000000000001", "2026-12-03")
    main = first.main()
    main.person("09:00:00")
    main.step("09:00:30", "09:10:00", "Bash")
    main.says("09:12:00")
    main.file.close()
    copied = open(f"{first.folder}/{first.id}.jsonl", encoding="utf-8").read()
    again = Session(projects, "shop", "bb220000-0000-4000-8000-000000000002", "2026-12-04")
    main = again.main()
    main.raw(copied.replace(first.id, again.id))
    main.person("08:00:00")
    main.says("08:05:00")
    # Two at the same time in two projects.
    for id, project in (("cc330000-0000-4000-8000-000000000003", "garden"), ("cc340000-0000-4000-8000-000000000004", "shop")):
        main = Session(projects, project, id, "2026-12-05").main()
        main.person("10:00:00")
        main.says("10:30:00")
    # Two models that have no price, one that the person cut, a call without a result and three broken lines.
    main = Session(projects, "garden", "dd440000-0000-4000-8000-000000000005", "2026-12-06").main()
    main.person("10:00:00")
    main.says("10:00:10")
    main.says("10:00:20", model="claude-mystery-1")
    main.step("10:00:30", None, "Bash", model="us.anthropic.claude-opus-5-6-v1:0")
    main.raw('{"type":"assistant","message":{"id":"msg_\n{not json\n[]\n')
    main.step("10:00:40", "10:00:41", "mcp__zoo__feed")
    main.says("10:01:00")
    # An agent whose file cannot be read, one whose file is gone, and one with a type of the person.
    one = Session(projects, "garden", "ee550000-0000-4000-8000-000000000006", "2026-12-07")
    main = one.main()
    main.person("10:00:00")
    main.launch("10:00:10", [("toolu_b1", "10:01:00"), ("toolu_b2", "10:02:00")])
    main.says("10:03:00")
    closed = one.agent("d0c1", "Count the plants", "gardener", "toolu_b1", "claude-opus-5-6")
    busy(closed, "10:00:11", "10:00:59", ["Read"], [1])
    os.chmod(f"{one.folder}/{one.id}/subagents/agent-d0c1.jsonl", 0)
    open_one = one.agent("d0c2", "Water the plants", "gardener", "toolu_b2", "claude-opus-5-6")
    busy(open_one, "10:00:11", "10:01:59", ["Read", "Bash"], [1, 20])
    # A workflow, with its agents in folders inside of folders, in the background, and with a name in an id.
    one = Session(projects, "garden", "ff660000-0000-4000-8000-000000000007", "2026-12-08")
    main = one.main()
    main.person("10:00:00")
    main.step("10:00:10", "10:00:11", "Workflow")
    main.says("10:00:20")
    note = {"promptSource": "system", "origin": {"kind": "task-notification"}}
    main.put("10:05:00", "user", message={"role": "user", "content": "<task-notification>x</task-notification>"}, **note)
    main.says("10:05:30")
    folder = f"{one.folder}/{one.id}/subagents/workflows/wf_1"
    for number in (1, 2):
        agent = Agent(f"{folder}/agent-water{number}.jsonl", one.id, one.project, one.day, "claude-sonnet-5-6", agent=f"water{number}")
        busy(agent, "10:00:12", f"10:0{number + 2}:00", ["Read"], [30])
    # Long requests, for the second price.
    main = Session(projects, "garden", "ab770000-0000-4000-8000-000000000008", "2026-12-09").main("claude-haiku-5-5")
    main.person("10:00:00")
    for moment, read in (("10:00:10", 99_000), ("10:00:20", 99_001)):
        usage = {"input_tokens": 1_000, "output_tokens": 1_000_000, "cache_read_input_tokens": read, "cache_creation_input_tokens": 0}
        main.says(moment, usage=usage)
    # What the person types in the terminal, and what the program answers itself.
    main = Session(projects, "garden", "ab880000-0000-4000-8000-000000000009", "2026-12-10").main()
    main.person("10:00:00")
    main.says("10:01:00")
    main.person("10:10:00", "<command-name>/clear</command-name>")
    main.person("10:11:00", "<command-name>/model</command-name>")
    main.put("10:12:00", "user", message={"role": "user", "content": "<local-command-stdout>x</local-command-stdout>"})


if __name__ == "__main__":
    {"example": example, "many": many, "odd": odd}[sys.argv[1]](sys.argv[2])
