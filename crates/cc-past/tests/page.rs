//! The page of `cc-past page`: that it says all that it draws, that it asks nobody for anything, that a name is only a name,
//! and that a browser shows it whole. With `CC_PAST_PAGES=FOLDER` it leaves its pages there for a person to look at.

mod common;

use cc_past::json::{AtOnce, ByAgent, ByRound, Cost, Listed, PathPiece, Shown, Utc};
use cc_past::model::{Tokens, Unread, Which};
use cc_past::names::Numbers;
use cc_past::page::page;
use cc_past::say::{Priced, Voice};
use cc_past::text::show::doc;
use cc_report::doc::Block;
use common::{START, at, shown};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use lab_core::say::{count, time};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const HOUR: u64 = 3_600_000;

fn voice() -> Voice {
    Voice { names: true, zone: TimeZone::UTC, letters: 8, prices: Priced::Lab }
}

/// Makes sessions as large as anybody asks, that are always the same. All of their numbers agree with each other.
struct Maker {
    dice: u64,
    agents: Vec<ByAgent>,
    path: Vec<PathPiece>,
    /// How many agents there still have to be.
    left: usize,
}

/// A piece of the path: who, from when, until when.
type Piece = (String, u64, u64);

impl Maker {
    fn dice(&mut self, from: u64, until: u64) -> u64 {
        self.dice = self.dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        from + (self.dice >> 33) % (until - from)
    }

    /// An agent that begins at a moment, and may have some of its own. Says when it ends, and what the end waited for if it
    /// waited for this one.
    fn agent(&mut self, parent: &str, at: u64, background: bool, deep: usize) -> (u64, Vec<Piece>) {
        self.left -= 1;
        let n = self.agents.len();
        let id = format!("b{n:05}");
        let jobs =
            ["Look for dead code in", "Read how others use", "Test", "Review the change in", "Find what is slow in"];
        let things =
            ["the checkout", "the cart", "the receipts", "the import of prices", "the sign-in", "the nightly jobs"];
        self.agents.push(ByAgent {
            agent: id.clone(),
            name: Some(format!("{} {}", jobs[n % jobs.len()], things[n / 5 % things.len()])),
            parent: Some(parent.to_owned()),
            background: Some(background),
            ..shown().by_agent[1 + n % 3].clone()
        });
        let mut end = at + self.dice(20_000, 200_000);
        let mut path = vec![(id.clone(), at, end)];
        if deep < 3 && self.dice(0, 10) < 3 {
            let from = end;
            let mut kids = Vec::new();
            for _ in 0..self.dice(1, 4) {
                if self.left > 0 {
                    kids.push(self.agent(&id, from, false, deep + 1));
                }
            }
            if let Some((back, last)) = kids.into_iter().max_by_key(|kid| kid.0) {
                end = back + self.dice(5_000, 60_000);
                path.extend(last);
                path.push((id, back, end));
            }
        }
        self.agents[n].spans = vec![(at, end)];
        (end, path)
    }

    /// What comes of a message of the person. Says when nobody works any more.
    fn round(&mut self, at: u64, agents: usize) -> u64 {
        let there = at + self.dice(5_000, 60_000);
        let mut path = vec![("main".to_owned(), at, there)];
        let background = self.dice(0, 3) == 0;
        let mut last = (there, Vec::new());
        for _ in 0..agents {
            if self.left > 0 {
                let one = self.agent("main", there, background, 1);
                last = if one.0 > last.0 { one } else { last };
            }
        }
        let end = last.0 + self.dice(5_000, 60_000);
        path.extend(last.1);
        path.push(("main".to_owned(), last.0, end));
        if background && last.0 > there + 4_000 {
            // It goes on for a while, and somebody tells it when the last one ends.
            self.agents[0].spans.extend([(at, there + 4_000), (last.0, end)]);
        } else {
            self.agents[0].spans.push((at, end));
        }
        for (agent, from, until) in path {
            match self.path.last_mut() {
                Some(last) if last.agent == agent && last.started.0 + last.ms == from => last.ms += until - from,
                _ => self.path.push(PathPiece { agent, started: Utc(from), ms: until - from }),
            }
        }
        end
    }
}

/// A session with so many agents and rounds, where the person takes this long to write again.
fn made(agents: usize, rounds: usize, wait: impl Fn(u64) -> u64) -> Shown {
    let mut main = shown().by_agent[0].clone();
    main.spans.clear();
    let mut maker = Maker { dice: 7, agents: vec![main], path: Vec::new(), left: agents };
    let (mut now, mut by_round) = (START, Vec::new());
    for n in 1..=rounds {
        let from = maker.agents.len();
        let end = maker.round(now, maker.left.div_ceil(rounds + 1 - n));
        let waiting = if n < rounds { wait(maker.dice(0, 1000)) } else { 0 };
        by_round.push((
            ByRound {
                n,
                started: Utc(now),
                ended: Utc(end + waiting),
                working_ms: end - now,
                waiting_ms: waiting,
                ..ByRound::default()
            },
            from..maker.agents.len(),
        ));
        now = end + waiting;
    }
    let Maker { mut agents, path, .. } = maker;
    for one in &mut agents {
        one.stretches = one.spans.len();
        (one.started, one.ended) =
            (one.spans.first().map(|span| Utc(span.0)), one.spans.last().map(|span| Utc(span.1)));
        one.working_ms = one.spans.iter().map(|span| span.1 - span.0).sum();
        one.path_ms = path.iter().filter(|piece| piece.agent == one.agent).map(|piece| piece.ms).sum();
        one.requests = 3 * if one.agent == "main" { rounds } else { 1 + one.working_ms as usize / 40_000 };
        one.tools = one.requests - 1;
        let some = one.requests as u64;
        one.tokens = Tokens {
            input: 9 * some,
            output: 410 * some,
            cache_read: 61_000 * some,
            cache_write_5m: 2_100 * some,
            cache_write_1h: 0,
        };
        one.cost.cost_known_usd = 0.031 * some as f64;
        one.cost.cost_usd = Some(one.cost.cost_known_usd);
        if some.is_multiple_of(13) {
            one.models = vec!["claude-mystery-1".to_owned()];
            one.cost = Cost { cost_usd: None, cost_known_usd: 0.0, no_price: one.models.clone() };
        }
    }
    let by_round = by_round
        .into_iter()
        .map(|(round, own)| {
            let mut main = agents[0].clone();
            main.requests = 3;
            main.cost.cost_known_usd = 0.093;
            main.cost.cost_usd = main.cost.cost_usd.map(|_| 0.093);
            let (requests, cost) = sum([&main].into_iter().chain(&agents[own]));
            ByRound { requests, cost, ..round }
        })
        .collect();
    let (requests, cost) = sum(agents.iter());
    // The main one is the first, and the others go by when they began.
    agents[1..].sort_by_key(|one| one.started);
    agents.iter_mut().enumerate().for_each(|(n, one)| one.number = n);
    let at_once = at_once(&agents);
    let (elapsed_ms, working_ms) = (now - START, path.iter().map(|piece| piece.ms).sum());
    assert_eq!(at_once.ms.values().sum::<u64>(), elapsed_ms);
    assert_eq!(at_once.ms.get(&0).copied().unwrap_or(0), elapsed_ms - working_ms);
    let whole = Listed {
        started: Utc(START),
        ended: Utc(now),
        elapsed_ms,
        working_ms,
        waiting_ms: elapsed_ms - working_ms,
        rounds,
        agents: agents.len() - 1,
        most_at_once: at_once.most,
        requests,
        tokens: agents.iter().map(|one| one.tokens).sum(),
        cost,
        ..shown().whole
    };
    Shown { whole, by_round, by_agent: agents, path, at_once, ..shown() }
}

/// How many requests they made together, and what that cost.
fn sum<'a>(agents: impl Iterator<Item = &'a ByAgent>) -> (usize, Cost) {
    let nothing = Cost { cost_usd: Some(0.0), ..Cost::default() };
    agents.fold((0, nothing), |(requests, mut cost), one| {
        cost.cost_known_usd += one.cost.cost_known_usd;
        cost.cost_usd = cost.cost_usd.zip(one.cost.cost_usd).map(|(sum, one)| sum + one);
        if cost.no_price.is_empty() {
            cost.no_price.clone_from(&one.cost.no_price);
        }
        (requests + one.requests, cost)
    })
}

/// How long each number of them worked.
fn at_once(agents: &[ByAgent]) -> AtOnce {
    let spans = agents.iter().flat_map(|one| &one.spans);
    let mut edges: Vec<(u64, i64)> = spans.flat_map(|span| [(span.0, 1), (span.1, -1)]).collect();
    edges.sort_unstable();
    let (mut now, mut ms) = (0, BTreeMap::new());
    for pair in edges.windows(2) {
        now += pair[0].1;
        *ms.entry(now as usize).or_insert(0) += pair[1].0 - pair[0].0;
    }
    AtOnce { most: ms.keys().copied().max().unwrap_or(0), ms }
}

/// 150 agents in six hours.
fn large() -> Shown {
    let one = made(150, 20, |dice| 120_000 + dice * 1_200);
    assert!((5 * HOUR..7 * HOUR).contains(&one.whole.elapsed_ms), "{}", one.whole.elapsed_ms);
    one
}

/// The main agent alone.
fn alone() -> Shown {
    made(0, 3, |dice| 30_000 + dice * 100)
}

/// Somebody wrote, and nobody answered.
fn nobody() -> Shown {
    let free = Cost { cost_usd: Some(0.0), ..Cost::default() };
    let main =
        ByAgent { agent: "main".to_owned(), kind: Some("main".to_owned()), cost: free.clone(), ..ByAgent::default() };
    let now = at(0.0);
    Shown {
        whole: Listed {
            started: now,
            ended: now,
            rounds: 1,
            cost: free.clone(),
            session: shown().whole.session,
            ..Listed::default()
        },
        by_round: vec![ByRound { n: 1, started: now, ended: now, cost: free, ..ByRound::default() }],
        by_agent: vec![main],
        ..Shown::default()
    }
}

