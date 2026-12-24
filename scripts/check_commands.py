#!/usr/bin/env python3
"""Asks our programs whether they understand every command that the documents and the experiments show.

    python3 scripts/check_commands.py          with the programs in PATH
    python3 scripts/check_commands.py --list   only says which commands those are

Each one is typed with `--help` behind its own arguments. So the program reads what is before, says what it does not
know, and does nothing else. Where it runs an experiment, `cc-bench plan` says too whether there is one with those arms.
Whether a command does what is said of it, that is for the tests.

It ends with 0, or with 1 and a line for each command that nobody understands.
"""

import itertools
import pathlib
import re
import shlex
import subprocess
import sys
import tempfile
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
FENCE = re.compile(r"^\s*(`{3,}|~{3,})\s*(\w*)")
CODE = re.compile(r"(`+)(.+?)\1")
VARIABLE = re.compile(r"\w+=")
# Words of the shell that have a command behind.
BEFORE = {"do", "then", "else", "time", "exec", "!"}
SHELLS = {"sh", "bash", "zsh"}
EXPERIMENT = re.compile(r"EXP-\w?\d+|B\d\d")
SPECIAL = re.compile(r"[();<>|&]+")
NAME = re.compile(r"\{(\w+)\}")


def ours():
    """The programs that we have."""
    return {path.parent.name for path in (ROOT / "crates").glob("cc-*/Cargo.toml")}


def typed(text, programs):
    """What a Markdown file says that somebody types, in its blocks, or between other words if it begins with one of these:
    the number of each line, what it is, and whether it is between other words."""
    fence, kind, begun, words = None, "", 0, ""
    for number, line in enumerate(text.splitlines(), 1):
        mark = FENCE.match(line)
        if fence is None:
            if mark:
                fence, kind = mark[1], mark[2]
            else:
                spans = (code[2].strip() for code in CODE.finditer(line))
                yield from ((number, span, True) for span in spans if span.split(" ")[0] in programs | BEFORE)
            continue
        if mark and mark[1].startswith(fence) and not mark[2]:
            fence = None
            continue
        line = line.strip()
        if kind == "console" and not words:
            if not line.startswith("$ "):
                continue
            line = line[2:]
        elif kind not in ("console", "sh", "bash"):
            continue
        begun = begun if words else number
        words += line
        if words.endswith("\\"):
            words = words[:-1]
            continue
        yield begun, words, False
        words = ""


def split(line):
    """The simple commands of a line of the shell, each as its words. What comes behind a redirection is not one."""
    reader = shlex.shlex(line, posix=True, punctuation_chars=True)
    reader.whitespace_split = True
    command, skip = [], False
    for word in reader:
        if SPECIAL.fullmatch(word):
            skip = word[0] in "<>" or (skip and word[0] == "&" and len(word) == 1)
            if not skip:
                yield command
                command = []
        elif skip:
            skip = False
        else:
            command.append(word)
    yield command


def of_ours(words, programs):
    """The commands of ours in there: this one, and those that it starts behind `--` or gives to a shell with `-c`."""
    while words and (words[0] in BEFORE or VARIABLE.match(words[0])):
        words = words[1:]
    if not words:
        return
    if words[0] in SHELLS and words[1:2] == ["-c"]:
        for command in split(" ".join(words[2:3])):
            yield from of_ours(command, programs)
        return
    own, inside = words, []
    if "--" in words:
        at = words.index("--")
        own, inside = words[:at], words[at + 1 :]
    if own and own[0] in programs:
        yield own
    yield from of_ours(inside, programs)


def arms(experiment):
    """The name of each arm and what it puts in the command. With factors, there is one for each way to combine them."""
    for arm in experiment.get("arm", ()):
        yield arm["name"], arm.get("vars", {})
    if factors := experiment.get("factor"):
        for levels in itertools.product(*(factor["levels"] for factor in factors)):
            values = {name: value for level in levels for name, value in level.get("vars", {}).items()}
            yield ", ".join(level["name"] for level in levels), values


def shown(programs):
    """Every command: where it is, its words, and whether it is only spoken about."""
    names = subprocess.run(["git", "ls-files", "-z", "*.md", "*.toml"], cwd=ROOT, check=True, stdout=subprocess.PIPE)
    for name in sorted(filter(None, names.stdout.decode().split("\0"))):
        path = ROOT / name
        if name.endswith(".md"):
            for number, line, spoken in typed(path.read_text(encoding="utf-8"), programs):
                for command in split(line):
                    # Between other words it means that there is more, and in a block it is what somebody would write.
                    whole = [word for word in command if not (spoken and word == "…")]
                    for one in of_ours(whole, programs):
                        yield f"{name}:{number}", one, spoken
        elif "experiments" in path.parts:
            experiment = tomllib.loads(path.read_text(encoding="utf-8"))
            work = experiment["workload"]
            for words in (work.get("command"), work.get("prepare")):
                for name_of_arm, its in arms(experiment) if words else ():
                    values = {**work.get("vars", {}), **its}
                    filled = [NAME.sub(lambda name: str(values.get(name[1], "1")), word) for word in words]
                    for one in of_ours(filled, programs):
                        yield f"{name}, {name_of_arm}", one, False


def questions(words):
    """What to ask about a command, and whether it has to be in the repository."""
    yield [*words, "--help"], False
    if words[0] == "cc-bench" and "run" in words and any(map(EXPERIMENT.fullmatch, words)):
        only_run = ("--spend", "--without-permissions", "--resume", "--keep-conversation")
        plan = [word for word in words if word not in only_run]
        plan[plan.index("run")] = "plan"
        yield plan, True


def ask(words, spoken, nowhere):
    """What is wrong with a command, or nothing. Whoever speaks about an option does not always say its value."""
    for question, here in questions(words):
        try:
            answer = subprocess.run(
                question, cwd=ROOT if here else nowhere, stdin=subprocess.DEVNULL, capture_output=True, timeout=60
            )
        except (OSError, subprocess.TimeoutExpired) as problem:
            return str(problem)
        if answer.returncode:
            said = answer.stderr.decode(errors="replace").strip().splitlines()
            if not (spoken and any("a value is required for" in line for line in said)):
                return " ".join(said[:3]) or f"it ends with {answer.returncode}"
    return None


def main():
    if set(sys.argv[1:]) - {"--list"}:
        print(__doc__.strip(), file=sys.stderr)
        return 0 if sys.argv[1] in ("-h", "--help") else 2
    all_of_them, asked, bad = list(shown(ours())), {}, 0
    if "--list" in sys.argv:
        print("\n".join(f"{where}: {shlex.join(words)}" for where, words, _ in all_of_them))
        return 0
    with tempfile.TemporaryDirectory() as nowhere:
        for where, words, spoken in all_of_them:
            key = (spoken, *words)
            if key not in asked:
                asked[key] = ask(words, spoken, nowhere)
            if asked[key]:
                bad += 1
                print(f"{where}: {shlex.join(words)}\n    {asked[key]}")
    print(f"{len(all_of_them)} commands, {len(asked)} of them different, and {bad or 'none'} that nobody understands")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
