#!/usr/bin/env python3
"""Looks for any word that cc-past lets out and should not: limits_private.py PROGRAM FOLDER.

It is not part of what is delivered. All is made up. In each field, in each key and in each name of a file it puts a word that
is nowhere else, starts every command with and without names, and looks for that word or for a piece of it.
"""

import concurrent.futures
import copy
import json
import os
import random
import shutil
import socket
import subprocess
import sys

PROGRAM, FOLDER = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
SAID = "zq7zq7zq7zq7"
ID, OTHER, AGENT = "5f3c2a1b-0000-4000-8000-0000000000e1", "6a3c2a1b-0000-4000-8000-0000000000e2", "a1b2c3"
# No vowels, and none of the letters of a number in hexadecimal: it is in no word of the program.
LETTERS = "ghjklmnpqrstvwxyz"
RANDOM = random.Random(7)
PRICES = "[claude-opus-5-6]\ninput = 4.0\noutput = 20.0\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n"


def mark():
    return "".join(RANDOM.choice(LETTERS) for _ in range(14))


def pieces(word):
    return {word[at : at + 5] for at in range(len(word) - 4)}


def at(seconds):
    return f"2026-12-01T10:{seconds // 60:02}:{seconds % 60:02}.500Z"


def usage():
    return {
        "input_tokens": 12, "output_tokens": 340, "cache_read_input_tokens": 18000, "cache_creation_input_tokens": 900,
        "cache_creation": {"ephemeral_5m_input_tokens": 400, "ephemeral_1h_input_tokens": 500},
        "service_tier": SAID, "inference_geo": SAID, "speed": SAID, "server_tool_use": {"web_search_requests": 0}, "iterations": [SAID],
    }


def line(kind, second, session, more, agent=None):
    every = {
        "type": kind, "uuid": SAID, "parentUuid": SAID, "timestamp": at(second), "sessionId": session, "cwd": f"/srv/{SAID}/shop",
        "isSidechain": agent is not None, "userType": SAID, "entrypoint": SAID, "version": SAID, "gitBranch": SAID, "slug": SAID,
    }
    if agent:
        every["agentId"] = agent
    return {**every, **more}


def answer(second, session, id, blocks, agent=None, model="claude-opus-5-6"):
    message = {
        "id": id, "type": "message", "role": "assistant", "model": model, "content": blocks, "stop_reason": "tool_use",
        "stop_sequence": SAID, "container": {"id": SAID}, "usage": usage(),
    }
    return line("assistant", second, session, {"effort": "medium", "requestId": SAID, "message": message}, agent)


def person(second, session, content, more, agent=None):
    return line("user", second, session, {"message": {"role": "user", "content": content}, **more}, agent)


