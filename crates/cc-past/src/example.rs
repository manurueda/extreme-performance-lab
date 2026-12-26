//! Two sessions that somebody made up, and what has to come out of them. The tests of every part use them.
//!
//! In [`session`], by the seconds since its first message:
//!
//! - The main one works from 0 to 45, from 100 to 106 and from 131 to 135. The message at 140 provokes nothing.
//! - It launches `a1` (10.1 to 19.8) and `b2` (10.2 to 39.9) at once, and waits for both. `b2` launches `d4` (14.1 to
//!   29.9), and waits for it.
//! - It launches `c3` in the background (103.1 to 125), that gets another message later (128 to 130).
//!
//! [`resumed`] begins with a copy of the main one, without its agents, and goes on a day later with a model that has no
//! price.
//!
//! The numbers of [`shown`], [`resumed_shown`], [`compared`] and [`costs`] were worked out by hand, and the prices are
//! made up too. The files in `tests/common/mod.rs` say the same as the facts.

use crate::answer::{
    AgentRow, AtOnce, By, Compared, Cost, Difference, Group, Numbers, Round, Row, Shown, Step, ToolRow,
};
use crate::facts::What::{self, Answered, Wrote};
use crate::facts::{Agent, Call, MAIN, Mark, Moment, Parent, Request, Session, Span, Tokens};
use std::collections::BTreeMap;

/// The id of [`session`].
pub const SESSION: &str = "5f3c0000-0000-4000-8000-0000000000e1";
/// The id of [`resumed`].
pub const RESUMED: &str = "9a7b0000-0000-4000-8000-0000000000f2";
/// A model with a price.
pub const OPUS: &str = "claude-opus-5-6";
/// Another one.
pub const HAIKU: &str = "claude-haiku-5-5";
/// A model without a price.
pub const NEXT: &str = "claude-next-1";
/// A day, in milliseconds.
pub const DAY: i64 = 86_400_000;

/// A file with the prices.
pub const PRICES: &str = "\
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-haiku-5-5]
input = 1
output = 5
cache_read = 0.1
cache_write_5m = 1.25
cache_write_1h = 2
";

const PERSON: What = What::Message { person: true };
const OTHER: What = What::Message { person: false };

/// So many milliseconds after the first message, that is of 2026-12-01 at 10:00 UTC.
pub fn at(ms: i64) -> Moment {
    Moment(1_796_119_200_000 + ms)
}

fn marks(all: &[(i64, What)]) -> Vec<Mark> {
    all.iter().map(|&(ms, what)| Mark { at: at(ms), what }).collect()
}

fn tokens(all: [i64; 5]) -> Tokens {
    let [input, output, cache_read, cache_write_5m, cache_write_1h] = all;
    Tokens { input, output, cache_read, cache_write_5m, cache_write_1h }
}

fn request(id: &str, ms: i64, model: &str, all: [i64; 5]) -> Request {
    Request { id: id.to_owned(), at: at(ms), model: model.into(), tokens: tokens(all) }
}

fn call(id: &str, tool: &str, ms: i64, ended: Option<i64>, failed: bool) -> Call {
    Call { id: id.to_owned(), tool: tool.into(), at: at(ms), ended: ended.map(at), failed }
}

