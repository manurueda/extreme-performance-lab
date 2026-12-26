#!/usr/bin/env python3
"""Files that change while somebody reads them, and places where nobody can write: limits_odd.py PROGRAM FOLDER [PART...].

It is not part of what is delivered. All is made up.
"""

import collections
import json
import os
import random
import resource
import shutil
import signal
import stat
import subprocess
import sys
import threading
import time

PROGRAM, FOLDER = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
ID, OTHER = "5f3c2a1b-0000-4000-8000-0000000000e1", "6a3c2a1b-0000-4000-8000-0000000000e2"
PRICES = "[claude-opus-5-6]\ninput = 4.0\noutput = 20.0\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n"
HOME = f"{FOLDER}/home"
ENV = {"PATH": "/usr/bin:/bin", "HOME": HOME, "TZ": "Europe/Madrid", "LANG": "C.UTF-8"}


def moment(ms):
    whole, part = divmod(1_796_119_200_000 + ms, 1000)
    return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(whole)) + f".{part:03}Z"


def person(ms, said="go"):
    return json.dumps({"type": "user", "timestamp": moment(ms), "cwd": "/srv/x/shop", "promptSource": "typed", "message": {"content": said}}) + "\n"


def answer(ms, id, calls=(), model="claude-opus-5-6", output=10):
    blocks = [{"type": "tool_use", "id": call, "name": name, "input": {}} for call, name in calls] or [{"type": "text", "text": "é" * 40}]
    message = {"id": id, "model": model, "content": blocks, "usage": {"input_tokens": 5, "output_tokens": output}}
    return json.dumps({"type": "assistant", "timestamp": moment(ms), "cwd": "/srv/x/shop", "message": message}, ensure_ascii=False) + "\n"


def make(folder, agents=2, turns=20, session=ID, project="-srv-x-shop"):
    """A folder of Claude Code with a session, and where its files are."""
    own = f"{folder}/projects/{project}"
    os.makedirs(f"{own}/{session}/subagents", exist_ok=True)
    with open(f"{own}/{session}.jsonl", "w") as file:
        for turn in range(turns):
            file.write(person(turn * 60_000) + answer(turn * 60_000 + 5_000, f"msg_{session[:4]}{turn}"))
        for agent in range(agents):
            file.write(answer(turns * 60_000 + agent, f"msg_l{session[:4]}{agent}", [(f"toolu_{agent}", "Agent")]))
    for agent in range(agents):
        with open(f"{own}/{session}/subagents/agent-a{agent:06x}.jsonl", "w") as file:
            file.write(json.dumps({"type": "user", "timestamp": moment(turns * 60_000 + agent), "message": {"content": "do it"}}) + "\n")
            file.write(answer(turns * 60_000 + 9_000 + agent, f"msg_a{session[:4]}{agent}"))
        with open(f"{own}/{session}/subagents/agent-a{agent:06x}.meta.json", "w") as file:
            json.dump({"agentType": "Explore", "description": f"Look for case {agent}", "toolUseId": f"toolu_{agent}"}, file)
    return own


def run(words, env=None, cwd=None, timeout=30, **more):
    more.setdefault("stdout", subprocess.PIPE)
    more.setdefault("stderr", subprocess.PIPE)
    try:
        done = subprocess.run([PROGRAM, *words], env={**ENV, **(env or {})}, cwd=cwd or FOLDER, timeout=timeout, **more)
    except subprocess.TimeoutExpired:
        return 124, "", f"it did not end in {timeout} s"
    return done.returncode, (done.stdout or b"").decode(errors="replace"), (done.stderr or b"").decode(errors="replace")


def orders(folder, page):
    base = ["--from", folder, "--prices", f"{FOLDER}/prices.toml"]
    return [
        ["list", "--json", *base], ["list", "--no-names", *base], ["show", ID, "--json", *base], ["show", ID, *base], ["cost", "--json", *base],
        ["cost", "--by", "agent", *base], ["compare", ID, ID, "--json", *base], ["page", ID, "--out", page, *base],
    ]


def short(text):
    return text.replace(FOLDER, "FOLDER").strip()[-170:]


def dates():
    """Nothing changes in the folder of Claude Code, not even a date."""
    folder = f"{HOME}/.claude"
    make(folder)
    make(folder, session=OTHER)
    os.makedirs(f"{folder}/projects/-srv-x-shop/{ID}/tool-results")
    open(f"{folder}/projects/-srv-x-shop/{ID}/tool-results/x.txt", "w").write("x")
    everything = [path for path, _, _ in os.walk(folder)] + [os.path.join(path, name) for path, _, names in os.walk(folder) for name in names]

    def look():
        fields = ("st_ino", "st_mode", "st_uid", "st_gid", "st_nlink", "st_size", "st_mtime_ns", "st_ctime_ns", "st_atime_ns")
        return {path: {field: getattr(os.lstat(path), field) for field in fields} for path in everything}

    def old():
        for path in everything:
            os.utime(path, (1_600_000_000, 1_700_000_000))

    print(" ", subprocess.run(["findmnt", "-no", "FSTYPE,OPTIONS", "-T", folder], capture_output=True, text=True).stdout.strip())
    for words in [*(one for one in orders(folder, f"{FOLDER}/p.html")), ["list"], ["show", ID]]:
        old()
        before = look()
        code, out, err = run(words)
        after = look()
        changed = collections.Counter()
        for path in everything:
            for field, value in before[path].items():
                if after[path][field] != value:
                    changed[(field, "folder" if os.path.isdir(path) else path.rsplit(".", 1)[-1])] += 1
        names = sorted(os.path.join(path, name) for path, _, names in os.walk(folder) for name in names)
        new = [name for name in names if name not in everything]
        print(f"  {' '.join(words[:3]).replace(FOLDER, 'F'):60} {code} {dict(changed)} {'NEW ' + str(new) if new else ''}")
    old()
    before = look()
    subprocess.run(["cat", *(path for path in everything if not os.path.isdir(path))], capture_output=True)
    after = look()
    print("  and `cat` changes:", collections.Counter(field for path in everything for field in before[path] if before[path][field] != after[path][field]))


