"""Where the answer goes: a terminal, a pipe that closes, a disk that is full. And where a page may go."""

import pty
import select
import signal
import stat
import time

from kit import *

A, B = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002"
world = World()
many = File().person(0)
for n in range(3000):
    many.wrote(n + 1, f"m{n}", tokens=(5, 5, 0, 0, 0), tool=(f"t{n}", f"mcp__zqname__tool_{n % 40}")).result(n + 1.5, f"t{n}")
    if n % 10 == 9:
        many.person(n + 1.7)
world.session(A, many)
world.agent(A, "a1", File(T0, "a1").task(3).wrote(8, "msg_a1"), meta("zqname one", "t1"))
world.session(B, File(T0 + 1).person(0).wrote(5, "b1"))


def before():
    out = {}
    for where, folders, files in os.walk(world.claude):
        for name in ["", *files, *folders]:
            path = os.path.join(where, name)
            about = os.lstat(path)
            out[path] = (about.st_mtime_ns, about.st_ctime_ns, about.st_size, about.st_mode, about.st_ino)
    return out


kept = before()

part("a terminal says the same as a pipe")
for words in (["list"], ["show", "aaaa"], ["cost", "--by", "model"], ["compare", "aaaa", "bbbb"], ["list", "--json"]):
    piped = world.ask(*words)
    main, side = pty.openpty()
    child = subprocess.Popen([PROGRAM, *words], stdout=side, stderr=subprocess.DEVNULL, stdin=side, env=world.env(TERM="xterm-256color"), cwd=world.home)
    os.close(side)
    said = b""
    while True:
        ready, _, _ = select.select([main], [], [], 5)
        try:
            more = os.read(main, 65536) if ready else b""
        except OSError:
            more = b""
        if not more:
            break
        said += more
    child.wait()
    os.close(main)
    eq("terminal: " + " ".join(words), said.decode().replace("\r\n", "\n"), piped[1])
    ok("no colours: " + " ".join(words), "\x1b" not in piped[1])

part("pipes that close")
for words in ("list", "list --json", "show aaaa", "show aaaa --json", "cost --by day --json", "compare aaaa bbbb", "--help", "show --help", "--version"):
    for reader in ("head -c 0", "head -n 1", "true"):
        done_ = subprocess.run(["bash", "-c", f"{PROGRAM} {words} 2>err | {reader} > /dev/null; echo ${{PIPESTATUS[0]}}; cat err"], capture_output=True, text=True, env=world.env(), cwd=world.home)
        lines = done_.stdout.splitlines()
        ok(f"{words} | {reader}", lines[0] == "0" and not any("roken pipe" in l or "panicked" in l or "something broke" in l for l in lines), lines)
os.unlink(os.path.join(world.home, "err"))
for name, redirect in {"a full disk": "> /dev/full", "a full disk, json": "--json > /dev/full", "no stdout": ">&-", "no stderr": "2>&-", "neither": ">&- 2>&-", "no stdin": "<&-"}.items():
    done_ = subprocess.run(["bash", "-c", f"{PROGRAM} show aaaa {redirect}; echo ends with $?"], capture_output=True, text=True, env=world.env(), cwd=world.home)
    print(f"  {name}: {done_.stdout.splitlines()[-1:]} {done_.stderr.strip()[:200]!r}")

part("where a page may go")
home, page = world.home, os.path.join(world.home, "page.html")
look("page", world.ask("page", "aaaa", "--out", page))
print("  permissions", oct(stat.S_IMODE(os.stat(page).st_mode)), "size", os.path.getsize(page), "left behind", [n for n in os.listdir(home) if n.startswith(".page")])
os.makedirs(os.path.join(world.root, "closed"), 0o500)
os.symlink(os.path.join(world.project, "new.html"), os.path.join(home, "to-inside.html"))
os.symlink(world.project, os.path.join(home, "to-folder"))
os.symlink(os.path.join(world.project, f"{A}.jsonl"), os.path.join(home, "to-session.html"))
os.link(os.path.join(world.project, f"{B}.jsonl"), os.path.join(home, "hard.html"))
kept = before()  # a second name changes when the file was changed
for to in (world.claude + "/p.html", world.project + "/p.html", world.project + f"/{A}.jsonl", home + "/to-folder/p.html", home + "/to-inside.html", home + "/to-session.html",
           home + "/hard.html", world.root + "/closed/p.html", home, home + "/", home + "/new/p.html", "/dev/null", "/dev/stdout", "", ".", "..", "/", "p2.html/", "-", "a\x1b[31mb.html", world.projects + "/../../p3.html"):
    code, out, err = world.ask("page", "aaaa", "--out", to)
    print(f"  {to.replace(world.root, '…')!r}: {code} {out!r} {err.strip().splitlines()[:1]}")