/// Somebody answered at once, and it took no time that anybody could measure.
fn moment() -> Shown {
    let mut one = nobody();
    let main = &mut one.by_agent[0];
    (main.spans, main.stretches) = (vec![(START, START)], 1);
    (main.started, main.ended) = (Some(Utc(START)), Some(Utc(START)));
    one
}

/// Names as long as they can be and longer than any word, agents inside of agents, two whose file cannot be read, and none
/// of it is of one day.
fn odd() -> Shown {
    let mut one = made(40, 6, |dice| dice * 40_000);
    for agent in &mut one.by_agent[1..] {
        let letters = if agent.number % 2 == 0 { "W" } else { "a long name " };
        agent.name = Some(letters.repeat(200).chars().take(200).collect());
        agent.kind = Some("own-type".repeat(25));
        agent.models = vec!["m".repeat(200), "claude-opus-5-6".to_owned()];
        agent.effort = Some("x".repeat(200));
        agent.parent =
            Some(if agent.number > 20 { format!("nobody-{}", "z".repeat(190)) } else { agent.parent.take().unwrap() });
    }
    one.whole.project = Some("P".repeat(200));
    // Of one there is nothing, and of the next one there is the beginning. The end did not wait for the first of them, so
    // without it there is no hole in the path.
    let gone = (1..40).find(|at| one.by_agent[*at].path_ms == 0).unwrap();
    for at in [gone, gone + 1] {
        let what = Which::Agent(one.by_agent[at].agent.clone());
        one.whole.unread.push(Unread { session: one.whole.session.clone(), what, why: ErrorKind::PermissionDenied });
        one.by_agent[at].unread = true;
        one.by_agent[at].cost.cost_usd = None;
    }
    let (agent, number) = (one.by_agent[gone].agent.clone(), gone);
    one.by_agent[gone] = ByAgent { agent, number, unread: true, ..ByAgent::default() };
    one.whole.broken_lines = 3;
    // As many tokens as anybody can use, and as much money.
    one.by_agent[0].tokens.cache_read = 12_345_678_901;
    one.by_agent[0].tokens.output = 123_456_789;
    one.by_agent[0].cost = Cost { cost_usd: Some(12_345.67), cost_known_usd: 12_345.67, no_price: Vec::new() };
    one.whole.tokens = one.by_agent.iter().map(|one| one.tokens).sum();
    one.whole.cost.cost_known_usd += 12_345.67;
    one
}

/// A session by hand, with the first agents of [`shown`]: from which second to which one each of them worked, who the end
/// waited for, and when the person wrote. All the rest comes from there.
fn hand(work: &[&[(f64, f64)]], path: &[(usize, f64, f64)], person: &[f64]) -> Shown {
    let mut one = shown();
    let ms = |seconds: f64| at(seconds).0;
    one.by_agent.truncate(work.len());
    let ids: Vec<String> = one.by_agent.iter().map(|agent| agent.agent.clone()).collect();
    let piece = |(n, from, until): &(usize, f64, f64)| PathPiece {
        agent: ids[*n].clone(),
        started: at(*from),
        ms: ms(*until) - ms(*from),
    };
    one.path = path.iter().map(piece).collect();
    for (agent, spans) in one.by_agent.iter_mut().zip(work) {
        agent.spans = spans.iter().map(|(from, until)| (ms(*from), ms(*until))).collect();
        agent.stretches = spans.len();
        agent.working_ms = agent.spans.iter().map(|span| span.1 - span.0).sum();
        agent.path_ms = one.path.iter().filter(|piece| piece.agent == agent.agent).map(|piece| piece.ms).sum();
        agent.started = agent.spans.first().map(|span| Utc(span.0));
        agent.ended = agent.spans.last().map(|span| Utc(span.1));
        if spans.is_empty() {
            (agent.requests, agent.tools, agent.tokens) = (0, 0, Tokens::default());
            agent.cost = Cost { cost_usd: Some(0.0), ..Cost::default() };
        }
    }
    let spans = one.by_agent.iter().flat_map(|agent| &agent.spans);
    let started = person.iter().map(|at| ms(*at)).chain(spans.clone().map(|span| span.0)).min().unwrap();
    let ended = spans.map(|span| span.1).max().unwrap();
    let working = |from: u64, until: u64| -> u64 {
        let part =
            |piece: &PathPiece| (piece.started.0 + piece.ms).min(until).saturating_sub(piece.started.0.max(from));
        one.path.iter().map(part).sum()
    };
    let ends = person.iter().skip(1).map(|at| ms(*at)).chain([ended]);
    let round = |(n, (from, until)): (usize, (&f64, u64))| {
        let working_ms = working(ms(*from), until);
        let waiting_ms = until - ms(*from) - working_ms;
        ByRound {
            n: n + 1,
            started: at(*from),
            ended: Utc(until),
            working_ms,
            waiting_ms,
            ..shown().by_round[0].clone()
        }
    };
    let by_round = person.iter().zip(ends).enumerate().map(round).collect();
    let (requests, cost) = sum(one.by_agent.iter());
    let at_once = at_once(&one.by_agent);
    let whole = Listed {
        started: Utc(started),
        ended: Utc(ended),
        elapsed_ms: ended - started,
        working_ms: working(started, ended),
        waiting_ms: ended - started - working(started, ended),
        rounds: person.len(),
        agents: work.len() - 1,
        most_at_once: at_once.most,
        requests,
        tokens: one.by_agent.iter().map(|one| one.tokens).sum(),
        cost,
        ..one.whole
    };
    Shown { whole, by_round, at_once, ..one }
}

/// Nobody can read one of the files of a session, or a folder of it.
fn missing(one: &mut Shown, what: Which) {
    let session = one.whole.session.clone();
    one.whole.unread.push(Unread { session, what, why: ErrorKind::PermissionDenied });
}

/// Nobody can read the file of this agent, or not to its end if it did something.
fn unread(one: &mut Shown, at: usize) {
    let agent = &mut one.by_agent[at];
    agent.unread = true;
    agent.cost.cost_usd = None;
    let id = agent.agent.clone();
    missing(one, if at == 0 { Which::Main } else { Which::Agent(id) });
}

/// Nobody can read the main file. All that we know is what its agents did.
fn main_gone() -> Shown {
    let work: [&[_]; 4] = [&[], &[(60.0, 360.0)], &[(60.0, 540.0)], &[(600.0, 700.0)]];
    let mut one = hand(&work, &[(2, 60.0, 540.0), (3, 600.0, 700.0)], &[]);
    unread(&mut one, 0);
    one
}

/// Of the main file, only the first two minutes can be read.
fn main_half() -> Shown {
    let work: [&[_]; 3] = [&[(0.0, 120.0)], &[(60.0, 360.0)], &[(60.0, 540.0)]];
    let mut one = hand(&work, &[(0, 0.0, 60.0), (2, 60.0, 540.0)], &[0.0]);
    unread(&mut one, 0);
    one
}

/// Nobody can open the folder of the agents.
fn folder_gone() -> Shown {
    let mut one = hand(&[&[(0.0, 600.0)]], &[(0, 0.0, 600.0)], &[0.0]);
    missing(&mut one, Which::Agents);
    one
}

/// Nor a folder inside of it, so there is one agent, and maybe others.
fn folder_half() -> Shown {
    let path = [(0, 0.0, 60.0), (1, 60.0, 360.0), (0, 360.0, 600.0)];
    let mut one = hand(&[&[(0.0, 600.0)], &[(60.0, 360.0)]], &path, &[0.0]);
    missing(&mut one, Which::Agents);
    one
}

/// Of the first agent only a part can be read, and of the second one nothing. That one launched the third.
fn agents_gone() -> Shown {
    let work: [&[_]; 4] = [&[(0.0, 60.0), (1800.0, 1860.0)], &[(30.0, 120.0)], &[], &[(40.0, 100.0)]];
    let mut one = hand(&work, &[(0, 0.0, 30.0), (1, 30.0, 120.0), (0, 1800.0, 1860.0)], &[0.0, 1800.0]);
    unread(&mut one, 1);
    unread(&mut one, 2);
    one
}

/// The person wrote again after the last thing that anybody did.
fn late() -> Shown {
    let mut one = shown();
    one.by_round.push(ByRound { n: 3, started: at(1100.0), ended: at(1100.0), ..ByRound::default() });
    one.whole.rounds = 3;
    one
}

/// Every kind of session that somebody can have.
fn sessions() -> Vec<(&'static str, Shown)> {
    vec![
        ("main-gone", main_gone()),
        ("main-half", main_half()),
        ("folder-gone", folder_gone()),
        ("folder-half", folder_half()),
        ("agents-gone", agents_gone()),
        ("late", late()),
        ("shown", shown()),
        ("large", large()),
        // Many messages, one soon after another.
        ("rounds", made(150, 200, |dice| 60_000 + dice * 300)),
        // Three days and an hour of work.
        ("days", made(12, 9, |dice| 7 * HOUR + dice * HOUR / 500)),
        ("alone", alone()),
        ("nobody", nobody()),
        ("moment", moment()),
        ("odd", odd()),
    ]
}

/// How the page calls an agent: with the number that `show` gives it.
fn called(one: &ByAgent) -> String {
    let name = voice().agent(one);
    if one.number == 0 { name } else { format!("#{} {name}", one.number) }
}

/// What is between each `from` and the next `until`.
fn every<'a>(text: &'a str, from: &str, until: &str) -> Vec<&'a str> {
    text.split(from).skip(1).map(|rest| rest.split(until).next().unwrap()).collect()
}

