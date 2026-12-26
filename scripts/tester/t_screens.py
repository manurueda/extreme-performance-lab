"""Every screen and the page against the JSON of the same session: each row, each sum of the rest and each word.

What a screen has to say is written here again from the words that were chosen for it, without looking at the program.
    t_screens.py SEEDS [--odd]
"""

import html.parser
import re
import tomllib
import zoneinfo
from decimal import ROUND_HALF_UP, Decimal

from kit import *

HERE = os.path.dirname(os.path.abspath(__file__))
TZ = os.environ.get("ZQ_TZ", "Europe/Madrid")
ZONE = zoneinfo.ZoneInfo(TZ)
TABLE = os.path.join(HERE, "oracle", "prices.toml")


def digits(value):
    size = abs(value)
    places = 0 if size >= 99.95 else 1 if size >= 9.995 else 2 if size >= 0.9995 or size == 0 else 3
    text = f"{value:.{places}f}"
    return text.rstrip("0").rstrip(".") if "." in text else text


def nearest(value):
    return int(Decimal(value).quantize(Decimal(1), ROUND_HALF_UP))


def took(ms):
    if ms == 0:
        return "0"
    if ms < 999.5:
        return digits(ms) + " ms"
    if ms < 59_950:
        return digits(ms / 1000) + " s"
    seconds = nearest(ms / 1000)
    if seconds < 3600:
        return f"{seconds // 60}m {seconds % 60:02}s"
    minutes = nearest(ms / 60_000)
    return f"{minutes // 60}h {minutes % 60:02}m"


def usd(value):
    return f"${value:.2f}" if value == 0 or abs(value) >= 1 else f"${value:.4f}"


def share(part_, whole):
    text = f"{(part_ / whole if whole else 0) * 100:.1f}"
    return (text[:-2] if text.endswith(".0") else text) + "%"


def money(one):
    if one["cost_usd"] is not None:
        return usd(one["cost_usd"])
    return ">" + usd(one["cost_known_usd"]) if one["cost_known_usd"] > 0 else "unknown"


def together(some):
    whole = sum(one["cost_usd"] for one in some) if all(one["cost_usd"] is not None for one in some) else None
    return money({"cost_usd": whole, "cost_known_usd": sum(one["cost_known_usd"] for one in some)})


def there(text):
    return datetime.datetime.fromisoformat(text.replace("Z", "+00:00")).astimezone(ZONE)


