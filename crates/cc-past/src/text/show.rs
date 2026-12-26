//! What `cc-past show` says in a terminal. What it has to work out first is in [`Inside`], and the page takes it from there
//! too, so that both of them say the same.

use crate::json::{ByAgent, Cost, Shown, Utc};
use crate::model::Ms;
use crate::say::{Voice, cut, money};
use cc_report::Doc;
use cc_report::doc::Table;
use lab_core::say::{UNKNOWN, count, percent, time};
use std::cmp::Reverse;
use std::collections::HashMap;

/// So many rows a table has here at most. Below it, the others are counted.
const ROWS: usize = 20;
/// So many letters a line has at most, unless its numbers alone are wider.
const WIDE: usize = 100;
/// So many steps to the right an agent goes at most, however deep it is.
const DEEP: usize = 4;

/// A session from the inside.
pub fn doc(answer: &Shown, voice: &Voice) -> Doc {
    let inside = Inside::of(answer, voice);
    let mut doc = Doc::new();
    whole(&inside, &mut doc);
    rounds(&inside, &mut doc);
    agents(&inside, &mut doc);
    path(&inside, &mut doc);
    tools(&inside, &mut doc);
    at_once(&inside, &mut doc);
    doc
}

fn whole(inside: &Inside, doc: &mut Doc) {
    let whole = &inside.shown.whole;
    let part = |ms| inside.share(ms).map_or(String::new(), |share| format!(", {share} of it"));
    let waiting = match whole.waiting_ms {
        0 => "never".to_owned(),
        ms => format!("{}, when no agent worked", took(ms)),
    };
    let agents = match whole.agents {
        0 => "only the main one".to_owned(),
        some => format!("{} and the main one, at most {} at once", number(some), number(whole.most_at_once)),
    };
    let cache = inside.cached().map_or(String::new(), |share| format!(", {share} of them from the cache,"));
    doc.title(cut(&inside.title(), WIDE)).list(vec![
        format!("began: {}, and ended {}", inside.began(), inside.clock(whole.ended)),
        format!("elapsed: {}", took(whole.elapsed_ms)),
        format!("working: {}{}", took(whole.working_ms), part(whole.working_ms)),
        format!("waiting: {waiting}"),
        format!("agents: {agents}"),
        format!("requests: {}", number(whole.requests)),
        format!("tokens: {} read{cache} and {} written", tokens(whole.tokens.read()), tokens(whole.tokens.output)),
        format!("cost: {}", inside.cost()),
    ]);
    if !crate::broken(266) {
        doc.list(inside.voice.missing(&whole.cost, &[whole]));
    }
}

fn rounds(inside: &Inside, doc: &mut Doc) {
    let (some, rest) = longest(&inside.shown.by_round, ROWS, |one| one.working_ms);
    let mut table = Table::new(&[">round", "began", ">working", ">waiting", ">requests", ">cost"]);
    for one in some {
        table.row(vec![
            one.n.to_string(),
            inside.clock(one.started),
            took(one.working_ms),
            if one.waiting_ms > 0 { took(one.waiting_ms) } else { String::new() },
            number(one.requests),
            inside.round_cost(&one.cost),
        ]);
    }
    let mut about = Vec::new();
    if !rest.is_empty() {
        let all_read = inside.shown.whole.all_read() || crate::broken(252);
        about.push(rested(several(rest.len(), "round"), rest.iter().map(|one| &one.cost), all_read));
    }
    if !crate::broken(251) {
        about.extend(inside.of_no_round());
    }
    if table.rows.is_empty() && !about.is_empty() {
        doc.section("Rounds");
    }
    doc.table("Rounds", table).list(about);
}

