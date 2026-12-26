"""The lab around it: the documents of the new program, and that all that there was before is as it was.

This looks at the repository where the exam is, and starts `cc-report`, one of the programs that there were.
"""

import json
import os
import pathlib
import sys

from asking import PATIENCE, Answer, Wrong, end, start
from checks import ARCHITECTURE, PETITION, check
from check_ways import COMMANDS

ROOT = pathlib.Path(__file__).resolve().parent.parent
# The programs that there were before this one.
BEFORE = (
    "cc-audit cc-bench cc-cache cc-disk cc-host cc-index cc-lab cc-mcp cc-net cc-profiler cc-prompt cc-remote cc-report "
    "cc-resources cc-sim cc-term"
).split()


@check(PETITION, "Se porta como los demás programas del laboratorio (`docs/architecture.md`): salida, errores, códigos al acabar y documentos.")
def its_documents(ask):
    own = ROOT / "crates" / "cc-past" / "README.md"
    if not ask.true("a README in crates/cc-past, as every program has", own.is_file(), "none"):
        return
    text = own.read_text(encoding="utf-8")
    ask.same("the commands that its README names", list(COMMANDS), [name for name in COMMANDS if f"cc-past {name}" in text])
    for name in ("README.md", "docs/architecture.md", "CHANGELOG.md"):
        ask.true(f"cc-past in {name}", "cc-past" in (ROOT / name).read_text(encoding="utf-8"), "nothing about it")
    ask.true("cc-past among the programs of a release", "cc-past" in programs(ask), "the others alone")
    # What a document shows, the program understands. The lab asks that of all its programs, in its own way.
    sys.path.insert(0, str(ROOT / "scripts"))
    import check_commands

    shown = [one for one in check_commands.shown({"cc-past"}) if not one[0].startswith("exam/")]
    ask.true("commands of cc-past in the documents", shown, "none")
    ask.good("--help", prices=False)
    for where, words, spoken in shown:
        problem = check_commands.ask(words, spoken, ask.place.here)
        ask.true(f"that it understands `{' '.join(words)}` of {where}", not problem, problem)


@check(PETITION, "Quiero un programa nuevo del laboratorio")
def the_others_are_there(ask):
    there = programs(ask)
    ask.same("the programs of before that a release has no more", [], [name for name in BEFORE if name not in there])
    base = run(ask, "git", "merge-base", "origin/main", "HEAD").out.strip()
    # What was measured, and what was written before measuring, is as it was. Something new next to it is no change.
    places = ["experiments", "suites", "fixtures", "results", "pieces", "deploy"]
    gone = run(ask, "git", "diff", "--name-only", "--diff-filter=MDRT", base, "--", *places).out.split()
    ask.same("the experiments, tasks and results that changed", [], gone)
    # The links and the metrics of all the documents, as the lab itself looks at them.
    answer = run(ask, sys.executable, "scripts/check_docs.py", codes=(0, 1))
    ask.true("documents without anything wrong", answer.code == 0, (answer.out + answer.err)[-300:])


@check(ARCHITECTURE, "**It ends with** 0 if it did what it was asked, 1 if it did and the answer is no")
def another_program_answers_the_same(ask):
    """The invented runs of `cc-report demo`, whose numbers are in the documents since the first version."""
    lab = ask.place.fresh("lab")
    (lab / "lab.toml").write_text("")
    env = {**os.environ, "HOME": str(ask.place.home), "CC_LAB_HOME": str(lab)}
    report(ask, env, "demo")
    found = json.loads(report(ask, env, "experiment", "EXP-DEMO", "--json").out)
    # The README says 12 minutes in place of 31, that it is not enough to tell, and that there were ten runs of each.
    ask.same("the invented runs of the experiment", 20, len(found["results"]))
    # The median of each arm, and of how many runs: one of the baseline did not end in time.
    medians = {arm["name"]: arm["medians"]["tvc_ms"] for arm in found["arms"]}
    ask.same("the medians of the demo", {"baseline": [1_860_000.0, 9], "candidate": [760_000.0, 10]}, medians)
    ask.same("the answer of the demo", "not_enough", found["against"][0]["verdict"]["answer"])
    ended = json.loads(report(ask, env, "run", "demo-breakdown", "--json").out)["ended"]
    # 71.2 + 29.4 + 18.2 + 12.1 + 6.4 + 3.1 + 1.9 + 0.5 = 142.8 s
    ask.same("the time of the invented run", 142_800, round(ended["values"]["tvc_ms"]))
    said = report(ask, env, "run", "demo-breakdown").out
    ask.true("2m 23s in what it says for people", "2m 23s" in said, said)
    answer = report(ask, env, "run", "demo-nobody", codes=(2,))
    ask.true("the reason on standard error, and nothing on the other one", answer.err.strip() and not answer.out, answer.out)


def programs(ask):
    """The programs that a release has, as the lab itself says it."""
    return run(ask, sys.executable, "scripts/package.py", "--list").out.split()


def report(ask, env, *words, codes=(0,)):
    return run(ask, "cc-report", *words, env=env, folder=ask.place.here, codes=codes)


def run(ask, *words, env=None, folder=ROOT, codes=(0,)):
    """Another command, that is not `cc-past`. It may ask Cargo for something, so it has more time."""
    try:
        answer = Answer(words, *end(start(words, folder, env or os.environ), 4 * PATIENCE))
    except FileNotFoundError:
        raise Wrong(f"there is no {words[0]} in the PATH") from None
    if answer.code not in codes:
        raise Wrong(f"`{' '.join(map(str, words))}`: expected that it ends with {codes[0]}, but {answer.how}")
    return answer
