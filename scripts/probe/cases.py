"""Some folders written by hand, and what cc-past says of each one, for a person to read."""
import json
import os
import subprocess
import sys
import tempfile

from world import DAY, HAIKU, HOUR, MYSTERY, OPUS, SONNET, START, World, prices_toml

TOKENS = [10, 100, 1_000, 200, 50]  # With OPUS: 0.00364
SEC = 1_000
MIDNIGHT = 14 * HOUR


def title(text):
    print(f"\n######## {text}")


def tell(world, *words, only=None, rows=None, **how):
    code, out, err = world.run(*words, **how)
    print(f"$ cc-past {' '.join(words)}   -> {code}")
    for line in out.splitlines():
        if only and line.startswith("{"):
            one = json.loads(line)
            if rows:
                for part in one[rows]:
                    print("   ", json.dumps({key: part[key] for key in only if key in part}))
                continue
            line = json.dumps({key: one[key] for key in only if key in one})
        print("   ", line)
    for line in err.splitlines():
        print("    ERR", line)


def new():
    return World(os.path.join(tempfile.mkdtemp(), "one"))


def fields():
    title("Every field, for a person to work out by hand")
    w = new()
    one = w.session("shop", "ab000001")
    log = one.main
    log.person(0).calls(10 * SEC, "r1", "Agent", "call-a").result(100 * SEC, "call-a").uses(SONNET, TOKENS).says(110 * SEC, "r2")
    log.person(200 * SEC).uses(MYSTERY, TOKENS).says(230 * SEC, "r3").uses(OPUS, TOKENS).calls(240 * SEC, "r4", "Bash", "call-b")
    log.result(250 * SEC, "call-b").uses(HAIKU, [1, 1, 100_000, 0, 0]).says(260 * SEC, "r5")
    log = one.agent("a1", "Explore", call="call-a").order(10 * SEC).uses(HAIKU, [0, 10, 100_000, 0, 0]).says(60 * SEC, "r6")
    log.uses(OPUS, TOKENS).says(90 * SEC, "r7")
    w.resumed([one], "garden", "ab000002").main.person(DAY).uses(OPUS, TOKENS).says(DAY + 10 * SEC, "r8")
    w.write()
    for words in [["list"], ["show", "ab000001"], ["cost", "--by", "day"], ["cost", "--by", "project"], ["cost", "--by", "model"],
                  ["cost", "--by", "agent"], ["compare", "ab000001", "ab000002"]]:
        tell(w, *words, "--json")
    tell(w, "list")
    tell(w, "cost", "--by", "agent")


