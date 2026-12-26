"""Whether the tests see it if somebody breaks what they are about: one thing at a time, and then as it was.

    mutants.py [--check]     from the root of the repository
"""

import pathlib
import re
import subprocess
import sys
import time

ROOT = pathlib.Path("crates/cc-past/src")
ALL = [
    ("the first usage of a request counts, and not the last", "read/agent.rs", "request.tokens = tokens.unwrap_or(request.tokens);", "let _ = tokens;"),
    ("what is written for an hour counts for 5 minutes too", "read/agent.rs", "let short = short.unwrap_or_else(|| (written.unwrap_or(0) - long).max(0));", "let short = short.unwrap_or_else(|| written.unwrap_or(0));"),
    ("a line that is being written is broken", "read/agent.rs", "reader.take(line);\n                true", "reader.take(line)"),
    ("a request in two files of a session counts twice", "read.rs", "agent.requests.retain(|request| asked.insert(prints.hash_one(&request.id)));", "asked.insert(0_u64);"),
    ("an error of the program is a request", "read/agent.rs", '.filter(|_| model != "\\"<synthetic>\\"")', ""),
    ("a summary is a message", "read/agent.rs", 'if line.summary == "true" {\n            return None;\n        }', ""),
    ("the path of the project is not cleaned", "read/names.rs", "let clean = scrub(&folder.replace('\\\\', \"/\"));", "let clean = folder.replace('\\\\', \"/\");"),
    ("a day is the one of UTC", "facts.rs", "self.there(zone).date()", "{\n            let _ = zone;\n            self.there(&TimeZone::UTC).date()\n        }"),
    ("what was copied is of the session that ended last", "count/spent.rs", "(a.ended, &a.session).cmp(&(b.ended, &b.session))", "(b.ended, &b.session).cmp(&(a.ended, &a.session))"),
    ("a session is of a day only if a stretch starts in it", "count.rs", "days.since.is_none_or(|since| since <= last) && days.until.is_none_or(|until| first <= until)", "days.has(first) && first <= last"),
    ("a wait is of an agent also if a tool ended later", "count/path.rs", "own.is_none_or(|&own| own <= end).then_some(child)", "own.is_none_or(|_| end <= to).then_some(child)"),
    ("a model without a price costs nothing", "count/prices.rs", "None => no_price.push(model.to_owned()),", "None => known += 0.0 * no_price.len() as f64 + if false { no_price.push(model.to_owned()); 0.0 } else { 0.0 },"),
    ("at equal starts the order is by id", "cli/which.rs", "(Reverse(row.started), Reverse(row.ended), &row.session)", "(Reverse(row.started), Reverse(row.started), &row.session)"),
    ("a page may go below the folder of Claude Code", "cli/out.rs", ".any(|one| folder.starts_with(one))", ".any(|one| folder == one)"),
    ("--no-names leaves the project in `show`", "cli/names.rs", "self.project(&mut shown.row.project);\n        for", "for"),
    ("what breaks inside says what it was", "cli/notes.rs", "say(&broke(place));", 'say(&format!("{} {}", broke(place), panic));'),
    ("the tables do not have who the end waited for", "page/tables.rs", 'both.extend(end.iter().map(|piece| (piece, "the end was waiting for it")));', 'both.extend(end.iter().take(1).map(|piece| (piece, "the end was waiting for it")));'),
    ("a name goes into the page as it is", "page/html.rs", "'<' => out.push_str(\"&lt;\"),", ""),
    ("only one clock is said", "tell.rs", "if !all.contains(&offset) {", "if all.is_empty() {"),
    ("a pipe that closes is a failure", "cli/out.rs", "problem.kind() == ErrorKind::BrokenPipe", "problem.kind() == ErrorKind::NotFound"),
]


def main():
    for name, file, before, after in ALL:
        text = (ROOT / file).read_text()
        if text.count(before) != 1:
            sys.exit(f"{name}: it is there {text.count(before)} times")
    if "--check" in sys.argv:
        print(len(ALL), "of them, each one in its place")
        return
    seen = 0
    for name, file, before, after in ALL:
        path = ROOT / file
        text = path.read_text()
        path.write_text(text.replace(before, after))
        began = time.time()
        done = subprocess.run(["cargo", "nextest", "run", "-p", "cc-past", "--locked", "--no-fail-fast", "--cargo-quiet", "--color", "never"], capture_output=True, text=True)
        path.write_text(text)
        said = done.stdout + done.stderr
        failed = sorted(set(re.findall(r"^\s+(?:FAIL|TIMEOUT|SIGABRT) \[[^\]]*\]\s+(?:\([^)]*\)\s+)?(.*)$", said, re.M)))
        summary = re.search(r"Summary.*", said)
        if not summary:
            print(f"  it does not compile: {name}\n" + "\n".join(line for line in said.splitlines() if line.startswith("error"))[:400], flush=True)
            continue
        seen += bool(failed)
        print(f"  {'seen  ' if failed else 'NOBODY'} {name}: {len(failed)} fail, {', '.join(one.split()[-1].split('::')[-1] for one in failed[:4])} ({time.time() - began:.0f} s)", flush=True)
    print(f"{seen} of {len(ALL)} are seen")


main()