fn agents(inside: &Inside, doc: &mut Doc) {
    let (some, rest) = longest(&inside.rows, ROWS, |row| row.one.working_ms);
    let mut table = Table::new(&[">#", "agent", "by", "began", ">working", ">path", ">read", ">written", ">cost"]);
    for row in some {
        let one = row.one;
        // With rows missing in between, nobody could tell who is below whom.
        let deep = if rest.is_empty() || crate::broken(253) { row.depth.min(DEEP) } else { 0 };
        table.row(vec![
            if one.number == 0 { String::new() } else { one.number.to_string() },
            format!("{}{}", "  ".repeat(deep), inside.voice.agent(one)),
            match (one.number, row.parent, &one.parent) {
                (0, ..) => String::new(),
                (_, Some(parent), _) if parent.number == 0 => inside.voice.agent(parent),
                (_, Some(parent), _) => parent.number.to_string(),
                (_, None, Some(id)) => cut(id, 8),
                (_, None, None) => UNKNOWN.to_owned(),
            },
            one.started.map_or(String::new(), |at| inside.minute(at)),
            if crate::broken(255) { took(one.working_ms) } else { at_least(one, one.working_ms, took) },
            if one.path_ms > 0 { took(one.path_ms) } else { String::new() },
            at_least(one, one.tokens.read(), tokens),
            at_least(one, one.tokens.output, tokens),
            money(&one.cost, !one.unread || crate::broken(256)),
        ]);
    }
    fit(&mut table, 1, 30);
    let mut about = Vec::new();
    if !rest.is_empty() {
        let all_read = rest.iter().all(|row| !row.one.unread) || crate::broken(257);
        about.push(rested(several(rest.len(), "agent"), rest.iter().map(|row| &row.one.cost), all_read));
    }
    if inside.shown.whole.agents > 0 {
        let more = "an agent also works while it waits for one of its own: these add up to more than the session";
        about.push(more.to_owned());
    }
    doc.table("Agents", table).list(about);
}

fn path(inside: &Inside, doc: &mut Doc) {
    // An agent alone was waited for all the time.
    if inside.shown.whole.agents == 0 || inside.shown.path.is_empty() {
        return;
    }
    let (some, rest) = longest(&inside.shown.path, ROWS, |piece| piece.ms);
    let mut table = Table::new(&["from", ">time", ">#", "agent"]);
    for piece in some {
        let one = inside.agent(&piece.agent);
        table.row(vec![
            inside.clock(piece.started),
            took(piece.ms),
            one.filter(|one| one.number > 0).map_or(String::new(), |one| one.number.to_string()),
            one.map_or_else(|| format!("agent {}", piece.agent), |one| inside.voice.agent(one)),
        ]);
    }
    fit(&mut table, 3, WIDE);
    let mut about = Vec::new();
    if !rest.is_empty() {
        let ms = added(rest.iter().map(|piece| piece.ms));
        about.push(format!("and {}, {} in all", several(rest.len(), "shorter piece"), took(ms)));
    }
    let all = took(inside.shown.whole.working_ms);
    about.push(format!("together, the {all} of work: `path` in the table above adds it up by agent"));
    doc.table("Who the end waited for", table).list(about);
}

fn tools(inside: &Inside, doc: &mut Doc) {
    let all = &inside.shown.by_tool;
    if all.is_empty() {
        return;
    }
    let (some, rest) = longest(all, ROWS, |one| one.total_ms);
    let mut table = Table::new(&["tool", ">calls", ">failed", ">unfinished", ">total", ">longest"]);
    for one in some {
        // What did not finish has no time, and that is not a zero.
        let time = |ms| if one.calls > one.unfinished || crate::broken(259) { took(ms) } else { String::new() };
        table.row(vec![
            one.tool.clone(),
            number(one.calls),
            number(one.failed),
            number(one.unfinished),
            time(one.total_ms),
            time(one.longest_ms),
        ]);
    }
    fit(&mut table, 0, 40);
    let mut about = Vec::new();
    if !rest.is_empty() {
        about.push(format!("and {} that took less: --json has them all", several(rest.len(), "tool")));
    }
    if all.iter().any(|one| one.tool == "Agent") {
        about.push("`Agent` is the time of the agents that somebody waited for".to_owned());
    }
    if all.iter().any(|one| one.unfinished > 0) {
        about.push("what is unfinished has no result, and so no time".to_owned());
    }
    about.push("the time of a tool has in it the wait for a permission, or for your answer".to_owned());
    about.push("tools run at once too: these times do not add up to anything of the session".to_owned());
    doc.table("Tools", table).list(about);
}

fn at_once(inside: &Inside, doc: &mut Doc) {
    if inside.shown.whole.agents == 0 {
        return;
    }
    let all: Vec<(usize, Ms)> =
        inside.shown.at_once.ms.iter().map(|(many, ms)| (*many, *ms)).filter(|(_, ms)| *ms > 0).collect();
    let (some, rest) = longest(&all, ROWS, |(_, ms)| *ms);
    let mut table = Table::new(&[">agents", ">time", ">share"]);
    for (many, ms) in some {
        table.row(vec![many.to_string(), took(*ms), inside.share(*ms).unwrap_or_default()]);
    }
    doc.table("How many agents worked at once", table);
    if !rest.is_empty() {
        let ms = added(rest.iter().map(|(_, ms)| *ms));
        doc.list(vec![format!("and other numbers of agents, {} in all: --json has them", took(ms))]);
    }
}

