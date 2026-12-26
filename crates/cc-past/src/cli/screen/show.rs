//! `cc-past show` in a terminal: the numbers of a session, and then five tables.

use super::{Here, LEAST, WIDE, cut, fit, lines, middle, rest, together};
use crate::answer::{Round, Shown, ToolRow};
use crate::facts::Moment;
use crate::tell::{self, MOST, Member, count, share, time, tokens_in};
use cc_report::doc::{Doc, Table};
use lab_core::say::{UNKNOWN, usd};
use std::cmp::Reverse;

/// How much of the name of the project there is room for.
const PROJECT: usize = 28;
/// How far to the right an agent can be. Whoever is deeper is there too.
const DEEPEST: usize = 4;

/// One session from the inside.
pub fn show(shown: &Shown, here: &Here<'_>) -> Doc {
    let family = tell::family(shown);
    let clock = Clock::of(shown, here);
    let mut doc = Doc::new();
    doc.title(format!("Session {}", shown.row.session));
    lines(&mut doc, vec![clock.header(shown)]);
    lines(&mut doc, numbers(shown, here));
    rounds(&mut doc, &shown.by_round, &clock);
    agents(&mut doc, &family, &clock);
    tools(&mut doc, &shown.by_tool);
    at_once(&mut doc, shown);
    waited(&mut doc, &family, shown.row.numbers.working_ms);

    let mut below = Vec::new();
    if !shown.path.is_empty() {
        below.push("Each moment of the work is of the one agent that the rest was waiting for.".to_owned());
        below.push("To end sooner, begin at the top.".to_owned());
    }
    if [shown.by_round.len(), family.len(), shown.by_tool.len()].into_iter().any(|many| many > MOST) {
        below.push(format!("Each list has {MOST} rows at most here. With --json it is whole."));
    }
    lines(&mut doc, below);
    doc
}

/// How the times of a session are said.
struct Clock<'a> {
    here: &'a Here<'a>,
    format: &'static str,
}

impl<'a> Clock<'a> {
    /// The hour is enough if everything was on the same day.
    fn of(shown: &Shown, here: &'a Here<'a>) -> Self {
        let mut days = moments(shown).map(|moment| moment.day(here.zone));
        let first = days.next();
        let format = if days.all(|day| Some(day) == first) { "%H:%M:%S" } else { "%b %d %H:%M" };
        Self { here, format }
    }

    fn say(&self, moment: Option<Moment>) -> String {
        moment.map_or_else(|| UNKNOWN.to_owned(), |moment| self.here.when(moment, self.format))
    }

    /// Which project, and from when until when.
    fn header(&self, shown: &Shown) -> String {
        let row = &shown.row;
        let when = match row.started.zip(row.ended) {
            Some((started, ended)) => {
                let same = started.day(self.here.zone) == ended.day(self.here.zone);
                let started = self.here.when(started, "%a %b %d %Y, %H:%M:%S");
                let ended = self.here.when(ended, if same { "%H:%M:%S" } else { "%b %d, %H:%M:%S" });
                let clock = tell::clock(self.here.zone, moments(shown)).unwrap_or_default();
                format!("{started} to {ended}, {clock}")
            }
            None => "and nobody knows when".to_owned(),
        };
        let room = WIDE.saturating_sub(when.chars().count() + 2).clamp(8, PROJECT);
        format!("{}, {when}", cut(row.project.as_deref().unwrap_or("unknown project"), room))
    }
}

/// Every moment that is on the screen.
fn moments(shown: &Shown) -> impl Iterator<Item = Moment> {
    let ends = [shown.row.started, shown.row.ended].into_iter().flatten();
    let rounds = shown.by_round.iter().map(|round| round.started);
    ends.chain(rounds).chain(shown.by_agent.iter().flat_map(|agent| [agent.started, agent.ended]).flatten())
}

