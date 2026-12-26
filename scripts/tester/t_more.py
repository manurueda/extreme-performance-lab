"""What was left: ids that do not look like the ones of Anthropic, and numbers and days that make no sense."""

from kit import *

A, B = "aaaa1111-0000-4000-8000-000000000001", "bbbb2222-0000-4000-8000-000000000002"

part("the id of a request, and the one of a tool")
for id in ("msg_01AbC", "msg_bdrk_01x", "chatcmpl-9x", "gen-17/abc", "resp_YWJj=", "a+b", "call|1", "with a space", "ñ", "x" * 128, "x" * 129, 7, None):
    world = World()
    file = File().person(0)
    file.wrote(5, id, tokens=(1000, 1000, 0, 0, 0), tool=(id if isinstance(id, str) else "t1", "Bash")).result(9, id if isinstance(id, str) else "t1")
    world.session(A, file)
    code, out, err = world.ask("show", A, "--json")
    row = json.loads(out)
    said = id if not isinstance(id, str) or len(id) < 40 else f"{len(id)} letters"
    print(f"  {said!r}: requests {row['requests']}, output {row['tokens']['output']}, cost {row['cost_usd']}, calls {sum(t['calls'] for t in row['by_tool'])}, broken {row['broken_lines']}, said {err.strip()!r}")

part("days and numbers that make no sense")
world = World()
world.session(A, File(moment("2026-12-01T23:50:00Z")).person(0).wrote(1200, "m1", tokens=(1, 1, 1, 1, 1)))
for words in (["--since", "2026-12-02", "--until", "2026-12-01"], ["--limit", "0"], ["--limit", "-1"], ["--limit", "99999999999999999999"], ["--limit", "4000000000"], ["--limit", "1.5"], ["--limit", ""], ["--project", ""], ["--project", " "],
              ["--since", "2026-12-01", "--since", "2026-12-02"], ["--by", "week"], ["--by", "Day"]):
    code, out, err = world.ask("cost" if "--by" in words else "list", *words, "--json")
    print(f"  {words}: {code} {len(out.splitlines())} lines {err.strip().splitlines()[:1]}")

done()
