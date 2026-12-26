#!/usr/bin/env python3
"""Small sessions whose numbers somebody worked out with a pencil. Each one in a folder of its own."""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gen import World, Session, at, iso, HOME, HOUR

D = "2026-12-01T"


def T(text):
    return at(D + text)


def sid(n, k=1):
    return f"{n:02d}{k:02d}0000-0000-4000-a000-0000000000{n:02d}"


def one(root, n, name, build, cwd=f"{HOME}/zq900002/shop-pj01", shuffle=False):
    w = World(os.path.join(root, name), 1000 + n)
    w.no_noise = True
    build(w, lambda k=1, c=cwd: Session(w, c, T("10:00:00"), ident=sid(n, k)))
    for s in w.sessions:
        s.write(shuffle)
    return w


U = lambda a, i=10, o=100, r=1000, f=0, h=0: a.usage(i, o, r, f, h)


def say(a, *when, u=None, mid=None, model=None, tools=()):
    blocks = [a.thinking() for _ in when[1:]] + [a.text()]
    return a.answer(list(when), blocks, u or U(a), mid=mid, model=model, stop="end_turn")


def use(a, when, *names, u=None, model=None, behind=False):
    """A request that uses tools, each with its time: gives the ids."""
    ids, blocks, times = [], [], []
    for k, n in enumerate(names):
        i, b = a.tool(n, {"run_in_background": behind} if n == "Agent" else None)
        ids.append(i)
        blocks.append(b)
        times.append(when[k] if isinstance(when, list) else when)
    a.answer(times, blocks, u or U(a), model=model)
    return ids


