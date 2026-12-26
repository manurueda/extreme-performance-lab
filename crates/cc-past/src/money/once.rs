//! Each request once, however many files have it.

use crate::model::{Request, Session};
use std::collections::HashSet;

/// Each request of a session once, with the agent that it counts for: a place in [`Session::agents`]. One that is in the
/// files of two agents is of the first of them.
pub fn once(session: &Session) -> Vec<(usize, &Request)> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut all = Vec::new();
    for (agent, one) in session.agents.iter().enumerate() {
        all.extend(one.requests.iter().filter(|request| seen.insert(&request.id)).map(|request| (agent, request)));
    }
    all
}
