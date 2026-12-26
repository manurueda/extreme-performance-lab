"""Breaks one rule of the code at a time, and says which tests notice it. What nobody notices is what is not tested."""
import re
import subprocess
import sys
import time

SRC = "crates/cc-past/src/"
# The name of what is broken, the file, what it says, and what it says instead.
BREAKS = [
    # Prices.
    ("a request with just so many tokens is long", "money/prices.rs", "one.tokens.read() > over", "one.tokens.read() >= over"),
    ("the models without a price are said as they come", "money/prices.rs",
     "let no_price: Vec<String> = no_price.into_iter().collect();", "let no_price: Vec<String> = no_price.into_iter().rev().collect();"),
    ("a name of any length is repeated", "money/prices.rs", "name.len() <= LONGEST", "name.len() <= usize::MAX"),
    ("the largest table is a byte smaller", "money/prices.rs", ".take(LARGEST + 1)", ".take(LARGEST)"),
    ("minus zero stays", "money/prices.rs", ".map(f64::abs)", ""),
    ("the dearest price is not one", "money/prices.rs", "(0.0..=DEAREST).contains(usd)", "(0.0..DEAREST).contains(usd)"),
    ("a table of the lab that is wrong is as if there was none", "money/prices.rs",
     "Err(problem) if problem.kind() == ErrorKind::NotFound => Ok(Self::default())", "Err(_) => Ok(Self::default())"),
    # Each request once.
    ("one that is twice in a session is a copy of itself", "money/once.rs", "(from != place).then_some", "(from <= place).then_some"),
    ("inside of a session it is of the last agent", "money/once.rs",
     "for (agent, one) in session.agents.iter().enumerate() {", "for (agent, one) in session.agents.iter().enumerate().rev() {"),
    # Which sessions.
    ("of two that end at once, the first is the last by its id", "answer/some.rs",
     "(a.listed.ended, &a.listed.session).cmp(&(b.listed.ended, &b.listed.session))",
     "(a.listed.ended, &b.listed.session).cmp(&(b.listed.ended, &a.listed.session))"),
    ("what cannot be read of those that a limit leaves out is said", "answer/some.rs",
     "    let older = asked.limit.map_or(0, |limit| all.len().saturating_sub(limit));",
     "    unread.extend(all.iter().skip(asked.limit.unwrap_or(usize::MAX)).flat_map(|one| one.listed.unread.iter().cloned()));\n    let older = asked.limit.map_or(0, |limit| all.len().saturating_sub(limit));"),
    ("what cannot be read of a session of an unknown project is not said", "answer/some.rs",
     "wanted.is_none() || (one.is_none() && wanted == Some(true))", "one.is_none()"),
    ("what cannot be read of a session of another project is said", "answer/some.rs",
     "wanted.is_none() || (one.is_none() && wanted == Some(true))", "wanted.is_none() || one.is_none()"),
    ("asking the model in those days is not enough to be there", "answer/some.rs",
     "        if self.requests().any(|one| period.has(one.at)) {\n            return true;\n        }\n", ""),
    ("without days, one that has only a copy is not there", "answer/some.rs", "(!days || one.did_something", "(one.did_something"),
    ("one that only worked, and asked nobody, is not there", "answer/some.rs", "period.worked(&Work::of(spans)) > theirs", "false"),
    ("what was copied from the second one counts as its own work", "answer/some.rs",
     "from.into_iter().flat_map(|one| all[one].work.spans())", "from.into_iter().take(1).flat_map(|one| all[one].work.spans())"),
    ("two that began at once go by their end the other way round", "answer/some.rs",
     "(b.listed.started, b.listed.ended).cmp(&(a.listed.started, a.listed.ended))",
     "(b.listed.started, a.listed.ended).cmp(&(a.listed.started, b.listed.ended))"),
    ("the files of a session that nobody can read are said one by one", "answer/some.rs",
     "Some(last) if last.session == file.session => last.unread.push(file.clone()),",
     "Some(last) if last.session == file.session && last.unread.is_empty() => last.unread.push(file.clone()),"),
    # The total of a list.
    ("what is copied does not make a total less", "answer/list.rs", " || copied().any(|one| period.has(one.at))", ""),
    ("what is done at once does not make a total less", "answer/list.rs", "each.iter().sum::<Ms>() > working_ms || ", ""),
    ("work out of the days is not said", "answer/list.rs", "*inside < one.listed.working_ms", "*inside > one.listed.working_ms"),
    ("requests out of the days are not said", "answer/list.rs", "            || requests().any(|one| !period.has(one.at))\n", ""),
    ("copies out of the days are not said", "answer/list.rs", "            || copied().any(|one| !period.has(one.at))", ""),
    ("the time of a total is of all the days", "answer/list.rs",
     "let working_ms = period.worked(&together);", "let working_ms = together.total();"),
    # The groups of a cost.
    ("a file of a project is not noticed in its row", "answer/cost.rs", "by == By::Project && !one.listed.all_read()", "false"),
    ("a file of an agent is not noticed in the row of its type", "answer/cost.rs", "by == By::Agent && agent.unread", "false"),
    ("a request counts for the day when its session began", "answer/cost.rs",
     "By::Day => Some(Cow::Owned(day(request.at, zone))),", "By::Day => Some(Cow::Owned(day(one.listed.started.0, zone))),"),
    ("a group that is not whole and costs nothing is free", "answer/cost.rs",
     "Group { cost: at_least(one.cost, all_read), ..one }", "Group { cost: at_least(one.cost, all_read || true), ..one }"),
    ("those without a name go first among the same", "answer/cost.rs", "groups.sort_by_key(|one| one.key.is_none());", ""),
    ("the total has only what cannot be read of those that count", "answer/cost.rs",
     "let whole = Group { unread: unread.clone(), ..group(None, whole) };", "let whole = group(None, whole);"),
    # Inside of a session.
    ("an agent that cannot be read costs what is known", "answer/show.rs", "if one.unread {", "if one.unread && false {"),
    ("the path of an agent is that of another one", "answer/show.rs", "path_ms: path_ms[at],", "path_ms: path_ms[0],"),
    ("whoever goes in the background is not said", "answer/show.rs", "background: background(session, &times, at),", "background: None,"),
    ("the tools are not said", "answer/show.rs", "by_tool: tools(session),", "by_tool: Vec::new(),"),
    ("how many at once is not said", "answer/show.rs", "at_once: at_once(&times),", "at_once: Default::default(),"),
    ("the most at once is not said", "answer/list.rs", "most_at_once: at_once(times).most,", "most_at_once: 0,"),
    # Two sessions.
    ("the most at once goes the other way round", "answer/compare.rs",
     "most_at_once: count(|one| one.most_at_once),", "most_at_once: -count(|one| one.most_at_once),"),
    ("the difference with a file missing is a number", "answer/compare.rs", ".filter(|_| one.all_read())", ""),
    # In a terminal.
    ("a session that cannot be read at all leaves the total whole", "text/list.rs",
     "let mut cost = money(&answer.cost, all.iter().all(|one| one.all_read()));",
     "let mut cost = money(&answer.cost, answer.sessions.iter().all(|one| one.all_read()));"),
    ("compare says a price twice", "text/compare.rs", "let no_price: BTreeSet<&String>", "let no_price: Vec<&String>"),
    # A second look, at what the first one did not touch.
    ("a session of which nothing is known is free", "answer/mod.rs", "filter(|usd| all_read || *usd > 0.0)", "filter(|_| true)"),
    ("a session with a missing file has no number", "answer/mod.rs", "filter(|usd| all_read || *usd > 0.0)", "filter(|_| all_read)"),
    ("a project is looked for with its capitals", "answer/some.rs",
     "asked.project.as_ref().map(|part| part.to_lowercase())", "asked.project.clone()"),
    ("a project is the whole name", "answer/some.rs", "name.to_lowercase().contains(part.as_str())", "name.to_lowercase() == *part"),
    ("a copy is of the one that began first", "answer/some.rs",
     "(a.listed.ended, &a.listed.session).cmp(&(b.listed.ended, &b.listed.session))",
     "(a.listed.started, &a.listed.session).cmp(&(b.listed.started, &b.listed.session))"),
    ("of two that began and ended at once, the last id goes first", "answer/some.rs",
     "newest.then_with(|| a.listed.session.cmp(&b.listed.session))", "newest.then_with(|| b.listed.session.cmp(&a.listed.session))"),
    ("the main one is among the agents", "answer/list.rs", "session.agents.len().saturating_sub(1)", "session.agents.len()"),
    ("broken lines are not said", "answer/list.rs", "broken_lines: session.broken,", "broken_lines: 0,"),
    ("the total of a list is of all the days", "answer/list.rs", "requests().filter(|one| period.has(one.at))", "requests()"),
    ("a round waits before the first work and after the last", "answer/show.rs",
     "(*ended).min(times.whole.1).saturating_sub((*started).max(times.whole.0))", "*ended - *started"),
    ("the last model that answered goes first", "answer/show.rs",
     "models.push(request.model.to_string());", "models.insert(0, request.model.to_string());"),
    ("what is before the first round is of the first round", "answer/show.rs",
     "if let Some(round) = times.round_at(request.at) {",
     "if let Some(round) = times.round_at(request.at).or((!times.rounds.is_empty()).then_some(0)) {"),
    ("an agent has one stretch", "answer/show.rs", "stretches: spans.len(),", "stretches: spans.len().min(1),"),
    ("an agent has as many tools as different ones", "answer/show.rs", "tools: agent.calls.len(),",
     "tools: agent.calls.iter().map(|one| &one.tool).collect::<std::collections::BTreeSet<_>>().len(),"),
    ("an agent worked from its first moment to the last one", "answer/show.rs",
     "working_ms: spans.iter().map(|span| span.1 - span.0).sum(),",
     "working_ms: spans.last().map_or(0, |last| last.1 - spans[0].0),"),
    ("a group counts a session for each request", "answer/cost.rs", "if self.sessions.last() != Some(&session) {", "if true || self.sessions.last() != Some(&session) {"),
    ("the first day goes first", "answer/cost.rs", "        groups.reverse();\n", ""),
    ("the cheapest goes first", "answer/cost.rs", "b.cost.cost_known_usd.total_cmp(&a.cost.cost_known_usd)", "a.cost.cost_known_usd.total_cmp(&b.cost.cost_known_usd)"),
    ("the difference of 5m is that of 1h", "answer/compare.rs",
     "cache_write_5m: less(b.tokens.cache_write_5m, a.tokens.cache_write_5m)", "cache_write_5m: less(b.tokens.cache_write_1h, a.tokens.cache_write_1h)"),
    ("the difference of what is known goes the other way round", "answer/compare.rs",
     "b.cost.cost_known_usd - a.cost.cost_known_usd", "a.cost.cost_known_usd - b.cost.cost_known_usd"),
    ("the difference has no broken lines", "answer/compare.rs", "broken_lines: less(b.broken_lines, a.broken_lines)", "broken_lines: 0"),
    ("the difference has no files", "answer/compare.rs", "unread_files: count(|one| one.unread.len())", "unread_files: 0"),
    ("nobody says that the total is of some days", "text/list.rs", "if answer.partly {", "if false && answer.partly {"),
    ("nobody says that something is there twice", "text/list.rs", "if answer.shared {", "if false && answer.shared {"),
    ("working goes in the column of waiting", "text/list.rs",
     "            long(one.working_ms),\n            long(one.waiting_ms),\n", "            long(one.waiting_ms),\n            long(one.working_ms),\n"),
    ("tokens read are only the input", "text/cost.rs", "count(one.tokens.read() as f64)", "count(one.tokens.input as f64)"),
    ("compare says 5m where it is 1h", "text/compare.rs",
     "row(\"written to it, for 5m\", count, tokens.0.cache_write_5m, tokens.1.cache_write_5m, less.cache_write_5m);",
     "row(\"written to it, for 5m\", count, tokens.0.cache_write_1h, tokens.1.cache_write_1h, less.cache_write_1h);"),
    ("what is written to the cache does not make a request long", "money/prices.rs",
     "one.tokens.read() > over", "one.tokens.input + one.tokens.cache_read > over"),
    ("a price can be less than nothing", "money/prices.rs", "(0.0..=DEAREST).contains(usd)", "(-DEAREST..=DEAREST).contains(usd)"),
    ("a limit can be less than nothing", "money/prices.rs", "u64::try_from(over).ok()", "Some(over.unsigned_abs())"),
    ("a second price is that of any model", "money/prices.rs", "sums.entry((&*one.model, long))", "sums.entry((&*one.model, long && false))"),
    ("a table that is too large is cut", "money/prices.rs", "as u64 > LARGEST {", "as u64 > LARGEST + 1 {"),
]