/// The numbers of the whole session, each one with what it is.
fn numbers(shown: &Shown, here: &Here<'_>) -> Vec<String> {
    let (all, cost) = (&shown.row.numbers, &shown.row.cost);
    let part = |ms| share(ms, all.elapsed_ms);
    let why = match cost.cost_usd {
        Some(_) => String::new(),
        None if !here.priced => "nobody knows: there are no prices".to_owned(),
        None => {
            let known = cost.cost_known_usd;
            let more = if known > 0.0 { format!("more than {}: ", usd(known)) } else { String::new() };
            format!("{more}no price for {}", cost.no_price.join(", "))
        }
    };
    let cached = share(all.tokens.cache_read, tokens_in(all.tokens));
    let mut facts = vec![
        ("took", time(all.elapsed_ms), "from the first message to the last answer".to_owned()),
        ("worked", time(all.working_ms), format!("{}: at least one agent was at work", part(all.working_ms))),
        (
            "waited",
            time(all.waiting_ms),
            format!("{}: none was, nearly always because it was your turn", part(all.waiting_ms)),
        ),
        ("cost", cost.cost_usd.map_or_else(|| UNKNOWN.to_owned(), usd), why),
        ("agents", count(all.agents), format!("and the main one; at most {} at once", shown.at_once.most)),
        ("requests", count(all.requests), "to the model".to_owned()),
        ("tokens in", count(tokens_in(all.tokens)), format!("{cached} of them read from the cache")),
        ("tokens out", count(all.tokens.output), String::new()),
    ];
    // Whoever keeps only the answer has to see it here too.
    let missing = [
        ("not read", all.unread_files, "files of this session: what they had is missing"),
        ("broken", all.broken_lines, "lines, that are not counted"),
        ("no time", all.untimed_requests, "requests: they are in the cost and not in the time"),
    ];
    let missing = missing.into_iter().filter(|&(_, many, _)| many != 0);
    facts.extend(missing.map(|(name, many, what)| (name, count(many), what.to_owned())));

    let wide = facts.iter().map(|(_, number, _)| number.chars().count()).max().unwrap_or(0);
    let room = WIDE.saturating_sub(10 + 2 + wide + 2);
    facts.iter().map(|(name, number, what)| format!("{name:<10}  {number:>wide$}  {}", cut(what, room))).collect()
}

fn rounds(doc: &mut Doc, rounds: &[Round], clock: &Clock<'_>) {
    let mut table = Table::new(&[">round", ">started", ">took", ">worked", ">requests", ">cost"]);
    let worked: Vec<i64> = rounds.iter().map(|round| round.working_ms).collect();
    let mut left = Vec::new();
    for (round, longest) in rounds.iter().zip(tell::largest(&worked)) {
        if !longest {
            left.push(round);
            continue;
        }
        table.row(vec![
            round.n.to_string(),
            clock.say(Some(round.started)),
            time(round.ended.0 - round.started.0),
            time(round.working_ms),
            count(round.requests),
            tell::cost(&round.cost),
        ]);
    }
    let mut name = "Rounds: from one message of yours to the next".to_owned();
    if !left.is_empty() {
        name.push_str(&format!(". The {MOST} that worked longest"));
        table.row(vec![
            rest(left.len()),
            String::new(),
            String::new(),
            time(left.iter().map(|round| round.working_ms).sum()),
            count(left.iter().map(|round| round.requests).sum()),
            together(left.iter().map(|round| &round.cost)),
        ]);
    }
    doc.table(&name, table);
}

fn agents(doc: &mut Doc, family: &[Member<'_>], clock: &Clock<'_>) {
    let (first, left): (Vec<_>, Vec<_>) = family.iter().partition(|one| one.first);
    let row = |one: &&Member<'_>| {
        vec![
            format!("{}{}", "  ".repeat(one.deep.min(DEEPEST)), one.agent.called()),
            clock.say(one.agent.started),
            clock.say(one.agent.ended),
            time(one.agent.working_ms),
            count(one.agent.tokens.total()),
            tell::cost(&one.agent.cost),
        ]
    };
    let mut rows: Vec<_> = first.iter().map(row).collect();
    let mut name = "Agents: each one below the one that launched it".to_owned();
    if !left.is_empty() {
        name.push_str(&format!(". The {} that matter most", first.len()));
        // They worked at the same time, so nobody adds that up.
        let tokens = left.iter().map(|one| one.agent.tokens.total()).sum();
        let cost = together(left.iter().map(|one| &one.agent.cost));
        rows.push(vec![rest(left.len()), String::new(), String::new(), String::new(), count(tokens), cost]);
    }
    doc.table(&name, fit(&["agent", ">first", ">last", ">worked", ">tokens", ">cost"], rows, 0, LEAST, cut));
}

fn tools(doc: &mut Doc, tools: &[ToolRow]) {
    let (first, left) = tools.split_at(tools.len().min(MOST));
    let row = |tool: &ToolRow| {
        vec![
            tool.tool.clone(),
            count(tool.calls),
            count(tool.failed),
            count(tool.unfinished),
            time(tool.longest_ms),
            time(tool.total_ms),
            time(tool.busy_ms),
        ]
    };
    let mut rows: Vec<_> = first.iter().map(row).collect();
    if !left.is_empty() {
        let sum = |number: fn(&ToolRow) -> i64| left.iter().map(number).sum();
        rows.push(vec![
            rest(left.len()),
            count(sum(|tool| tool.calls)),
            count(sum(|tool| tool.failed)),
            count(sum(|tool| tool.unfinished)),
            String::new(),
            time(sum(|tool| tool.total_ms)),
            // Two tools can be at work at the same time.
            String::new(),
        ]);
    }
    let names = ["tool", ">calls", ">failed", ">no end", ">longest", ">added up", ">by the clock"];
    let name = "Tools: the time of each call added up, and the time by the clock";
    doc.table(name, fit(&names, rows, 0, LEAST, middle));
}

