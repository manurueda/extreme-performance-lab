"""Reads a page as a file: what is in it for somebody without JavaScript, and what it would ask from somebody else."""

import re
from html.parser import HTMLParser

VOID = set("area base br col embed hr img input link meta source track wbr".split())
# What is inside of these is not for reading.
SILENT = {"head", "script", "style", "template"}
# Links of these kinds make a browser ask for something. Others, such as `canonical`, only say something.
FETCHED = re.compile(r"stylesheet|icon|preload|prefetch|preconnect|prerender|manifest", re.IGNORECASE)
INSIDE = re.compile(r"\s*(?:$|data:|#|about:)", re.IGNORECASE)
STYLES = re.compile(r"@import\b[^;]*|url\(\s*[\"']?(?!data:|#|\s*[\"']?\s*\))[^)]*\)", re.IGNORECASE)
SCRIPTS = re.compile(
    r"\b(?:fetch|importScripts)\s*\(|\bXMLHttpRequest\b|\bWebSocket\b|\bEventSource\b|\bsendBeacon\b|\bimport\s*\("
    r"|\bimport\b[^;\"']*\bfrom\s*[\"']|\bnew\s+(?:Shared)?Worker\b|\bserviceWorker\b"
)
# What draws, with a style that says where something begins or how long it is, or as a shape of SVG.
SHAPES = set("rect path line polyline polygon circle ellipse use".split())
MEASURED = re.compile(r"(?:^|[;\s])(?:left|right|width|inset|margin|grid-column|flex|background|transform|--[\w-]+)\s*[:-]")


class Table:
    def __init__(self, place):
        self.place, self.rows = place, []

    def has(self, name):
        return any(name in cell for row in self.rows for cell, _ in row)

    def about(self, name):
        """All that the rows of somebody say, also those that share a cell with their name."""
        text, more = [], 0
        for row in self.rows:
            spans = [span for cell, span in row if name in cell]
            more = max([more, *spans])
            if more > 0:
                text += [cell for cell, _ in row]
                more -= 1
        return " | ".join(text)


class Page(HTMLParser):
    def __init__(self, text):
        super().__init__(convert_charrefs=True)
        self.place, self.open, self.tables, self.inside = 0, [], [], []
        # What somebody reads or hears, what is drawn, and what somebody else would be asked for.
        self.seen, self.drawn, self.asks, self.metas = [], [], [], []
        self.css, self.js = "", ""
        self.feed(text)
        self.close()
        self.asks += [found[0] for found in STYLES.finditer(self.css)]
        if not self.closed():
            self.asks += [f"{found[0]} in a script" for found in SCRIPTS.finditer(self.js)]
        # Names inside of a script as somebody would see them.
        self.js = re.sub(r"\\u([0-9a-fA-F]{4})", lambda found: chr(int(found[1], 16)), self.js)
        self.js = re.sub(r"\\([\"'/\\])", r"\1", self.js)

    def handle_starttag(self, tag, attrs):
        self.place += 1
        attrs = {name: value or "" for name, value in attrs}
        self.look_outside(tag, attrs)
        if tag == "meta":
            self.metas.append(attrs)
        style = attrs.get("style", "")
        self.css += f"\n{style};"
        hidden = tag in SILENT or "hidden" in attrs or bool(re.search(r"display\s*:\s*none", style))
        hidden = hidden or any(quiet for _, quiet in self.open)
        if not hidden:
            for name in ("aria-label", "title", "alt", "aria-description"):
                self.read(attrs.get(name, ""))
            if tag in SHAPES or MEASURED.search(style):
                self.drawn.append(self.place)
        # Whoever writes HTML may leave out the end of a cell or of a row.
        if tag in ("td", "th", "tr"):
            self.leave({"td", "th", "tr"} if tag == "tr" else {"td", "th"}, until="table")
        if tag == "table":
            self.tables.append(Table(self.place))
            self.inside.append(self.tables[-1])
        elif self.inside and tag == "tr":
            self.inside[-1].rows.append([])
        elif self.inside and tag in ("td", "th"):
            if not self.inside[-1].rows:
                self.inside[-1].rows.append([])
            span = attrs.get("rowspan", "1")
            self.inside[-1].rows[-1].append(["", int(span) if span.isdigit() else 1])
        if tag not in VOID:
            self.open.append((tag, hidden))

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        if tag not in VOID:
            self.handle_endtag(tag)

    def handle_endtag(self, tag):
        self.place += 1
        if any(one == tag for one, _ in self.open):
            while self.open.pop()[0] != tag:
                pass
        if tag == "table" and self.inside:
            self.inside.pop()

    def leave(self, tags, until):
        """Closes what is open of these, but not beyond."""
        at = len(self.open)
        for place in range(len(self.open) - 1, -1, -1):
            if self.open[place][0] == until:
                break
            if self.open[place][0] in tags:
                at = place
        del self.open[at:]

    def handle_data(self, text):
        self.place += 1
        tags = [tag for tag, _ in self.open]
        if "style" in tags:
            self.css += text
        elif "script" in tags:
            self.js += text
        elif not any(quiet for _, quiet in self.open):
            self.read(text)
            # Between a row and its first cell there can be space, also in a table inside of another one.
            row = self.inside[-1].rows[-1] if self.inside and self.inside[-1].rows else []
            if row and ("td" in tags or "th" in tags):
                row[-1][0] += f"{' '.join(text.split())} "

    def read(self, text):
        text = " ".join(text.split())
        if text:
            self.seen.append((self.place, text))

    def look_outside(self, tag, attrs):
        for name, value in attrs.items():
            name = name.removeprefix("xlink:")
            asks = name in ("src", "srcset", "poster", "background", "imagesrcset", "manifest")
            asks |= name == "data" and tag == "object"
            asks |= name == "href" and tag not in ("a", "area", "base", "link")
            asks |= name == "href" and tag == "link" and bool(FETCHED.search(attrs.get("rel", "")))
            if asks and not INSIDE.match(value):
                self.asks.append(f"<{tag} {name}={value[:60]!r}>")
        if tag == "meta" and attrs.get("http-equiv", "").lower() == "refresh":
            self.asks.append(f"<meta refresh {attrs.get('content', '')[:60]!r}>")

    def closed(self):
        """Whether the page itself forbids its scripts to ask anybody, whatever is written in them."""
        rules = " ".join(one.get("content", "") for one in self.metas if "security" in one.get("http-equiv", "").lower())
        rules = dict(rule.split(maxsplit=1) for rule in rules.lower().split(";") if len(rule.split()) > 1)
        return rules.get("connect-src", rules.get("default-src", "")).strip() == "'none'"

    # Asking about it.

    def text(self, after=-1, before=float("inf")):
        """What somebody reads between two places."""
        return " | ".join(text for place, text in self.seen if after < place < before)

    def tables_of(self, names):
        """The tables where all of these are."""
        return [table for table in self.tables if all(map(table.has, names))]

    def last(self, name, before):
        """The last place before another one where somebody reads this name, or how it begins. Or nothing."""
        return max((place for place, text in self.seen if place < before and name[:8] in text), default=None)
