"""Not for the repository. The page as whoever drew it first would write it, to compare it with the one of the program."""
import html
from datetime import datetime, timedelta, timezone
from pathlib import Path


MOST = 20          # Rows that are there from the beginning, of each list.
OPEN = 40          # With no more pieces than this in all, every agent is open.
LEAST = 3          # Units: a piece is never narrower, and what is nearer than this is one piece.
CUT, CUTS = 160, 480  # Units: what a cut takes, and the most that all of them take.
MOST_CUTS = 48
def union(spans):
    out = []
    for a, b in sorted(s for s in spans if s[1] > s[0]):
        if out and a <= out[-1][1]: out[-1][1] = max(out[-1][1], b)
        else: out.append([a, b])
    return out


esc = lambda text: html.escape(str(text), quote=True)


# ---- lab_core::say, the same -------------------------------------------------------------------
def digits(v):
    size = abs(v)
    text = f"{v:.{0 if size >= 99.95 else 1 if size >= 9.995 else 2 if size >= .9995 or size == 0 else 3}f}"
    return text.rstrip("0").rstrip(".") if "." in text else text


def time(ms):
    if ms == 0: return "0"
    if ms < 0: return "-" + time(-ms)
    if ms < 999.5: return f"{digits(ms)} ms"
    if ms < 59_950: return f"{digits(ms / 1000)} s"
    s = int(ms / 1000 + .5)
    if s < 3600: return f"{s // 60}m {s % 60:02}s"
    m = int(ms / 60_000 + .5)
    return f"{m // 60}h {m % 60:02}m"


def span(ms): return time(ms) if ms else "0"
def usd(v): return f"${v:.2f}" if v == 0 or abs(v) >= 1 else f"${v:.4f}"
def count(v): return f"{v:,}"
def percent(v): return f"{v * 100:.1f}".removesuffix(".0") + "%"
def many(n, what): return f"{count(n)} {what}{'' if n == 1 else 's'}"


# ---- what the terminal says too ----------------------------------------------------------------
def cost(known, no_price):
    return usd(known) if not no_price else f">{usd(known)}" if known else "unknown"


def zone(hours): return timezone(timedelta(hours=hours))
def here(ms, tz): return datetime.fromtimestamp(ms / 1000, tz)