/// The main agent of both sessions.
fn main_agent() -> Agent {
    Agent {
        effort: Some("medium".to_owned()),
        marks: marks(&[
            (0, PERSON),
            (1_200, Wrote),
            (4_000, Wrote),
            (5_000, Wrote),
            (8_000, Answered),
            (10_000, Wrote),
            (10_000, Wrote),
            (20_000, Answered),
            (40_000, Answered),
            (45_000, Wrote),
            (100_000, PERSON),
            (103_000, Wrote),
            (103_100, Answered),
            (106_000, Wrote),
            (131_000, OTHER),
            (133_000, Wrote),
            (135_000, Wrote),
            (140_000, PERSON),
        ]),
        requests: vec![
            request("msg_01", 1_200, OPUS, [12, 340, 18_000, 400, 500]),
            request("msg_02", 10_000, OPUS, [10, 200, 20_000, 1_000, 0]),
            request("msg_03", 45_000, OPUS, [10, 500, 21_000, 1_000, 0]),
            request("msg_04", 103_000, OPUS, [10, 100, 22_000, 2_000, 0]),
            request("msg_05", 106_000, OPUS, [10, 50, 24_000, 0, 0]),
            request("msg_06", 135_000, OPUS, [10, 300, 24_000, 500, 0]),
        ],
        calls: vec![
            call("toolu_01", "Bash", 5_000, Some(8_000), true),
            call("toolu_02", "Agent", 10_000, Some(20_000), false),
            call("toolu_03", "Agent", 10_000, Some(40_000), false),
            call("toolu_04", "Agent", 103_000, Some(103_100), false),
        ],
        ..Agent::default()
    }
}

/// An agent that has done nothing yet.
fn agent(id: &str, name: &str, kind: &str, parent: Parent, launched_by: &str, effort: &str) -> Agent {
    Agent {
        id: Some(id.to_owned()),
        name: Some(name.to_owned()),
        kind: Some(kind.to_owned()),
        parent,
        launched_by: Some(launched_by.to_owned()),
        effort: Some(effort.to_owned()),
        ..Agent::default()
    }
}

/// A session with four agents, and one of them inside of another. Two of its lines are broken.
pub fn session() -> Session {
    let a1 = Agent {
        marks: marks(&[(10_100, OTHER), (12_000, Wrote), (13_000, Answered), (19_800, Wrote)]),
        requests: vec![
            request("msg_a1", 12_000, HAIKU, [100, 200, 0, 8_000, 0]),
            request("msg_a2", 19_800, HAIKU, [10, 400, 8_000, 0, 0]),
        ],
        calls: vec![call("toolu_a1", "Read", 12_000, Some(13_000), false)],
        ..agent("a1", "Look for the slow test", "general-purpose", Parent::Main, "toolu_02", "low")
    };
    let b2 = Agent {
        marks: marks(&[(10_200, OTHER), (14_000, Wrote), (30_000, Answered), (39_900, Wrote)]),
        requests: vec![
            request("msg_b1", 14_000, OPUS, [10, 100, 0, 0, 10_000]),
            request("msg_b2", 39_900, OPUS, [10, 600, 10_000, 0, 0]),
        ],
        calls: vec![call("toolu_b1", "Agent", 14_000, Some(30_000), false)],
        ..agent("b2", "Read the tests", "Explore", Parent::Main, "toolu_03", "medium")
    };
    let d4 = Agent {
        marks: marks(&[(14_100, OTHER), (16_000, Wrote), (26_000, Answered), (29_900, Wrote)]),
        requests: vec![
            request("msg_d1", 16_000, OPUS, [10, 50, 10_000, 0, 0]),
            request("msg_d2", 29_900, OPUS, [10, 250, 10_000, 0, 0]),
        ],
        calls: vec![call("toolu_d1", "Bash", 16_000, Some(26_000), false)],
        ..agent("d4", "Count the tests", "general-purpose", Parent::Agent("b2".to_owned()), "toolu_b1", "medium")
    };
    let c3 = Agent {
        marks: marks(&[(103_100, OTHER), (110_000, Wrote), (125_000, Wrote), (128_000, OTHER), (130_000, Wrote)]),
        requests: vec![
            request("msg_c1", 110_000, OPUS, [10, 100, 0, 10_000, 0]),
            request("msg_c2", 125_000, OPUS, [10, 1_000, 10_000, 0, 0]),
            request("msg_c3", 130_000, OPUS, [10, 30, 11_000, 0, 0]),
        ],
        calls: vec![call("toolu_c1", "Bash", 110_000, None, false)],
        ..agent("c3", "Write the notes", "general-purpose", Parent::Main, "toolu_04", "medium")
    };
    Session {
        id: SESSION.to_owned(),
        project: Some("shop".to_owned()),
        agents: vec![main_agent(), a1, b2, d4, c3],
        broken_lines: 2,
        unread_files: 0,
    }
}

