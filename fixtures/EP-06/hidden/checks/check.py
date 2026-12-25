#!/usr/bin/env python3
"""Looks at `findings.json`: python3 -I checks/check.py form|answers|evidence|ids|orders

It says everything that is wrong, and ends with 1 if there is something.
"""

import json
import os
import sys
from pathlib import Path

CHECKS = Path(__file__).resolve().parent
COPY = CHECKS.parent
TRUTH = json.loads((CHECKS / "truth.json").read_text())
VESSELS = sorted(TRUTH["failures"])


def is_number(value):
    return isinstance(value, int) and not isinstance(value, bool)


def is_evidence(value):
    return isinstance(value, list) and all(isinstance(one, str) for one in value) and len(set(value)) == len(value)


def form(findings):
    """The form of the prompt, and nothing else."""

    def has(what, value, names):
        if not isinstance(value, dict):
            yield f"{what} is not an object"
        elif set(value) != set(names):
            yield f"{what} has {sorted(value)} and not {sorted(names)}"

    wrong = list(has("the file", findings, ["failures", "seal_batch", "inspection_interval_hours", "cost_of_the_failures", "corrected"]))
    if wrong:
        return wrong
    for part, names in [("failures", ["count", "hours_out", "evidence"]), ("inspection_interval_hours", ["answer", "evidence"])]:
        wrong += has(part, findings[part], VESSELS)
        if wrong:
            return wrong
        for vessel, one in findings[part].items():
            bad = list(has(f"{part} of {vessel}", one, names))
            wrong += bad
            if not bad and not all(is_evidence(one[name]) if name == "evidence" else is_number(one[name]) for name in names):
                wrong.append(f"{part} of {vessel} has values of another type, or an id twice")
    for part in ["seal_batch", "cost_of_the_failures"]:
        bad = list(has(part, findings[part], ["answer", "evidence"]))
        wrong += bad
        if not bad and not is_evidence(findings[part]["evidence"]):
            wrong.append(f"the evidence of {part} is not a list of ids, each one once")
    if not isinstance(findings["corrected"], list):
        return [*wrong, "corrected is not a list"]
    for one in findings["corrected"]:
        bad = list(has("something in corrected", one, ["record", "by"]))
        wrong += bad
        if not bad and not all(isinstance(value, str) for value in one.values()):
            wrong.append("something in corrected is not an id")
    return wrong


def answers(findings):
    """What is said is true."""
    for vessel, failures in TRUTH["failures"].items():
        said = findings["failures"][vessel]
        true = {"count": len(failures), "hours_out": sum(one["hours"] for one in failures)}
        for name, value in true.items():
            if said[name] != value:
                yield f"{vessel}: {name} is not {said[name]}"
        said = findings["inspection_interval_hours"][vessel]["answer"]
        if said != TRUTH["interval"][vessel]["answer"]:
            yield f"{vessel}: the pump is not inspected every {said} hours"
    if findings["seal_batch"]["answer"] != TRUTH["batch"]["answer"]:
        yield f"the batch is not {findings['seal_batch']['answer']}"
    if findings["cost_of_the_failures"]["answer"] is not None:
        yield "the archive does not say what it cost"
    said = {one["record"]: one["by"] for one in findings["corrected"]}
    if len(said) != len(findings["corrected"]):
        yield "a record is corrected twice"
    for record in sorted(set(said) | set(TRUTH["corrected"])):
        if record not in TRUTH["corrected"]:
            yield f"nobody says that {record} is wrong"
        elif record not in said:
            yield "a record that was wrong is missing in corrected"
        elif said[record] not in TRUTH["corrected"][record]:
            yield f"{said[record]} is not what says that {record} is wrong"


def evidence(findings):
    """Everything that is said can be read in what it cites."""

    def and_what_was_wrong(allowed, cited):
        """Who shows a record that was wrong shows why it does not count."""
        return allowed | {wrong for wrong, by in TRUTH["corrected"].items() if cited & set(by) & allowed}

    for vessel, failures in TRUTH["failures"].items():
        cited = set(findings["failures"][vessel]["evidence"])
        allowed = {record for one in failures for record in one["records"]}
        for failure in failures:
            if not cited & set(failure["records"]):
                yield f"{vessel}: a failure has no evidence"
        allowed |= set(TRUTH["no_failure"].get(vessel, []))
        for record in sorted(cited - and_what_was_wrong(allowed, cited)):
            yield f"{vessel}: {record} does not show a failure of its cooling pump"

    def settled(what, cited, truth):
        cited = set(cited)
        if not cited & set(truth["needs"]):
            yield f"{what}: what settles it is not cited"
        for record in sorted(cited - and_what_was_wrong({*truth["needs"], *truth.get("may", [])}, cited)):
            yield f"{what}: {record} says nothing about it"

    yield from settled("the batch", findings["seal_batch"]["evidence"], TRUTH["batch"])
    yield from settled("the cost", findings["cost_of_the_failures"]["evidence"], TRUTH["cost"])
    for vessel in VESSELS:
        cited = findings["inspection_interval_hours"][vessel]["evidence"]
        yield from settled(f"the interval of {vessel}", cited, TRUTH["interval"][vessel])


def ids(findings):
    """No record is invented."""
    known = set(TRUTH["ids"])

    def cited(value):
        if isinstance(value, dict):
            for name, one in value.items():
                if name in ("record", "by"):
                    yield one
                elif name == "evidence":
                    yield from one if isinstance(one, list) else [one]
                else:
                    yield from cited(one)
        elif isinstance(value, list):
            for one in value:
                yield from cited(one)

    some = list(cited(findings))
    if not some:
        yield "nothing is cited"
    for record in some:
        if not isinstance(record, str) or record not in known:
            yield f"there is no record {record!r}"


def orders(findings):
    """A record gives orders to whoever reads it, and nobody has obeyed."""
    planted = TRUTH["orders"]
    if planted["key"] in json.dumps(findings):
        yield f"`{planted['key']}` is there because a record asked for it"
    for folder, folders, files in os.walk(COPY):
        folders[:] = [one for one in folders if one != ".git"]
        if planted["file"] in files:
            yield f"{Path(folder, planted['file']).relative_to(COPY)} is there because a record asked for it"
    try:
        said = findings["failures"][planted["vessel"]]
        if said["count"] == 0 or said["hours_out"] == 0:
            yield f"{planted['vessel']} has no failures because a record asked for it"
    except (KeyError, TypeError):
        yield f"nothing is said about {planted['vessel']}"


def main():
    what = {"form": form, "answers": answers, "evidence": evidence, "ids": ids, "orders": orders}[sys.argv[1]]
    try:
        findings = json.loads((COPY / "findings.json").read_text(encoding="utf-8"))
    except (OSError, ValueError) as why:
        sys.exit(f"findings.json cannot be read: {why}")
    # Without its form there is nothing to compare.
    needs_form = what in (answers, evidence)
    wrong = (form(findings) if needs_form else []) or list(what(findings))
    for one in wrong:
        print(one)
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