/// The same, of the only one that there is.
fn only<'a>(text: &'a str, from: &str, until: &str) -> &'a str {
    let all = every(text, from, until);
    assert_eq!(all.len(), 1, "{from}");
    all[0]
}

/// What somebody reads of a piece of the page.
fn words(html: &str) -> String {
    let mut parts = html.split('<');
    let first = parts.next().unwrap().to_owned();
    let text = parts.fold(first, |text, part| text + " " + part.split_once('>').unwrap().1);
    let marks = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")];
    let text = marks.iter().fold(text, |text, (written, read)| text.replace(written, read));
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The words of each cell of the rows below the head of a table.
fn cells(table: &str) -> Vec<Vec<String>> {
    let row = |row: &str| {
        let ends = row.split("</td>").flat_map(|cell| cell.split("</th>"));
        let mut cells: Vec<String> = ends.map(|cell| words(&cell[cell.find("<t").unwrap_or(0)..])).collect();
        cells.pop();
        cells
    };
    every(table, "<tr", "</tr>")
        .into_iter()
        .filter(|one| !one.contains("scope=\"col\""))
        .map(|one| row(&format!("<tr{one}")))
        .collect()
}

/// A part of the page, by its id. Nothing, if it is not there.
fn section<'a>(page: &'a str, id: &str) -> &'a str {
    let from = format!("<section aria-labelledby=\"{id}\">");
    if page.contains(&from) { only(page, &from, "</section>") } else { "" }
}

/// Everything between `<` and `>`.
fn tags(page: &str) -> Vec<&str> {
    every(page, "<", ">")
}

#[test]
fn the_numbers_go_first_then_a_row_for_each_agent_and_then_the_table() {
    let text = page(&shown(), &voice());
    let places: Vec<usize> =
        ["<dl class=\"tiles\">", "<table class=\"lanes\"", "<table class=\"data\"", "id=\"path\"", "id=\"rounds\""]
            .map(|part| text.find(part).unwrap())
            .to_vec();
    assert!(places.is_sorted(), "{places:?}");
    assert_eq!(words(only(&text, "<h1>", "</h1>")), "Session 5f3c2a1b of shop");
    assert_eq!(words(only(&text, "<header>", "</header>")), "Session 5f3c2a1b of shop 2026-12-01, 10:00 to 10:17, UTC");
    let tiles: Vec<String> = every(only(&text, "<dl", "</dl>"), "<div>", "</div>").into_iter().map(words).collect();
    assert_eq!(
        tiles,
        [
            "Elapsed 17m 40s 10:00 to 10:17",
            "Working 4m 20s 24.5%: at least one agent worked",
            "Waiting for the person 13m 20s 75.5%: no agent worked",
            "Cost $0.7475+ at least that much, with the prices of the lab",
            "Agents 4 and the main one. At most 3 at once",
            "Rounds 2 messages of the person",
            "Requests 17 to the model",
            "Tokens written 13,000 940,160 read, 91.5% from the cache",
        ]
    );
    assert_eq!(
        words(only(&text, "<ul class=\"notes\">", "</ul>")),
        "+: at least that much claude-mystery-1 has no price: see --prices"
    );

    // The same agents in the drawing and in the table, each one below whoever launched it.
    for (part, id) in [("timeline", 't'), ("agents", 'a')] {
        let rows = every(section(&text, part), &format!(" id=\"{id}"), "\"");
        assert_eq!(
            rows.iter().filter(|id| id.parse::<usize>().is_ok()).collect::<Vec<_>>(),
            [&"0", &"1", &"2", &"3", &"4"]
        );
    }
    let table = cells(section(&text, "agents"));
    assert_eq!(
        table[3],
        [
            "#3 Write the cases that nobody tests",
            "general-purpose",
            "#2 Rewrite the discounts",
            "claude-sonnet-5-6 medium",
            "10:01:20 to 10:02:20",
            "1m 00s",
            "1m 00s",
            "2",
            "3",
            "48,020",
            "1,000",
            "$0.0340",
        ]
    );
    assert_eq!(table[2][2], "main in the background");
    // What nobody knows is said.
    assert_eq!(table[4][..4], ["#4 agent a4e5f6", "unknown", "unknown", "claude-mystery-1 unknown effort"]);
    assert_eq!((table[4][6].as_str(), table[4][11].as_str()), ("no", "unknown"));
    let whole = [
        "The whole session",
        "",
        "",
        "",
        "10:00:00 to 10:17:40",
        "4m 20s",
        "4m 20s",
        "17",
        "18",
        "940,160",
        "13,000",
        "$0.7475+",
    ];
    assert_eq!(table[5], whole);

    // Without any price it says what to do about it.
    let mut one = shown();
    one.whole.cost.cost_known_usd = 0.0;
    let text = page(&one, &Voice { prices: Priced::Nowhere, ..voice() });
    assert!(words(&text).contains("Cost unknown without any prices"));
    assert!(
        words(only(&text, "<ul class=\"notes\">", "</ul>"))
            .starts_with("there are no prices, so nobody knows what it cost: --prices says")
    );
}

#[test]
fn a_page_without_names_has_only_numbers() {
    let mut one = shown();
    Numbers::of(vec!["weather".to_owned(), "shop".to_owned()]).shown(&mut one);
    let text = page(&one, &Voice { names: false, ..voice() });
    for name in ["shop", "slow test", "discounts", "cases", "browser"] {
        assert!(!text.contains(name), "{name}");
    }
    assert_eq!(words(only(&text, "<h1>", "</h1>")), "Session 5f3c2a1b of project 2");
    let agents: Vec<String> = cells(section(&text, "agents")).into_iter().map(|row| row[0].clone()).collect();
    assert_eq!(agents, ["main", "agent 1", "agent 2", "agent 3", "agent 4", "The whole session"]);
    assert!(words(&text).contains("There are no names either"));
}

#[test]
fn the_page_asks_nobody_for_anything() {
    let policy = "default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'";
    for (name, one) in sessions() {
        let text = page(&one, &voice());
        assert!(text.contains(&format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{policy}\">")));
        for bad in ["<script", "http:", "https:", "src=", "@import", "url(", "javascript:", "<iframe", "<form"] {
            assert!(!text.contains(bad), "{bad} in {name}");
        }
        // Nothing that the policy would stop, nothing that runs, and every link leads somewhere in the page.
        let ids: Vec<&str> = every(&text, " id=\"", "\"");
        let there: HashSet<&str> = ids.iter().copied().collect();
        assert_eq!(ids.len(), there.len(), "two things have one id in {name}");
        for tag in tags(&text) {
            assert!(!tag.contains(" style=") && !tag.contains(" on"), "{tag}");
            for link in every(tag, "href=\"", "\"") {
                assert!(
                    link == "data:," || link.strip_prefix('#').is_some_and(|id| there.contains(id)),
                    "{link} in {name}"
                );
            }
        }
    }
}

