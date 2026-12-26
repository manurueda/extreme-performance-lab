//! The answers, just as `--json` says them: here the sessions are read, chosen, put in order and added up.
//!
//! A session is always shown whole, with what it copied from the one that it goes on with. Only what adds up several of them
//! counts each thing once.

use crate::json::{By, Compared, Cost, Difference, Group, Listed, Shown, Utc};
use crate::model::{Ms, Request, Session, Unread};
use crate::money::{Prices, once};
use crate::read::{Found, Past};
use crate::time::{Period, Span, Work, at_once, day, times};
use jiff::tz::TimeZone;
use std::collections::{BTreeMap, HashSet};

/// Which sessions somebody wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// Those of the projects with this in their name, in capitals or not.
    pub project: Option<String>,
    /// Those that did something in it that is not a copy. Whatever adds up several of them counts only what is in it.
    pub period: Period,
    /// The newest ones, and so many at most.
    pub limit: Option<usize>,
}

/// What `list` says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listing {
    /// The newest one first.
    pub sessions: Vec<Listed>,
    /// How many more are older than those, and were left out by the limit.
    pub older: usize,
    /// How many there are in the folder, whatever somebody wants.
    pub there: usize,
    /// When at least one of these sessions worked in that period: what overlaps, and what one copied from another, is there
    /// once.
    pub working_ms: Ms,
    /// What they cost together in that period, with each request once. It is what `cost` says of all of them.
    pub cost: Cost,
    /// What cannot be read of these sessions, and of those that nobody can tell what they are.
    pub unread: Vec<Unread>,
}

/// What `cost` says.
#[derive(Debug, Clone, PartialEq)]
pub struct Costs {
    /// The days from the last one to the first one. The others from the dearest to the cheapest, and then by name.
    pub groups: Vec<Group>,
    /// All of them together, with each session once. It has no key, and in it is all that cannot be read.
    pub all: Group,
    /// The sessions that were added up, for what is missing in them.
    pub sessions: Vec<Listed>,
    /// How many there are in the folder, whatever somebody wants.
    pub there: usize,
    /// What cannot be read of these sessions, and of those that nobody can tell what they are.
    pub unread: Vec<Unread>,
}

/// A session of a list, with what it takes to add it to others.
struct One {
    listed: Listed,
    spans: Vec<Span>,
    /// Each one once, with the type of the agent that made it.
    requests: Vec<(Option<String>, Request)>,
}

/// The sessions, the newest one first.
pub fn list(past: &Past, asked: &Asked, prices: &Prices) -> Listing {
    let (all, older, unread) = some(past, asked, prices);
    let work = Work::of(all.iter().flat_map(|one| one.spans.iter().copied()).collect());
    let cost = prices.cost(together(&all, &asked.period).into_iter().map(|(_, _, request)| request));
    let sessions = all.into_iter().map(|one| one.listed).collect();
    Listing { sessions, older, there: past.sessions().len(), working_ms: asked.period.worked(&work), cost, unread }
}

/// The sessions that somebody wants, the newest one first, how many are older than those, and what cannot be read.
fn some(past: &Past, asked: &Asked, prices: &Prices) -> (Vec<One>, usize, Vec<Unread>) {
    let some: Vec<&Found> = past.sessions().iter().collect();
    let read = past.each(&some, |session| {
        let Some((listed, times)) = listed(&session, prices).zip(times(&session)) else {
            return (None, session.unread);
        };
        if !asked.period.touches(&times) {
            return (None, Vec::new());
        }
        match (&asked.project, &listed.project) {
            (Some(_), None) => return (None, session.unread),
            (Some(part), Some(name)) if !name.to_lowercase().contains(&part.to_lowercase()) => {
                return (None, Vec::new());
            }
            _ => {}
        }
        let requests = once(&session).into_iter();
        let requests = requests.map(|(agent, one)| (session.agents[agent].kind.clone(), one.clone())).collect();
        (Some(One { listed, spans: times.work.spans().to_vec(), requests }), Vec::new())
    });
    let (mut all, mut unread) = (Vec::new(), Vec::new());
    for (one, files) in read {
        all.extend(one);
        unread.extend(files);
    }
    all.sort_by(|a: &One, b: &One| {
        let newest = (b.listed.started, b.listed.ended).cmp(&(a.listed.started, a.listed.ended));
        newest.then_with(|| a.listed.session.cmp(&b.listed.session))
    });
    let older = asked.limit.map_or(0, |limit| all.len().saturating_sub(limit));
    all.truncate(all.len() - older);
    unread.extend(all.iter().flat_map(|one| one.listed.unread.clone()));
    (all, older, unread)
}

/// The requests of several sessions in a period, each one once, with its session and the type of its agent. It is of the
/// session that ended first, because a copy goes on after.
fn together<'a>(some: &'a [One], period: &Period) -> Vec<(&'a Listed, Option<&'a str>, &'a Request)> {
    let mut some: Vec<&One> = some.iter().collect();
    some.sort_by(|a, b| (a.listed.ended, &a.listed.session).cmp(&(b.listed.ended, &b.listed.session)));
    let (mut seen, mut all) = (HashSet::new(), Vec::new());
    for one in some {
        for (kind, request) in &one.requests {
            if seen.insert(&request.id) && period.has(request.at) {
                all.push((&one.listed, kind.as_deref(), request));
            }
        }
    }
    all
}

