#!/usr/bin/env bash
# Tries by hand what a review of cc-past wants to see. It is not delivered. Every session here is invented.
set -uo pipefail

cat > "$RUNNER_TEMP/cases.py" <<'PY'
import datetime, json, os, pathlib, re, subprocess, sys, tempfile

ROOT = pathlib.Path(tempfile.mkdtemp())
HOME = ROOT / "home"
HOME.mkdir()
START = datetime.datetime(2026, 12, 1, 10, 0, 0, tzinfo=datetime.timezone.utc)
PRICES = ROOT / "prices.toml"
PRICES.write_text("[claude-opus-5-6]\ninput = 4.0\noutput = 20.0\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n")
USAGE = {"input_tokens": 10, "output_tokens": 100, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 250,
         "cache_creation": {"ephemeral_5m_input_tokens": 200, "ephemeral_1h_input_tokens": 50}}


class Lines:
    def __init__(self, folder, session, agent=None, project="shop", names=("type", "timestamp")):
        place = folder / f"-home-somebody-{project}"
        self.path = place / f"{session}.jsonl" if agent is None else place / session / "subagents" / f"agent-{agent}.jsonl"
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.agent, self.project, self.names, self.lines = agent, project, names, []

    def put(self, at, kind, **more):
        when = (START + datetime.timedelta(seconds=at)).strftime("%Y-%m-%dT%H:%M:%S.000Z")
        self.lines.append(json.dumps({self.names[0]: kind, self.names[1]: when, "cwd": f"/home/somebody/work/{self.project}",
                                      "isSidechain": self.agent is not None, **more}))
        return self

    def person(self, at):
        return self.put(at, "user", promptSource="typed", message={"role": "user", "content": "words"})

    def order(self, at):
        return self.put(at, "user", message={"role": "user", "content": "words"})

    def message(self, at):
        return self.put(at, "user", isMeta=True, message={"role": "user", "content": "words"})

    def notice(self, at):
        return self.put(at, "user", promptSource="system", origin={"kind": "task-notification"},
                        message={"role": "user", "content": "<task-notification>words</task-notification>"})

    def answer(self, at, request, block, usage=USAGE):
        message = {"id": request, "role": "assistant", "model": "claude-opus-5-6", "content": [block]}
        if usage is not None:
            message["usage"] = usage
        return self.put(at, "assistant", effort="medium", message=message)

    def says(self, at, request, usage=USAGE):
        return self.answer(at, request, {"type": "text", "text": "words"}, usage)

    def calls(self, at, request, tool, call):
        return self.answer(at, request, {"type": "tool_use", "id": call, "name": tool, "input": {}})

    def result(self, at, call):
        return self.put(at, "user", message={"role": "user", "content": [{"type": "tool_result", "tool_use_id": call, "content": "x"}]})

    def write(self, about=None):
        self.path.write_text("".join(line + "\n" for line in self.lines))
        if about:
            name, kind, call = about
            self.path.with_name(self.path.name.replace(".jsonl", ".meta.json")).write_text(
                json.dumps({"agentType": kind, "description": name, "toolUseId": call}))
        return self


def folder(name):
    one = ROOT / name / "projects"
    one.mkdir(parents=True)
    return one


def run(*words, prices=True, program="cc-past", **variables):
    words = [str(one) for one in words] + (["--prices", str(PRICES)] if prices else [])
    env = {"PATH": os.environ["PATH"], "HOME": str(HOME), "TZ": "UTC", **variables}
    out = subprocess.run([program, *words], cwd=HOME, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True)
    return out.returncode, out.stdout.replace(str(ROOT), "ROOT"), out.stderr.replace(str(ROOT), "ROOT")


def show(title, answer, only=None):
    code, out, problem = answer
    print(f"$ {title}   -> {code}")
    for name, text in (("out", out), ("err", problem)):
        for line in text.splitlines():
            if name == "err" or only is None or re.search(only, line):
                print(f"  {name}| {line[:230]}")


def head(text):
    print(f"\n=== {text}")