def grows():
    """Somebody writes at the end of the files while they are read: nothing is broken, and nothing goes back."""
    folder = f"{FOLDER}/grows"
    own = make(folder)
    make(folder, session=OTHER)
    ends, counts = threading.Event(), collections.Counter()

    def write(path, name, step):
        turn = 0
        with open(path, "ab", buffering=0) as file:
            while not ends.is_set():
                turn += 1
                line = (answer(2_000_000 + turn * 1_000, f"msg_{name}{turn}", [(f"toolu_{name}{turn}", "Bash")] if turn % 2 else ()) + (person(2_000_500 + turn * 1_000, "é" * 300) if name == "m" else "")).encode()
                at = 0
                while at < len(line):
                    file.write(line[at : at + step])
                    at += step
                time.sleep(0.001)
        counts[name] = turn

    def born():
        number = 100
        while not ends.is_set():
            number += 1
            path = f"{own}/{ID}/subagents/agent-a{number:06x}"
            with open(f"{path}.jsonl", "w") as file:
                file.write(answer(3_000_000, f"msg_b{number}"))
            with open(f"{path}.meta.json", "w") as file:
                file.write('{"agentType":"Explore",')
                file.flush()
                time.sleep(0.002)
                file.write(f'"description":"born {number}"}}')
            time.sleep(0.1)

    writers = [
        threading.Thread(target=write, args=(f"{own}/{ID}.jsonl", "m", 7_001)),
        threading.Thread(target=write, args=(f"{own}/{ID}/subagents/agent-a000000.jsonl", "a", 13)),
        threading.Thread(target=write, args=(f"{own}/{ID}/subagents/agent-a000001.jsonl", "b", 4_096)),
        threading.Thread(target=born),
    ]
    for one in writers:
        one.start()
    began, runs, bad, last = time.monotonic(), 0, collections.Counter(), 0
    while time.monotonic() - began < 25:
        for words in orders(folder, f"{FOLDER}/grows.html"):
            code, out, err = run(words)
            runs += 1
            if code != 0 or err.replace("cc-past: those are the same session\n", ""):
                bad[f"{words[0]} ends with {code}: {short(err)}"] += 1
            if words[0] in ("list", "show") and "--json" in words and code == 0:
                for one in map(json.loads, out.splitlines()):
                    if one["session"] == ID:
                        if one["broken_lines"] or one["unread_files"]:
                            bad[f"{words[0]}: {one['broken_lines']} broken lines, {one['unread_files']} unread files"] += 1
                        if one["requests"] < last:
                            bad[f"{words[0]}: there were {last} requests, and now {one['requests']}"] += 1
                        last = one["requests"]
            if words[0] == "compare" and code == 0:
                far = json.loads(out)["difference"]
                if min(far["requests"], far["rounds"], far["elapsed_ms"], far["agents"]) < 0:
                    bad["compare: the second time there is less"] += 1
    ends.set()
    for one in writers:
        one.join()
    size = os.path.getsize(f"{own}/{ID}.jsonl")
    print(f"  {runs} times while {size / 1e6:.0f} MB were written: {dict(bad) or 'nothing wrong'}; the last one had {last} requests")
    shutil.rmtree(folder)


