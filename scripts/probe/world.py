"""Invented sessions of Claude Code, written as files, and what they have to say, worked out apart from cc-past.

Everything here is made up. A `World` has folders, a folder has sessions, and a session has a main file and agents.
"""
import copy
import json
import os
import shutil
import subprocess
from collections import OrderedDict, defaultdict
from fractions import Fraction

START = 1_796_119_200_000  # 2026-12-01T10:00:00.000Z
# With the changes that the review proposes, some answers are others.
CHANGED = os.environ.get("CHANGED") == "1"
HOUR = 3_600_000
DAY = 24 * HOUR
KINDS = ["input", "output", "cache_read", "cache_write_5m", "cache_write_1h"]
OPUS, SONNET, HAIKU, MYSTERY = "claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5", "claude-mystery-1"
PRICES = {
    OPUS: ([4.0, 20.0, 0.2, 5.0, 8.0], None),
    SONNET: ([2.0, 10.0, 0.1, 2.5, 4.0], None),
    HAIKU: ([0.1, 0.5, 0.01, 0.125, 0.2], (100_000, [0.5, 2.5, 0.05, 0.625, 1.0])),
}


def prices_toml():
    text = ""
    for model, (usual, long) in PRICES.items():
        text += f"[{model}]\n" + "".join(f"{kind} = {usd}\n" for kind, usd in zip(KINDS, usual)) + "\n"
        if long:
            text += f"[{model}.long]\nover = {long[0]}\n"
            text += "".join(f"{kind} = {usd}\n" for kind, usd in zip(KINDS, long[1])) + "\n"
    return text


