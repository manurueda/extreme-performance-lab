//! What `cc-past show` says in a terminal. What it has to work out first is in [`Inside`], and the page takes it from there
//! too, so that both of them say the same.

use crate::json::{ByAgent, ByRound, Cost, Shown, Utc};
use crate::model::{Ms, Which};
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
    let part = inside.share_of_all(whole.working_ms).map_or(String::new(), |share| format!(", {share} of it"));
    let waiting = match inside.waiting() {
        Long::Took(ms) => format!("{ms}, when {}", inside.nobody_worked()),
        other => other.or("never"),
    };
    let agents = match (inside.alone(), whole.agents) {
        (true, _) => "only the main one".to_owned(),
        (false, 0) => UNKNOWN.to_owned(),
        (false, _) => format!("{} and the main one, {}", inside.agents(), inside.most_at_once()),
    };
    let cache = inside.cached().map_or(String::new(), |share| format!(", {share} of them from the cache,"));
    doc.title(cut(&inside.title(), WIDE)).list(vec![
        format!("began: {}, and ended {}", inside.began(), inside.ended()),
        format!("elapsed: {}", inside.elapsed()),
        format!("working: {}{part}", inside.working()),
        format!("waiting: {waiting}"),
        format!("agents: {agents}"),
        format!("requests: {}", inside.requests()),
        format!("tokens: {} read{cache} and {} written", inside.read(), inside.written()),
        format!("cost: {}", inside.cost()),
    ]);
    doc.list(inside.missing());
}

