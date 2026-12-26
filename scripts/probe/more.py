#!/usr/bin/env python3
"""The second list of cases with a pencil: clocks, days, old versions, many rounds, copies of copies."""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gen import World, Session, at, HOME, HOUR, MIN
from hand import one, say, use, U, T, sid


def J(day, text):
    return at(f"{day}T{text}")


def m01(w, S):
    """Days around a change of the clock in Madrid (2026-10-25, 01:00Z) and in New York (2026-11-01, 06:00Z)."""
    s = S(); m = s.main
    n = 1000
    for d, t in (("2026-10-24", "21:59:00"), ("2026-10-24", "22:01:00"), ("2026-10-25", "00:30:00"), ("2026-10-25", "01:30:00"), ("2026-10-25", "22:59:00"), ("2026-10-25", "23:01:00"),
                 ("2026-11-01", "03:59:00"), ("2026-11-01", "04:01:00"), ("2026-11-01", "05:30:00"), ("2026-11-01", "06:30:00"), ("2026-11-02", "04:59:00"), ("2026-11-02", "05:01:00")):
        m.person(J(d, t)); say(m, J(d, t) + 10_000, u=U(m, 0, n, 0)); n *= 2


def m02(w, S):
    """The clock goes back a little: between a message and its answer, inside of a round, and between two rounds."""
    a = S(1); m = a.main  # 300 ms back before the first answer
    m.person(T("10:00:00.300")); say(m, T("10:00:00.000"), u=U(m, 0, 1000, 0)); (x,) = use(m, T("10:00:05"), "Bash", u=U(m, 0, 1000, 0)); m.result(T("10:00:06"), [x]); say(m, T("10:00:10"), u=U(m, 0, 1000, 0))
    m.person(T("10:05:00")); say(m, T("10:05:10"), u=U(m, 0, 1000, 0))
    b = S(2); m = b.main  # 2 s back in the middle of the first round, after 10 s of work
    m.person(T("10:00:00")); say(m, T("10:00:10"), u=U(m, 0, 1000, 0)); (x,) = use(m, T("10:00:08"), "Bash", u=U(m, 0, 1000, 0)); m.result(T("10:00:20"), [x]); say(m, T("10:00:30"), u=U(m, 0, 1000, 0))
    m.person(T("10:05:00")); say(m, T("10:05:10"), u=U(m, 0, 1000, 0))
    c = S(3); m = c.main  # 60 s back between the end of the first round and the second message
    m.person(T("10:00:00")); say(m, T("10:01:00"), u=U(m, 0, 1000, 0))
    m.person(T("10:00:30")); say(m, T("10:00:50"), u=U(m, 0, 1000, 0)); m.person(T("10:10:00")); say(m, T("10:10:10"), u=U(m, 0, 1000, 0))
    d = S(4); m = d.main  # an hour back right after the message, and it goes on from there
    m.person(T("11:00:00")); say(m, T("10:00:05"), u=U(m, 0, 1000, 0)); say(m, T("10:00:30"), u=U(m, 0, 1000, 0))
    m.person(T("10:10:00")); say(m, T("10:10:20"), u=U(m, 0, 1000, 0)); m.person(T("12:00:00")); say(m, T("12:00:10"), u=U(m, 0, 1000, 0))


def m03(w, S):
    """Written before there was a promptSource: a text of somebody, and nothing that says so."""
    s = S(); m = s.main
    for k in (0, 5):
        o = m.base("user", T("10:00:00") + k * MIN)
        o["message"] = {"role": "user", "content": w.secret("what the person asks")}
        m.put(T("10:00:00") + k * MIN, o)
        say(m, T("10:00:20") + k * MIN, u=U(m, 0, 1000, 0))


def m04(w, S):
    s = S(); m = s.main
    t = T("06:00:00")
    for k in range(70):
        m.person(t)
        ids = use(m, t + 2000, "Bash", f"mcp__mc{k % 40:02d}__do", u=U(m, 0, 1000 * (k + 1), 0))
        m.result(t + 3000 + 100 * k, ids)
        say(m, t + 20_000 + 1000 * k, u=U(m, 0, 100, 0))
        t += 10 * MIN