def h01(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    say(m, T("10:00:05"), T("10:00:06.500"), u=U(m, 12, 340, 18000, 400, 500))


def h02(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"))
    m.person(T("10:05:00")); say(m, T("10:05:20"))


def h03(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    m.person(T("10:01:00")); say(m, T("10:01:30"))


def h04(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    a, b = use(m, T("10:00:10"), "Agent", "Agent")
    A = s.sub(name="A nm900001", use=a, ident="aaaa000000000001"); B = s.sub(name="B nm900002", use=b, ident="bbbb000000000002")
    A.errand(T("10:00:11")); say(A, T("10:00:41"))
    B.errand(T("10:00:12")); say(B, T("10:01:12"))
    m.result(T("10:00:42"), [a]); m.result(T("10:01:13"), [b])
    say(m, T("10:01:23"))


def h05(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    a, b = use(m, T("10:00:10"), "Agent", "Agent", behind=True)
    m.result(T("10:00:11"), [a]); m.result(T("10:00:11"), [b])
    say(m, T("10:00:20"))
    A = s.sub(name="A nm900001", use=a, ident="aaaa000000000001"); B = s.sub(name="B nm900002", use=b, ident="bbbb000000000002")
    A.errand(T("10:00:12")); say(A, T("10:00:50"))
    B.errand(T("10:00:12")); say(B, T("10:02:00"))
    m.notice(T("10:00:51")); say(m, T("10:00:55"))
    m.notice(T("10:02:01")); say(m, T("10:02:11"))


def h06(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    (a,) = use(m, T("10:00:05"), "Agent")
    A = s.sub(name="A nm900001", use=a, ident="aaaa000000000001")
    A.errand(T("10:00:06"))
    c, d = use(A, T("10:00:16"), "Agent", "Agent")
    C = s.sub(name="C nm900003", use=c, parent=A, ident="cccc000000000003"); E = s.sub(name="D nm900004", use=d, parent=A, ident="dddd000000000004")
    C.errand(T("10:00:17")); say(C, T("10:00:37"))
    E.errand(T("10:00:17")); say(E, T("10:01:17"))
    A.result(T("10:00:38"), [c]); A.result(T("10:01:18"), [d])
    say(A, T("10:01:28"))
    m.result(T("10:01:29"), [a]); say(m, T("10:01:34"))


def h07(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    (a,) = use(m, T("10:00:05"), "Agent")
    A = s.sub(name="A nm900001", use=a, ident="aaaa000000000001")
    A.errand(T("10:00:06")); say(A, T("10:00:26"))
    m.result(T("10:00:27"), [a]); say(m, T("10:00:30"))
    A.later(T("12:00:00")); say(A, T("12:00:40"))
    A.later(T("12:05:00"))


def h08(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00")); m.failed_api(T("10:00:02"))


def h09(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"))
    m.slash(T("10:01:00")); m.compact(T("10:02:00"))
    o = m.base("user", T("10:02:30")); o["isMeta"] = True
    o["message"] = {"role": "user", "content": "<system-reminder>" + w.secret("reminder")}
    m.put(T("10:02:30"), o)
    m.person(T("10:03:00"))
    (a,) = use(m, T("10:03:05"), "Bash")
    m.result(T("10:03:06"), [a], failed=[a]); m.interrupt(T("10:03:07"))
    m.person(T("10:04:00")); say(m, T("10:04:05"))


def h10(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    blocks = [m.thinking(), m.text(), m.text()]
    m.answer([T("10:00:01"), T("10:00:02"), T("10:00:03")], blocks, [m.usage(10, 1, 100, 0, 0), m.usage(10, 1, 100, 0, 0), m.usage(10, 500, 100, 20, 30)], stop="end_turn")


def h11(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    m.put(T("10:00:01"), b"this is not json " + w.secret("broken").encode() + b"\n")
    (a,) = use(m, T("10:00:05"), "Agent")
    m.put(T("10:00:06"), b'{"type":"assistant","timestamp":"2026-12-01T10:00:06.000Z","message":{"content":"' + w.secret("cut").encode() + b"\n")
    m.put(T("10:00:07"), b"\xff\xfe\x00\x01 " + w.secret("bytes").encode() + b"\n")
    A = s.sub(name="A nm900001", use=a, ident="aaaa000000000001")
    A.errand(T("10:00:06"))
    A.put(T("10:00:07"), b'{"a":' + w.secret("broken").encode() + b"\n")
    say(A, T("10:00:26"))
    A.put(T("10:00:30"), b'{"type":"assistant","message":{"content":[{"type":"text","text":"' + w.secret("half").encode())
    m.result(T("10:00:27"), [a]); say(m, T("10:00:30"))
    m.put(T("10:00:31"), b'{"type":"user","timestamp":"2026-12-01T10:0' + w.secret("half").encode())


def h12(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"), u=U(m, 0, 1000, 0))
    m.person(T("10:01:00")); say(m, T("10:01:10"), u=U(m, 0, 1000, 0), model="claude-nova-9")


def h14(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"))
    (a,) = use(m, T("10:00:12"), "Bash")
    m.result(T("09:00:20"), [a]); say(m, T("09:00:30"))
    m.person(T("09:05:00")); say(m, T("09:05:10"))


def h15(w, S):
    s = S(1); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"), u=U(m, 0, 1000, 0))
    m.person(T("10:05:00")); say(m, T("10:05:20"), u=U(m, 0, 1000, 0))
    q = S(2)
    for when, _, o in m.lines:
        o = dict(o); o["sessionId"] = q.id; q.main.put(when, o)
    q.main.person(T("11:00:00")); say(q.main, T("11:00:30"), u=U(m, 0, 3000, 0))


def h16(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    b1, b2, r1 = use(m, [T("10:00:02"), T("10:00:02"), T("10:00:03")], "Bash", "Bash", "Read")
    m.result(T("10:00:05"), [b1, r1], failed=[r1])


def h17(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"))
    m.peer(T("10:10:00")); say(m, T("10:10:05"))


def h18(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"), u=m.usage(0, 0, 0, 900, 0, split=False))


def h19(w, S):
    s = S(); m = s.main
    m.person(T("22:50:00")); say(m, T("22:55:00"), u=U(m, 0, 1000, 0))
    m.person(T("23:04:00")); say(m, T("23:05:00"), u=U(m, 0, 2000, 0))


def h20(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"))
    s.cwd = f"{HOME}/zq900002/shop-pj01/crates/core-pj77"
    m.person(T("10:05:00")); say(m, T("10:05:20")); m.person(T("10:06:00")); say(m, T("10:06:20"))


def h21(w, S):
    a = S(1)
    a.main.put(0, b"")
    b = S(2)
    for o in b.main.noise():
        b.main.put(1, o)
    c = S(3); c.main.person(T("10:00:00"))
    d = S(4); d.main.slash(T("10:00:00")); say(d.main, T("10:00:20"), u=U(d.main, 0, 1000, 0))


def h22(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    i, b = m.tool("Write", {"content": w.secret("large") + "x" * 6_000_000})
    m.answer([T("10:00:05")], [b], U(m, 0, 1000, 0))
    m.result(T("10:00:06"), [i])
    deep = b'{"type":"system","content":' + b"[" * 6000 + b"]" * 6000 + b"}\n"
    m.put(T("10:00:07"), deep)
    say(m, T("10:00:10"), u=U(m, 0, 1000, 0))


NASTY = ["\x1b[31mred\x1b[0m\x07 nm900010", "</script><script>alert(1)</script><img src=x onerror=alert(2)> nm900011", "two\nlines\tand a tab nm900012", "日本語の説明とても長い nm900013",
         "x" * 400 + " nm900014", "\u202eright to left nm900015", "", "   ", "a | b \" ' & < nm900016", "👩‍👩‍👧‍👦 family nm900017"]


def h23(w, S):
    s = S(1, f"{HOME}/zq900002/<b>shop & co</b>-pj01"); m = s.main
    m.person(T("10:00:00"))
    ids = use(m, T("10:00:05"), *["Agent"] * len(NASTY))
    for k, (i, n) in enumerate(zip(ids, NASTY)):
        A = s.sub(name=n or " ", use=i, ident=f"ab{k:014d}", kind="ty09-<i>kind</i>\x1b[1m" if k == 1 else "general-purpose")
        A.meta["description"] = n
        A.errand(T("10:00:06")); say(A, T("10:00:16") + 1000 * k)
        m.result(T("10:00:17") + 1000 * k, [i])
    say(m, T("10:00:40"))


def h24(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    mid = say(m, T("10:00:05"), u=U(m, 0, 1000, 0))
    (a,) = use(m, T("10:00:06"), "Agent", u=U(m, 0, 1000, 0))
    A = s.sub(name="A nm900001", use=a, ident="aaaa000000000001", model="claude-opus-5-6")
    A.errand(T("10:00:07")); say(A, T("10:00:08"), u=U(A, 0, 1000, 0), mid=mid); say(A, T("10:00:20"), u=U(A, 0, 1000, 0))
    m.result(T("10:00:21"), [a]); say(m, T("10:00:30"), u=U(m, 0, 1000, 0))


def h25(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    ids = use(m, T("10:00:05"), "Agent", "Agent", "Agent", "Agent")
    for k, i in enumerate(ids):
        A = s.sub(name="x", use=i, ident=f"ab{k:014d}")
        A.meta = [None, "{ this is zq900099 broken", {}, {"agentType": None, "description": 5, "parentAgentId": None, "effort": ["zq900098"]}][k]
        A.errand(T("10:00:06")); say(A, T("10:00:16"))
        m.result(T("10:00:17"), [i])
    say(m, T("10:00:20"))


def h26(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00"))
    (a,) = use(m, T("10:00:05"), "Agent", u=U(m, 0, 1000, 0))
    A = s.sub(name="A nm900001", use=a, ident="aaaa000000000001", kind="main")
    A.errand(T("10:00:06")); say(A, T("10:00:16"), u=U(A, 0, 1000, 0))
    m.result(T("10:00:17"), [a]); say(m, T("10:00:20"), u=U(m, 0, 1000, 0))


def h28(w, S):
    for k in (1, 2):
        s = Session(w, f"{HOME}/zq900002/shop-pj0{k}", T("10:00:00"), ident=f"abcd{k}000-0000-4000-a000-000000000028")
        s.main.person(T("10:00:00") + k * HOUR); say(s.main, T("10:00:10") + k * HOUR)


def h29(w, S):
    """One session for each day, and one of three days: 4 (three days), 1, 2, 3."""
    for k in (1, 2, 3):
        s = S(k); s.main.person(T("12:00:00") + k * 24 * HOUR); say(s.main, T("12:01:00") + k * 24 * HOUR, u=U(s.main, 0, 1000 * 10**k, 0))
    s = S(4)
    for k in (0, 1, 2, 3, 4):
        s.main.person(T("15:00:00") + k * 24 * HOUR); say(s.main, T("15:01:00") + k * 24 * HOUR, u=U(s.main, 0, 1000, 0))


def h31(w, S):
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:05"))
    m.person(T("10:00:06"), "queued"); say(m, T("10:00:20"))


def h33(w, S):
    """An agent that begins with a copy of what its parent had said."""
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:05"), u=U(m, 0, 1000, 0))
    m.person(T("10:10:00"))
    (a,) = use(m, T("10:10:05"), "Agent", u=U(m, 0, 1000, 0))
    A = s.sub(name="A nm900001", use=a, ident="aaaa000000000001", kind="fork", model="claude-opus-5-6")
    for when, _, o in list(m.lines):
        o = dict(o); o["isSidechain"] = True; o["agentId"] = A.id; A.put(when, o)
    A.later(T("10:10:06")); say(A, T("10:10:26"), u=U(A, 0, 1000, 0))
    m.result(T("10:10:27"), [a]); say(m, T("10:10:30"), u=U(m, 0, 1000, 0))


CASES = {k: v for k, v in list(globals().items()) if len(k) == 3 and k[0] == "h" and k[1:].isdigit()}


def everything(root):
    for name, build in sorted(CASES.items()):
        one(root, int(name[1:]), name, build)


if __name__ == "__main__":
    everything(sys.argv[1])