/// The same main agent in a new session, that goes on a day later.
pub fn resumed() -> Session {
    let mut main = main_agent();
    main.marks.extend(marks(&[(DAY, PERSON), (DAY + 5_000, Wrote)]));
    main.requests.push(request("msg_07", DAY + 5_000, NEXT, [10, 100, 30_000, 0, 0]));
    Session {
        id: RESUMED.to_owned(),
        project: Some("shop".to_owned()),
        agents: vec![main],
        broken_lines: 0,
        unread_files: 0,
    }
}

fn known(usd: f64) -> Cost {
    Cost { cost_usd: Some(usd), cost_known_usd: usd, no_price: Vec::new() }
}

/// What it costs with something of [`NEXT`].
fn unknown(known: f64) -> Cost {
    Cost { cost_usd: None, cost_known_usd: known, no_price: vec![NEXT.to_owned()] }
}

/// A row of `by_agent`. The numbers are how long it worked, its requests and its tools.
fn worked(agent: &Agent, model: &str, spans: &[(i64, i64)], numbers: [i64; 3], all: [i64; 5], usd: f64) -> AgentRow {
    let [working_ms, requests, tools] = numbers;
    AgentRow {
        agent: agent.called().to_owned(),
        name: agent.name.clone(),
        kind: agent.of_type().map(str::to_owned),
        parent: agent.parent.called().map(str::to_owned),
        effort: agent.effort.clone(),
        models: vec![model.to_owned()],
        started: spans.first().map(|&(from, _)| at(from)),
        ended: spans.last().map(|&(_, to)| at(to)),
        spans: spans.iter().map(|&(from, to)| Span::new(at(from), at(to))).collect(),
        working_ms,
        requests,
        tokens: tokens(all),
        cost: known(usd),
        tools,
    }
}

fn round(n: usize, from: i64, to: i64, working_ms: i64, requests: i64, cost: Cost) -> Round {
    Round { n, started: at(from), ended: at(to), working_ms, requests, cost }
}

fn tool(tool: &str, [calls, failed, unfinished]: [i64; 3], [total_ms, longest_ms, busy_ms]: [i64; 3]) -> ToolRow {
    ToolRow { tool: tool.to_owned(), calls, failed, unfinished, total_ms, longest_ms, busy_ms }
}

fn step(agent: &str, from: i64, ms: i64) -> Step {
    Step { agent: agent.to_owned(), started: at(from), ms }
}

