"""Is what a page says what --json says? With numbers written here in another way than in the program.

pages.py MANY
"""
import json
import os
import re
import shutil
import sys
import tempfile
from datetime import datetime
from html.parser import HTMLParser
from zoneinfo import ZoneInfo

import check
import damage
import random
import reference
import world
from check import PRICES, run, say

VOID = {"meta", "link", "br", "img", "input", "hr"}


def digits(value):
    size = abs(value)
    text = "%.*f" % (0 if size >= 99.95 else 1 if size >= 9.995 else 2 if size >= 0.9995 or size == 0 else 3, value)
    return text.rstrip("0").rstrip(".") if "." in text else text


def time_(ms):
    if ms < 999.5:
        return digits(ms) + " ms"
    if ms < 59950:
        return digits(ms / 1000) + " s"
    seconds = int(ms / 1000 + 0.5)
    if seconds < 3600:
        return "%dm %02ds" % (seconds // 60, seconds % 60)
    minutes = int(ms / 60000 + 0.5)
    return "%dh %02dm" % (minutes // 60, minutes % 60)


def money(one):
    usd = lambda value: "$%.2f" % value if value == 0 or value >= 1 else "$%.4f" % value
    if one["cost_usd"] is not None:
        return usd(one["cost_usd"])
    return "at least " + usd(one["cost_known_usd"]) if one["cost_known_usd"] > 0 else "unknown"


def count(value):
    return format(value, ",")


class Page(HTMLParser):
    """The tables, the drawing, and whether every tag is closed."""

    def __init__(self, text):
        super().__init__(convert_charrefs=True)
        self.open, self.bad, self.tables, self.title, self.rows, self.where, self.text = [], [], {}, None, [], None, ""
        self.bars, self.tags = [], set()
        self.feed(text)
        self.close()
        if self.open:
            self.bad.append(("never closed", self.open))

    def handle_starttag(self, tag, attributes):
        told = dict(attributes)
        self.tags.add(tag)
        for name, value in attributes:
            if name.startswith("on") or name in ("style", "src", "href"):
                self.bad.append((tag, name, value))
        if tag not in VOID:
            self.open.append((tag, told.get("class", "")))
        if tag in ("h2", "th", "td", "b", "title"):
            self.text = ""
        if tag == "tr":
            self.rows.append([])
        if tag == "tbody":
            self.rows = []
        if tag == "div" and told.get("class") == "row":
            self.bars.append(dict(who="", work=[], path=[]))
        if tag == "rect" and self.bars and any(one[0] == "g" for one in self.open):
            kind = [one[1] for one in self.open if one[0] == "g"][-1]
            self.bars[-1][kind].append((float(told["x"].rstrip("%")), float(told["width"].rstrip("%"))))

    def handle_startendtag(self, tag, attributes):
        self.handle_starttag(tag, attributes)
        if tag not in VOID:
            self.handle_endtag(tag)

    def handle_endtag(self, tag):
        if not self.open or self.open[-1][0] != tag:
            self.bad.append(("closed too soon", tag, self.open[-3:]))
            return
        self.open.pop()
        if tag == "h2":
            self.title = self.text
        if tag in ("td", "th") and self.rows:
            self.rows[-1].append(self.text)
        if tag == "tbody":
            self.tables[self.title], self.rows = self.rows, []
        if tag == "b" and self.bars and not self.bars[-1]["who"]:
            self.bars[-1]["who"] = self.text

    def handle_data(self, data):
        self.text += re.sub("[\u2066-\u2069]", "", data)


def look(root, prices, session, zone, seed):
    code, out, err = run("show", session, "--json", "--from", root, "--prices", prices)
    if code:
        return
    want = json.loads(out)
    path = os.path.join(root, "..", "page.html")
    code, out, err = run("page", session, "--from", root, "--prices", prices, "--out", path, env=dict(TZ=zone))
    say(code == 0, "a page", (seed, session, code, err))
    text = open(path, encoding="utf-8").read()
    page = Page(text)
    where = (seed, session[:8], zone)
    say(not page.bad and "script" not in page.tags, "a page is well made", (where, page.bad[:5]))
    at = lambda moment: datetime.fromtimestamp(reference.ms(moment) / 1000, ZoneInfo(zone))
    days = {at(want["started"]).date(), at(want["ended"]).date()} | {at(one["started"]).date() for one in want["by_round"]}
    hour = lambda moment: (at(moment).strftime("%d %b %H:%M:%S").lstrip("0") if len(days) > 1 else at(moment).strftime("%H:%M:%S")) if moment else "never"
    each = {}
    for piece in want["path"]:
        each[piece["agent"]] = each.get(piece["agent"], 0) + piece["ms"]
    agents = page.tables["Agents"]
    say(len(agents) == len(want["by_agent"]), "a row for each agent", where)
    for row, one in zip(agents, want["by_agent"]):
        tokens = one["tokens"]
        told = [hour(one["started"]), hour(one["ended"]), count(one["stretches"]), time_(one["working_ms"]), time_(each.get(one["agent"], 0)), count(one["requests"]), count(one["tools"]), money(one)]
        told += [count(tokens[kind]) for kind in reference.KINDS] + [", ".join(one["models"]) or "none", one["effort"] or "unknown", one["agent"]]
        say(row[3:] == told, "an agent in the page", (where, row, told))
        say((one["name"] or one["agent"]) in row[0] and row[1] == (one["type"] or "unknown"), "the name of an agent", (where, row[:3], one["name"], one["type"]))
    rounds = [[str(one["n"]), hour(one["started"]), hour(one["ended"]), time_(reference.ms(one["ended"]) - reference.ms(one["started"])), time_(one["working_ms"]), count(one["requests"]), money(one)] for one in want["by_round"]]
    say(page.tables["Rounds"] == rounds, "the rounds in the page", (where, page.tables["Rounds"][:3], rounds[:3]))
    tools = [[one["tool"], count(one["calls"]), count(one["failed"]), count(one["unfinished"])] + ([time_(one["total_ms"]), time_(one["longest_ms"])] if one["calls"] > one["unfinished"] else ["unknown"] * 2) for one in want["by_tool"]]
    say(page.tables["Tools"] == tools, "the tools in the page", (where, page.tables["Tools"][:3], tools[:3]))
    once = [["nobody" if many == "0" else many, time_(ms)] for many, ms in want["at_once"]["ms"].items()]
    say([row[:2] for row in page.tables["How many at once"]] == once, "how many at once in the page", (where, page.tables["How many at once"][:3], once[:3]))
    pieces = [row for row in page.tables["The path, in order"] if row[0] != "nobody"]
    say([row[3] for row in pieces] == [time_(piece["ms"]) for piece in want["path"]], "the path in the page", (where, pieces[:3], want["path"][:3]))
    spans = [span for one in want["by_agent"] for span in one["spans"]]
    say(len(page.tables["Stretches"]) == len(spans), "the stretches in the page", where)
    # The drawing: in order, inside, and the same moment always in the same place.
    say(len(page.bars) == len(want["by_agent"]), "a row of the drawing for each agent", where)
    moments = {}
    for bars, one in zip(page.bars, want["by_agent"]):
        say(len(bars["work"]) == len(one["spans"]), "a bar for each stretch", (where, one["agent"]))
        for (x, wide), span in zip(bars["work"], one["spans"]):
            moments.setdefault(reference.ms(span["started"]), set()).add(x)
            moments.setdefault(reference.ms(span["ended"]), set()).add(round(x + wide, 3))
        own = [piece for piece in want["path"] if piece["agent"] == one["agent"]]
        say(len(bars["path"]) == len(own), "a bar for each piece of the path", (where, one["agent"]))
        for (x, wide), piece in zip(bars["path"], own):
            start = reference.ms(piece["started"])
            moments.setdefault(start, set()).add(x)
            moments.setdefault(start + piece["ms"], set()).add(round(x + wide, 3))
    before = -1
    for moment in sorted(moments):
        places = moments[moment]
        say(max(places) - min(places) <= 0.005 and min(places) >= before - 0.005 and 0 <= min(places) and max(places) <= 100.005, "the same moment is in the same place, and later is to the right", (where, moment, sorted(places), before))
        before = max(places)
    os.remove(path)


def main():
    many = int(sys.argv[1]) if len(sys.argv) > 1 else 30
    top = tempfile.mkdtemp()
    prices = os.path.join(top, "prices.toml")
    check.table(prices, PRICES)
    for seed in range(2000, 2000 + many):
        root = os.path.join(top, "w%d" % seed)
        world.make(root, seed, sessions=4)
        if seed % 3 == 0:
            damage.hurt(root, random.Random(seed))
        code, out, err = run("list", "--json", "--from", root)
        for one in check.lines(out):
            for zone in ("UTC", "America/New_York"):
                try:
                    look(root, prices, one["session"], zone, seed)
                except Exception as problem:
                    say(False, "a step fell over", (seed, one["session"], repr(problem)[:600]))
        shutil.rmtree(root)
    print("%d right, %d wrong" % (check.good, check.bad))


if __name__ == "__main__":
    main()