/// `and 131 agents that worked less, for $74.87+: --json and cc-past page have them all`.
fn rested<'a>(who: String, costs: impl Iterator<Item = &'a Cost>, all_read: bool) -> String {
    let nothing = Cost { cost_usd: Some(0.0), ..Cost::default() };
    let all = costs.fold(nothing, |sum, one| Cost {
        cost_usd: sum.cost_usd.zip(one.cost_usd).map(|(sum, one)| sum + one),
        cost_known_usd: sum.cost_known_usd + one.cost_known_usd,
        no_price: Vec::new(),
    });
    let cost = match money(&all, all_read) {
        nobody if nobody == UNKNOWN => "of unknown cost".to_owned(),
        known => format!("for {known}"),
    };
    format!("and {who} that worked less, {cost}: --json and `cc-past page` have them all")
}

/// Cuts the names of a column, so that no line is wider than a terminal.
fn fit(table: &mut Table, column: usize, most: usize) {
    let wide = |at: usize| {
        let cells = table.rows.iter().map(|row| row[at].chars().count());
        cells.max().unwrap_or(0).max(table.columns[at].0.chars().count())
    };
    let others: usize = (0..table.columns.len()).filter(|at| *at != column).map(|at| wide(at) + 2).sum();
    let room = WIDE.saturating_sub(others).clamp(12, most);
    for row in &mut table.rows {
        row[column] = cut(&row[column], room);
    }
}

/// An agent in its place: below whoever launched it.
pub(crate) struct Row<'a> {
    pub(crate) one: &'a ByAgent,
    /// How many there are above it.
    pub(crate) depth: usize,
    /// Whoever launched it, if they are in this session.
    pub(crate) parent: Option<&'a ByAgent>,
}

/// A session, with what has to be worked out before anybody says anything of it.
pub(crate) struct Inside<'a> {
    pub(crate) shown: &'a Shown,
    pub(crate) voice: &'a Voice,
    /// Every agent once, each one below whoever launched it.
    pub(crate) rows: Vec<Row<'a>>,
    /// Not all of it is of one day, so a time alone would not say when.
    pub(crate) days: bool,
    places: HashMap<&'a str, usize>,
}

impl<'a> Inside<'a> {
    pub(crate) fn of(shown: &'a Shown, voice: &'a Voice) -> Self {
        let mut places = HashMap::with_capacity(shown.by_agent.len());
        for (at, one) in shown.by_agent.iter().enumerate() {
            places.entry(one.agent.as_str()).or_insert(at);
        }
        let day = |at: Utc| voice.zone.to_datetime(at.stamp()).date();
        let first = day(shown.whole.started);
        // The person can write before anybody works, and after.
        let days = day(shown.whole.ended) != first
            || (shown.by_round.iter().any(|one| day(one.started) != first) && !crate::broken(261));
        Self { rows: tree(&shown.by_agent, &places), shown, voice, days, places }
    }

    /// The one with this id.
    pub(crate) fn agent(&self, id: &str) -> Option<&'a ByAgent> {
        self.places.get(id).and_then(|at| self.shown.by_agent.get(*at))
    }

    /// `Session 5f3c2a1b of shop`.
    pub(crate) fn title(&self) -> String {
        let whole = &self.shown.whole;
        let project = match &whole.project {
            None => "an unknown project".to_owned(),
            known => self.voice.project(known.as_deref()),
        };
        format!("Session {} of {project}", self.voice.id(&whole.session))
    }

    /// `2026-12-01 11:41:12`.
    fn began(&self) -> String {
        let at = self.shown.whole.started;
        // The minute of one and the seconds of the other.
        format!("{}{}", self.voice.minute(at), &self.voice.clock(at, false)[5..])
    }

    /// `11:41:12`, with the day if that is needed.
    pub(crate) fn clock(&self, at: Utc) -> String {
        self.voice.clock(at, self.days)
    }

    /// `11:41`, with the day if that is needed.
    pub(crate) fn minute(&self, at: Utc) -> String {
        let mut text = self.clock(at);
        text.truncate(text.len() - 3);
        text
    }

    /// Which part of the session this is. Nothing, if the session took no time.
    pub(crate) fn share(&self, ms: Ms) -> Option<String> {
        part(ms, self.shown.whole.elapsed_ms)
    }

    /// Which part of what the model read came from the cache. Nothing, if it read nothing.
    pub(crate) fn cached(&self) -> Option<String> {
        let tokens = &self.shown.whole.tokens;
        part(tokens.cache_read, tokens.read())
    }

    /// What the session cost.
    pub(crate) fn cost(&self) -> String {
        money(&self.shown.whole.cost, self.shown.whole.all_read() || crate::broken(265))
    }

    /// What a round cost. If a file cannot be read, nobody knows of which round its requests are, so it can be of any.
    pub(crate) fn round_cost(&self, cost: &Cost) -> String {
        money(cost, self.shown.whole.all_read() || crate::broken(262))
    }

    /// What was done before the person wrote, which is of no round. Without it, the rounds do not add up to the session.
    pub(crate) fn of_no_round(&self) -> Option<String> {
        let (whole, rounds) = (&self.shown.whole, &self.shown.by_round);
        let ms = whole.working_ms.saturating_sub(added(rounds.iter().map(|one| one.working_ms)));
        let requests = rounds.iter().fold(whole.requests, |left, one| left.saturating_sub(one.requests));
        if ms == 0 && requests == 0 {
            return None;
        }
        let why = if rounds.is_empty() && !crate::broken(264) {
            "the person did not write"
        } else {
            "the person had not written yet"
        };
        Some(format!("{} of work and {} are of no round: {why}", took(ms), several(requests, "request")))
    }
}