def offset(tz):
    m = int(tz.utcoffset(None).total_seconds() // 60)
    return "UTC" if m == 0 else f"UTC{'+' if m > 0 else '-'}{abs(m) // 60:02}:{abs(m) % 60:02}"


def called(agent): return agent["name"] or agent["id"]
def held(s): 
    out = {a["id"]: [0, 0] for a in s["agents"]}
    for who, _, ms in s["path"]: out[who][0] += ms; out[who][1] += 1
    return out


def tree(agents):
    """The main one, and below each one those that it launched, by when they started. With how deep each one is."""
    ids = {a["id"] for a in agents}
    kids = {}
    for a in agents[1:]: kids.setdefault(a["parent"] if a["parent"] in ids else "main", []).append(a)
    out = []
    def down(a, deep):
        out.append((a, deep))
        for kid in sorted(kids.get(a["id"], []), key=lambda k: (k["spans"][0][0] if k["spans"] else 1 << 60, k["id"])): down(kid, deep + 1)
    down(agents[0], 0)
    return out


def pick(s, most=MOST):
    """Who is there from the beginning: those that the end waited for the longest, and whoever launched them."""
    waited, by = held(s), {a["id"]: a for a in s["agents"]}
    chosen = {"main"}
    for a in sorted(s["agents"], key=lambda a: (-waited[a["id"]][0], -a["working"], a["id"])):
        line, one = [], a
        while one and one["id"] not in chosen: line.append(one["id"]); one = by.get(one["parent"])
        if len(chosen) + len(line) <= most: chosen.update(line)
    return chosen


# ---- the axis ----------------------------------------------------------------------------------
class Axis:
    def __init__(self, s):
        self.start = min([s["started"]] + [r[1] for r in s["rounds"]])
        self.end = max([s["ended"]] + [r[1] for r in s["rounds"]])
        busy = union([p for a in s["agents"] for p in a["spans"]])
        edges = [self.start] + [t for p in busy for t in p] + [self.end]
        gaps = [(a, b) for a, b in zip(edges[::2], edges[1::2]) if b > a]
        self.waits = [(max(a, s["started"]), min(b, s["ended"])) for a, b in gaps]
        self.waits = [(a, b) for a, b in self.waits if b > a]
        work = sum(b - a for a, b in busy)
        left = sum(b - a for a, b in gaps)
        self.cuts = []
        for a, b in sorted(gaps, key=lambda g: (g[0] - g[1], g[0])):
            if left <= 2 * work or len(self.cuts) == MOST_CUTS: break
            self.cuts.append((a, b)); left -= b - a
        self.cuts.sort()
        self.wide = min(CUT, CUTS / len(self.cuts)) if self.cuts else 0
        self.shown = self.end - self.start - sum(b - a for a, b in self.cuts)
        self.unit = (1000 - self.wide * len(self.cuts)) / max(self.shown, 1)

    def x(self, t):
        x, at = 0., self.start
        for a, b in self.cuts:
            if t <= a: break
            x += (a - at) * self.unit
            if t < b: return x + self.wide * (t - a) / (b - a)
            x += self.wide; at = b
        return x + (t - at) * self.unit

    def drawn(self):
        """The waits that can be seen, to scale or cut. They are never joined: there is work between them."""
        return [(self.x(a), self.x(b), a, b) for a, b in self.waits if self.x(b) - self.x(a) >= LEAST]

    def join(self, spans):
        """What is drawn: from, to (in units), and what is inside: since, until, how long, how many."""
        out = []
        for a, b in sorted(spans):
            x, y = self.x(a), self.x(b)
            y = max(y, x + LEAST)
            if y > 1000: x, y = min(x, 1000 - LEAST), 1000.
            crossed = out and any(out[-1][3] <= c and d <= a for c, d in self.cuts)
            if out and x - out[-1][1] < LEAST and not crossed:
                last = out[-1]
                last[1], last[3], last[4], last[5] = max(last[1], y), max(last[3], b), last[4] + b - a, last[5] + 1
            else: out.append([x, y, a, b, b - a, 1])
        return out


def place(labels, wide):
    """Puts each label, in this order, where no other one is. A label is moved to the left as much as it is to the right
    in the picture, so it never gets out of it."""
    taken, out = [], []
    for x, text in labels:
        w = wide(text)
        low = x - w * x / 1000
        if all(low >= b + 8 or low + w <= a - 8 for a, b in taken): taken.append((low, low + w)); out.append((x, text))
    return out


STEPS = [s * 1000 for s in (1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10800, 21600, 43200, 86400)]


def ticks(axis, tz):
    step = next((s for s in STEPS if axis.shown / s <= 5.2), None) or -(-axis.shown // (5 * 86_400_000)) * 86_400_000
    skew = int(tz.utcoffset(None).total_seconds() * 1000)
    seconds = step < 60_000 or axis.shown < 300_000
    first = [axis.start] + [b for _, b in axis.cuts]
    t = -(-(axis.start + skew) // step) * step - skew
    rest = []
    while t <= axis.end:
        if not any(a < t < b for a, b in axis.cuts): rest.append(t)
        # A cut can be of years: nobody looks at each step of it.
        t = next((-(-(b + skew) // step) * step - skew for a, b in axis.cuts if a < t < b), t + step)
    shown = place([(axis.x(t), t) for t in first + [t for t in rest if t not in first]], lambda t: 150 if seconds or t in first else 112)
    out, day = [], None
    for x, t in sorted(shown):
        when = here(t, tz)
        out.append((x, when.strftime("%H:%M:%S" if seconds or t in first else "%H:%M"),
                    when.strftime("%b %d") if when.date() != day else ""))
        day = when.date()
    return out


# ---- the page ----------------------------------------------------------------------------------
def pc(units): return f"{units / 10:.2f}".rstrip("0").rstrip(".") + "%"
def at(x): return f"left:{pc(x)};transform:translateX(-{pc(x)})"
def bars(pieces, y, high): return "".join(f"M{x:.4g} {y}H{z:.4g}v{high}H{x:.4g}z" for x, z, *_ in pieces)
def tag(axis): return lambda text: 14 * 1.9 * len(str(text))


def picture(s, axis, tz, rows, rule):
    """One row for each of these agents, below the same clock."""
    out, waits = ['<div class="chart">'], axis.drawn()
    lines = ticks(axis, tz)
    out.append('<div class="behind" aria-hidden="true">')
    out += [f'<i class="grid" style="left:{pc(x)}"></i>' for x, _, _ in lines]
    out += [f'<i class="calm" style="left:{pc(x)};width:{pc(y - x)}"></i>' for x, y, *_ in waits]
    out += [f'<i class="cut" style="left:{pc(axis.x(a))};width:{pc(axis.wide)}"></i>' for a, _ in axis.cuts]
    if rule: out += [f'<i class="round" style="left:{pc(axis.x(r[1]))}"></i>' for r in s["rounds"]]
    out.append("</div>")
    row = lambda kind, name, value, inside, deep=0: out.append(
        f'<div class="row {kind}"><div class="who" style="padding-left:{min(deep, 4) * 12}px"><span>{name}</span>'
        f"<b>{value}</b></div><div class=\"track\">{inside}</div></div>")
    clock = "".join(f'<span style="{at(x)}">{a}{f"<small>{b}</small>" if b else ""}</span>' for x, a, b in lines)
    row("clock", "Time", offset(tz), clock)
    n = len(s["rounds"])
    step = 1 if rule else next((k for k in (5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000) if n / k <= 6), n)
    marks = place([(axis.x(r[1]), r[0]) for r in s["rounds"] if step == 1 or r[0] == 1 or r[0] % step == 0], tag(axis))
    small, last = [], -LEAST
    for r in s["rounds"]:
        x = axis.x(r[1])
        if x - last >= LEAST: small.append(x); last = x
    inside = "".join(f'<span style="{at(x)}">{k}</span>' for x, k in marks)
    row("rounds", "Rounds", count(n), inside + "".join(f'<i style="left:{pc(x)}"></i>' for x in small))
    cuts = set(axis.cuts)
    cutted = lambda a, b: any(c <= a and b <= d for c, d in cuts)
    # How long it was, only where it fits inside of its own wait.
    said = [((x + y) / 2, time(b - a)) for x, y, a, b in waits if y - x >= 20 * len(time(b - a))]
    inside = "".join(f'<i style="left:{pc(x)};width:{pc(y - x)}"></i>' for x, y, a, b in waits if not cutted(a, b))
    inside += "".join(f'<span style="left:{pc(x)};transform:translateX(-50%)">{t}</span>' for x, t in said)
    row("waiting", "Nobody working", time(s["waiting"]), inside)
    for a, deep in rows:
        work = axis.join(a["spans"])
        end = axis.join([(t, t + ms) for who, t, ms in s["path"] if who == a["id"]])
        svg = f'<svg viewBox="0 0 1000 18" preserveAspectRatio="none" aria-hidden="true"><path class="work" d="{bars(work, 1, 10)}"/>'
        svg += f'<path class="end" d="{bars(end, 13, 4)}"/></svg>'
        row("agent", esc(called(a)), span(a["working"]), svg, deep)
    return "".join(out) + "</div>"


def table(names, rows, kind=""):
    """A name that begins with `>` has numbers. The first cell of each row says what it is about."""
    right = [n.startswith(">") for n in names]
    names = [n.removeprefix(">") for n in names]
    cls = lambda i: ' class="n"' if right[i] else ""
    head = "".join(f'<th scope="col"{cls(i)}>{n}</th>' for i, n in enumerate(names))
    body = "".join("<tr>" + "".join(
        f'<th scope="row"{cls(i)} data-name="{names[i]}"><div>{c}</div></th>' if i == 0 else f'<td{cls(i)} data-name="{names[i]}"><div>{c}</div></td>'
        for i, c in enumerate(row)) + "</tr>" for row in rows)
    return f'<div class="scroll"><table class="{kind}"><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table></div>'


def split(rows, chosen, make, rest):
    """The ones that were chosen, and the rest when somebody asks for them."""
    out = make([r for r, yes in zip(rows, chosen) if yes])
    others = [r for r, yes in zip(rows, chosen) if not yes]
    return out + (f"<details><summary>{rest(len(others))}</summary>{make(others)}</details>" if others else "")


def longest(rows, key):
    best = sorted(range(len(rows)), key=lambda i: (-key(rows[i]), i))[:MOST]
    return [i in best for i in range(len(rows))]


def page(s, tz):
    axis, waited = Axis(s), held(s)
    first, last = here(axis.start, tz), here(axis.end, tz)
    days = first.date() != last.date()
    when = lambda t: here(t, tz).strftime("%b %d %H:%M:%S" if days else "%H:%M:%S")
    begun, ended = here(s["started"], tz), here(s["ended"], tz)
    until = ended.strftime("%a %b %d %Y, %H:%M:%S" if begun.date() != ended.date() else "%H:%M:%S")
    by = {a["id"]: a for a in s["agents"]}
    tokens = s["tokens"]
    most = max(k for k, v in s["at_once"].items() if v or not k)
    money = ("unknown", f"more than {usd(s['usd'])}: no price for {esc(', '.join(s['no_price']))}") if s["no_price"] else (usd(s["usd"]), "by the table of prices")
    tiles = [("Took", time(s["elapsed"]), "from the first message to the last answer"),
             ("Worked", time(s["working"]), f"{percent(s['working'] / max(s['elapsed'], 1))}: at least one agent was at work"),
             ("Waited", time(s["waiting"]), "no agent was at work, nearly always because it was the turn of the person"),
             ("Cost", *money),
             ("Agents", count(len(s["agents"]) - 1), f"and the main one. At most {most} at once"),
             ("Rounds", count(len(s["rounds"])), "messages of the person"),
             ("Requests", count(s["requests"]), "to the model"),
             ("Tokens", count(sum(tokens)), f"{count(sum(tokens) - tokens[1])} in, {count(tokens[1])} out")]
    top = sorted((a for a in s["agents"] if waited[a["id"]][0]), key=lambda a: -waited[a["id"]][0])[:3]
    lead = "; ".join(f"<b>{esc(called(a))}</b>, {time(waited[a['id']][0])} ({percent(waited[a['id']][0] / s['working'])})" for a in top)
    notes = []
    if s["broken"]: notes.append(f"{many(s['broken'], 'line')} of its files {'is' if s['broken'] == 1 else 'are'} broken, and not counted.")
    if s["unread"]: notes.append(f"{many(s['unread'], 'file')} could not be read: what they have is missing here.")
    if s["untimed"]: notes.append(f"{many(s['untimed'], 'request')} without a time: they are in the cost and not in the picture.")

    rows, chosen = tree(s["agents"]), pick(s)
    yes = [a["id"] in chosen for a, _ in rows]
    rule = len(s["rounds"]) <= MOST
    drawing = split(rows, yes, lambda some: picture(s, axis, tz, some, rule), lambda n: f"The other {many(n, 'agent')}: the end waited less for them")
    cut = ""
    if axis.cuts:
        gone = sum(b - a for a, b in axis.cuts)
        cut = (f" {many(len(axis.cuts), 'long wait').capitalize()} of {time(gone)}{' in all' if len(axis.cuts) > 1 else ''} "
               f"{'is' if len(axis.cuts) == 1 else 'are'} cut short, so {time(axis.shown)} fill the rest.")
        outside = sum(b - a for a, b in axis.cuts if (a, b) not in axis.waits)
        if outside:
            cut += (f" {time(outside)} of that are before the first answer or after the last one, next to a message that nothing came of, "
                    "and do not count as waited.")
    near = LEAST / axis.unit
    legend = ('<p class="legend"><span><i class="k work"></i>worked</span><span><i class="k end"></i>the end was waiting for this agent</span>'
              '<span><i class="k calm"></i>nobody was working</span>' + ('<span><i class="k cut"></i>a long wait, cut short</span>' if axis.cuts else "") +
              '<span><i class="k round"></i>a round starts</span></p>')

    def agents(some):
        return table(["Agent", "Launched by", ">First", ">Last", ">Worked", ">The end waited", ">Requests", ">Tokens in", ">Tokens out", ">Cost"], [[
            f"{esc(called(a))}<small>{esc(a['kind'] or 'unknown')}, {esc(', '.join(a['models']))}</small>",
            "" if a["id"] == "main" else esc(called(by[a["parent"]])) if a["parent"] in by else "unknown",
            when(a["spans"][0][0]) if a["spans"] else "unknown", when(a["spans"][-1][1]) if a["spans"] else "unknown", span(a["working"]),
            span(waited[a["id"]][0]), count(a["requests"]), count(sum(a["tokens"]) - a["tokens"][1]), count(a["tokens"][1]),
            cost(a["usd"], a["no_price"])] for a, _ in some], "stack")
    def pieces(a):
        out = [(p[2], 0, "worked", p) for p in axis.join(a["spans"])]
        out += [(p[2], 1, "the end was waiting for it", p) for p in axis.join([(t, t + ms) for w, t, ms in s["path"] if w == a["id"]])]
        return [[when(p[2]), when(p[3]), time(p[4]), what + (f", in {p[5]} pieces" if p[5] > 1 else "")] for _, _, what, p in sorted(out, key=lambda o: o[:2])]
    all_pieces = {a["id"]: pieces(a) for a, _ in rows}
    opened = " open" if sum(map(len, all_pieces.values())) <= OPEN else ""
    def each(some):
        return '<div class="each">' + "".join(f"<details{opened}><summary>{esc(called(a))}<small>{f"from {when(a['spans'][0][0])}, " if a["spans"] else ""}worked {span(a['working'])}, the end waited {span(waited[a['id']][0])}</small></summary>"
                       + table(["From", "To", ">For", "What"], all_pieces[a["id"]]) + "</details>" for a, _ in some) + "</div>"
    r = s["rounds"]
    waits = axis.drawn()
    tiny = len(axis.waits) - len(waits)
    tiny_ms = s["waiting"] - sum(w[3] - w[2] for w in waits)
    rounds = split(r, longest(r, lambda x: x[3]), lambda some: table(["Round", ">Started", ">Took", ">Worked", ">Requests", ">Cost"], [
        [x[0], when(x[1]), span(x[2] - x[1]), span(x[3]), count(x[4]), cost(x[5], x[6])] for x in some], "tight"), lambda n: f"The other {many(n, 'round')}")
    empty = split(waits, longest(waits, lambda w: w[3] - w[2]), lambda some: table(["From", "To", ">For", "In the picture"], [
        [when(w[2]), when(w[3]), time(w[3] - w[2]), "cut short" if any(c[0] <= w[2] and w[3] <= c[1] for c in axis.cuts) else "to scale"] for w in some]),
        lambda n: f"The other {many(n, 'wait')}") if waits else ""
    if tiny: empty += f'<p class="quiet">{"And " if waits else ""}{many(tiny, "wait")} of less than {time(near)}, {time(tiny_ms)} in all: too short for the picture.</p>'
    note = "The longest ones, by the clock. " if len(r) > MOST else ""
    note2 = "The longest ones, by the clock. " if len(waits) > MOST else ""
    joined = f" What is less than {time(near)} apart is drawn as one piece, and it is one row in the tables." if any(
        p[5] > 1 for a in s["agents"] for p in axis.join(a["spans"])) else ""
    short = f" {many(tiny, 'wait').capitalize()} of less than {time(near)} {'is' if tiny == 1 else 'are'} not drawn: {time(tiny_ms)} in all." if tiny else ""
    css = "STYLE"
    name = esc(s["project"] or "unknown project")
    return f"""<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:">
<meta name="viewport" content="width=device-width, initial-scale=1">
<link rel="icon" href="data:,">
<title>{name}, session {s['id'][:8]}</title>
<style>
{css}</style>
<main>
<header><h1>{name}, session {s['id'][:8]}</h1>
<p class="quiet">{begun.strftime('%a %b %d %Y, %H:%M:%S')} to {until}. Every time is {offset(tz)}.</p></header>
<dl class="tiles">{''.join(f'<div><dt>{a}</dt><dd>{b}</dd><dd>{c}</dd></div>' for a, b, c in tiles)}</dl>
{f'<p class="lead">Who the end was waiting for, the most: {lead}.</p>' if lead else ''}
{f'<p class="quiet">{" ".join(notes)}</p>' if notes else ''}
<section><h2>When each agent worked</h2>
<p class="quiet">The picture goes from {when(axis.start)} to {when(axis.end)}.{cut}{joined}{short} The number next to each name is how long it worked.{f' It has the {len(chosen)} agents that matter most for the end.' if len(chosen) < len(rows) else ''}</p>
<figure>{legend}{drawing}</figure></section>
<section><h2>The same in numbers</h2>
<h3>Agents</h3><p class="quiet"><b>main</b> is the one that the person writes to. In the picture, a name further to the right was launched by the one above it. <b>The end waited</b> shares out all the time that the session worked: each moment is of the one agent that the rest was waiting for, also while it was being launched and while its answer was read. To end sooner, begin with the largest.</p>
{split(rows, yes, agents, lambda n: f"The other {many(n, 'agent')}")}
<h3>Rounds</h3><p class="quiet">{note}A round goes from one message of the person to the next one.</p>
{rounds}
<h3>When nobody was working</h3><p class="quiet">{note2}{"Nearly always because it was the turn of the person." if axis.waits else "There was no such moment."}</p>
{empty}
<h3>Agent by agent, piece by piece</h3>
{split(rows, yes, each, lambda n: f"The other {many(n, 'agent')}")}
</section>
<footer class="quiet">Made by cc-past, from what Claude Code wrote down. It has no word of what was said.</footer>
</main>
</html>
"""
