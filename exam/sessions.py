"""Makes up sessions of Claude Code, line by line, in a folder like its own. Nobody ever said any of this.

Times are seconds after `BEGINS`. Wherever these files keep what somebody said, or where something is, there is a word
that begins with `zq`, and none of them may ever come out. What may come out has none: the last folder of a project and
the description of an agent.
"""

import datetime
import hashlib
import json
import os
import re
import uuid

BEGINS = datetime.datetime(2026, 12, 1, 10, tzinfo=datetime.timezone.utc)
HOUR, DAY = 3600, 86400
OPUS, HAIKU = "claude-opus-5-6", "claude-haiku-5-5"
PARENTS = "/home/zqhome/zqparent"

# Dollars for a million tokens. Those of Opus are the example of the petition, and those of Haiku are made up.
PRICES = """\
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-haiku-5-5]
input = 1.0
output = 5.0
cache_read = 0.1
cache_write_5m = 1.25
cache_write_1h = 2.0
"""

# Every word that has to stay where it is, by where these files have it.
SECRETS = (
    "ask picture answer thought order result task told notice peer summary slash printed reminder stop fault title last "
    "snapshot attachment queue system branch home parent broken wrong other kept meta"
).split()
LEAK = re.compile("|".join(sorted({f"zq{kind[:3]}" for kind in SECRETS})), re.IGNORECASE)


def said(kind):
    """What somebody said, or a tool printed. Nobody may read it."""
    assert kind in SECRETS, kind
    return f"zq{kind} is what nobody may read"


def usage(input=25_000, output=10_000, read=100_000, five=20_000, hour=10_000):
    """What a request says that it used. As it is here, by the prices above, one costs

    with Opus   25,000 x 4 + 10,000 x 20 + 100,000 x 0.2 + 20,000 x 5    + 10,000 x 8 = 500,000 millionths: 0.50
    with Haiku  25,000 x 1 + 10,000 x 5  + 100,000 x 0.1 + 20,000 x 1.25 + 10,000 x 2 = 130,000 millionths: 0.13
    """
    return {
        "input_tokens": input,
        "cache_creation_input_tokens": five + hour,
        "cache_read_input_tokens": read,
        "cache_creation": {"ephemeral_5m_input_tokens": five, "ephemeral_1h_input_tokens": hour},
        "output_tokens": output,
        "service_tier": "standard",
    }


def stamp(at):
    """This many seconds after `BEGINS`, as these files and the answers write a moment."""
    moment = BEGINS + datetime.timedelta(milliseconds=round(at * 1000))
    return f"{moment:%Y-%m-%dT%H:%M:%S}.{moment.microsecond // 1000:03d}Z"


def an_id(start):
    """The id of a session that begins like this, always the same."""
    return f"{start}-7d2e-4c61-9b1f-{hashlib.sha1(start.encode()).hexdigest()[:12]}"


def encode(line):
    return json.dumps(line, ensure_ascii=False, separators=(",", ":")).encode()