def template(session):
    """The lines of the main agent, those of another one, and what is beside it: every field that we know."""
    call = lambda id, name: {"type": "tool_use", "id": id, "name": name, "input": {"command": SAID, "description": SAID, SAID: SAID}}
    result = lambda id, content: {"type": "tool_result", "tool_use_id": id, "is_error": False, "content": content}
    main = [
        {"type": "summary", "summary": SAID, "leafUuid": SAID},
        {"type": "custom-title", "customTitle": SAID, "sessionId": session},
        {"type": "ai-title", "aiTitle": SAID, "sessionId": session},
        {"type": "last-prompt", "lastPrompt": SAID, "sessionId": session},
        {"type": "mode", "mode": SAID, "sessionId": session},
        {"type": "queue-operation", "operation": "enqueue", "timestamp": at(0), "sessionId": session, "content": SAID},
        {
            "type": "file-history-snapshot", "messageId": SAID, "isSnapshotUpdate": False,
            "snapshot": {"messageId": SAID, "timestamp": at(0), "trackedFileBackups": {f"/srv/{SAID}/a.rs": {"backupFileName": SAID, "version": 1}}},
        },
        person(1, session, SAID, {"promptSource": "typed", "promptId": SAID, "permissionMode": SAID, "todos": [SAID], "imagePasteIds": [1]}),
        line("attachment", 1, session, {"attachment": {"type": SAID, "content": SAID, "displayPath": SAID}}),
        line("system", 1, session, {"subtype": SAID, "content": SAID, "level": SAID, "hookInfos": [{"command": SAID}], "stopReason": SAID, "toolUseID": SAID}),
        answer(5, session, "msg_01", [{"type": "thinking", "thinking": SAID, "signature": SAID}]),
        answer(6, session, "msg_01", [{"type": "text", "text": SAID, "citations": [{"url": SAID}]}]),
        answer(7, session, "msg_01", [call("toolu_01", "Agent"), call("toolu_02", "Bash")]),
        person(9, session, [result("toolu_02", SAID)], {"toolUseResult": {"stdout": SAID, "stderr": SAID, "filePath": SAID}, "sourceToolAssistantUUID": SAID}),
        person(30, session, [result("toolu_01", [{"type": "text", "text": SAID}])], {"toolUseResult": {"status": SAID, "agentId": AGENT, "content": [{"text": SAID}]}}),
        answer(33, session, "msg_02", [{"type": "text", "text": SAID}]),
        person(40, session, f"<task-notification>{SAID}", {"promptSource": "system", "origin": {"kind": "task-notification", "taskId": SAID}}),
        answer(41, session, "msg_03", [{"type": "text", "text": SAID}]),
        person(50, session, f"<teammate-message>{SAID}", {"isMeta": True, "origin": {"kind": "peer", "from": SAID, "name": SAID}}),
        answer(52, session, "msg_04", [call("toolu_03", "Read")]),
        person(53, session, SAID, {"isCompactSummary": True, "isVisibleInTranscriptOnly": True}),
        person(54, session, f"<command-name>{SAID}</command-name>", {}),
        person(55, session, [{"type": "text", "text": "[Request interrupted by user for tool use]"}], {}),
        person(60, session, [{"type": "image", "source": {"type": "base64", "media_type": SAID, "data": SAID}}, {"type": "text", "text": SAID}], {"promptSource": "typed"}),
        answer(61, session, "msg_05", [{"type": "text", "text": SAID}], model="<synthetic>"),
        answer(70, session, "msg_06", [{"type": "text", "text": SAID}]),
    ]
    agent = [
        person(8, session, SAID, {}, AGENT),
        answer(12, session, "msg_11", [call("toolu_11", "Grep")], AGENT),
        person(13, session, [{**result("toolu_11", SAID), "is_error": True}], {"toolUseResult": SAID}, AGENT),
        person(14, session, SAID, {"isMeta": True, "origin": {"kind": "coordinator"}}, AGENT),
        answer(29, session, "msg_12", [{"type": "text", "text": SAID}], AGENT),
    ]
    about = {
        "agentType": "general-purpose", "description": "Look for the slow test", "toolUseId": "toolu_01", "spawnDepth": 1,
        "model": "claude-opus-5-6", "effort": "medium", "finished": True, "worktreePath": SAID, "color": SAID, "prompt": SAID,
    }
    return main, agent, about


def leaves(value, path=()):
    if isinstance(value, dict):
        for key, one in value.items():
            yield (*path, key), "key"
            yield from leaves(one, (*path, key))
    elif isinstance(value, list):
        for place, one in enumerate(value):
            yield from leaves(one, (*path, place))
    else:
        yield path, "value"


def change(value, path, kind, word, how):
    """The same with a word somewhere else in it."""
    value = copy.deepcopy(value)
    one = value
    for step in path[:-1]:
        one = one[step]
    last = path[-1]
    if kind == "key":
        one[word] = one.pop(last)
    else:
        old = one[last]
        one[last] = {
            "alone": word,
            "after": f"{old}{word}" if isinstance(old, str) else [word],
            "before": f"{word}/{old}" if isinstance(old, str) else {word: word},
        }[how]
    return value


