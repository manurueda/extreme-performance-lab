//! One session as a person reads it: its numbers, and then what is behind them.

use super::table::{Side, Table, short};
use super::words::{count, known, many, no_price, share, time};
use cc_past::answer::{Agent, Show, Summary, Tokens, Tool};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use lab_core::say::UNKNOWN;
use std::collections::{HashMap, HashSet};

use Side::{Left, Right};

/// So many steps to the right, at most, for whoever is below somebody.
const DEEPEST: usize = 8;

/// All of a session. The hours are those of this zone.
pub fn show(all: &Show, zone: &TimeZone) -> String {
    let names = names(&all.by_agent);
    let clock = Clock::new(all, zone);
    let mut parts = vec![numbers(all, zone), rounds(all, &clock), agents(all, &names, &clock)];
    if !all.by_tool.is_empty() {
        parts.push(tools(&all.by_tool));
    }
    parts.extend([at_once(all), path(all, &names)]);
    parts.join("\n")
}

/// Says a moment: with its day only if not all of them are of the same one.
struct Clock<'a> {
    zone: &'a TimeZone,
    format: &'static str,
}

impl<'a> Clock<'a> {
    fn new(all: &Show, zone: &'a TimeZone) -> Self {
        let rounds = all.by_round.iter().map(|round| round.started);
        let agents = all.by_agent.iter().filter_map(|agent| agent.started);
        let days: HashSet<_> = rounds.chain(agents).map(|at| zone.to_datetime(at).date()).collect();
        Self { zone, format: if days.len() > 1 { "%Y-%m-%d %H:%M:%S" } else { "%H:%M:%S" } }
    }

    fn say(&self, at: Timestamp) -> String {
        self.zone.to_datetime(at).strftime(self.format).to_string()
    }
}

/// The same numbers as in a list, in words.
fn numbers(all: &Show, zone: &TimeZone) -> String {
    let one = &all.summary;
    // With its zone, that can be another one at the end if the clocks were changed.
    let date = |at: Timestamp| {
        let here = zone.to_datetime(at).strftime("%Y-%m-%d %H:%M:%S");
        format!("{here} {}", zone.to_offset_info(at).abbreviation())
    };
    let part = |ms: u64| match share(ms, one.elapsed_ms) {
        share if share.is_empty() => time(ms),
        share => format!("{}, {share}", time(ms)),
    };
    let agents = match one.agents {
        0 => "none but the main one".to_owned(),
        some => format!("{}, and at most {} at once with the main one", count(some), count(all.at_once.most)),
    };
    let mut table = Table::plain(&[Left, Left]);
    let mut row = |what: &str, says: String| table.row([what.to_owned(), says]);
    row("project", known(one.project.as_deref()));
    row("began", date(one.started));
    row("ended", date(one.ended));
    row("took", time(one.elapsed_ms));
    row("worked", part(one.working_ms));
    row("waited for you", part(one.waiting_ms));
    row("rounds", count(one.rounds));
    row("agents", agents);
    row("requests", count(one.requests));
    row("tokens", tokens(&one.tokens));
    row("cost", one.money.said());
    let left_out = left_out(one);
    if !left_out.is_empty() {
        row("left out", left_out.join(", "));
    }
    let note = no_price([&one.money]).map(|note| format!("  {note}\n")).unwrap_or_default();
    format!("Session {}\n{}{note}", one.session, table.text("  "))
}

fn tokens(all: &Tokens) -> String {
    format!(
        "{} in, {} out, {} read from the cache, {} written there for 5 minutes and {} for an hour",
        count(all.input),
        count(all.output),
        count(all.cache_read),
        count(all.cache_write_5m),
        count(all.cache_write_1h)
    )
}

/// What nobody could read, and is in no number.
fn left_out(one: &Summary) -> Vec<String> {
    let all = [(one.broken_lines, "broken line"), (one.unread_files, "unread file")];
    all.into_iter().filter(|(count, _)| *count > 0).map(|(count, what)| many(count, what)).collect()
}

fn rounds(all: &Show, clock: &Clock<'_>) -> String {
    if all.by_round.is_empty() {
        return "Rounds\n  none: no message of a person is in its files\n".to_owned();
    }
    let mut table = Table::new(&[
        ("n", Right),
        ("began", Right),
        ("took", Right),
        ("worked", Right),
        ("requests", Right),
        ("cost", Right),
    ]);
    for one in &all.by_round {
        let took = one.ended.as_millisecond().saturating_sub(one.started.as_millisecond());
        table.row([
            count(one.n),
            clock.say(one.started),
            time(u64::try_from(took).unwrap_or_default()),
            time(one.working_ms),
            count(one.requests),
            one.money.said(),
        ]);
    }
    format!("Rounds, each one until you wrote again\n{}", table.text("  "))
}

/// What to call each agent: by its name, and with its id if another one is called the same.
fn names(agents: &[Agent]) -> HashMap<&str, String> {
    let mut times: HashMap<String, usize> = HashMap::new();
    for name in agents.iter().filter_map(|agent| agent.name.as_deref()) {
        *times.entry(short(name)).or_default() += 1;
    }
    let name = |agent: &Agent| match agent.name.as_deref().map(short) {
        None => agent.agent.clone(),
        Some(name) if times.get(&name).is_some_and(|times| *times > 1) => format!("{name} ({})", agent.agent),
        Some(name) => name,
    };
    agents.iter().map(|agent| (agent.agent.as_str(), name(agent))).collect()
}