def m05(w, S):
    """A subagent whose conversation is compacted, that is interrupted, and that has agents of its own behind."""
    s = S(); m = s.main
    m.person(T("10:00:00"))
    (a,) = use(m, T("10:00:05"), "Agent", u=U(m, 0, 1000, 0))
    A = s.sub(name="A nm900001", use=a, ident="aaaa000000000001")
    A.errand(T("10:00:06")); say(A, T("10:00:10"), u=U(A, 0, 1000, 0))
    A.compact(T("10:00:30")); say(A, T("10:00:40"), u=U(A, 0, 1000, 0))
    (b,) = use(A, T("10:00:41"), "Agent", u=U(A, 0, 1000, 0), behind=True)
    A.result(T("10:00:42"), [b]); say(A, T("10:00:45"), u=U(A, 0, 1000, 0))
    B = s.sub(name="B nm900002", use=b, parent=A, ident="bbbb000000000002")
    B.errand(T("10:00:42")); say(B, T("10:01:42"), u=U(B, 0, 1000, 0))
    A.notice(T("10:01:43")); say(A, T("10:01:53"), u=U(A, 0, 1000, 0)); A.interrupt(T("10:01:54"))
    m.result(T("10:01:55"), [a]); say(m, T("10:02:00"), u=U(m, 0, 1000, 0))


def m06(w, S):
    """Compared: one with a price and one without."""
    a = S(1); a.main.person(T("10:00:00")); say(a.main, T("10:00:10"), u=U(a.main, 0, 1000, 0))
    b = S(2); b.main.person(T("11:00:00")); say(b.main, T("11:00:10"), u=U(b.main, 0, 1000, 0), model="claude-nova-9"); say(b.main, T("11:00:20"), u=U(b.main, 0, 1000, 0))


def m07(w, S):
    """A copy of a copy: 10 s, and 20 s more, and 40 s more. The money of the four requests is there once."""
    a = S(1); a.main.person(T("10:00:00")); say(a.main, T("10:00:10"), u=U(a.main, 0, 1000, 0))
    prev = a
    for k, (t, d) in enumerate(((T("10:00:00") + 24 * HOUR, 20), (T("10:00:00") + 72 * HOUR, 40)), 2):
        s = S(k)
        for when, _, o in prev.main.lines:
            o = dict(o); o["sessionId"] = s.id; s.main.put(when, o)
        s.main.person(t); say(s.main, t + d * 1000, u=U(s.main, 0, 1000 * k, 0))
        prev = s


def m08(w, S):
    """Works over midnight in UTC: 23:50 to 00:20."""
    s = S(); m = s.main
    m.person(J("2026-12-01", "23:50:00")); say(m, J("2026-12-01", "23:55:00"), u=U(m, 0, 1000, 0)); say(m, J("2026-12-02", "00:20:00"), u=U(m, 0, 3000, 0))


def m09(w, S):
    """Everything that a page has to say apart: without a price, broken, unfinished, failed, and an agent of nobody."""
    s = S(); m = s.main
    m.person(T("10:00:00"))
    m.put(T("10:00:01"), b"broken " + w.secret("line").encode() + b"\n")
    a, b, c = use(m, T("10:00:05"), "Agent", "Agent", "Bash", model="claude-nova-9")
    A = s.sub(name="A nm900001", use=a, ident="aaaa000000000001", model="claude-nova-9")
    A.errand(T("10:00:06")); say(A, T("10:05:06"))
    B = s.sub(name="B nm900002", use=b, ident="bbbb000000000002")
    B.meta = None
    B.errand(T("10:00:06")); say(B, T("10:02:06"))
    m.result(T("10:05:07"), [a, b], failed=[b]); say(m, T("10:05:20"))
    B.later(T("15:00:00")); say(B, T("15:10:00"))


