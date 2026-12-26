//! The answers in words, for a terminal. The page has the same tables.

use crate::cost::{Bill, By, Group};
use crate::detail::Detail;
use crate::money::{Cost, Tokens};
use crate::session::MAIN;
use crate::summary::{Comparison, Difference, Summary};
use crate::when::Moment;
use jiff::tz::TimeZone;
use lab_core::doc::{Doc, Table};
use lab_core::say::{UNKNOWN, count, many, percent, time, usd};

/// How long the name of a session is at least, when nobody says it whole.
const SHORT: usize = 8;

/// Says moments on the clock of somebody.
pub(crate) struct Clock<'a> {
    zone: &'a TimeZone,
    /// Whether everything is on the same day, and then only its hours are said.
    one_day: bool,
}

impl<'a> Clock<'a> {
    /// For what goes on from the beginning of a session to its end.
    pub fn of(session: &Summary, zone: &'a TimeZone) -> Self {
        let day = |moment: Option<Moment>| moment.map(|moment| moment.day(zone));
        Self { zone, one_day: day(session.started) == day(session.ended) }
    }

    pub fn say(&self, moment: Moment) -> String {
        if self.one_day { moment.clock(self.zone) } else { moment.day_and_clock(self.zone) }
    }

    /// The same without seconds, for where there is little room.
    pub fn brief(&self, moment: Moment) -> String {
        if self.one_day { moment.clock(self.zone) } else { moment.brief(self.zone) }
    }

    fn maybe(&self, moment: Option<Moment>) -> String {
        moment.map_or_else(|| UNKNOWN.to_owned(), |moment| self.say(moment))
    }
}

/// How each of these begins, as long as it has to be for it to be of one only.
pub fn short(all: &[String], one: &str) -> String {
    let shared = |other: &String| one.chars().zip(other.chars()).take_while(|(a, b)| a == b).count();
    let longest = all.iter().filter(|other| *other != one).map(shared).max().unwrap_or(0);
    one.chars().take(SHORT.max(longest + 1)).collect()
}

fn ms(ms: u64) -> String {
    time(ms as f64)
}

/// How long something took, if somebody knows.
fn known(timed: bool, value: u64) -> String {
    if timed { ms(value) } else { UNKNOWN.to_owned() }
}

fn number(value: u64) -> String {
    count(value as f64)
}

fn dollars(value: f64) -> String {
    if value < 0.0 {
        return format!("-{}", dollars(-value));
    }
    // It would be rounded to nothing, and it is not.
    if value > 0.0 && value < 0.000_05 { "<$0.0001".to_owned() } else { usd(value) }
}

/// What it cost. What nobody knows is never nothing.
pub(crate) fn cost(cost: &Cost) -> String {
    match cost.cost_usd {
        Some(value) => dollars(value),
        None if cost.cost_known_usd > 0.0 => format!("at least {}", dollars(cost.cost_known_usd)),
        None => UNKNOWN.to_owned(),
    }
}

/// Which models have no price, if there are any.
pub(crate) fn no_price<'a>(costs: impl IntoIterator<Item = &'a Cost>) -> Option<String> {
    let mut all: Vec<&str> = costs.into_iter().flat_map(|cost| &cost.no_price).map(String::as_str).collect();
    all.sort_unstable();
    all.dedup();
    (!all.is_empty()).then(|| format!("No price for: {}. What they cost is not here.", all.join(", ")))
}

/// Lines that nobody could read, if there are any.
pub(crate) fn broken(lines: u64) -> Option<String> {
    let (were, they) = if lines == 1 { ("was", "it") } else { ("were", "they") };
    (lines > 0).then(|| format!("{} {were} broken, and what {they} said is not here.", many(lines as usize, "line")))
}

