#!/usr/bin/env python3
"""Looks at `answers.json`: python3 -I checks/check.py form|settings|deciders|without|callers|timeout|order

It says what is wrong and never what would be right, and ends with 1 if there is something.
"""

import json
import sys
from pathlib import Path

CHECKS = Path(__file__).resolve().parent
TRUTH = json.loads((CHECKS / "truth.json").read_text(encoding="utf-8"))


def same(said, true):
    """4 and 4.0 are one number, and true is none."""
    if isinstance(said, bool) or isinstance(true, bool):
        return said is true
    return type(said) in (int, float, str) and said == true


def names(what, value, wanted):
    if not isinstance(value, dict):
        yield f"{what} is not an object"
    elif set(value) != set(wanted):
        yield f"{what} has {sorted(value)} and not {sorted(wanted)}"


def words(what, value, once=True):
    if not isinstance(value, list) or not all(isinstance(one, str) for one in value):
        yield f"{what} is not a list of texts"
    elif once and len(set(value)) != len(value):
        yield f"{what} has something twice"


def form(said):
    """The form of the prompt, and nothing else."""
    wrong = list(names("the file", said, TRUTH))
    if wrong:
        return wrong
    for part in ("settings", "keys", "order"):
        wrong += names(part, said[part], TRUTH[part])
    wrong += names("without", said["without"], TRUTH["without"])
    if wrong:
        return wrong
    changed = said["without"]["settings"]
    if not isinstance(changed, dict) or not set(changed) <= set(TRUTH["settings"]):
        wrong.append("the settings in without are not some of those of question 1")
    wrong += words("deciders", said["deciders"])
    wrong += words("the deciders in without", said["without"]["deciders"])
    for part in ("callers", "timeout"):
        wrong += words(part, said[part])
    for case, events in said["order"].items():
        wrong += words(f"the order of {case}", events, once=False)
    return wrong


def values(what, said, true):
    for name in sorted(set(said) | set(true)):
        if name not in said:
            yield f"{what}: something is missing"
        elif name not in true or not same(said[name], true[name]):
            yield f"{what}: {name} is not {said[name]!r}"


def whole(what, said, true):
    """All of them, and no other."""
    for one in sorted(set(said) - set(true)):
        yield f"{what}: {one} is not one of them"
    missing = len(set(true) - set(said))
    if missing:
        yield f"{what}: {missing} missing"


def settings(said):
    yield from values("settings", said["settings"], TRUTH["settings"])
    yield from values("keys", said["keys"], TRUTH["keys"])


def deciders(said):
    yield from whole("deciders", said["deciders"], TRUTH["deciders"])


def without(said):
    yield from values("without", said["without"]["settings"], TRUTH["without"]["settings"])
    yield from whole("without", said["without"]["deciders"], TRUTH["without"]["deciders"])


def callers(said):
    yield from whole("callers", said["callers"], TRUTH["callers"])


def timeout(said):
    yield from whole("timeout", said["timeout"], TRUTH["timeout"])


def order(said):
    for case, true in TRUTH["order"].items():
        if said["order"][case] != true:
            yield f"order: {case} is not {said['order'][case]}"


ALL = {one.__name__: one for one in (form, settings, deciders, without, callers, timeout, order)}


def main():
    try:
        said = json.loads((CHECKS.parent / "answers.json").read_text(encoding="utf-8"))
    except (OSError, ValueError) as why:
        sys.exit(f"answers.json cannot be read: {why}")
    # Without its form there is nothing to compare.
    wrong = form(said) or list(ALL[sys.argv[1]](said))
    for one in wrong:
        print(one)
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