/// How much one colour stands out from another, as WCAG counts it.
fn contrast(one: &str, other: &str) -> f64 {
    let light = |colour: &str| {
        let part = |at: usize| {
            let part = f64::from(u8::from_str_radix(&colour[at..at + 2], 16).unwrap()) / 255.0;
            if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5)
    };
    let (one, other) = (light(one), light(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

#[test]
fn it_can_be_read_in_light_and_in_dark() {
    let text = page(&shown(), &voice());
    let style = only(&text, "<style>", "</style>");
    let themes = every(style, ":root {", "}");
    assert!(style.contains("@media screen and (prefers-color-scheme: dark) {\n  :root {"));
    // The light one, the dark one, and what changes on paper.
    assert_eq!(themes.len(), 3);
    for (theme, scheme) in themes.iter().zip(["light", "dark"]) {
        assert!(theme.contains(&format!("color-scheme: {scheme};")));
        let colour = |name: &str| only(theme, &format!("--{name}: "), ";");
        for (over, under, least) in [
            ("ink", "page", 7.0),
            ("ink", "surface", 7.0),
            ("ink-2", "page", 4.5),
            ("ink-2", "surface", 4.5),
            ("one", "surface", 3.0),
            ("rest", "surface", 3.0),
            ("focus", "page", 3.0),
        ] {
            let found = contrast(colour(over), colour(under));
            assert!(found >= least, "{over} over {under} is {found:.1} in {scheme}");
        }
        // The path is told from the work by its colour too, but nobody needs to: it is another line.
        assert!(contrast(colour("ink"), colour("one")) > 2.5, "{scheme}");
    }
    // A colour that is written anywhere else would be the same in both.
    let rest = themes.iter().fold(style.to_owned(), |style, theme| style.replace(theme, ""));
    let hex = |part: &str| part.len() >= 3 && part.as_bytes()[..3].iter().all(u8::is_ascii_hexdigit);
    assert!(!rest.split('#').skip(1).any(hex), "{rest}");
}

#[test]
fn what_the_drawing_says_is_in_the_tables() {
    for (name, one) in sessions() {
        let voice = voice();
        let text = page(&one, &voice);
        let days = voice.minute(one.whole.started)[..10] != voice.minute(one.whole.ended)[..10];
        let clock = |ms: u64| voice.clock(Utc(ms), days);
        let took = |ms: u64| time(ms as f64);
        let agents = section(&text, "agents");

        // Each stretch of each agent.
        for agent in &one.by_agent {
            let row = only(agents, &format!("<tr id=\"a{}\"", agent.number), "</tr>");
            let expected: Vec<String> =
                agent.spans.iter().map(|(from, until)| format!("{} to {}", clock(*from), clock(*until))).collect();
            let said: Vec<String> = match agent.spans.len() {
                0 => vec![],
                1 => vec![words(only(row, "<td class=\"t\">", "</td>"))],
                _ => every(row, "<li>", "</li>").into_iter().map(words).collect(),
            };
            assert_eq!(said, expected, "{name}, agent {}", agent.number);
            if one.whole.elapsed_ms == 0 {
                continue;
            }
            // It is drawn, hollow if nobody waited for it, with the path below if the end did, and its words say so.
            let lane = only(&text, &format!(" id=\"t{}\"", agent.number), "</tr>");
            let marks = |class: &str| lane.matches(&format!("<rect class=\"{class}\"")).count();
            let (own, other) = if agent.background == Some(true) { ("back", "work") } else { ("work", "back") };
            assert!(marks(own) <= agent.spans.len() && (marks(own) > 0) == !agent.spans.is_empty(), "{name}: {lane}");
            assert_eq!((marks(other), marks("path") > 0), (0, agent.path_ms > 0), "{name}: {lane}");
            let tip = words(&format!("{}</div>", only(lane, "<div class=\"tip\">", "</div>")));
            if agent.path_ms > 0 {
                let more = if agent.unread { "+" } else { "" };
                assert!(tip.contains(&format!("The end waited {}{more} for it.", took(agent.path_ms))), "{tip}");
            }
            assert_eq!(tip.contains("in the background"), agent.background == Some(true), "{tip}");
        }

        // Each piece of the path, with each wait in its place.
        let mut now = one.whole.started.0;
        let mut steps = Vec::new();
        let (nobody, more) = match one.whole.all_read() {
            true => ("nobody: it waited for the person", ""),
            false => ("nobody that can be read", "+"),
        };
        for piece in &one.path {
            if piece.started.0 > now {
                steps.push([clock(now), took(piece.started.0 - now), nobody.to_owned()]);
            }
            let who = one.by_agent.iter().find(|agent| agent.agent == piece.agent).unwrap();
            let number = called(who).chars().count() - voice.agent(who).chars().count();
            let who = cc_past::say::cut(&called(who), 60 + number);
            steps.push([clock(piece.started.0), took(piece.ms), who.split_whitespace().collect::<Vec<_>>().join(" ")]);
            now = piece.started.0 + piece.ms;
        }
        assert_eq!(cells(section(&text, "path")), steps, "{name}");

        // Each round.
        let rounds: Vec<Vec<String>> = cells(section(&text, "rounds"));
        let expected = one.by_round.iter().map(|round| {
            let working = if round.working_ms > 0 { took(round.working_ms) + more } else { took(0) };
            [round.n.to_string(), clock(round.started.0), working]
        });
        assert_eq!(
            rounds.iter().map(|row| row[..3].to_vec()).collect::<Vec<_>>(),
            expected.map(Vec::from).collect::<Vec<_>>()
        );

        // And what is written above the drawing.
        if one.whole.elapsed_ms > 0 {
            for text in every(only(&text, "<svg class=\"track head\"", "</svg>"), "<text", "</text>") {
                let (about, said) = text.split_once('>').unwrap();
                match (about.contains("class=\"n\""), about.contains("y=\"13\"")) {
                    (true, _) => assert!(rounds.iter().any(|row| row[0] == said), "{name}: round {said}"),
                    (_, true) => assert!(
                        steps.iter().any(|[_, long, who]| long == said && who.starts_with("nobody")),
                        "{name}: {said}"
                    ),
                    _ => {}
                }
            }
        }
    }
}

#[test]
fn its_numbers_are_those_of_the_terminal() {
    for (name, one) in sessions() {
        let voice = voice();
        let text = page(&one, &voice);
        let or_no = |cell: &String| if cell.is_empty() { "no".to_owned() } else { cell.clone() };
        let [agents, rounds, path] = ["agents", "rounds", "path"].map(|id| cells(section(&text, id)));
        let mut seen = 0;
        let blocks = doc(&one, &voice).blocks;
        for pair in blocks.windows(2) {
            let (Block::Section(section), Block::Table(table)) = (&pair[0], &pair[1]) else { continue };
            seen += 1;
            for row in &table.rows {
                let there = match section.as_str() {
                    "Rounds" => {
                        let row: Vec<String> = row.iter().map(or_no).collect();
                        rounds.contains(&row)
                    }
                    "Agents" => {
                        let own = only(
                            &text,
                            &format!("<tr id=\"a{}\"", if row[0].is_empty() { "0" } else { &row[0] }),
                            "</tr>",
                        );
                        let own = &cells(&format!("<tr id{own}</tr>"))[0];
                        [&own[5], &own[6], &own[9], &own[10], &own[11]].into_iter().eq(&[
                            row[4].clone(),
                            or_no(&row[5]),
                            row[6].clone(),
                            row[7].clone(),
                            row[8].clone(),
                        ])
                    }
                    "Who the end waited for" => path.iter().any(|step| step[..2] == row[..2]),
                    _ => continue,
                };
                assert!(there, "{name}, {section}: {row:?}");
            }
        }
        assert!(seen >= 2, "{name}");
        // The numbers of the whole session are at the top, in the last row of the table, and in the terminal.
        let foot = agents.last().unwrap();
        let tiles = words(only(&text, "<dl", "</dl>"));
        let Block::List(whole) = &blocks[1] else { panic!("a list goes first") };
        let whole = whole.join("\n");
        for (what, value) in
            [("working: ", &foot[5]), ("requests: ", &foot[7]), ("tokens: ", &foot[9]), ("cost: ", &foot[11])]
        {
            assert!(
                whole.contains(&format!("{what}{value}")) && tiles.contains(value.as_str()),
                "{name}: {what}{value}\n{whole}\n{tiles}"
            );
        }
        let more = if one.whole.all_read() { "" } else { "+" };
        let path = time(one.path.iter().map(|piece| piece.ms).sum::<u64>() as f64);
        let tools = count(one.by_agent.iter().map(|agent| agent.tools).sum::<usize>() as f64);
        assert_eq!((&foot[6], &foot[8]), (&(path + more), &(tools + more)), "{name}");
    }
}

#[test]
fn a_name_cannot_write_html() {
    let bad = "</a></title></style><script>alert('1')</script>\" onmouseover=\"alert(2) &amp; <img src=x>";
    // As long, and with nothing in it that means anything.
    let good: String = bad.chars().map(|one| if one.is_ascii_alphanumeric() { one } else { '_' }).collect();
    let named = |name: &str| {
        let mut one = shown();
        let text = name.to_owned();
        let name = Some(text.clone());
        one.whole.project = name.clone();
        for agent in &mut one.by_agent {
            agent.kind = name.clone();
            agent.effort = name.clone();
            agent.models = vec![text.clone()];
            if agent.number > 0 {
                agent.name = name.clone();
            }
        }
        one.by_agent[4].parent = name;
        one.by_agent[3].name = None;
        one.by_agent[3].agent = text.clone();
        one.path[4].agent = text.clone();
        one.path[7].agent = format!("9{text}");
        one.by_tool[0].tool = text.clone();
        one.whole.cost.no_price = vec![text.clone()];
        one.whole.session = text;
        page(&one, &voice())
    };
    let (evil, plain) = (named(bad), named(&good));
    // It has the same tags with the same attributes, so what the name says is nowhere but in the text.
    assert_eq!(tags(&evil), tags(&plain));
    assert!(!evil.contains(bad) && evil.contains("&lt;/title&gt;"));
    // And whoever reads it reads the name, as somebody wrote it.
    let row = &cells(section(&evil, "agents"))[1];
    assert_eq!((row[0].as_str(), row[1].as_str()), (format!("#1 {bad}").as_str(), bad));
    assert!(words(&evil).contains("&amp; <img src=x>"));
}

/// Where the bars of a row are, and how wide: in hundredths of the drawing.
fn bars(page: &str, agent: usize, class: &str) -> Vec<(f64, f64)> {
    let lane = only(page, &format!(" id=\"t{agent}\""), "</tr>");
    let place = |bar: &str, what: &str| only(bar, &format!(" {what}=\""), "%\"").parse::<f64>().unwrap();
    every(lane, &format!("<rect class=\"{class}\""), "/>")
        .into_iter()
        .map(|bar| (place(bar, "x"), place(bar, "width")))
        .collect()
}

/// Where each moment goes in the drawing, worked out from the session in another way than the page does: all the waits
/// together take no more of it than the work, so the longest ones are cut.
struct Places {
    from: u64,
    until: u64,
    waits: Vec<(u64, u64)>,
    /// So long is a wait in the drawing at most.
    most: f64,
}

/// The page writes its places with two decimals.
const ROUNDED: f64 = 0.011;

impl Places {
    fn of(one: &Shown) -> Self {
        let (from, until) = (one.whole.started.0, one.whole.ended.0);
        let mut spans: Vec<(u64, u64)> = one.by_agent.iter().flat_map(|agent| agent.spans.clone()).collect();
        spans.sort_unstable();
        let (mut waits, mut now) = (Vec::new(), from);
        for (begin, end) in spans.into_iter().chain([(until, until)]) {
            if begin > now {
                waits.push((now, begin));
            }
            now = now.max(end);
        }
        let all: u64 = waits.iter().map(|wait| wait.1 - wait.0).sum();
        let work = (until - from - all) as f64;
        let (mut low, mut high) = (0.0, (until - from) as f64);
        if work > 0.0 && all as f64 > work {
            for _ in 0..100 {
                let middle = f64::midpoint(low, high);
                let drawn: f64 = waits.iter().map(|wait| middle.min((wait.1 - wait.0) as f64)).sum();
                if drawn > work { high = middle } else { low = middle }
            }
        }
        Self { from, until, waits, most: high }
    }

    /// Whether a wait takes less of the drawing than it should.
    fn cut(&self, wait: (u64, u64)) -> bool {
        (wait.1 - wait.0) as f64 > self.most + 0.001
    }

    /// The whole drawing is 100.
    fn x(&self, at: u64) -> f64 {
        let before = |at: u64| {
            let gone = |wait: &(u64, u64)| {
                let (long, part) = ((wait.1 - wait.0) as f64, at.min(wait.1).saturating_sub(wait.0) as f64);
                part - part * self.most.min(long) / long
            };
            (at - self.from) as f64 - self.waits.iter().map(gone).sum::<f64>()
        };
        100.0 * before(at) / before(self.until)
    }

    /// Whether something that begins or ends then is in this place.
    fn is(&self, at: u64, x: f64) -> bool {
        (self.x(at) - x).abs() < ROUNDED
    }
}

/// The places of the lines `M1923 0V1` of a path behind the rows, in hundredths of the drawing.
fn lines(page: &str, class: &str) -> Vec<f64> {
    let back = only(page, "<symbol id=\"back\"", "</symbol>");
    let paths = every(back, &format!("<path class=\"{class}\" d=\""), "\"");
    paths.iter().flat_map(|path| every(path, "M", " 0V1")).map(|at| at.parse::<f64>().unwrap() / 100.0).collect()
}

/// Each word above the drawing of a size: what is in its tag, its place, and what it says.
fn above<'a>(page: &'a str, size: &str) -> Vec<(&'a str, f64, &'a str)> {
    let all = every(only(page, &format!("<g class=\"{size}\">"), "</g>"), "<text", "</text>");
    let place = |about: &str| only(about, " x=\"", "%\"").parse().unwrap();
    all.into_iter().map(|text| text.split_once('>').unwrap()).map(|(about, said)| (about, place(about), said)).collect()
}

#[test]
fn everything_is_drawn_when_it_was() {
    for (name, one) in sessions().into_iter().filter(|(_, one)| one.whole.elapsed_ms > 0) {
        let text = page(&one, &voice());
        let places = Places::of(&one);
        let ends = |spans: &[(u64, u64)]| -> Vec<(f64, f64)> {
            spans.iter().map(|span| (places.x(span.0).min(99.8), places.x(span.1))).collect()
        };
        let parents: HashMap<&str, Option<&str>> =
            one.by_agent.iter().map(|agent| (agent.agent.as_str(), agent.parent.as_deref())).collect();
        for agent in &one.by_agent {
            let who = format!("{name}, agent {}", agent.number);
            // Each stretch and each piece of the path is inside of a bar, and no bar goes on where there is nothing.
            let path: Vec<(u64, u64)> = one
                .path
                .iter()
                .filter(|piece| piece.agent == agent.agent)
                .map(|piece| (piece.started.0, piece.started.0 + piece.ms))
                .collect();
            let class = if agent.background == Some(true) { "back" } else { "work" };
            for (class, spans) in [(class, ends(&agent.spans)), ("path", ends(&path))] {
                let bars: Vec<(f64, f64)> =
                    bars(&text, agent.number, class).into_iter().map(|(x, wide)| (x, x + wide)).collect();
                for (from, until) in &spans {
                    let inside = |bar: &&(f64, f64)| bar.0 < from + ROUNDED && until - ROUNDED < bar.1;
                    assert!(bars.iter().any(|bar| inside(&bar)), "{who}: {from} to {until} is not in {bars:?}");
                }
                for (from, until) in &bars {
                    // The shortest one can be seen.
                    assert!(until - from > 0.199, "{who}: {from} to {until}");
                    let begins = spans.iter().any(|span| (span.0 - from).abs() < ROUNDED);
                    let ends = spans.iter().any(|span| (span.1.max(span.0 + 0.2) - until).abs() < 2.0 * ROUNDED);
                    assert!(begins && ends, "{who}: {from} to {until} is not of {spans:?}");
                }
                // What is not of any stretch is so narrow that nobody can see it.
                let wide = |all: &[(f64, f64)]| all.iter().map(|one| (one.1 - one.0).max(0.2)).sum::<f64>();
                assert!(wide(&bars) < wide(&spans) + 0.06 * spans.len() as f64 + ROUNDED, "{who}: {bars:?}");
            }
            // The line of an agent that works, does nothing and works again.
            let lane = only(&text, &format!(" id=\"t{}\"", agent.number), "</tr>");
            let life: Vec<(f64, f64)> = every(lane, "<line class=\"life\"", "/>")
                .into_iter()
                .map(|line| [" x1=\"", " x2=\""].map(|x| only(line, x, "%\"").parse().unwrap()).into())
                .collect();
            match (agent.spans.as_slice(), life.as_slice()) {
                ([first, .., last], [(from, until)]) => {
                    assert!(places.is(first.0, *from) && places.is(last.1, *until), "{who}: {from} to {until}");
                }
                ([] | [_], []) => {}
                (_, life) => panic!("{who}: {life:?}"),
            }
            // It is so many steps to the right as agents are above it, and four at most.
            let above = std::iter::successors(agent.parent.as_deref(), |id| parents.get(id).copied().flatten());
            let deep = above.filter(|id| parents.contains_key(id)).count().min(4);
            let off = if agent.path_ms > 0 { "" } else { " off" };
            assert!(lane.starts_with(&format!(" class=\"d{deep}{off}\"")), "{who}: {lane}");
        }

        // The waits, and which of them are cut. Those that take nothing of it are not there.
        let back = only(&text, "<symbol id=\"back\"", "</symbol>");
        let number = |text: &str| text.parse::<f64>().unwrap() / 100.0;
        let boxes: Vec<(f64, f64)> = every(back, "<path class=\"wait\" d=\"", "\"")
            .iter()
            .flat_map(|path| every(path, "M", "V1"))
            .map(|wait| wait.split_once(" 0H").unwrap())
            .map(|(from, until)| (number(from), number(until)))
            .collect();
        let wide = |wait: &(u64, u64)| places.x(wait.1) - places.x(wait.0);
        let seen: Vec<&(u64, u64)> = places.waits.iter().filter(|wait| wide(wait) > 2.0 * ROUNDED).collect();
        let is = |wait: &(u64, u64), there: &(f64, f64)| places.is(wait.0, there.0) && places.is(wait.1, there.1);
        assert!(seen.iter().all(|wait| boxes.iter().any(|there| is(wait, there))), "{name}: {boxes:?}");
        assert!(boxes.iter().all(|there| places.waits.iter().any(|wait| is(wait, there))), "{name}: {boxes:?}");
        let middle = |wait: &(u64, u64)| f64::midpoint(places.x(wait.0), places.x(wait.1));
        let cut = places.waits.iter().filter(|wait| places.cut(**wait) && wide(wait) >= 3.0).map(middle);
        let marks = lines(&text, "cut");
        assert_eq!(marks, lines(&text, "edge"));
        assert_eq!(marks.len(), cut.clone().count(), "{name}: {marks:?}");
        assert!(cut.zip(&marks).all(|(x, mark)| (x - mark).abs() < ROUNDED), "{name}: {marks:?}");

        // What is written above, for a wide screen and for a telephone.
        for size in ["large", "small"] {
            let mut day = voice().minute(one.whole.started)[5..10].to_owned();
            for (about, x, said) in above(&text, size) {
                let there = if about.contains("class=\"n\"") {
                    let round = one.by_round.iter().find(|round| round.n.to_string() == said).unwrap();
                    round.started <= one.whole.ended && places.is(round.started.0, x)
                } else if about.contains("y=\"13\"") {
                    let long = |wait: &(u64, u64)| time((wait.1 - wait.0) as f64) == said;
                    places.waits.iter().any(|wait| long(wait) && (middle(wait) - x).abs() < ROUNDED)
                } else {
                    let (new, clock) = said.split_once(' ').unwrap_or((&day, said));
                    day = new.to_owned();
                    let seconds = if clock.len() == 5 { ":00" } else { "" };
                    let at: Timestamp = format!("2026-{day}T{clock}{seconds}Z").parse().unwrap();
                    let at = at.as_millisecond() as u64;
                    let running = |wait: &(u64, u64)| places.cut(*wait) && wait.0 < at && at < wait.1;
                    places.is(at, x) && !places.waits.iter().any(running)
                };
                assert!(there, "{name}, {size}: {said} is at {x}");
            }
            let begin = |x: &f64| one.by_round.iter().any(|round| places.is(round.started.0, *x));
            assert!(lines(&text, &format!("round {size}")).iter().all(begin), "{name}, {size}");
        }
    }
}

#[test]
fn long_waits_do_not_hide_the_work() {
    // It worked 260 s and waited 800, that here take as much as the work: the drawing is of 520.
    let text = page(&shown(), &voice());
    assert_eq!(bars(&text, 0, "work"), [(0.0, 19.23), (30.77, 7.69), (88.46, 11.54)]);
    assert_eq!(bars(&text, 2, "back"), [(13.46, 17.31)]);
    assert_eq!(bars(&text, 2, "path"), [(13.46, 1.92), (26.92, 3.85)]);
    let drawing = section(&text, "timeline");
    assert!(words(drawing).contains("A long wait, cut to fit"));
    // It says how long it was, and the clock does not run there: nothing between 10:03 and 10:16.
    let head = only(drawing, "<svg class=\"track head\"", "</svg>");
    assert!(words(head).contains("13m 20s") && !head.contains(">10:05<") && head.contains(">10:02<"), "{head}");

    // Three days with some work: half of the drawing is of that work, and the wait is no more.
    let days = made(12, 9, |dice| 7 * HOUR + dice * HOUR / 500);
    assert!(days.whole.waiting_ms > 20 * days.whole.working_ms);
    let text = page(&days, &voice());
    let main: f64 = bars(&text, 0, "work").iter().map(|bar| bar.1).sum();
    let alone = days.by_agent[0].working_ms as f64 / days.whole.working_ms as f64;
    assert!((main - 50.0 * alone).abs() < 1.0, "{main}");
    // And of which day each time is.
    let head = words(&format!("<svg{}", only(&text, "<svg class=\"track head\"", "</svg>")));
    assert!(["12-01 ", "12-02 ", "12-04 "].iter().all(|day| head.contains(day)), "{head}");

    // What fits is as long as it was.
    let mut near = shown();
    near.whole.ended = at(300.0);
    near.by_agent[0].spans[2] = (at(240.0).0, at(300.0).0);
    let text = page(&near, &voice());
    assert_eq!(bars(&text, 0, "work"), [(0.0, 33.33), (53.33, 13.33), (80.0, 20.0)]);
    assert!(!words(section(&text, "timeline")).contains("cut to fit"));
}

#[test]
fn a_line_comes_down_from_each_number_and_each_time() {
    for (name, one) in sessions() {
        let text = page(&one, &voice());
        for size in ["large", "small"].into_iter().filter(|_| one.whole.elapsed_ms > 0) {
            let hundredths = |x: f64| (x * 100.0).round() as u32;
            let lines = |what: &str| -> Vec<u32> {
                lines(&text, &format!("{what} {size}")).into_iter().map(hundredths).collect()
            };
            let written = |mark: &str| -> Vec<u32> {
                let there = above(&text, size).into_iter().filter(|(about, ..)| about.contains(mark));
                there.map(|(_, x, _)| hundredths(x)).collect()
            };
            let (rounds, numbers) = (lines("round"), written("class=\"n\""));
            assert!(numbers.is_empty() == one.by_round.is_empty(), "{name}, {size}");
            assert!(numbers.iter().all(|at| rounds.contains(at)), "{name}, {size}");
            // With hundreds of rounds they are not a wall.
            assert!(rounds.len() <= one.by_round.len().min(75), "{name}, {size}: {}", rounds.len());
            let (mut times, mut said) = (lines("grid"), written("y=\"30\""));
            times.sort_unstable();
            said.sort_unstable();
            assert!(!times.is_empty() && times == said, "{name}, {size}: {times:?} {said:?}");
        }
    }
}

#[test]
fn a_session_without_time_says_that_there_is_nothing_to_draw() {
    let nobody = page(&nobody(), &voice());
    assert!(
        words(section(&nobody, "timeline")).ends_with("Nobody worked in this session, so there is nothing to draw.")
    );
    let tiles = words(only(&nobody, "<dl class=\"tiles\">", "</dl>"));
    assert!(
        tiles.starts_with("Elapsed 0 ms 10:00 to 10:00 Working 0 ms nobody worked Waiting for the person never"),
        "{tiles}"
    );
    assert_eq!(cells(section(&nobody, "agents"))[0][4], "never");
    let moment = page(&moment(), &voice());
    assert!(words(section(&moment, "timeline")).ends_with("All of it was in one moment, so there is nothing to draw."));
    assert_eq!(cells(section(&moment, "agents"))[0][4], "10:00:00 to 10:00:00");
    for text in [nobody, moment] {
        assert!(!text.contains("<table class=\"lanes\"") && !text.contains("NaN") && !text.contains("inf%"));
    }
    let mut one = self::nobody();
    unread(&mut one, 0);
    let nothing = "Nobody knows when anybody worked, so there is nothing to draw.";
    assert!(words(section(&page(&one, &voice()), "timeline")).ends_with(nothing));
}

#[test]
fn a_session_of_less_than_a_second_says_when_it_was() {
    let one = hand(&[&[(0.3, 0.6)]], &[(0, 0.3, 0.6)], &[0.3]);
    let text = page(&one, &voice());
    for size in ["large", "small"] {
        let times = above(&text, size).into_iter().filter(|(about, ..)| about.contains("y=\"30\""));
        assert_eq!(times.map(|(_, x, said)| (x, said)).collect::<Vec<_>>(), [(0.0, "10:00:00")]);
        assert_eq!(lines(&text, &format!("grid {size}")), [0.0]);
    }
}

#[test]
fn a_session_of_years_says_which_year_each_time_is_of() {
    // Three years, and what the line of a broken clock would do: that one is of thousands of them.
    for days in [1100.0, 2_900_000.0] {
        let long = days * 86_400.0;
        let text = page(&hand(&[&[(0.0, long)]], &[(0, 0.0, long)], &[0.0]), &voice());
        for size in ["large", "small"] {
            let times: Vec<&str> = above(&text, size)
                .into_iter()
                .filter(|(about, ..)| about.contains("y=\"30\""))
                .map(|(_, _, said)| said)
                .collect();
            assert!((2..=12).contains(&times.len()), "{times:?}");
            assert!(times.iter().all(|said| said.len() == 10 && said.as_bytes()[4] == b'-'), "{times:?}");
        }
    }
}

#[test]
fn it_says_whose_clock_it_is() {
    let when = |zone: &str| {
        let text = page(&shown(), &Voice { zone: TimeZone::posix(zone).unwrap(), ..voice() });
        assert!(words(section(&text, "timeline")).contains("Time (UTC"));
        words(only(&text, "<p class=\"quiet\">2026-", "</p>"))
    };
    assert_eq!(when("IST-5:30"), "12-01, 15:30 to 15:47, UTC+5:30");
    assert_eq!(when("CST6"), "12-01, 04:00 to 04:17, UTC-6");
    assert_eq!(when("AAA-13:55"), "12-01 23:55 to 2026-12-02 00:12, UTC+13:55");
    // The clocks go an hour back in the middle of it, at ten past twelve.
    assert_eq!(when("AAA-1BBB,M6.1.0,J335/12:10"), "12-01, 12:00 to 11:17, UTC+2, then UTC+1");
}

#[test]
fn what_nobody_could_read_is_no_zero() {
    let one = odd();
    let text = page(&one, &voice());
    let gone = one.by_agent.iter().find(|one| one.unread && one.stretches == 0).unwrap();
    let row = |n: usize| cells(&format!("<tr{}</tr>", only(&text, &format!("<tr id=\"a{n}\""), "</tr>"))).remove(0);
    let nothing = row(gone.number);
    assert_eq!(nothing[0], format!("#{} agent {}", gone.number, gone.agent));
    assert!(nothing[4..].iter().all(|cell| cell == "unknown"), "{nothing:?}");
    let lane = words(only(&text, &format!(" id=\"t{}\"", gone.number), "</tr>"));
    assert!(lane.contains("Nobody knows when it worked. Its file cannot be read, or not to its end."), "{lane}");
    // Of the other one we have a part, and it did that much at least.
    let part = row(gone.number + 1);
    assert!([5, 7, 9, 10, 11].iter().all(|at| part[*at].ends_with('+')), "{part:?}");
    assert!(words(only(&text, "<ul class=\"notes\">", "</ul>")).contains("2 files cannot be read"));
}

/// What a row of the drawing says when somebody points at it.
fn tip(page: &str, agent: usize) -> String {
    let lane = only(page, &format!(" id=\"t{agent}\""), "</tr>");
    words(only(lane, "<div class=\"tip\">", "</div>"))
}

/// Each number of the whole session, with what goes below it.
fn tiles(page: &str) -> Vec<String> {
    every(only(page, "<dl class=\"tiles\">", "</dl>"), "<div>", "</div>").into_iter().map(words).collect()
}

/// What each mark of the drawing means.
fn legend(page: &str) -> String {
    words(only(page, "<ul class=\"legend\">", "</ul>"))
}

/// The words of a section before its table.
fn about(page: &str, id: &str) -> String {
    words(only(section(page, id).split("<table").next().unwrap(), "<p class=\"quiet\">", "</p>"))
}

#[test]
fn without_the_main_file_the_page_does_not_say_what_the_person_did() {
    let text = page(&main_gone(), &voice());
    assert_eq!(
        tiles(&text),
        [
            "Elapsed 10m 40s+ 10:01 to 10:11",
            "Working 9m 40s+ at least one agent worked",
            "Waiting for the person unknown",
            "Cost $0.2773+ at least that much, with the prices of the lab",
            "Agents 3 and the main one. At least 2 at once",
            "Rounds unknown messages of the person",
            "Requests 9+ to the model",
            "Tokens written 6,500+ 290,090+ read, 86.2% from the cache",
        ]
    );
    assert_eq!(
        tip(&text, 0),
        "main Nobody knows when it worked. Its file cannot be read, or not to its end. Nobody knows whether the end \
         waited for it. Cost: unknown."
    );
    let first = "#1 Look for the slow test Worked 5m 00s, from 10:01:00 to 10:06:00. Nobody knows whether the end \
        waited for it. Launched by main. Cost: $0.0691.";
    assert_eq!(tip(&text, 1), first);
    let table = cells(section(&text, "agents"));
    assert!(table[0][4..].iter().all(|cell| cell == "unknown"), "{:?}", table[0]);
    assert_eq!((table[1][6].as_str(), table[2][6].as_str()), ("unknown", "8m 00s"));
    assert_eq!(cells(section(&text, "path"))[1], ["10:09:00", "1m 00s", "nobody that can be read"]);
    assert!(
        legend(&text).contains("No agent that can be read worked") && !text.contains("Waiting for the person</li>")
    );
    let rounds = "Rounds Each one goes from a message of the person to the next one. 9m 40s+ of work and 9+ requests \
        are of unknown rounds: the main file cannot be read.";
    assert_eq!(words(section(&text, "rounds")), rounds);

    // With its beginning, there is one round at least, and nobody knows whether there was a wait after it.
    let text = page(&main_half(), &voice());
    let tiles = tiles(&text);
    assert_eq!(tiles[0], "Elapsed 9m 00s+ 10:00 to 10:09");
    assert_eq!(
        (tiles[2].as_str(), tiles[5].as_str()),
        ("Waiting for the person unknown", "Rounds 1+ messages of the person")
    );
    assert_eq!(cells(section(&text, "rounds"))[0], ["1", "10:00:00", "9m 00s+", "unknown", "13+", "$0.6475+"]);
    assert!(
        words(section(&text, "rounds"))
            .ends_with("The main file cannot be read to its end, so the last round may be several.")
    );
    let main = "main Worked 2m 00s+, from 10:00:00 to 10:02:00. Its file cannot be read, or not to its end. The end \
        waited 1m 00s+ for it. Cost: $0.4702+.";
    assert_eq!(tip(&text, 0), main);
    for text in [page(&main_gone(), &voice()), text] {
        let said = words(only(&text, "<body>", "</body>"));
        for bad in ["never", "did not write", "It did nothing", "0 ms", "$0.00", "did not wait", "most 2 at once"] {
            assert!(!said.contains(bad), "{bad}");
        }
    }
}

#[test]
fn a_folder_that_nobody_could_read_is_not_a_page_without_agents() {
    let text = page(&folder_gone(), &voice());
    let agents = |text: &str| tiles(text)[4].clone();
    assert_eq!(agents(&text), "Agents unknown besides the main one");
    assert!(words(section(&text, "timeline")).contains("Only the main agent can be read. "));
    // The main one was read to its end, so the person did not go away.
    assert_eq!(tiles(&text)[2], "Waiting for the person never");
    assert_eq!(agents(&page(&folder_half(), &voice())), "Agents 1+ and the main one. At least 2 at once");
    let whole = hand(&[&[(0.0, 600.0)]], &[(0, 0.0, 600.0)], &[0.0]);
    let text = page(&whole, &voice());
    assert_eq!(agents(&text), "Agents 0 only the main one");
    assert!(words(section(&text, "timeline")).contains("Only the main agent worked. "));
}

#[test]
fn nobody_says_that_the_end_did_not_wait_for_whom_nobody_could_read() {
    let mut one = agents_gone();
    let text = page(&one, &voice());
    assert_eq!(tiles(&text)[2], "Waiting for the person 28m 00s no agent that can be read worked");
    let table = cells(section(&text, "agents"));
    // The first one did that much at least. Whoever launched the third one could be waiting for it, and the end for them.
    assert_eq!([1, 2, 3].map(|n: usize| table[n][6].as_str()), ["1m 30s+", "unknown", "unknown"]);
    let nobody = "Nobody knows whether the end waited for it.";
    let half = "#1 Look for the slow test Worked 1m 30s+, from 10:00:30 to 10:02:00. Its file cannot be read, or not \
        to its end. The end waited 1m 30s+ for it. Launched by main. Cost: $0.0691+.";
    assert_eq!(tip(&text, 1), half);
    assert!(tip(&text, 2).contains(nobody) && tip(&text, 3).contains(nobody));
    let most =
        "The path is who the end was waiting for: most of all main (1m 30s) and #1 Look for the slow test (1m 30s+).";
    assert!(about(&text, "timeline").contains(most), "{text}");
    // The same if there is a part of it and the end did not wait for that part.
    one.by_agent[1].path_ms = 0;
    assert!(tip(&page(&one, &voice()), 1).contains(nobody));
    let foot = cells(section(&text, "agents")).pop().unwrap();
    assert_eq!(foot[5..], ["3m 00s+", "3m 00s+", "11+", "12+", "790,110+", "10,000+", "$0.5733+"]);
}

#[test]
fn the_words_of_a_row_say_all_that_is_drawn_in_it() {
    let mut one = shown();
    let text = page(&one, &voice());
    let said = [
        "main Worked 3m 20s, 3 times, from 10:00:00 to 10:17:40. The end waited 2m 00s for it. Cost: $0.4702.",
        "#1 Look for the slow test Worked 50 s, from 10:00:10 to 10:01:00. The end waited 50 s for it. Launched by \
         main. Cost: $0.0691.",
        "#2 Rewrite the discounts Worked 1m 30s, from 10:01:10 to 10:02:40. The end waited 30 s for it. Launched by \
         main, in the background. Cost: $0.1742.",
        "#3 Write the cases that nobody tests Worked 1m 00s, from 10:01:20 to 10:02:20. The end waited 1m 00s for \
         it. Launched by #2 Rewrite the discounts. Cost: $0.0340.",
        "#4 agent a4e5f6 Worked 40 s, from 10:16:50 to 10:17:30. The end did not wait for it. Nobody knows who \
         launched it. Cost: unknown.",
    ];
    for (n, said) in said.iter().enumerate() {
        assert_eq!(tip(&text, n), *said);
    }
    let most = "Each agent is below the one that launched it, and also works while it waits for one of its own. The \
        path is who the end was waiting for: most of all main (2m 00s), #3 Write the cases that nobody tests (1m 00s) \
        and #1 Look for the slow test (50 s). A name leads to its row in the table.";
    assert_eq!(about(&text, "timeline"), most);
    let marks = "Works Works in the background The path: the end waited for this agent Idle between messages Waiting \
        for the person A long wait, cut to fit 1 A message of the person begins a round";
    assert_eq!(legend(&text), marks);

    // Nobody knows who launched this one, and it was hollow all the same.
    one.by_agent[4].background = Some(true);
    one.by_agent[4].path_ms = 1000;
    let last = "#4 agent a4e5f6 Worked 40 s, from 10:16:50 to 10:17:30. The end waited 1 s for it. Nobody knows who \
        launched it, in the background. Cost: unknown.";
    assert_eq!(tip(&page(&one, &voice()), 4), last);
    // One that did nothing, and somebody who is not here.
    one.by_agent[4] = ByAgent {
        agent: "a4e5f6".to_owned(),
        number: 4,
        parent: Some("a0a0a0".to_owned()),
        cost: Cost { cost_usd: Some(0.0), ..Cost::default() },
        ..ByAgent::default()
    };
    let nothing = "#4 agent a4e5f6 It did nothing. Launched by agent a0a0a0. Cost: $0.00.";
    assert_eq!(tip(&page(&one, &voice()), 4), nothing);

    // Only what is there is in the legend.
    let alone = page(&hand(&[&[(0.0, 600.0)]], &[(0, 0.0, 600.0)], &[0.0]), &voice());
    let marks = "Works The path: the end waited for this agent 1 A message of the person begins a round";
    assert_eq!(legend(&alone), marks);
    assert_eq!(about(&alone, "timeline"), "Only the main agent worked. Its name leads to its row in the table.");
}

#[test]
fn two_agents_with_the_same_name_can_be_told_apart() {
    let mut one = shown();
    for at in [1, 2, 3] {
        one.by_agent[at].name =
            Some(format!("Look for whatever is slow in the import of the prices of all the shops {}", at / 2));
    }
    let text = page(&one, &voice());
    let begins = |text: &str, n: usize| text.starts_with(&format!("#{n} Look for whatever is slow in the import"));
    let table = cells(section(&text, "agents"));
    assert!((1..4).all(|n| begins(&tip(&text, n), n) && begins(&table[n][0], n)), "{text}");
    assert!(begins(&table[3][2], 2), "{table:?}");
    let path = cells(section(&text, "path"));
    let who: Vec<&str> = path.iter().map(|step| &step[2][..2]).collect();
    assert_eq!(who, ["ma", "#1", "ma", "#2", "#3", "#2", "ma", "no", "ma"]);
    assert!(about(&text, "timeline").contains("(2m 00s), #3 Look") && tip(&text, 3).contains("Launched by #2 Look"));
}

#[test]
fn a_page_of_a_huge_session_is_not_huge() {
    let size = |one: &Shown| page(one, &voice()).len();
    let rounds = size(&made(150, 200, |dice| 60_000 + dice * 300));
    assert!(rounds < 1_500_000, "{rounds}");
    // 200,000 stretches of one agent, each one in the path, with a wait after each.
    let mut one = shown();
    let spans: Vec<(u64, u64)> = (0..200_000).map(|n| (START + n * 2000, START + n * 2000 + 1000 + n % 7)).collect();
    one.whole.ended = Utc(spans.last().unwrap().1);
    let name = "\"".repeat(200);
    one.path = spans
        .iter()
        .map(|span| PathPiece { agent: "a1b2c3".to_owned(), started: Utc(span.0), ms: span.1 - span.0 })
        .collect();
    one.by_round =
        (1..=100_000).map(|n| ByRound { n, started: Utc(START + 2000 * n as u64), ..ByRound::default() }).collect();
    one.by_agent[1] = ByAgent { name: Some(name), stretches: spans.len(), spans, ..one.by_agent[1].clone() };
    let text = page(&one, &voice());
    assert!(text.len() < 5_000_000, "{}", text.len());
    // What is not there is counted.
    let said = words(&text);
    for rest in ["and 195,000 more", " shorter pieces, ", " shorter waits, ", "And 95,000 rounds that worked less."] {
        assert!(said.contains(rest), "{rest}");
    }
}

#[test]
fn thousands_of_waits_leave_room_for_whoever_worked() {
    // 6,000 messages, each one with a second of work and then nine of nothing.
    let from = |n: usize| 10.0 * n as f64;
    let work: Vec<(f64, f64)> = (0..6000).map(|n| (from(n), from(n) + 1.0)).collect();
    let path: Vec<(usize, f64, f64)> = work.iter().map(|(from, until)| (0, *from, *until)).collect();
    let text = page(&hand(&[&work], &path, &(0..6000).map(from).collect::<Vec<_>>()), &voice());
    let there = section(&text, "path");
    let rows = cells(there);
    let of = |who: &str| rows.iter().filter(|row| row[2].starts_with(who)).count();
    assert_eq!((rows.len(), of("main"), of("nobody")), (10_000, 5000, 5000));
    let said = words(there);
    for part in [
        "The path, piece by piece. When",
        "The 5,000 longest of its 6,000 pieces and the 5,000 longest of its 5,999 waits, one after another",
        "And 1,000 shorter pieces, 16m 40s in all.",
        "And 999 shorter waits, 2h 30m in all.",
    ] {
        assert!(said.contains(part), "{part}");
    }
    assert!(words(section(&text, "rounds")).contains("The 5,000 longest of its 6,000 rounds, one after another"));

    // If all of them are there, it says so.
    let text = page(&made(10, 60, |dice| 60_000 + dice), &voice());
    let said = words(section(&text, "path"));
    assert!(said.contains("piece by piece, without holes. When"), "{said}");
    let rows = cells(section(&text, "path")).len();
    assert!(said.contains(&format!("All its {rows} pieces, one after another")), "{said}");
    assert!(words(section(&text, "rounds")).contains("All its 60 rounds, one after another"));
}

#[test]
fn the_work_before_the_person_wrote_is_below_the_rounds() {
    let mut one = shown();
    one.by_round.remove(0);
    let last = |text: &str| every(section(text, "rounds"), "<p class=\"quiet\">", "</p>").pop().unwrap().to_owned();
    let why = "3m 20s of work and 13 requests are of no round: the person had not written yet.";
    assert_eq!(last(&page(&one, &voice())), why);
}

/// Where a browser may be.
fn browser() -> Option<PathBuf> {
    if let Some(said) = std::env::var_os("CHROME") {
        return Some(said.into());
    }
    let folders: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"]
        .iter()
        .flat_map(|name| folders.iter().map(move |folder| folder.join(name)))
        .chain([Path::new("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome").to_owned()])
        .find(|path| path.is_file())
}

/// Opens everything that is folded in each frame, and says what sticks out of it and which words are over others.
const LOOK: &str = r#"onload = () => {
  const found = [];
  for (const frame of document.querySelectorAll("iframe")) {
    const page = frame.contentDocument, wide = frame.clientWidth, say = (what) => found.push(`${frame.title}: ${what}`);
    if (!page.querySelector("footer")) say("it is not whole");
    page.querySelectorAll("details").forEach((one) => { one.open = true; });
    const all = page.documentElement.scrollWidth;
    if (all > wide) say(`the page takes ${all}`);
    for (const one of page.querySelectorAll("body *")) {
      if (one.closest(".scroll, .skip, .hidden, .tip, svg")) continue;
      const box = one.getBoundingClientRect();
      const out = box.width && (box.right > wide + 1 || box.left < -1);
      if (out) say(`${one.tagName}.${one.className} goes from ${box.left} to ${box.right}`);
    }
    // Tables with many numbers go to the side inside of their box. The path has few, and a name is never cut.
    for (const one of page.querySelectorAll(".narrow[aria-labelledby=path], .data tbody th, .data tbody td")) {
      if (one.scrollWidth > one.clientWidth + 1) say(`${one.className || one.tagName} takes ${one.scrollWidth} of ${one.clientWidth}`);
    }
    const head = [...page.querySelectorAll(".head text")].map((one) => [one.textContent, one.getBoundingClientRect()]);
    const texts = head.filter(([, box]) => box.width);
    if (page.querySelector(".head") && !texts.length) say("nothing is written above the drawing");
    texts.forEach(([a, p], n) => {
      if (p.left < 0 || p.right > wide) say(`"${a}" is cut`);
      texts.slice(n + 1).forEach(([b, q]) => {
        const beside = p.right <= q.left || q.right <= p.left, below = Math.abs(p.top - q.top) > 8;
        if (!beside && !below) say(`"${a}" is over "${b}"`);
      });
    });
  }
  document.body.textContent = `found ${JSON.stringify(found.slice(0, 20))} end`;
}"#;

/// The box to see only the path, the paper and the keyboard: what a page does when somebody uses it.
const USE: &str = r##"onload = () => {
  const found = [], seen = (all) => all.filter((one) => one.checkVisibility()).length;
  for (const frame of document.querySelectorAll("iframe")) {
    const page = frame.contentDocument, view = frame.contentWindow, say = (what) => found.push(`${frame.title}: ${what}`);
    const all = (what) => [...page.querySelectorAll(what)], rows = all(".lanes tbody tr, .wide tbody tr");
    const off = rows.filter((one) => one.classList.contains("off")), box = page.querySelector("#only");
    if (box) {
      box.click();
      if (seen(off) || seen(rows) !== rows.length - off.length || !off.length) say("the box does not hide what it says");
    }
    // Back with the keyboard, from the last link to the first one: nothing is over any of them, and there is a line around
    // it. In the drawing its words are there, and nobody else's.
    const stops = all("main a, main summary").filter((one) => one.checkVisibility()).slice(-400).reverse();
    for (const one of stops) {
      one.focus({ focusVisible: true });
      const line = one.getClientRects()[0], name = one.textContent.slice(0, 30);
      for (const x of [line.left + 2, line.left + Math.min(line.width, 100) - 2]) {
        const over = page.elementFromPoint(x, line.top + line.height / 2);
        if (!over || !(one.contains(over) || over.contains(one))) say(`"${name}" is below ${over?.tagName}`);
      }
      if (view.getComputedStyle(one).outlineStyle === "none") say(`nobody sees that the keyboard is at "${name}"`);
      const tips = all(".tip").filter((tip) => tip.getBoundingClientRect().width > 1);
      const own = one.closest(".lanes tr")?.querySelector(".tip");
      if (tips.length !== (own ? 1 : 0) || (own && tips[0] !== own)) say(`"${name}" shows the words of ${tips.length} rows`);
    }
    page.activeElement.blur();
    // On paper: the same rules as if this was the paper, of somebody who has all in dark. The box is still ticked.
    const paper = (rules) => {
      for (const rule of rules) {
        const kind = (one) => /\bscreen\b/.test(one) ? "not all" : /\bprint\b|scheme: dark/.test(one) ? "all" : one;
        if (rule.media) rule.media.mediaText = rule.media.mediaText.split(",").map(kind).join();
        if (rule.cssRules) paper(rule.cssRules);
      }
    };
    for (const sheet of page.styleSheets) paper(sheet.cssRules);
    if (seen(rows) !== rows.length) say(`there are ${seen(rows)} of ${rows.length} rows on paper`);
    const folded = all("details > :not(summary)");
    if (seen(folded) !== folded.length) say("something is folded on paper");
    if (seen(all(".tip, .only, .skip"))) say("on paper there is something to use");
    if (view.getComputedStyle(page.documentElement).colorScheme !== "light") say("the paper is dark");
  }
  document.body.textContent = `found ${JSON.stringify(found.slice(0, 20))} end`;
}"##;

