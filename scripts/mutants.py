"""Not for the repository. Breaks one thing at a time, and says which tests see it."""

import os
import pathlib
import re
import signal
import subprocess
import sys
import time

SRC = pathlib.Path("crates/cc-past/src")
CARGO = ["cargo", "--config", ".github/cargo.toml"]
FAST = "package(cc-past) and not test(it_can_be_read_on_a_telephone) and not binary(large)"

# A name, the file, what is there and what is put in its place.
MUTANTS = [
    # 6, 7, 8 and 5 of the review.
    ("main does not hush what Rust says when it breaks", "cli.rs", "    notes::hush();\n", ""),
    ("list --json has 20 sessions at most", "cli.rs", ".or(NonZeroUsize::new(MOST).filter(|_| !cli.json))", ".or(NonZeroUsize::new(MOST))"),
    ("list in a terminal has them all", "cli.rs", ".or(NonZeroUsize::new(MOST).filter(|_| !cli.json))", ".or(NonZeroUsize::new(MOST).filter(|_| false))"),
    ("list is silent about what is not shown", "cli/past.rs", "(chosen.collect(), many)", "(chosen.collect(), 0)"),
    ("nobody says that a project could not be looked at", "cli/past.rs", "self.unseen.drain(..).for_each(|problem| notes::say(&problem.to_string()));", "self.unseen.clear();"),
    ("a project that cannot be looked at is not in the notes", "cli/past.rs", "self.unseen.drain(..).for_each(|problem| self.notes.problem(problem));", "self.unseen.clear();"),
    ("nobody says how many requests have no time", "cli/notes.rs", "self.untimed += numbers.untimed_requests;", "self.untimed *= numbers.untimed_requests;"),
    ("page: nobody says how many waits are too short", "page.rs", "        (all.0 - drawn.0, all.1 - drawn.1)", "        let _ = (all, drawn);\n        (0, 0)"),
    ("page: the waits that are too short last something else", "page.rs", "        (all.0 - drawn.0, all.1 - drawn.1)", "        (all.0 - drawn.0, all.1 + drawn.1)"),
    ("page: the tile of requests has the rounds", "page.rs", "(\"Requests\", tell::count(numbers.requests)", "(\"Requests\", tell::count(numbers.rounds)"),
    ("page: the tile of rounds has the requests", "page.rs", "(\"Rounds\", tell::count(numbers.rounds)", "(\"Rounds\", tell::count(numbers.requests)"),
    ("page: each agent was launched by itself", "page/tables.rs", "Some(parent) => name(parent.called()),", "Some(_) => name(agent.called()),"),
    ("page: the cost of each agent is zero", "page/tables.rs", "            tell::cost(&agent.cost),\n        ]\n    };\n    let names = [", "            say::usd(0.0),\n        ]\n    };\n    let names = ["),
    ("page: the tokens in of each agent are the ones out", "page/tables.rs", "tell::count(tell::tokens_in(agent.tokens)),", "tell::count(agent.tokens.output),"),
    ("page: the requests of each agent are its tools", "page/tables.rs", "tell::count(agent.requests),", "tell::count(agent.tools),"),
    ("page: the requests of a round are its number", "page/tables.rs", "tell::count(round.requests),", "tell::count(round.n as i64),"),
    ("page: the cost of a round is zero", "page/tables.rs", "                    tell::cost(&round.cost),", "                    say::usd(0.0),"),
    ("page: a round took what it worked", "page/tables.rs", "tell::time(round.ended.0 - round.started.0),", "tell::time(round.working_ms),"),
    ("page: every round is drawn at the beginning", "page/picture.rs", "view.shown.by_round.iter().map(|round| (axis.x(round.started), round.n)).collect()", "view.shown.by_round.iter().map(|round| (axis.x(axis.all.start()), round.n)).collect()"),
    ("page: a wait says how long the picture is", "page/picture.rs", "let said = tell::time(gap.span.ms());", "let said = tell::time(drawn.axis.all.ms());"),
    ("page: the times above are all the same", "page/picture.rs", "label_at(tick.x), tick.clock)", "label_at(tick.x), ticks[0].clock)"),
    ("page: every agent is open, however many pieces there are", "page/tables.rs", "if all <= OPEN { \" open\" } else { \"\" }", "if all > 0 { \" open\" } else { \"\" }"),
    ("page: what both sides of a cut have is one piece", "page/axis.rs", " && !self.cut_between(last.span, span) =>", " =>"),
    ("page: the row of waits is empty", "page/picture.rs", "fn waits(drawn: &Drawn) -> String {\n    let mut out = String::new();\n", "fn waits(drawn: &Drawn) -> String {\n    let mut out = String::new();\n    if !drawn.gaps.is_empty() {\n        return out;\n    }\n"),
    ("page: the time of each agent is what the whole session worked", "page/picture.rs", "&tell::time(one.agent.working_ms), &svg", "&tell::time(view.shown.row.numbers.working_ms), &svg"),
    # What was mended.
    ("a fork keeps what it copied", "read/agent.rs", "        if forked {\n            self.begin();\n        }\n", "        if forked {\n            self.whose = Whose::Other { launched_by: None };\n        }\n"),
    ("a fork begins without its message", "read/agent.rs", "        self.launched = false;\n        self.whose", "        self.whose"),
    ("a fork of which nobody knows the call has no message", "read/agent.rs", "let first = self.whose != Whose::Main && !self.launched && stopped == Some(false);", "let first = false && stopped == Some(false);"),
    ("the call of a fork is not told to whoever reads its file", "read/others.rs", "launched_by: about.launched_by.as_deref() }", "launched_by: about.launched_by.as_deref().filter(|_| false) }"),
    ("nobody goes into the folders of the workflows", "read/others.rs", "let more = kind == Kind::Folder || (kind == Kind::Link && !text.ends_with(ABOUT));", "let more = kind == Kind::Link && !text.ends_with(ABOUT);"),
    ("a link to the folder of a workflow is left without a word", "read/others.rs", "let more = kind == Kind::Folder || (kind == Kind::Link && !text.ends_with(ABOUT));", "let more = kind == Kind::Folder;"),
    ("the same agent in two folders is there twice", "read/others.rs", "        if self.known.contains(id) {\n            return;\n        }\n", ""),
    ("each copy of a request counts", "read.rs", "            agent.requests.retain(|request| asked.insert(prints.hash_one(&request.id)));\n", "            agent.requests.retain(|request| asked.insert(prints.hash_one(&request.id)) || true);\n"),
    ("each copy of a call counts", "read.rs", "            agent.calls.retain(|call| used.insert(prints.hash_one(&call.id)));\n", "            agent.calls.retain(|call| used.insert(prints.hash_one(&call.id)) || true);\n"),
    ("to wait for a workflow is work of whoever launched it", "count/path.rs", "\"Agent\" | \"Task\" | \"Workflow\"", "\"Agent\" | \"Task\""),
    ("an agent worked for as long as the union of its stretches", "count/inside.rs", "        working_ms: long(stretches),", "        working_ms: long(&union(stretches.to_vec())),"),
    ("isMeta with a list is a message for an agent", "read/agent.rs", "let later = meta && line.content.starts_with('\"');", "let later = meta;"),
    ("another agent can be called main", "read/others.rs", "if !names::is_id(id) || id == MAIN {", "if !names::is_id(id) || (id == MAIN && false) {"),
    ("an odd id is lost", "read/names.rs", "Some(if named(&text, b\"-_.:\") { text.into_owned() } else { sha256(text.as_bytes()) })", "let _ = sha256;\n    named(&text, b\"-_.:\").then(|| text.into_owned())"),
    ("a file of an agent with an odd name is left without a word", "read/others.rs", "            self.problems.push(Problem::Stranger(self.session.to_owned()));\n", "            let _ = Problem::Stranger(self.session.to_owned());\n"),
    ("without projects, what is next to them is a session", "cli/past.rs", "Some(usual()?.join(PROJECTS))", "usual()"),
    ("a sum of centuries does not fit", "cli/screen/show.rs", ".fold(0, i64::saturating_add)", ".sum()"),
    ("the page can go among the projects of a copy", "cli/past.rs", "above.ends_with(PROJECTS))", "above.ends_with(\"nothing\"))"),
    ("nobody says that a session is in several projects", "cli/past.rs", "if many > 1 {", "if many > 1_000 {"),
    # The rest.
    ("cost without any request shows a table of nothing", "cli.rs", "if groups.is_empty() {", "if false {"),
    ("list and show say an id of 8 letters that can be of several", "cli/past.rs", "short: enough(self.places.iter().map(Place::session))", "short: enough([])"),
    ("the page can go where the link of projects leads", "cli/past.rs", "[folder.join(PROJECTS), folder]", "[folder]"),
    ("with --prices the lab is read too", "cli/past.rs", "        Some(path) => small(path),", "        Some(path) => {\n            Lab::find(lab).map_err(|problem| Problem::Lab(why(&problem)))?;\n            small(path)\n        }"),
    ("compare reads the same session twice", "cli/past.rs", "if a == b { first.clone() } else { self.row(&b)? }", "self.row(&b)?"),
    ("a name of thousands of letters gets out", "read/names.rs", "const LONGEST_NAME: usize = 128;", "const LONGEST_NAME: usize = 100_000;"),
    ("what is no name gets out as it is", "read/names.rs", "STRANGE.to_owned() })", "text.into_owned() })"),
    ("a description is not cleaned", "read/names.rs", "short(&scrub(&text))", "short(&text)"),
    ("a project is not cleaned", "read/names.rs", "let clean = scrub(&folder.replace('\\\\', \"/\"));", "let clean = folder.replace('\\\\', \"/\");"),
    ("agents in the order of their first line", "count/inside.rs", "        others.sort_by_key(|row| (row.started.is_none(), row.started));\n", "        others.reverse();\n        others.reverse();\n"),
    ("tools of the same time in any order", "count/inside.rs", "(Reverse(row.total_ms), Reverse(row.calls))", "Reverse(row.total_ms)"),
    ("cost: a session without work has no end", "count/spent.rs", "ends(stretches.iter(), || first_known(&session.agents))", "ends(stretches.iter(), || first_known(&session.agents).filter(|_| false))"),
    ("cost: groups of the same money in any order", "count/spent.rs", "money.then_with(|| Reverse(a.tokens.total()).cmp(&Reverse(b.tokens.total())))", "{\n            let _ = Reverse(0);\n            money\n        }"),
    ("cost: the days of nobody", "count/spent.rs", "if !days.has(day) || !seen.insert(&request.id) {", "if !seen.insert(&request.id) {"),
    ("cost: each copy counts", "count/spent.rs", "if !days.has(day) || !seen.insert(&request.id) {", "let _ = seen.insert(&request.id);\n                if !days.has(day) {"),
    ("cost: sessions counts requests", "count/spent.rs", "if sum.last.replace(at) != Some(at) {", "if sum.last.replace(at) != None {"),
    ("a stretch ends with its last line and not with the latest", "count/stretch.rs", "end.map_or(mark.at, |end| end.max(mark.at))", "mark.at"),
    ("rounds in the order of the file", "count/stretch.rs", "    starts.sort_unstable();\n    let mut requests", "    let mut requests"),
    ("a round has what was asked before it", "count/stretch.rs", "            if started <= request.at {\n                bill.add(request);\n            }", "            bill.add(request);"),
    ("the unknown child is of no wait", "count/path.rs", "known.chain([&self.unknown])", "known.chain([])"),
    ("the own tool does not hold a wait", "count/path.rs", "own.is_none_or(|&own| own <= end).then_some(child)", "{\n            let _ = own;\n            Some(child)\n        }"),
    ("the child that ends first has it", "count/path.rs", "(span.end(), Reverse(whose)) <= (last.end(), Reverse(*who))", "(span.end(), Reverse(whose)) >= (last.end(), Reverse(*who))"),
    ("a price that is missing is zero", "count/prices.rs", "cost_usd: no_price.is_empty().then_some(known)", "cost_usd: Some(known)"),
    ("an answer keeps its first usage", "read/agent.rs", "request.tokens = tokens.unwrap_or(request.tokens);", "let _ = tokens;"),
    ("isMeta is a message for the main one", "read/agent.rs", "if meta || stopped {", "if stopped {"),
    ("isMeta is no message for an agent", "read/agent.rs", "(later || peer || ended || typed)", "((later && false) || peer || ended || typed)"),
    ("a notice needs no source", "read/agent.rs", "ended && line.source == \"\\\"system\\\"\"", "ended"),
    ("a file that fails in the middle is left without a word", "read/others.rs", "                self.problems.push(Problem::Agent { session, agent, why });\n", "                let _ = (session, agent, why);\n"),
    ("several sessions: the first one", "read.rs", "if ids.len() > 1 {", "if ids.len() > 1_000 {"),
    ("agents that nobody waited for: the one that worked less goes first", "tell.rs", "Reverse(agents[at].working_ms), &agents[at].agent", "agents[at].working_ms, &agents[at].agent"),
    ("an agent does not bring those above it", "tell.rs", "if many + way.len() <= MOST {", "if way.len() == 1 && many < MOST {"),
    ("show: the 20 rounds are the first ones", "tell.rs", "    order.sort_by_key(|&at| Reverse(sizes[at]));\n", "    let _ = Reverse(0);\n    order.reverse();\n    order.reverse();\n"),
    ("compare: the sign is of a less b", "cli/screen/compare.rs", "less if less < 0.0 =>", "less if less > 0.0 =>"),
]


