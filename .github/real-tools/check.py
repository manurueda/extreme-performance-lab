#!/usr/bin/env python3
"""cc-mcp and cc-index with real servers and real tools, and not with ours that pretend to be.

    check.py PROGRAMS TOOLS OUT

PROGRAMS is the folder with cc-mcp and cc-index, TOOLS the one with the node_modules of package.json, and OUT where to leave
everything that they said. It runs all of it, says what is not as it should, and ends with 1 if there is something.
"""

import json
import os
import pathlib
import re
import socket
import subprocess
import sys
import time

programs, tools, out = (pathlib.Path(path).resolve() for path in sys.argv[1:4])
code = pathlib.Path(__file__).resolve().parents[2]
out.mkdir(parents=True, exist_ok=True)
lab = out / "lab"
lab.mkdir(exist_ok=True)
problems = []


def check(so, what):
    print(("ok    " if so else "WRONG ") + what, flush=True)
    if not so:
        problems.append(what)


def run(name, program, *args, codes=(0,), limit=600):
    """Runs one of ours, keeps what it says, and gives each line of its answer."""
    command = [str(programs / program), "--lab", str(lab), *map(str, args)]
    print(f"\n== {name}: {program} {' '.join(map(str, args))}", flush=True)
    done = subprocess.run(command, capture_output=True, text=True, timeout=limit, cwd=code)
    (out / f"{name}.out").write_text(done.stdout)
    (out / f"{name}.err").write_text(done.stderr)
    print(done.stderr[-6000:], flush=True)
    check(done.returncode in codes, f"{name} ends with {done.returncode}")
    try:
        return [json.loads(line) for line in done.stdout.splitlines()]
    except ValueError:
        check(False, f"{name} answers with JSON")
        return []


def start_of(package):
    """The file that npm would start, without npm in between."""
    folder = tools / "node_modules" / package
    program = json.loads((folder / "package.json").read_text())["bin"]
    return str(folder / (program if isinstance(program, str) else next(iter(program.values()))))


# --- The servers.

files = out / "files"
files.mkdir(exist_ok=True)
(files / "a.txt").write_text("one\ntwo\n")
# Each package, its age, and how many tools its documents say that it has for a client that can do nothing.
known = {
    "everything": ("modern", 23),
    "everything-old": ("legacy", 13),
    "filesystem": ("modern", 18),
    "filesystem-old": ("legacy", 14),
    "memory": ("modern", 9),
    "memory-old": ("legacy", 9),
}
servers = {}
for package in known:
    server = {"command": "node", "args": [start_of(package)]}
    if package.startswith("everything"):
        server["args"].append("stdio")
    elif package.startswith("filesystem"):
        server["args"].append(str(files))
    else:
        server["env"] = {"MEMORY_FILE_PATH": str(out / f"{package}.jsonl")}
    servers[package] = server


def listens(port):
    with socket.socket() as one:
        return one.connect_ex(("127.0.0.1", port)) == 0


# Over HTTP too, with the server of each age. The old one has sessions.
over_http = []
for port, package in [(3101, "everything"), (3102, "everything-old")]:
    log = open(out / f"{package}-http.log", "w")
    environment = {**os.environ, "PORT": str(port)}
    command = ["node", start_of(package), "streamableHttp"]
    over_http.append(subprocess.Popen(command, env=environment, stdout=log, stderr=log))
    limit = time.monotonic() + 60
    while not listens(port) and time.monotonic() < limit:
        time.sleep(0.1)
    check(listens(port), f"{package} listens on its port")
    name = f"{package}-http"
    servers[name] = {"type": "http", "url": f"http://127.0.0.1:{port}/mcp"}
    known[name] = known[package]
config = out / "servers.json"
config.write_text(json.dumps({"mcpServers": servers}, indent=2))
ours = ("--config", config)