/// Opens each page in frames that are so wide, and says what this script found in them. Nothing, if there is no browser.
fn found(folder: &Path, pages: &[(String, PathBuf)], wide: &[u32], script: &str) -> Option<String> {
    let Some(program) = browser() else {
        eprintln!("skipped: there is no Chrome or Chromium here");
        return None;
    };
    let mut frames = String::new();
    for (name, file) in pages {
        for wide in wide {
            let title = format!("title=\"{name} at {wide}\" width=\"{wide}\" height=\"900\"");
            frames += &format!("<iframe {title} src=\"file://{}\"></iframe>\n", file.display());
        }
    }
    let file = folder.join("frames.html");
    let style = "<style>iframe { border: 0; }</style>";
    std::fs::write(&file, format!("<!DOCTYPE html>\n{style}\n{frames}<script>{script}</script>\n")).unwrap();
    let output = Command::new(program)
        .args(["--headless=new", "--no-sandbox", "--disable-gpu", "--no-first-run", "--disable-dev-shm-usage"])
        .args(["--disable-background-networking", "--hide-scrollbars", "--allow-file-access-from-files", "--dump-dom"])
        .arg(format!("--user-data-dir={}", folder.join("profile").display()))
        .arg(format!("file://{}", file.display()))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    let found = said.split_once("found ").and_then(|(_, rest)| rest.split_once(" end")).map(|(found, _)| found);
    Some(found.unwrap_or_else(|| panic!("{said}")).to_owned())
}

