"""Not for the repository. Compares the page of the program with one drawn apart from its JSON, in invented sessions."""

import collections
import datetime
import html.parser
import json
import pathlib
import random
import re
import shutil
import subprocess
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import drawn  # noqa: E402

ROOT = pathlib.Path("target/pages").resolve()
PAGE = ROOT.with_name("page.html")
START = 1796119200000
MODELS = ["claude-opus-5-6", "claude-haiku-5-5", "claude-next-1"]
PRICES = "".join(f"[{name}]\ninput = {a}\noutput = {b}\ncache_read = {c}\ncache_write_5m = {d}\ncache_write_1h = {e}\n"
                 for name, a, b, c, d, e in [(MODELS[0], 4, 20, 0.2, 5, 8), (MODELS[1], 1, 5, 0.1, 1.25, 2)])
KINDS = ["general-purpose", "Explore", None]
WORDS = "look for the slow test of all that somebody could name <b> & \"it\" or https://example.com".split()


def when(ms):
    at = datetime.datetime.fromtimestamp((START + ms) / 1000, datetime.timezone.utc)
    return at.strftime("%Y-%m-%dT%H:%M:%S.") + f"{(START + ms) % 1000:03}Z"


class Session:
    """The files of a session, line by line, and when each of its agents worked."""

    def __init__(self, rng, size):
        self.rng, self.size, self.number = rng, size, 0
        self.files, self.about = {"main": []}, {}
        self.names = rng.random() < 0.8

    def id(self, what):
        self.number += 1
        return f"{what}_{self.number}"

    def put(self, who, ms, kind, message, mark, **more):
        line = {"type": kind, "timestamp": when(ms), "cwd": "/home/ana/shop", "message": message, **more}
        self.files[who].append((ms, mark, line))

    def message(self, who, ms):
        more = {"promptSource": "typed"} if who == "main" else {"isMeta": True}
        self.put(who, ms, "user", {"content": "said"}, "message", **more)

    def wrote(self, who, ms, blocks=()):
        rng = self.rng
        usage = {"input_tokens": rng.randrange(50), "output_tokens": rng.randrange(900), "cache_read_input_tokens": rng.randrange(90000),
                 "cache_creation_input_tokens": rng.randrange(3000)}
        model = rng.choices(MODELS, [20, 5, self.size.get("next", 0)])[0]
        self.put(who, ms, "assistant", {"id": self.id("msg"), "model": model, "content": list(blocks), "usage": usage}, "work")

    def answered(self, who, ms, id):
        self.put(who, ms, "user", {"content": [{"type": "tool_result", "tool_use_id": id, "content": "said"}]}, "work")

    def work(self, who, ms, deep):
        """A turn of this agent from here on. When it ends."""
        rng = self.rng
        self.message(who, ms)
        for _ in range(rng.randrange(1, 4)):
            ms += rng.randrange(200, 9000)
            uses = [(self.id("toolu"), "Agent" if deep < 5 and len(self.files) <= self.size["agents"] and rng.random() < self.size["launch"] else "Bash")
                    for _ in range(rng.randrange(1, 4))]
            for id, name in uses:
                self.wrote(who, ms, [{"type": "tool_use", "id": id, "name": name, "input": {}}])
            ends = []
            for id, name in uses:
                if name == "Bash":
                    ends.append((ms + rng.randrange(1, 20000), id))
                    continue
                kid = f"a{len(self.files):03}"
                self.files[kid] = []
                self.about[kid] = {"agentType": rng.choice(KINDS), "toolUseId": id, "description": " ".join(rng.sample(WORDS, 5)) if self.names else None}
                if who != "main":
                    self.about[kid]["parentAgentId"] = who
                behind = rng.random() < 0.3
                last = self.work(kid, ms + rng.randrange(1, 300), deep + 1)
                if rng.random() < 0.3:
                    last = self.work(kid, last + rng.randrange(1, 9000), deep + 1)
                ends.append((ms + 50 if behind else last + rng.randrange(1, 200), id))
            for ms, id in sorted(ends):
                self.answered(who, ms, id)
        ms += rng.randrange(100, 9000)
        self.wrote(who, ms)
        return ms

    def fill(self):
        ms = 0
        for number in range(self.size["rounds"]):
            ms = self.work("main", ms, 0)
            ms += self.rng.choice([1, 500, 20000, 60000, 60000, self.size["pause"]])
        if self.rng.random() < 0.3:
            self.message("main", ms)
        return self

    def spans(self, who):
        """From each message until the last line before the next one."""
        out, begun, ended = [], None, None
        for ms, mark, _ in [*self.files[who], (None, "message", None)]:
            if mark == "message":
                if ended is not None:
                    out.append((START + begun, START + ended))
                begun, ended = ms, None
            else:
                ended = ms
        return out

    def write(self, folder, id):
        (folder / id / "subagents").mkdir(parents=True)
        for who, lines in self.files.items():
            path = folder / f"{id}.jsonl" if who == "main" else folder / id / f"subagents/agent-{who}.jsonl"
            path.write_text("".join(json.dumps(line) + "\n" for *_, line in lines))
        for who, about in self.about.items():
            (folder / id / f"subagents/agent-{who}.meta.json").write_text(json.dumps({name: value for name, value in about.items() if value is not None}))


def moment(text):
    return round(datetime.datetime.fromisoformat(text).timestamp() * 1000)


def tokens(all):
    return tuple(all[name] for name in ("input", "output", "cache_read", "cache_write_5m", "cache_write_1h"))