def write(folder, main, agent, about, session=ID):
    project = f"{folder}/projects/-srv-shop"
    os.makedirs(f"{project}/{session}/subagents", exist_ok=True)
    with open(f"{project}/{session}.jsonl", "w") as file:
        file.writelines(json.dumps(one) + "\n" for one in main)
    with open(f"{project}/{session}/subagents/agent-{AGENT}.jsonl", "w") as file:
        file.writelines(json.dumps(one) + "\n" for one in agent)
    with open(f"{project}/{session}/subagents/agent-{AGENT}.meta.json", "w") as file:
        json.dump(about, file)


HOME = f"{FOLDER}/home"
ENV = {"PATH": "/usr/bin:/bin", "HOME": HOME, "TZ": "Europe/Madrid", "LANG": "C.UTF-8"}


def run(words, env=None, cwd=None, **more):
    try:
        done = subprocess.run([PROGRAM, *words], capture_output=True, env={**ENV, **(env or {})}, cwd=cwd or FOLDER, timeout=20, **more)
    except subprocess.TimeoutExpired:
        return 124, "", "it did not end in 20 s"
    return done.returncode, done.stdout.decode(errors="replace"), done.stderr.decode(errors="replace")


def everything(folder, ids=(ID, OTHER), more=()):
    """What every command says of a folder: which one, without names or with them, and the text."""
    said = []
    for names in ([], ["--no-names"]):
        orders = [["list"], ["show", ids[0]], ["compare", ids[0], ids[-1]], ["list", "--project", "sho", "--since", "2026-12-01"]]
        orders += [["cost", "--by", by] for by in ("day", "project", "model", "agent")]
        for order in orders:
            for form in ([], ["--json"]):
                code, out, err = run([*order, *form, *names, "--from", folder, "--prices", f"{FOLDER}/prices.toml", *more])
                said.append((" ".join([order[0], *order[1:][-1:], *form]), bool(names), code, out + err))
        page = f"{folder}/out"
        os.makedirs(page, exist_ok=True)
        code, out, err = run(["page", ids[0], "--out", f"{page}/page.html", *names, "--from", f"{folder}/projects", "--prices", f"{FOLDER}/prices.toml", *more])
        text = open(f"{page}/page.html").read() if code == 0 else ""
        said.append(("page", bool(names), code, out + err + text + " ".join(os.listdir(page))))
        shutil.rmtree(page)
    return said


def fields():
    """Every field and every key of every line, with a word of its own."""
    good = {ID: template(ID), OTHER: template(OTHER)}
    changes, times = [], {}
    for part, name in ((0, "main"), (1, "agent"), (2, "about")):
        for path, kind in leaves(good[ID][part]):
            # The same field of a line of the same type is the same thing: two times are enough.
            same = (part, kind, good[ID][part][path[0]]["type"] if part < 2 else "", path[1:] if part < 2 else path)
            times[same] = times.get(same, 0) + 1
            if times[same] > 2:
                continue
            for how in ("alone", "after", "before") if kind == "value" else ("alone",):
                changes.append((part, name, path, kind, how))
    print(f"{len(changes)} changes of a field or a key")

    def one(place):
        part, name, path, kind, how = changes[place]
        word = f"{mark()}"
        parts = list(good[ID])
        parts[part] = change(parts[part], path, kind, word, how)
        folder = f"{FOLDER}/fields/{place}"
        write(folder, *parts)
        write(folder, *good[OTHER], session=OTHER)
        where = "/".join("*" if isinstance(step, int) and at else str(step) for at, step in enumerate(path))
        if name != "about":
            where = f"{parts[part][path[0]].get('type', '?')}:" + where.split("/", 1)[-1]
        found = []
        for order, hidden, code, text in everything(folder):
            low = text.lower()
            if "a mistake of ours" in low or code not in (0, 2):
                found.append(("PANIC", hidden, f"{name} {where} {kind} {how}", order, text[-200:]))
            if any(piece in low for piece in pieces(word)):
                found.append(("word", hidden, f"{name} {where} {kind}", order, ""))
            if "zq7" in low:
                found.append(("SAID", hidden, f"{name} {where} {kind} {how}", order, text[max(0, low.find('zq7') - 60):][:140]))
        shutil.rmtree(folder)
        return found

    show(concurrent.futures.ThreadPoolExecutor(8).map(one, range(len(changes))))


