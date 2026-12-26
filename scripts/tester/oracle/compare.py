#!/usr/bin/env python3
"""Asks `cc-past` about invented folders and compares each number with the oracle. It also looks for what may not get out.

    compare.py PROGRAM SEED..SEED [--small] [--odd]
"""

import hashlib
import html.parser
import json
import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
PRICES = os.path.join(HERE, "prices.toml")
bad = 0


def say(*what):
    global bad
    bad += 1
    if bad < 40:
        print("BAD", *what)


def everything(folder):
    """What each file has inside and when it was written."""
    out = {}
    for where, folders, files in os.walk(folder):
        for name in files:
            path = os.path.join(where, name)
            out[path] = (os.stat(path).st_mtime_ns, hashlib.sha256(open(path, "rb").read()).hexdigest())
        out[where] = os.stat(where).st_mtime_ns
    return out


class Page(html.parser.HTMLParser):
    """Whether each tag of a page closes where it should, and what its tables say."""
    ALONE = {"meta", "link", "br", "img", "col", "hr", "input"}

    def __init__(self, text):
        super().__init__(convert_charrefs=True)
        self.open, self.wrong, self.rows, self.words = [], [], [], []
        self.feed(text)
        self.close()
        self.wrong += [f"{tag} is open" for tag in self.open]

    def handle_starttag(self, tag, attrs):
        for name, value in attrs:
            if name.startswith("on") or name in ("src", "action", "formaction", "ping", "srcset", "background"):
                self.wrong.append(f"{tag} has {name}")
            if name in ("href", "xlink:href") and not (value or "").startswith(("#", "data:")):
                self.wrong.append(f"{tag} goes to {value}")
        if tag in ("script", "iframe", "object", "embed", "form", "base"):
            self.wrong.append(tag)
        if tag == "tr":
            self.rows.append([])
        if tag not in self.ALONE:
            self.open.append(tag)

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        if tag not in self.ALONE:
            self.open.pop()

    def handle_endtag(self, tag):
        if tag in self.ALONE:
            return
        if not self.open or self.open[-1] != tag:
            self.wrong.append(f"{tag} closes and {self.open[-1:]} was open")
            if tag in self.open:
                del self.open[len(self.open) - 1 - self.open[::-1].index(tag):]
        else:
            self.open.pop()

    def handle_data(self, data):
        if self.open and self.open[-1] not in ("style",):
            self.words.append(data)


def near(a, b):
    if isinstance(a, float) or isinstance(b, float):
        return a is not None and b is not None and abs(a - b) < 1e-9 * max(1, abs(a), abs(b)) + 1e-12
    return a == b


def same(where, want, got, only=None):
    if isinstance(want, dict):
        for key, value in want.items():
            if only is not None and key not in only:
                continue
            if not isinstance(got, dict) or key not in got:
                say(where, key, "is not there")
            else:
                same(f"{where}.{key}", value, got[key])
    elif isinstance(want, list):
        if not isinstance(got, list) or len(want) != len(got):
            say(where, "length", len(want), got if not isinstance(got, list) else len(got))
        else:
            for n, (a, b) in enumerate(zip(want, got)):
                same(f"{where}[{n}]", a, b)
    elif not near(want, got):
        say(where, "want", want, "got", got)


