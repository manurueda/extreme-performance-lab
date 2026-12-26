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

/// How much of what an agent was launched for is said in a terminal, in letters.
const LONGEST_NAME: usize = 60;
/// How long the name of a session is at least, when nobody says it whole.
const SHORT: usize = 8;

/// Says moments on the clock of somebody.
pub(crate) struct Clock<'a> {
    zone: &'a TimeZone,
    /// Whether everything is on the same day, and then only its hours are said.
    one_day: bool,
}

impl<'a> Clock<'a> {
    /// For what there is in a session. Somebody can write in it on another day, and nobody answer.
    pub fn of(session: &Detail, zone: &'a TimeZone) -> Self {
        let whole = [session.summary.started, session.summary.ended].into_iter().flatten();
        let mut days = whole.chain(session.by_round.iter().map(|round| round.started)).map(|moment| moment.day(zone));
        let first = days.next();
        Self { zone, one_day: days.all(|day| Some(day) == first) }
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

/// The ids of all the sessions that there are, to say each one as short as it can be.
pub struct Ids(Vec<String>);

impl Ids {
    /// Of all of them.
    pub fn new(all: impl Iterator<Item = String>) -> Self {
        let mut all: Vec<String> = all.collect();
        all.sort_unstable();
        all.dedup();
        Self(all)
    }

    /// How this one begins, as long as it has to be for it to be of one only.
    pub fn short(&self, one: &str) -> String {
        // In order, the one that has most in common with it is next to it.
        let place = self.0.partition_point(|other| other.as_str() < one);
        let before = self.0[..place].last();
        let after = self.0[place..].iter().find(|other| *other != one);
        let shared = |other: &String| one.chars().zip(other.chars()).take_while(|(a, b)| a == b).count();
        let longest = before.into_iter().chain(after).map(shared).max().unwrap_or(0);
        one.chars().take(SHORT.max(longest + 1)).collect()
    }
}

fn ms(ms: u64) -> String {
    time(ms as f64)
}

fn number(value: u64) -> String {
    count(value as f64)
}

/// The same, if anybody knows it.
fn maybe<T>(value: Option<T>, say: impl Fn(T) -> String) -> String {
    value.map_or_else(|| UNKNOWN.to_owned(), say)
}

/// What it cost. What nobody knows is never nothing.
pub(crate) fn cost(cost: &Cost) -> String {
    match cost.cost_usd {
        Some(value) => usd(value),
        None if cost.cost_known_usd > 0.0 => format!("at least {}", usd(cost.cost_known_usd)),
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
    let were = if lines == 1 { "was" } else { "were" };
    (lines > 0).then(|| format!("{} {were} broken, and what they said is not here.", many(lines as usize, "line")))
}

fn name(name: Option<&String>) -> String {
    name.map_or_else(|| UNKNOWN.to_owned(), Clone::clone)
}

/// The sessions, one on each line.
pub fn list(all: &[Summary], ids: &Ids, zone: &TimeZone) -> Doc {
    let columns = ["session", "project", "began", ">took", ">Claude worked", ">waited for you", ">agents", ">cost"];
    let mut table = Table::new(&columns);
    for one in all {
        table.row(vec![
            ids.short(&one.session),
            name(one.project.as_ref()),
            one.started.map_or_else(|| UNKNOWN.to_owned(), |moment| moment.minute(zone)),
            maybe(one.elapsed_ms, ms),
            maybe(one.working_ms, ms),
            maybe(one.waiting_ms, ms),
            number(one.agents),
            cost(&one.cost),
        ]);
    }
    let mut doc = Doc::new();
    doc.table("", table);
    doc.list(known(&all.iter().collect::<Vec<_>>()));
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
        ("took", maybe(one.elapsed_ms, ms)),
        ("Claude worked", maybe(one.working_ms, ms)),
        ("waited for you", maybe(one.waiting_ms, ms)),
        ("cost", cost(&one.cost)),
        ("rounds", maybe(one.rounds, number)),
        ("agents, besides the main one", number(one.agents)),
        ("requests to the model", number(one.requests)),
        ("tokens", number(one.tokens.all())),
    ]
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
    known(&[one])
}

/// The same, of several.
fn known(all: &[&Summary]) -> Vec<String> {
    let sum = |of: fn(&Summary) -> u64| all.iter().map(|one| of(one)).sum();
    let notes = [
        no_price(all.iter().map(|one| &one.cost)),
        unread(sum(|one| one.unread_files)),
        summed_up(sum(|one| one.summaries)),
        untimed(sum(|one| one.untimed_requests)),
        broken(sum(|one| one.broken_lines)),
    ];
    notes.into_iter().flatten().collect()
}

/// Requests that are in no line of an answer, if there are any.
fn summed_up(summaries: u64) -> Option<String> {
    let times = (summaries > 0).then(|| many(summaries as usize, "time"))?;
    Some(format!("What had been said was summed up {times}. What that cost is not here."))
}

/// Files that are not here, if there are any.
fn unread(files: u64) -> Option<String> {
    let files = (files > 0).then(|| many(files as usize, "file"))?;
    Some(format!("Without {files} that could not be read. What is in there, and what it cost, nobody knows."))
}

/// Requests of which nobody knows how long they took, if there are any.
pub(crate) fn untimed(requests: u64) -> Option<String> {
    let requests = (requests > 0).then(|| many(requests as usize, "request"))?;
    Some(format!("Nobody knows how long {requests} took: no line before them says what the model answered to."))
}

/// A session from inside.
pub fn show(one: &Detail, zone: &TimeZone) -> Doc {
    let clock = Clock::of(one, zone);
    let mut doc = Doc::new();
    doc.title(title(&one.summary)).text(span(&one.summary, zone));
    let mut whole = Table::new(&["the whole session", ">"]);
    numbers(&one.summary).into_iter().for_each(|(name, value)| whole.row(vec![name.to_owned(), value]));
    doc.table("", whole).list(notes(&one.summary));
    // A line of a terminal has little room, and what somebody wrote can be of any length.
    let mut brief = one.clone();
    brief.by_agent.iter_mut().filter_map(|agent| agent.name.as_mut()).for_each(cut);
    for (_, title, table) in inside(&brief, &clock) {
        doc.table(title, table);
    }
    doc
}

fn cut(name: &mut String) {
    if let Some((end, _)) = name.char_indices().nth(LONGEST_NAME) {
        name.truncate(end);
        name.push('…');
    }
}

/// What there is inside of a session, for a terminal and for the page: a short name of each table, its title and itself.
pub(crate) fn inside(one: &Detail, clock: &Clock<'_>) -> [(&'static str, &'static str, Table); 6] {
    [
        ("rounds", "Rounds", rounds(one, clock)),
        ("agents", "Agents: when they worked", times(one, clock)),
        ("spent", "Agents: what they cost", spent(one)),
        ("tools", "Tools", tools(one)),
        ("at-once", "How many agents worked at once", at_once(one)),
        ("waited", "Who the end waited for", waited(one)),
    ]
}

/// Round by round.
fn rounds(one: &Detail, clock: &Clock<'_>) -> Table {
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
fn times(one: &Detail, clock: &Clock<'_>) -> Table {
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
            maybe(agent.working_ms, ms),
            maybe(agent.path_ms, ms),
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
    tokens.each().map(number)
}

/// What each agent asked and what it cost.
fn spent(one: &Detail) -> Table {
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
fn tools(one: &Detail) -> Table {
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
fn at_once(one: &Detail) -> Table {
    let mut table = Table::new(&[">agents", ">for", ">of the session"]);
    for (agents, long) in &one.at_once.ms {
        table.row(vec![agents.to_string(), ms(*long), part(*long, one.summary.elapsed_ms.unwrap_or(0))]);
    }
    table
}

/// For how long the end waited for each one, and the longest first.
fn waited(one: &Detail) -> Table {
    let mut table = Table::new(&["agent", "what for", ">for", ">of the work"]);
    let agents = one.by_agent.iter();
    let mut all: Vec<_> = agents.filter_map(|agent| Some((agent, agent.path_ms.filter(|ms| *ms > 0)?))).collect();
    all.sort_by_key(|(_, long)| std::cmp::Reverse(*long));
    for (agent, long) in all {
        table.row(vec![
            agent.agent.clone(),
            agent.name.clone().unwrap_or_default(),
            ms(long),
            part(long, one.summary.working_ms.unwrap_or(0)),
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
    let mut row = |key: String, group: &Group| {
        let mut row = vec![key, number(group.sessions as u64), number(group.requests)];
        row.extend(tokens(&group.tokens));
        row.push(cost(&group.cost));
        table.row(row);
    };
    bill.groups.iter().for_each(|group| row(name(group.key.as_ref()), group));
    row("all".to_owned(), &bill.whole);
    let summed_up = (bill.summed_up > 0).then(|| many(bill.summed_up, "session"));
    let notes = [
        no_price([&bill.whole.cost]),
        unread(bill.unread),
        summed_up.map(|all| format!("In {all}, what had been said was summed up. What that cost is not here.")),
    ];
    let mut doc = Doc::new();
    doc.table("", table).list(notes.into_iter().flatten().collect());
    doc
}

/// Two sessions, one next to the other.
pub fn compare(both: &Comparison, ids: &Ids, zone: &TimeZone) -> Doc {
    let Comparison { a, b, difference: more } = both;
    let (first, second) = (format!(">{}", ids.short(&a.session)), format!(">{}", ids.short(&b.session)));
    let mut table = Table::new(&["", &first, &second, ">difference"]);
    let mut row = |what: &str, a: String, b: String, more: String| table.row(vec![what.to_owned(), a, b, more]);
    let began = |one: &Summary| one.started.map_or_else(|| UNKNOWN.to_owned(), |moment| moment.minute(zone));
    row("project", name(a.project.as_ref()), name(b.project.as_ref()), String::new());
    row("began", began(a), began(b), String::new());
    let times: [Maybe; 3] = [
        ("took", |one| one.elapsed_ms, more.elapsed_ms),
        ("Claude worked", |one| one.working_ms, more.working_ms),
        ("waited for you", |one| one.waiting_ms, more.waiting_ms),
    ];
    for (what, of, more) in times {
        row(what, maybe(of(a), ms), maybe(of(b), ms), maybe(more, |more| signed(more, time)));
    }
    row("cost", cost(&a.cost), cost(&b.cost), cost_more(both));
    let more_rounds = maybe(more.rounds, |more| signed(more, count));
    row("rounds", maybe(a.rounds, number), maybe(b.rounds, number), more_rounds);
    for (what, of, more) in counts(more) {
        row(what, number(of(a)), number(of(b)), signed(more, count));
    }
    let mut doc = Doc::new();
    doc.table("", table).list(known(&[a, b]));
    doc
}

type Count = (&'static str, fn(&Summary) -> u64, i64);
type Maybe = (&'static str, fn(&Summary) -> Option<u64>, Option<i64>);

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

fn cost_more(both: &Comparison) -> String {
    match both.difference.cost_usd {
        Some(more) if more > 0.0 => format!("+{}", usd(more)),
        Some(more) => usd(more),
        None => UNKNOWN.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_called_by_as_much_as_it_takes() {
        let all = ["aaaabbbbcccc", "aaaabbbbdddd", "eeeeffffgggg", "ñ"].map(str::to_owned);
        let ids = Ids::new(all.iter().cloned().chain(all.first().cloned()));
        let said: Vec<String> = all.iter().map(|one| ids.short(one)).collect();
        assert_eq!(said, ["aaaabbbbc", "aaaabbbbd", "eeeeffff", "ñ"]);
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
    }
}
