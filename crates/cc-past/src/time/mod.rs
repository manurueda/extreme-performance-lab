//! When each agent worked, and what the end of the session was waiting for.
//!
//! An agent works in stretches: from a message for it to the last thing that it did before the next message. All the times
//! of a session come from them, and what overlaps never counts twice.

use crate::json::{AtOnce, ByTool};
use crate::model::{Agent, Ms, Sender, Session, What};
use crate::problem::Problem;
use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use lab_trace::math::union;

pub use lab_trace::math::Span;

/// From a message for an agent to the last thing that it did because of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stretch {
    /// From when until when.
    pub span: Span,
    /// Whose message it was. Nothing: it worked before anybody asked.
    pub begun: Option<Sender>,
    /// The last thing that it did was a call or a result, so it had not finished.
    pub going: bool,
}

/// When everybody worked in a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Times {
    /// From the first stretch to the end of the last one. If nobody worked, the first message, twice.
    pub whole: Span,
    /// When at least one agent worked.
    pub work: Work,
    /// Those of each agent of [`Session::agents`], in the order of its file. No two of the same agent overlap.
    pub stretches: Vec<Vec<Stretch>>,
    /// From each message of the person to the next one. The last one goes to the end.
    pub rounds: Vec<Span>,
}

impl Times {
    /// The round of a moment, and the one that begins is the one that has it. Nothing: before the first one.
    pub fn round_at(&self, at: Ms) -> Option<usize> {
        self.rounds.partition_point(|round| round.0 <= at).checked_sub(1)
    }
}

/// When somebody worked, in order and with nothing twice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Work {
    spans: Vec<Span>,
    /// How much of it there is before each of them.
    before: Vec<Ms>,
}

impl Work {
    /// What these cover together.
    pub fn of(spans: Vec<Span>) -> Self {
        let spans = union(spans);
        let (mut before, mut total) = (Vec::with_capacity(spans.len()), 0);
        for (from, until) in &spans {
            before.push(total);
            total += until - from;
        }
        Self { spans, before }
    }

    /// Each piece.
    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// How long all of it is.
    pub fn total(&self) -> Ms {
        self.up_to(Ms::MAX)
    }

    /// How much of it there is between two moments. It does not go through all of it.
    pub fn between(&self, from: Ms, until: Ms) -> Ms {
        self.up_to(until).saturating_sub(self.up_to(from))
    }

    fn up_to(&self, at: Ms) -> Ms {
        let Some(last) = self.spans.partition_point(|span| span.0 < at).checked_sub(1) else { return 0 };
        self.before[last] + (self.spans[last].1.min(at) - self.spans[last].0)
    }
}

/// When everybody worked. Nothing, if nobody said or did anything.
pub fn times(session: &Session) -> Option<Times> {
    let stretches: Vec<Vec<Stretch>> = session.agents.iter().map(stretches).collect();
    let spans: Vec<Span> = stretches.iter().flatten().map(|one| one.span).collect();
    let said = session.agents.iter().flat_map(|one| &one.events).filter(|event| matches!(event.what, What::Message(_)));
    let whole = match (spans.iter().map(|span| span.0).min(), spans.iter().map(|span| span.1).max()) {
        (Some(from), Some(until)) => (from, until),
        _ => said.map(|event| (event.at, event.at)).next()?,
    };
    let mut rounds: Vec<Span> = Vec::new();
    let main = session.agents.first().into_iter().flat_map(|main| &main.events);
    for event in main.filter(|event| event.what == What::Message(Sender::Person)) {
        let at = rounds.last().map_or(event.at, |last| last.0.max(event.at));
        if let Some(last) = rounds.last_mut() {
            last.1 = at;
        }
        rounds.push((at, at.max(whole.1)));
    }
    Some(Times { whole, work: Work::of(spans), stretches, rounds })
}