def broken(text, old, new):
    """The same file with the other thing in it, if what was there is there once."""
    if text.count(old) != 1:
        return None
    return text.replace(old, new)


def tests(which):
    """Which tests failed, or nothing if it does not compile."""
    done = subprocess.Popen(
        [*CARGO, "nextest", "run", "-p", "cc-past", "--locked", "--no-fail-fast", "--color", "never", "--status-level", "fail",
         "--final-status-level", "fail", "--failure-output", "never", "--success-output", "never", "-E", which],
        stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, start_new_session=True)
    try:
        said = done.communicate(timeout=150)[1]
    except subprocess.TimeoutExpired:
        os.killpg(done.pid, signal.SIGKILL)
        done.communicate()
        return ["it never ends"], ""
    failed = sorted(set(re.findall(r"^\s+(?:FAIL|TIMEOUT|SIGABRT|SIGSEGV|ABORT)\b.*?\] (?:\([^)]*\) )?\s*(.+)$", said, re.M)))
    if done.returncode and not failed:
        return None, said
    return failed, said


def main(begin, minutes):
    began = time.monotonic()
    failed, said = tests(FAST)
    print(f"nothing broken: {failed} ({time.monotonic() - began:.0f} s)", flush=True)
    if failed is None:
        print(said[-3000:])
        return
    alive = []
    for number, (name, file, old, new) in enumerate(MUTANTS):
        if number < begin:
            continue
        if time.monotonic() - began > minutes * 60:
            print(f"no time for number {number} and what comes after it")
            break
        path, started = SRC / file, time.monotonic()
        text = path.read_text()
        other = broken(text, old, new)
        if other is None:
            print(f"{number:3} NOT THERE  {name}: {text.count(old)}")
            continue
        path.write_text(other)
        try:
            failed, said = tests(FAST)
            if failed == []:
                # Now all of them, with Chrome and the large file.
                failed, said = tests("package(cc-past)")
        finally:
            path.write_text(text)
        took = f"{time.monotonic() - started:.0f} s"
        if failed is None:
            wrong = [one for one in said.splitlines() if one.startswith("error")][:3]
            print(f"{number:3} DOES NOT COMPILE  {name}: {wrong}", flush=True)
        elif failed:
            print(f"{number:3} seen   {name} ({took}): {len(failed)}, {'; '.join(failed[:3])}", flush=True)
        else:
            alive.append(name)
            print(f"{number:3} NOBODY SEES IT  {name} ({took})", flush=True)
    print(f"{len(alive)} that nobody sees")


if __name__ == "__main__":
    if sys.argv[1:] == ["--look"]:
        for number, (name, file, old, new) in enumerate(MUTANTS):
            count = (SRC / file).read_text().count(old)
            if count != 1:
                print(number, name, count)
        print(len(MUTANTS), "looked at")
    else:
        main(int(sys.argv[1]), float(sys.argv[2]))