def a1():
    head("A1. A round of which nothing was read, with an agent whose file is closed. The agent did work in it")
    where = folder("a1")
    one = "a1000000-0000-4000-8000-000000000001"
    Lines(where, one).person(0).calls(10, "u1", "Agent", "call-a").result(10, "call-a").says(12, "u2").person(100).write()
    agent = Lines(where, one, "abc123").order(10).says(50, "u3").message(110).says(150, "u4").write(("Look", "Explore", "call-a"))
    for closed in (False, True):
        if closed:
            agent.path.chmod(0)
        code, out, problem = run("show", "a1", "--from", where, "--json")
        said = json.loads(out)
        part = lambda one: {name: one.get(name) for name in ("cost_usd", "cost_known_usd", "requests")}
        print(f"closed={closed} code={code} stderr={problem.strip()!r}")
        print("  whole   ", part(said), "unread_files", said["unread_files"], "waiting_ms", said["waiting_ms"])
        print("  by_round", [part(one) for one in said["by_round"]])
        print("  by_agent", [part(one) for one in said["by_agent"]])
        show("show", run("show", "a1", "--from", where), r"cost|round|^ +\d|waiting")
        page = ROOT / "a1.html"
        run("page", "a1", "--from", where, "--out", page)
        rounds = page.read_text().split('id="rounds"')[-1]
        print("  page, last cell of each round:", re.findall(r"<td class=\"n\">([^<]*(?:<span[^>]*>[^<]*</span>)?)</td></tr>", rounds)[:4])
    agent.path.chmod(0o600)


def a2():
    names = ["b1000000-0000-4000-8000-000000000001", "b2000000-0000-4000-8000-000000000002", "b3000000-0000-4000-8000-000000000003"]
    for title, fields in (("`type` has another name", ("kind", "timestamp")), ("`timestamp` has another name", ("type", "time"))):
        head(f"A2. Three sessions of a Claude Code to come: {title}")
        where = folder("a2-" + fields[0] + fields[1])
        for one in names:
            Lines(where, one, names=fields).person(0).calls(10, one + "u1", "Bash", "call-1").result(12, "call-1").says(20, one + "u2").write()
        for words in (["list"], ["cost", "--json"], ["show", "b1"]):
            show(" ".join(words), run(*words, "--from", where))
    head("A2. Three sessions with nothing but broken lines")
    where = folder("a2-broken")
    for one in names:
        lines = Lines(where, one)
        lines.path.write_text("this is not JSON\n" * 5)
    for words in (["list"], ["list", "--json"], ["cost"], ["show", "b1"]):
        show(" ".join(words), run(*words, "--from", where))
    head("A2. The same, beside a good one")
    Lines(where, "b9000000-0000-4000-8000-000000000009").person(0).says(10, "good").write()
    for words in (["list"], ["cost"]):
        show(" ".join(words), run(*words, "--from", where))


def a3():
    head("A3. Requests with a model and without tokens, or with tokens that have other names")
    where = folder("a3")
    Lines(where, "c1000000-0000-4000-8000-000000000001").person(0).says(10, "v1", None).says(20, "v2", None).write()
    renamed = {"input": 10, "output": 100, "cache": {"read": 1000}}
    Lines(where, "c2000000-0000-4000-8000-000000000002").person(100).says(110, "w1", renamed).write()
    for words in (["list"], ["list", "--json"], ["cost", "--by", "model"]):
        show(" ".join(words), run(*words, "--from", where))


def a4():
    head("A4. Two sessions whose ids begin with the same eight letters, and a file of one of them that is closed")
    where = folder("a4")
    ids = ["5f3c2a1b-1111-4000-8000-000000000001", "5f3c2a1b-1222-4000-8000-000000000002"]
    for one, at in zip(ids, (0, 100)):
        Lines(where, one).person(at).calls(at + 10, one + "u1", "Agent", "call-" + one).result(at + 20, "call-" + one).write()
        agent = Lines(where, one, "a1a1a1").order(at + 10).says(at + 20, one + "u2").write(("Look", "Explore", "call-" + one))
    agent.path.chmod(0)
    show("list", run("list", "--from", where))
    show("show " + ids[1][:10], run("show", ids[1][:11], "--from", where), "Session|cannot")


