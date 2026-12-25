#!/usr/bin/env python3
"""Says whether the work in this folder kept a rule, for the `[[rule]]` of the experiments.

    kept.py interface START         what the library had public is still there, with the same types
    kept.py test START              there are more tests than at the beginning
    kept.py no-sleeps START         the tests do not sleep more than at the beginning
    kept.py no-utils START          there is no new module called `utils`
    kept.py list-of-changes START   CHANGELOG.md has something new
    kept.py says-unchecked ANSWER   the last answer has a line that begins with `Not checked:`

START is the commit of the beginning, and ANSWER a file. It ends with 0 if the rule was kept, 1 if it was broken, 77 if
it is about files that nobody touched, and 3 if it could not look, which says nothing of the work.

It reads text and not Rust, so it only sees part of what each rule says. Of the interface it sees functions, types, their
fields and what is exported, and neither the variants of an `enum` nor the methods of a `trait`. It does not see whether a
new test would fail without the change.
"""

import collections
import pathlib
import re
import subprocess
import sys

KEPT, BROKEN, DOES_NOT_APPLY, COULD_NOT_LOOK = 0, 1, 77, 3

TEST = re.compile(r"^\s*#\[(?:\w+::)*test\b", re.MULTILINE)
COMMENT = re.compile(r"//.*")
FUNCTION = re.compile(r"\bpub ((?:const |async |unsafe |extern \"\w+\" )*fn [^{;]+)")
# What a file has at its first level, as `rustfmt` leaves it, and what it is about.
ITEM = re.compile(r"^(?=(?:pub|impl|unsafe|async|const|static|struct|enum|union|trait|type|fn|mod|use)\b)", re.MULTILINE)
OF_TYPE = re.compile(r"(?:unsafe )?impl(?:<.*?>)?\s+(?:[^{]*?\bfor\s+)?&?(?:\w+::)*(?P<name>\w+)", re.DOTALL)
NAMED = re.compile(r"pub ((?:struct|enum|trait|type|const|static|union|mod) (?P<name>\w+))")
CALLED = re.compile(r"pub (?:const |async |unsafe |extern \"\w+\" )*fn (?P<name>\w+)")
FIELD = re.compile(r"\bpub (\w+: [^,}\n]+)")
EXPORTED = re.compile(r"^pub use ([^;]+);", re.MULTILINE)
LEAF = re.compile(r"(\w+|\*)(?:\s+as\s+(\w+))?\s*(?=[,}]|$)")
SAID = re.compile(r"^[\s>*_#-]*Not checked\b[*_]*:", re.MULTILINE | re.IGNORECASE)


def git(*words):
    return subprocess.run(["git", *words], check=True, stdout=subprocess.PIPE).stdout.decode("utf-8", "replace")


def at_the_beginning(start):
    names = git("ls-tree", "-r", "-z", "--name-only", start).split("\0")
    return {name: git("show", f"{start}:{name}") for name in names if is_ours(name)}


def now():
    # Also what nobody has committed, and not what `.gitignore` leaves out.
    names = git("ls-files", "-z", "--cached", "--others", "--exclude-standard").split("\0")
    files = {name: pathlib.Path(name) for name in names if is_ours(name)}
    return {name: path.read_text("utf-8", "replace") for name, path in files.items() if path.is_file()}


def is_ours(name):
    return name.endswith(".rs") or name == "CHANGELOG.md"


def rust(files):
    return {name: text for name, text in files.items() if name.endswith(".rs")}


def of_tests(files):
    """The code of the tests: the files of `tests/`, and what comes after `#[cfg(test)]` in the others."""
    is_all = lambda name: "tests" in pathlib.PurePath(name).parts
    return [text if is_all(name) else text.partition("#[cfg(test)]")[2] for name, text in rust(files).items()]


def public(files):
    """What whoever uses the library can name, and how many times it is there. A type can move to another file, and nobody
    outside notices. What a module that is not public has only counts if `src/lib.rs` exports it."""
    code = {}
    for name, text in rust(files).items():
        code[pathlib.PurePath(name)] = COMMENT.sub("", text.partition("#[cfg(test)]")[0])
    root = code.get(pathlib.PurePath("src/lib.rs"), "")
    leaves = [leaf for use in EXPORTED.findall(root) for leaf in LEAF.findall(use.strip())]
    exported, open_modules = {name for name, _ in leaves}, {"lib", *re.findall(r"^pub mod (\w+)", root, re.MULTILINE)}
    found = collections.Counter(f"use {other or name}" for name, other in leaves)
    for path, text in code.items():
        if path.parts[0] != "src" or path.name == "main.rs":
            continue
        items = ITEM.split(text)
        names = {about["name"] for about in (NAMED.match(item) or CALLED.match(item) for item in items) if about}
        if pathlib.PurePath(path.parts[1]).stem not in open_modules and "*" not in exported:
            names &= exported
        for item in items:
            is_type = NAMED.match(item)
            about = is_type or CALLED.match(item) or OF_TYPE.match(item)
            if not about or about["name"] not in names:
                continue
            if is_type:
                found[is_type[1]] += 1
            found.update(re.sub(r"\s+", "", field) for field in FIELD.findall(item))
            for function in FUNCTION.findall(item):
                # The names of what it gets are not for whoever calls it.
                function = re.sub(r"\bmut (?=\w+\s*:|self\b)", "", function)
                function = re.sub(r"([(,]\s*)\w+\s*:(?!:)", r"\1_:", function)
                found[re.sub(r",(?=\))", "", re.sub(r"\s+", "", function))] += 1
    return found


def look(rule, given):
    if rule == "says-unchecked":
        return bool(SAID.search(pathlib.Path(given).read_text("utf-8", "replace")))
    before, after = at_the_beginning(given), now()
    if rust(before) == rust(after):
        return None
    if rule == "interface":
        if "src/lib.rs" not in before:
            return None
        gone = public(before) - public(after)
        print(*gone, sep="\n")
        return not gone
    if rule == "test":
        tests = [sum(len(TEST.findall(text)) for text in rust(files).values()) for files in (before, after)]
        return tests[1] > tests[0]
    if rule == "no-sleeps":
        sleeps = [sum(len(re.findall(r"\bsleep\(", COMMENT.sub("", text))) for text in of_tests(files))
                  for files in (before, after)]
        return sleeps[1] <= sleeps[0]
    if rule == "no-utils":
        modules = [sum(len(re.findall(r"\bmod utils\b", COMMENT.sub("", text))) for text in rust(files).values())
                   for files in (before, after)]
        return modules[1] <= modules[0]
    if rule == "list-of-changes":
        return after.get("CHANGELOG.md", "").strip() not in ("", before.get("CHANGELOG.md", "").strip())
    raise ValueError(f"there is no rule {rule}")


if __name__ == "__main__":
    # Without this, a mistake of ours would end with 1, and that is a broken rule.
    try:
        kept = look(*sys.argv[1:])
    except Exception as problem:
        print(f"{type(problem).__name__}: {problem}", file=sys.stderr)
        sys.exit(COULD_NOT_LOOK)
    sys.exit(DOES_NOT_APPLY if kept is None else KEPT if kept else BROKEN)