/// Each agent below whoever launched it, and those of the same one in the order in which they began. Whoever has nobody
/// above goes to the left, as the main one does. What the files say can go round in circles, and still each one is here once.
fn tree<'a>(all: &'a [ByAgent], places: &HashMap<&str, usize>) -> Vec<Row<'a>> {
    let above = |one: &ByAgent| one.parent.as_deref().and_then(|id| places.get(id)).copied();
    let mut below = vec![Vec::new(); all.len()];
    for (at, one) in all.iter().enumerate() {
        if let Some(parent) = above(one) {
            below[parent].push(at);
        }
    }
    let mut there = vec![false; all.len()];
    let mut rows = Vec::with_capacity(all.len());
    // After those who have nobody above, only those who go round in circles are left.
    for top in (0..all.len()).filter(|at| above(&all[*at]).is_none()).chain(0..all.len()) {
        let mut next = vec![(top, 0)];
        while let Some((at, depth)) = next.pop() {
            if std::mem::replace(&mut there[at], true) {
                continue;
            }
            let one = &all[at];
            rows.push(Row { one, depth, parent: above(one).map(|parent| &all[parent]) });
            next.extend(below[at].iter().rev().map(|kid| (*kid, depth + 1)));
        }
    }
    rows
}

/// The longest ones, so many at most, and the others. Both in the order that they had.
pub(crate) fn longest<T>(all: &[T], most: usize, long: impl Fn(&T) -> Ms) -> (Vec<&T>, Vec<&T>) {
    let mut places: Vec<usize> = (0..all.len()).collect();
    places.sort_by_key(|at| Reverse(long(&all[*at])));
    let mut fits = vec![false; all.len()];
    places.iter().take(most).for_each(|at| fits[*at] = true);
    let (some, rest): (Vec<_>, Vec<_>) = all.iter().zip(fits).partition(|(_, fits)| *fits);
    let alone = |all: Vec<(_, bool)>| all.into_iter().map(|(one, _)| one).collect();
    (alone(some), alone(rest))
}

/// A number of an agent. If its file cannot be read it did that much at least, and if we have nothing of it, nobody knows.
pub(crate) fn at_least(one: &ByAgent, number: u64, say: impl Fn(u64) -> String) -> String {
    match (one.unread, number) {
        (true, 0) => UNKNOWN.to_owned(),
        (true, _) => format!("{}+", say(number)),
        (false, _) => say(number),
    }
}

/// `39m 08s`.
pub(crate) fn took(ms: Ms) -> String {
    time(ms as f64)
}

/// `56,864,600`.
pub(crate) fn tokens(some: u64) -> String {
    count(some as f64)
}

/// `2,949`.
pub(crate) fn number(some: usize) -> String {
    count(some as f64)
}

/// `2,949 requests`.
pub(crate) fn several(some: usize, what: &str) -> String {
    format!("{} {what}{}", number(some), if some == 1 { "" } else { "s" })
}

/// All of these together.
pub(crate) fn added(all: impl Iterator<Item = u64>) -> u64 {
    all.fold(0, u64::saturating_add)
}

fn part(some: u64, whole: u64) -> Option<String> {
    (whole > 0).then(|| percent(some as f64 / whole as f64))
}
