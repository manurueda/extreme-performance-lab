#!/usr/bin/env python3
"""Whether what the README of cc-past says about its numbers is so, in each session of this home."""
import json
import subprocess
import sys
from datetime import datetime


def ask(*words):
    return [json.loads(line) for line in subprocess.run(["cc-past", *words, "--json"], stdout=subprocess.PIPE,
                                                        stderr=subprocess.DEVNULL, check=True).stdout.splitlines()]


def ms(one):
    began, ended = (datetime.fromisoformat(one[name].replace("Z", "+00:00")) for name in ("started", "ended"))
    return round((ended - began).total_seconds() * 1000)


bad = 0
for one in ask("list"):
    whole = ask("show", one["session"])[0]
    if one["elapsed_ms"] is None:
        times = ("elapsed_ms", "working_ms", "waiting_ms", "rounds")
        print(f"{one['session'][:8]} has no time: {[one[name] for name in times]}, at once {whole['at_once']}, "
              f"agents {[(agent['agent'], agent['working_ms'], agent['path_ms']) for agent in whole['by_agent']]}")
        continue
    asked = {
        "show says the same as list": all(whole[name] == value for name, value in one.items()),
        "elapsed_ms is ended - started": one["elapsed_ms"] == ms(one),
        "waiting_ms is the rest": one["waiting_ms"] == one["elapsed_ms"] - one["working_ms"],
        "at_once adds up to elapsed_ms": sum(whole["at_once"]["ms"].values()) == one["elapsed_ms"],
        "path adds up to working_ms": sum(piece["ms"] for piece in whole["path"]) == one["working_ms"],
        "path_ms of the agents too": sum(agent["path_ms"] for agent in whole["by_agent"]) == one["working_ms"],
        "requests of the agents": sum(agent["requests"] for agent in whole["by_agent"]) == one["requests"],
        "tokens of the agents": all(sum(agent["tokens"][name] for agent in whole["by_agent"]) == number
                                    for name, number in one["tokens"].items()),
        "requests of the rounds": sum(piece["requests"] for piece in whole["by_round"]) == one["requests"],
        "rounds": len(whole["by_round"]) == one["rounds"],
        "agents without the main one": len(whole["by_agent"]) - 1 == one["agents"],
    }
    for what, good in asked.items():
        if not good:
            bad += 1
            print(f"NOT SO in {one['session'][:8]}: {what}")
print(f"{bad} are not so")
sys.exit(0)