def main():
    program, (first, last) = sys.argv[1], sys.argv[2].split("..")
    small = [word for word in ("--small", "--odd") if word in sys.argv]
    env = {**os.environ, "TZ": os.environ.get("ZQ_TZ", "Europe/Madrid")}
    sessions = 0
    for seed in range(int(first), int(last)):
        with tempfile.TemporaryDirectory() as folder:
            subprocess.run([sys.executable, os.path.join(HERE, "gen.py"), folder, str(seed), *small], check=True)
            before = everything(folder)
            want = json.loads(subprocess.run([sys.executable, os.path.join(HERE, "oracle.py"), folder, PRICES], check=True, stdout=subprocess.PIPE, env=env).stdout)

            def ask(*words, code=0):
                done = subprocess.run([program, *words, "--from", folder, "--prices", PRICES], capture_output=True, env=env)
                out, err = done.stdout.decode(), done.stderr.decode()
                if done.returncode != code:
                    say(f"seed {seed}", words, "ended with", done.returncode, err[:300])
                for name, text in (("stdout", out), ("stderr", err)):
                    for leak in re.findall(r"zqprivate\w*|/home\S*|/work\S*|" + re.escape(folder), text):
                        say(f"seed {seed}", words, name, "leaks", leak)
                    if text.count("\r") or re.search(r"[\x00-\x08\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]", text if "--json" not in words else ""):
                        say(f"seed {seed}", words, name, "has something that moves the terminal")
                    if name == "stdout" and "--json" not in words:
                        for line in text.splitlines():
                            if len(line) > 80 and not (words and words[0] == "page"):
                                say(f"seed {seed}", words, "is wider than 80:", len(line), line)
                                break
                    if "--no-names" in words:
                        for leak in re.findall(r"zqname\S*", text):
                            say(f"seed {seed}", words, name, "names", leak)
                return out

            lines = [json.loads(line) for line in ask("list", "--json").splitlines()]
            got = {one["session"]: one for one in lines}
            some = want["list"]
            if [one["session"] for one in lines if one["session"] in {s["session"] for s in some}] != [one["session"] for one in some]:
                say(f"seed {seed}", "list is not in order")
            for one in want["asked"]:
                words = [w for key, value in one["words"].items() for w in (f"--{key}", str(value))]
                answer = [json.loads(line)["session"] for line in ask("list", *words, "--json").splitlines()]
                if answer != one["list"]:
                    say(f"seed {seed}", words, "want", [s[:8] for s in one["list"]], "got", [s[:8] for s in answer])
                lines = [json.loads(line) for line in ask("cost", "--by", one["by"], *words, "--json").splitlines()]
                found = {str(group["key"]): group for group in lines}
                same(f"seed {seed} cost {one['by']} {words}", one["cost"], found)
                if len(one["cost"]) != len(found):
                    say(f"seed {seed} cost {one['by']} {words}", sorted(one["cost"]), sorted(found))
            for one in some:
                if one["session"] not in got:
                    say(f"seed {seed}", "list has no", one["session"])
                    continue
                same(f"seed {seed} list {one['session'][:8]}", one, got[one["session"]])
            ask("list")
            ask("list", "--no-names")
            ask("list", "--no-names", "--json")
            for one in some:
                sessions += 1
                wanted = want["show"][one["session"]]
                shown = json.loads(ask("show", one["session"], "--json"))
                where = f"seed {seed} show {one['session'][:8]}"
                same(where, {k: v for k, v in wanted.items() if k not in ("by_agent", "by_tool", "path")}, shown)
                agents = {a["agent"]: a for a in shown["by_agent"]}
                for agent in wanted["by_agent"]:
                    same(f"{where} {agent['agent'][:6]}", {**agent, "models": None} | {"models": sorted(agent["models"])}, {**agents.get(agent["agent"], {}), "models": sorted(agents.get(agent["agent"], {}).get("models", []))})
                tools = {t["tool"]: t for t in shown["by_tool"]}
                same(f"{where} tools", wanted["by_tool"], tools)
                if len(tools) != len(wanted["by_tool"]):
                    say(where, "tools", sorted(tools), sorted(wanted["by_tool"]))
                # What has to hold whatever the definition of the path is.
                path = shown["path"]
                if sum(part["ms"] for part in path) != shown["working_ms"]:
                    say(where, "the path is", sum(part["ms"] for part in path), "and the work", shown["working_ms"])
                if "path" in wanted:
                    same(f"{where} path", wanted["path"], [{k: part[k] for k in ("agent", "started", "ms")} for part in path])
                ask("show", one["session"][:8])
                ask("show", one["session"], "--no-names")
                ask("show", one["session"], "--no-names", "--json")
                page = os.path.join(folder, "..", f"page-{seed}.html")
                for words in ((), ("--no-names",)):
                    ask("page", one["session"], "--out", page, *words)
                    text = open(page).read()
                    if re.search(r"zqprivate|/home/|/work/", text):
                        say(where, "the page leaks")
                    if words and "zqname" in text:
                        say(where, "the page names")
                    if "://" in text or re.search(r"url\((?!data:)", text):
                        say(where, "the page asks somebody")
                    seen = Page(text)
                    if seen.wrong:
                        say(where, "the page is badly made:", seen.wrong[:3])
                    os.unlink(page)
            for how, groups in want["cost"].items():
                lines = [json.loads(line) for line in ask("cost", "--by", how, "--json").splitlines()]
                found = {str(one["key"]): one for one in lines}
                same(f"seed {seed} cost {how}", groups, found)
                if len(groups) != len(found):
                    say(f"seed {seed} cost {how}", sorted(groups), sorted(found))
                ask("cost", "--by", how)
                ask("cost", "--by", how, "--no-names")
            if len(some) > 1:
                a, b = some[0], some[1]
                both = json.loads(ask("compare", a["session"], b["session"], "--json"))
                same(f"seed {seed} compare a", a, both["a"])
                same(f"seed {seed} compare b", b, both["b"])
                for kind in a["tokens"]:
                    same(f"seed {seed} difference {kind}", b["tokens"][kind] - a["tokens"][kind], both["difference"]["tokens"][kind])
                same(f"seed {seed} difference cost_known_usd", b["cost_known_usd"] - a["cost_known_usd"], both["difference"]["cost_known_usd"])
                if (both["difference"]["cost_usd"] is None) != (a["cost_usd"] is None or b["cost_usd"] is None):
                    say(f"seed {seed} difference cost_usd", both["difference"]["cost_usd"])
                for key in ("elapsed_ms", "working_ms", "waiting_ms", "rounds", "agents", "requests", "broken_lines"):
                    same(f"seed {seed} difference {key}", b[key] - a[key], both["difference"][key])
                ask("compare", a["session"], b["session"])
                ask("compare", a["session"], b["session"], "--no-names")
            if everything(folder) != before:
                say(f"seed {seed}", "something changed in the folder that is only for reading")
    print(f"{sessions} sessions, {bad} things that are not as they should")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