print("  now in the home:", sorted(n for n in os.listdir(home)))
code, out, err = world.ask("page", "aaaa", "--out", "here.html", cwd=world.project)
print("  from inside of the folder of Claude Code:", code, err.strip())
code, out, err = world.ask("page", "aaaa", "--out", world.claude + "/p.html", CLAUDE_CONFIG_DIR=world.claude, HOME="/nowhere")
print("  CLAUDE_CONFIG_DIR:", code, err.strip())
elsewhere = os.path.join(world.root, "backup")
import shutil

shutil.copytree(world.claude, elsewhere)
one = os.path.join(elsewhere, "projects", os.path.basename(world.project))
for name, start, to in (("a copy of the folder, page inside", elsewhere, elsewhere + "/projects/p.html"), ("one project of a copy, page next to it", one, elsewhere + "/projects/p.html"),
                        ("CLAUDE_CONFIG_DIR says another, page in the usual one", None, world.claude + "/projects/p4.html")):
    words = ["page", "aaaa", "--out", to] + (["--from", start] if start else [])
    code, out, err = world.ask(*words, **({} if start else {"CLAUDE_CONFIG_DIR": elsewhere}))
    print(f"  {name}: {code} {err.strip().splitlines()[:1]} written: {os.path.exists(to)}")
if os.path.exists(world.claude + "/projects/p4.html"):
    os.unlink(world.claude + "/projects/p4.html")
after = before()
changed = [k.replace(world.root, "…") for k in kept.keys() | after.keys() if kept.get(k) != after.get(k)]
print("  what changed in the folder of Claude Code:", changed)

part("Ctrl-C")
slow = World()
slow.session(A, File().person(0).text() + ("{" + '"a":"' + "x" * 5000 + '"}\n') * 60_000)
child = subprocess.Popen([PROGRAM, "list"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=slow.env())
time.sleep(0.15)
child.send_signal(signal.SIGINT)
out, err = child.communicate()
print("  ended with", child.returncode, out[:80], err[:200])
done_ = subprocess.run(["bash", "-c", f"{PROGRAM} list & sleep 0.15; kill -INT $!; wait $!; echo $?"], capture_output=True, text=True, env=slow.env())
print("  a shell says", done_.stdout.strip()[-20:])

part("what it asks the system for")
if subprocess.run(["bash", "-c", "command -v strace || (sudo apt-get install -y -qq strace > /dev/null 2>&1; command -v strace)"], capture_output=True).returncode == 0:
    for words in (["list"], ["show", "aaaa"], ["cost"], ["compare", "aaaa", "bbbb"], ["page", "aaaa", "--out", page]):
        log = os.path.join(world.root, "strace.txt")
        subprocess.run(["strace", "-f", "-o", log, "-e", "trace=file,network,desc", PROGRAM, *words], capture_output=True, env=world.env(), cwd=home)
        calls = open(log, errors="replace").read().splitlines()
        words_of = ("O_WRONLY", "O_RDWR", "O_CREAT", "unlink", "rename", "mkdir", "socket(", "connect(", "ftruncate", "chmod", "utimens")
        writes = [line for line in calls if any(word in line for word in words_of)]
        print(f"  {words[0]}: {len(calls)} calls; to write or to talk to somebody:", [line.split(" ", 1)[1][:140].replace(world.root, "…") for line in writes])
done()