def m10(w, S):
    """What `cache_creation` says is not the sum, or says only one of the two."""
    s = S(); m = s.main
    m.person(T("10:00:00"))
    u = m.usage(0, 0, 0, 0, 0); u["cache_creation_input_tokens"] = 900; u["cache_creation"] = {"ephemeral_1h_input_tokens": 900}
    say(m, T("10:00:10"), u=u)
    u = m.usage(0, 0, 0, 0, 0); u["cache_creation_input_tokens"] = 700; u["cache_creation"] = {"ephemeral_5m_input_tokens": 700}
    say(m, T("10:00:20"), u=u)


def m11(w, S):
    """Lines with less than they should have."""
    s = S(); m = s.main
    m.person(T("10:00:00")); say(m, T("10:00:10"), u=U(m, 0, 1000, 0))
    for k, change in enumerate(("usage", "content", "id", "model", "message", "timestamp", "null-usage", "text-usage", "negative", "huge", "cwd-number", "list-type")):
        o = m.base("assistant", T("10:00:11") + k * 1000)
        o["message"] = {"id": f"msg_odd{k}", "role": "assistant", "model": "claude-opus-5-6", "content": [m.text()], "usage": m.usage(0, 1000, 0, 0, 0)}
        if change in o["message"]:
            del o["message"][change]
        elif change in o:
            del o[change]
        elif change == "null-usage":
            o["message"]["usage"] = None
        elif change == "text-usage":
            o["message"]["usage"] = {"output_tokens": w.secret("number"), "input_tokens": 1.5}
        elif change == "negative":
            o["message"]["usage"]["output_tokens"] = -5
        elif change == "huge":
            o["message"]["usage"]["output_tokens"] = 10**30
        elif change == "cwd-number":
            o["cwd"] = 7
        elif change == "list-type":
            o["type"] = ["assistant", w.secret("x")]
        m.put(T("10:00:11") + k * 1000, o)
    say(m, T("10:00:40"), u=U(m, 0, 1000, 0))


def m12(w, S):
    """Two folders with the same last name, one with none, and one that somebody left for another in the middle."""
    a = S(1, f"{HOME}/zq900002/shop-pj01"); a.main.person(T("10:00:00")); say(a.main, T("10:00:10"), u=U(a.main, 0, 1000, 0))
    b = S(2, f"{HOME}/zq900003/shop-pj01"); b.main.person(T("11:00:00")); say(b.main, T("11:00:10"), u=U(b.main, 0, 1000, 0))
    c = S(3, "/"); c.main.person(T("12:00:00")); say(c.main, T("12:00:10"), u=U(c.main, 0, 1000, 0))


CASES = {k: v for k, v in list(globals().items()) if len(k) == 3 and k[0] == "m" and k[1:].isdigit()}


def everything(root):
    for name, build in sorted(CASES.items()):
        one(root, 40 + int(name[1:]), name, build)


def heavy(root, mega):
    """A session of so many megas, with 150 agents and lines of 5 MB."""
    w = World(root, 99)
    s = Session(w, f"{HOME}/zq900002/tower-pj06", T("06:00:00"))
    m = s.main
    t = T("06:00:00")
    m.person(t)
    pad = "x" * 32_000
    size = 0
    k = 0
    while size < mega * 1_000_000:
        a = m
        if k < 150:
            (i,) = use(m, t + 1000, "Agent")
            a = s.sub(name=f"Job {k} nm900001", use=i, ident=f"a{k:016d}")
            a.errand(t + 1100)
        for q in range(10):
            i, b = a.tool("Bash", {"command": w.secret("x") + (pad if q else pad * (160 if k % 25 == 0 else 1))})
            a.answer([t + 2000 + q * 900], [b], U(a, 1, 500, 90_000, 100, 10))
            a.result(t + 2400 + q * 900, [i])
            size += len(b["input"]["command"]) + 1500
            o = a.lines[-1][2]
            o["toolUseResult"]["stdout"] = pad * 2
            size += 64_000
        say(a, t + 12_000)
        if a is not m:
            m.result(t + 12_100, [i])
        t += 13_000
        k += 1
        if k % 10 == 0:
            say(m, t); m.person(t + 60_000); t += 61_000
    say(m, t)
    s.write(shuffle=False)
    return w


if __name__ == "__main__":
    everything(sys.argv[1])