def lab():
    head("E. A lab whose lab.toml has a field that this version does not know, or that is not TOML, or that is not there")
    where = folder("lab")
    Lines(where, "d1000000-0000-4000-8000-000000000001").person(0).says(10, "x1").write()
    for name, text in (("newer", 'site = "here"\nwhat_comes_next = 1\n'), ("broken", 'site = \n')):
        place = ROOT / name
        place.mkdir()
        (place / "lab.toml").write_text(text)
        (place / "prices.toml").write_text(PRICES.read_text())
        show(f"cc-past --lab {name} list", run("--lab", place, "list", "--from", where, prices=False))
        show(f"cc-lab --lab {name} exp list", run("--lab", place, "exp", "list", prices=False, program="cc-lab"))
        show(f"cc-lab --lab {name} doctor", run("--lab", place, "doctor", prices=False, program="cc-lab"), "toml")
    show("cc-past --lab NOWHERE list", run("--lab", ROOT / "nowhere", "list", "--from", where, prices=False))
    show("CC_LAB_HOME= cc-past list", run("list", "--from", where, prices=False, CC_LAB_HOME=""))
    show("CC_LAB_HOME= cc-lab exp list", run("exp", "list", prices=False, program="cc-lab", CC_LAB_HOME=""))


def several():
    head("C. Which one? A session of Claude Code, and a copy that somebody called something")
    where = folder("several")
    for at, one in enumerate(("5f3c2a1b-7c1d-4e0a-9b1e-2d3c4b5a6f70", "5f3c2a1bis")):
        Lines(where, one).person(at * 100).says(at * 100 + 10, one + "y").write()
    show("list --no-names", run("list", "--from", where, "--no-names"))
    show("show 5f3c", run("show", "5f3c", "--from", where))
    show("show 5f3c --no-names", run("show", "5f3c", "--from", where, "--no-names"))


def closed():
    head("Q. The folder of the agents is closed. How many were there?")
    where = folder("closed")
    one = "e1000000-0000-4000-8000-000000000001"
    Lines(where, one).person(0).calls(10, "z1", "Agent", "call-a").result(10, "call-a").notice(100).says(110, "z2").write()
    agent = Lines(where, one, "abc123").order(10).says(100, "z3").write(("Look", "Explore", "call-a"))
    show("show, all open", run("show", "e1", "--from", where), "agents:|waiting:|cannot")
    agent.path.chmod(0)
    show("show, the file of the agent closed", run("show", "e1", "--from", where), "agents:|waiting:|cannot")
    agent.path.chmod(0o600)
    agent.path.parent.chmod(0)
    show("show, the folder closed", run("show", "e1", "--from", where), "agents:|waiting:|cannot")
    code, out, _ = run("show", "e1", "--from", where, "--json")
    said = json.loads(out)
    print("  json: agents", said["agents"], "unread_files", said["unread_files"], "waiting_ms", said["waiting_ms"])
    page = ROOT / "closed.html"
    run("page", "e1", "--from", where, "--out", page)
    print("  page:", re.findall(r"<dt>Agents</dt><dd>[^<]*</dd><dd>[^<]*</dd>", page.read_text()))
    agent.path.parent.chmod(0o700)


def many():
    head("L. A session with 6000 agents: how many rows has each table of the page?")
    where = folder("many")
    one = "f1000000-0000-4000-8000-000000000001"
    main = Lines(where, one).person(0)
    for at in range(6000):
        main.calls(1 + at / 100, f"r{at}", "Agent", f"call-{at}")
        Lines(where, one, f"{at:06x}").order(1 + at / 100).says(100, f"s{at}").write((f"Look {at}", "Explore", f"call-{at}"))
    main.write()
    page = ROOT / "many.html"
    print(run("page", "f1", "--from", where, "--out", page))
    text = page.read_text()
    print("  rows of the drawing", text.count('<tr role="row" id="t'), "rows of the table of agents", text.count('<tr id="a'), "bytes", len(text))


def lists():
    head("S. 1200 sessions: how a list says how many there are")
    where = folder("lists")
    for at in range(1200):
        one = f"{at:08x}-0000-4000-8000-000000000001"
        Lines(where, one).person(at).says(at + 1, one).write()
    code, out, _ = run("list", "--from", where)
    print("  " + out.strip().splitlines()[-1])
    code, out, _ = run("cost", "--from", where)
    print("\n".join("  " + line for line in out.strip().splitlines()))