def shrinks():
    """Files that are cut, go, come back, are something else or are closed while they are read."""
    folder = f"{FOLDER}/shrinks"
    own = make(folder, agents=6, turns=3_000)
    make(folder, session=OTHER, turns=3_000)
    good = {path: open(path, "rb").read() for path in [f"{own}/{ID}.jsonl", *(f"{own}/{ID}/subagents/{name}" for name in os.listdir(f"{own}/{ID}/subagents"))]}
    ends, tries = threading.Event(), collections.Counter()

    def change(seed):
        rng = random.Random(seed)
        while not ends.is_set():
            path = rng.choice(list(good))
            what = rng.choice(["cut", "gone", "closed", "folder", "link", "again", "again", "random", "pipe", "folder closed", "folder gone", "long"])
            tries[what] += 1
            try:
                if what == "cut":
                    os.truncate(path, rng.randrange(len(good[path])))
                elif what == "gone":
                    os.remove(path)
                elif what == "closed":
                    os.chmod(path, 0)
                elif what == "folder":
                    os.remove(path)
                    os.mkdir(path)
                elif what == "link":
                    os.remove(path)
                    os.symlink("/etc/passwd", path)
                elif what == "pipe":
                    os.remove(path)
                    os.mkfifo(path)
                elif what == "random":
                    with open(path, "r+b") as file:
                        file.seek(rng.randrange(len(good[path])))
                        file.write(os.urandom(rng.randrange(1, 5_000)))
                elif what == "long":
                    if os.path.getsize(path) < 40_000_000:
                        with open(path, "ab") as file:
                            file.write(b"x" * rng.randrange(1, 40_000_000))
                elif what == "folder closed":
                    os.chmod(f"{own}/{ID}/subagents", 0)
                    time.sleep(0.003)
                    os.chmod(f"{own}/{ID}/subagents", 0o755)
                elif what == "folder gone":
                    os.rename(f"{own}/{ID}", f"{own}/{ID}x")
                    time.sleep(0.003)
                    os.rename(f"{own}/{ID}x", f"{own}/{ID}")
                else:
                    if os.path.islink(path) or (os.path.exists(path) and not os.path.isfile(path)):
                        os.rmdir(path) if os.path.isdir(path) and not os.path.islink(path) else os.remove(path)
                    if os.path.exists(path):
                        os.chmod(path, 0o644)
                    with open(path, "wb") as file:
                        file.write(good[path])
            except OSError:
                pass
            time.sleep(rng.random() * 0.01)

    changers = [threading.Thread(target=change, args=(seed,)) for seed in range(3)]
    for one in changers:
        one.start()
    began, runs, said, slowest = time.monotonic(), collections.Counter(), collections.Counter(), 0
    while time.monotonic() - began < 45:
        for words in orders(folder, f"{FOLDER}/shrinks.html"):
            since = time.monotonic()
            code, out, err = run(words)
            slowest = max(slowest, time.monotonic() - since)
            if code == 124:
                said[f"IT DOES NOT END: {words[0]}"] += 1
            runs[code] += 1
            for line in err.splitlines():
                said["".join("0" if one.isdigit() else one for one in line).replace("a000000", "AGENT")[:120]] += 1
            if FOLDER in err + out or "/etc" in err + out or "root:" in err + out:
                said["A PATH OR SOMETHING OF ANOTHER FILE GETS OUT"] += 1
    ends.set()
    for one in changers:
        one.join()
    print(f"  how it ended: {dict(runs)}; the slowest one took {slowest:.1f} s; {sum(tries.values())} changes")
    for what, times in said.most_common():
        print(f"  {times:6} {what}")
    subprocess.run(["chmod", "-R", "u+rwX", folder])
    shutil.rmtree(folder)