fn at_once(doc: &mut Doc, shown: &Shown) {
    let elapsed = shown.row.numbers.elapsed_ms;
    if elapsed == 0 {
        return;
    }
    let mut table = Table::new(&[">agents", ">time", ">of the session"]);
    for (low, high) in bands(shown.at_once.most) {
        let ms: i64 = shown.at_once.ms.range(low..=high).map(|(_, ms)| ms).sum();
        if ms > 0 || low == 0 {
            let agents = if low == high { low.to_string() } else { format!("{low} to {high}") };
            table.row(vec![agents, time(ms), share(ms, elapsed)]);
        }
    }
    doc.table("How many agents worked at once, the main one too", table);
}

/// Each number of agents if there are few of them. If not 0, 1, 2, and then each time twice as many.
fn bands(most: usize) -> Vec<(usize, usize)> {
    let alone = if most < 10 { most } else { 2 };
    let mut bands: Vec<_> = (0..=alone).map(|many| (many, many)).collect();
    let mut last = alone;
    while last < most {
        let next = (last * 2).min(most);
        bands.push((last + 1, next));
        last = next;
    }
    bands
}

fn waited(doc: &mut Doc, family: &[Member<'_>], working_ms: i64) {
    let mut all: Vec<_> = family.iter().filter(|one| one.waited_ms > 0).collect();
    all.sort_by_key(|one| (Reverse(one.waited_ms), &one.agent.agent));
    let row = |name: String, some: &[&Member<'_>]| {
        let ms = some.iter().map(|one| one.waited_ms).sum();
        vec![name, time(ms), share(ms, working_ms), count(some.iter().map(|one| one.pieces).sum())]
    };
    let (first, left) = all.split_at(all.len().min(MOST));
    let mut rows: Vec<_> =
        first.iter().map(|one| row(one.agent.called().to_owned(), std::slice::from_ref(one))).collect();
    if !left.is_empty() {
        rows.push(row(rest(left.len()), left));
    }
    doc.table("Who the end was waiting for", fit(&["agent", ">time", ">of the work", ">pieces"], rows, 0, LEAST, cut));
}

#[cfg(test)]
mod tests {
    use super::super::tests::written;
    use super::*;
    use crate::answer::{AgentRow, AtOnce, Cost, Numbers, Row, Step};
    use crate::example::{self, DAY, NEXT, at, resumed_row};
    use crate::facts::{MAIN, Span};
    use jiff::tz::TimeZone;
    use std::collections::BTreeMap;

    const HERE: Here<'_> = Here { zone: &TimeZone::UTC, short: 8, priced: true };

    fn known(usd: f64) -> Cost {
        Cost { cost_usd: Some(usd), cost_known_usd: usd, no_price: Vec::new() }
    }

    fn tool(tool: &str, [calls, failed, unfinished]: [i64; 3], [total_ms, longest_ms, busy_ms]: [i64; 3]) -> ToolRow {
        ToolRow { tool: tool.to_owned(), calls, failed, unfinished, total_ms, longest_ms, busy_ms }
    }

    /// What `show` says of `example::resumed()`, worked out by hand.
    fn resumed() -> Shown {
        let unknown = Cost { cost_usd: None, cost_known_usd: 0.0, no_price: vec![NEXT.to_owned()] };
        let round = |n, from, to, working_ms, requests, cost| Round {
            n,
            started: at(from),
            ended: at(to),
            working_ms,
            requests,
            cost,
        };
        let work = [(0, 45_000), (100_000, 106_000), (131_000, 135_000), (DAY, DAY + 5_000)];
        let row = resumed_row();
        let main = AgentRow {
            ended: row.ended,
            spans: work.iter().map(|&(from, to)| Span::new(at(from), at(to))).collect(),
            working_ms: 60_000,
            requests: 7,
            tokens: row.numbers.tokens,
            cost: row.cost.clone(),
            ..example::shown().by_agent.remove(0)
        };
        Shown {
            row,
            by_round: vec![
                round(1, 0, 100_000, 45_000, 3, known(0.048728)),
                round(2, 100_000, 140_000, 10_000, 3, known(0.03562)),
                round(3, 140_000, DAY, 0, 0, known(0.0)),
                round(4, DAY, DAY + 5_000, 5_000, 1, unknown),
            ],
            by_agent: vec![main],
            by_tool: vec![
                tool("Agent", [3, 0, 0], [40_100, 30_000, 30_100]),
                tool("Bash", [1, 1, 0], [3_000, 3_000, 3_000]),
            ],
            at_once: AtOnce { most: 1, ms: BTreeMap::from([(0, 86_345_000), (1, 60_000)]) },
            path: work.iter().map(|&(from, to)| step(MAIN, from, to - from)).collect(),
        }
    }

    fn step(agent: &str, from: i64, ms: i64) -> Step {
        Step { agent: agent.to_owned(), started: at(from), ms }
    }

    #[test]
    fn a_session_of_two_days_is_nearly_all_waiting() {
        assert_eq!(written(&show(&resumed(), &HERE)), RESUMED);
    }

    #[test]
    fn a_session_with_no_work_has_no_tables() {
        let numbers = Numbers { untimed_requests: 3, unread_files: 1, ..Numbers::default() };
        let row = Row { project: None, started: None, ended: None, numbers, ..example::shown().row };
        let main = AgentRow { started: None, ended: None, spans: Vec::new(), ..example::shown().by_agent.remove(0) };
        let nothing = Shown {
            row,
            by_round: Vec::new(),
            by_agent: vec![main],
            by_tool: Vec::new(),
            at_once: AtOnce { most: 0, ms: BTreeMap::from([(0, 0)]) },
            path: Vec::new(),
        };
        let screen = written(&show(&nothing, &HERE));
        assert!(screen.contains("\nunknown project, and nobody knows when\n"), "{screen}");
        assert!(screen.contains("\nworked            0  0%: at least"), "{screen}");
        assert!(
            screen.contains("\nnot read          1  files of this session: what they had is missing\n"),
            "{screen}"
        );
        assert!(screen.contains("\nno time           3  requests: they are in the cost and not in the time\n"));
        for name in ["Rounds", "Tools", "How many", "Who the end", "Each moment", "broken"] {
            assert!(!screen.contains(name), "{name} is in {screen}");
        }
    }

    #[test]
    fn what_a_session_cost_says_why_nobody_knows_it() {
        let cost = |known, models: usize, priced| {
            let no_price = (0..models).map(|at| format!("claude-of-another-day-{at}")).collect();
            let cost = Cost { cost_usd: None, cost_known_usd: known, no_price };
            let shown = Shown { row: Row { cost, ..example::shown().row }, ..example::shown() };
            let screen = written(&show(&shown, &Here { priced, ..HERE }));
            screen.lines().find(|line| line.starts_with("cost ")).unwrap().to_owned()
        };
        assert_eq!(cost(0.0, 1, false), "cost        unknown  nobody knows: there are no prices");
        assert_eq!(cost(0.0, 1, true), "cost        unknown  no price for claude-of-another-day-0");
        let many = cost(0.5, 9, true);
        assert!(
            many.starts_with("cost        unknown  more than $0.5000: no price for claude-of-") && many.ends_with('…')
        );
    }

    /// 320 rounds, 150 agents, 25 tools and names that are too long.
    fn large() -> Shown {
        let small = example::shown();
        let (round, agent) = (&small.by_round[0], &small.by_agent[1]);
        let mut by_agent = vec![small.by_agent[0].clone()];
        by_agent.extend((1..=150).map(|n| AgentRow {
            agent: format!("a{n:03}"),
            name: (n % 41 != 0).then(|| "Rename every place where the price of a product is rounded".to_owned()),
            parent: Some(if n % 10 == 1 { "main".to_owned() } else { format!("a{:03}", n - 1) }),
            tokens: small.row.numbers.tokens,
            cost: known(1.0),
            ..agent.clone()
        }));
        let mut path = vec![step(MAIN, 0, 10_000)];
        path.extend((1..=81).map(|n| step(&format!("a{n:03}"), 10_000 + n * 1_000, 1_000)));
        let mut by_tool = vec![
            tool("Bash", [1_911, 88, 2], [15_600_000, 600_000, 9_300_000]),
            tool("mcp__design-of-the-shop__find_the_components_of_a_page", [214, 3, 0], [1_260_000, 31_000, 1_110_000]),
        ];
        by_tool.extend((0..23).map(|n| tool(&format!("Tool{n}"), [10, 1, 0], [2_000, 1_000, 1_000])));
        Shown {
            row: Row {
                project: Some("the-shop-of-the-company-with-a-very-long-name".to_owned()),
                numbers: Numbers { working_ms: 91_000, agents: 150, ..small.row.numbers },
                ..small.row.clone()
            },
            by_round: (1..=320)
                .map(|n| Round {
                    n,
                    working_ms: if n % 16 == 0 { 9_000 } else { 1_000 },
                    cost: known(0.5),
                    ..round.clone()
                })
                .collect(),
            by_agent,
            by_tool,
            at_once: AtOnce { most: 12, ms: (0..=12).map(|many| (many, if many == 2 { 0 } else { 1_000 })).collect() },
            path,
        }
    }

    #[test]
    fn a_large_session_shows_what_matters_most_and_what_the_rest_adds_up_to() {
        let screen = written(&show(&large(), &HERE));
        let words = |start: &str| -> Vec<Vec<&str>> {
            let rows = screen.lines().filter(|line| line.trim_start().starts_with(start));
            rows.map(|line| line.split_whitespace().collect()).collect()
        };
        assert!(
            screen.contains("\nthe-shop-of-the-company-wit…, Tue Dec 01 2026, 10:00:00 to 10:02:15, UTC\n"),
            "{screen}"
        );
        assert!(screen.contains("\nRounds: from one message of yours to the next. The 20 that worked longest\n---"));
        assert!(screen.contains("\nAgents: each one below the one that launched it. The 20 that matter most\n---"));
        let rest = words("and ");
        assert_eq!(rest[0], ["and", "300", "more", "5m", "00s", "2,700", "$150.00"], "{screen}");
        // 131 times 225,862 tokens.
        assert_eq!(rest[1], ["and", "131", "more", "29,587,922", "$131.00"], "{screen}");
        assert_eq!(rest[2], ["and", "5", "more", "50", "5", "0", "10", "s"], "{screen}");
        assert_eq!(rest[3], ["and", "62", "more", "1m", "02s", "68.1%", "62"], "{screen}");
        assert_eq!(words("mcp__design…ts_of_a_page").len(), 1, "{screen}");
        assert_eq!(words("3 to 4"), [["3", "to", "4", "2", "s", "1.5%"]], "{screen}");
        assert_eq!(words("9 to 12").len(), 1, "{screen}");
        // Whoever is deeper than the fourth is where the fourth is.
        assert!(screen.contains("\n        Rename every") && !screen.contains("          Rename every"), "{screen}");
        assert!(screen.ends_with("\nEach list has 20 rows at most here. With --json it is whole.\n"), "{screen}");
    }

    #[test]
    fn many_agents_at_once_go_together() {
        assert_eq!(bands(0), [(0, 0)]);
        assert_eq!(bands(9).len(), 10);
        assert_eq!(bands(12), [(0, 0), (1, 1), (2, 2), (3, 4), (5, 8), (9, 12)]);
        assert_eq!(bands(17).last(), Some(&(17, 17)));
    }

    const RESUMED: &str = "\
Session 9a7b0000-0000-4000-8000-0000000000f2
============================================
shop, Tue Dec 01 2026, 10:00:00 to Dec 02, 10:00:05, UTC

took        24h 00m  from the first message to the last answer
worked       1m 00s  0.1%: at least one agent was at work
waited      23h 59m  99.9%: none was, nearly always because it was your turn
cost        unknown  more than $0.0843: no price for claude-next-1
agents            0  and the main one; at most 1 at once
requests          7  to the model
tokens in   164,472  96.7% of them read from the cache
tokens out    1,590

Rounds: from one message of yours to the next
---------------------------------------------
round       started     took  worked  requests     cost
    1  Dec 01 10:00   1m 40s    45 s         3  $0.0487
    2  Dec 01 10:01     40 s    10 s         3  $0.0356
    3  Dec 01 10:02  23h 58m       0         0    $0.00
    4  Dec 02 10:00      5 s     5 s         1  unknown

Agents: each one below the one that launched it
-----------------------------------------------
agent         first          last  worked   tokens      cost
main   Dec 01 10:00  Dec 02 10:00  1m 00s  166,062  >$0.0843

Tools: the time of each call added up, and the time by the clock
----------------------------------------------------------------
tool   calls  failed  no end  longest  added up  by the clock
Agent      3       0       0     30 s    40.1 s        30.1 s
Bash       1       1       0      3 s       3 s           3 s

How many agents worked at once, the main one too
------------------------------------------------
agents     time  of the session
     0  23h 59m           99.9%
     1   1m 00s            0.1%

Who the end was waiting for
---------------------------
agent    time  of the work  pieces
main   1m 00s         100%       4

Each moment of the work is of the one agent that the rest was waiting for.
To end sooner, begin at the top.
";
}
