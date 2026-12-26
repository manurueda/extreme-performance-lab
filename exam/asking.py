"""Types commands as somebody would, and keeps all that comes out of them.

Each check gets an `Asking`: it makes folders with sessions, asks `cc-past`, and writes down what is not as it should be.
Nothing of the computer gets in: another home, no lab, a folder with nothing in it, UTC, and a `claude` that only writes
down that somebody started it.
"""

import hashlib
import json
import os
import signal
import stat
import subprocess

from sessions import PRICES, World

# How long anything here may take, in seconds. What goes on after that hangs.
PATIENCE = 15


class Wrong(Exception):
    """Without this there is nothing more to look at."""


class Answer:
    """What came out of a command."""

    def __init__(self, words, code, out, err):
        self.words, self.code, self.out, self.err = words, code, out, err

    @property
    def how(self):
        """How it ended, in words."""
        said = " ".join(self.err.split())[:160]
        return ("it goes on" if self.code is None else f"it ends with {self.code}") + (f" and says: {said}" if said else "")

    @property
    def crashed(self):
        """Whether it fell over: it has neither an answer nor a reason, but the traces of a fall."""
        return self.code not in (0, 1, 2) or "panicked" in self.err or "Traceback" in self.err

    def objects(self):
        """The JSON objects of the answer, one from each line. If there is something else, it is not what was asked."""
        found = []
        for line in self.out.splitlines():
            try:
                found.append(json.loads(line))
            except ValueError:
                raise Wrong(f"with --json, expected an object on each line, got {line[:100]!r}") from None
            if not isinstance(found[-1], dict):
                raise Wrong(f"with --json, expected an object on each line, got {line[:100]!r}")
        return found


def start(words, folder, env, **more):
    """Starts a command in a group of its own, so that whatever it starts can be ended with it."""
    pipe = subprocess.PIPE
    return subprocess.Popen(
        words, cwd=folder, env=env, stdin=subprocess.DEVNULL, stdout=pipe, stderr=pipe, start_new_session=True, **more
    )


def end(process, seconds=PATIENCE):
    """Waits for it. If it hangs, it goes, with all that it started."""
    try:
        out, err = process.communicate(timeout=seconds)
        return process.returncode, out.decode(errors="replace"), err.decode(errors="replace")
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        out, err = process.communicate()
        return None, out.decode(errors="replace"), err.decode(errors="replace")


def look(root):
    """All that there is in a folder, and how it is: what is written in each file, its mode, and when it changed."""
    found = {}
    for path in [root, *root.rglob("*")]:
        its = path.lstat()
        whole = ""
        if stat.S_ISREG(its.st_mode) and os.access(path, os.R_OK):
            with path.open("rb") as file:
                whole = hashlib.file_digest(file, "sha256").hexdigest()
        found[str(path.relative_to(root))] = (its.st_mode, its.st_mtime_ns, its.st_size, whole)
    return found


class Place:
    """Where the whole exam happens, and all that it has asked."""

    def __init__(self, root):
        # What came out each time, pages too, and which commands changed something in the folder of the sessions.
        self.root, self.answers, self.touched, self.count = root, [], [], 0
        self.home, self.here, self.out = root / "home", root / "here", root / "out"
        for folder in (self.home, self.here, self.out):
            folder.mkdir()
        self.prices = root / "prices.toml"
        self.prices.write_text(PRICES)
        programs, self.launched = root / "bin", root / "launched"
        programs.mkdir()
        (programs / "claude").write_text(f"#!/bin/sh\necho \"$@\" >> '{self.launched}'\n")
        (programs / "claude").chmod(0o755)
        self.env = {"PATH": f"{programs}:{os.environ['PATH']}", "HOME": str(self.home), "TZ": "UTC", "LANG": "C.UTF-8"}

    def fresh(self, name):
        """A new folder."""
        self.count += 1
        folder = self.root / f"{self.count:02}-{name}"
        folder.mkdir()
        return folder


