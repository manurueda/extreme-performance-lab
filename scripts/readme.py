"""Types every command of the README of cc-past, and looks for each of its examples in what they answer. Not for the
repository.

    readme.py HOME LAB OUT    OUT is a folder where pages go
"""
import os, pathlib, re, shlex, subprocess, sys

home, lab, out = map(pathlib.Path, sys.argv[1:])
text = pathlib.Path("crates/cc-past/README.md").read_text()
env = {"PATH": os.environ["PATH"], "HOME": str(home), "CC_LAB_HOME": str(lab), "TZ": "UTC"}


def run(words):
    return subprocess.run(words, cwd=out, env=env, capture_output=True, text=True)


def said(words):
    got = run(words)
    return got.stdout


everything = "\n".join(
    said(["cc-past", *words.split()])
    for words in ("list", "show 5f3c", "show 9a7b", "cost", "cost --by project", "cost --by model", "cost --by agent",
                  "compare 5f3c 9a7b", "list --no-names", "show 5f3c --no-names")
)
bad = 0
blocks = list(re.finditer(r"^```(\w*)\n(.*?)^```$", text, re.M | re.S))
for block in blocks:
    number = text.count("\n", 0, block.start()) + 1
    kind, inside = block[1], block[2]
    if kind == "text":
        shown = [one for one in inside.splitlines() if not one.startswith("$ ")]
        for part in "\n".join(shown).strip("\n").split("\n\n"):
            there = part in everything
            bad += not there
            print(f"README:{number}: {part.splitlines()[0][:60]!r}: {'as it is' if there else 'NOT WHAT IT SAYS'}")
    if kind == "console":
        lines, at = inside.splitlines(), 0
        while at < len(lines):
            words = shlex.split(lines[at][2:], comments=True)
            wanted = []
            at += 1
            while at < len(lines) and not lines[at].startswith("$ "):
                wanted.append(lines[at])
                at += 1
            got = run(words)
            fine = not wanted or "\n".join(wanted).strip() == got.stdout.strip()
            bad += got.returncode != 0 or not fine
            print(f"README:{number}: $ {shlex.join(words)}: ends with {got.returncode}{'' if fine else ', AND ANOTHER ANSWER'}")
            if not fine:
                print("wanted:", *wanted, "got:", got.stdout, sep="\n")
for number, line in enumerate(text.splitlines(), 1):
    for code in re.findall(r"`(cc-past [^`]+)`", line):
        got = run(shlex.split(code))
        bad += got.returncode != 0
        print(f"README:{number}: `{code}`: ends with {got.returncode} {got.stderr.strip().splitlines()[-1:] if got.returncode else ''}")
print("of all that,", bad or "nothing", "is wrong")