def places():
    """Where a page can be written, and where not."""
    folder = f"{FOLDER}/places"
    own = make(folder)
    out = f"{FOLDER}/out"
    os.makedirs(f"{out}/closed")
    os.makedirs(f"{out}/folder")
    os.chmod(f"{out}/closed", 0o555)
    base = ["--from", folder, "--prices", f"{FOLDER}/prices.toml"]

    def look():
        said = {}
        for top in (out, folder):
            for path, folders, names in os.walk(top):
                for name in names + folders:
                    full = os.path.join(path, name)
                    about = os.lstat(full)
                    said[full.replace(FOLDER, "F")] = (stat.filemode(about.st_mode), about.st_size, about.st_ino)
        return said

    def one(what, where, env=None, before=None, words=None, sudo=False, cwd=None):
        if before:
            before()
        old = look()
        if sudo:
            done = subprocess.run(["sudo", "-n", "env", *(f"{key}={value}" for key, value in ENV.items()), PROGRAM, "page", ID, *(words or base), "--out", where], capture_output=True, text=True, timeout=30)
            code, err = done.returncode, done.stderr
        else:
            code, _, err = run(["page", ID, *(words or base), "--out", where], env, cwd=cwd or out)
        new = look()
        changes = {path: (old.get(path), new.get(path)) for path in {*old, *new} if old.get(path) != new.get(path)}
        said = "; ".join(f"{path}: {(a or ['nothing'])[0]} -> {(b or ['nothing'])[0]}{' ' + str(b[1]) + ' bytes' if b else ''}" for path, (a, b) in sorted(changes.items()) if not (a and b and a[0] == b[0] and a[0].startswith("d")))
        print(f"  {what:46} {code} {short(err)!r} [{said}]")

    def put(path, text="old"):
        with open(path, "w") as file:
            file.write(text)

    one("a new file", f"{out}/a.html")
    one("the same one again", f"{out}/a.html")
    one("only its name", "b.html")
    one("one that only can be read", f"{out}/r.html", before=lambda: (put(f"{out}/r.html"), os.chmod(f"{out}/r.html", 0o444)))
    one("a folder", f"{out}/folder")
    one("a folder with a bar", f"{out}/folder/")
    one("a name with a bar", f"{out}/c.html/")
    one("a dot", ".")
    one("two dots", "..")
    one("nothing", "")
    one("the root", "/")
    one("up and down", f"{out}/folder/../d.html")
    one("a folder that is not there", f"{out}/no/a.html")
    one("a file as a folder", f"{out}/a.html/x.html")
    one("a closed folder", f"{out}/closed/a.html")
    one("a link to a file", f"{out}/link.html", before=lambda: (put(f"{out}/target.html"), os.symlink("target.html", f"{out}/link.html")))
    one("a link to nothing", f"{out}/lost.html", before=lambda: os.symlink("nobody.html", f"{out}/lost.html"))
    one("a link to a session", f"{out}/session.html", before=lambda: os.symlink(f"{own}/{ID}.jsonl", f"{out}/session.html"))
    one("another name of a session", f"{out}/hard.html", before=lambda: os.link(f"{own}/{ID}.jsonl", f"{out}/hard.html"))
    one("a link to the folder of Claude Code", f"{out}/inside/a.html", before=lambda: os.symlink(own, f"{out}/inside"))
    one("a pipe", f"{out}/pipe", before=lambda: os.mkfifo(f"{out}/pipe"))
    one("/dev/null", "/dev/null")
    one("/dev/stdout", "/dev/stdout")
    one("/dev/fd/1", "/dev/fd/1")
    one("/proc/self/x", "/proc/self/x")
    if subprocess.run(["sudo", "-n", "mknod", f"{out}/null", "c", "1", "3"], capture_output=True).returncode == 0:
        one("a device, as root", f"{out}/null", sudo=True)
    one("a name of 255 letters", f"{out}/{'n' * 255}")
    one("a name of 225 letters", f"{out}/{'n' * 225}")
    one("a name with a new line", f"{out}/a\nb.html")
    one("a name that is no text", os.fsencode(f"{out}/") + b"\xff.html")
    one("among the sessions", f"{own}/a.html")
    one("the file of a session", f"{own}/{ID}.jsonl")
    one("in the folder with all of them", f"{folder}/projects/a.html")
    one("in the folder of Claude Code that --from says", f"{folder}/a.html")
    one("the same, and --from says projects", f"{folder}/a2.html", words=["--from", f"{folder}/projects", "--prices", f"{FOLDER}/prices.toml"])
    os.makedirs(f"{folder}/projects/-srv-x-other", exist_ok=True)
    alone = ["--from", own, "--prices", f"{FOLDER}/prices.toml"]
    one("--from is a project, and --out another one", f"{folder}/projects/-srv-x-other/a.html", words=alone)
    one("--from is a project, and --out all of them", f"{folder}/projects/a.html", words=alone)
    os.makedirs(f"{HOME}/.claude/projects", exist_ok=True)
    make(f"{FOLDER}/config")
    env = {"CLAUDE_CONFIG_DIR": f"{FOLDER}/config"}
    one("CLAUDE_CONFIG_DIR, and in it", f"{FOLDER}/config/a.html", env, words=["--prices", f"{FOLDER}/prices.toml"])
    one("CLAUDE_CONFIG_DIR, and in ~/.claude", f"{HOME}/.claude/a.html", env, words=["--prices", f"{FOLDER}/prices.toml"])
    print("  there:", [name for name in os.listdir(f"{HOME}/.claude")], [name for name in os.listdir(f"{FOLDER}/config")])
    one("HOME, and in ~/.claude, with --from", f"{HOME}/.claude/a.html")
    one("without HOME, in ~/.claude, with --from", f"{HOME}/.claude/b.html", {"HOME": ""})
    print("  what is left:", sorted(name for name in os.listdir(out) if name.startswith(".")))
    os.chmod(f"{out}/closed", 0o755)


def big(folder, agents):
    """A session whose page is large, so that somebody can stop the program while it writes."""
    own = f"{folder}/projects/-srv-x-shop"
    os.makedirs(f"{own}/{ID}/subagents")
    with open(f"{own}/{ID}.jsonl", "w") as file:
        file.write(person(0))
        for agent in range(agents):
            file.write(answer(agent, f"msg_{agent}", [(f"toolu_{agent}", "Agent")]))
    for agent in range(agents):
        with open(f"{own}/{ID}/subagents/agent-a{agent:06x}.jsonl", "w") as file:
            file.write(answer(1_000 + agent * 10, f"msg_a{agent}"))
        with open(f"{own}/{ID}/subagents/agent-a{agent:06x}.meta.json", "w") as file:
            json.dump({"agentType": "Explore", "description": f"Look for case {agent}", "toolUseId": f"toolu_{agent}"}, file)