class Asking:
    """What a check has in its hands."""

    def __init__(self, place):
        self.place, self.wrong, self.note = place, [], ""

    # What is there.

    def world(self):
        """A folder for sessions. `write` puts them there."""
        return World(self.place.fresh("world"))

    # Asking.

    def run(self, *words, world=None, prices=True, env=None, here=None, seconds=PATIENCE):
        """Types `cc-past` with these words, and where the sessions and the prices are."""
        whole = ["cc-past", *map(str, words)]
        whole += ["--from", str(world.projects)] if world else []
        whole += ["--prices", str(self.place.prices if prices is True else prices)] if prices else []
        before = look(world.projects) if world else None
        try:
            process = start(whole, here or self.place.here, {**self.place.env, **(env or {})})
        except FileNotFoundError:
            raise Wrong("there is no cc-past in the PATH") from None
        answer = Answer(whole, *end(process, seconds))
        self.place.answers.append(answer)
        if world and look(world.projects) != before:
            self.place.touched.append(self.typed(words))
        if answer.code is None:
            raise Wrong(f"`{self.typed(words)}`: expected that it ends, but after {seconds} s it goes on")
        return answer

    def good(self, *words, codes=(0,), **more):
        """The same, and it has to end well."""
        answer = self.run(*words, **more)
        if answer.code not in codes:
            raise Wrong(f"`{self.typed(words)}`: expected that it ends with {codes[0]}, but {answer.how}")
        return answer

    def list(self, world=None, *words, **more):
        """`list --json`: the sessions, in its order."""
        return self.good("list", *words, "--json", world=world, **more).objects()

    def show(self, world, session, *words, **more):
        """`show --json` of one session."""
        return self.one(self.good("show", session.id, *words, "--json", world=world, **more), "show")

    def cost(self, world, by, *words, **more):
        """`cost --by … --json`: each group by its key. Nobody has said how a day is written, but it begins like a date."""
        groups = self.good("cost", "--by", by, *words, "--json", world=world, **more).objects()
        return {str(group["key"])[: 10 if by == "day" else None]: group for group in groups}

    def page(self, world, session, *words, **more):
        """The text of the page of one session, that is the only thing that it leaves."""
        folder = self.place.fresh("page")
        answer = self.good("page", session.id, "--out", folder / "page.html", *words, world=world, **more)
        self.same("the files that `page --out` leaves", ["page.html"], sorted(os.listdir(folder)))
        try:
            text = (folder / "page.html").read_text(encoding="utf-8")
        except (OSError, UnicodeError) as problem:
            raise Wrong(f"`page --out` leaves nothing to read: {problem.__class__.__name__}") from None
        self.place.answers.append(Answer(answer.words, answer.code, text, ""))
        return text

    def one(self, answer, command):
        found = answer.objects()
        if len(found) != 1:
            raise Wrong(f"`{command} --json`: expected one object, got {len(found)}")
        return found[0]

    def typed(self, words):
        """A command without the folder where all of this happens."""
        return " ".join(["cc-past", *(str(word).replace(f"{self.place.root}/", "") for word in words)])

    # Saying what is wrong.

    def true(self, what, holds, got):
        """What was expected, whether it is so, and what there is."""
        if not holds:
            self.wrong.append(f"expected {what}, got {brief(got)}")
        return bool(holds)

    def same(self, what, expected, got):
        return self.true(f"{brief(expected)} as {what}", expected == got and type(expected) is type(got), got)

    def dollars(self, what, expected, got):
        """Money, that somebody may have rounded to a millionth."""
        number = isinstance(got, (int, float)) and not isinstance(got, bool)
        return self.true(f"{expected} as {what}", number and abs(got - expected) < 2e-6, got)

    def fields(self, what, expected, got):
        """Some fields of an object, and those inside of it. A number with a point is money."""
        if not isinstance(got, dict):
            return self.true(f"an object as {what}", False, got)
        for name, value in expected.items():
            if isinstance(value, dict):
                self.fields(f"{what}.{name}", value, got.get(name))
            elif isinstance(value, float):
                self.dollars(f"{what}.{name}", value, got.get(name))
            else:
                self.same(f"{what}.{name}", value, got.get(name, "nothing"))


def brief(value):
    """Something that is not as it should be, on one line and not too long."""
    text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False, default=str)
    text = " ".join(text.split())
    return text if len(text) <= 160 else f"{text[:157]}…"