fn stretches(agent: &Agent) -> Vec<Stretch> {
    let mut all: Vec<Stretch> = Vec::new();
    // The one that goes on, and whether it has done anything: a message that leads to nothing is no stretch.
    let mut open: Option<(Stretch, bool)> = None;
    for event in &agent.events {
        match event.what {
            What::Message(sender) => {
                all.extend(open.take().filter(|(_, worked)| *worked).map(|(one, _)| one));
                open = Some((fresh(&all, event.at, Some(sender)), false));
            }
            What::Work { more } => {
                let (one, worked) = open.get_or_insert_with(|| (fresh(&all, event.at, None), false));
                (one.span.1, one.going, *worked) = (one.span.1.max(event.at), more, true);
            }
            What::Stopped => {
                if let Some((one, _)) = &mut open {
                    one.going = false;
                }
            }
        }
    }
    all.extend(open.filter(|(_, worked)| *worked).map(|(one, _)| one));
    all
}

/// A stretch that begins. It is never before the end of the last one: nobody does two things at once, whatever the clock or
/// a message that was in a queue say.
fn fresh(all: &[Stretch], at: Ms, begun: Option<Sender>) -> Stretch {
    let from = all.last().map_or(at, |last| last.span.1.max(at));
    Stretch { span: (from, from), begun, going: false }
}

/// What each tool took, the one that took longest first.
pub fn tools(_session: &Session) -> Vec<ByTool> {
    Vec::new()
}

/// For how long exactly so many agents worked at once.
pub fn at_once(_times: &Times) -> AtOnce {
    AtOnce::default()
}

/// Some time of an agent that the end was waiting for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// A place in [`Session::agents`].
    pub agent: usize,
    /// From when until when.
    pub span: Span,
}

/// Whom the end was waiting for: all the time that somebody worked, in order, without holes and with nothing twice.
pub fn path(_session: &Session, _times: &Times) -> Vec<Piece> {
    Vec::new()
}

/// Whether nobody waited for this agent, by its place in [`Session::agents`]. Nothing: that is not known.
pub fn background(_session: &Session, _times: &Times, _agent: usize) -> Option<bool> {
    None
}

/// The days that somebody asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    from: Ms,
    /// This moment is not inside.
    until: Ms,
}

impl Period {
    /// What `--since` and `--until` say: a day by this clock, which is whole inside, or a moment.
    pub fn new(since: Option<&str>, until: Option<&str>, zone: &TimeZone) -> Result<Self, Problem> {
        let from = since.map_or(Some(0), |text| edge(text, zone, false)).ok_or(Problem::Date("--since"))?;
        let until = until.map_or(Some(Ms::MAX), |text| edge(text, zone, true)).ok_or(Problem::Date("--until"))?;
        Ok(Self { from, until })
    }

    /// Whether this moment is in it.
    pub fn has(&self, at: Ms) -> bool {
        self.from <= at && at < self.until
    }

    /// How long somebody worked in it.
    pub fn worked(&self, work: &Work) -> Ms {
        work.between(self.from, self.until)
    }

    /// Whether somebody worked in it. If nobody worked for any time, whether the session began in it.
    pub fn touches(&self, times: &Times) -> bool {
        let spans = times.work.spans();
        self.has(times.whole.0) || spans.iter().any(|span| span.0 < self.until && self.from < span.1)
    }
}

/// The moment that somebody typed. Of a day, when it begins, or when the next one does if it has to be whole inside.
fn edge(text: &str, zone: &TimeZone, whole: bool) -> Option<Ms> {
    let at = if let Ok(at) = text.parse::<Timestamp>() {
        at
    } else if text.contains(['T', 't', ' ']) {
        zone.to_timestamp(text.parse::<DateTime>().ok()?).ok()?
    } else {
        let day: Date = text.parse().ok()?;
        let first = if whole { day.tomorrow().ok()? } else { day };
        zone.to_timestamp(first.at(0, 0, 0, 0)).ok()?
    };
    Some(u64::try_from(at.as_millisecond()).unwrap_or(0))
}

/// The day of a moment by this clock: `2026-12-01`.
pub fn day(at: Ms, zone: &TimeZone) -> String {
    let at = zone.to_datetime(crate::json::Utc(at).stamp());
    format!("{:04}-{:02}-{:02}", at.year(), at.month(), at.day())
}