fn rounds(inside: &Inside, doc: &mut Doc) {
    let (some, rest) = longest(&inside.shown.by_round, ROWS, |one| one.working_ms);
    let mut table = Table::new(&[">round", "began", ">working", ">waiting", ">requests", ">cost"]);
    for one in some {
        table.row(vec![
            one.n.to_string(),
            inside.clock(one.started),
            inside.grows(one.working_ms, took),
            inside.round_waiting(one).or(""),
            inside.grows(one.requests as u64, tokens),
            inside.round_cost(&one.cost),
        ]);
    }
    let mut about = Vec::new();
    if !rest.is_empty() {
        about.push(rested(several(rest.len(), "round"), rest.iter().map(|one| &one.cost), inside.all_read));
    }
    about.extend(inside.of_rounds());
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
        let deep = if rest.is_empty() { row.depth.min(DEEP) } else { 0 };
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
            match one.started {
                Some(at) => inside.minute(at),
                None if one.unread => UNKNOWN.to_owned(),
                None => String::new(),
            },
            at_least(one.unread, one.working_ms, took),
            inside.path(row).or(""),
            at_least(one.unread, one.tokens.read(), tokens),
            at_least(one.unread, one.tokens.output, tokens),
            money(&one.cost, !one.unread),
        ]);
    }
    fit(&mut table, 1, 30);
    let mut about = Vec::new();
    if !rest.is_empty() {
        let all_read = rest.iter().all(|row| !row.one.unread);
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
    if inside.alone() || inside.shown.path.is_empty() {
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
    let all = inside.working();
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
        let time = |ms| if one.calls > one.unfinished { took(ms) } else { String::new() };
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
    about.extend(inside.only_read());
    doc.table("Tools", table).list(about);
}

fn at_once(inside: &Inside, doc: &mut Doc) {
    if inside.alone() {
        return;
    }
    let all: Vec<(usize, Ms)> =
        inside.shown.at_once.ms.iter().map(|(many, ms)| (*many, *ms)).filter(|(_, ms)| *ms > 0).collect();
    let (some, rest) = longest(&all, ROWS, |(_, ms)| *ms);
    let mut table = Table::new(&[">agents", ">time", ">share"]);
    for (many, ms) in some {
        table.row(vec![many.to_string(), took(*ms), inside.share(*ms).unwrap_or_default()]);
    }
    let mut about = Vec::new();
    if !rest.is_empty() {
        let ms = added(rest.iter().map(|(_, ms)| *ms));
        about.push(format!("and other numbers of agents, {} in all: --json has them", took(ms)));
    }
    if !table.rows.is_empty() {
        about.extend(inside.only_read());
    }
    doc.table("How many agents worked at once", table).list(about);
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

/// How long something was, as far as anybody knows.
pub(crate) enum Long {
    /// It never was.
    Never,
    /// Nobody knows whether it was.
    Unknown,
    /// This long, or at least.
    Took(String),
}

impl Long {
    /// In a cell of a table, where this is what goes if it never was.
    pub(crate) fn or(self, never: &str) -> String {
        match self {
            Self::Never => never.to_owned(),
            Self::Unknown => UNKNOWN.to_owned(),
            Self::Took(ms) => ms,
        }
    }
}

/// An agent in its place: below whoever launched it.
pub(crate) struct Row<'a> {
    pub(crate) one: &'a ByAgent,
    /// How many there are above it.
    pub(crate) depth: usize,
    /// Whoever launched it, if they are in this session.
    pub(crate) parent: Option<&'a ByAgent>,
    /// All those above it were read. If not, the end may have waited for it, and nobody knows.
    known: bool,
}

/// A session, with what has to be worked out before anybody says anything of it.
///
/// If a file cannot be read, or not to its end, nobody says what it would have said: what it could make larger has a `+`,
/// and what we have nothing of is `unknown`. That is decided here for the terminal and for the page, and nowhere else.
pub(crate) struct Inside<'a> {
    pub(crate) shown: &'a Shown,
    pub(crate) voice: &'a Voice,
    /// Every agent once, each one below whoever launched it.
    pub(crate) rows: Vec<Row<'a>>,
    /// Not all of it is of one day, so a time alone would not say when.
    pub(crate) days: bool,
    /// All that may have work in it was read.
    pub(crate) all_read: bool,
    /// The main file was, that has what the person wrote and when the session ended.
    main_read: bool,
    /// Every folder with agents was, so there are no more agents than these.
    agents_read: bool,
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
        let days = day(shown.whole.ended) != first || shown.by_round.iter().any(|one| day(one.started) != first);
        let read = |what: &Which| shown.whole.unread.iter().all(|file| file.what != *what);
        let (main_read, agents_read) = (read(&Which::Main), read(&Which::Agents));
        // Somebody launched one who is not here, and can be in a folder that nobody could read.
        let known = |top: &ByAgent| main_read && (agents_read || top.parent.is_none());
        let rows = tree(&shown.by_agent, &places, known);
        Self { shown, voice, rows, days, all_read: shown.whole.all_read(), main_read, agents_read, places }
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

    /// `11:44:10`, with the day if that is needed, and with the year if it is another one.
    fn ended(&self) -> String {
        let (whole, year) = (&self.shown.whole, |at| self.voice.minute(at)[..5].to_owned());
        let last = year(whole.ended);
        format!("{}{}", if last == year(whole.started) { "" } else { &last }, self.clock(whole.ended))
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

    /// Which part of the session this is, of what we know of it. Nothing, if it took no time.
    fn share(&self, ms: Ms) -> Option<String> {
        part(ms, self.shown.whole.elapsed_ms)
    }

    /// The same of all of the session, so nobody knows it if a file is missing.
    pub(crate) fn share_of_all(&self, ms: Ms) -> Option<String> {
        self.share(ms).filter(|_| self.all_read)
    }

    /// A number of the session, that what nobody could read would make larger.
    pub(crate) fn grows(&self, some: u64, say: impl Fn(u64) -> String) -> String {
        at_least(!self.all_read, some, say)
    }

    /// From the beginning to the end.
    pub(crate) fn elapsed(&self) -> String {
        at_least(!self.main_read, self.shown.whole.elapsed_ms, took)
    }

    /// While somebody worked.
    pub(crate) fn working(&self) -> String {
        self.grows(self.shown.whole.working_ms, took)
    }

    /// While nobody did, and that is [`Self::nobody_worked`].
    pub(crate) fn waiting(&self) -> Long {
        if !self.main_read && self.shown.whole.rounds == 0 {
            return Long::Unknown;
        }
        self.waited(self.shown.whole.waiting_ms, true)
    }

    /// The same in a round.
    pub(crate) fn round_waiting(&self, one: &ByRound) -> Long {
        self.waited(one.waiting_ms, self.shown.by_round.last().is_some_and(|last| last.n == one.n))
    }

    /// What comes after the last thing that we know of the main one can be more of the wait.
    fn waited(&self, ms: Ms, last: bool) -> Long {
        match ms {
            0 if last && !self.main_read => Long::Unknown,
            0 => Long::Never,
            _ => Long::Took(took(ms)),
        }
    }

    /// What a wait is.
    pub(crate) fn nobody_worked(&self) -> &'static str {
        if self.all_read { "no agent worked" } else { "no agent that can be read worked" }
    }

    /// How many agents there are besides the main one.
    pub(crate) fn agents(&self) -> String {
        at_least(!self.agents_read, self.shown.whole.agents as u64, tokens)
    }

    /// There is nobody but the main one, and nobody can think that there is.
    pub(crate) fn alone(&self) -> bool {
        self.agents_read && self.shown.whole.agents == 0
    }

    /// `at most 3 at once`, or at least if there may be more of them, or if they may have worked more.
    pub(crate) fn most_at_once(&self) -> String {
        let least = if self.all_read { "at most" } else { "at least" };
        format!("{least} {} at once", number(self.shown.whole.most_at_once))
    }

    /// How many messages of the person there are.
    pub(crate) fn rounds(&self) -> String {
        at_least(!self.main_read, self.shown.whole.rounds as u64, tokens)
    }

    /// There is one, and there cannot be more.
    pub(crate) fn one_round(&self) -> bool {
        self.main_read && self.shown.whole.rounds == 1
    }

    /// How many requests there were.
    pub(crate) fn requests(&self) -> String {
        self.grows(self.shown.whole.requests as u64, tokens)
    }

    /// How many tokens the model read.
    pub(crate) fn read(&self) -> String {
        self.grows(self.shown.whole.tokens.read(), tokens)
    }

    /// How many it wrote.
    pub(crate) fn written(&self) -> String {
        self.grows(self.shown.whole.tokens.output, tokens)
    }

    /// How long the end waited for an agent.
    pub(crate) fn path(&self, row: &Row) -> Long {
        let one = row.one;
        match one.path_ms {
            0 if one.unread || (!row.known && one.stretches > 0) => Long::Unknown,
            0 => Long::Never,
            ms => Long::Took(at_least(one.unread, ms, took)),
        }
    }

    /// What goes below a table that has nothing of the files that nobody could read.
    fn only_read(&self) -> Option<String> {
        (!self.all_read).then(|| "this is only of the files that can be read".to_owned())
    }

    /// Why a number has a `+` or is unknown, and what is not counted.
    pub(crate) fn missing(&self) -> Vec<String> {
        let whole = &self.shown.whole;
        let mut lines = self.voice.missing(&whole.cost, &[whole]);
        // That line is there if the cost has a `+`. Without any price only the other numbers have one.
        if !self.all_read && whole.cost.cost_known_usd <= 0.0 {
            lines.insert(0, "+: at least that much".to_owned());
        }
        lines
    }

    /// Which part of what the model read came from the cache. Nothing, if it read nothing.
    pub(crate) fn cached(&self) -> Option<String> {
        let tokens = &self.shown.whole.tokens;
        part(tokens.cache_read, tokens.read())
    }

    /// What the session cost.
    pub(crate) fn cost(&self) -> String {
        money(&self.shown.whole.cost, self.all_read)
    }

    /// What a round cost. If a file cannot be read, nobody knows of which round its requests are, so it can be of any.
    pub(crate) fn round_cost(&self, cost: &Cost) -> String {
        money(cost, self.all_read)
    }

    /// What to know of the rounds, besides what each one has.
    pub(crate) fn of_rounds(&self) -> Vec<String> {
        let rounds = &self.shown.by_round;
        let last = "the main file cannot be read to its end, so the last round may be several".to_owned();
        let waits = format!("waiting is when {}", self.nobody_worked());
        self.of_no_round()
            .into_iter()
            .chain((!self.main_read && !rounds.is_empty()).then_some(last))
            .chain((!self.all_read && rounds.iter().any(|one| one.waiting_ms > 0)).then_some(waits))
            .collect()
    }

    /// What was done before the person wrote, which is of no round. Without it, the rounds do not add up to the session.
    fn of_no_round(&self) -> Option<String> {
        let (whole, rounds) = (&self.shown.whole, &self.shown.by_round);
        let ms = whole.working_ms.saturating_sub(added(rounds.iter().map(|one| one.working_ms)));
        let requests = rounds.iter().fold(whole.requests, |left, one| left.saturating_sub(one.requests));
        if ms == 0 && requests == 0 {
            return None;
        }
        let why = match (rounds.is_empty(), self.main_read) {
            (true, false) => "unknown rounds: the main file cannot be read",
            (true, true) => "no round: the person did not write",
            (false, _) => "no round: the person had not written yet",
        };
        let more = if self.all_read { "" } else { "+" };
        let many = if requests == 1 && self.all_read { "" } else { "s" };
        Some(format!("{}{more} of work and {}{more} request{many} are of {why}", took(ms), number(requests)))
    }
}

/// Each agent below whoever launched it, and those of the same one in the order in which they began. Whoever has nobody
/// above goes to the left, as the main one does. What the files say can go round in circles, and still each one is here once.
/// `known` says it of those who have nobody above: [`Row::known`].
fn tree<'a>(all: &'a [ByAgent], places: &HashMap<&str, usize>, known: impl Fn(&ByAgent) -> bool) -> Vec<Row<'a>> {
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
        let mut next = vec![(top, 0, known(&all[top]))];
        while let Some((at, depth, known)) = next.pop() {
            if std::mem::replace(&mut there[at], true) {
                continue;
            }
            let one = &all[at];
            rows.push(Row { one, depth, parent: above(one).map(|parent| &all[parent]), known });
            next.extend(below[at].iter().rev().map(|kid| (*kid, depth + 1, known && !one.unread)));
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

/// A number of somebody whose file cannot be read: it did that much at least, and if we have nothing of it, nobody knows.
pub(crate) fn at_least(unread: bool, number: u64, say: impl Fn(u64) -> String) -> String {
    match (unread, number) {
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