def told(shown, session):
    """What the program answers in JSON, as whoever drew the page wants it."""
    agents = [dict(id=one["agent"], name=one["name"], kind=one["type"], parent=one["parent"], spans=session.spans(one["agent"]), requests=one["requests"],
                   tokens=tokens(one["tokens"]), usd=one["cost_known_usd"], no_price=one["no_price"], models=one["models"], working=one["working_ms"])
              for one in shown["by_agent"]]
    rounds = [(one["n"], moment(one["started"]), moment(one["ended"]), one["working_ms"], one["requests"], one["cost_known_usd"], one["no_price"])
              for one in shown["by_round"]]
    return dict(id=shown["session"], project=shown["project"], started=moment(shown["started"]), ended=moment(shown["ended"]), elapsed=shown["elapsed_ms"],
                working=shown["working_ms"], waiting=shown["waiting_ms"], requests=shown["requests"], tokens=tokens(shown["tokens"]), usd=shown["cost_known_usd"],
                no_price=shown["no_price"], broken=shown["broken_lines"], untimed=shown["untimed_requests"], unread=shown["unread_files"], rounds=rounds,
                agents=agents, at_once={int(many): ms for many, ms in shown["at_once"]["ms"].items()},
                path=[(one["agent"], moment(one["started"]), one["ms"]) for one in shown["path"]])


class Events(html.parser.HTMLParser):
    """A page as a list of what is in it, without what is known to be written in another way."""

    def __init__(self, text):
        super().__init__(convert_charrefs=True)
        self.all, self.style = [], False
        self.feed(text)
        self.close()

    def handle_starttag(self, tag, attributes):
        self.style = tag == "style"
        if tag != "bdi":
            self.all.append((tag, *(f"{name}={value}" for name, value in attributes if name != "data-name")))

    def handle_endtag(self, tag):
        self.style = False
        if tag != "bdi":
            self.all.append((f"/{tag}",))

    def handle_data(self, text):
        if self.style or not text.strip():
            return
        if self.all and self.all[-1][0] == "words":
            text = self.all.pop()[1] + text
        self.all.append(("words", text.strip("\n")))


NUMBER = re.compile(r"\d+(?:\.\d+)?")


def alike(one, other):
    """The same, or with a place that another way of rounding moves a little."""
    if one == other:
        return True
    if one[0] != other[0] or len(one) != len(other) or one[0] == "words":
        return False
    for a, b in zip(one, other):
        if a != b and (not a.startswith(("style=", "d=")) or NUMBER.sub("#", a) != NUMBER.sub("#", b)
                       or any(abs(float(x) - float(y)) > 0.11 + (1 if a.startswith("d=") else 0) * 0.45 for x, y in zip(NUMBER.findall(a), NUMBER.findall(b)))):
            return False
    return True


SIZES = [
    dict(rounds=1, agents=0, launch=0, pause=1000),
    dict(rounds=3, agents=4, launch=0.4, pause=3_600_000),
    dict(rounds=8, agents=18, launch=0.5, pause=86_400_000, next=2),
    dict(rounds=25, agents=30, launch=0.4, pause=7_200_000),
    dict(rounds=70, agents=60, launch=0.3, pause=600_000, next=1),
    dict(rounds=12, agents=90, launch=0.7, pause=40_000_000),
    dict(rounds=130, agents=10, launch=0.1, pause=30_000_000),
]


def main(many):
    shutil.rmtree(ROOT, ignore_errors=True)
    folder = ROOT / "projects/-home-ana-shop"
    folder.mkdir(parents=True)
    (ROOT / "prices.toml").write_text(PRICES)
    seen, wrong = collections.Counter(), 0
    for number in range(many):
        rng = random.Random(number)
        session, id = Session(rng, SIZES[number % len(SIZES)]).fill(), f"{number:08x}-0000-4000-8000-000000000000"
        session.write(folder, id)
        zone, hours = rng.choice([("UTC", 0), ("<-05>5", -5), ("<+09>-9", 9)])
        ask = lambda *arguments: subprocess.run(["cc-past", *arguments, "--from", str(ROOT), "--prices", str(ROOT / "prices.toml")],
                                                env={"HOME": str(ROOT), "TZ": zone, "PATH": __import__("os").environ["PATH"]}, capture_output=True, text=True, check=True).stdout
        shown = json.loads(ask("show", id, "--json"))
        ask("page", id, "--out", str(PAGE))
        for one in shown["by_agent"]:
            assert one["stretches"] == len(session.spans(one["agent"])), (id, one["agent"])
        apart = told(shown, session)
        got = Events(PAGE.read_text()).all
        wanted = Events(drawn.page(apart, drawn.zone(hours))).all
        axis = drawn.Axis(apart)
        seen.update(sessions=1, agents=len(apart["agents"]), rounds=len(apart["rounds"]), cuts=len(axis.cuts), waits=len(axis.waits),
                    short=len(axis.waits) - len(axis.drawn()), things=len(wanted))
        differences = [(at, a, b) for at, (a, b) in enumerate(zip(got, wanted)) if not alike(a, b)]
        if len(got) != len(wanted):
            differences.append(("how many", len(got), len(wanted)))
        if differences:
            wrong += 1
            if wrong <= 40:
                print(f"{number} ({len(apart['agents'])} agents, {len(apart['rounds'])} rounds): {len(differences)} differences")
                for at, a, b in differences[:3]:
                    print("   ", at, "\n      program:", str(a)[:400], "\n      apart:  ", str(b)[:400])
    print(dict(seen), "with differences:", wrong)


if __name__ == "__main__":
    main(int(sys.argv[1]))