fn agents(all: &Show, names: &HashMap<&str, String>, clock: &Clock<'_>) -> String {
    let mut table = Table::new(&[
        ("agent", Left),
        ("type", Left),
        ("began", Right),
        ("worked", Right),
        ("requests", Right),
        ("tools", Right),
        // Not the `in` of the numbers above, that is without the cache.
        ("in + cache", Right),
        ("out", Right),
        ("cost", Right),
    ]);
    let (tree, lost) = tree(&all.by_agent);
    for (place, depth) in tree {
        let one = &all.by_agent[place];
        let name = names.get(one.agent.as_str()).map_or(one.agent.as_str(), String::as_str);
        table.row([
            format!("{}{name}", "  ".repeat(depth.min(DEEPEST))),
            short(&known(one.kind.as_deref())),
            // It did nothing, or its file is not there.
            one.started.map_or_else(|| "not seen".to_owned(), |at| clock.say(at)),
            time(one.working_ms),
            count(one.requests),
            count(one.tools),
            count(one.tokens.total() - one.tokens.output),
            count(one.tokens.output),
            one.money.said(),
        ]);
    }
    let note = match lost {
        0 => String::new(),
        1 => "  nobody knows who launched one of them, and it is below the main one\n".to_owned(),
        some => format!("  nobody knows who launched {some} of them, and they are below the main one\n"),
    };
    format!("Agents, each one below whoever launched it\n{}{note}", table.text("  "))
}

/// The place of each agent and how deep it is, each one after whoever launched it, and of how many nobody knows who did.
/// Those hang from the main one, and so does whoever is its own ancestor.
fn tree(agents: &[Agent]) -> (Vec<(usize, usize)>, usize) {
    let places: HashMap<&str, usize> =
        agents.iter().enumerate().rev().map(|(place, agent)| (agent.agent.as_str(), place)).collect();
    let says: Vec<Option<usize>> = agents.iter().map(|agent| places.get(agent.parent.as_deref()?).copied()).collect();
    let circle = |place: usize| {
        let mut above = says[place];
        // Nobody has more ancestors than agents there are.
        for _ in agents {
            match above {
                Some(next) if next != place => above = says[next],
                _ => break,
            }
        }
        above == Some(place)
    };
    let mut below = vec![Vec::new(); agents.len()];
    let mut lost = 0;
    for (place, said) in says.iter().enumerate().skip(1) {
        let above = said.filter(|_| !circle(place));
        lost += usize::from(above.is_none());
        below[above.unwrap_or(0)].push(place);
    }
    let (mut order, mut next) = (Vec::new(), Vec::from_iter((!agents.is_empty()).then_some((0, 0))));
    while let Some((place, depth)) = next.pop() {
        order.push((place, depth));
        next.extend(below[place].iter().rev().map(|child| (*child, depth + 1)));
    }
    (order, lost)
}

fn tools(all: &[Tool]) -> String {
    let mut table = Table::new(&[
        ("tool", Left),
        ("calls", Right),
        ("failed", Right),
        ("unfinished", Right),
        ("longest", Right),
        ("in all", Right),
    ]);
    for one in all {
        // A call without a result has no time, and that is not a zero.
        let timed = |ms: u64| if one.calls > one.unfinished { time(ms) } else { UNKNOWN.to_owned() };
        table.row([
            short(&one.tool),
            count(one.calls),
            count(one.failed),
            count(one.unfinished),
            timed(one.longest_ms),
            timed(one.total_ms),
        ]);
    }
    format!("Tools, and what ran at the same time is added up\n{}", table.text("  "))
}

fn at_once(all: &Show) -> String {
    let mut table = Table::new(&[("agents", Right), ("for", Right), ("share", Right)]);
    for (agents, ms) in &all.at_once.ms {
        table.row([count(*agents), time(*ms), share(*ms, all.summary.elapsed_ms)]);
    }
    format!("How many worked at once\n{}", table.text("  "))
}

/// The path, added up for each agent.
fn path(all: &Show, names: &HashMap<&str, String>) -> String {
    let mut each: HashMap<&str, u64> = HashMap::new();
    for piece in &all.path {
        *each.entry(piece.agent.as_str()).or_default() += piece.ms;
    }
    let mut longest: Vec<(&str, u64)> =
        all.by_agent.iter().filter_map(|agent| each.remove_entry(agent.agent.as_str())).collect();
    longest.sort_by_key(|(_, ms)| std::cmp::Reverse(*ms));
    let mut table = Table::new(&[("agent", Left), ("for", Right), ("share", Right)]);
    for (agent, ms) in longest {
        let name = names.get(agent).map_or(agent, String::as_str);
        table.row([name.to_owned(), time(ms), share(ms, all.summary.working_ms)]);
    }
    format!("For whom the end was waiting while somebody worked\n{}", table.text("  "))
}