def tests():
    words = ["cargo", "--config", ".github/cargo.toml", "nextest", "run", "-p", "cc-past", "--locked", "--no-fail-fast",
             "--color", "never", "--failure-output", "never", "--status-level", "fail", "--final-status-level", "fail"]
    done = subprocess.run(words, capture_output=True, text=True)
    text = done.stderr + done.stdout
    if "error[" in text or "could not compile" in text:
        return None, "\n".join(line for line in text.splitlines() if line.startswith("error"))[:400]
    failed = sorted(set(re.findall(r"^\s*(?:FAIL|TIMEOUT|SIGABRT)\s+\[.*?\]\s+(?:\(.*?\)\s+)?(\S+(?:\s+\S+)?)", text, re.M)))
    return failed, re.findall(r"Summary.*", text)


def main():
    first, last = int(sys.argv[1]), int(sys.argv[2])
    began = time.time()
    print("== as it is:", tests())
    for name, file, old, new in BREAKS[first:last]:
        path = SRC + file
        with open(path) as source:
            text = source.read()
        if text.count(old) != 1:
            print(f"?? {name}: it is there {text.count(old)} times")
            continue
        with open(path, "w") as source:
            source.write(text.replace(old, new))
        try:
            failed, more = tests()
        finally:
            with open(path, "w") as source:
                source.write(text)
        if failed is None:
            print(f"?? {name}: it does not compile: {more}")
        elif failed:
            print(f"ok {name}: {len(failed)} notice it: {', '.join(one.split()[-1] for one in failed)}")
        else:
            print(f"!! {name}: NOBODY NOTICES. {more}")
        sys.stdout.flush()
    print(f"in {time.time() - began:.0f} s")


if __name__ == "__main__":
    main()
