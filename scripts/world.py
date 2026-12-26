"""Invented sessions as Claude Code writes them, to try cc-past by hand. Not for the repository."""
import datetime, itertools, json, os, pathlib

SAID = "xyzzy-said"
CWD = "/home/ana/xyzzy-said/shop"
SLUG = "-home-ana-xyzzy-said-shop"
OPUS, HAIKU, NEXT = "claude-opus-5-6", "claude-haiku-5-5", "claude-next-1"
SESSION = "5f3c0000-0000-4000-8000-0000000000e1"
RESUMED = "9a7b0000-0000-4000-8000-0000000000f2"
T0 = 1_796_119_200_000
DAY = 86_400_000
BROKEN = '{"type":"user","message":{"content":"xyzzy-said\n'
HALF = '{"type":"assistant","message":{"content":[{"type":"text","text":"xyzzy-said'
PRICES = """\
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-haiku-5-5]
input = 1
output = 5
cache_read = 0.1
cache_write_5m = 1.25
cache_write_1h = 2
"""
count = itertools.count()


def when(ms):
    at = datetime.datetime(1970, 1, 1) + datetime.timedelta(milliseconds=T0 + ms)
    return at.strftime("%Y-%m-%dT%H:%M:%S.") + f"{at.microsecond // 1000:03d}Z"


def line(kind, ms, cwd=CWD, **more):
    common = {"type": kind, "uuid": f"u{next(count)}", "timestamp": when(ms), "sessionId": "s", "cwd": cwd,
              "isSidechain": False, "gitBranch": SAID, "version": "2.1.358"}
    return common | more


def user(ms, content, cwd=CWD, **more):
    return line("user", ms, cwd, message={"role": "user", "content": content}, **more)


def person(ms, cwd=CWD, source="typed"):
    return user(ms, SAID, cwd, promptSource=source)


def queued(ms):
    picture = {"type": "image", "source": {"type": "base64", "data": SAID}}
    return user(ms, [{"type": "text", "text": SAID}, picture], promptSource="queued")


def notice(ms):
    return user(ms, SAID, promptSource="system", origin={"kind": "task-notification"})


def task(ms):
    return user(ms, SAID)


def later(ms):
    return user(ms, SAID, isMeta=True)


def says():
    return {"type": "text", "text": SAID}


def thinks():
    return {"type": "thinking", "thinking": SAID, "signature": SAID}


def uses(call, tool):
    return {"type": "tool_use", "id": call, "name": tool, "input": {"command": SAID, "file_path": CWD}}


def wrote(ms, msg, model, tokens, blocks, effort="medium", summed=False, cwd=CWD):
    given, output, read, short, long = tokens
    usage = {"input_tokens": given, "output_tokens": output, "cache_read_input_tokens": read,
             "cache_creation_input_tokens": short + long}
    if not summed:
        usage["cache_creation"] = {"ephemeral_5m_input_tokens": short, "ephemeral_1h_input_tokens": long}
    message = {"id": msg, "role": "assistant", "model": model, "content": blocks, "usage": usage}
    more = {"effort": effort} if effort else {}
    return line("assistant", ms, cwd, message=message, **more)


def answered(ms, *results):
    blocks = [{"type": "tool_result", "tool_use_id": call, "content": SAID} | ({"is_error": True} if failed else {})
              for call, failed in results]
    return user(ms, blocks, toolUseResult={"stdout": SAID, "filePath": CWD})


def text(lines):
    return "".join(json.dumps(one, ensure_ascii=False) + "\n" for one in lines)


def meta(kind, name, call, effort, **more):
    return {"agentType": kind, "description": name, "toolUseId": call, "spawnDepth": 1, "model": OPUS, "effort": effort,
            "finished": True, "cwd": CWD} | more


def nobodys(ms):
    return [
        user(ms, [{"type": "text", "text": "[Request interrupted by user] xyzzy-said"}]),
        line("system", ms, subtype="compact_boundary", content=SAID),
        user(ms, SAID, isCompactSummary=True),
        user(ms, "<command-name>/xyzzy-said</command-name>"),
        user(ms, "<local-command-stdout>xyzzy-said</local-command-stdout>"),
        user(ms, "<system-reminder>xyzzy-said</system-reminder>", isMeta=True),
    ]


