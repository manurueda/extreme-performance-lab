"""What somebody meets who uses it every day."""

import unicodedata

from kit import *

DAY = 86_400_000


def small(base, id, cwd="/home/ana/zqsaid/zqname-shop"):
    return File(base, cwd=cwd).person(0).wrote(60, f"{id}_1", tokens=(1000, 1000, 0, 0, 0))


part("a session of a month ago, that was taken up again today")
world = World()
now = T0 + 40 * DAY
old = small(T0, "old")
world.session("0d000000-0000-4000-8000-000000000001", old)
for n in range(25):
    world.session(f"{n + 16:08x}-0000-4000-8000-000000000001", small(now - (25 - n) * 3_600_000, f"m{n}"))
again = File(T0)
again.lines = list(old.lines)
again.base = now
again.person(0).wrote(1800, "today_1", tokens=(1_000_000, 0, 0, 0, 0))
world.session("ffffffff-0000-4000-8000-000000000001", again)
look("list", world.ask("list"))
row = next(n for n, r in enumerate(world.json("list")) if r["session"].startswith("ffffffff"))
print(f"  the session that somebody has just closed is number {row + 1} of 27: `list` does not show it" if row >= 20 else f"  it is number {row + 1}")
look("list --limit 1", world.ask("list", "--limit", "1"))
look("cost --limit 1", world.ask("cost", "--limit", "1", "--by", "project"))
look("since today", world.ask("list", "--since", stamp(now)[:10], "--limit", "2"))

part("the end of a year, and years apart")
world = World()
eve = moment("2026-12-31T22:59:30Z")
world.session("aaaa1111-0000-4000-8000-000000000001", File(eve).person(0).wrote(20, "e1").person(40).wrote(90, "e2", tokens=(5, 5, 5, 5, 5)))
world.session("bbbb1111-0000-4000-8000-000000000001", small(moment("2025-12-31T23:30:00Z"), "f"))
for words in (["list"], ["show", "aaaa"], ["cost"], ["compare", "aaaa", "bbbb"], ["list", "--since", "2027-01-01"]):
    look(" ".join(words) + ", Madrid", world.ask(*words, TZ="Europe/Madrid"))

part("many sessions")
world = World()
for n in range(2345):
    world.session(f"{n * 7919 % 4294967296:08x}-0000-4000-8000-{n:012x}", small(T0 + n * 60_000, f"m{n}", f"/home/ana/zqname-{n % 60}"))
code, out, err = world.ask("list")
print("\n".join("  | " + line for line in out.splitlines()[-10:]))
eq("the json has all of them", len(world.json("list")), 2345)
code, out, err = world.ask("cost", "--by", "project")
print("\n".join("  | " + line for line in out.splitlines()[-6:]))

part("an accent that is written in two ways")
world = World()
for n, form in enumerate(("NFC", "NFD")):
    world.session(f"{n}{n}{n}{n}0000-0000-4000-8000-000000000001", small(T0 + n, form, "/home/ana/" + unicodedata.normalize(form, "zqname-café")))
for form in ("NFC", "NFD"):
    code, out, err = world.ask("list", "--json", "--project", unicodedata.normalize(form, "café"))
    print(f"  --project café in {form}: {len(out.splitlines())} of 2 sessions")
print("  cost --by project:", [(g["key"], g["sessions"]) for g in world.json("cost", "--by", "project")])

part("files of agents that nobody reads")
world = World()
A = "aaaa1111-0000-4000-8000-000000000001"
world.session(A, small(T0, "m"))
agent = lambda id, base=T0: File(base, id).task(3).wrote(8, f"msg_{id}", tokens=(1_000_000, 0, 0, 0, 0))
for id in ("a1b2c3", "side_question-1a2b", "researcher@team", "a.b", "con espacio", "x" * 129):
    world.agent(A, id, agent(id), meta("zqname", None))
world.write(os.path.join(world.project, A, "subagents", "more", "agent-a9.jsonl"), agent("a9").text())
row = world.json("show", A)[0]
print("  of 7 files it has", row["agents"], [a["agent"] for a in row["by_agent"]], "unread", row["unread_files"], "cost", row["cost_usd"], "stderr", world.ask("show", A)[2].strip())
world.agent("bbbb1111-0000-4000-8000-000000000001", "a7", agent("a7"), meta("zqname", None))
print("  agents of a session whose own file is gone:", len(world.json("list")), "session,", [(g["key"], g["requests"]) for g in world.json("cost", "--by", "agent")], repr(world.ask("list")[2]))

part("what a filter leaves out and what is said")
world = World()
world.session("aaaa1111-0000-4000-8000-000000000001", small(T0, "a", "/home/ana/zqname-good"))
world.session("bbbb1111-0000-4000-8000-000000000001", small(T0 + 1000, "b", "/home/ana/zqname-bad").raw("broken").raw("broken too"))
look("only the good one", world.ask("list", "--project", "good"))
look("its cost", world.ask("cost", "--project", "good", "--by", "project"))

part("the help")
for words in (["--help"], ["list", "--help"], ["cost", "--help"], ["page", "--help"]):
    look(" ".join(words), world.ask(*words))
done()