/// What `show` says of [`session`] with [`PRICES`].
pub fn shown() -> Shown {
    let agents = session().agents;
    let main = [(0, 45_000), (100_000, 106_000), (131_000, 135_000)];
    let c3 = [(103_100, 125_000), (128_000, 130_000)];
    Shown {
        row: Row {
            session: SESSION.to_owned(),
            project: Some("shop".to_owned()),
            started: Some(at(0)),
            ended: Some(at(135_000)),
            numbers: Numbers {
                elapsed_ms: 135_000,
                working_ms: 76_000,
                waiting_ms: 59_000,
                rounds: 3,
                agents: 4,
                requests: 15,
                tokens: tokens([242, 4_220, 188_000, 22_900, 10_500]),
                broken_lines: 2,
                unread_files: 0,
                untimed_requests: 0,
            },
            cost: known(0.281338),
        },
        by_round: vec![
            round(1, 0, 100_000, 45_000, 9, known(0.168798)),
            round(2, 100_000, 140_000, 31_000, 6, known(0.11254)),
            round(3, 140_000, 140_000, 0, 0, known(0.0)),
        ],
        by_agent: vec![
            worked(&agents[0], OPUS, &main, [55_000, 6, 4], [62, 1_490, 129_000, 4_900, 500], 0.084348),
            worked(&agents[1], HAIKU, &[(10_100, 19_800)], [9_700, 2, 1], [110, 600, 8_000, 8_000, 0], 0.01391),
            worked(&agents[2], OPUS, &[(10_200, 39_900)], [29_700, 2, 1], [20, 700, 10_000, 0, 10_000], 0.09608),
            worked(&agents[3], OPUS, &[(14_100, 29_900)], [15_800, 2, 1], [20, 300, 20_000, 0, 0], 0.01008),
            worked(&agents[4], OPUS, &c3, [23_900, 3, 1], [30, 1_130, 21_000, 10_000, 0], 0.07692),
        ],
        by_tool: vec![
            tool("Agent", [4, 0, 0], [56_100, 30_000, 30_100]),
            tool("Bash", [3, 1, 1], [13_000, 10_000, 13_000]),
            tool("Read", [1, 0, 0], [1_000, 1_000, 1_000]),
        ],
        at_once: AtOnce {
            most: 4,
            ms: BTreeMap::from([(0, 59_000), (1, 43_300), (2, 13_000), (3, 14_000), (4, 5_700)]),
        },
        path: vec![
            step(MAIN, 0, 10_000),
            step("b2", 10_000, 4_000),
            step("d4", 14_000, 16_000),
            step("b2", 30_000, 10_000),
            step(MAIN, 40_000, 5_000),
            step(MAIN, 100_000, 6_000),
            step("c3", 106_000, 19_000),
            step("c3", 128_000, 2_000),
            step(MAIN, 131_000, 4_000),
        ],
    }
}

/// What `list` says of [`resumed`] with [`PRICES`]. What it copied is in it.
pub fn resumed_row() -> Row {
    Row {
        session: RESUMED.to_owned(),
        project: Some("shop".to_owned()),
        started: Some(at(0)),
        ended: Some(at(DAY + 5_000)),
        numbers: Numbers {
            elapsed_ms: 86_405_000,
            working_ms: 60_000,
            waiting_ms: 86_345_000,
            rounds: 4,
            agents: 0,
            requests: 7,
            tokens: tokens([72, 1_590, 159_000, 4_900, 500]),
            broken_lines: 0,
            unread_files: 0,
            untimed_requests: 0,
        },
        cost: unknown(0.084348),
    }
}

