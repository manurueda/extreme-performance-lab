"""Breaks one thing at a time and says which ones no test sees.

    python3 mutants.py --check             whether each one can be put in its place
    python3 mutants.py SECONDS [NAME...]   breaks them, for this long at most
"""

import concurrent.futures
import pathlib
import queue
import re
import shutil
import subprocess
import sys
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
P = "crates/cc-past/src/"

ALL = [
    # --- line.rs
    ("failed-never", P + "line.rs", "failed: block.is_error.yes()", "failed: false"),
    ("text-last", P + "line.rs", 'Some("text") if content.opening == Opening::Nothing =>', 'Some("text") =>'),
    ("caveat-is-words", P + "line.rs", '"<local-command-stdout>", "<local-command-caveat>"]', '"<local-command-stdout>", "<local-command-stdout>"]'),
    # --- track.rs
    ("pipe-is-opened", P + "track.rs", "if !path.metadata()?.is_file() {", "if path.metadata()?.is_dir() {"),
    ("half-is-never-broken", P + "track.rs", "Err(Bad::Half) if !ended => {}", "Err(Bad::Half) => {}"),
    ("person-meta", P + "track.rs", "typed && !peer && !line.is_meta.yes();", "typed && !peer;"),
    ("person-peer", P + "track.rs", "typed && !peer && !line.is_meta.yes();", "typed && !line.is_meta.yes();"),
    ("notice-meta", P + "track.rs", "Whose::Main => person || peer || (notice && !line.is_meta.yes()),", "Whose::Main => person || peer || notice,"),
    ("sub-no-notice", P + "track.rs", "peer || notice || typed || (words", "peer || typed || (words"),
    ("sub-no-typed", P + "track.rs", "peer || notice || typed || (words", "peer || notice || (words"),
    ("sub-no-peer", P + "track.rs", "peer || notice || typed || (words", "notice || typed || (words"),
    ("sub-command-is-for-it", P + "track.rs", "(line.is_meta.yes() && !command)", "line.is_meta.yes()"),
    ("sub-nothing-later", P + "track.rs", "(born || (line.is_meta.yes() && !command))", "born"),
    ("sub-stopped", P + "track.rs", "let stopped = content.list && content.opening == Opening::Interrupted;", "let stopped = self.whose == Whose::Main && content.list && content.opening == Opening::Interrupted;"),
    ("launch-never-given-up", P + "track.rs", "self.track.launches[launch].end.get_or_insert(at);", "let _ = (launch, at);"),
    ("effort-first", P + "track.rs", "&& self.track.effort.as_deref() != Some(effort)", "&& self.track.effort.is_none()"),
    ("no-id-no-request", P + "track.rs", "message.id.text().or_else(|| line.uuid.text().filter(|_| message.usage.is_some()));", "message.id.text();"),
    ("model-first", P + "track.rs", "        request.model = place;\n", "        let _ = place;\n"),
    ("call-twice", P + "track.rs", "if id.is_some_and(|id| self.open.contains_key(id)) {", "if false {"),
    ("only-agent-launches", P + "track.rs", 'const LAUNCHERS: [&str; 2] = ["Agent", "Task"];', 'const LAUNCHERS: [&str; 1] = ["Agent"];'),
    ("launchers-of-meta", P + "track.rs", "LAUNCHERS.contains(&name) || self.launchers.contains(id);", "LAUNCHERS.contains(&name);"),
    ("request-at-last", P + "track.rs", "        request.model = place;\n", "        request.model = place;\n        request.at = at.or(request.at);\n"),
    ("longest-60", P + "track.rs", "const LONGEST: u64 = 32 << 20;", "const LONGEST: u64 = 4 << 20;"),
    ("clock-back-in-tool", P + "track.rs", "tool.spans.push((begin, at.max(begin)));", "tool.spans.push((begin.min(at), at.max(begin)));"),
    # --- session.rs
    ("agents-by-id", P + "session.rs", "(when(a), &a.id).cmp(&(when(b), &b.id))", "{ let _ = &when; a.id.cmp(&b.id) }"),
    ("bounds-of-all", P + "session.rs", "bounds: whole(&worked).or_else(|| whole(&any)),", "bounds: whole(&any).or_else(|| whole(&worked)),"),
    ("left-alone-unsaid", P + "session.rs", 'None => problems.push(format!("of session {} only the agents are left", all[session].session)),', "None => {}"),
    ("deep-is-of-main", P + "session.rs", "is_none_or(|depth| depth <= 1)", "is_none_or(|_| true)"),
    ("parent-by-call", P + "session.rs", "let parent = agent.parent.take().or_else(|| user.cloned());", "let _ = user;\n            let parent = agent.parent.take();"),
    ("parent-main-always", P + "session.rs", "let parent = agent.parent.take().or_else(|| user.cloned());", "let _ = user;\n            let parent = agent.parent.take().and(None);"),
    ("effort-of-meta", P + "session.rs", "            if agent.track.effort.is_some() {\n", "            if true {\n"),
    ("bad-meta-unsaid", P + "session.rs", "if problem.kind() != io::ErrorKind::NotFound {", "if false {"),
    ("unread-is-nothing", P + "session.rs", "sessions.retain(|session| session.happened() || !unread.contains(&session.id));", "let _ = &unread;"),
    ("newest-by-end", P + "session.rs", "Reverse(a.bounds).cmp(&Reverse(b.bounds))", "Reverse(a.bounds.map(|one| one.1)).cmp(&Reverse(b.bounds.map(|one| one.1)))"),
    # --- folder.rs
    ("old-agents-are-sessions", P + "folder.rs", '.filter(|name| !name.starts_with("agent-"))', ""),
    ("only-agents-left", P + "folder.rs", 'path.join("subagents").is_dir() && !folder', 'false && path.join("subagents").is_dir() && !folder'),
    ("agents-not-deep", P + "folder.rs", "depth < DEEPEST && path.is_dir()", "depth > DEEPEST && path.is_dir()"),
    ("closed-project-unsaid", P + "folder.rs", 'Err(problem) => problems.push(format!("the folder of a project cannot be read: {}", problem.kind())),', "Err(_) => {}"),
    # --- choose.rs, cost.rs
    ("no-busy-no-day", P + "choose.rs", "bounds.1 >= since && session.busy.is_empty();", "bounds.1 >= since && false;"),
    ("copy-counts-if-asked", P + "cost.rs", "if !seen.insert(&request.id) || !chosen.contains(&place) {", "if !chosen.contains(&place) || !seen.insert(&request.id) {"),
    ("no-time-no-day", P + "cost.rs", "let at = request.at.or(session.bounds.map(|bounds| bounds.0));", "let at = request.at;"),
    ("whole-is-nothing", P + "cost.rs", 'whole: group(("all".to_owned(), whole))', 'whole: { let _ = whole; group(("all".to_owned(), Sum::default())) }'),
    ("large-first-not", P + "cost.rs", "dear.then(large)", "{ let _ = large; dear }"),
    # --- detail.rs
    ("round-by-clock", P + "detail.rs", "let round = if agent.id == MAIN {", "let round = if false && agent.id == MAIN {"),
    ("round-ends-before", P + "detail.rs", ".unwrap_or(end.max(begin));", ".unwrap_or(end);"),
    ("models-of-copies", P + "detail.rs", "requests.iter().any(|request| request.model == *place);", "requests.iter().any(|request| request.model == *place) || true;"),
    ("busy-is-total", P + "detail.rs", "ToolTime { busy_ms: covered(spans), ..tool };", "{ let one = ToolTime { busy_ms: covered(spans), ..tool }; ToolTime { busy_ms: one.total_ms, ..one } };"),
    ("path-ms-nothing", P + "detail.rs", "waited[piece.agent] += piece.span.1 - piece.span.0;", "waited[piece.agent] += (piece.span.1 - piece.span.0) / 2;"),
    ("nobody-behind", P + "detail.rs", "ends.zip(launch.end).is_some_and(|(ends, answered)| ends > answered)", "ends.zip(launch.end).is_some_and(|(ends, answered)| ends > answered && false)"),
    ("behind-if-same", P + "detail.rs", "is_some_and(|(ends, answered)| ends > answered)", "is_some_and(|(ends, answered)| ends >= answered)"),
    ("held-is-waited", P + "detail.rs", "let waits = without(&agent.track.held, &without(&agent.track.held, &waited));", "let _ = waited;\n        let waits = agent.track.held.clone();"),
    # --- path.rs
    ("tie-last", P + "path.rs", "(*end, usize::MAX - child)", "(*end, *child)"),
    # --- money.rs
    ("cache-not-in-parts", P + "money.rs", "cache_write_5m: short.max(whole.saturating_sub(hour)),", "cache_write_5m: if hour + short > 0 { short } else { whole },"),
    ("cache-short-only", P + "money.rs", "cache_write_5m: short.max(whole.saturating_sub(hour)),", "cache_write_5m: whole.saturating_sub(hour),"),
    # --- names.rs
    ("parent-keeps-its-name", P + "names.rs", '*parent = ids.get(parent).cloned().unwrap_or_else(|| "another agent".to_owned());', "let _ = parent;"),
    ("id-keeps-its-name", P + "names.rs", "agent.id.clone_from(hidden);", "let _ = hidden;"),
    # --- tell.rs
    ("list-swapped", P + "tell.rs", "            ms(one.working_ms),\n            ms(one.waiting_ms),\n            number(one.agents),", "            ms(one.waiting_ms),\n            ms(one.working_ms),\n            number(one.agents),"),
    ("numbers-swapped", P + "tell.rs", '("Claude worked", ms(one.working_ms)),\n        ("waited for you", ms(one.waiting_ms)),', '("Claude worked", ms(one.waiting_ms)),\n        ("waited for you", ms(one.working_ms)),'),
    ("round-says-requests", P + "tell.rs", "number(round.requests),", "number(round.n as u64),"),
    ("times-swapped", P + "tell.rs", "            ms(agent.working_ms),\n            ms(agent.path_ms),", "            ms(agent.path_ms),\n            ms(agent.working_ms),"),
    ("times-began-ended", P + "tell.rs", "            clock.maybe(agent.started),\n            clock.maybe(agent.ended),", "            clock.maybe(agent.ended),\n            clock.maybe(agent.started),"),
    ("tokens-swapped", P + "tell.rs", "[input, output, cache_read, cache_write_5m, cache_write_1h].map(number)", "[output, input, cache_read, cache_write_1h, cache_write_5m].map(number)"),
    ("tools-swapped", P + "tell.rs", "            long(tool.total_ms),\n            long(tool.busy_ms),", "            long(tool.busy_ms),\n            long(tool.total_ms),"),
    ("tools-failed-unfinished", P + "tell.rs", "            number(tool.failed as u64),\n            number(tool.unfinished as u64),", "            number(tool.unfinished as u64),\n            number(tool.failed as u64),"),
    ("never-ended-is-no-time", P + "tell.rs", "let known = tool.unfinished < tool.calls;", "let known = tool.unfinished <= tool.calls;"),
    ("at-once-share", P + "tell.rs", "part(*long, one.summary.elapsed_ms)", "part(*long, one.summary.working_ms)"),
    ("waited-not-longest", P + "tell.rs", "all.sort_by_key(|agent| std::cmp::Reverse(agent.path_ms));", ""),
    ("bill-swapped", P + "tell.rs", "number(group.sessions as u64), number(group.requests)]", "number(group.requests), number(group.sessions as u64)]"),
    ("compare-swapped", P + "tell.rs", "row(what, ms(of(a)), ms(of(b)), signed(more, time));", "row(what, ms(of(b)), ms(of(a)), signed(more, time));"),
    ("compare-cost-swapped", P + "tell.rs", 'row("cost", cost(&a.cost), cost(&b.cost), cost_more(both));', 'row("cost", cost(&b.cost), cost(&a.cost), cost_more(both));'),
    ("show-no-notes", P + "tell.rs", 'doc.table("", whole).list(notes(&one.summary));', 'doc.table("", whole);'),
    ("list-no-broken", P + "tell.rs", "doc.list(broken(lines).into_iter().collect());", "let _: u64 = lines;"),
    ("always-one-day", P + "tell.rs", "one_day: day(session.started) == day(session.ended)", "one_day: day(session.started) == day(session.ended) || true"),
    ("unknown-is-main", P + "tell.rs", 'let missing = if agent.agent == MAIN { "" } else { UNKNOWN };', 'let missing = if agent.agent == MAIN { UNKNOWN } else { "" };'),
    # --- page.rs
    ("lane-swapped", P + "page.rs", '<path class=\\"worked\\" d=\\"{}\\"/><path class=\\"waited\\" d=\\"{}\\"/>', '<path class=\\"waited\\" d=\\"{}\\"/><path class=\\"worked\\" d=\\"{}\\"/>'),
    ("lane-waits-for-all", P + "page.rs", "one.path.iter().filter(|step| step.agent == agent.agent);", "one.path.iter().filter(|step| step.agent == agent.agent || true);"),
    ("rounds-not-drawn", P + "page.rs", "scale.place(round.started.0));", "scale.place(round.started.0) * 0.0);"),
    ("axis-says-nothing", P + "page.rs", "scale.time(part * WIDTH)", "scale.time(part * 0.0)"),
    ("page-no-path", P + "page.rs", '    table(&mut out, "path", "Who the end waited for, one after another", &tell::path(one, &clock));\n', ""),
    ("page-no-rounds", P + "page.rs", '    table(&mut out, "rounds", "Rounds", &tell::rounds(one, &clock));\n', ""),
    ("page-no-tools", P + "page.rs", '    table(&mut out, "tools", "Tools", &tell::tools(one));\n', ""),
    ("page-title-raw", P + "page.rs", "let title = escape(&tell::title(&one.summary));", "let title = tell::title(&one.summary);"),
    ("page-no-notes", P + "page.rs", "for note in tell::notes(&one.summary) {", "for note in tell::notes(&one.summary).into_iter().take(0) {"),
    # --- cli.rs
    ("pipe-is-a-problem", P + "cli.rs", "Err(problem) if closed(&problem) => ExitCode::SUCCESS,", "Err(problem) if closed(&problem) && false => ExitCode::SUCCESS,"),
    ("lab-not-heard", P + "cli.rs", "Lab::find(self.lab.as_deref())", "Lab::find(None)"),
    ("twice-is-the-first", P + "cli.rs", "whole.sort_by_key(|one| std::cmp::Reverse(one.changed()));", ""),
    ("adrift-in-show-unsaid", P + "cli.rs", "        adrift(&sessions);\n", ""),
    ("no-price-unsaid-page", P + "cli.rs", "return Prices::read(path).context(\"--prices\");", "return Ok(Prices::read(path).unwrap_or_default());"),
    # --- what others have
    ("past-is-no-sibling", "crates/cc-lab/src/siblings.rs", '    "past",\n', '    "pasta",\n'),
]