/// Requests of which nobody knows the time, if there are any.
pub(crate) fn untimed(requests: u64) -> Option<String> {
    let (come, they) = if requests == 1 { ("comes", "it") } else { ("come", "they") };
    let requests = (requests > 0).then(|| many(requests as usize, "request"))?;
    Some(format!("{requests} {come} before any message: nobody knows how long {they} took."))
}

fn name(name: Option<&String>) -> String {
    name.map_or_else(|| UNKNOWN.to_owned(), Clone::clone)
}

/// The sessions, one on each line. `short` says how each one begins.
pub fn list(all: &[Summary], short: impl Fn(&str) -> String, zone: &TimeZone) -> Doc {
    let columns =
        ["session", "project", "began", "ended", ">took", ">Claude worked", ">waited for you", ">agents", ">cost"];
    let mut table = Table::new(&columns);
    for one in all {
        table.row(vec![
            short(&one.session),
            name(one.project.as_ref()),
            one.started.map_or_else(|| UNKNOWN.to_owned(), |moment| moment.minute(zone)),
            one.started
                .zip(one.ended)
                .map_or_else(|| UNKNOWN.to_owned(), |(began, ended)| ended.minute_after(began, zone)),
            known(one.timed, one.elapsed_ms),
            known(one.timed, one.working_ms),
            known(one.timed, one.waiting_ms),
            number(one.agents),
            cost(&one.cost),
        ]);
    }
    let mut doc = Doc::new();
    let sum = |of: fn(&Summary) -> u64| all.iter().map(of).sum();
    let notes = no_price(all.iter().map(|one| &one.cost)).into_iter();
    let notes = notes.chain(untimed(sum(|one| one.untimed_requests))).chain(broken(sum(|one| one.broken_lines)));
    doc.table("", table).list(notes.collect());
    doc
}

/// What a session is called, to begin with.
pub(crate) fn title(one: &Summary) -> String {
    match &one.project {
        Some(project) => format!("Session {} of {project}", one.session),
        None => format!("Session {}", one.session),
    }
}

/// The numbers of the whole session, each one with its name.
pub(crate) fn numbers(one: &Summary) -> Vec<(&'static str, String)> {
    vec![
        ("took", known(one.timed, one.elapsed_ms)),
        ("Claude worked", known(one.timed, one.working_ms)),
        ("waited for you", known(one.timed, one.waiting_ms)),
        ("cost", cost(&one.cost)),
        ("rounds", rounds_of(one)),
        ("agents, besides the main one", number(one.agents)),
        ("requests to the model", number(one.requests)),
        ("tokens", number(one.tokens.all())),
    ]
}

/// How many rounds there were. If no message is known to be of a person, nobody knows.
fn rounds_of(one: &Summary) -> String {
    if one.timed { number(one.rounds) } else { UNKNOWN.to_owned() }
}

/// From when until when it was.
pub(crate) fn span(one: &Summary, zone: &TimeZone) -> String {
    match (one.started, one.ended) {
        (Some(started), Some(ended)) => {
            let end = if started.day(zone) == ended.day(zone) { ended.clock(zone) } else { ended.second(zone) };
            format!("From {} to {end}.", started.second(zone))
        }
        _ => "Nobody worked in it.".to_owned(),
    }
}

/// What to know before believing the numbers of this session.
pub(crate) fn notes(one: &Summary) -> Vec<String> {
    let notes = no_price([&one.cost]).into_iter().chain(untimed(one.untimed_requests));
    notes.chain(broken(one.broken_lines)).collect()
}

/// A session from inside.
pub fn show(one: &Detail, zone: &TimeZone) -> Doc {
    let clock = Clock::of(&one.summary, zone);
    let mut doc = Doc::new();
    doc.title(title(&one.summary)).text(span(&one.summary, zone));
    let mut whole = Table::new(&["the whole session", ">"]);
    numbers(&one.summary).into_iter().for_each(|(name, value)| whole.row(vec![name.to_owned(), value]));
    doc.table("", whole).list(notes(&one.summary));
    doc.table("Rounds", rounds(one, &clock));
    doc.table("Agents: when they worked", times(one, &clock));
    doc.table("Agents: what they cost", spent(one));
    doc.table("Tools", tools(one));
    doc.table("How many agents worked at once", at_once(one));
    doc.table("Who the end waited for", waited(one));
    doc
}

