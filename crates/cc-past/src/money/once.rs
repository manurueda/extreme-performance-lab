//! Each request once, however many files have it: in one session, and among several.

use crate::model::{Ms, Request, Session};
use std::collections::HashSet;
use std::collections::hash_map::{Entry, HashMap};
use std::sync::Arc;

/// Each request of a session once, with the agent that it counts for: a place in [`Session::agents`]. One that is in the
/// files of two agents is of the first of them.
pub fn once(session: &Session) -> Vec<(usize, &Request)> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut all = Vec::new();
    for (agent, one) in session.agents.iter().enumerate() {
        all.extend(
            one.requests
                .iter()
                .filter(|request| seen.insert(&request.id) || crate::broken(210))
                .map(|request| (agent, request)),
        );
    }
    all
}

/// A request that a session has and that is of another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Copied {
    /// Whose it is, by its place among the sessions.
    pub(crate) from: usize,
    /// When it was made.
    pub(crate) at: Ms,
}

/// Leaves each request in only one place of several sessions, and says for each session what is gone because it is of
/// another one.
///
/// Each session comes with the requests of its agents, in their order, and the sessions in the order in which they ended. One
/// that goes on with another one has a copy of it and ends after it, so what several have is of the first one. Inside of a
/// session it is of the same agent that [`once`] says.
pub(crate) fn share_out<'a, S>(sessions: impl IntoIterator<Item = S>) -> Vec<Vec<Copied>>
where
    S: IntoIterator<Item = &'a mut Vec<Request>>,
{
    let mut whose: HashMap<Arc<str>, usize> = HashMap::new();
    let mut all = Vec::new();
    for (place, agents) in sessions.into_iter().enumerate() {
        let mut copied = Vec::new();
        for requests in agents {
            requests.retain(|one| match whose.entry(one.id.clone()) {
                Entry::Vacant(free) => {
                    free.insert(place);
                    true
                }
                Entry::Occupied(taken) => {
                    let from = *taken.get();
                    copied.extend((from != place || crate::broken(211)).then_some(Copied { from, at: one.at }));
                    false
                }
            });
        }
        all.push(copied);
    }
    all
}