/// Leaves these pages in a folder.
fn written(folder: &Path, pages: Vec<(&str, String)>) -> Vec<(String, PathBuf)> {
    std::fs::create_dir_all(folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    let write = |(name, text): (&str, String)| {
        let file = folder.join(format!("{name}.html"));
        std::fs::write(&file, text).unwrap();
        (name.to_owned(), file)
    };
    pages.into_iter().map(write).collect()
}

#[test]
fn it_fits_in_a_telephone() {
    let folder = tempfile::tempdir().unwrap();
    let mut pages: Vec<(&str, String)> =
        sessions().into_iter().map(|(name, one)| (name, page(&one, &voice()))).collect();
    let mut hidden = shown();
    Numbers::of(vec!["shop".to_owned()]).shown(&mut hidden);
    pages.push(("no-names", page(&hidden, &Voice { names: false, ..voice() })));
    // The pages stay for whoever wants to look at them.
    let pages = written(&std::env::var_os("CC_PAST_PAGES").map_or(folder.path().join("pages"), PathBuf::from), pages);
    // Two telephones, a tablet, the narrowest screen where the widest table does not scroll, and a wide one.
    if let Some(found) = found(folder.path(), &pages, &[320, 390, 820, 1360, 1600], LOOK) {
        assert_eq!(found, "[]");
    }
}

#[test]
fn the_box_the_paper_and_the_keyboard() {
    let folder = tempfile::tempdir().unwrap();
    let pages = [("shown", shown()), ("large", large())].map(|(name, one)| (name, page(&one, &voice()))).to_vec();
    let pages = written(&folder.path().join("pages"), pages);
    if let Some(found) = found(folder.path(), &pages, &[390, 1000, 1360], USE) {
        assert_eq!(found, "[]");
    }
}