def iso(ms):
    s, ms = divmod(ms, 1000)
    days, s = divmod(s, 86_400)
    # Days from 1970 to a date, as Howard Hinnant writes it.
    z = days + 719_468
    era = z // 146_097
    doe = z - era * 146_097
    yoe = (doe - doe // 1460 + doe // 36_524 - doe // 146_096) // 365
    doy = doe - (365 * yoe + yoe // 4 - yoe // 100)
    mp = (5 * doy + 2) // 153
    day = doy - (153 * mp + 2) // 5 + 1
    month = mp + 3 if mp < 10 else mp - 9
    year = yoe + era * 400 + (month <= 2)
    return f"{year:04}-{month:02}-{day:02}T{s // 3600:02}:{s % 3600 // 60:02}:{s % 60:02}.{ms:03}Z"


class Log:
    """The lines of one agent. Times are milliseconds after START."""

    count = 0

    def __init__(self, session, project, agent=None):
        self.session, self.project, self.agent = session, project, agent
        self.lines, self.closed = [], False
        self.model, self.tokens = OPUS, [10, 100, 1_000, 200, 50]

    def put(self, at, kind, **more):
        Log.count += 1
        line = {"type": kind, "uuid": f"u{Log.count}", "timestamp": iso(START + at), "sessionId": self.session,
                "cwd": f"/home/somebody/{self.project}", "isSidechain": self.agent is not None}
        line.update(more)
        line["_at"] = START + at
        self.lines.append(line)
        return self

    def user(self, at, content, **more):
        return self.put(at, "user", message={"role": "user", "content": content}, **more)

    def person(self, at):
        return self.user(at, "said", promptSource="typed")

    def order(self, at):
        return self.user(at, "said")

    def message(self, at):
        return self.user(at, "said", isMeta=True)

    def notice(self, at):
        return self.user(at, "said", promptSource="system", origin={"kind": "task-notification"})

    def uses(self, model, tokens):
        self.model, self.tokens = model, list(tokens)
        return self

    def answer(self, at, request, block, tokens=None):
        i, o, r, w5, w1 = tokens or self.tokens
        usage = {"input_tokens": i, "output_tokens": o, "cache_read_input_tokens": r, "cache_creation_input_tokens": w5 + w1,
                 "cache_creation": {"ephemeral_5m_input_tokens": w5, "ephemeral_1h_input_tokens": w1}}
        message = {"id": request, "role": "assistant", "model": self.model, "content": [block], "usage": usage}
        return self.put(at, "assistant", effort="medium", message=message)

    def says(self, at, request, tokens=None):
        return self.answer(at, request, {"type": "text", "text": "said"}, tokens)

    def calls(self, at, request, tool, call, tokens=None):
        return self.answer(at, request, {"type": "tool_use", "id": call, "name": tool, "input": {}}, tokens)

    def result(self, at, call):
        return self.user(at, [{"type": "tool_result", "tool_use_id": call, "content": "said"}])

    def write(self, path):
        with open(path, "w") as file:
            for line in self.lines:
                file.write(json.dumps({key: value for key, value in line.items() if key != "_at"}) + "\n")
        os.chmod(path, 0o000 if self.closed else 0o644)


class Session:
    def __init__(self, folder, id, project):
        self.folder, self.id, self.project = folder, id, project
        self.main = Log(id, project)
        self.agents = OrderedDict()  # id: (about or None, Log)
        self.closed_names = set()

    def agent(self, id, kind="Explore", name="Look", call="call", known=True):
        log = Log(self.id, self.project, id)
        about = {"agentType": kind, "description": name, "toolUseId": call, "effort": "medium"} if known else None
        self.agents[id] = (about, log)
        return log


class World:
    def __init__(self, place):
        self.place = place
        self.sessions = []
        self.zone = "UTC"

    def session(self, project, id, folder=None):
        one = Session(folder or f"-home-somebody-{project}", id, project)
        self.sessions.append(one)
        return one

    def resumed(self, olds, project, id, same_cwd=False, folder=None):
        """A session that goes on with others: it begins with a copy of the lines of their main agent."""
        one = self.session(project, id, folder)
        lines = [copy.deepcopy(line) for old in olds for line in old.main.lines]
        if len(olds) > 1:
            lines.sort(key=lambda line: line["_at"])
        for line in lines:
            line["sessionId"] = id
            if not same_cwd:
                line["cwd"] = f"/home/somebody/{project}"
        one.main.lines = lines
        return one

    @property
    def projects(self):
        return os.path.join(self.place, "projects")

    def write(self):
        if os.path.isdir(self.place):
            shutil.rmtree(self.place)
        os.makedirs(self.projects)
        with open(os.path.join(self.place, "prices.toml"), "w") as file:
            file.write(prices_toml())
        for one in self.sessions:
            folder = os.path.join(self.projects, one.folder)
            os.makedirs(folder, exist_ok=True)
            one.main.write(os.path.join(folder, one.id + ".jsonl"))
            if one.agents:
                inside = os.path.join(folder, one.id, "subagents")
                os.makedirs(inside)
                for id, (about, log) in one.agents.items():
                    log.write(os.path.join(inside, f"agent-{id}.jsonl"))
                    if about is not None:
                        path = os.path.join(inside, f"agent-{id}.meta.json")
                        with open(path, "w") as file:
                            json.dump(about, file)
                        os.chmod(path, 0o000 if id in one.closed_names else 0o644)
        return self

    def run(self, *words, zone=None, prices=True):
        words = list(words) + ["--from", self.projects]
        if prices:
            words += ["--prices", os.path.join(self.place, "prices.toml")]
        done = subprocess.run(["cc-past"] + words, env={"PATH": os.environ["PATH"], "HOME": self.place, "TZ": zone or self.zone},
                              capture_output=True, text=True, cwd=self.place)
        return done.returncode, done.stdout, done.stderr

    def json(self, *words, **how):
        code, out, err = self.run(*words, "--json", **how)
        if code != 0:
            raise RuntimeError(f"{words} ended with {code}: {err}")
        return [json.loads(line) for line in out.splitlines()]


# What the files say, by the words of whoever asked for it and by the plan. It shares nothing with cc-past.

def union(spans):
    all = []
    for begin, end in sorted(span for span in spans if span[0] < span[1]):
        if all and begin <= all[-1][1]:
            all[-1][1] = max(all[-1][1], end)
        else:
            all.append([begin, end])
    return [tuple(one) for one in all]


def length(spans, since=None, until=None):
    since = -(10**18) if since is None else since
    until = 10**18 if until is None else until
    return sum(max(0, min(end, until) - max(begin, since)) for begin, end in union(spans))


def read(log, main):
    """What an agent did: its stretches, the messages of the person, all the messages, its requests in order, and when
    something first happened to it."""
    stretches, person, messages, requests = [], [], [], OrderedDict()
    open_, end, first = None, 0, 10**18
    for line in [] if log.closed else log.lines:
        at, message = line["_at"], line.get("message", {})
        first = at if first == 10**18 else first
        content = message.get("content")
        results = isinstance(content, list) and any(block["type"] == "tool_result" for block in content)
        if line["type"] == "assistant" or results:
            if open_ is None:
                open_ = [max(at, end), max(at, end), False]
            open_[1], open_[2] = max(open_[1], at), True
            if line["type"] == "assistant" and message["model"] != "<synthetic>":
                usage = message["usage"]
                tokens = [usage["input_tokens"], usage["output_tokens"], usage["cache_read_input_tokens"],
                          usage["cache_creation"]["ephemeral_5m_input_tokens"],
                          usage["cache_creation"]["ephemeral_1h_input_tokens"]]
                old = requests.get(message["id"])
                requests[message["id"]] = (old[0] if old else at, old[1] if old else message["model"], tokens)
            continue
        if line["type"] != "user":
            continue
        # Every other line that we write is a message for this agent.
        if open_ and open_[2]:
            stretches.append((open_[0], open_[1]))
            end = open_[1]
        open_ = [max(at, end), max(at, end), False]
        messages.append(at)
        if main and line.get("promptSource") == "typed":
            person.append(at)
    if open_ and open_[2]:
        stretches.append((open_[0], open_[1]))
    return stretches, person, messages, requests, first


def price(model, tokens):
    """What a request costs, exactly, or nothing if nobody knows."""
    if model not in PRICES:
        return None
    usual, long = PRICES[model]
    front = tokens[0] + tokens[2] + tokens[3] + tokens[4]
    each = long[1] if long and front > long[0] else usual
    return sum((Fraction(count) * Fraction(str(usd)) for count, usd in zip(tokens, each)), Fraction(0)) / 1_000_000


class Facts:
    """A session as its files say."""

    def __init__(self, one, place):
        self.one, self.place = one, place
        parts = [("main", "main", read(one.main, True))]
        for id, (about, log) in one.agents.items():
            kind = about["agentType"] if about is not None and id not in one.closed_names else None
            parts.append((id, kind, read(log, False)))
        parts[1:] = sorted(parts[1:], key=lambda part: (part[2][4], part[0]))
        self.parts = parts
        self.spans = [span for part in parts for span in part[2][0]]
        said = [at for part in parts for at in part[2][2]]
        self.empty = not self.spans and not said
        if self.empty:
            return
        if self.spans:
            self.whole = (min(span[0] for span in self.spans), max(span[1] for span in self.spans))
        else:
            self.whole = (said[0], said[0])
        self.person = parts[0][2][1]
        seen, self.requests = set(), []  # (id, at, model, tokens, kind of agent, agent)
        for id, kind, (_, _, _, requests, _) in parts:
            for request, (at, model, tokens) in requests.items():
                if request not in seen:
                    seen.add(request)
                    self.requests.append((request, at, model, tokens, kind, id))
        lines = [line for _, log in [(None, one.main)] + list(one.agents.values()) if not log.closed for line in log.lines]
        self.project = next((line["cwd"].rsplit("/", 1)[1] for line in lines), None)
        self.work_lines = [(line["uuid"], line["_at"]) for line in lines if line["type"] == "assistant"
                           or isinstance(line.get("message", {}).get("content"), list)]


def cost(requests):
    known, none = Fraction(0), set()
    for _, _, model, tokens, _, _ in requests:
        usd = price(model, tokens)
        if usd is None:
            none.add(model)
        else:
            known += usd
    return float(known), sorted(none)


def tokens(requests):
    return [sum(one[3][at] for one in requests) for at in range(5)]


def facts(world):
    """All the sessions that have something, in the order in which they ended, each with what is only its own."""
    order = sorted(world.sessions, key=lambda one: (one.id, one.folder))
    all = [Facts(one, place) for place, one in enumerate(order)]
    all = [one for one in all if not one.empty]
    # What is copied is only of the main agent, so with the changes it is of the one whose main agent ended first.
    main = lambda one: max([span[1] for span in one.parts[0][2][0]], default=one.whole[1]) if CHANGED else 0
    all.sort(key=lambda one: (main(one), one.whole[1], one.one.id, one.place))
    owner = {}
    for place, one in enumerate(all):
        one.own, one.copied = [], set()
        for request in one.requests:
            if owner.setdefault(request[0], place) == place:
                one.own.append(request)
            else:
                one.copied.add(owner[request[0]])
    return all
