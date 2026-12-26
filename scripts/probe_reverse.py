"""Takes each thing that was mended out of the program again, one at a time, and says whether any test notices."""
import pathlib, re, subprocess, time
SRC = pathlib.Path("crates/cc-past/src")
CASES = [
    ("1 no folder is no mistake", "cli.rs", "if self.from.is_none() && !from.exists() {", "if false && self.from.is_none() && !from.exists() {"),
    ("2 the one that is called", "path.rs", "match last(&mut waited).or_else(|| if busy { None } else { last(&mut working) }) {", "let _ = &mut waited; match last(&mut working) {"),
    ("2b what it leaves behind", "path.rs", "let ends = |(_, child): (u64, usize)| Some((end(&lanes[child].spans, answers(child)?), child));", "let ends = |(until, child): (u64, usize)| answers(child).map(|_| (until, child));"),
    ("3 a moment after its answer", "detail.rs", "waited < AT_ONCE && ends.is_some_and(|ends| ends.saturating_sub(answered) > waited)", "let _ = waited; ends.is_some_and(|ends| ends > answered)"),
    ("4 what is suggested", "track.rs", 'let typed = source.is_some_and(|source| source != "system");', 'let typed = matches!(source, Some("typed" | "queued" | "sdk"));'),
    ("4b it wakes up", "track.rs", 'Some("scheduled" | "auto_continuation")', 'Some("never")'),
    ("4c a limit has gone", "track.rs", '|| origin.is("auto-continuation"))', '|| origin.is("never"))'),
    ("5 the day of its requests", "choose.rs", " || requests.any(asked)", " || (false && requests.any(asked))"),
    ("6 half an emoji", "track.rs", "read(&text).or_else(|bad| line::mend(&text).map_or(Err(bad), |text| read(&text)))", "read(&text)"),
    ("6b in the name of an agent", "session.rs", "let text = line::mend(&text).unwrap_or(text);", ""),
    ("7 the one used last", "session.rs", "Reverse(one.bounds.map(|(begin, end)| (end, begin)))", "Reverse(one.bounds)"),
    ("8 unknown is no zero", "summary.rs", "timed: session.worked() || session.untimed() == 0,", "timed: true,"),
    ("9 old agents are said", "folder.rs", "if old > 0 {", "if false && old > 0 {"),
    ("10 the beginning of a name in two folders", "cli.rs", "let names: BTreeSet<&str> = begin.collect();", "let names: Vec<&str> = begin.collect();"),
    ("11 broken lines in cost", "cost.rs", "let broken_lines = chosen.iter().map(|&place| all[place].broken()).sum();", "let broken_lines = 0;"),
    ("12 what an agent copied", "session.rs", "crews.iter_mut().for_each(Crew::forget_copies);", "crews.iter_mut().take(0).for_each(Crew::forget_copies);"),
    ("15 the agents of Claude Code", "names.rs", "*kind != MAIN && !AGENTS.contains(&kind.as_str())", "*kind != MAIN && !AGENTS[..7].contains(&kind.as_str())"),
    ("16 the name in a phone", "page.css", "position: relative; background: var(--surface); }", "}"),
    ("17 --from .", "folder.rs", "let from = &from.canonicalize().unwrap_or_else(|_| from.to_owned());", ""),
]
for name, file, new, old in CASES:
    path = SRC / file
    text = path.read_text()
    assert text.count(new) == 1, (name, text.count(new))
    began = time.monotonic()
    path.write_text(text.replace(new, old))
    try:
        out = subprocess.run(["cargo", "--config", ".github/cargo.toml", "nextest", "run", "-p", "cc-past", "--locked", "--no-fail-fast", "--profile", "ci"], capture_output=True)
    finally:
        path.write_text(text)
    said = re.sub(r"\x1b\[[0-9;]*m", "", out.stdout.decode() + out.stderr.decode())
    failed = sorted(set(re.findall(r"^\s*(?:TRY \d+ )?FAIL(?:URE)? \[[^\]]*\] (?:\([^)]*\) )?(.*)$", said, re.M)))
    broken = [l for l in said.splitlines() if l.startswith("error")]
    print(f"{name}: {'NOTICED by ' + str(len(failed)) if failed else 'DOES NOT BUILD ' + str(broken[:2]) if broken and 'test run failed' not in said else 'NOBODY NOTICES' if out.returncode == 0 else 'ends with ' + str(out.returncode)} ({time.monotonic() - began:.0f} s) {[f.split('::')[-1].split()[-1] for f in failed[:4]]}", flush=True)