def others(ms):
    return [
        {"type": "mode", "mode": "normal", "sessionId": "s"},
        {"type": "file-history-snapshot", "messageId": "u", "snapshot": {"path": CWD}},
        {"type": "summary", "summary": SAID, "leafUuid": "u"},
        {"type": "last-prompt", "lastPrompt": SAID, "sessionId": "s"},
        {"type": "ai-title", "aiTitle": SAID, "sessionId": "s"},
        line("queue-operation", ms, operation="enqueue", content=SAID),
        line("attachment", ms, attachment={"type": "file", "filename": CWD}),
    ]


def main_lines():
    lines = others(0) + [
        person(0),
        wrote(1_200, "msg_01", OPUS, [12, 1, 18_000, 400, 500], [thinks()]),
        wrote(4_000, "msg_01", OPUS, [12, 1, 18_000, 400, 500], [says()]),
        wrote(5_000, "msg_01", OPUS, [12, 340, 18_000, 400, 500], [uses("toolu_01", "Bash")]),
        answered(8_000, ("toolu_01", True)),
        wrote(10_000, "msg_02", OPUS, [10, 200, 20_000, 1_000, 0], [uses("toolu_02", "Agent")]),
        wrote(10_000, "msg_02", OPUS, [10, 200, 20_000, 1_000, 0], [uses("toolu_03", "Agent")]),
        answered(20_000, ("toolu_02", False)),
        answered(40_000, ("toolu_03", False)),
        wrote(45_000, "msg_03", OPUS, [10, 500, 21_000, 1_000, 0], [says()]),
    ] + nobodys(50_000) + [
        queued(100_000),
        wrote(103_000, "msg_04", OPUS, [10, 100, 22_000, 2_000, 0], [uses("toolu_04", "Agent")]),
        answered(103_100, ("toolu_04", False)),
        wrote(106_000, "msg_05", OPUS, [10, 50, 24_000, 0, 0], [says()]),
        notice(131_000),
        wrote(133_000, "msg_error", "<synthetic>", [0] * 5, [says()]) | {"isApiErrorMessage": True},
        wrote(135_000, "msg_06", OPUS, [10, 300, 24_000, 500, 0], [says()]),
        person(140_000, source="sdk"),
    ]
    return lines


class World:
    def __init__(self, folder):
        self.home = pathlib.Path(folder)
        self.claude = self.home / ".claude"
        self.projects = self.claude / "projects"
        self.projects.mkdir(parents=True, exist_ok=True)

    def session(self, name, words, slug=SLUG):
        (self.projects / slug).mkdir(exist_ok=True)
        (self.projects / slug / f"{name}.jsonl").write_text(words)

    def agent(self, session, name, about, words, slug=SLUG):
        folder = self.projects / slug / session / "subagents"
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f"agent-{name}.jsonl").write_text(words)
        if about is not None:
            (folder / f"agent-{name}.meta.json").write_text(json.dumps(about))


def example(folder):
    """The two sessions of the README and of `src/example.rs`."""
    world = World(folder)
    main = main_lines()
    half = len(main) // 2
    world.session(SESSION, text(main[:half]) + BROKEN + text(main[half:]) + HALF)
    world.session(RESUMED, text(main + [person(DAY), wrote(DAY + 5_000, "msg_07", NEXT, [10, 100, 30_000, 0, 0], [says()])]))
    a1 = [
        task(10_100),
        wrote(12_000, "msg_a1", HAIKU, [100, 200, 0, 8_000, 0], [uses("toolu_a1", "Read")], None, True),
        answered(13_000, ("toolu_a1", False)),
        wrote(19_800, "msg_a2", HAIKU, [10, 400, 8_000, 0, 0], [says()], None, True),
    ]
    world.agent(SESSION, "a1", meta("general-purpose", "Look for the slow test", "toolu_02", "low"), text(a1))
    b2 = [
        task(10_200),
        wrote(14_000, "msg_b1", OPUS, [10, 100, 0, 0, 10_000], [uses("toolu_b1", "Agent")]),
        answered(30_000, ("toolu_b1", False)),
        wrote(39_900, "msg_b2", OPUS, [10, 600, 10_000, 0, 0], [says()]),
    ]
    world.agent(SESSION, "b2", meta("Explore", "Read the tests", "toolu_03", "high"), text(b2[:2]) + BROKEN + text(b2[2:]))
    d4 = [
        task(14_100),
        wrote(16_000, "msg_d1", OPUS, [10, 50, 10_000, 0, 0], [uses("toolu_d1", "Bash")]),
        answered(26_000, ("toolu_d1", False)),
        wrote(29_900, "msg_d2", OPUS, [10, 250, 10_000, 0, 0], [says()]),
    ]
    world.agent(SESSION, "d4", meta("general-purpose", "Count the tests", "toolu_b1", "medium", spawnDepth=2, parentAgentId="b2"), text(d4))
    c3 = [
        task(103_100),
        wrote(110_000, "msg_c1", OPUS, [10, 100, 0, 10_000, 0], [uses("toolu_c1", "Bash")]),
        wrote(125_000, "msg_c2", OPUS, [10, 1_000, 10_000, 0, 0], [says()]),
        later(128_000),
        wrote(130_000, "msg_c3", OPUS, [10, 30, 11_000, 0, 0], [says()]),
    ]
    world.agent(SESSION, "c3", meta("general-purpose", "Write the notes", "toolu_04", "medium"), text(c3) + HALF)
    return world