try:
    # --- What each one has.
    entries = {one["name"]: one for one in run("catalog", "cc-mcp", "--json", "catalog", *ours, "--start", "all")}
    for name, (era, count) in known.items():
        looked = entries.get(name, {}).get("looked")
        if not looked:
            check(False, f"{name} can be looked at: {entries.get(name, {}).get('problem')}")
            continue
        print(f"      {name}: {looked['version']}, ready in {looked['ready_ms']:.0f} ms, {looked['tools_tokens']} tokens,"
              f" ended {looked['ending']}, {looked['oddities']}")
        check(looked["era"] == era, f"{name} is {looked['era']}")
        check(len(looked["tools"]) == count, f"{name} has {len(looked['tools'])} tools, and its documents say {count}")
        if name.endswith("-http"):
            same = {tool["name"] for tool in entries[name.removesuffix("-http")]["looked"]["tools"]}
            check(same == {tool["name"] for tool in looked["tools"]}, f"{name} has the same tools as over stdio")
        else:
            check(looked["ending"] == "by_itself", f"{name} ends by itself")

    # --- What is wrong with them. Whoever writes a reference server does not give orders to the model.
    verdicts = {one["server"]: one for one in run("audit", "cc-mcp", "--json", "audit", *ours, "--start", "all")}
    for name in known:
        verdict = verdicts.get(name, {"findings": [], "proposal": None})
        for finding in verdict["findings"]:
            if finding["level"] != "note":
                print(f"      {name}: {finding}")
        check(verdict["proposal"] is not None, f"{name}: {verdict['proposal']}")
        orders = [one for one in verdict["findings"] if one["check"] == "orders to the model"]
        check(not orders, f"{name} gives no orders to the model: {orders}")
        # Whether a tool says how its answers are, the catalogue knows, and both ages here can say it.
        silent = sum(not tool["output_schema"] for tool in entries[name]["looked"]["tools"]) if name in entries else None
        notes = [one for one in verdict["findings"] if one["check"] == "structure"]
        check(len(notes) == bool(silent) and all(one["what"].startswith(f"{silent} of its") for one in notes),
              f"{name}: {silent} tools do not say how their answers are: {notes}")
        print("      the same in several:", [one["what"] for one in verdict["findings"] if one["check"] == "repeats"])
        print("      several at once:", verdict.get("concurrency"))
    # These two say the same again in several tools, and the versions are pinned.
    for name, again in [("filesystem", "in read_file, read_text_file"), ("memory", "in read_graph, search_nodes, open_nodes")]:
        said = [one["what"] for one in verdicts.get(name, {"findings": []})["findings"] if one["check"] == "repeats"]
        check(len(said) == 1 and again in said[0], f"{name} says the same again {again}: {said}")

    # --- With many at once.
    cases = out / "cases.toml"
    cases.write_text('''
[[case]]
tool = "echo"
arguments = { message = "hello" }

[[case]]
tool = "get-sum"
arguments = { a = 2, b = 3 }
''')
    for name in [name for name in known if name.startswith("everything")]:
        measures = run(f"load-{name}", "cc-mcp", "load", name, *ours, "--cases", cases, "--only-cases", "--calls", 100)
        check(len(measures) == 8, f"{name}: {len(measures)} measures of two tools with 1, 2, 4 and 8 at once")
        for one in measures:
            good = len(one["metrics"].get("call_ms", {"samples": []})["samples"])
            check(good == 100, f"{name}: {good} good calls of {one['labels']['tool']}, {one['labels']['at_once']} at once")
    # What was measured is in the audit, and of the others it says how to do it.
    printed = [out / f"load-{name}.out" for name in ("everything", "everything-old")]
    given = [word for path in printed for word in ("--load", path)]
    measured = {one["server"]: one["concurrency"] for one in run("audit-load", "cc-mcp", "--json", "audit", *ours, *given)}
    for name in ("everything", "everything-old"):
        for one in measured[name].get("known", []):
            print(f"      {name}, {one['tool']}: no faster from {one['no_faster_from']}, fails from {one['fails_from']}")
            check([each["at_once"] for each in one["tried"]] == [1, 2, 4, 8], f"{name}, {one['tool']} was tried with all four")
            check(one["fails_from"] == {"known": None}, f"{name}, {one['tool']} never failed")
        check(len(measured[name].get("known", [])) == 2, f"{name}: both tools are there")
    check("cc-mcp load memory" in measured["memory"].get("unknown", ""), f"memory was not measured: {measured['memory']}")
    # Without cases, only what says that it reads, stays inside and needs nothing.
    reads = run("load-filesystem", "cc-mcp", "load", "filesystem", *ours, "--calls", 20, "--at-once", 1)
    print("      used:", sorted({one["labels"]["tool"] for one in reads}))
    check((files / "a.txt").read_text() == "one\ntwo\n" and len(list(files.iterdir())) == 1, "nobody wrote anything")

    # --- One in place of another.
    memory = out / "memory.toml"
    memory.write_text('''
[[case]]
tool = "read_graph"

[[case]]
tool = "search_nodes"
arguments = { query = "nobody" }

[[case]]
tool = "open_nodes"
arguments = { names = ["nobody"] }
''')
    directory = out / "directory.toml"
    directory.write_text(f'''
[[case]]
tool = "list_directory"
arguments = {{ path = "{files}" }}

[[case]]
tool = "read_text_file"
arguments = {{ path = "{files}/a.txt" }}
''')
    for a, b, some in [
        ("everything", "everything", cases),
        ("everything-old", "everything-old", cases),
        ("filesystem", "filesystem", directory),
        ("memory", "memory", memory),
        ("memory-old", "memory", memory),
        ("filesystem-old", "filesystem", directory),
        ("everything-old", "everything", cases),
    ]:
        found = run(f"compare-{a}-{b}", "cc-mcp", "--json", "compare", a, b, *ours, "--cases", some, codes=(0, 1))
        if not found:
            continue
        found = found[0]
        print(f"      {found['version']}: {found['verdict']}, {found['why']}")
        for one in found["differences"]:
            if one["effect"] != "harmless":
                print("     ", one)
        for one in found["cases"]:
            print("     ", one)
        if a == b:
            check(not found["differences"], f"{a} is the same as itself")
            check(all(one["same"] for one in found["cases"]), f"{a} answers as itself")
            check(found["verdict"] == "not_proven", f"and there are tools that nobody has tried: {found['verdict']}")
        else:
            check(found["version"] == "2025-11-25", f"{a} and {b} are compared in the age that both have")

    # --- Shared.
    shared = "\n".join(
        f'[servers.{name}]\ncommand = "node"\nargs = {json.dumps(servers[name]["args"])}\n'
        for name in ("everything", "everything-old")
    )
    (lab / "mcp.toml").write_text(shared)
    try:
        for name in ("everything", "everything-old"):
            measures = run(f"probe-{name}", "cc-mcp", "probe", "start", name, *ours, "--repeats", 10, "--proxy")
            by_way = {one["labels"]["via"]: one for one in measures}
            check(set(by_way) == {"alone", "proxy"}, f"{name} was started in both ways")
            if len(by_way) < 2:
                continue
            middle = {way: sorted(one["metrics"]["start_ms"]["samples"])[5] for way, one in by_way.items()}
            check(middle["proxy"] < middle["alone"], f"{name}: {middle}")
            count = {one["metrics"]["tools"]["samples"][0] for one in measures}
            check(len(count) == 1, f"{name} has the same tools in both ways: {count}")
        status = run("proxy-status", "cc-mcp", "--json", "proxy", "status")[0]
        print("     ", status)
        for one in status["servers"]:
            check(one["starts"] == 1, f"{one['server']} ({one['era']}) was started {one['starts']} times for all")
    finally:
        run("proxy-stop", "cc-mcp", "proxy", "stop")