def show(found):
    out = {}
    for some in found:
        for what, hidden, where, order, text in some:
            out.setdefault((what, hidden, where), []).append((order, text))
    for (what, hidden, where), orders in sorted(out.items()):
        names = ",".join(sorted({order for order, _ in orders}))
        print(f"  {what:5} {'WITHOUT NAMES' if hidden else 'with names'}: {where}: {names[:110]} {orders[0][1]!r:.200}")
    print(f"  {len(out)} places from where a word gets out")


def files():
    """Names of files and folders, and each one as something else or closed."""
    kinds = ["file", "empty", "folder", "closed", "closed folder", "link", "pipe", "socket"]
    places = {
        "folder of the project": "projects/-srv-{}",
        "strange file": "projects/-srv-shop/{}.txt",
        "strange lines": "projects/-srv-shop/{} x.jsonl",
        "old copy": "projects/-srv-shop/{}.orphaned-1.jsonl",
        "session": "projects/-srv-shop/{}.jsonl",
        "folder of nobody": "projects/-srv-shop/{}",
        "folder of a session": "projects/-srv-shop/{}/subagents",
        "file beside": "projects/{}",
        "file of all": "projects/{}.jsonl",
        "agent": "projects/-srv-shop/" + ID + "/subagents/agent-{}.jsonl",
        "about": "projects/-srv-shop/" + ID + "/subagents/agent-{}.meta.json",
        "strange agent": "projects/-srv-shop/" + ID + "/subagents/{}",
        "folder of agents": "projects/-srv-shop/" + ID + "/subagents/workflows/{}/agent-b1.jsonl",
        "result": "projects/-srv-shop/" + ID + "/tool-results/{}.txt",
        "of a session": "projects/-srv-shop/" + ID + "/{}",
    }
    good = {ID: template(ID), OTHER: template(OTHER)}
    all_of_them = [(name, kind) for name in places for kind in kinds]

    def one(number):
        name, kind = all_of_them[number]
        word, folder = mark(), f"{FOLDER}/files/{number}"
        write(folder, *good[ID])
        write(folder, *good[OTHER], session=OTHER)
        path = f"{folder}/{places[name].format(word)}"
        os.makedirs(os.path.dirname(path), exist_ok=True)
        text = "".join(json.dumps(line) + "\n" for line in good[ID][1])
        if kind in ("file", "closed", "empty"):
            with open(path, "w") as file:
                file.write("" if kind == "empty" else text)
        elif kind.endswith("folder"):
            os.makedirs(path)
            with open(f"{path}/{word}.jsonl", "w") as file:
                file.write(text)
        elif kind == "link":
            os.symlink(f"/etc/{word}", path)
        elif kind == "pipe":
            os.mkfifo(path)
        else:
            old = os.getcwd()
            server = socket.socket(socket.AF_UNIX)
            try:
                # The path of a socket has to be short.
                short = os.open(os.path.dirname(path), os.O_RDONLY)
                server.bind(f"/proc/self/fd/{short}/{os.path.basename(path)}")
                os.close(short)
            except OSError:
                pass
            finally:
                server.close()
                os.chdir(old)
        if kind.startswith("closed"):
            os.chmod(path, 0)
        found = []
        ids = (word, ID) if name in ("session", "folder of a session") and number % 2 else (ID, OTHER)
        for order, hidden, code, said in everything(folder, ids):
            if "a mistake of ours" in said or code not in (0, 2):
                found.append(("PANIC", hidden, f"{name} as {kind}", order, said[-200:]))
            # What was typed may be said.
            low = said.lower() if ids[0] == ID else said.lower().replace(f"`{word}`", "")
            if any(piece in low for piece in pieces(word)):
                place = min(low.find(piece) for piece in pieces(word) if piece in low)
                found.append(("name", hidden, f"{name} as {kind}", order, low[max(0, place - 40):][:110]))
        subprocess.run(["chmod", "-R", "u+rwX", folder])
        shutil.rmtree(folder)
        return found

    print(f"{len(all_of_them)} files with a name of somebody")
    show(concurrent.futures.ThreadPoolExecutor(8).map(one, range(len(all_of_them))))