def many(folder):
    """25 more sessions, each of another project and of another day, and one with 30 rounds, 30 agents and 30 tools."""
    world = World(folder)
    for n in range(25):
        cwd = f"/home/ana/xyzzy-said/shop-{n:02d}"
        name = f"{n:02d}aa0000-0000-4000-8000-000000000000"
        lines = [person(-n * DAY, cwd), wrote(-n * DAY + 60_000, f"msg_m{n}", OPUS, [10, 1_000 + n, 0, 0, 0], [says()], cwd=cwd)]
        world.session(name, text(lines), f"-home-ana-xyzzy-said-shop-{n:02d}")
    large, lines = "cc000000-0000-4000-8000-000000000000", []
    for n in range(30):
        at = n * 100_000
        lines += [
            person(at),
            wrote(at + 1_000, f"msg_l{n}a", OPUS, [10, 100, 0, 0, 0], [uses(f"toolu_l{n}", "Agent"), uses(f"toolu_t{n}", f"Tool{n:02d}")]),
            answered(at + 2_000 + n, (f"toolu_t{n}", False)),
            answered(at + 30_000 + n * 1_000, (f"toolu_l{n}", False)),
            wrote(at + 62_000, f"msg_l{n}b", OPUS, [10, 100, 0, 0, 0], [says()]),
        ]
        agent = [task(at + 1_100), wrote(at + 29_000 + n * 1_000, f"msg_g{n}", HAIKU, [10, 100, 0, 0, 0], [says()])]
        world.agent(large, f"g{n:02d}", meta("general-purpose", f"Part {n}", f"toolu_l{n}", "low"), text(agent))
    world.session(large, text(lines))
    return world


def odd(folder):
    """What is not as usual: names, prices that are missing, times, and a message that nothing came of."""
    world = World(folder)
    cwd = "/home/ana/" + "a-very-long-name-" * 20
    tokens = [10, 10, 0, 0, 0]
    first = "0dd00000-0000-4000-8000-000000000001"
    lines = [
        wrote(-5_000, "msg_o0", OPUS, tokens, [says()], cwd=cwd),
        person(0, cwd),
        wrote(1_000, "msg_o1", "a model that xyzzy-said", tokens, [uses("toolu_o1", "Bash(xyzzy-said)")], cwd=cwd),
        answered(2_000, ("toolu_o1", True)),
        wrote(3_000, "msg_o2", OPUS, tokens, [uses("toolu_o2", "mcp__my_bank__move_money")], cwd=cwd),
        answered(4_000, ("toolu_o2", False)),
        wrote(5_000, "msg_o3", OPUS, tokens, [says()], cwd=cwd),
        person(10_000, cwd),
        person(70_000, cwd),
        wrote(75_000, "msg_o4", OPUS, tokens, [says()], cwd=cwd),
    ]
    world.session(first, text(lines), "-odd")
    about = meta("my-own-reviewer", "Write to ana@example.com with the key sk-ant-" + "a1B2" * 8 + " " + "x" * 300, "toolu_o1", "medium")
    world.agent(first, "o1", about, text([task(1_000), wrote(1_500, "msg_o5", OPUS, tokens, [says()])]), "-odd")
    world.agent(first, "o2", None, text([task(1_100), wrote(1_600, "msg_o6", OPUS, tokens, [says()])]), "-odd")
    # Nothing was asked of the model.
    world.session("0dd00000-0000-4000-8000-000000000002", text([person(200_000, "/home/ana")]), "-odd")
    # Its file is a folder, so nobody can read it.
    (world.projects / "-odd" / "0dd00000-0000-4000-8000-000000000003.jsonl").mkdir()
    return world


if __name__ == "__main__":
    import sys
    {"example": example, "many": many, "odd": odd}[sys.argv[1]](sys.argv[2])