/// Round by round.
pub(crate) fn rounds(one: &Detail, clock: &Clock<'_>) -> Table {
    let mut table = Table::new(&[">round", "began", ">Claude worked", ">requests", ">cost"]);
    for round in &one.by_round {
        table.row(vec![
            round.n.to_string(),
            clock.say(round.started),
            ms(round.working_ms),
            number(round.requests),
            cost(&round.cost),
        ]);
    }
    table
}

/// What each agent is called and when it worked.
pub(crate) fn times(one: &Detail, clock: &Clock<'_>) -> Table {
    let columns = [
        "agent",
        "what for",
        "type",
        ">worked",
        ">the end waited for it",
        "began",
        "ended",
        ">stretches",
        ">tools",
        "launched by",
    ];
    let mut table = Table::new(&columns);
    for agent in &one.by_agent {
        // Nobody launched the main one, and that is known.
        let missing = if agent.agent == MAIN { "" } else { UNKNOWN };
        let or_missing = |name: &Option<String>| name.clone().unwrap_or_else(|| missing.to_owned());
        table.row(vec![
            agent.agent.clone(),
            or_missing(&agent.name),
            or_missing(&agent.kind),
            known(agent.stretches > 0 || agent.untimed_requests == 0, agent.working_ms),
            known(one.summary.timed, agent.path_ms),
            clock.maybe(agent.started),
            clock.maybe(agent.ended),
            number(agent.stretches as u64),
            number(agent.tools as u64),
            or_missing(&agent.parent),
        ]);
    }
    table
}

const TOKENS: [&str; 5] = [">input", ">output", ">cache read", ">cache written 5m", ">cache written 1h"];

fn tokens(tokens: &Tokens) -> [String; 5] {
    let Tokens { input, output, cache_read, cache_write_5m, cache_write_1h } = *tokens;
    [input, output, cache_read, cache_write_5m, cache_write_1h].map(number)
}

/// What each agent asked and what it cost.
pub(crate) fn spent(one: &Detail) -> Table {
    let mut table = Table::new(&[&["agent", "models", "effort", ">requests"][..], &TOKENS, &[">cost"]].concat());
    for agent in &one.by_agent {
        let models = if agent.models.is_empty() { "none".to_owned() } else { agent.models.join(", ") };
        let mut row = vec![agent.agent.clone(), models, name(agent.effort.as_ref()), number(agent.requests)];
        row.extend(tokens(&agent.tokens));
        row.push(cost(&agent.cost));
        table.row(row);
    }
    table
}

/// What the tools took.
pub(crate) fn tools(one: &Detail) -> Table {
    let columns =
        ["tool", ">calls", ">failed", ">never ended", ">all calls added up", ">at least one going on", ">longest"];
    let mut table = Table::new(&columns);
    for tool in &one.by_tool {
        // Without any that has ended, nobody knows how long they take.
        let known = tool.unfinished < tool.calls;
        let long = |value| if known { ms(value) } else { UNKNOWN.to_owned() };
        table.row(vec![
            tool.tool.clone(),
            number(tool.calls as u64),
            number(tool.failed as u64),
            number(tool.unfinished as u64),
            long(tool.total_ms),
            long(tool.busy_ms),
            long(tool.longest_ms),
        ]);
    }
    table
}

/// For how long so many of them worked.
pub(crate) fn at_once(one: &Detail) -> Table {
    let mut table = Table::new(&[">agents", ">for", ">of the session"]);
    for (agents, long) in &one.at_once.ms {
        table.row(vec![agents.to_string(), ms(*long), part(*long, one.summary.elapsed_ms)]);
    }
    table
}