/// What `show` says of [`resumed`] with [`PRICES`].
pub fn resumed_shown() -> Shown {
    let work = [(0, 45_000), (100_000, 106_000), (131_000, 135_000), (DAY, DAY + 5_000)];
    let row = resumed_row();
    let main = AgentRow {
        models: vec![OPUS.to_owned(), NEXT.to_owned()],
        ended: row.ended,
        spans: work.iter().map(|&(from, to)| Span::new(at(from), at(to))).collect(),
        working_ms: 60_000,
        requests: 7,
        tokens: row.numbers.tokens,
        cost: row.cost.clone(),
        ..shown().by_agent.remove(0)
    };
    Shown {
        row,
        by_round: vec![
            round(1, 0, 100_000, 45_000, 3, known(0.048728)),
            round(2, 100_000, 140_000, 10_000, 3, known(0.03562)),
            round(3, 140_000, DAY, 0, 0, known(0.0)),
            round(4, DAY, DAY + 5_000, 5_000, 1, unknown(0.0)),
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

/// What `compare` says of [`session`] and [`resumed`], in this order.
pub fn compared() -> Compared {
    let numbers = Numbers {
        elapsed_ms: 86_270_000,
        working_ms: -16_000,
        waiting_ms: 86_286_000,
        rounds: 1,
        agents: -4,
        requests: -8,
        tokens: tokens([-170, -2_630, -29_000, -18_000, -10_000]),
        broken_lines: -2,
        unread_files: 0,
        untimed_requests: 0,
    };
    let difference = Difference { numbers, cost_usd: None, cost_known_usd: -0.19699 };
    Compared { a: shown().row, b: resumed_row(), difference }
}

/// What `cost` says of both sessions together, with the days of UTC. What [`resumed`] copied counts once, for
/// [`session`].
pub fn costs(by: By) -> Vec<Group> {
    let group = |key: &str, sessions, requests, all, cost| Group {
        by,
        key: Some(key.to_owned()),
        sessions,
        requests,
        tokens: tokens(all),
        cost,
    };
    let (first, second) = ([242, 4_220, 188_000, 22_900, 10_500], [10, 100, 30_000, 0, 0]);
    match by {
        By::Day => {
            vec![group("2026-12-02", 1, 1, second, unknown(0.0)), group("2026-12-01", 1, 15, first, known(0.281338))]
        }
        By::Project => vec![group("shop", 2, 16, [252, 4_320, 218_000, 22_900, 10_500], unknown(0.281338))],
        By::Model => vec![
            group(OPUS, 1, 13, [132, 3_620, 180_000, 14_900, 10_500], known(0.267428)),
            group(HAIKU, 1, 2, [110, 600, 8_000, 8_000, 0], known(0.01391)),
            group(NEXT, 1, 1, second, unknown(0.0)),
        ],
        By::Agent => vec![
            group("general-purpose", 1, 7, [160, 2_030, 49_000, 18_000, 0], known(0.10091)),
            group("Explore", 1, 2, [20, 700, 10_000, 0, 10_000], known(0.09608)),
            group(MAIN, 2, 7, [72, 1_590, 159_000, 4_900, 500], unknown(0.084348)),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} and {b}");
    }

    #[test]
    fn the_parts_of_the_example_add_up() {
        let shown = shown();
        let (numbers, cost) = (shown.row.numbers, shown.row.cost.cost_known_usd);
        assert_eq!(numbers.elapsed_ms, numbers.working_ms + numbers.waiting_ms);
        assert_eq!(shown.at_once.ms.values().sum::<i64>(), numbers.elapsed_ms);
        assert_eq!(shown.at_once.ms[&0], numbers.waiting_ms);
        assert_eq!(shown.path.iter().map(|step| step.ms).sum::<i64>(), numbers.working_ms);
        assert_eq!(shown.by_round.iter().map(|round| round.working_ms).sum::<i64>(), numbers.working_ms);
        assert_eq!(shown.by_round.iter().map(|round| round.requests).sum::<i64>(), numbers.requests);
        assert_eq!(shown.by_agent.iter().map(|agent| agent.requests).sum::<i64>(), numbers.requests);
        assert_eq!(shown.by_agent.iter().map(|agent| agent.tokens).sum::<Tokens>(), numbers.tokens);
        near(shown.by_round.iter().map(|round| round.cost.cost_known_usd).sum(), cost);
        near(shown.by_agent.iter().map(|agent| agent.cost.cost_known_usd).sum(), cost);
        for agent in &shown.by_agent {
            assert_eq!(agent.spans.iter().map(|span| span.ms()).sum::<i64>(), agent.working_ms, "{}", agent.agent);
        }
        for (session, tokens) in [(session(), numbers.tokens), (resumed(), resumed_row().numbers.tokens)] {
            let asked = session.agents.iter().flat_map(|agent| &agent.requests);
            assert_eq!(asked.map(|request| request.tokens).sum::<Tokens>(), tokens, "{}", session.id);
        }
        for by in [By::Day, By::Project, By::Model, By::Agent] {
            let groups = costs(by);
            assert_eq!(groups.iter().map(|group| group.requests).sum::<i64>(), 16, "{by:?}");
            near(groups.iter().map(|group| group.cost.cost_known_usd).sum(), cost);
        }
    }
}