NASTY = [
    "Read /home/ana/acme-merger/plan.txt now", "Read /Users/ana/x", "Read C:\\Users\\ana\\merger\\plan.txt", "Read /root/merger/plan.txt",
    "Read /var/www/acme/plan.txt", "Read ~/merger/plan.txt", "Read file:///home/ana/merger", "Read /HOME/ana/merger", "Read \\\\server\\ana\\plan",
    "Read /mnt/c/Users/ana/merger", "Read /home/ana", "Read '/home/ana maria/x'", "Mail ana@example.com", "Mail ana%40example.com",
    "Mail ana@localhost", "Use sk-" + "ant-api03-abcdefghijklmnop", "Use sk-ant-abc", "password=hunter2x", "password: hunter2", "pw hunter2",
    "token abcdefgh1234", "Bearer abcdefgh1234", "Authorization: Basic YWJjZGVmZ2g=", "Bearer abcdefghijkl", "https://ana:pass@example.com/x",
    "https://example.com/?key=abcdef123456", "ftp://ana:pass@example.com", "gh" + "p_abcdefghijklmnopqrst1234", "AK" + "IAABCDEFGHIJKLMNOP",
    "glp" + "at-abcdefghijklmnopqrst", "np" + "m_abcdefghijklmnopqrstuvwxyz0123456789", "h" + "f_abcdefghijklmnopqrstuvwxyz", "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIB",
    "call +34 600 123 456", "192.168.1.20", "a\u001b[31mred\u001b[0m b", "a\nb\r\nc\td", "a\u202eb\u2066c", "a\u200bb\ufeffc", "a\u0000b", "\ue000a\ue000b", "a\u2028b",
    "<script>alert(1)</script>", "\"><img src=x onerror=alert(1)>", "&#60;b&#62;", "x" * 5000, "é" * 300, "word " * 1000, "🚀" * 150, "   ", "", "main", "unknown", "0", "-1",
    "sk-" + "ant-api03-" + "a" * 400, "x " * 1995 + "sk-" + "ant-api03-abcdefghijklmnopqrstuvwxyz",
]


def nasty():
    """What gets out of a name with something in it that should not."""
    print("the name of an agent, a tool, a model and a project, as they get out")
    for place, text in enumerate(NASTY):
        main, agent, about = template(ID)
        folder = f"{FOLDER}/nasty/{place}"
        about["description"] = about["agentType"] = about["effort"] = text
        agent[1]["message"]["model"] = agent[1]["message"]["content"][0]["name"] = text
        main[0]["cwd"] = text
        write(folder, main, agent, about)
        write(folder, *template(OTHER), session=OTHER)
        code, out, err = run(["show", ID, "--json", "--from", folder, "--prices", f"{FOLDER}/prices.toml"])
        if code != 0:
            print(f"  {text[:60]!r} ends with {code}: {err[-200:]}")
            continue
        said = json.loads(out)
        one = said["by_agent"][1]
        out = [one["name"], one["type"], [x for x in one["models"] if x != "claude-opus-5-6"], [x["tool"] for x in said["by_tool"] if x["tool"] not in ("Agent", "Bash", "Read")], said["project"]]
        same = [value[0] if isinstance(value, list) and value else value for value in out]
        print(f"  {text[:60]!r:64} -> {same[0]!r:.90}" + ("" if len(set(map(str, same[:4]))) == 1 else f" | {same[1:4]!r:.200}") + f" | project {same[4]!r:.60}")
        for order, hidden, code, all_of_it in everything(folder):
            if code not in (0, 2) or "a mistake of ours" in all_of_it:
                print(f"    PANIC {order} {all_of_it[-200:]}")
            low = all_of_it.lower()
            for bad in ("<script", "<img", "\u001b", "\u202e", "\u2066", "\u0000", "zq7"):
                if bad in low:
                    print(f"    {bad!r} in {order}, {'without' if hidden else 'with'} names")
            if hidden and text.strip() and len(text) > 8 and any(word in low for word in ("merger", "ana", "hunter2", "acme", "example.com") if word in text.lower()):
                print(f"    without names, {order} says something of it")
        shutil.rmtree(folder)