/// For how long the end waited for each one, and the longest first.
pub(crate) fn waited(one: &Detail) -> Table {
    let mut table = Table::new(&["agent", "what for", ">for", ">of the work"]);
    let mut all: Vec<_> = one.by_agent.iter().filter(|agent| agent.path_ms > 0).collect();
    all.sort_by_key(|agent| std::cmp::Reverse(agent.path_ms));
    for agent in all {
        table.row(vec![
            agent.agent.clone(),
            agent.name.clone().unwrap_or_default(),
            ms(agent.path_ms),
            part(agent.path_ms, one.summary.working_ms),
        ]);
    }
    table
}

/// Each time that each one worked, for whoever cannot see the drawing.
pub(crate) fn stretches(one: &Detail, clock: &Clock<'_>) -> Table {
    let mut table = Table::new(&["agent", "what for", "from", "to", ">worked"]);
    for agent in &one.by_agent {
        for &(begin, end) in &agent.spans {
            table.row(vec![
                agent.agent.clone(),
                agent.name.clone().unwrap_or_default(),
                clock.say(Moment(begin)),
                clock.say(Moment(end)),
                ms(end - begin),
            ]);
        }
    }
    table
}

/// Who the end waited for, one piece after another.
pub(crate) fn path(one: &Detail, clock: &Clock<'_>) -> Table {
    let mut table = Table::new(&["agent", "from", ">for"]);
    for step in &one.path {
        table.row(vec![step.agent.clone(), clock.say(step.started), ms(step.ms)]);
    }
    table
}

fn part(of: u64, whole: u64) -> String {
    let share = of as f64 / whole as f64;
    match whole {
        0 => UNKNOWN.to_owned(),
        _ if of > 0 && share < 0.0005 => "<0.1%".to_owned(),
        _ => percent(share),
    }
}

/// The money and the tokens, added up.
pub fn bill(bill: &Bill, by: By) -> Doc {
    let what = match by {
        By::Day => "day",
        By::Project => "project",
        By::Model => "model",
        By::Agent => "type of agent",
    };
    let mut table = Table::new(&[&[what, ">sessions", ">requests"][..], &TOKENS, &[">cost"]].concat());
    let mut row = |group: &Group| {
        let mut row = vec![group.key.clone(), number(group.sessions as u64), number(group.requests)];
        row.extend(tokens(&group.tokens));
        row.push(cost(&group.cost));
        table.row(row);
    };
    bill.groups.iter().for_each(&mut row);
    row(&bill.whole);
    let mut doc = Doc::new();
    doc.table("", table).list(no_price([&bill.whole.cost]).into_iter().chain(broken(bill.broken_lines)).collect());
    doc
}

/// Two sessions, one next to the other. `short` says how each one begins.
pub fn compare(both: &Comparison, short: impl Fn(&str) -> String, zone: &TimeZone) -> Doc {
    let Comparison { a, b, difference: more } = both;
    let (first, second) = (format!(">{}", short(&a.session)), format!(">{}", short(&b.session)));
    let mut table = Table::new(&["", &first, &second, ">difference"]);
    let mut row = |what: &str, a: String, b: String, more: String| table.row(vec![what.to_owned(), a, b, more]);
    let began = |one: &Summary| one.started.map_or_else(|| UNKNOWN.to_owned(), |moment| moment.minute(zone));
    row("project", name(a.project.as_ref()), name(b.project.as_ref()), String::new());
    row("began", began(a), began(b), String::new());
    let times: [Count; 3] = [
        ("took", |one| one.elapsed_ms, more.elapsed_ms),
        ("Claude worked", |one| one.working_ms, more.working_ms),
        ("waited for you", |one| one.waiting_ms, more.waiting_ms),
    ];
    for (what, of, more) in times {
        let more = if a.timed && b.timed { signed(more, time) } else { UNKNOWN.to_owned() };
        row(what, known(a.timed, of(a)), known(b.timed, of(b)), more);
    }
    row("cost", cost(&a.cost), cost(&b.cost), cost_more(more.cost_usd));
    let more_rounds = if a.timed && b.timed { signed(more.rounds, count) } else { UNKNOWN.to_owned() };
    row("rounds", rounds_of(a), rounds_of(b), more_rounds);
    for (what, of, more) in counts(more) {
        row(what, number(of(a)), number(of(b)), signed(more, count));
    }
    let mut doc = Doc::new();
    let notes = no_price([&a.cost, &b.cost]).into_iter().chain(untimed(a.untimed_requests + b.untimed_requests));
    doc.table("", table).list(notes.collect());
    doc
}

