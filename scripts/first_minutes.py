#!/usr/bin/env python3
"""Types the commands of "The first five minutes" of README.md, one after another, as somebody who has just arrived.

    python3 scripts/first_minutes.py

The programs are the ones in PATH, so whoever starts this has got the repository and built it. Those two commands are left
out. One that goes on until Ctrl-C is asked for its page, and gets one.

It ends with 0 if every command ends well, all of them take less than five minutes, and Git sees nothing new in the
repository afterwards. It works in the repository itself, as the document says: it leaves there what it measured, in
folders that Git ignores.
"""

import pathlib
import re
import shlex
import signal
import subprocess
import sys
import time
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
HEADING = "## The first five minutes"
# What whoever starts this has done already.
DONE = ("git clone", "cargo build")
# These answer with 1 that something is missing on this computer, and nobody has everything.
MAY_SAY_NO = ("cc-lab doctor",)
ADDRESS = re.compile(r"# (http://\S+?),? ")
LIMIT = 300


def commands(text):
    """Each command of the section, with what its comment says."""
    section = text.split(HEADING + "\n", 1)[1].split("\n## ", 1)[0]
    for block in re.findall(r"```console\n(.*?)```", section, re.DOTALL):
        for line in block.splitlines():
            if line.startswith("$ ") and not line[2:].startswith(DONE):
                words, _, comment = line[2:].partition("  # ") if "  # " in line else (line[2:], "", "")
                yield words.strip(), f"# {comment.strip()} "


def page(command, address):
    """Starts something that shows a page, asks for it, and ends it as Ctrl-C does. Says what went wrong, if anything."""
    with subprocess.Popen(command, cwd=ROOT) as program:
        try:
            deadline = time.monotonic() + 30
            while True:
                try:
                    with urllib.request.urlopen(address, timeout=5) as answer:
                        body = answer.read()
                    break
                except OSError as problem:
                    if program.poll() is not None:
                        return f"it ended with {program.returncode} before anybody could look"
                    if time.monotonic() > deadline:
                        return f"nobody answers at {address}: {problem}"
                    time.sleep(0.1)
            if b"<html" not in body:
                return "what it shows is not a page"
            program.send_signal(signal.SIGINT)
            code = program.wait(timeout=20)
            return None if code in (0, 130, -signal.SIGINT) else f"after Ctrl-C it ended with {code}"
        except subprocess.TimeoutExpired:
            return "it goes on after Ctrl-C"
        finally:
            program.kill()


def git_sees():
    command = ["git", "status", "--porcelain", "--untracked-files=all"]
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout.decode()


def main():
    if len(sys.argv) > 1:
        print(__doc__.strip(), file=sys.stderr)
        return 0 if sys.argv[1] in ("-h", "--help") else 2
    before, bad, began = git_sees(), [], time.monotonic()
    typed = list(commands((ROOT / "README.md").read_text(encoding="utf-8")))
    if len(typed) < 5:
        print("README.md has no commands in that section any more", file=sys.stderr)
        return 1
    for line, comment in typed:
        print(f"\n$ {line}", flush=True)
        address, start = ADDRESS.search(comment), time.monotonic()
        try:
            if address:
                problem = page(shlex.split(line), address[1])
            else:
                code = subprocess.run(shlex.split(line), cwd=ROOT, stdin=subprocess.DEVNULL, timeout=LIMIT).returncode
                good = (0, 1) if line in MAY_SAY_NO else (0,)
                problem = None if code in good else f"it ended with {code}"
        except subprocess.TimeoutExpired:
            problem = f"it takes more than {LIMIT} s"
        except OSError as error:
            problem = str(error)
        print(f"-- {time.monotonic() - start:.1f} s{f', and {problem}' if problem else ''}", flush=True)
        if problem:
            bad.append(f"{line}: {problem}")
    took, after = time.monotonic() - began, git_sees()
    if after != before:
        bad.append(f"Git sees something else in the repository now:\n{after}")
    if took > LIMIT:
        bad.append("five minutes are not enough")
    print(f"\n{len(typed)} commands in {took:.0f} s")
    print("\n".join(f"WRONG: {one}" for one in bad))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