def without_names():
    """Names that somebody chose and that look like one that everybody knows."""
    print("names of somebody that are said with --no-names")
    main, agent, about = template(ID)
    tools = ["AcmeDeploy", "MergerPlan", "Acme", "SecretTool", "mcp__acme__Send", "acmeDeploy", "Acme2", "Bash"]
    models = ["claude-acme-merger", "claude-", "claude-ana@example", "anthropic.claude-acme", "us.anthropic.claude-acme", "acme.anthropic.claude-x", "arn:aws:bedrock:us-east-1:123456789012:x/acme"]
    for turn, tool in enumerate(tools):
        agent.append(answer(30 + turn, ID, f"msg_t{turn}", [{"type": "tool_use", "id": f"toolu_t{turn}", "name": tool, "input": {}}], AGENT))
    for turn, model in enumerate(models):
        agent.append(answer(40 + turn, ID, f"msg_m{turn}", [], AGENT, model=model))
    folder = f"{FOLDER}/names"
    write(folder, main, agent, about)
    own = f"{folder}/projects/-srv-shop"
    ids = ["facade", "ada", "dead-beef", "deadbeef-cafe", "ada-1", "beta-plan", "decade"]
    for name in ids:
        with open(f"{own}/{name}.jsonl", "w") as file:
            file.writelines(json.dumps(one) + "\n" for one in template(name)[0])
        with open(f"{own}/{ID}/subagents/agent-{name}.jsonl", "w") as file:
            file.writelines(json.dumps(one) + "\n" for one in [person(20, ID, SAID, {}, name), answer(22, ID, f"msg_a{name}", [], name)])
        with open(f"{own}/{ID}/subagents/agent-{name}.meta.json", "w") as file:
            json.dump({"agentType": "claude", "description": name, "parentAgentId": "bead"}, file)
    _, out, err = run(["show", ID, "--json", "--no-names", "--from", folder, "--prices", f"{FOLDER}/prices.toml"])
    said = json.loads(out)
    print("  tools ", [one["tool"] for one in said["by_tool"]])
    print("  models", [one["models"] for one in said["by_agent"] if len(one["models"]) > 1], said["no_price"])
    print("  agents", [(one["agent"], one["name"], one["type"], one["parent"]) for one in said["by_agent"]])
    _, out, err = run(["list", "--json", "--no-names", "--from", folder, "--prices", f"{FOLDER}/prices.toml"])
    print("  sessions", [json.loads(one)["session"] for one in out.splitlines()])