def clocks(times):
    out = []
    for one in times:
        minutes = int(there(one).utcoffset().total_seconds() // 60)
        name = "UTC" if minutes == 0 else f"UTC{'-' if minutes < 0 else '+'}{abs(minutes) // 60:02}:{abs(minutes) % 60:02}"
        if name not in out:
            out.append(name)
    return " and ".join(out)


def plain(text):
    return "".join(" " if ord(c) < 32 or 0x7F <= ord(c) <= 0x9F or c in "\u200b\u200c\u200d\u200e\u200f\u2028\u2029\u202a\u202b\u202c\u202d\u202e\ufeff" or 0x2060 <= ord(c) <= 0x206F else c for c in text)


def cut(text, room):
    return text if len(text) <= room else text[: room - 1].rstrip() + "…"


def middle(text, room):
    if len(text) <= room:
        return text
    left = room - 1
    return text[: left // 2] + "…" + text[len(text) - (left - left // 2) :]


def table(names, rows, give=None, least=12, how=cut):
    right = [name.startswith(">") for name in names]
    names = [name.lstrip(">") for name in names]
    if give is not None:
        others = sum(max(len(names[c]), *(len(row[c]) for row in rows)) + 2 for c in range(len(names)) if c != give)
        rows = [[how(cell, max(80 - others, least)) if c == give else cell for c, cell in enumerate(row)] for row in rows]
    rows = [[plain(cell) for cell in row] for row in rows]
    wide = [max(len(names[c]), *(len(row[c]) for row in rows)) for c in range(len(names))]
    return ["  ".join(cell.rjust(wide[c]) if right[c] else cell.ljust(wide[c]) for c, cell in enumerate(row)).rstrip() for row in [names, *rows]]


def title(text, line="="):
    text = plain(text)
    return [text, line * len(text)]


def tokens_in(tokens):
    return tokens["input"] + tokens["cache_read"] + tokens["cache_write_5m"] + tokens["cache_write_1h"]


MORE = "> before a cost: it is more than this, because a model has no price."


def list_screen(rows, all_, short):
    year = next((there(row["started"]).year for row in rows if row["started"]), None)
    when = lambda row: "unknown" if row["started"] is None else there(row["started"]).strftime("%b %d %H:%M" if there(row["started"]).year == year else "%Y-%m-%d")
    cells = [[when(r), r["project"] or "unknown", took(r["elapsed_ms"]), took(r["working_ms"]), took(r["waiting_ms"]), f"{r['agents']:,}", money(r), r["session"][:short]] for r in rows]
    out = title("Your sessions, the newest first") + table(["started", "project", ">took", ">worked", ">waited", ">agents", ">cost", "id"], cells, 1, 8) + [""]
    if len(rows) < all_:
        out += [f"{len(rows):,} of {all_:,} sessions. For more: --limit {all_}, or --json for all of them.", ""]
    clock = clocks(r["started"] for r in rows if r["started"])
    out += ["worked: at least one agent was at work. waited: none was, nearly always", "because it was your turn." + (f" Every time is {clock}." if clock else ""), f"One of them from the inside: cc-past show {rows[0]['session'][:short]}"]
    return out + ([MORE] if any(money(r).startswith(">") for r in rows) else [])


def tree(shown):
    """The agents in their order: (agent, how deep, how long the end waited for it, in how many pieces, one of the first)."""
    agents = shown["by_agent"]
    ids = {a["agent"]: a for a in agents}
    above = {a["agent"]: a["parent"] if a["parent"] in ids else "main" for a in agents[1:]}
    lost = []
    for one in above:
        seen, at_ = {one}, above[one]
        while at_ != "main" and at_ not in seen:
            seen.add(at_)
            at_ = above[at_]
        if at_ != "main":
            lost.append(one)
    above = {one: "main" if one in lost else up for one, up in above.items()}
    waited = {one: [0, 0] for one in ids}
    for step in shown["path"]:
        waited[step["agent"]][0] += step["ms"]
        waited[step["agent"]][1] += 1
    first = {"main"}
    for one in sorted(above, key=lambda one: (-waited[one][0], -ids[one]["working_ms"], one)):
        way, at_ = [], one
        while at_ not in first:
            way.append(at_)
            at_ = above[at_]
        if len(first) + len(way) <= 20:
            first |= set(way)
    out = []

    def walk(one, deep):
        out.append((ids[one], deep, *waited[one], one in first))
        for kid in [a["agent"] for a in agents[1:] if above[a["agent"]] == one]:
            walk(kid, deep + 1)

    walk("main", 0)
    return out


def called(agent):
    return agent["name"] or agent["agent"]


def show_screen(shown, prices=True):
    whole, days = shown["elapsed_ms"], set()
    times = [t for t in [shown["started"], shown["ended"], *(r["started"] for r in shown["by_round"]), *(a[k] for a in shown["by_agent"] for k in ("started", "ended"))] if t]
    days = {there(t).date() for t in times}
    say = lambda t: "unknown" if t is None else there(t).strftime("%H:%M:%S" if len(days) == 1 else "%b %d %H:%M")
    out = title(f"Session {shown['session']}")
    begun, over = there(shown["started"]), there(shown["ended"])
    when = begun.strftime("%a %b %d %Y, %H:%M:%S") + " to " + over.strftime("%H:%M:%S" if begun.date() == over.date() else "%b %d, %H:%M:%S") + ", " + clocks(times)
    out += [plain(cut(shown["project"] or "unknown project", min(28, max(8, 80 - len(when) - 2))) + ", " + when), ""]
    if shown["cost_usd"] is not None:
        why = ""
    else:
        why = (f"more than {usd(shown['cost_known_usd'])}: " if shown["cost_known_usd"] > 0 else "") + "no price for " + ", ".join(shown["no_price"])
    facts = [("took", took(whole), "from the first message to the last answer"), ("worked", took(shown["working_ms"]), share(shown["working_ms"], whole) + ": at least one agent was at work"),
             ("waited", took(shown["waiting_ms"]), share(shown["waiting_ms"], whole) + ": none was, nearly always because it was your turn"),
             ("cost", "unknown" if shown["cost_usd"] is None else usd(shown["cost_usd"]), why),
             ("agents", f"{shown['agents']:,}", f"and the main one; at most {shown['at_once']['most']} at once"), ("requests", f"{shown['requests']:,}", "to the model"),
             ("tokens in", f"{tokens_in(shown['tokens']):,}", share(shown["tokens"]["cache_read"], tokens_in(shown["tokens"])) + " of them read from the cache"), ("tokens out", f"{shown['tokens']['output']:,}", "")]
    facts += [(name, f"{shown[key]:,}", what) for name, key, what in (("not read", "unread_files", "files of this session: what they had is missing"), ("broken", "broken_lines", "lines, that are not counted"),
                                                                     ("no time", "untimed_requests", "requests: they are in the cost and not in the time")) if shown[key]]
    wide = max(len(f[1]) for f in facts)
    out += [f"{name:<10}  {number:>{wide}}  {cut(what, 80 - 14 - wide)}".rstrip() for name, number, what in facts] + [""]
    rounds = shown["by_round"]
    longest = {id(r) for r in sorted(rounds, key=lambda r: -r["working_ms"])[:20]}
    left = [r for r in rounds if id(r) not in longest]
    ms = lambda a, b: moment(b) - moment(a)
    if rounds:
        rows = [[str(r["n"]), say(r["started"]), took(ms(r["started"], r["ended"])), took(r["working_ms"]), f"{r['requests']:,}", money(r)] for r in rounds if id(r) in longest]
        if left:
            rows.append([f"and {len(left):,} more", "", "", took(sum(r["working_ms"] for r in left)), f"{sum(r['requests'] for r in left):,}", together(left)])
        out += title("Rounds: from one message of yours to the next" + (". The 20 that worked longest" if left else ""), "-") + table([">round", ">started", ">took", ">worked", ">requests", ">cost"], rows) + [""]
    family = tree(shown)
    first, left = [m for m in family if m[4]], [m for m in family if not m[4]]
    whole_tokens = lambda t: sum(t.values())
    rows = [["  " * min(deep, 4) + called(a), say(a["started"]), say(a["ended"]), took(a["working_ms"]), f"{whole_tokens(a['tokens']):,}", money(a)] for a, deep, *_ in first]
    if left:
        rows.append([f"and {len(left):,} more", "", "", "", f"{sum(whole_tokens(m[0]['tokens']) for m in left):,}", together([m[0] for m in left])])
    out += title("Agents: each one below the one that launched it" + (f". The {len(first)} that matter most" if left else ""), "-") + table(["agent", ">first", ">last", ">worked", ">tokens", ">cost"], rows, 0) + [""]
    tools = shown["by_tool"]
    if tools:
        rows = [[t["tool"], *(f"{t[k]:,}" for k in ("calls", "failed", "unfinished")), took(t["longest_ms"]), took(t["total_ms"]), took(t["busy_ms"])] for t in tools[:20]]
        if tools[20:]:
            rows.append([f"and {len(tools) - 20:,} more", *(f"{sum(t[k] for t in tools[20:]):,}" for k in ("calls", "failed", "unfinished")), "", took(sum(t["total_ms"] for t in tools[20:])), ""])
        out += title("Tools: the time of each call added up, and the time by the clock", "-") + table(["tool", ">calls", ">failed", ">no end", ">longest", ">added up", ">by the clock"], rows, 0, 12, middle) + [""]
    if whole:
        most = shown["at_once"]["most"]
        bands = [(n, n) for n in range(most + 1)] if most < 10 else [(0, 0), (1, 1), (2, 2)]
        while bands[-1][1] < most:
            bands.append((bands[-1][1] + 1, min(bands[-1][1] * 2, most)))
        rows = []
        for low, high in bands:
            much = sum(value for key, value in shown["at_once"]["ms"].items() if low <= int(key) <= high)
            if much or low == 0:
                rows.append([str(low) if low == high else f"{low} to {high}", took(much), share(much, whole)])
        out += title("How many agents worked at once, the main one too", "-") + table([">agents", ">time", ">of the session"], rows) + [""]
    waited = sorted((m for m in family if m[2]), key=lambda m: (-m[2], m[0]["agent"]))
    if waited:
        rows = [[called(a), took(much), share(much, shown["working_ms"]), f"{pieces:,}"] for a, _, much, pieces, _ in waited[:20]]
        if waited[20:]:
            much = sum(m[2] for m in waited[20:])
            rows.append([f"and {len(waited) - 20:,} more", took(much), share(much, shown["working_ms"]), f"{sum(m[3] for m in waited[20:]):,}"])
        out += title("Who the end was waiting for", "-") + table(["agent", ">time", ">of the work", ">pieces"], rows, 0) + [""]
        out += ["Each moment of the work is of the one agent that the rest was waiting for.", "To end sooner, begin at the top."]
    if any(len(some) > 20 for some in (rounds, family, tools)):
        out += ["Each list has 20 rows at most here. With --json it is whole."]
    return out[:-1] if out[-1] == "" else out


def cost_screen(how, groups):
    what = "type of agent" if how == "agent" else how
    line = lambda name, sessions, some: [name, sessions, f"{sum(g['requests'] for g in some):,}", f"{sum(tokens_in(g['tokens']) for g in some):,}", f"{sum(g['tokens']['output'] for g in some):,}", together(some)]
    rows = [line(g["key"] or "unknown", f"{g['sessions']:,}", [g]) for g in groups[:20]]
    if groups[20:]:
        rows.append(line(f"and {len(groups) - 20:,} more", "", groups[20:]))
    if len(groups) > 1:
        rows.append(line("total", "", groups))
    out = title(f"What it cost, by {what}") + table([what, ">sessions", ">requests", ">tokens in", ">tokens out", ">cost"], rows, 0)
    if how == "day":
        ends = []
        for g in groups:
            day = datetime.date.fromisoformat(g["key"])
            ends += [datetime.datetime.combine(day, datetime.time(), ZONE).astimezone(datetime.timezone.utc), datetime.datetime.combine(day, datetime.time(23, 59, 59), ZONE).astimezone(datetime.timezone.utc)]
        out += ["", f"The day of each request, {clocks(e.isoformat() for e in ends)}."]
    if how == "agent":
        out += ["", "main: the agent that you write to. The others are the ones that it launched."]
    return out + (["", MORE] if any(row[5].startswith(">") for row in rows) else [])


def compare_screen(both, short):
    a, b, d = both["a"], both["b"], both["difference"]
    sign = lambda less, say: "0" if less == 0 else ("-" if less < 0 else "+") + say(abs(less))
    count = lambda n: f"{n:,}"
    year = there(a["started"] or b["started"]).year
    when = lambda row: "unknown" if row["started"] is None else there(row["started"]).strftime("%b %d %H:%M" if there(row["started"]).year == year else "%Y-%m-%d")
    rows = [["project", *(cut(r["project"] or "unknown", 14) for r in (a, b)), ""], ["started", when(a), when(b), ""]]
    rows += [[name, say(a[key]), say(b[key]), sign(d[key], say)] for name, key, say in (("took", "elapsed_ms", took), ("worked", "working_ms", took), ("waited", "waiting_ms", took), ("rounds", "rounds", count), ("agents", "agents", count), ("requests", "requests", count))]
    of = lambda name, get: [name, count(get(a["tokens"])), count(get(b["tokens"])), sign(get(b["tokens"]) - get(a["tokens"]), count)]
    rows += [of("tokens out", lambda t: t["output"]), of("tokens in", tokens_in), of("  new", lambda t: t["input"]), of("  from the cache", lambda t: t["cache_read"]), of("  written to it, 5 minutes", lambda t: t["cache_write_5m"]), of("  written to it, 1 hour", lambda t: t["cache_write_1h"])]
    cost = lambda value: "unknown" if value is None else usd(value)
    rows.append(["cost", cost(a["cost_usd"]), cost(b["cost_usd"]), "unknown" if d["cost_usd"] is None else sign(d["cost_usd"], usd)])
    if d["cost_usd"] is None:
        rows.append(["  what is known of it", usd(a["cost_known_usd"]), usd(b["cost_known_usd"]), sign(d["cost_known_usd"], usd)])
    rows += [[name, count(a[key]), count(b[key]), sign(b[key] - a[key], count)] for name, key in (("broken lines", "broken_lines"), ("requests without a time", "untimed_requests"), ("files not read", "unread_files")) if a[key] or b[key]]
    x, y = a["session"][:short], b["session"][:short]
    return title(f"{x} and {y}") + table(["", ">" + x, ">" + y, ">difference"], rows) + ["", f"difference: the second one less the first. Every time is {clocks([a['started'], b['started']])}."]


class Tables(html.parser.HTMLParser):
    """The tables of a page: what they are about, and their cells."""

    def __init__(self, text):
        super().__init__(convert_charrefs=True)
        self.all, self.words, self.heading, self.cell, self.summary, self.inside = [], "", "", None, "", []
        self.feed(text)

    def handle_starttag(self, tag, attrs):
        self.inside.append(tag)
        if tag in ("h2", "h3", "summary"):
            self.words = ""
        elif tag == "tr":
            self.all[-1][2].append([])
        elif tag == "table":
            self.all.append((self.heading, self.summary, []))
        elif tag in ("td", "th"):
            self.words = ""
        elif tag == "small":
            self.words += "\n"

    def handle_endtag(self, tag):
        if tag in ("h2", "h3"):
            self.heading, self.summary = self.words, ""
        elif tag == "summary":
            self.summary = self.words
        elif tag in ("td", "th"):
            self.all[-1][2][-1].append(self.words)

    def handle_data(self, data):
        self.words += data


def pieces_of(words):
    found = re.search(r", in ([\d,]+) pieces$", words)
    return int(found[1].replace(",", "")) if found else 1


def look_at_page(where, shown, text):
    tables = Tables(text)
    family = tree(shown)
    agents = [row for heading, _, rows in tables.all if heading == "Agents" for row in rows[1:]]
    order = [m for m in family if m[4]] + [m for m in family if not m[4]]
    ids = {a["agent"]: a for a in shown["by_agent"]}
    eq(f"{where}: how many agents", len(agents), len(order))
    many_days = "%b %d %H:%M:%S" if re.search(r"The picture goes from [A-Z][a-z]{2} \d\d ", text) else "%H:%M:%S"
    say = lambda t: "unknown" if t is None else there(t).strftime(many_days)
    for row, (agent, deep, waited, pieces, first) in zip(agents, order):
        by = "" if agent["agent"] == "main" else "unknown" if agent["parent"] not in ids else plain(called(ids[agent["parent"]]))
        want = [plain(called(agent)) + "\n" + ", ".join([plain(agent["type"] or "unknown"), *agent["models"]]), by, say(agent["started"]), say(agent["ended"]), took(agent["working_ms"]), took(waited), f"{agent['requests']:,}", f"{tokens_in(agent['tokens']):,}", f"{agent['tokens']['output']:,}", money(agent)]
        eq(f"{where}: agent {agent['agent'][:6]}", row, want)
    rounds = sorted((row for heading, _, rows in tables.all if heading == "Rounds" for row in rows[1:]), key=lambda row: int(row[0]))
    eq(f"{where}: rounds", rounds, [[str(r["n"]), say(r["started"]), took(moment(r["ended"]) - moment(r["started"])), took(r["working_ms"]), f"{r['requests']:,}", money(r)] for r in shown["by_round"]])
    each = [rows[1:] for heading, _, rows in tables.all if heading == "Agent by agent, piece by piece"]
    with_rows = [m for m in order if m[0]["stretches"] or m[3]]
    if eq(f"{where}: agents with pieces", len(each), len(with_rows)):
        for rows, (agent, _, waited, pieces, _) in zip(each, with_rows):
            worked = [row for row in rows if row[3].startswith("worked")]
            ended = [row for row in rows if row[3].startswith("the end")]
            eq(f"{where}: pieces of {agent['agent'][:6]}", (sum(pieces_of(r[3]) for r in worked), sum(pieces_of(r[3]) for r in ended)), (agent["stretches"], pieces))
            if worked:
                eq(f"{where}: from and to of {agent['agent'][:6]}", (min(r[0] for r in worked) if many_days == "%H:%M:%S" else None, ), (say(agent["started"]) if many_days == "%H:%M:%S" else None, ))
    waits = [row for heading, _, rows in tables.all if heading == "When nobody was working" for row in rows[1:]]
    short = re.search(r"(?:And )?([\d,]+) waits? of less than [^,]+, ([^:]+) in all: too short", text)
    if shown["waiting_ms"] and not waits and not short:
        ok(f"{where}: waits", False, "there are none")


def main():
    first, last = map(int, sys.argv[1].split(".."))
    flags = [word for word in sys.argv[2:] if word.startswith("--")]
    seen = [0, 0, 0, 0]
    for seed in range(first, last):
        world = World(None)
        folder = os.path.join(world.root, "projects")
        subprocess.run([sys.executable, os.path.join(HERE, "oracle", "gen.py"), folder, str(seed), *flags], check=True)
        common = ["--from", folder, "--prices", TABLE]
        say = lambda *words: world.ask(*words, *common, TZ=TZ)
        rows = world.json("list", *common, TZ=TZ)
        ids = sorted(row["session"] for row in rows)
        short = max([8] + [next(n for n in range(99) if a[: n + 1] != b[: n + 1]) + 1 for a, b in zip(ids, ids[1:])])
        for words, some in ((["list"], rows[:20]), (["list", "--limit", "2"], rows[:2])):
            code, out, err = say(*words)
            eq(f"seed {seed} {words}", out.split("\n"), list_screen(some, len(rows), short) + ["", ""])
        for row in rows:
            shown = world.json("show", row["session"], *common, TZ=TZ)[0]
            code, out, err = say("show", row["session"])
            if shown["started"] is None:
                continue
            seen[0] += 1
            seen[1] = max(seen[1], len(shown["by_round"]))
            seen[2] = max(seen[2], len(shown["by_agent"]))
            seen[3] = max(seen[3], len(shown["by_tool"]))
            got, want = out.split("\n"), show_screen(shown) + ["", ""]
            if got != want:
                differs = next((n for n, (a, b) in enumerate(zip(got, want)) if a != b), min(len(got), len(want)))
                eq(f"seed {seed} show {row['session'][:8]} line {differs}", got[differs : differs + 3], want[differs : differs + 3])
            else:
                ok("show", True)
            page = os.path.join(world.root, "page.html")
            code, out, err = say("page", row["session"], "--out", page)
            look_at_page(f"seed {seed} page {row['session'][:8]}", shown, open(page, encoding="utf-8").read())
        for how in ("day", "project", "model", "agent"):
            groups = world.json("cost", "--by", how, *common, TZ=TZ)
            code, out, err = say("cost", "--by", how)
            eq(f"seed {seed} cost {how}", out.split("\n"), cost_screen(how, groups) + ["", ""])
        if len(rows) > 1:
            both = world.json("compare", rows[0]["session"], rows[-1]["session"], *common, TZ=TZ)[0]
            code, out, err = say("compare", rows[0]["session"], rows[-1]["session"])
            eq(f"seed {seed} compare", out.split("\n"), compare_screen(both, short) + ["", ""])
    print(f"  {seen[0]} sessions; at most {seen[1]} rounds, {seen[2]} agents and {seen[3]} tools in one")
    done()


main()
