#!/usr/bin/env python3
"""Checks what the documents say of the repository: that links lead somewhere and that metrics are the ones we have.

    python3 scripts/check_docs.py             every Markdown file that Git knows, or would
    python3 scripts/check_docs.py --building  what docs/architecture.md announces may still not be there

- A relative link leads to a file or folder of the repository, and `#something` to a heading of it.
- A metric that is named in a document is in docs/metrics.md, or in the README of a crate, which can have others.

It needs nothing but Python and Git, and asks nobody outside. It ends with 0, or with 1 and a line for each problem.
"""

import pathlib
import re
import subprocess
import sys
import unicodedata
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parent.parent
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})")
HEADING = re.compile(r"^ {0,3}(#{1,6})\s+(.*?)\s*#*\s*$")
CODE = re.compile(r"(`+)(.+?)\1")
# [words](place "title"), also with a picture inside of the words.
INLINE = re.compile(r"\[(?:[^\[\]]|\[[^\[\]]*\](?:\([^()]*\))?)*\]\(\s*<?((?:[^()\s<>]|\([^()\s]*\))*)>?(?:\s+[\"'(][^)]*)?\s*\)")
INSIDE = re.compile(r"!\[[^\[\]]*\]\(\s*([^()\s]+)[^()]*\)")
DEFINED = re.compile(r"^ {0,3}\[[^\]]+\]:\s*<?(\S+?)>?(?:\s|$)")
HTML = re.compile(r"<(?:a|img)\b[^>]*?\b(?:href|src)\s*=\s*[\"']([^\"']+)[\"']", re.IGNORECASE)
ANCHOR = re.compile(r"<[a-z]+\b[^>]*?\b(?:id|name)\s*=\s*[\"']([^\"']+)[\"']", re.IGNORECASE)
# What the name of a metric looks like: a prefix of the ones in Prometheus, or a unit at the end.
METRIC = re.compile(
    r"(?:cc_lab|claude_code)_[a-zA-Z0-9_]+"
    r"|[a-z][a-z0-9_]*_(?:ms|ms_p\d+|bytes|ratio|usd|mj|per_h|tokens|tps|rate)"
    r"|tps_[a-z0-9_]+"
)


def prose(text):
    """The lines that are not inside of a block of code, with their numbers."""
    fence = None
    for number, line in enumerate(text.splitlines(), 1):
        mark = FENCE.match(line)
        if fence:
            if mark and mark[1].startswith(fence) and not line.strip().strip(fence[0]):
                fence = None
        elif mark:
            fence = mark[1]
        else:
            yield number, line


def slug(heading):
    """What GitHub calls a heading in a link."""
    words = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", heading)
    words = re.sub(r"<[^>]+>", "", words)
    kept = (one for one in words.lower() if one in " -_" or unicodedata.category(one)[0] in "LNM")
    return "".join(kept).strip().replace(" ", "-")


def anchors(path):
    """Every `#something` that a Markdown file has."""
    found, seen = set(), {}
    for _, line in prose(path.read_text(encoding="utf-8")):
        found.update(ANCHOR.findall(line))
        heading = HEADING.match(line)
        if heading:
            name = slug(heading[2])
            times = seen.get(name, 0)
            seen[name] = times + 1
            found.add(f"{name}-{times}" if times else name)
    return found


def links(text):
    """Every place that a Markdown file leads to, with the number of its line."""
    for number, line in prose(text):
        # What is in code is not a link, but the words of a link can be code.
        plain = CODE.sub(lambda code: "x" * len(code[0]), line)
        for pattern in (INLINE, INSIDE, DEFINED, HTML):
            for found in pattern.finditer(plain):
                yield number, found[1]


def metrics(text):
    """The metrics that a text names, in code, with the number of their line."""
    for number, line in prose(text):
        for code in CODE.finditer(line):
            name = code[2].strip().split("{")[0]
            if METRIC.fullmatch(name):
                yield number, name


def announced(root):
    """The parts that docs/architecture.md says that there are or will be."""
    path = root / "docs/architecture.md"
    text = path.read_text(encoding="utf-8") if path.exists() else ""
    names = re.findall(r"^\| \[`([a-z-]+)`\]", text, re.MULTILINE)
    return {root / "fixtures", *(root / "crates" / name for name in names)}


def check(root, files, building=False):
    """What is wrong, as `file:line: problem`."""
    problems, known = [], {}
    pending = announced(root) if building else set()
    metrics_file = root / "docs/metrics.md"
    listed = set()
    for path in [metrics_file, *(root / "crates").glob("*/README.md")]:
        if path.exists():
            listed.update(name for _, name in metrics(path.read_text(encoding="utf-8")))
    for path in files:
        text = path.read_text(encoding="utf-8")
        where = path.relative_to(root)

        def say(number, problem):
            problems.append(f"{where}:{number}: {problem}")

        for number, place in links(text):
            address = urllib.parse.urlsplit(place)
            if address.scheme or address.netloc:
                continue
            to = urllib.parse.unquote(address.path)
            target = path if not to else (root / to.lstrip("/") if to.startswith("/") else path.parent / to).resolve()
            if target != root and root not in target.parents:
                say(number, f"{place} is outside of the repository")
            elif not target.exists():
                missing = {target, *target.parents} & {one for one in pending if not one.exists()}
                if not missing:
                    say(number, f"{place} is not there")
            elif address.fragment and target.suffix == ".md":
                if target not in known:
                    known[target] = anchors(target)
                if urllib.parse.unquote(address.fragment) not in known[target]:
                    say(number, f"{place}: there is no such heading")
        if where.parts[0] != "crates" and path != metrics_file:
            for number, name in metrics(text):
                # A part that is not here yet can have it in its README. The ones of Prometheus are nobody else's.
                later = any(not one.exists() for one in pending) and not name.startswith(("cc_lab_", "claude_code_"))
                if name not in listed and not later:
                    say(number, f"`{name}` is not in docs/metrics.md, nor in the README of a crate")
    return problems


def main():
    if set(sys.argv[1:]) - {"--building"}:
        print(__doc__.strip(), file=sys.stderr)
        return 0 if sys.argv[1] in ("-h", "--help") else 2
    command = ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "*.md"]
    names = subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout.decode().split("\0")
    files = [ROOT / name for name in sorted(set(names)) if name and (ROOT / name).is_file()]
    problems = check(ROOT, files, building="--building" in sys.argv)
    print("\n".join(problems) or f"{len(files)} documents, and every link and metric is there")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