def broken():
    title("A line that is broken, and it was an answer")
    w = new()
    log = w.session("shop", "ac000001").main
    log.person(0).says(10 * SEC, "r1").uses(OPUS, [0, 1_000_000, 0, 0, 0]).says(20 * SEC, "r2").uses(OPUS, TOKENS).says(30 * SEC, "r3")
    w.write()
    path = os.path.join(w.projects, "-home-somebody-shop", "ac000001.jsonl")
    with open(path) as file:
        lines = file.readlines()
    lines[2] = lines[2][: len(lines[2]) // 2] + "\n"
    with open(path, "w") as file:
        file.writelines(lines)
    keys = ["session", "key", "requests", "cost_usd", "cost_known_usd", "no_price", "broken_lines", "unread_files"]
    for words in [["list"], ["cost"]]:
        tell(w, *words)
        tell(w, *words, "--json", only=keys)


def clock():
    title("The clock goes back over midnight: the row of a day, and that day alone")
    w = new()
    w.session("shop", "aa000001").main.person(MIDNIGHT + 10 * SEC).says(MIDNIGHT - 10 * SEC, "r1")
    w.write()
    keys = ["key", "sessions", "requests", "cost_usd"]
    tell(w, "cost", "--json", only=keys)
    tell(w, "cost", "--json", "--until", "2026-12-01", only=keys)
    tell(w, "cost", "--json", "--since", "2026-12-02", only=keys)
    tell(w, "list", "--until", "2026-12-01")
    # The same with work on both sides: a day later the clock is right again.
    w = new()
    log = w.session("shop", "aa000002").main
    log.person(DAY + 60 * SEC).says(DAY + 120 * SEC, "r1").person(MIDNIGHT + DAY + 10 * SEC).says(MIDNIGHT + DAY - 10 * SEC, "r2")
    log.person(MIDNIGHT + DAY + 500 * SEC).says(MIDNIGHT + DAY + 600 * SEC, "r3")
    w.write()
    tell(w, "cost", "--json", only=keys)
    for day in ["2026-12-02", "2026-12-03"]:
        tell(w, "cost", "--json", "--since", day, "--until", day, only=keys)


def unread():
    title("The file of an agent cannot be read: rounds, days and models")
    w = new()
    one = w.session("shop", "bb000001")
    one.main.person(0).calls(10 * SEC, "r1", "Agent", "call-a").result(50 * SEC, "call-a").says(60 * SEC, "r2")
    one.main.person(100 * SEC).says(110 * SEC, "r3")
    one.main.person(200 * SEC)
    one.agent("a1", "Explore", call="call-a").order(10 * SEC).uses(SONNET, [0, 100_000, 0, 0, 0]).says(DAY, "r4")
    w.session("garden", "bb000002").main.person(DAY).uses(SONNET, TOKENS).says(DAY + 10 * SEC, "r5")
    w.write()
    keys = ["key", "n", "session", "sessions", "requests", "cost_usd", "cost_known_usd", "no_price", "unread_files"]
    print("--- all can be read")
    for by in ["model", "day"]:
        tell(w, "cost", "--by", by, "--json", only=keys)
    tell(w, "show", "bb000001", "--json", only=keys, rows="by_round")
    one.agents["a1"][1].closed = True
    w.write()
    print("--- the agent cannot")
    for by in ["model", "day"]:
        tell(w, "cost", "--by", by, "--json", only=keys)
        tell(w, "cost", "--by", by)
    tell(w, "show", "bb000001", "--json", only=keys)
    tell(w, "show", "bb000001", "--json", only=keys, rows="by_round")
    print("--- nothing of the first one can")
    one.main.closed = True
    w.write()
    tell(w, "cost", "--by", "model", "--json", only=keys)
    tell(w, "cost", "--by", "project", "--json", only=keys)
    tell(w, "list", "--json", only=keys)


def days_of_the_unread():
    title("The main agent cannot be read, and its days are not known")
    w = new()
    one = w.session("shop", "cc000001")
    one.main.person(0).calls(10 * SEC, "r1", "Agent", "call-a").result(50 * SEC, "call-a").says(60 * SEC, "r2")
    one.main.person(DAY).uses(OPUS, [0, 1_000_000, 0, 0, 0]).says(DAY + 10 * SEC, "r3")
    one.agent("a1", "Explore", call="call-a").order(10 * SEC).says(40 * SEC, "r4")
    w.session("garden", "cc000002").main.person(DAY).says(DAY + 10 * SEC, "r5")
    one.main.closed = True
    w.write()
    since = ["--since", "2026-12-02"]
    tell(w, "list")
    tell(w, "list", *since)
    tell(w, "cost", *since)
    tell(w, "cost", "--json", *since, only=["key", "requests", "cost_usd", "unread_files"])


def without_a_reason():
    title("A row has a + or is unknown, and nobody says why")
    w = new()
    log = w.session("shop", "dd000001").main
    log.person(0).uses(MYSTERY, TOKENS).says(10 * SEC, "r1").person(DAY).uses(OPUS, TOKENS).says(DAY + 10 * SEC, "r2")
    w.write()
    tell(w, "list")
    tell(w, "list", "--since", "2026-12-02")
    w = new()
    old = w.session("shop", "dd000002")
    old.main.person(0).uses(MYSTERY, TOKENS).says(10 * SEC, "r1")
    w.resumed([old], "garden", "dd000003").main.person(DAY).uses(OPUS, TOKENS).says(DAY + 10 * SEC, "r2")
    w.write()
    tell(w, "list", "--limit", "1")
    tell(w, "list", "--project", "garden")


def copies():
    title("Copies: a chain, two at once, another project, and a tie")
    keys = ["session", "key", "project", "sessions", "requests", "cost_usd", "working_ms"]
    print("--- the second one did something that asked nobody for anything, and the third one copied it")
    w = new()
    a = w.session("shop", "ee000001")
    a.main.person(0).says(10 * SEC, "r1")
    b = w.resumed([a], "shop", "ee000002")
    b.main.person(DAY).uses("<synthetic>", [0] * 5).says(DAY + 30 * SEC, "e1")
    c = w.resumed([b], "shop", "ee000003")
    c.main.person(2 * DAY).uses(OPUS, TOKENS).says(2 * DAY + 10 * SEC, "r2")
    w.write()
    tell(w, "list", "--json", "--since", "2026-12-02", "--until", "2026-12-02", only=keys)

    print("--- a copy that did nothing else, in another project, with a smaller id")
    for ids in [("ee000005", "ee000004"), ("ee000004", "ee000005")]:
        w = new()
        a = w.session("shop", ids[0])
        a.main.person(0).says(10 * SEC, "r1")
        w.resumed([a], "garden", ids[1])
        w.write()
        tell(w, "cost", "--by", "project", "--json", only=keys)
        tell(w, "list", "--json", "--until", "2026-12-01", only=keys)

    print("--- the old one goes on after the one that began with it has ended")
    w = new()
    a = w.session("shop", "ee000006")
    a.main.person(0).says(10 * SEC, "r1")
    w.resumed([a], "garden", "ee000007").main.person(DAY).says(DAY + 10 * SEC, "r2")
    a.main.person(2 * DAY).says(2 * DAY + 10 * SEC, "r3")
    w.write()
    tell(w, "cost", "--by", "project", "--json", only=keys)
    tell(w, "list", "--json", "--until", "2026-12-01", only=keys)

    print("--- an agent of the old one goes on in the background after the new one has ended")
    w = new()
    a = w.session("shop", "ee00000f")
    a.main.person(0).calls(10 * SEC, "r1", "Agent", "call-a").result(11 * SEC, "call-a").says(12 * SEC, "r2")
    w.resumed([a], "garden", "ee00000e").main.person(100 * SEC).says(110 * SEC, "r4")
    a.agent("a1", "Explore", call="call-a").order(10 * SEC).says(5_000 * SEC, "r3")
    w.write()
    tell(w, "cost", "--by", "project", "--json", only=keys)

    print("--- the time and the money of a total")
    w = new()
    a = w.session("shop", "ee000008")
    a.main.person(0).says(1000 * SEC, "r1")
    w.resumed([a], "garden", "ee000009").main.person(DAY).says(DAY + 10 * SEC, "r2")
    w.write()
    tell(w, "list")
    tell(w, "list", "--project", "garden")
    tell(w, "list", "--project", "shop")

    print("--- it goes on from another folder, and the lines that were copied still say the old one")
    w = new()
    a = w.session("shop", "ee00000b")
    a.main.person(0).says(10 * SEC, "r1")
    b = w.resumed([a], "garden", "ee00000c", same_cwd=True)
    b.main.person(DAY).uses(OPUS, [0, 1_000_000, 0, 0, 0]).says(DAY + 10 * SEC, "r2")
    w.write()
    tell(w, "cost", "--by", "project", "--json", only=keys)
    tell(w, "list", "--json", only=keys)
    tell(w, "list", "--project", "garden")

    print("--- the last line of a day is just at midnight")
    w = new()
    w.session("shop", "ee00000d").main.person(MIDNIGHT - 60 * SEC).says(MIDNIGHT, "r1")
    w.write()
    tell(w, "cost", "--json", only=keys)
    tell(w, "cost", "--json", "--since", "2026-12-02", only=keys)
    tell(w, "cost", "--json", "--until", "2026-12-01", only=keys)

    print("--- the same file in two folders")
    w = new()
    a = w.session("shop", "ee00000a")
    a.main.person(0).says(10 * SEC, "r1")
    w.resumed([a], "shop", "ee00000a", folder="-home-somebody-shop-copy")
    w.write()
    tell(w, "list")
    tell(w, "cost")


def tables():
    title("Tables of prices")
    w = new()
    w.session("shop", "ff000001").main.person(0).says(10 * SEC, "r1")
    w.write()
    file = os.path.join(w.place, "other.toml")
    good = "input = 4\noutput = 20\ncache_read = 0.2\ncache_write_5m = 5\ncache_write_1h = 8\n"
    long = "over = 100\n" + good

    def look(what, text):
        with open(file, "wb") as out:
            out.write(text if isinstance(text, bytes) else text.encode())
        code, out, err = w.run("list", "--json", "--prices", file, prices=False)
        answer = json.loads(out)["cost_usd"] if out else None
        print(f"{what}\n     -> {code} {answer} {err.strip()}")

    look("another kind of table, with an `input`", "[client-acme-lawsuit]\ninput = 2\noutput = 2\nhours = 7\n")
    look("a list of prices of something else", "[Garden-of-Ana]\ninput = 120.0\n")
    look("the same, with a space", "['Garden of Ana']\ninput = 120.0\n")
    look("a key that looks like nothing", "[AKIDEXAMPLEEXAMPLE12]\noutput = 1\n")
    look("inside of long", f"[secret-plan]\n{good}[secret-plan.long]\nover = 7\n")
    look("a name with 101 letters", f"[{'m' * 101}]\ninput = 1\n")
    look("a name with a point and without quotes", f"[claude-3.5-sonnet]\n{good}")
    look("a name with a point and with quotes", f"['claude-3.5-sonnet']\n{good}")
    look("written in one line", "claude-opus-5-6 = { input = 4, output = 20, cache_read = 0.2, cache_write_5m = 5, cache_write_1h = 8 }\n")
    look("a key at the top", f"updated = 2026-12-26\n[claude-opus-5-6]\n{good}")
    look("with the mark of Windows at the beginning", b"\xef\xbb\xbf" + f"[claude-opus-5-6]\r\n{good}".encode())
    look("with two bytes for each letter", f"[claude-opus-5-6]\n{good}".encode("utf-16"))
    look("a letter of another time", f"[claude-opus-5-6]\n{good}# a\xf1o".encode("latin-1"))
    look("a second price without the first", f"[claude-opus-5-6.long]\n{long}")
    look("a limit of 0", f"[claude-opus-5-6]\n{good}[claude-opus-5-6.long]\n{long.replace('100', '0')}")
    look("a limit that is a float", f"[claude-opus-5-6]\n{good}[claude-opus-5-6.long]\n{long.replace('100', '100.0')}")
    look("a million dollars", f"[claude-opus-5-6]\n{good.replace('input = 4', 'input = 1e6')}")
    look("a million dollars and one", f"[claude-opus-5-6]\n{good.replace('input = 4', 'input = 1000001')}")
    look("minus zero", f"[claude-opus-5-6]\ninput = -0.0\noutput = -0.0\ncache_read = -0.0\ncache_write_5m = -0.0\ncache_write_1h = -0.0\n")
    look("two that are wrong", f"[z-one]\ninput = 1\n[a-one]\ninput = 1\n")
    look("nothing", "")
    look("only a table without anything", "[claude-opus-5-6]\n")
    look("a file of JSON", '{"token": "hunter2hunter2"}\n')
    look("the variables of somebody", 'API_KEY="hunter2hunter2"\n')
    look("more than a million of bytes, that ends in the middle of a letter", ("\u00f1" * ((1 << 19) + 4)).encode()[1:])
    look("lists inside of lists", "a = " + "[" * 400_000)
    look("a name with a lot of points", "a" + ".a" * 400_000 + " = 1\n")
    look("a table with a lot of points", "[a" + ".a" * 400_000 + "]\n")
    look("a model with a lot of points inside", f"[claude-opus-5-6]\n{good}b" + ".a" * 400_000 + " = 1\n")
    look("tables inside of tables", "a = " + "{ a = " * 100_000)
    look("a second price that is called another way", f"[claude-opus-5-6]\n{good}[claude-opus-5-6.large]\n{long}".replace("over = 100\ninput = 4", "over = 100\ninput = 40"))
    look("the same, as it is called", f"[claude-opus-5-6]\n{good}[claude-opus-5-6.long]\n{long}".replace("over = 100\ninput = 4", "over = 100\ninput = 40"))
    for what, path in [("a folder", w.place), ("nothing there", w.place + "/nothing"), ("zeros without end", "/dev/zero")]:
        code, out, err = w.run("list", "--prices", path, prices=False)
        print(f"{what}\n     -> {code} {err.strip()}")
    os.chmod(file, 0)
    code, out, err = w.run("list", "--prices", file, prices=False)
    print(f"a file that is not for us\n     -> {code} {err.strip()}")
    done = subprocess.run(["bash", "-c", f"cc-past list --json --from '{w.projects}' --prices <(cat '{w.place}/prices.toml')"],
                          capture_output=True, text=True)
    print(f"through a pipe\n     -> {done.returncode} {json.loads(done.stdout)['cost_usd'] if done.stdout else None} {done.stderr.strip()}")


def odd():
    title("Odd things")
    keys = ["key", "session", "project", "sessions", "requests", "cost_usd", "cost_known_usd", "no_price", "unread_files"]
    w = new()
    log = w.session("shop", "0a000001").main
    log.person(0).uses(OPUS, [2**64 - 1] * 5).says(10 * SEC, "r1").says(20 * SEC, "r2").uses(HAIKU, [2**64 - 1] * 5).says(30 * SEC, "r3")
    log.uses("a|b\n\u001b[31m c", TOKENS).says(40 * SEC, "r4").uses("z" * 300, TOKENS).says(50 * SEC, "r5").uses("b-model", TOKENS)
    log.says(60 * SEC, "r6")
    w.write()
    tell(w, "cost", "--by", "model")
    tell(w, "cost", "--by", "model", "--json", only=keys)
    tell(w, "list")
    print("--- a type of agent that is called main, one without type, and one that did nothing")
    w = new()
    one = w.session("shop", "0a000002")
    one.main.person(0).says(10 * SEC, "r1")
    one.agent("a1", "main").order(1 * SEC).says(5 * SEC, "r2")
    one.agent("a2", known=False).order(1 * SEC).says(5 * SEC, "r3")
    one.agent("a3").order(1 * SEC)
    w.session("garden", "0a000003").main.person(100 * SEC)
    w.write()
    tell(w, "cost", "--by", "agent", "--json", only=keys)
    tell(w, "cost", "--by", "agent")
    tell(w, "cost", "--by", "project")
    tell(w, "list")
    tell(w, "list", "--project", "")
    tell(w, "compare", "0a000002", "0a000003")
    print("--- without any prices")
    tell(w, "cost", "--by", "agent", prices=False)
    tell(w, "list", prices=False)
    print("--- a folder with some of the agents cannot be opened")
    w.write()
    inside = os.path.join(w.projects, "-home-somebody-shop", "0a000002", "subagents")
    os.chmod(inside, 0)
    tell(w, "cost", "--by", "agent")
    tell(w, "list", "--json", only=keys)
    os.chmod(inside, 0o755)


def main():
    every = [fields, broken, clock, unread, days_of_the_unread, without_a_reason, copies, tables, odd]
    for case in [case for case in every if len(sys.argv) == 1 or case.__name__ in sys.argv]:
        try:
            case()
        except Exception as problem:
            print(f"!!!! {case.__name__}: {type(problem).__name__}: {problem}")


if __name__ == "__main__":
    main()