class Log:
    """The file of one agent. Its lines are in the order in which they are written here."""

    def __init__(self, session, agent=None, model=OPUS, effort="medium"):
        self.session, self.agent, self.model, self.effort = session, agent, model, effort
        self.lines, self.count, self.half = [], 0, b""

    def line(self, at, kind, **fields):
        """One with all that those have that count the time."""
        self.count += 1
        name = f"{self.session.id}/{self.agent}/{self.count}"
        what = {"type": kind, "uuid": str(uuid.uuid5(uuid.NAMESPACE_OID, name)), "timestamp": stamp(at)}
        where = {
            "parentUuid": None,
            "isSidechain": self.agent is not None,
            "userType": "external",
            "cwd": self.session.cwd,
            "sessionId": self.session.id,
            "version": "2.1.358",
            "gitBranch": "zqbranch",
        }
        if self.agent:
            where["agentId"] = self.agent
        # Nobody promises that `type` goes first.
        self.lines.append(encode({**what, **where, **fields} if self.count % 2 else {**where, **fields, **what}))

    def raw(self, text):
        """A line as it is, right or wrong."""
        self.lines.append(text if isinstance(text, bytes) else encode(text))

    # What is a message for somebody.

    def typed(self, at, source="typed", picture=False):
        """The person writes."""
        content = said("ask")
        if picture:
            source_of_it = {"type": "base64", "media_type": "image/png", "data": "zqpicture"}
            content = [{"type": "text", "text": content}, {"type": "image", "source": source_of_it}]
        self.line(at, "user", promptSource=source, message={"role": "user", "content": content})

    def task(self, at):
        """What an agent is born with."""
        self.line(at, "user", message={"role": "user", "content": said("task")})

    def told(self, at):
        """Another message for an agent that was there already."""
        self.line(at, "user", isMeta=True, message={"role": "user", "content": said("told")})

    def notice(self, at):
        """An agent or a command has ended."""
        content = f"<task-notification><status>completed</status><result>{said('notice')}</result></task-notification>"
        origin = {"kind": "task-notification"}
        self.line(at, "user", promptSource="system", origin=origin, message={"role": "user", "content": content})

    def peer(self, at):
        """Another session writes. This one is a message although it has `isMeta`."""
        origin = {"kind": "peer", "from": "zqpeer"}
        self.line(at, "user", isMeta=True, origin=origin, message={"role": "user", "content": said("peer")})

    # What is not.

    def summary(self, at, **more):
        """What came before, in short, because it does not fit any more."""
        self.line(at, "system", subtype="compact_boundary", content=said("system"), level="info")
        self.line(at, "user", isCompactSummary=True, message={"role": "user", "content": said("summary")}, **more)

    def slash(self, at):
        """A command of the program itself, and what it prints."""
        caveat = f"<local-command-caveat>{said('printed')}</local-command-caveat>"
        name = f"<command-name>/zqslash</command-name>\n<command-args>{said('slash')}</command-args>"
        printed = f"<local-command-stdout>{said('printed')}</local-command-stdout>"
        self.line(at, "user", isMeta=True, message={"role": "user", "content": caveat})
        self.line(at, "user", message={"role": "user", "content": name})
        self.line(at, "user", message={"role": "user", "content": printed})

    def reminder(self, at, **more):
        text = f"<system-reminder>{said('reminder')}</system-reminder>"
        self.line(at, "user", isMeta=True, message={"role": "user", "content": text}, **more)

    def stop(self, at):
        """The person interrupts."""
        text = f"[Request interrupted by user for tool use] {said('stop')}"
        self.line(at, "user", message={"role": "user", "content": [{"type": "text", "text": text}]})

    # What an agent does.

    def says(self, at, name, *blocks, uses=None, model=None):
        """Part of the answer with this name: a line for each block. One is `thinking`, `text`, or a tool as `Bash:b1`."""
        for block in blocks:
            if block == "thinking":
                content = {"type": "thinking", "thinking": said("thought"), "signature": "zqthought"}
            elif block == "text":
                content = {"type": "text", "text": said("answer")}
            else:
                tool, its = block.split(":")
                given = {"command": f"cat {PARENTS}/zqorder", "description": said("order"), "prompt": said("order")}
                content = {"type": "tool_use", "id": self.session.tool(its), "name": tool, "input": given}
            message = {
                "id": self.session.message(name),
                "type": "message",
                "role": "assistant",
                "model": model or self.model,
                "content": [content],
                "stop_reason": "tool_use" if content["type"] == "tool_use" else None,
                "usage": uses or usage(),
            }
            self.line(at, "assistant", effort=self.effort, requestId=f"req_{message['id']}", message=message)

    def result(self, at, *tools, failed=False):
        """What these tools answered, in one line. It can be a text, or a list as in a message."""
        content, more = said("result"), {"stdout": said("result"), "filePath": f"{PARENTS}/zqresult"}
        if self.count % 2:
            content, more = [{"type": "text", "text": content}], content
        blocks = []
        for its in tools:
            block = {"type": "tool_result", "tool_use_id": self.session.tool(its), "content": content}
            blocks.append({**block, "is_error": True} if failed else block)
        self.line(at, "user", toolUseResult=more, message={"role": "user", "content": blocks})

    def fault(self, at):
        """An error that the program itself writes in the place of an answer."""
        nothing = usage(input=0, output=0, read=0, five=0, hour=0)
        content = [{"type": "text", "text": f"API Error: {said('fault')}"}]
        message = {"id": f"fault-{self.count}", "role": "assistant", "model": "<synthetic>", "content": content}
        self.line(at, "assistant", isApiErrorMessage=True, message={**message, "usage": nothing})

    def bytes(self):
        """The whole file."""
        lines = self.lines if self.agent else [*self.session.before(), *self.lines, *self.session.after()]
        return b"".join(line + b"\n" for line in lines) + self.half


