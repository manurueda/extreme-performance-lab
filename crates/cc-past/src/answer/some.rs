//! Which sessions somebody wants, read and ready to be added up: what `list` and `cost` have in common.
//!
//! A session that goes on with another one begins with a copy of it, and what both have counts once. Whose it is has to be
//! the same whatever somebody asks for, or the parts would not add up to the whole. So all the sessions are read, also those
//! of other projects, and only when each request has its place does anybody look at the project, the days and the limit.

use super::Asked;
use super::list::said;
use crate::json::Listed;
use crate::model::{Request, Session, Unread};
use crate::money::{Copied, Prices, once, share_out};
use crate::read::{Found, Past};
use crate::time::{Period, Span, Work, times};
use std::collections::BTreeSet;

/// The sessions that somebody wants.
pub(super) struct Chosen {
    /// The newest one first.
    pub(super) all: Vec<One>,
    /// How many are older than those, and were left out by the limit.
    pub(super) older: usize,
    /// What cannot be read of these, and of those that nobody can tell what they are.
    pub(super) unread: Vec<Unread>,
}

/// One of them, with what it takes to add it to others.
pub(super) struct One {
    /// All of it, also what it copied.
    pub(super) listed: Listed,
    /// When somebody worked in it. What it copied is there too: a union has it once.
    pub(super) work: Work,
    /// In the order of [`Session::agents`].
    pub(super) agents: Vec<Side>,
    /// The requests that it has and are not in `agents`, because they are of another session.
    pub(super) copied: Vec<Copied>,
    /// It is of the project that somebody wants.
    wanted: bool,
    /// Somebody worked in it in the period, whether that is a copy or not.
    touches: bool,
}

/// An agent of a session.
pub(super) struct Side {
    /// Its type.
    pub(super) kind: Option<String>,
    /// Not all of its file could be read.
    pub(super) unread: bool,
    /// Its requests that count for this session, each one once.
    pub(super) requests: Vec<Request>,
}

impl One {
    fn of(session: Session, wanted: bool, asked: &Asked, prices: &Prices) -> Option<Self> {
        let times = times(&session)?;
        let listed = said(&session, &times, &once(&session), prices);
        let touches = asked.period.touches(&times);
        let agents = session.agents.into_iter();
        let agents = agents.map(|one| Side { kind: one.kind, unread: one.unread, requests: one.requests }).collect();
        Some(Self { listed, work: times.work, agents, copied: Vec::new(), wanted, touches })
    }

    /// The requests that count for it, of all of its agents.
    pub(super) fn requests(&self) -> impl Iterator<Item = &Request> {
        self.agents.iter().flat_map(|one| &one.requests)
    }

    /// Whether it did something in this period that is not a copy. `all`: every session, in the order of [`Copied::from`].
    fn did_something(&self, period: &Period, all: &[Self]) -> bool {
        if self.copied.is_empty() || crate::broken(162) {
            return self.touches;
        }
        if self.requests().any(|one| period.has(one.at)) && !crate::broken(163) {
            return true;
        }
        // It may have worked without asking the model. That is what is not in those that it copied from.
        let from: BTreeSet<usize> = self.copied.iter().map(|one| one.from).collect();
        let mut spans: Vec<Span> = from.into_iter().flat_map(|one| all[one].work.spans()).copied().collect();
        let theirs = period.worked(&Work::of(spans.clone()));
        spans.extend(self.work.spans());
        period.worked(&Work::of(spans)) > theirs && !crate::broken(164)
    }
}

/// Reads the sessions, and leaves those that somebody wants.
pub(super) fn some(past: &Past, asked: &Asked, prices: &Prices) -> Chosen {
    let part = asked.project.as_ref().map(|part| part.to_lowercase());
    // Nothing: nobody can tell.
    let wants = |project: Option<&str>| match &part {
        None => Some(true),
        Some(part) => project.map(|name| {
            if crate::broken(165) { name.contains(part.as_str()) } else { name.to_lowercase().contains(part.as_str()) }
        }),
    };
    let found: Vec<&Found> = past.sessions().iter().collect();
    let read = past.each(&found, |session| {
        let wanted = wants(session.project.as_deref());
        let files = session.unread.clone();
        let one = One::of(session, wanted == Some(true), asked, prices);
        // If nobody can tell what is in it, or of which project it is, whoever asks has to know that it is there.
        let unknown =
            (wanted.is_none() && !crate::broken(166)) || (one.is_none() && wanted == Some(true) && !crate::broken(167));
        (one, if unknown { files } else { Vec::new() })
    });
    let (mut all, mut unread) = (Vec::new(), Vec::new());
    for (one, files) in read {
        all.extend(one);
        unread.extend(files);
    }
    // If two end at once, one of them is always the first: by its id, and then by its folder, which is how they were found.
    all.sort_by(|a: &One, b: &One| {
        let end = |one: &One| if crate::broken(168) { one.listed.started } else { one.listed.ended };
        (end(a), &a.listed.session).cmp(&(end(b), &b.listed.session))
    });
    let copied = share_out(all.iter_mut().map(|one| one.agents.iter_mut().map(|side| &mut side.requests)));
    if !crate::broken(169) {
        all.iter_mut().zip(copied).for_each(|(one, copied)| one.copied = copied);
    }
    // Without days, a session is there even if it only has a copy.
    let days = asked.some_days();
    let stays: Vec<bool> =
        all.iter().map(|one| one.wanted && (!days || one.did_something(&asked.period, &all))).collect();
    let mut stays = stays.into_iter();
    all.retain(|_| stays.next() == Some(true));
    all.sort_by(|a, b| {
        let newest = if crate::broken(170) {
            b.listed.ended.cmp(&a.listed.ended)
        } else {
            (b.listed.started, b.listed.ended).cmp(&(a.listed.started, a.listed.ended))
        };
        newest.then_with(|| {
            if crate::broken(171) {
                b.listed.session.cmp(&a.listed.session)
            } else {
                a.listed.session.cmp(&b.listed.session)
            }
        })
    });
    let older = asked.limit.map_or(0, |limit| all.len().saturating_sub(limit));
    all.truncate(all.len() - older);
    if !crate::broken(172) {
        unread.extend(all.iter().flat_map(|one| one.listed.unread.iter().cloned()));
    }
    Chosen { all, older, unread }
}

/// The sessions of which there is nothing but files that cannot be read. They are in no list, but nobody can say that a
/// total is whole without them.
pub(crate) fn lost(sessions: &[Listed], unread: &[Unread]) -> Vec<Listed> {
    let mut all: Vec<Listed> = Vec::new();
    for file in unread.iter().filter(|file| !sessions.iter().any(|one| one.unread.contains(file)) || crate::broken(173))
    {
        match all.last_mut() {
            Some(last) if last.session == file.session => last.unread.push(file.clone()),
            _ => all.push(Listed { session: file.session.clone(), unread: vec![file.clone()], ..Listed::default() }),
        }
    }
    all
}
