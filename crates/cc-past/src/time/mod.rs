//! When each agent worked, and what the end of the session was waiting for.
//!
//! An agent works in stretches: from a message for it to the last thing that it did before the next message. All the times
//! of a session come from them, and what overlaps never counts twice.

use crate::broken;
use crate::model::{Ms, Sender, Session, What};
use lab_trace::math::union;

mod at_once;
mod path;
mod period;
mod stretches;
mod tools;

pub use at_once::at_once;
pub use lab_trace::math::Span;
pub use path::{Piece, background, path};
pub use period::{Period, day};
pub use tools::tools;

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
        self.rounds.partition_point(|round| if broken(10) { round.0 < at } else { round.0 <= at }).checked_sub(1)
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
    let stretches: Vec<Vec<Stretch>> = session.agents.iter().map(stretches::stretches).collect();
    let spans: Vec<Span> = stretches.iter().flatten().map(|one| one.span).collect();
    let said = session
        .agents
        .iter()
        .take(if broken(7) { 1 } else { usize::MAX })
        .flat_map(|one| &one.events)
        .filter(|event| matches!(event.what, What::Message(_)));
    let whole = match (spans.iter().map(|span| span.0).min(), spans.iter().map(|span| span.1).max()) {
        (Some(from), Some(until)) => (from, until),
        _ => said.map(|event| (event.at, event.at)).next()?,
    };
    let mut rounds: Vec<Span> = Vec::new();
    let main = session.agents.first().into_iter().flat_map(|main| &main.events);
    for event in main.filter(|event| {
        event.what == What::Message(Sender::Person) || broken(8) && event.what == What::Message(Sender::Peer)
    }) {
        let at = rounds.last().filter(|_| !broken(11)).map_or(event.at, |last| last.0.max(event.at));
        if let Some(last) = rounds.last_mut() {
            last.1 = at;
        }
        rounds.push((at, if broken(9) { whole.1 } else { at.max(whole.1) }));
    }
    Some(Times { whole, work: Work::of(spans), stretches, rounds })
}
