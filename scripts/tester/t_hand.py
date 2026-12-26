"""Two sessions whose numbers were worked out by hand, on paper, from the words of the request.

The first one goes on while the clock of Madrid changes from summer to winter (2026-10-25, 01:00 UTC). Seconds:

    main  M0  W2 W4(Bash t1) A10(t1)  W12(Agent t2) W13(Agent t3)  A31(t2) A52(t3)  W55
          M60 W61(Bash t4)  M65 A70(t4 failed) W72(Agent t5) A72.5(t5) W74   N701 W705   M900
    x     T12.5 W15(Read) A18 W30            launched by t2
    y     T13.5 W16(Agent ty1) A48 W51       launched by t3
    w     T17 W20(Bash) A44 W47              launched by ty1 of y
    z     T73 W100(Bash, never ends) W400  M600 W700     launched by t5, behind

Stretches: main 0-55, 60-61, 65-74, 701-705 = 69. x 17.5. y 37.5. w 30. z 327 + 100 = 427.
At least one: 55 + 1 + (65 to 400) 335 + 100 + 4 = 495. From 0 to 705, so it waited 210.
"""

from kit import *

part("a session by hand, while the clock changes")
BASE = moment("2026-10-25T00:50:00Z")
ONE = "a1a10000-0000-4000-8000-000000000001"
world = World()
main = File(BASE)
main.person(0)
main.wrote(2, "msg_1", tokens=(1000, 1, 3000, 4000, 5000))
main.wrote(4, "msg_1", tokens=(1000, 2000, 3000, 4000, 5000), tool=("t1", "Bash"))
main.result(10, "t1")
main.wrote(12, "msg_2", tokens=(10, 20, 0, 30, 0), tool=("t2", "Agent"), inner=False)
main.wrote(13, "msg_2", tokens=(10, 20, 0, 30, 0), tool=("t3", "Agent"), inner=False)
main.result(31, "t2").result(52, "t3")
main.wrote(55, "msg_3", tokens=(0, 100, 1000, 0, 0))
main.person(60, "queued")
main.wrote(61, "msg_4", tokens=(0, 50, 0, 0, 0), tool=("t4", "Bash"))
main.person(65)
main.result(70, "t4", failed=True)
main.wrote(72, "msg_5", tokens=(100, 0, 0, 0, 0), tool=("t5", "Agent"))
main.result(72.5, "t5")
main.wrote(74, "msg_6", tokens=(0, 10, 0, 0, 0))
main.notice(701)
main.wrote(705, "msg_7", NEXT, (7, 7, 0, 0, 0))
main.person(900, "sdk")
world.session(ONE, main)
x = File(BASE, "aa01").task(12.5).wrote(15, "msg_x1", HAIKU, (1000, 0, 0, 0, 0), ("tx1", "Read")).result(18, "tx1").wrote(30, "msg_x2", HAIKU, (0, 1000, 0, 0, 0))
y = File(BASE, "bb02").task(13.5).wrote(16, "msg_y1", OPUS, (0, 0, 0, 0, 1000), ("ty1", "Agent")).result(48, "ty1").wrote(51, "msg_y2", OPUS, (0, 0, 10000, 0, 0))
w = File(BASE, "cc03").task(17).wrote(20, "msg_w1", HAIKU, (0, 0, 10000, 0, 0), ("tw1", "Bash")).result(44, "tw1").wrote(47, "msg_w2", HAIKU, (0, 0, 0, 800, 0))
z = File(BASE, "dd04").task(73).wrote(100, "msg_z1", OPUS, (0, 1000, 0, 0, 0), ("tz1", "Bash")).wrote(400, "msg_z2", OPUS, (1000, 0, 0, 0, 0))
z.later(600).wrote(700, "msg_z3", OPUS, (0, 0, 0, 0, 125))
world.agent(ONE, "aa01", x, meta("zqname x", "t2", "Explore"))
world.agent(ONE, "bb02", y, meta("zqname y", "t3"))
world.agent(ONE, "cc03", w, meta("zqname w", "ty1", "Explore", "bb02"))
world.agent(ONE, "dd04", z, meta("zqname z", "t5"))

at = lambda s: stamp(BASE + round(s * 1000))
shown = world.json("show", "a1a1")[0]
wanted = {
    "session": ONE, "project": "zqname-shop", "started": at(0), "ended": at(705), "elapsed_ms": 705_000, "working_ms": 495_000,
    "waiting_ms": 210_000, "rounds": 4, "agents": 4, "requests": 16,
    "tokens": {"input": 3117, "output": 4187, "cache_read": 24000, "cache_write_5m": 4830, "cache_write_1h": 6125},
    "cost_usd": None, "cost_known_usd": 0.15199, "no_price": [NEXT], "broken_lines": 0,
}
for field, want in wanted.items():
    eq(f"show {field}", shown.get(field, "it is not there"), want)
row = world.json("list")[0]
for field, want in wanted.items():
    eq(f"list {field}", row.get(field, "it is not there"), want)