def full():
    """A disk without room, and somebody who stops it while it writes."""
    folder, small = f"{FOLDER}/big", f"{FOLDER}/small"
    big(folder, 3_000)
    base = ["--from", folder, "--prices", f"{FOLDER}/prices.toml"]
    since = time.monotonic()
    code, _, err = run(["page", ID, *base, "--out", f"{FOLDER}/whole.html"])
    took = time.monotonic() - since
    print(f"  the page has {os.path.getsize(f'{FOLDER}/whole.html')} bytes, and takes {took:.2f} s; its permissions are {stat.filemode(os.stat(f'{FOLDER}/whole.html').st_mode)}")
    os.makedirs(small)
    if subprocess.run(["sudo", "-n", "mount", "-t", "tmpfs", "-o", "size=1m,mode=0777", "tmpfs", small], capture_output=True).returncode == 0:
        with open(f"{small}/p.html", "w") as file:
            file.write("the old one")
        code, _, err = run(["page", ID, *base, "--out", f"{small}/p.html"])
        print(f"  a disk of 1 MB: {code} {short(err)!r}, and there: {[(name, os.path.getsize(f'{small}/{name}')) for name in os.listdir(small)]}")
        subprocess.run(["sudo", "-n", "umount", small])
    for name in (signal.SIGINT, signal.SIGTERM, signal.SIGKILL):
        out = f"{FOLDER}/stopped-{name.name}"
        os.makedirs(out)
        with open(f"{out}/p.html", "w") as file:
            file.write("the old one")
        ends, sizes = collections.Counter(), collections.Counter()
        for turn in range(150):
            child = subprocess.Popen([PROGRAM, "page", ID, *base, "--out", f"{out}/p.html"], env=ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            time.sleep(took * (0.55 + 0.45 * turn / 150))
            child.send_signal(name)
            ends[child.wait()] += 1
            sizes[os.path.getsize(f"{out}/p.html")] += 1
        left = [one for one in os.listdir(out) if one != "p.html"]
        print(f"  {name.name} 150 times: ended with {dict(ends)}; the page has {dict(sizes)} bytes; {len(left)} files are left, such as {left[:1]}")
    shutil.rmtree(folder)


def pipes():
    """Nobody reads the answer, or it cannot be written."""
    folder = f"{FOLDER}/pipes"
    make(folder, agents=3, turns=3_000)
    base = ["--from", folder, "--prices", f"{FOLDER}/prices.toml"]
    for words in (["list"], ["show", ID, "--json"], ["cost", "--json"], ["compare", ID, ID], ["page", ID, "--out", f"{FOLDER}/pipes.html"], ["--help"], ["--version"], ["list", "--bad"], ["show", "nobody"]):
        said = []
        line = " ".join([PROGRAM, *words, *(base if words[0] != "--help" else [])])
        for how in ("| head -c 1 >/dev/null", "| true", ">/dev/full", ">&-", "2>&-", ">&- 2>&-", "2>/dev/full", ">/dev/full 2>/dev/full", "<&- >/dev/null"):
            script = f'{line} {how}; codes=("${{PIPESTATUS[@]}}"); echo "${{codes[0]}}" > {FOLDER}/code'
            done = subprocess.run(["bash", "-c", script], capture_output=True, env=ENV, timeout=60)
            code = open(f"{FOLDER}/code").read().strip()
            said.append(f"[{how}] {code} {short(done.stderr.decode(errors='replace'))[-60:]!r}")
        print(f"  {' '.join(words)[:40]}: " + "; ".join(said))


def closed():
    """What cannot be read, one thing at a time."""
    base = lambda folder: ["--from", folder, "--prices", f"{FOLDER}/prices.toml"]
    things = {
        "the folder": "", "projects": "projects", "a project": "projects/-srv-x-shop", "the session": f"projects/-srv-x-shop/{ID}.jsonl",
        "the folder of a session": f"projects/-srv-x-shop/{ID}", "subagents": f"projects/-srv-x-shop/{ID}/subagents", "an agent": f"projects/-srv-x-shop/{ID}/subagents/agent-a000000.jsonl",
        "what an agent is called": f"projects/-srv-x-shop/{ID}/subagents/agent-a000000.meta.json",
    }
    for mode in (0o000, 0o444, 0o111):
        for name, path in things.items():
            folder = f"{FOLDER}/closed"
            make(folder)
            make(folder, session=OTHER, project="-srv-x-other")
            if mode != 0 and not os.path.isdir(f"{folder}/{path}"):
                shutil.rmtree(folder)
                continue
            os.chmod(f"{folder}/{path}", mode)
            said = []
            for words in (["list", "--json"], ["show", ID, "--json"], ["cost", "--json"], ["compare", ID, OTHER, "--json"], ["page", ID, "--out", f"{FOLDER}/closed.html"], ["list", "--no-names"]):
                code, out, err = run([*words, *base(folder)])
                few = [json.loads(line) for line in out.splitlines()] if "--json" in words else []
                few = [(one.get("requests"), one.get("cost_usd"), one.get("cost_known_usd"), one.get("unread_files")) for one in few if "session" in one or "by" in one]
                said.append(f"{words[0]} {code} {few or ''} {short(err)[-110:]!r}")
            print(f"  {name} {mode:o}: " + " | ".join(said))
            subprocess.run(["chmod", "-R", "u+rwX", folder])
            shutil.rmtree(folder)


def few():
    """A computer that gives little: files, threads, memory."""
    folder = f"{FOLDER}/few"
    make(folder, agents=30, turns=50)
    for number in range(20):
        make(folder, agents=1, turns=5, session=f"{number:08x}-0000-4000-8000-000000000000")
    base = ["--from", folder, "--prices", f"{FOLDER}/prices.toml"]
    _, good, _ = run(["list", "--json", *base])
    good = [json.loads(line)["requests"] for line in good.splitlines()]
    for name, what, values in (("files", resource.RLIMIT_NOFILE, (3, 4, 5, 6, 7, 8, 9, 10, 12, 16, 24)), ("threads", resource.RLIMIT_NPROC, (0, 1)), ("memory in MB", resource.RLIMIT_AS, (8, 16, 32, 64, 128, 256))):
        for value in values:
            real = value << 20 if what == resource.RLIMIT_AS else value
            for words in (["list", "--json"], ["show", ID], ["page", ID, "--out", f"{FOLDER}/few.html"]):
                code, out, err = run([*words, *base], preexec_fn=lambda: resource.setrlimit(what, (real, real)))
                if words[0] == "list":
                    rows = [json.loads(line) for line in out.splitlines()]
                    same = [one["requests"] for one in rows] == good
                    lied = not same and code == 0 and not any(one["unread_files"] for one in rows) and not err
                    print(f"  {value} {name}: list {code} {'the same' if same else 'something else'} {'AND SAYS NOTHING' if lied else ''} {short(err)[:200]!r}")
                elif code not in (0, 2):
                    print(f"  {value} {name}: {words[0]} {code} {short(err)[:200]!r}")


def stops():
    """Ctrl-C while it reads."""
    folder = f"{FOLDER}/stops"
    own = make(folder)
    line = (answer(1, "msg_x").encode()) * 1_000
    with open(f"{own}/{ID}.jsonl", "ab") as file:
        for _ in range(600):
            file.write(line)
    base = ["--from", folder, "--prices", f"{FOLDER}/prices.toml"]
    for words in (["list"], ["show", ID], ["cost"], ["compare", ID, ID], ["page", ID, "--out", f"{FOLDER}/stops.html"]):
        child = subprocess.Popen([PROGRAM, *words, *base], env=ENV, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        time.sleep(0.15)
        child.send_signal(signal.SIGINT)
        since = time.monotonic()
        out, err = child.communicate(timeout=60)
        print(f"  {words[0]}: {child.returncode} after {time.monotonic() - since:.3f} s, {out[:50]!r} {err[:100]!r}")


def empty():
    """Files with nothing, or with nearly nothing."""
    texts = {
        "nothing": b"", "a new line": b"\n", "{}": b"{}\n", "half a line": b'{"type":"us', "only the person": person(0).encode(), "only an answer": answer(0, "m").encode(),
        "without a new line": answer(0, "m").encode().strip(), "with \\r\\n": (person(0) + answer(5, "m")).replace("\n", "\r\n").encode(), "with a BOM": b"\xef\xbb\xbf" + (person(0) + answer(5, "m")).encode(),
        "in UTF-16": (person(0) + answer(5, "m")).encode("utf-16"), "with zeros": person(0).encode() + b"\0" * 4096, "zeros and an answer": b"\0" * 4096 + answer(5, "m").encode() + answer(6, "n").encode(),
        "a list": b"[]\n", "a number": b"5\n", "the year 1969": answer(0, "m").replace("2026", "1969").encode(), "the year 9999": (answer(0, "m") + answer(0, "n").replace("2026", "9999")).encode(),
        "the year 0001": answer(0, "m").replace("2026", "0001").encode(), "without times": answer(0, "m").replace("timestamp", "time").encode(),
        "the last one first": (answer(9_000, "n") + person(5_000) + answer(1_000, "m") + person(0)).encode(),
        "many times the same": (person(0) + answer(5, "m") * 50).encode(),
        "huge numbers": answer(0, "m").replace('"input_tokens": 5', '"input_tokens": 18446744073709551615').encode() + answer(1, "n").replace('"input_tokens": 5', '"input_tokens": 18446744073709551615').encode(),
        "larger numbers": answer(0, "m").replace('"input_tokens": 5', '"input_tokens": 18446744073709551616').encode(), "less than nothing": answer(0, "m").replace('"input_tokens": 5', '"input_tokens": -5').encode(),
        "with decimals": answer(0, "m").replace('"input_tokens": 5', '"input_tokens": 5.0').encode(), "as a text": answer(0, "m").replace('"input_tokens": 5', '"input_tokens": "5"').encode(),
    }
    for name, text in texts.items():
        folder = f"{FOLDER}/empty/projects/-x"
        os.makedirs(folder)
        with open(f"{folder}/{ID}.jsonl", "wb") as file:
            file.write(text)
        said = []
        for words in (["list", "--json"], ["list"], ["show", ID], ["show", ID, "--json"], ["cost"], ["cost", "--by", "model", "--json"], ["compare", ID, ID], ["page", ID, "--out", f"{FOLDER}/empty.html"]):
            code, out, err = run([*words, "--from", os.path.dirname(folder), "--prices", f"{FOLDER}/prices.toml"])
            if words == ["list", "--json"]:
                for one in map(json.loads, out.splitlines()):
                    said.append(f"{one['started']} {one['elapsed_ms']} = {one['working_ms']} + {one['waiting_ms']} ms, {one['rounds']} rounds, {one['requests']} requests, input {one['tokens']['input']}, {one['cost_usd']} usd, {one['broken_lines']} broken")
            if code != 0 or "mistake" in err or "NaN" in out or "inf" in out:
                said.append(f"{words[0]} {code} {short(err)[-90:]!r}")
            if words == ["list", "--json"] and not out:
                said.append(f"list {code} {short(err)[-90:]!r}")
        print(f"  {name}: {'; '.join(said)}")
        shutil.rmtree(f"{FOLDER}/empty")
    for name, before in (("an empty folder", lambda path: os.makedirs(path)), ("no folder", lambda path: None), ("a file", lambda path: open(path, "w").close()), ("a folder with empty ones", lambda path: os.makedirs(f"{path}/projects/-x/y/z"))):
        path = f"{FOLDER}/none"
        before(path)
        print(f"  --from {name}: " + "; ".join(f"{words[0]} {code} {short(err)!r}" for words in (["list"], ["list", "--json"], ["cost"], ["show", ID], ["list", "--no-names"]) for code, _, err in [run([*words, "--from", path, "--prices", f"{FOLDER}/prices.toml"])]))
        shutil.rmtree(path, ignore_errors=True) if os.path.isdir(path) else os.path.exists(path) and os.remove(path)


def days():
    """Days that do not exist, and clocks that jump."""
    folder = f"{FOLDER}/days"
    own = make(folder)
    base = ["--from", folder, "--prices", f"{FOLDER}/prices.toml", "--json"]
    with open(f"{own}/{ID}.jsonl", "w") as file:
        for turn, day in enumerate(["2026-03-29T00:59:59.999Z", "2026-03-29T01:00:00.000Z", "2026-10-25T00:30:00.000Z", "2026-10-25T01:30:00.000Z", "2018-11-04T02:59:59.999Z", "2018-11-04T03:00:00.000Z", "1970-01-01T00:00:00.000Z", "9999-12-30T22:00:00.000Z", "2026-02-28T23:30:00.000Z", "2024-02-29T12:00:00.000Z"]):
            file.write(answer(0, f"msg_d{turn}").replace(moment(0), day))
    bad = collections.Counter()
    for zone in ("UTC", "Europe/Madrid", "America/Sao_Paulo", "Asia/Kathmandu", "Pacific/Apia", "Pacific/Kiritimati", "Africa/Casablanca", "garbage", "", ":", "/etc/passwd", "EST5EDT", "<+03>-3", "A" * 5_000):
        env = {"TZ": zone}
        code, out, err = run(["cost", *base], env)
        whole = sum(json.loads(line)["requests"] for line in out.splitlines())
        keys = [json.loads(line)["key"] for line in out.splitlines()]
        if code or err or keys != sorted(keys, reverse=True):
            bad[f"TZ={zone[:20]}: {code} {short(err)} {keys}"] += 1
        for day in ("1970-01-01", "2018-11-04", "2024-02-29", "2026-03-29", "2026-10-25", "2011-12-30", "9999-12-30", "9999-12-31", "0001-01-01", "-9999-01-01"):
            parts = []
            for words in (["--until", day], ["--since", day], ["--since", day, "--until", day]):
                code, out, err = run(["cost", *words, *base], env)
                parts.append(sum(json.loads(line)["requests"] for line in out.splitlines()))
                if code not in (0, 2) or "mistake" in err:
                    bad[f"TZ={zone[:20]} {words}: {code} {short(err)}"] += 1
            if parts[0] + parts[1] - parts[2] != whole:
                bad[f"TZ={zone[:20]} {day}: until {parts[0]}, since {parts[1]}, that day {parts[2]}, all {whole}"] += 1
    print(f"  {dict(bad) or 'the days add up'}")
    for text in ("", " ", "2026", "2026-13-01", "2026-02-29", "2026-2-1", "01-12-2026", "2026-12-01T", "2026-12-01T10", "2026-12-01T10:00", "2026-12-01 10:00", "2026-12-01T10:00:00Z", "2026-12-01T10:00:00+01:00", "2026-12-01T25:00", "2026-03-29T02:30", "20261201", "2026-W49-2", "today", "now", "-1", "99999-01-01", "10000-01-01", "2026-12-01\n", "２０２６-12-01", "9" * 5_000):
        said = []
        for option in ("--since", "--until"):
            code, out, err = run(["cost", f"{option}={text}", *base])
            said.append(f"{code}{' MISTAKE' if 'mistake' in err else ''}{' ' + str(sum(json.loads(line)['requests'] for line in out.splitlines())) if code == 0 else ''}")
        print(f"  {text[:30]!r}: since {said[0]}, until {said[1]}", end=";")
    print()
    for since, until in (("2026-10-26", "2026-03-30"), ("2026-12-02", "2026-12-01"), ("9999-12-31", "1970-01-01")):
        for words in (["list"], ["cost"]):
            code, out, err = run([*words, "--since", since, "--until", until, *base])
            print(f"  {words[0]} from {since} until {until}: {code}, {len(out.splitlines())} lines {short(err)!r}")
    for limit in ("0", "-1", "1", "18446744073709551615", "18446744073709551616", "1.5", "", "x"):
        code, out, err = run(["list", f"--limit={limit}", *base])
        print(f"  --limit={limit}: {code}", end=";")
    print()


def shown(words, folder, env=None):
    code, out, err = run([*words, "--from", folder, "--prices", f"{FOLDER}/prices.toml"], env)
    print(f"  $ cc-past {' '.join(words)}\n    ends with {code}")
    for line in (out + err).replace(FOLDER, "FOLDER").splitlines()[:14]:
        print(f"    {line[:230]}")


def write(folder, session, lines):
    own = f"{folder}/projects/-srv-x-shop"
    os.makedirs(own, exist_ok=True)
    with open(f"{own}/{session}.jsonl", "w") as file:
        file.writelines(lines)


def repeat():
    """The smallest files with which each thing goes wrong."""
    day = 86_400_000
    folder = f"{FOLDER}/clock"
    print(" the clock was two days ahead when somebody wrote the first message, and then it was right")
    write(folder, ID, [person(2 * day), answer(5_000, "msg_1"), person(60_000), answer(65_000, "msg_2")])
    for words in (["cost", "--by", "day"], ["cost", "--since", "2026-12-01", "--until", "2026-12-01"], ["cost", "--until", "2026-12-02"], ["cost", "--since", "2026-12-02"], ["list"], ["list", "--until", "2026-12-02"], ["show", ID]):
        shown(words, folder)
    print(" two sessions: the clock of one of them went back an hour at midnight")
    folder = f"{FOLDER}/clock2"
    write(folder, ID, [person(14 * 3_600_000 - 3_000_000), answer(14 * 3_600_000 - 2_900_000, "msg_1"), person(14 * 3_600_000 + 60_000), answer(14 * 3_600_000 + 70_000, "msg_2")])
    write(folder, OTHER, [person(14 * 3_600_000 + 1_000), answer(13 * 3_600_000, "msg_3", output=100_000), answer(13 * 3_600_000 + 5_000, "msg_4", output=100_000)])
    for words in (["cost", "--by", "day"], ["cost", "--until", "2026-12-01"], ["cost", "--since", "2026-12-02"]):
        shown(words, folder, {"TZ": "UTC"})
    print(" from a day until the one before, with a session that worked at midnight")
    folder = f"{FOLDER}/midnight"
    write(folder, ID, [person(14 * 3_600_000 - 600_000), answer(14 * 3_600_000 - 300_000, "msg_1"), answer(14 * 3_600_000 + 300_000, "msg_2")])
    for words in (["list", "--since", "2026-12-02", "--until", "2026-12-01"], ["cost", "--since", "2026-12-02", "--until", "2026-12-01"], ["cost", "--since", "2026-12-02", "--until", "2026-12-01", "--json"]):
        shown(words, folder, {"TZ": "UTC"})
    print(" the computer did not know what time it was when it was turned on")
    folder = f"{FOLDER}/epoch"
    write(folder, ID, [person(0).replace(moment(0), "1970-01-01T00:00:09.000Z"), answer(5_000, "msg_1"), person(60_000), answer(65_000, "msg_2")])
    for words in (["list"], ["show", ID]):
        shown(words, folder)
    print(" names of somebody, without names")
    folder = f"{FOLDER}/named"
    own = make(folder, agents=0, session="ada")
    os.makedirs(f"{own}/ada/subagents", exist_ok=True)
    with open(f"{own}/ada/subagents/agent-decade.jsonl", "w") as file:
        file.write(answer(7_000, "msg_x", [("toolu_x", "AcmeDeploy")], "claude-acme-merger"))
    shown(["list", "--no-names"], folder)
    shown(["show", "ada", "--no-names", "--json"], folder)


def root():
    """As root in a container, as many people have Claude Code: where the page goes is a device."""
    folder = f"{FOLDER}/root"
    make(folder)
    script = "ls -l /dev/null /dev/stdout; cc-past page 5f3c --from /from --out /dev/null; echo ends with $?; ls -l /dev/null; echo x > /dev/null; ls -l /dev/null"
    words = ["docker", "run", "--rm", "-v", f"{PROGRAM}:/usr/bin/cc-past:ro", "-v", f"{folder}:/from:ro", "ubuntu:24.04", "sh", "-c", script]
    done = subprocess.run(words, capture_output=True, text=True, timeout=120)
    for line in (done.stdout + done.stderr).splitlines()[-12:]:
        print(f"    {line[:200]}")


def main():
    subprocess.run(["chmod", "-R", "u+rwX", FOLDER], capture_output=True)
    shutil.rmtree(FOLDER, ignore_errors=True)
    os.makedirs(HOME)
    with open(f"{FOLDER}/prices.toml", "w") as file:
        file.write(PRICES)
    parts = (repeat, root, dates, places, full, pipes, closed, few, stops, empty, days, grows, shrinks)
    for part in parts:
        if len(sys.argv) > 3 and part.__name__ not in sys.argv[3:]:
            continue
        since = time.monotonic()
        print(f"== {part.__name__}: {part.__doc__.strip()}")
        try:
            part()
        except Exception as problem:  # noqa: BLE001
            print(f"  the test itself is wrong: {type(problem).__name__}: {problem}")
        print(f"  ({time.monotonic() - since:.0f} s)")
        sys.stdout.flush()


if __name__ == "__main__":
    main()