def around():
    """What is typed, the variables, the table of prices, the lab, and where it all is."""
    good = f"{FOLDER}/around"
    write(good, *template(ID))
    write(good, *template(OTHER), session=OTHER)
    lab, closed = f"{FOLDER}/lab", f"{FOLDER}/kept"
    os.makedirs(lab)
    os.makedirs(closed)
    word = mark()
    path = f"/home/{word}/secret"
    print("the help and the version, with the variables of somebody")
    env = {"CC_LAB_HOME": path, "CLAUDE_CONFIG_DIR": path, "HOME": path, "TZ": path, "RUST_BACKTRACE": "full", "RUST_LOG": "trace", "COLUMNS": "300"}
    for words in ([], ["--help"], ["-h"], ["help"], ["--version"], *([one, "--help"] for one in ("list", "show", "cost", "compare", "page")), *(["help", one] for one in ("list", "page")), ["list"], ["show", ID], ["page", ID, "--out", "x.html"], ["list", "--from", path], ["list", "--from", good, "--prices", path], ["list", "--from", good], ["list", "--from", good, "--lab", path], ["page", ID, "--from", good, "--prices", f"{FOLDER}/prices.toml", "--out", path], ["show", path, "--from", good, "--prices", f"{FOLDER}/prices.toml"]):
        code, out, err = run(words, env)
        said = (out + err).lower()
        if any(piece in said for piece in pieces(word)):
            place = said.find(word)
            print(f"  {words} ends with {code} and says: {(out + err)[max(0, place - 70):place + 30]!r}")
    print("what nobody understands, typed")
    typed = [
        ["list", "--limit", path], ["list", f"--limit={path}"], ["list", path], [path], [f"--{path}"], [f"--{path}=1"], [f"--x{path}=1"], [f"-x{path}"], [f"-{path}=1"],
        ["list", f"--from{path}"], ["list", f"--from{path}=1"], ["cost", "--by", path], ["cost", f"--by={path}"], ["show"], ["show", ID, path], ["show", ID, f"{path}=1"],
        ["show", ID, f"a=b{path}=1"], ["page", ID, path], ["compare", ID], ["compare", ID, OTHER, path], ["list", f"--limit={path} {path}"], ["list", f"--limit=/home/{word} x/y"],
        ["list", f"--no-names={path}"], ["list", f"--json={path}"], ["list", "--since", path], ["list", f"--since={path}"], ["list", "--limit", f"{word}\\x"], ["list", "--limit", f"/home/{word}\n/x"],
        ["list", f"--limit=/home/{word}\t/x"], ["list", f"/home/{word}\x1b[31m/x"], ["list", f"--limit=/home/{word}é/x"], ["list", f"--limit=/home/{word}\u202e/x"],
    ]
    raw = os.fsencode(f"/home/{word}/") + b"\xff\xfe"
    typed += [["list", "--limit", raw], ["list", b"--limit=" + raw], ["show", raw], [raw], ["list", raw], ["list", "--project", raw], ["list", "--from", raw], ["cost", "--by", raw], [b"--" + raw + b"=1"]]
    for words in typed:
        code, out, err = run([*words])
        said = (out + err).lower()
        if any(piece in said for piece in pieces(word)):
            place = min(said.find(piece) for piece in pieces(word) if piece in said)
            print(f"  {[one if isinstance(one, bytes) else one.replace(word, 'WORD') for one in words]} ends with {code} and says: {(out + err)[max(0, place - 60):place + 40].replace(word, 'WORD')!r}")
        if code != 2 or out:
            print(f"  {words} ends with {code} and {out[:80]!r}")
    print("a table of prices and a lab that are something else")
    texts = [
        word, f"{word} = 1", f"[{word}]", f"[{word}]\ninput = 1", f'["/home/{word}"]\ninput = 1.0', f"[a]\ninput = \"{word}\"", f"[a]\n{word} = 1", f"[a.{word}]", f"a = \"{word}\"", f"[[{word}]]",
        f"[a]\ninput=1\noutput=1\ncache_read=1\ncache_write_5m=1\ncache_write_1h=1\nlong=\"{word}\"", f"[a]\ninput=1\noutput=1\ncache_read=1\ncache_write_5m=1\ncache_write_1h=1\nlong={{over=\"{word}\"}}",
        f"[{word}]\ninput = 1.0\noutput = \"x\"", f"\"{word}\\n\" = 1", f"[{word}]\ninput=1.0\n[{word}]", f"password = '{word}", "\0", "[a]\ninput = nan", "[a]\ninput = -1", "[a]\ninput = inf", "a.b.c = 1", "", "# only a comment",
        "[claude-opus-5-6]\ninput = 4\n", "[a]\ninput = 99999999999999999999",
        "a" * 2_000_000, "[" * 1000, "a = " + "[" * 100_000, "a = " + "{b=" * 100_000, "[" + "a." * 100_000 + "a]", "a." * 100_000 + "a = 1", "[" + "a." * 79 + "a]\n" + "b." * 79 + "b=1",
        "\n".join(f"[m{number}]\ninput=1\noutput=1\ncache_read=1\ncache_write_5m=1\ncache_write_1h=1" for number in range(12_000)),
    ]
    for text in texts:
        for name, words in (("prices", ["--prices", f"{closed}/{word}.toml"]), ("prices.toml of the lab", ["--lab", lab]), ("lab.toml", ["--lab", lab])):
            for old in (f"{lab}/lab.toml", f"{lab}/prices.toml", f"{closed}/{word}.toml"):
                if os.path.exists(old):
                    os.remove(old)
            where = {"prices": f"{closed}/{word}.toml", "prices.toml of the lab": f"{lab}/prices.toml", "lab.toml": f"{lab}/lab.toml"}[name]
            with open(f"{lab}/lab.toml", "w") as file:
                file.write("")
            with open(where, "w") as file:
                file.write(text)
            code, out, err = run(["list", *words, "--from", good])
            low = (out + err).lower()
            leaks = any(piece in low for piece in pieces(word))
            if leaks or code not in (0, 2) or "a mistake" in err or name == "prices":
                print(f"  {name} {text[:50].replace(word, 'WORD')!r}: {code}{' LETS IT OUT' if leaks else ''} {err.strip()[-160:].replace(word, 'WORD')!r}")
    for what in ("/dev/zero", "/dev/null", "/dev", "/dev/full", f"{closed}"):
        code, out, err = run(["list", "--prices", what, "--from", good])
        print(f"  --prices {what if what.startswith('/dev') else 'FOLDER'}: {code} {err.strip()[-120:]!r}")
    os.mkfifo(f"{closed}/pipe")
    code, out, err = run(["list", "--prices", f"{closed}/pipe", "--from", good])
    print(f"  --prices PIPE: {code} {err.strip()[-120:]!r}")
    print("a folder with the word in its path, wherever the program is")
    deep = f"{FOLDER}/{word}/deep"
    write(deep, *template(ID))
    write(deep, *template(OTHER), session=OTHER)
    shutil.copy(f"{FOLDER}/prices.toml", f"{deep}/prices.toml")
    os.makedirs(f"{deep}/out")
    for words in (["list"], ["show", ID], ["cost"], ["compare", ID, OTHER], ["page", ID, "--out", f"{deep}/out/p.html"], ["page", ID, "--out", f"{deep}/projects/p.html"], ["page", ID, "--out", f"{deep}/no/p.html"], ["page", ID, "--out", deep], ["page", ID, "--out", f"{deep}/out/{'n' * 255}"]):
        for form in ([], ["--json"], ["--no-names"]):
            code, out, err = run([*words, *form, "--from", deep, "--prices", f"{deep}/prices.toml"], cwd=deep)
            text = out + err + (open(f"{deep}/out/p.html").read() if os.path.exists(f"{deep}/out/p.html") else "")
            if any(piece in text.lower() for piece in pieces(word)):
                print(f"  {words[0]} {form} lets the path out")
            left = [one for one in os.listdir(f"{deep}/out") if one != "p.html"]
            if left:
                print(f"  {words[0]} leaves {left}")


def main():
    shutil.rmtree(FOLDER, ignore_errors=True)
    os.makedirs(HOME)
    with open(f"{FOLDER}/prices.toml", "w") as file:
        file.write(PRICES)
    for part in (fields, files, nasty, without_names, around):
        print(f"== {part.__name__}")
        try:
            part()
        except Exception as problem:  # noqa: BLE001
            print(f"  the test itself is wrong: {type(problem).__name__}: {problem}")
        sys.stdout.flush()


if __name__ == "__main__":
    main()