class Session:
    """The file of a session, and those of its agents."""

    def __init__(self, start, project, folder=None):
        self.id, self.project = an_id(start), project
        self.cwd = f"{PARENTS}/{project}"
        # As Claude Code calls the folder: with it alone, nobody knows where a name ends.
        self.folder = folder or re.sub(r"[^a-zA-Z0-9]", "-", self.cwd)
        self.main, self.agents, self.metas = Log(self), {}, {}

    def message(self, name):
        return f"msg_{self.id[:8]}_{name}"

    def tool(self, name):
        return f"toolu_{self.id[:8]}_{name}"

    def agent(self, its, kind, name, tool, parent=None, model=OPUS, effort="medium"):
        """Another agent, that somebody launched with this tool: the main one, or its `parent`."""
        log = self.agents[its] = Log(self, its, model, effort)
        meta = {"agentType": kind, "description": name, "toolUseId": self.tool(tool), "spawnDepth": 2 if parent else 1}
        meta |= {"model": model, "effort": effort, "finished": True, "prompt": said("meta")}
        self.metas[its] = encode({**meta, "parentAgentId": parent} if parent else meta)
        return log

    def before(self):
        """What the main file begins with. It has no time and no place, and says nothing about either."""
        kept = {"trackedFileBackups": {f"{PARENTS}/zqsnapshot": {"version": 1}}, "timestamp": stamp(-9 * HOUR)}
        yield encode({"type": "mode", "mode": "normal", "sessionId": self.id})
        yield encode({"type": "file-history-snapshot", "messageId": "m", "snapshot": kept, "isSnapshotUpdate": False})

    def after(self):
        """What it ends with: a title and the last thing that the person wrote."""
        yield encode({"type": "ai-title", "aiTitle": said("title"), "sessionId": self.id})
        yield encode({"type": "last-prompt", "lastPrompt": said("last"), "sessionId": self.id})


class World:
    """A folder with sessions, as the one of Claude Code."""

    def __init__(self, root):
        self.projects, self.sessions, self.first = root / "projects", [], None

    def session(self, start="5f3c0a1b", project="shop", folder=None):
        self.sessions.append(Session(start, project, folder))
        return self.sessions[-1]

    def path(self, session, agent=None):
        folder = self.projects / session.folder
        return folder / session.id / "subagents" / f"agent-{agent}.jsonl" if agent else folder / f"{session.id}.jsonl"

    def write(self):
        """Puts all of it there. The newer a session is, the older its file looks: somebody copied them."""
        self.projects.mkdir(parents=True)
        for session in self.sessions:
            for agent, log in {None: session.main, **session.agents}.items():
                path = self.path(session, agent)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(log.bytes())
                if session.metas.get(agent):
                    path.with_suffix(".meta.json").write_bytes(session.metas[agent])
        stamps = re.compile(rb'"timestamp":"([^"]+)"')
        begun = [(stamps.search(b"".join(one.main.lines)) or [b"", b""])[1] for one in self.sessions]
        for place, (_, session) in enumerate(sorted(zip(begun, self.sessions), key=lambda pair: pair[0])):
            when = BEGINS.timestamp() - place * HOUR
            os.utime(self.path(session), (when, when))
        return self


def short(world, start, at, project="shop", model=OPUS, requests=1):
    """A session with one message and so many requests, ten seconds each. It is good for counting."""
    one = world.session(start, project)
    one.main.model = model
    one.main.typed(at)
    for number in range(requests):
        one.main.says(at + 10 * (number + 1), f"m{number}", "text")
    return one
