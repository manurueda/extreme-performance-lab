#!/usr/bin/env python3
"""The tables of a README of results, from what cc-report answered: one for real programs and one for what was simulated.

    table.py FOLDER

FOLDER has the EXP-*.md of measure.sh. It copies words and numbers and works nothing out, so that no table says more than
cc-report did.
"""

import pathlib
import re
import sys

HEAD = """| Experiment | Arm | Accepted | Median, 95% interval | Times better than the first arm | Verdict |
|---|---|---:|---|---|---|"""
kinds = {"real": [], "simulated": []}
for file in sorted(pathlib.Path(sys.argv[1]).glob("EXP-*.md")):
    text = file.read_text().replace("\\", "")
    simulated = "[SIMULATED]" in text.splitlines()[0]
    title = re.search(r"^## .*?EXP-\w+: (.*)$", text, re.M)[1]
    table = re.search(r"^### (?:\[SIMULATED\] )?Arms, by (\S+)\n\n(.*?)\n\n", text, re.M | re.S)
    # Each candidate has a section with its verdict: the name of the arm, then which tasks, and the answer.
    verdicts = {}
    answers = r"^### (?:\[SIMULATED\] )?(.+?)(?:, in the tasks [^:]*)?: (adopt|reject|not enough to tell)$\n(.*?)(?=^### |\Z)"
    for name, answer, reasons in re.findall(answers, text, re.M | re.S):
        better = re.search(r"` is (\S+) \(from (\S+) to (\S+), at (\S+)\) as good", reasons)
        verdicts[name] = (f"{better[1]} [{better[2]} to {better[3]}], at {better[4]}" if better else "unknown", answer)
    first = f"[{file.stem}]({file.name}) {title}, `{table[1]}`"
    for row in table[2].splitlines()[2:]:
        name, _, accepted, _, _, median, *_ = (cell.strip() for cell in row.strip("|").split(" | "))
        better, answer = verdicts.get(name, ("", "the baseline"))
        if accepted.startswith("0 of 0"):
            left_out = row.rsplit(" | ", 1)[-1].strip(" |")
            better, answer = "", "it did not run" if left_out == "0" else f"none can be compared: {left_out} left out"
        kinds["simulated" if simulated else "real"].append(f"| {first} | {name} | {accepted} | {median} | {better} | {answer} |")
        first = ""
for kind, rows in kinds.items():
    print(f"<!-- {kind} -->\n{HEAD}")
    print("\n".join(rows), end="\n\n")
