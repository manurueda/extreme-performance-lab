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
    # --- track.rs
    ("pipe-is-opened", P + "track.rs", "if !path.metadata()?.is_file() {", "if path.metadata()?.is_dir() {"),
    ("half-is-never-broken", P + "track.rs", "Err(Bad::Half) if !ended => {}", "Err(Bad::Half) => {}"),
    ("person-meta", P + "track.rs", "typed && !peer && !line.is_meta.yes();", "typed && !peer;"),
    ("person-peer", P + "track.rs", "typed && !peer && !line.is_meta.yes();", "typed && !line.is_meta.yes();"),
    ("sub-command-is-for-it", P + "track.rs", "(line.is_meta.yes() && !command)", "line.is_meta.yes()"),
    ("sub-nothing-later", P + "track.rs", "(born || (line.is_meta.yes() && !command))", "born"),
    ('sub-stopped', P + "track.rs", '        if content.list && content.opening == Opening::Interrupted {', '        if self.whose == Whose::Main && content.list && content.opening == Opening::Interrupted {'),
    ("launch-never-given-up", P + "track.rs", "self.track.launches[launch].end.get_or_insert(at);", "let _ = (launch, at);"),
    ("effort-first", P + "track.rs", "&& self.track.effort.as_deref() != Some(effort)", "&& self.track.effort.is_none()"),
    ("no-id-no-request", P + "track.rs", "message.id.text().or_else(|| line.uuid.text().filter(|_| message.usage.is_some()));", "message.id.text();"),
    ("model-first", P + "track.rs", "        request.model = place;\n", "        let _ = place;\n"),
    ("call-twice", P + "track.rs", "if id.is_some_and(|id| self.open.contains_key(id)) {", "if false {"),
    ('only-agent-launches', 'crates/lab-core/src/claude.rs', '= ["Agent", "Task"];', '= ["Agent", "Agent"];', 'cc-past'),
    ("launchers-of-meta", P + "track.rs", "LAUNCHERS.contains(&name) || self.launchers.contains(id);", "LAUNCHERS.contains(&name);"),
    ("request-at-last", P + "track.rs", "        request.model = place;\n", "        request.model = place;\n        request.at = at.or(request.at);\n"),
    ("longest-60", P + "track.rs", "const LONGEST: u64 = 32 << 20;", "const LONGEST: u64 = 4 << 20;"),
    ("clock-back-in-tool", P + "track.rs", "tool.spans.push((begin, at.max(begin)));", "tool.spans.push((begin.min(at), at.max(begin)));"),
    # --- session.rs
    ("agents-by-id", P + "session.rs", "(when(a), &a.id).cmp(&(when(b), &b.id))", "{ let _ = &when; a.id.cmp(&b.id) }"),
    ("left-alone-unsaid", P + "session.rs", 'None => problems.push(format!("of session {} only the agents are left", all[session].session)),', "None => {}"),
    ("deep-is-of-main", P + "session.rs", "is_none_or(|depth| depth <= 1)", "is_none_or(|_| true)"),
    ("parent-by-call", P + "session.rs", "let parent = agent.parent.take().or_else(|| user.cloned());", "let _ = user;\n            let parent = agent.parent.take();"),
    ("parent-main-always", P + "session.rs", "let parent = agent.parent.take().or_else(|| user.cloned());", "let _ = user;\n            let parent = agent.parent.take().and(None);"),
    ("effort-of-meta", P + "session.rs", "            if agent.track.effort.is_some() {\n", "            if true {\n"),
    ("bad-meta-unsaid", P + "session.rs", "if problem.kind() != io::ErrorKind::NotFound {", "if false {"),
    ('unread-is-nothing', P + "session.rs", 'sessions.retain(|session| session.happened() || session.unread() == 0);', 'sessions.retain(|_| true);'),
    ('newest-by-end', P + "session.rs", 'all.sort_by_key(|session| session.began);', 'all.sort_by_key(|session| session.bounds.map(|one| one.1));'),
    # --- folder.rs
    ("old-agents-are-sessions", P + "folder.rs", '.filter(|name| !name.starts_with("agent-"))', ""),
    ("only-agents-left", P + "folder.rs", 'path.join("subagents").is_dir() && !folder', 'false && path.join("subagents").is_dir() && !folder'),
    ("agents-not-deep", P + "folder.rs", "depth < DEEPEST && path.is_dir()", "depth > DEEPEST && path.is_dir()"),
    ("closed-project-unsaid", P + "folder.rs", 'Err(problem) => problems.push(format!("the folder of a project cannot be read: {}", problem.kind())),', "Err(_) => {}"),
    # --- choose.rs, cost.rs
    ("no-busy-no-day", P + "choose.rs", "bounds.1 >= since && session.busy.is_empty();", "bounds.1 >= since && false;"),
    ('copy-counts-in-the-newest', P + "cost.rs", 'for &place in chosen.iter().rev() {', 'for &place in chosen {'),
    ("no-time-no-day", P + "cost.rs", "let at = request.at.or(session.bounds.map(|bounds| bounds.0));", "let at = request.at;"),
    ("large-first-not", P + "cost.rs", "dear.then(large)", "{ let _ = large; dear }"),
    # --- detail.rs
    ("round-by-clock", P + "detail.rs", "let round = if agent.id == MAIN {", "let round = if false && agent.id == MAIN {"),
    ("round-ends-before", P + "detail.rs", ".unwrap_or(end.max(begin));", ".unwrap_or(end);"),
    ("models-of-copies", P + "detail.rs", "requests.iter().any(|request| request.model == *place);", "requests.iter().any(|request| request.model == *place) || true;"),
    ("busy-is-total", P + "detail.rs", "ToolTime { busy_ms: covered(spans), ..tool };", "{ let one = ToolTime { busy_ms: covered(spans), ..tool }; ToolTime { busy_ms: one.total_ms, ..one } };"),
    ("path-ms-nothing", P + "detail.rs", "waited[piece.agent] += piece.span.1 - piece.span.0;", "waited[piece.agent] += (piece.span.1 - piece.span.0) / 2;"),
    ('nobody-behind', P + "detail.rs", 'ends.saturating_sub(answered) > waited(answered))', 'ends.saturating_sub(answered) > waited(answered) && false)'),
    ('behind-as-before', P + "detail.rs", 'ends.saturating_sub(answered) > waited(answered))', '{ let _ = &waited; ends > answered })'),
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
    ('list-swapped', P + "tell.rs", '            maybe(one.working_ms, ms),\n            maybe(one.waiting_ms, ms),\n            number(one.agents),', '            maybe(one.waiting_ms, ms),\n            maybe(one.working_ms, ms),\n            number(one.agents),'),
    ('numbers-swapped', P + "tell.rs", '("Claude worked", maybe(one.working_ms, ms)),\n        ("waited for you", maybe(one.waiting_ms, ms)),', '("Claude worked", maybe(one.waiting_ms, ms)),\n        ("waited for you", maybe(one.working_ms, ms)),'),
    ("round-says-requests", P + "tell.rs", "number(round.requests),", "number(round.n as u64),"),
    ('times-swapped', P + "tell.rs", '            maybe(agent.working_ms, ms),\n            maybe(agent.path_ms, ms),', '            maybe(agent.path_ms, ms),\n            maybe(agent.working_ms, ms),'),
    ("times-began-ended", P + "tell.rs", "            clock.maybe(agent.started),\n            clock.maybe(agent.ended),", "            clock.maybe(agent.ended),\n            clock.maybe(agent.started),"),
    ('tokens-swapped', P + "tell.rs", '    tokens.each().map(number)\n', '    let mut all = tokens.each();\n    all.swap(0, 1);\n    all.swap(3, 4);\n    all.map(number)\n'),
    ("tools-swapped", P + "tell.rs", "            long(tool.total_ms),\n            long(tool.busy_ms),", "            long(tool.busy_ms),\n            long(tool.total_ms),"),
    ("tools-failed-unfinished", P + "tell.rs", "            number(tool.failed as u64),\n            number(tool.unfinished as u64),", "            number(tool.unfinished as u64),\n            number(tool.failed as u64),"),
    ("never-ended-is-no-time", P + "tell.rs", "let known = tool.unfinished < tool.calls;", "let known = tool.unfinished <= tool.calls;"),
    ('at-once-share', P + "tell.rs", 'part(*long, one.summary.elapsed_ms.unwrap_or(0))', 'part(*long, one.summary.working_ms.unwrap_or(0))'),
    ('waited-not-longest', P + "tell.rs", '    all.sort_by_key(|(_, long)| std::cmp::Reverse(*long));\n', '    all.rotate_left(0);\n'),
    ("bill-swapped", P + "tell.rs", "number(group.sessions as u64), number(group.requests)]", "number(group.requests), number(group.sessions as u64)]"),
    ('compare-swapped', P + "tell.rs", 'row(what, maybe(of(a), ms), maybe(of(b), ms), maybe(more, |more| signed(more, time)));', 'row(what, maybe(of(b), ms), maybe(of(a), ms), maybe(more, |more| signed(more, time)));'),
    ("compare-cost-swapped", P + "tell.rs", 'row("cost", cost(&a.cost), cost(&b.cost), cost_more(both));', 'row("cost", cost(&b.cost), cost(&a.cost), cost_more(both));'),
    ("show-no-notes", P + "tell.rs", 'doc.table("", whole).list(notes(&one.summary));', 'doc.table("", whole);'),
    ('list-no-notes', P + "tell.rs", '    doc.list(known(&all.iter().collect::<Vec<_>>()));\n', ''),
    ('always-one-day', P + "tell.rs", 'one_day: days.all(|day| Some(day) == first)', 'one_day: days.all(|day| Some(day) == first) || true'),
    ("unknown-is-main", P + "tell.rs", 'let missing = if agent.agent == MAIN { "" } else { UNKNOWN };', 'let missing = if agent.agent == MAIN { UNKNOWN } else { "" };'),
    # --- page.rs
    ("lane-swapped", P + "page.rs", '<path class=\\"worked\\" d=\\"{}\\"/><path class=\\"waited\\" d=\\"{}\\"/>', '<path class=\\"waited\\" d=\\"{}\\"/><path class=\\"worked\\" d=\\"{}\\"/>'),
    ("lane-waits-for-all", P + "page.rs", "one.path.iter().filter(|step| step.agent == agent.agent);", "one.path.iter().filter(|step| step.agent == agent.agent || true);"),
    ("rounds-not-drawn", P + "page.rs", "scale.place(round.started.0));", "scale.place(round.started.0) * 0.0);"),
    ("axis-says-nothing", P + "page.rs", "scale.time(part * WIDTH)", "scale.time(part * 0.0)"),
    ("page-no-path", P + "page.rs", '    table(&mut out, "path", "Who the end waited for, one after another", &tell::path(one, &clock));\n', ""),
    ('page-no-rounds', P + "page.rs", '    for (id, title, rows) in tables {\n', '    for (id, title, rows) in tables {\n        if id == "rounds" {\n            continue;\n        }\n'),
    ('page-no-tools', P + "page.rs", '    for (id, title, rows) in tables {\n', '    for (id, title, rows) in tables {\n        if id == "tools" {\n            continue;\n        }\n'),
    ("page-title-raw", P + "page.rs", "let title = escape(&tell::title(&one.summary));", "let title = tell::title(&one.summary);"),
    ("page-no-notes", P + "page.rs", "for note in tell::notes(&one.summary) {", "for note in tell::notes(&one.summary).into_iter().take(0) {"),
    # --- cli.rs
    ("pipe-is-a-problem", P + "cli.rs", "Err(problem) if closed(&problem) => ExitCode::SUCCESS,", "Err(problem) if closed(&problem) && false => ExitCode::SUCCESS,"),
    ("lab-not-heard", P + "cli.rs", "Lab::find(self.lab.as_deref())", "Lab::find(None)"),
    ("twice-is-the-first", P + "cli.rs", "whole.sort_by_key(|one| std::cmp::Reverse(one.changed()));", ""),
    ('untimed-unsaid', P + "tell.rs", '        untimed(sum(|one| one.untimed_requests)),\n', '        None,\n'),
    ("no-price-unsaid-page", P + "cli.rs", "return Prices::read(path).context(\"--prices\");", "return Ok(Prices::read(path).unwrap_or_default());"),
    # --- what others have
    ('past-is-no-sibling', 'crates/cc-lab/src/siblings.rs', '    "past",\n', '    "pasta",\n', 'cc-lab'),
    # --- what is new since then
    ('new: same-line-twice', P + "track.rs", '(self.copied.contains(&name) || !self.lines.insert(name))', '{ self.lines.insert(name); self.copied.contains(&name) }'),
    ('new: copy-of-the-main-one', P + "track.rs", '(self.copied.contains(&name) || !self.lines.insert(name))', '!self.lines.insert(name)'),
    ('new: by-hand-is-for-nobody', P + "track.rs", 'if let Some(asked) = self.by_hand {', 'if let Some(asked) = self.by_hand.filter(|_| false) {'),
    ('new: by-hand-in-the-middle', P + "track.rs", '        self.by_hand = None;\n        let since', '        let since'),
    ('new: summaries-not-counted', P + "track.rs", '            self.track.summaries += 1;\n', ''),
    ('new: any-name-of-a-tool', P + "track.rs", 'proper(one.name.text().unwrap_or_default())', 'one.name.text().unwrap_or(UNKNOWN)'),
    ('new: half-letters-not-mended', P + "track.rs", '&& line::mend(&mut text)', '&& false && line::mend(&mut text)'),
    ('new: copy-is-as-old', P + "session.rs", 'own.filter(|_| copied)', 'own.filter(|_| copied && false)'),
    ('new: cost-of-what-is-unread', P + "summary.rs", '.of_all(session.unread() == 0)', '.of_all(true)'),
    ('new: agent-cost-of-what-is-unread', P + "detail.rs", '.of_all(!agent.unread)', '.of_all(true)'),
    ('new: nobody-at-once', P + "detail.rs", '    if nobody > 0 {\n', '    if nobody > u64::MAX - 1 {\n'),
    ('new: day-of-a-request', P + "choose.rs", '        || requests.any(|request| request.at.is_some_and(asked))\n', '        || (false && requests.any(|request| request.at.is_some_and(asked)))\n'),
    ('new: no-folder-is-2', P + "cli.rs", 'if self.from.is_none() && matches!(from.try_exists(), Ok(false)) {', 'if false && matches!(from.try_exists(), Ok(false)) {'),
    ('new: a-folder-that-is-said', P + "cli.rs", 'if self.from.is_none() && matches!(from.try_exists(), Ok(false)) {', 'if matches!(from.try_exists(), Ok(false)) {'),
    ('new: beginning-in-two-folders', P + "cli.rs", 'if whole.is_empty() && begin.windows(2)', 'if false && begin.windows(2)'),
    ('new: old-agents-unsaid', P + "folder.rs", '    if old > 0 {\n', '    if old > usize::MAX - 1 {\n'),
    ('new: long-names-are-cut', P + "tell.rs", "        name.truncate(end);\n        name.push('…');\n", '        let _ = end;\n'),
    ('new: unread-unsaid', P + "tell.rs", '        unread(sum(|one| one.unread_files)),\n', '        None,\n'),
    ('new: summaries-unsaid', P + "tell.rs", '        summed_up(sum(|one| one.summaries)),\n', '        None,\n'),
    ('new: broken-unsaid', P + "tell.rs", '        broken(sum(|one| one.broken_lines)),\n', '        None,\n'),
    ('new: compare-counts-swapped', P + "tell.rs", 'row(what, number(of(a)), number(of(b)), signed(more, count));', 'row(what, number(of(b)), number(of(a)), signed(more, count));'),
    ('new: compare-rounds-swapped', P + "tell.rs", 'maybe(a.rounds, number), maybe(b.rounds, number)', 'maybe(b.rounds, number), maybe(a.rounds, number)'),
    ('new: compare-no-notes', P + "tell.rs", 'doc.table("", table).list(known(&[a, b]));', 'doc.table("", table);'),
    ('new: a-device-is-taken-away', P + "page.rs", '    ensure!(!out.metadata().is_ok_and(taken), ', '    ensure!(!out.metadata().is_ok_and(taken) || true, '),
    ('new: tables-in-another-order', P + "page.rs", '    tables[..3].rotate_left(1);\n', '    tables[..3].rotate_left(0);\n'),
    ('new: long-costs-the-same', P + "money.rs", 'if tokens.long() { (none, tokens) }', 'if tokens.long() && false { (none, tokens) }'),
    ('new: long-from-the-limit', P + "money.rs", 'self.all().saturating_sub(self.output) > LONG', 'self.all().saturating_sub(self.output) >= LONG'),
    ('new: transcript-does-not-count', 'crates/lab-trace/src/thing.rs', '        self.source != Source::Cli\n', '        !matches!(self.source, Source::Cli | Source::Transcript)\n', 'lab-trace'),
    ('new: little-is-nothing', 'crates/lab-core/src/say.rs', '    if value > 0.0 && value < 0.000_05 {\n', '    if value > 0.0 && value < 0.0 {\n', 'lab-core'),
    ('new: moved-folder-not-heard', 'crates/cc-mcp/src/config.rs', 'let user = folder("CLAUDE_CONFIG_DIR").or_else(|| folder("HOME"))', 'let user = folder("HOME")', 'cc-mcp'),
    # --- after the pause
    ("w: caveat-is-words", P + "line.rs", "\"<local-command-caveat>\"", "\"<nothing>\""),
    ("w: printed-is-words", P + "line.rs", "\"<bash-stdout>\"", "\"<nothing>\""),
    ("w: main-any-meta", P + "track.rs", "peer || (source.is_some() && !line.is_meta.yes()),", "peer || source.is_some(),"),
    ("w: main-only-person", P + "track.rs", "peer || (source.is_some() && !line.is_meta.yes()),", "peer,"),
    ("w: main-no-peer", P + "track.rs", "Whose::Main => person || peer ||", "Whose::Main => person ||"),
    ("w: sub-no-source", P + "track.rs", "peer || source.is_some() || (words", "peer || (words"),
    ("w: sub-no-peer", P + "track.rs", "peer || source.is_some() || (words", "source.is_some() || (words"),
    ("w: human-is-nobody", P + "track.rs", 'origin.is("human")', 'origin.is("nobody")'),
    ("w: human-says-all", P + "track.rs", "|| (words && origin.is", "|| (origin.is"),
    ("w: companion-counts", P + "track.rs", "line.turn_companion.yes() ||", "false ||"),
    ("w: skill-counts", P + "track.rs", "|| line.source_tool_use_id.text().is_some()", ""),
    ("w: no-copy", P + "track.rs", "self.whose == Whose::Subagent && self.now == Now::Nothing && line", "false && line"),
    ("w: copy-keeps-tools", P + "track.rs", "                self.forget();\n", ""),
    ("w: copy-keeps-launches", P + "track.rs", "        self.track.launches.clear();\n", ""),
    ("w: queued-is-nothing", P + "track.rs", 'Some("attachment") => self.queued(line, at),', ""),
    ("w: queued-any-mode", P + "track.rs", '!(said || one.command_mode.is("task-notification"))', "false"),
    ("w: queued-any-origin", P + "track.rs", 'origin.is_none_or(|origin| origin == "human")', "true"),
    ("w: queued-gap", P + "track.rs", "at.min(last),", "at,"),
    ("w: queued-twice", P + "track.rs", "queued || matches!(*kind", "matches!(*kind"),
    ("w: any-model", P + "track.rs", "model.map_or(UNKNOWN, proper_model)", "model.unwrap_or(UNKNOWN)"),
    ("w: any-effort", P + "track.rs", "line.effort.text().map(proper)", "line.effort.text()"),
    ("w: never-adrift", P + "track.rs", "let adrift = self.now == Now::Nothing;", "let adrift = false;"),
    ("w: timed-by-anybody", P + "session.rs", "self.main().timed()\n", "self.agents.iter().any(Agent::timed)\n"),
    ("w: agent-unread-is-known", P + "session.rs", "!self.unread && (self.track.stretches", "(self.track.stretches"),
    ("w: agent-adrift-is-no-time", P + "session.rs", "(self.track.stretches > 0 || self.adrift() == 0)", "true"),
    ("w: bounds-of-the-others", P + "session.rs", "whole(&worked).filter(|_| agents[0].timed())", "whole(&worked)"),
    ("w: bounds-of-all", P + "session.rs", "whole(&worked).filter(|_| agents[0].timed())", "whole(&any)"),
    ("w: path-without-time", P + "detail.rs", "if known { path(&lanes(session)) } else { Vec::new() }", "path(&lanes(session))"),
    ("w: path-ms-without-time", P + "detail.rs", "known.then_some(waited)", "Some(waited)"),
    ("w: rounds-without-time", P + "detail.rs", "    if !session.timed() {\n        return Vec::new();\n    }\n", ""),
    ("w: at-once-without-time", P + "detail.rs", "    if !session.timed() {\n        return AtOnce::default();\n    }\n", ""),
    ("w: round-cost-of-unread", P + "detail.rs", "prices.cost(&spent).of_all(session.unread() == 0)", "prices.cost(&spent)"),
    ("w: whole-cost-of-unread", P + "cost.rs", "group((None, whole), missing.is_empty())", "group((None, whole), true)"),
    ("w: project-cost-of-unread", P + "cost.rs", "By::Project => session.project == *key", "By::Project => false"),
    ("w: agent-cost-of-unread", P + "cost.rs", "agent.unread && agent.kind == *key", "agent.unread"),
    ("w: day-cost-of-unread", P + "cost.rs", "By::Day | By::Model => sum.sessions.contains(place)", "By::Day | By::Model => false"),
    ("w: bill-no-notes", P + "tell.rs", "list(notes.into_iter().flatten().collect());\n    doc\n}\n\n/// Two", "list(Vec::new());\n    doc\n}\n\n/// Two"),
    ("w: two-lines-for-nothing", P + "cli.rs", "            return Ok(None);", "            return Ok(Some(Vec::new()));"),
    ("w: difference-no-summaries", P + "summary.rs", "summaries: more(|one| one.summaries)", "summaries: 0"),
    ("w: lab-without-prices", "crates/cc-lab/src/init.rs", "    if from.is_file() {\n", "    if from.is_file() && false {\n", "cc-lab"),
]


def put(folder, mutant):
    _, name, old, new, *_ = mutant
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
                how, who = test(folder, mutant[4] if len(mutant) > 4 else "cc-past")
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