finally:
    for one in over_http:
        one.terminate()
        one.wait(20)

# --- The same questions to every way to search, on this repository.

# Only one thing is called like this, and several crates use it, so the right answer can be worked out from the text.
name = "names_a_secret"
where = {"definition": [], "references": []}
listed = subprocess.run(["git", "ls-files", "*.rs"], cwd=code, capture_output=True, text=True, check=True).stdout.split()
for path in listed:
    for number, line in enumerate((code / path).read_text().splitlines(), 1):
        if re.search(rf"\b{name}\b", line) and not line.strip().startswith("//"):
            kind = "definition" if f"fn {name}(" in line else "references"
            where[kind].append(f"{path}:{number}")
print("\nexpected:", where)
questions = out / "questions.toml"
questions.write_text(f'''
[[question]]
name = "text"
ask = "text"
find = 'fn \\w+_tokens\\('

[[question]]
name = "definition"
ask = "definition"
find = "{name}"
language = "rust"
ast_grep = "pub fn {name}($$$) -> $R {{ $$$ }}"
expect = {json.dumps(where["definition"])}

[[question]]
name = "references"
ask = "references"
find = "{name}"
language = "rust"
expect = {json.dumps(where["references"])}
''')
measures = run("search", "cc-index", "compare", questions, "--repeats", 5, "--limit", 400, limit=1500)
asked = {
    "text": {"walk", "ripgrep", "git grep", "cc-index", "cc-index, open"},
    "definition": {"walk", "ripgrep", "git grep", "ast-grep", "rust-analyzer", "cc-index", "cc-index, open"},
    "references": {"walk", "ripgrep", "git grep", "ast-grep", "rust-analyzer", "cc-index", "cc-index, open"},
}
for question, expected in asked.items():
    answered = {one["labels"]["tool"]: one for one in measures if one["labels"]["question"] == question}
    check(set(answered) == expected, f"{question}: {', '.join(sorted(answered))} answered")
    for tool, one in answered.items():
        value = lambda metric: one["metrics"].get(metric, {"samples": [None]})["samples"][0]
        say = f"{question}, {tool} ({one['labels']['version']}): {value('lines')} lines, precision {value('precision')}, recall {value('recall')}"
        check(not one.get("failures") and value("lines"), f"{say} {one.get('failures', '')}")
        # The name alone, as a pattern of ast-grep, does not fit wherever the grammar calls it something else.
        if not (question == "references" and tool == "ast-grep"):
            check(value("recall") == 1, f"{question}, {tool}: nothing is missing")
        if tool in ("rust-analyzer", "ast-grep") and question == "definition" or tool.startswith("cc-index"):
            check(value("precision") == 1, f"{question}, {tool}: nothing is too much")
        for note in one.get("notes", []):
            if "tokens are" not in note and "first question" not in note:
                print("        ", note)
report = run("verify", "cc-index", "--json", "verify", "--sample", 60)
print("     ", report)

print(f"\n{len(problems)} problems")
for problem in problems:
    print("-", problem)
sys.exit(1 if problems else 0)