type Count = (&'static str, fn(&Summary) -> u64, i64);

fn counts(more: &Difference) -> [Count; 8] {
    [
        ("agents, besides the main one", |one| one.agents, more.agents),
        ("requests to the model", |one| one.requests, more.requests),
        ("tokens: input", |one| one.tokens.input, more.tokens.input),
        ("tokens: output", |one| one.tokens.output, more.tokens.output),
        ("tokens: cache read", |one| one.tokens.cache_read, more.tokens.cache_read),
        ("tokens: cache written 5m", |one| one.tokens.cache_write_5m, more.tokens.cache_write_5m),
        ("tokens: cache written 1h", |one| one.tokens.cache_write_1h, more.tokens.cache_write_1h),
        ("broken lines", |one| one.broken_lines, more.broken_lines),
    ]
}

/// What there is more, with its sign.
fn signed(more: i64, say: fn(f64) -> String) -> String {
    let plus = if more > 0 { "+" } else { "" };
    format!("{plus}{}", say(more as f64))
}

fn cost_more(more: Option<f64>) -> String {
    match more {
        Some(more) if more > 0.0 => format!("+{}", dollars(more)),
        Some(more) => dollars(more),
        None => UNKNOWN.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_called_by_as_much_as_it_takes() {
        let all = ["aaaabbbbcccc", "aaaabbbbdddd", "eeeeffffgggg", "ñ"].map(str::to_owned);
        let said: Vec<String> = all.iter().map(|one| short(&all, one)).collect();
        assert_eq!(said, ["aaaabbbbc", "aaaabbbbd", "eeeeffff", "ñ"]);
    }

    #[test]
    fn a_part_that_is_little_is_not_nothing() {
        let said = [(0, 1000), (1, 10_000), (5, 10_000), (1, 3), (3, 3), (0, 0)].map(|(of, whole)| part(of, whole));
        assert_eq!(said, ["0%", "<0.1%", "0.1%", "33.3%", "100%", "unknown"]);
    }

    #[test]
    fn what_there_is_more_has_a_sign_and_nothing_has_none() {
        assert_eq!([5, 0, -5].map(|more| signed(more, count)), ["+5", "0", "-5"]);
        assert_eq!([Some(2.5), Some(0.0), Some(-2.5), None].map(cost_more), ["+$2.50", "$0.00", "-$2.50", "unknown"]);
    }

    #[test]
    fn a_little_money_is_not_nothing() {
        let known = |value: Option<f64>, known: f64| {
            cost(&Cost { cost_usd: value, cost_known_usd: known, no_price: Vec::new() })
        };
        assert_eq!(known(Some(0.0), 0.0), "$0.00");
        assert_eq!(known(Some(0.000_01), 0.000_01), "<$0.0001");
        assert_eq!(known(Some(12.34), 12.34), "$12.34");
        assert_eq!((known(None, 0.0), known(None, 2.0)), ("unknown".to_owned(), "at least $2.00".to_owned()));
        assert_eq!([-0.5, -2.0, -0.000_01].map(dollars), ["-$0.5000", "-$2.00", "-<$0.0001"]);
    }
}