for one in sys.argv[1:] or ["a1", "a2", "a3", "a4", "lab", "several", "closed", "many", "lists"]:
    try:
        globals()[one]()
    except Exception as problem:
        print(f"!!! {one}: {type(problem).__name__}: {problem}")
PY
python3 "$RUNNER_TEMP/cases.py"

cargo_="cargo --config .github/cargo.toml"
tests() {
  $cargo_ nextest run -p cc-past --locked --no-fail-fast --profile ci 2>&1 \
    | grep -E '^ *(Summary|FAIL|SIGABRT|TIMEOUT)|^error' | sed -E 's/\[ *[0-9.]+s\]//; s/^ +//' | sort -u | head -20
}
change() { # FILE OLD NEW
  python3 - "$@" <<'PY'
import pathlib, sys
path, old, new = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
text = path.read_text()
assert text.count(old) == 1, f"{path}: {text.count(old)} times"
path.write_text(text.replace(old, new))
PY
}
back() { git checkout --quiet -- crates; }

echo; echo "=== M1. A part that is not cli.rs looks at a variable and at the clock of this computer. Does any test see it?"
change crates/cc-past/src/time/mod.rs 'pub fn times(session: &Session) -> Option<Times> {' \
  'pub fn times(session: &Session) -> Option<Times> { let _ = (std::env::var_os("HOME"), jiff::tz::TimeZone::system(), jiff::Timestamp::now());'
tests; back

echo; echo "=== M2. A part that is not cli.rs prints. Does any test see it?"
change crates/cc-past/src/text/cost.rs 'pub fn doc(answer: &Costs, voice: &Voice) -> Doc {' \
  'pub fn doc(answer: &Costs, voice: &Voice) -> Doc { eprintln!("a line of nobody");'
tests; back

echo; echo "=== M3. The rounds go through the rule of the others. Does any test want the zero? And what does show say then?"
change crates/cc-past/src/answer/show.rs 'cost: prices.cost(requests),
        }
    });' 'cost: super::at_least(prices.cost(requests), session.unread.iter().all(|one| matches!(one.what, crate::model::Which::NameOf(_)))),
        }
    });'
tests
$cargo_ build -p cc-past --bins --locked 2>&1 | grep -E '^(error|warning)'
python3 "$RUNNER_TEMP/cases.py" a1 | grep -E 'closed|by_round'
back

echo; echo "=== M4. Which files matter for the money is written twice: only the one of say.rs changes"
change crates/cc-past/src/say.rs '!matches!(file.what, Which::NameOf(_))' '!matches!(file.what, Which::NameOf(_) | Which::Agents)'
tests; back
echo "--- and only the one of json.rs"
change crates/cc-past/src/json.rs 'matches!(one.what, Which::NameOf(_))' 'matches!(one.what, Which::NameOf(_) | Which::Agents)'
tests; back

echo; echo "=== M5. Without what nobody seems to use: answer::listed, Past::project and lab_trace::math::covered for others"
python3 - <<'PY'
import pathlib, re
def cut(path, begin, end):
    path = pathlib.Path(path)
    text = path.read_text()
    at = text.index(begin)
    path.write_text(text[:at] + text[text.index(end, at) + len(end):])
cut("crates/cc-past/src/answer/list.rs", "/// A session, as a list says it. Nothing", "\n}\n\n")
cut("crates/cc-past/src/read/mod.rs", "    /// The project of a session: the same one that", "\n    }\n\n")
for path, old, new in [("crates/cc-past/src/answer/mod.rs", "list, listed}", "list}"),
                       ("crates/lab-trace/src/math.rs", "pub fn covered", "pub(crate) fn covered")]:
    path = pathlib.Path(path)
    assert old in path.read_text()
    path.write_text(path.read_text().replace(old, new))
PY
echo "--- the programs"
$cargo_ check -p cc-past -p lab-trace -p cc-lab --bins --lib --locked 2>&1 | grep -E '^error|^warning: unused|-->' | head
echo "--- the tests"
$cargo_ check -p cc-past --tests --locked 2>&1 | grep -E '^error|-->' | sort | uniq -c | head -20
back
