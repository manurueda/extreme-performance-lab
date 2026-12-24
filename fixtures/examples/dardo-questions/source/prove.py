#!/usr/bin/env python3
"""Proves the answers against Dardo itself: python3 prove.py FOLDER

FOLDER is a new one: Dardo is cloned into it, at the commit of the task. Questions 1, 2, 3 and 6 are tests that run its
code. For 4 and 5 the compiler names every place where something is used, because it is marked as deprecated. It needs Git,
Rust and the network.
"""

import json
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
TRUTH = HERE.parent / "hidden/checks/truth.json"
# These read a parameter, and no compiler lists that: somebody has followed it by hand.
BY_HAND = {
    "brain/kernel/src/ring.rs:wait_change_after",
    "brain/kernel/src/ring.rs:wait_until",
    "brain/planner/src/clocks.rs:look",
    "brain/planner/src/reaction.rs:settle",
}
FUNCTION = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))? )?(?:const |async |unsafe )*fn (\w+)")


def run(*command, cwd=None, **more):
    return subprocess.run(command, cwd=cwd, check=True, text=True, **more)


def deprecate(path, line):
    text = path.read_text(encoding="utf-8")
    if text.count(line) != 1:
        sys.exit(f"{path} has {text.count(line)} times {line!r}")
    path.write_text(text.replace(line, f"#[deprecated]\n{line}"), encoding="utf-8")


def function(path, line):
    """The function that this line is in, or None."""
    lines = path.read_text(encoding="utf-8").splitlines()
    inside = len(lines[line - 1]) - len(lines[line - 1].lstrip())
    for above in reversed(lines[: line - 1]):
        found = FUNCTION.match(above)
        if found and len(found[1]) < inside:
            return found[2]
    return None


def uses(dardo, *names):
    """Where the compiler sees them used, outside of the tests."""
    packages = ["dardo-data", "dardo-live", "dardo-realtime", "dardo-server"]
    command = ["cargo", "check", "--locked", "--lib", "--message-format=json"]
    command += [word for package in packages for word in ("-p", package)]
    # Tests are not compiled, and what a macro writes is in no function.
    found = set()
    for line in run(*command, cwd=dardo, stdout=subprocess.PIPE).stdout.splitlines():
        message = json.loads(line).get("message") or {}
        if (message.get("code") or {}).get("code") != "deprecated":
            continue
        for span in message["spans"]:
            if span["is_primary"] and any(f"`{name}`" in message["message"] or f"::{name}`" in message["message"] for name in names):
                name = function(dardo / span["file_name"], span["line_start"])
                found.add(f"{span['file_name']}:{name}")
    return found


def same(what, found, true):
    if found != true:
        sys.exit(f"{what}: the compiler says {sorted(found - true)} too, and not {sorted(true - found)}")
    print(f"{what}: {len(true)} as the compiler says")


def main():
    dardo = Path(sys.argv[1]).resolve()
    start = tomllib.loads((HERE.parent / "task.toml").read_text(encoding="utf-8"))["start"][0]
    truth = json.loads(TRUTH.read_text(encoding="utf-8"))
    run("git", "clone", "--quiet", "--no-checkout", start["url"], str(dardo))
    run("git", "checkout", "--quiet", "--detach", start["commit"], cwd=dardo)

    kernel = dardo / "brain/kernel/tests"
    kernel.mkdir()
    (kernel / "answers.rs").write_text((HERE / "settings.rs").read_text(encoding="utf-8"), encoding="utf-8")
    with (dardo / "brain/server/src/session/tests.rs").open("a", encoding="utf-8") as tests:
        tests.write((HERE / "order.rs").read_text(encoding="utf-8"))
    env = {**os.environ, "TRUTH": str(TRUTH)}
    for package, test in (("dardo-kernel", "the_answers_are"), ("dardo-server", "the_answers_say")):
        said = run("cargo", "test", "--locked", "-p", package, test, cwd=dardo, env=env, stdout=subprocess.PIPE).stdout
        if "1 passed" not in said:
            sys.exit(f"{package}: no test has run\n{said}")
        print(f"{package}: the test passes")

    deprecate(dardo / "brain/gate/src/reply.rs", "pub fn stops_nothing(")
    deprecate(dardo / "brain/gate/src/reply.rs", "pub fn is_an_answer(")
    deprecate(dardo / "brain/kernel/src/config/mod.rs", "    pub app_response_timeout_s: f64,")
    deprecate(dardo / "brain/planner/src/settings.rs", "    pub reaction: Duration,")
    deprecate(dardo / "brain/server/src/session/trace.rs", "    reacts_within: Duration,\n    /// Those that")
    found = uses(dardo, "stops_nothing", "is_an_answer")
    same("who calls it", {one for one in found if not one.startswith("brain/gate/") and not one.endswith(":None")}, set(truth["callers"]))
    found = uses(dardo, "app_response_timeout_s", "reaction", "reacts_within")
    read = {one for one in found if not one.startswith("brain/kernel/src/config/") and not one.endswith(":None")}
    same("where the value goes", read | BY_HAND, set(truth["timeout"]))


if __name__ == "__main__":
    main()