def put(folder, mutant):
    _, name, old, new = mutant
    path = folder / name
    text = path.read_text()
    assert text.count(old) == 1, f"{mutant[0]}: it is there {text.count(old)} times"
    path.write_text(text.replace(old, new))
    return path, text


def test(folder, package):
    words = ["cargo", "--config", ".github/cargo.toml", "nextest", "run", "-p", package, "--locked", "--no-tests", "pass"]
    try:
        done = subprocess.run(words, cwd=folder, capture_output=True, text=True, timeout=300)
    except subprocess.TimeoutExpired:
        return "SEEN", "it never ends"
    said = re.sub(r"\x1b\[[0-9;]*m", "", done.stderr + done.stdout)
    if done.returncode == 0:
        return "NOBODY SEES", ""
    if "error[" in said or "could not compile" in said:
        return "DOES NOT COMPILE", "\n".join(line for line in said.splitlines() if line.startswith("error"))[:300]
    failed = re.findall(r"^\s*(?:FAIL|TIMEOUT|SIGABRT|SIGSEGV)\s+\[.*?\]\s+(?:\(.*?\)\s+)?(\S+(?: \S+)?)\s*$", said, re.MULTILINE)
    return "SEEN", ", ".join(dict.fromkeys(failed))[:200]


def main():
    if sys.argv[1:] == ["--check"]:
        names = [one[0] for one in ALL]
        assert len(set(names)) == len(names)
        for mutant in ALL:
            path = ROOT / mutant[1]
            count = path.read_text().count(mutant[2])
            if count != 1:
                print(f"{mutant[0]}: it is there {count} times")
        print(len(ALL), "of them")
        return
    until, wanted = time.monotonic() + float(sys.argv[1]), set(sys.argv[2:])
    left = queue.Queue()
    chosen = [one for one in ALL if not wanted or one[0] in wanted]
    for one in chosen:
        left.put(one)
    folders = [ROOT, pathlib.Path("/tmp/second")]
    subprocess.run(["cp", "-a", str(ROOT), str(folders[1])], check=True)
    lock, results = threading.Lock(), {}

    def work(folder):
        while time.monotonic() < until:
            try:
                mutant = left.get_nowait()
            except queue.Empty:
                return
            began = time.monotonic()
            path, text = put(folder, mutant)
            try:
                how, who = test(folder, path.relative_to(folder).parts[1])
            finally:
                path.write_text(text)
            with lock:
                results[mutant[0]] = how
                print(f"{how}: {mutant[0]} ({time.monotonic() - began:.0f} s, in {folder.name}) {who}", flush=True)

    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        list(pool.map(work, folders))
    print("\nNOBODY SEES:", ", ".join(name for name, how in results.items() if how == "NOBODY SEES"))
    print("NOT TRIED:", ", ".join(one[0] for one in chosen if one[0] not in results) or "none")


if __name__ == "__main__":
    main()
