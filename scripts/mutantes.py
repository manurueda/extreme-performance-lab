#!/usr/bin/env python3
"""Breaks one rule of the reading at a time, and says which tests notice it."""
import re, subprocess, sys
R = "crates/cc-past/src/read/"
ALL = [
    ("a team or a channel is nobody", "line.rs", '"peer" | "coordinator" | "channel"', '"peer"'),
    ("going on by itself is nothing", "line.rs", 'Some("auto-continuation") => Some(Sender::Notice)', 'Some("auto-continuation") => None'),
    ("a summary is a message", "line.rs", "if self.summary {", "if false {"),
    ("with isMeta another session is nobody", "line.rs", '"channel") => Some(Sender::Peer)', '"channel") if !self.meta => Some(Sender::Peer)'),
    ("a reminder is a message", "line.rs", "if self.meta {\n            return None;", "if false {\n            return None;"),
    ("a suggestion is nobody's", "line.rs", ' | "suggestion_accepted"', ""),
    ("a skill is nothing", "line.rs", "_ if self.begins.command => Some(Sender::Person),", ""),
    ("the lines of an agent are of the person", "line.rs", "old && !self.aside &&", "old &&"),
    ("without saying it is always the person", "line.rs", "None if old &&", "None if"),
    ("without saying it is never the person", "line.rs", "None if old &&", "None if false && old &&"),
    ("an image is not a message", "line.rs", "(begins.some, begins.own) = (true, true)", "()"),
    ("a notice for an agent is of an agent", "line.rs", '_ if origin == Some("task-notification") => Some(Sender::Notice),', ""),
    ("a stop is nothing", "line.rs", "if self.begins.stopped {", "if false {"),
    ("what is left of the cache is lost", "line.rs", "(five, written.saturating_sub(five))", "(five, 0)"),
    ("half an emoji breaks a text", "line.rs", "unwrap_or(char::REPLACEMENT_CHARACTER)", "unwrap()"),
    ("a path of Windows is one name", "line.rs", "rsplit(['/', '\\\\'])", "rsplit(['/'])"),
    ("the first usage is the good one", "agent.rs", "old.tokens = answer.tokens.unwrap_or(old.tokens);", "let _ = old;"),
    ("no usage is a zero", "agent.rs", "old.tokens = answer.tokens.unwrap_or(old.tokens);", "old.tokens = answer.tokens.unwrap_or_default();"),
    ("the last result is the good one", "agent.rs", "if call.done.is_none() {", "if true {"),
    ("a line that is being written is broken", "agent.rs", ".is_none_or(|line| self.take(line))", ".is_some_and(|line| self.take(line))"),
    ("a fork keeps what was before", "agent.rs", "            self.forget();\n", ""),
    ("a fork keeps the rest of the answer", "agent.rs", "if !same && launch.is_none()", "if launch.is_none()"),
    ("whoever launches is a fork", "agent.rs", "None => !self.asked && ", "None => "),
    ("the result of a fork is work", "agent.rs", "self.copied.calls.contains(call)", "false && self.copied.calls.contains(call)"),
    ("an answer of the program is a request", "agent.rs", "answer.model.as_deref() != Some(NO_MODEL)", "answer.model.as_deref() != Some(\"\")"),
    ("a line without its time has none", "agent.rs", "line.at.or(self.file.at)", "line.at"),
    ("what nobody can place is not broken", "agent.rs", "(Kind::Answer(_), None) => return false,", "(Kind::Answer(_), None) => return true,"),
    ("where it went is the project", "agent.rs", "if self.project.is_none() {", "if line.project().is_some() {"),
    ("an id is kept as it came", "agent.rs", "if written.bytes().all(letter) => Some(written)", "=> Some(written)"),
    ("it runs after whoever writes", "agent.rs", "file.take(bytes.min(LARGEST))", "file.take(LARGEST)"),
    ("its own call launched it", "agent.rs", "*launched != agent && ", ""),
    ("circles stay", "agent.rs", "circles.push(at);", ""),
    ("the last agent goes anywhere", "agent.rs", "(!one.main, first.is_none(), first, one.agent.id.clone())", "(!one.main, false, first, one.agent.id.clone())"),
    ("no line is too long", "lines.rs", "const LONGEST: usize = 32 << 20;", "const LONGEST: usize = 512 << 20;"),
    ("a bad byte loses the line", "lines.rs", "bytes[bad..good].fill(b'?');", "bytes.fill(b'?');"),
    ("an old copy of an agent is an agent", "place.rs", "!id.is_empty() && !said.contains(SET_ASIDE)", "!id.is_empty()"),
    ("old copies are strange files", "place.rs", "Some(id) if id.contains(SET_ASIDE) => self.old += 1,", ""),
    ("a workflow has no agents", "place.rs", "const DEEPEST: usize = 8;", "const DEEPEST: usize = 0;"),
    ("a session without its file is gone", "place.rs", "if !agents.is_empty() || !closed.is_empty() {", "if false {"),
    ("a project with agents is a session", "place.rs", " if !has_lines(&inside) =>", " =>"),
    ("the first folder is the one", "mod.rs", "min_by_key(|one| Reverse(size(one)))", "next()"),
    ("the beginning is always enough", "mod.rs", "if enough(&main) {", "if true {"),
    ("several at once come in any order", "mod.rs", "done.sort_unstable_by_key(|(at, _)| *at);", "done.reverse();"),
    ("the largest letter of the system", "mod.rs", "Ok(Some(Kind::Folder | Kind::Link | Kind::Other)) => ErrorKind::InvalidInput.into(),", ""),
    ("a link to the projects is nothing", "mod.rs", "Some(Kind::Folder | Kind::Link))", "Some(Kind::Folder))"),
    ("basic is always a token", "mod.rs", "scrub(&hold(&cc_report::doc::plain(&some)))", "scrub(&cc_report::doc::plain(&some))"),
    ("basic is never a token", "mod.rs", '!next.contains(|one: char| one.is_ascii_digit() || one == \'=\')', "next.len() < 1_000_000"),
    ("a secret gets out", "mod.rs", "lab_core::private::scrub(&hold(&cc_report::doc::plain(&some)))", "hold(&cc_report::doc::plain(&some))"),
    ("a terminal obeys", "mod.rs", "hold(&cc_report::doc::plain(&some))", "hold(&some)"),
    ("half a secret gets out", "mod.rs", "some.truncate(some.rfind(char::is_whitespace).unwrap_or(some.len()));", ""),
    ("the pieces of an agent go by name", "mod.rs", "(file.first().is_none(), file.first())", "()"),
    ("a file that cannot be read is nothing", "mod.rs", "                agent.miss();\n", ""),
]
old = subprocess.run(["git", "show", "d324e22:" + R + "mod.rs"], capture_output=True, text=True).stdout
ALL = [one for one in ALL if one[0] in ("a notice for an agent is of an agent", "it runs after whoever writes")]
ALL += [("a call inside of its own file stays", "agent.rs", "if !same && launch.is_none() {", "if true {")]
0 and ALL.insert(0, ("the reading that there was before", "mod.rs", open(R + "mod.rs").read(), old))
missed = 0
for name, file, before, after in ALL:
    path = R + file
    text = open(path).read()
    if text.count(before) != 1:
        print(f"??  {name}: it is there {text.count(before)} times"); missed += 1; continue
    open(path, "w").write(text.replace(before, after))
    try:
        run = subprocess.run("cargo --config .github/cargo.toml nextest run -p cc-past --locked --no-fail-fast --profile ci --color never".split(), capture_output=True, text=True, timeout=240)
        said = run.stdout + run.stderr
        failed = sorted(set(re.findall(r"(?:FAIL|SIG\w+|TIMEOUT) \[[^]]*\] \([^)]*\) \S+ (\S+)", said)))
        if "could not compile" in said:
            errors = re.findall(r"^error.*$", said, re.M); print(f"??  {name}: {errors[:2]}"); missed += 1
        elif not failed:
            print(f"NO  {name}"); missed += 1
        else:
            print(f"ok  {name}: {', '.join(one.split('::')[-1] for one in failed)[:900 if text == before else 200]}")
    except subprocess.TimeoutExpired:
        print(f"ok  {name}: it never ends")
    finally:
        open(path, "w").write(text)
    sys.stdout.flush()
print(f"{len(ALL)} broken, {missed} that nobody noticed")
