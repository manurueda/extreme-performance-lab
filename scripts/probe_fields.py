#!/usr/bin/env python3
"""Compares what the README of cc-past says of --json with what comes out."""
import json
import re
import subprocess
import sys

prices = ["--prices", sys.argv[1]]
text = open("crates/cc-past/README.md").read().split("## What comes out with `--json`\n", 1)[1].split("\n## ", 1)[0]


def names(part):
    return set(re.findall(r"`([a-z_0-9]+)`", part))


def ask(*words):
    out = subprocess.run(["cc-past", *words, "--json", *prices], capture_output=True, text=True).stdout
    return [json.loads(line) for line in out.splitlines()]


def item(name):
    found = re.search(rf"^\s*- (?:\*\*)?`{name}`(?:\*\*)?.*$", text, re.MULTILINE)
    return names(found[0]) - {name}


def say(what, documented, keys):
    print(f"{what}: only in the README {sorted(documented - keys) or '-'}; only in the answer {sorted(keys - documented) or '-'}")


tokens = {"input", "output", "cache_read", "cache_write_5m", "cache_write_1h"}
one = ask("list")[0]
say("list", item("list") - {"null"} - tokens, set(one))
show = ask("show", "5f3c")[0]
say("show, besides list", {"by_round", "by_agent", "by_tool", "at_once", "path"}, set(show) - set(one))
for name in ("by_round", "by_agent", "by_tool"):
    say(name, item(name) - {"null", "main"}, set(show[name][0]))
say("at_once", item("at_once") - {"elapsed_ms"}, set(show["at_once"]))
say("path", item("path") - {"working_ms"}, set(show["path"][0]))
say("cost", item("cost") - {"null"}, set(ask("cost", "--by", "day")[0]))
compare = ask("compare", "5f3c", "77ab")[0]
say("compare", {"a", "b", "difference"}, set(compare))
say("difference, against list", {k for k, v in one.items() if isinstance(v, (int, float, dict)) and not isinstance(v, bool)}, set(compare["difference"]))
