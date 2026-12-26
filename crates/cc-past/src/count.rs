//! From [`crate::facts`] to the numbers of [`crate::answer`]. Only arithmetic: no disk, no clock, no environment.
//!
//! - `stretch`: when somebody worked, how many at once, and which rounds there were.
//! - `path`: who the end was waiting for.
//! - `prices`: what the requests cost.
//! - `inside`: agent by agent and tool by tool.
//! - `spent`: several sessions together.

mod inside;
mod path;
mod prices;
mod spent;
mod stretch;

pub use prices::Prices;
pub use spent::{Spent, cost};

use crate::answer::{Compared, Cost, Days, Difference, Numbers, Row, Shown};
use crate::facts::Session;
use jiff::tz::TimeZone;
use prices::Bill;
use stretch::{Clock, first_known, outside, stretches};

/// What `list` says of a session.
pub fn row(session: &Session, prices: &Prices) -> Row {
    row_by(session, &Clock::of(session), prices)
}

/// What `show` says of a session. Its row is the same that [`row()`] gives.
pub fn show(session: &Session, prices: &Prices) -> Shown {
    let clock = Clock::of(session);
    let row = row_by(session, &clock, prices);
    Shown {
        by_round: stretch::by_round(session, &clock, prices),
        by_agent: inside::by_agent(session, &clock, prices),
        by_tool: inside::by_tool(session),
        at_once: stretch::at_once(&clock, row.numbers.waiting_ms),
        path: path::path(session, &clock),
        row,
    }
}

fn row_by(session: &Session, clock: &Clock, prices: &Prices) -> Row {
    let mut bill = Bill::default();
    session.agents.iter().flat_map(|agent| &agent.requests).for_each(|request| bill.add(request));
    let untimed = session.agents.iter().zip(&clock.stretches).map(|(agent, stretches)| {
        let moments = agent.requests.iter().map(|request| request.at);
        outside(stretches, moments)
    });
    let (elapsed_ms, working_ms) = (clock.elapsed_ms(), clock.working_ms());
    Row {
        session: session.id.clone(),
        project: session.project.clone(),
        started: clock.started,
        ended: clock.ended,
        numbers: Numbers {
            elapsed_ms,
            working_ms,
            waiting_ms: elapsed_ms - working_ms,
            rounds: stretch::person(session).count() as i64,
            agents: session.agents.len().saturating_sub(1) as i64,
            requests: bill.requests(),
            tokens: bill.tokens(),
            broken_lines: session.broken_lines,
            unread_files: session.unread_files,
            untimed_requests: untimed.sum(),
        },
        cost: bill.cost(prices),
    }
}

/// Whether a session has something of these days: a stretch or a request. If it has neither at all, when it started.
pub fn on(session: &Session, days: Days, zone: &TimeZone) -> bool {
    if days == Days::default() {
        return true;
    }
    let mut nothing = true;
    for agent in &session.agents {
        for span in stretches(&agent.marks) {
            nothing = false;
            let (first, last) = (span.start().day(zone), span.end().day(zone));
            // It can go over all of these days without starting or ending in one.
            if days.since.is_none_or(|since| since <= last) && days.until.is_none_or(|until| first <= until) {
                return true;
            }
        }
        for request in &agent.requests {
            nothing = false;
            if days.has(request.at.day(zone)) {
                return true;
            }
        }
    }
    nothing && first_known(&session.agents).is_some_and(|started| days.has(started.day(zone)))
}

/// Two sessions and the second one less the first.
pub fn compare(a: Row, b: Row) -> Compared {
    let (x, y) = (&a.numbers, &b.numbers);
    let numbers = Numbers {
        elapsed_ms: y.elapsed_ms - x.elapsed_ms,
        working_ms: y.working_ms - x.working_ms,
        waiting_ms: y.waiting_ms - x.waiting_ms,
        rounds: y.rounds - x.rounds,
        agents: y.agents - x.agents,
        requests: y.requests - x.requests,
        tokens: y.tokens - x.tokens,
        broken_lines: y.broken_lines - x.broken_lines,
        unread_files: y.unread_files - x.unread_files,
        untimed_requests: y.untimed_requests - x.untimed_requests,
    };
    let less = |a: &Cost, b: &Cost| Some(b.cost_usd? - a.cost_usd?);
    let difference = Difference {
        numbers,
        cost_usd: less(&a.cost, &b.cost),
        cost_known_usd: b.cost.cost_known_usd - a.cost.cost_known_usd,
    };
    Compared { a, b, difference }
}