/// The money and the tokens of the sessions, in groups. Only the requests of the period count.
pub fn costs(past: &Past, asked: &Asked, by: By, prices: &Prices, zone: &TimeZone) -> Costs {
    let (all, _, unread) = some(past, asked, prices);
    let requests = together(&all, &asked.period);
    let mut groups: BTreeMap<Option<String>, Vec<(&Listed, &Request)>> = BTreeMap::new();
    for (session, kind, request) in &requests {
        let key = match by {
            By::Day => Some(day(request.at, zone)),
            By::Project => session.project.clone(),
            By::Model => Some(request.model.to_string()),
            By::Agent => kind.map(str::to_owned),
        };
        groups.entry(key).or_default().push((session, request));
    }
    let group = |key, some: &[(&Listed, &Request)]| {
        let sessions: BTreeMap<&str, &Listed> = some.iter().map(|(one, _)| (one.session.as_str(), *one)).collect();
        Group {
            by,
            key,
            sessions: sessions.len(),
            requests: some.len(),
            tokens: some.iter().map(|(_, request)| request.tokens).sum(),
            cost: prices.cost(some.iter().map(|(_, request)| *request)),
            unread: sessions.values().flat_map(|one| one.unread.clone()).collect(),
        }
    };
    let whole: Vec<(&Listed, &Request)> = requests.iter().map(|(session, _, request)| (*session, *request)).collect();
    let whole = Group { sessions: all.len(), unread: unread.clone(), ..group(None, &whole) };
    let mut groups: Vec<Group> = groups.into_iter().map(|(key, some)| group(key, &some)).collect();
    if by == By::Day {
        groups.reverse();
    }
    let sessions = all.into_iter().map(|one| one.listed).collect();
    Costs { groups, all: whole, sessions, there: past.sessions().len(), unread }
}

/// A session, as a list says it. Nothing, if nobody said or did anything in it.
pub fn listed(session: &Session, prices: &Prices) -> Option<Listed> {
    let times = times(session)?;
    let requests = once(session);
    let (started, ended) = times.whole;
    let (elapsed_ms, working_ms) = (ended - started, times.work.total());
    Some(Listed {
        session: session.id.clone(),
        project: session.project.clone(),
        started: Utc(started),
        ended: Utc(ended),
        elapsed_ms,
        working_ms,
        waiting_ms: elapsed_ms - working_ms,
        rounds: times.rounds.len(),
        agents: session.agents.len().saturating_sub(1),
        most_at_once: at_once(&times).most,
        requests: requests.len(),
        tokens: requests.iter().map(|(_, request)| request.tokens).sum(),
        cost: prices.cost(requests.iter().map(|(_, request)| *request)),
        broken_lines: session.broken,
        unread: session.unread.clone(),
    })
}

/// A session from the inside. Nothing, if nobody said or did anything in it.
pub fn show(session: &Session, prices: &Prices) -> Option<Shown> {
    use crate::json::{ByAgent, ByRound, PathPiece};
    let times = times(session)?;
    let pieces = crate::time::path(session, &times);
    let mut by_agent = Vec::new();
    for (number, agent) in session.agents.iter().enumerate() {
        let spans: Vec<Span> = times.stretches[number].iter().map(|one| one.span).collect();
        by_agent.push(ByAgent {
            agent: agent.id.clone(),
            number,
            name: agent.name.clone(),
            kind: agent.kind.clone(),
            parent: agent.parent.clone(),
            background: crate::time::background(session, &times, number),
            effort: agent.effort.clone(),
            models: agent
                .requests
                .iter()
                .map(|one| one.model.to_string())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            started: spans.first().map(|one| Utc(one.0)),
            ended: spans.last().map(|one| Utc(one.1)),
            stretches: spans.len(),
            working_ms: spans.iter().map(|one| one.1 - one.0).sum(),
            path_ms: pieces.iter().filter(|one| one.agent == number).map(|one| one.span.1 - one.span.0).sum(),
            requests: agent.requests.len(),
            cost: prices.cost(&agent.requests),
            unread: agent.unread,
            tools: agent.calls.len(),
            spans,
            ..ByAgent::default()
        });
    }
    let requests = once(session);
    let round = |(n, (from, until)): (usize, &Span)| {
        let own: Vec<&Request> =
            requests.iter().map(|(_, one)| *one).filter(|one| times.round_at(one.at) == Some(n)).collect();
        ByRound {
            n: n + 1,
            started: Utc(*from),
            ended: Utc(*until),
            working_ms: times.work.between(*from, *until),
            requests: own.len(),
            cost: prices.cost(own),
            ..ByRound::default()
        }
    };
    Some(Shown {
        whole: listed(session, prices)?,
        by_round: times.rounds.iter().enumerate().map(round).collect(),
        by_agent,
        by_tool: crate::time::tools(session),
        at_once: at_once(&times),
        path: pieces
            .iter()
            .map(|one| PathPiece {
                agent: session.agents[one.agent].id.clone(),
                started: Utc(one.span.0),
                ms: one.span.1 - one.span.0,
            })
            .collect(),
    })
}

/// Two sessions, one beside the other.
pub fn compare(a: Listed, b: Listed) -> Compared {
    Compared { a, b, difference: Difference::default() }
}
