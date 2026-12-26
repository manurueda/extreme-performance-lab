"""Breaks one thing at a time and says which tests complain. Only for a review."""
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "crates/cc-past/src"
CARGO = ["cargo", "--config", ".github/cargo.toml", "test", "-q", "-p", "cc-past", "--lib", "--test", "page", "--test", "shown", "--locked", "--no-fail-fast"]

# (name, file, what is there, what goes in its place)
ALL = [
    ("times are two minutes to the right, words and lines", "page/drawing.rs",
     'if words.put(scale.x(*at), 30, "", &what) {\n                before = Some(day.to_owned());\n                fit.push(scale.x(*at));',
     'if words.put(scale.x(*at + 120_000), 30, "", &what) {\n                before = Some(day.to_owned());\n                fit.push(scale.x(*at + 120_000));'),
    ("rounds are a minute to the right, numbers and lines", "page/drawing.rs",
     'by_round.iter().map(|one| (one.n, one.started.0)).filter(move |(_, at)| there.contains(at))',
     'by_round.iter().map(|one| (one.n, one.started.0)).filter(move |(_, at)| there.contains(at)).map(|(n, at)| (n, at + 60_000))'),
    ("no wait is drawn", "page/drawing.rs", "if x(from) < x(until) {", "if x(from) < x(until) && false {"),
    ("every wait is drawn as long as the first half of it", "page/drawing.rs", "until = x(until));", "until = x(f64::midpoint(from, until)));"),
    ("a wait that is not cut has the mark", "page/drawing.rs", "if wait.cut && until - from >= MARK {", "if until - from >= MARK {"),
    ("the line of an idle agent goes nowhere", "page/drawing.rs", "let (from, until) = (places(scale.x(first.0)), places(scale.x(last.1)));",
     "let (from, until) = (places(scale.x(first.0)), places(scale.x(first.0).min(scale.x(last.1))));"),
    ("a short stretch has no width", "page/drawing.rs", "const THIN: f64 = 0.2;", "const THIN: f64 = 0.0;"),
    ("off is the other way around in the drawing", "page/drawing.rs", 'off = if one.path_ms > 0 { "" } else { " off" },', 'off = if one.path_ms > 0 { " off" } else { "" },'),
    ("off is nowhere in the table", "page/tables.rs", 'off = if one.path_ms > 0 { "" } else { " class=\\"off\\"" },', 'off = "",'),
    ("the box to see only the path never comes", "page/drawing.rs", "if rows.len() <= MANY || on == 0 || on == rows.len() {", "if rows.len() <= 100 * MANY || on == 0 || on == rows.len() {"),
    ("nobody goes to the right in the drawing", "page/drawing.rs", "depth = row.depth.min(DEEP),", "depth = 0 * row.depth.min(DEEP),"),
    ("the words of a row say its times the other way around", "page/drawing.rs", "(page.working(one), inside.clock(from), inside.clock(until));",
     "(page.working(one), inside.clock(until), inside.clock(from));"),
    ("the words of a row do not say who launched it", "page/drawing.rs", '(_, Some(parent), _) => said.push_str(&format!("Launched by {}{back}. ", page.name(parent))),',
     '(_, Some(_), _) => said.push_str(&format!("Launched by somebody{back}. ")),'),
    ("the words of a row say that it cost nothing", "page/drawing.rs", "{said}Cost: {cost}.</div>", "{said}Cost: $0.00.</div>{cost:.0}"),
    ("the legend says that all wait", "page/drawing.rs", '(!scale.waits.is_empty(), wait, "Waiting for the person"),', '(true, wait, "Waiting for the person"),'),
    ("the ones that the path had most are the ones that it had least", "page/drawing.rs", "let mut most = longest(&on, 3, |row| row.one.path_ms).0;",
     "let mut most = longest(&on, 3, |row| u64::MAX - row.one.path_ms).0;"),
    ("a round after the end is drawn at the end", "page/drawing.rs", ".filter(move |(_, at)| there.contains(at))", ".filter(move |(_, at)| there.contains(at) || *at > 0)"),
    ("the page does not say the work of no round", "page/tables.rs", ".chain(inside.of_no_round())", ".chain(inside.of_no_round().filter(|_| false))"),
    ("the words of a row are never seen", "page/page.css", "tr:not(:hover, :focus-within) .tip {", ".tip {"),
    ("the box to see only the path does nothing", "page/page.css", "  body:has(#only:checked) tr.off { display: none; }\n", ""),
    ("what is folded stays folded on paper", "page/page.css", "  details::details-content { content-visibility: visible; display: block; height: auto; }\n", ""),
    ("on paper it is dark", "page/page.css", "@media screen and (prefers-color-scheme: dark) {\n  :root {", "@media screen and (prefers-color-scheme: dark), print {\n  :root {"),
    ("nobody sees where the keyboard is", "page/page.css", ":focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }", ":focus-visible { outline: none; }"),
    ("a name in the table has room for its first letters", "page/page.css", ".data tbody th, .data tfoot th { font-weight: 600; min-width: 150px; max-width: 300px; overflow-wrap: anywhere; }",
     ".data tbody th, .data tfoot th { font-weight: 600; min-width: 150px; max-width: 150px; overflow: hidden; white-space: nowrap; }"),
    ("the path in a terminal is as wide as its names", "text/show.rs", "    fit(&mut table, 3, WIDE);\n", ""),
    ("agents go to the right without end", "text/show.rs", "row.depth.min(DEEP)", "row.depth"),
    ("a file that is missing is not in the cost of the others", "text/show.rs", "let all_read = rest.iter().all(|row| !row.one.unread);", "let all_read = true;"),
    ("how long nobody worked is there when it is never", "text/show.rs", ".filter(|(_, ms)| *ms > 0).collect();", ".filter(|(_, ms)| *ms < u64::MAX).collect();"),
    ("the terminal says the wait of a tool nowhere", "text/show.rs", 'about.push("the time of a tool has in it the wait for a permission, or for your answer".to_owned());', ""),
    ("rows go as they come, and not below whoever launched them", "text/show.rs", "    rows\n}\n\n/// The longest ones", "    rows.sort_by_key(|row: &Row| row.one.number);\n    rows\n}\n\n/// The longest ones"),
    ("a wait at the very beginning of a cut one is lost in the head", "page/drawing.rs", "words.put(f64::midpoint(from, until), 13, \"\", &long);", "words.put(from, 13, \"\", &long);"),
    ("nobody says when the clocks changed", "page/mod.rs", 'if first == last { first } else { format!("{first}, then {last}") }', "let _ = last;\n        first"),
    ("an agent that nobody could read did nothing", "page/drawing.rs", '_ if one.unread => "Nobody knows when it worked. ".to_owned(),', '_ if one.unread && one.number > 1000 => String::new(),'),
    ("the tools of the whole session are those of the main one", "page/tables.rs", "tools = tokens(added(inside.rows.iter().map(|row| row.one.tools as u64))),", "tools = tokens(added(inside.rows.iter().take(1).map(|row| row.one.tools as u64))),"),
]


def test():
    done = subprocess.run(CARGO, cwd=ROOT.parent.parent.parent, capture_output=True, text=True)
    text = re.sub(r"\x1b\[[0-9;]*m", "", done.stdout + done.stderr)
    if "could not compile" in text or "error[E" in text:
        return "DOES NOT COMPILE\n" + "\n".join(line for line in text.splitlines() if line.startswith("error"))[:600]
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED|^    (\S+)$", text, re.M)))
    names = sorted({a or b for a, b in failed} - {""})
    return ("caught by " + ", ".join(names)) if names else ("SURVIVES" if done.returncode == 0 else "FAILED WITHOUT A NAME\n" + text[-800:])


only = sys.argv[1:]
print("without anything broken:", test(), flush=True)
for name, file, old, new in ALL:
    if only and not any(word in name for word in only):
        continue
    path = ROOT / file
    text = path.read_text()
    if text.count(old) != 1:
        print(f"{name}: THERE ARE {text.count(old)} PLACES", flush=True)
        continue
    path.write_text(text.replace(old, new))
    began = time.time()
    try:
        print(f"{name}: {test()} ({time.time() - began:.0f} s)", flush=True)
    finally:
        path.write_text(text)