rounds = [(1, at(0), at(60), 55_000, 9), (2, at(60), at(65), 1_000, 1), (3, at(65), at(900), 439_000, 6), (4, at(900), at(900), 0, 0)]
eq("rounds", [(r["n"], r["started"], r["ended"], r["working_ms"], r["requests"]) for r in shown["by_round"]], rounds)
# 1: msg_1 .1046, msg_2 .00059, msg_3 .0022, x .006, y .010, w .002. 2: msg_4. 3: one has no price. 4: nothing was asked.
eq("cost of the rounds", [r["cost_usd"] for r in shown["by_round"]], [0.12539, 0.001, None, 0])
agents = [
    ("main", None, "main", None, 4, 69_000, 7, 5, None), ("aa01", "zqname x", "Explore", "main", 1, 17_500, 2, 1, 0.006),
    ("bb02", "zqname y", "general-purpose", "main", 1, 37_500, 2, 1, 0.010), ("cc03", "zqname w", "Explore", "bb02", 1, 30_000, 2, 1, 0.002),
    ("dd04", "zqname z", "general-purpose", "main", 2, 427_000, 3, 1, 0.025)]
eq("agents", [tuple(a[k] for k in ("agent", "name", "type", "parent", "stretches", "working_ms", "requests", "tools", "cost_usd")) for a in shown["by_agent"]], agents)
eq("models of main", shown["by_agent"][0]["models"], [OPUS, NEXT])
eq("when z", [shown["by_agent"][4][k] for k in ("started", "ended")], [at(73), at(700)])
tools = [("Agent", 4, 0, 0, 90_500, 39_000), ("Bash", 4, 1, 1, 39_000, 24_000), ("Read", 1, 0, 0, 3_000, 3_000)]
eq("tools", [tuple(t[k] for k in ("tool", "calls", "failed", "unfinished", "total_ms", "longest_ms")) for t in shown["by_tool"]], tools)
eq("tools by the clock", [t["busy_ms"] for t in shown["by_tool"]], [40_500, 39_000, 3_000])
eq("at once", shown["at_once"], {"most": 4, "ms": {"0": 210_000, "1": 455_500, "2": 6_000, "3": 20_500, "4": 13_000}})
path = [("main", 0, 13), ("bb02", 13, 3), ("cc03", 16, 32), ("bb02", 48, 4), ("main", 52, 3), ("main", 60, 1), ("main", 65, 9), ("dd04", 74, 326), ("dd04", 600, 100), ("main", 701, 4)]
eq("path", [(p["agent"], p["started"], p["ms"]) for p in shown["path"]], [(who, at(s), ms * 1000) for who, s, ms in path])

part("the same session on the screen, with the clock of Madrid")
look("show", world.ask("show", "a1a1", TZ="Europe/Madrid"))

part("midnight, on the day that has 25 hours")
TWO = "b2b20000-0000-4000-8000-000000000002"
moments = ["2026-10-24T21:59:59.999Z", "2026-10-24T22:00:00.000Z", "2026-10-25T22:59:59.999Z", "2026-10-25T23:00:00.000Z"]
day = World()
file = File(moment(moments[0]) - 5000)
file.person(0)
for n, text in enumerate(moments):
    file.wrote((moment(text) - file.base) / 1000, f"msg_{n}", tokens=(10 ** n, 0, 0, 0, 0))
day.session(TWO, file)
madrid = {"TZ": "Europe/Madrid"}
groups = [(g["key"], g["requests"], g["tokens"]["input"]) for g in day.json("cost", "--by", "day", **madrid)]
eq("days of Madrid", groups, [("2026-10-26", 1, 1000), ("2026-10-25", 2, 110), ("2026-10-24", 1, 1)])
some = [(g["key"], g["requests"]) for g in day.json("cost", "--since", "2026-10-25", "--until", "2026-10-25", **madrid)]
eq("only the day of 25 hours", some, [("2026-10-25", 2)])
eq("days of UTC", [(g["key"], g["requests"]) for g in day.json("cost", TZ="UTC")], [("2026-10-25", 2), ("2026-10-24", 2)])
look("cost by day", day.ask("cost", **madrid))

part("a session that was taken up again: what is in both counts once")
again = World()
old = File(T0).person(0).wrote(10, "msg_1", tokens=(1_000_000, 0, 0, 0, 0)).person(20).wrote(30, "msg_2", tokens=(0, 100_000, 0, 0, 0))
copy = File(T0)
copy.lines = list(old.lines)
copy.person(3600).wrote(3610, "msg_3", tokens=(500_000, 0, 0, 0, 0))
again.session("11110000-0000-4000-8000-000000000001", old)
again.session("22220000-0000-4000-8000-000000000002", copy)
eq("each one alone", [(r["session"][:4], r["requests"], r["cost_usd"], r["rounds"]) for r in again.json("list")], [("2222", 3, 8.0, 3), ("1111", 2, 6.0, 2)])
eq("both together", [(g["key"], g["requests"], g["cost_usd"], g["sessions"]) for g in again.json("cost", "--by", "project")], [("zqname-shop", 3, 8.0, 2)])
eq("only the newest", [(g["key"], g["requests"], g["cost_usd"], g["sessions"]) for g in again.json("cost", "--by", "project", "--limit", "1")], [("zqname-shop", 3, 8.0, 1)])
both = again.json("compare", "1111", "2222")[0]
eq("compare", [both["difference"][k] for k in ("elapsed_ms", "working_ms", "waiting_ms", "rounds", "requests", "cost_usd")], [3_580_000, 10_000, 3_570_000, 1, 1, 2.0])
done()
