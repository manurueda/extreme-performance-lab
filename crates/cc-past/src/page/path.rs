//! The part of the path that belongs to each agent.

use super::scale::ms;
use crate::answer::Show;
use std::collections::HashMap;

/// For whom the end was waiting, agent by agent. Times are milliseconds, from when to when.
pub struct Path<'a> {
    all: HashMap<&'a str, Vec<(i64, i64)>>,
}

impl<'a> Path<'a> {
    /// That of a session.
    pub fn of(show: &'a Show) -> Self {
        let mut all: HashMap<&str, Vec<(i64, i64)>> = HashMap::new();
        for piece in &show.path {
            let from = ms(piece.started);
            all.entry(&piece.agent).or_default().push((from, from.saturating_add_unsigned(piece.ms)));
        }
        Self { all }
    }

    /// The pieces of this agent, in order.
    pub fn pieces(&self, agent: &str) -> &[(i64, i64)] {
        self.all.get(agent).map(Vec::as_slice).unwrap_or_default()
    }

    /// How much of the path this agent has from one moment to another.
    pub fn between(&self, agent: &str, from: i64, to: i64) -> u64 {
        let pieces = self.pieces(agent);
        let first = pieces.partition_point(|(_, end)| *end <= from);
        let inside = pieces[first..].iter().take_while(|(begin, _)| *begin < to);
        inside.map(|(begin, end)| to.min(*end).abs_diff(from.max(*begin))).sum()
    }

    /// How much of the path this agent has.
    pub fn total(&self, agent: &str) -> u64 {
        self.pieces(agent).iter().map(|(from, to)| to.abs_diff(*from)).sum()
    }
}
