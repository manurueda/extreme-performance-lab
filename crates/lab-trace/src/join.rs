//! Says which things of different channels are the same one, when no name says it.
//!
//! Two are the same if they are of one kind, no channel saw both, nothing that they say is in conflict, and they begin
//! and end nearly together. The nearest are joined first, and each one says how it was joined.

use crate::thing::{Channel, Judge, Sight, Thing, Things};
use crate::timeline::{Kind, Who};
use lab_core::AgentId;
use lab_core::event::{Source, Usage};
use std::collections::{BTreeMap, BTreeSet};

/// How far apart two sources can say that the same thing happened: a line that waits in a pipe, a hook that starts.
pub(crate) const NEAR: u64 = 2_000_000_000;

/// How many neighbours in time we compare each one with.
const NEIGHBOURS: usize = 64;

const BY_TIME: &str = "no name in common: the same kind of thing, by whom, and when";

/// What kind of name it is, so that two names of one kind are two things: `req_1` and `req_2`, but not `msg_1`.
fn family(id: &str) -> &str {
    id.split_once([':', '_', '/']).map_or("", |(family, _)| family)
}

fn names_differ(a: &Thing, b: &Thing) -> bool {
    a.ids.iter().any(|x| b.ids.iter().any(|y| family(x) == family(y)))
}

fn differ<T: PartialEq>(a: Option<T>, b: Option<T>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a != b)
}

fn far(a: Option<u64>, b: Option<u64>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a.abs_diff(b) > NEAR)
}

fn front(thing: &Thing) -> Option<(u64, u64, u64)> {
    let usage = thing.best(|s| s.usage)?;
    // Not what was written: the stream has something else there.
    (usage.all_input() > 0).then_some((usage.input, usage.cache_read, usage.cache_write))
}

/// The telemetry can hide the names of what is not Claude Code's own.
fn names_of_kind(kind: Kind, thing: &Thing) -> Option<String> {
    let name = thing.name()?;
    let hidden = match kind {
        Kind::Tool => name == "mcp_tool" || name.starts_with("mcp__"),
        Kind::Agent => name == "custom",
        _ => false,
    };
    (!hidden).then_some(name)
}

/// How far apart they are, if they can be the same.
fn apart(kind: Kind, a: &Thing, b: &Thing) -> Option<u64> {
    if a.sights.keys().any(|channel| b.sights.contains_key(channel)) || names_differ(a, b) {
        return None;
    }
    if kind != Kind::Agent && differ(a.who(), b.who()) {
        return None;
    }
    if differ(names_of_kind(kind, a), names_of_kind(kind, b)) || differ(front(a), front(b)) {
        return None;
    }
    let (begins, ends) = ((a.begins(), b.begins()), (a.ends(), b.ends()));
    // Who sees each try says when the last one began, and the others say when the first one did.
    let tried_again = kind == Kind::Request && [a, b].iter().any(|t| t.best(|s| s.attempts).is_some_and(|n| n > 1));
    if (!tried_again && far(begins.0, begins.1)) || far(ends.0, ends.1) {
        return None;
    }
    let gap = |(x, y): (Option<u64>, Option<u64>)| Some(x?.abs_diff(y?));
    let apart = match (gap(begins), gap(ends)) {
        (_, Some(y)) if tried_again => y,
        (Some(x), Some(y)) => x.midpoint(y),
        (x, y) => x.or(y)?,
    };
    // The same tokens in front of the model are hardly by chance.
    Some(if front(a).is_some() && front(a) == front(b) { apart / 4 } else { apart })
}

/// Joins the things of one kind that have no name in common.
pub(crate) fn unite(things: &mut Things, kind: Kind) {
    let channels: BTreeSet<Channel> = things.of(kind).flat_map(|(_, t)| t.sights.keys().copied()).collect();
    if channels.len() < 2 {
        return;
    }
    let mut pairs: BTreeSet<(u64, usize, usize)> = BTreeSet::new();
    let marks: [fn(&Thing) -> Option<u64>; 2] = [Thing::begins, Thing::ends];
    for mark in marks {
        let mut line: Vec<(u64, usize)> = things.of(kind).filter_map(|(i, t)| Some((mark(t)?, i))).collect();
        line.sort_unstable();
        for (n, &(at, i)) in line.iter().enumerate() {
            for &(other, j) in line[n + 1..].iter().take(NEIGHBOURS).take_while(|(other, _)| other - at <= NEAR) {
                debug_assert!(other >= at);
                if let (Some(a), Some(b)) = (things.get(i), things.get(j))
                    && let Some(distance) = apart(kind, a, b)
                {
                    pairs.insert((distance, i.min(j), i.max(j)));
                }
            }
        }
    }
    for (_, i, j) in pairs {
        let (i, j) = (things.now(i), things.now(j));
        let same =
            i != j && matches!((things.get(i), things.get(j)), (Some(a), Some(b)) if apart(kind, a, b).is_some());
        if same {
            things.join(i, j, BY_TIME);
        }
    }
}

/// Gives the tries that failed, when nobody says of which request they were, to the request that they were tries of: the
/// one that was going on, or the next one to end.
pub(crate) fn attach_failures(things: &mut Things) {
    let mut lost: Vec<(u64, u64, usize)> = things
        .of(Kind::Request)
        .filter(|(_, t)| t.only_failures())
        .filter_map(|(i, t)| t.failed_between().map(|(first, last)| (last, first, i)))
        .collect();
    lost.sort_unstable();
    for (last, first, i) in lost {
        let i = things.now(i);
        let Some(mine) = things.get(i).filter(|t| t.only_failures()) else { continue };
        let gave_up = mine.gave_up();
        let tries = mine.sights.values().map(|s| s.failures.len()).max().unwrap_or(0) as u32;
        let good = |j: usize, other: &Thing| {
            // The provider gives each try a name of its own.
            if j == i || differ(mine.who(), other.who()) || (!mine.by_provider() && names_differ(mine, other)) {
                return None;
            }
            let end = other.ends().or(other.failed_between().filter(|_| other.ended_badly()).map(|(_, last)| last));
            // One that only failed too can only be the end of what we have.
            let begin = other.sights.values().filter_map(Sight::begins).min();
            let next_try = mine.by_provider() && other.by_provider();
            if next_try && begin.or(other.failed_between().map(|f| f.0)).is_some_and(|begin| begin < last) {
                return None;
            }
            if other.only_failures() && !next_try {
                let twice = other.sights.keys().any(|c| mine.sights.contains_key(c));
                if !other.gave_up() || (gave_up && (twice || far(end, Some(last)))) {
                    return None;
                }
            }
            let before = begin.is_none_or(|begin| begin <= first.saturating_add(NEAR / 40)) || next_try;
            let after = end.is_none_or(|end| last <= end.saturating_add(NEAR / 40));
            let failed = other.best(|s| s.ok) != Some(true);
            if !before || !after || (gave_up && !failed) {
                return None;
            }
            // How many tries nobody has told the story of.
            let told = other.sights.values().map(|s| s.failures.len()).max().unwrap_or(0) as u32;
            let all = other.best(|s| s.attempts.max(s.failures.iter().filter_map(|f| f.attempt).max())).unwrap_or(1);
            let missing = all.saturating_sub(1).saturating_sub(told) >= tries.max(1);
            Some((!missing, end.unwrap_or(u64::MAX), j))
        };
        let best = things.of(Kind::Request).filter_map(|(j, other)| good(j, other)).min();
        if let Some((_, _, j)) = best {
            things.forget_answer(i);
            things.join(i, j, "tries that failed, of the request that went on then or ended next");
        }
    }
}

/// Forgets the failures that only a hook tells of, if somebody who tells of each request has none that fits. The hook only
/// knows that the turn ended with an error, and that can be an answer that the model refused or that had no room for its
/// end.
pub(crate) fn forget_echoes(things: &mut Things) {
    let tells = |source: Source| things.of(Kind::Request).any(|(_, t)| t.sights.keys().any(|c| c.source == source));
    let of_all = tells(Source::Otel) || tells(Source::Sim);
    // The stream does not say what subagents ask.
    let of_main = of_all || tells(Source::Cli);
    let echoes: Vec<usize> = things
        .of(Kind::Request)
        .filter(|(_, t)| t.ids.is_empty() && t.only_failures() && t.sights.keys().all(|c| c.source == Source::Hook))
        .filter(|(_, t)| if t.who() == Some(Who::Main) { of_main } else { of_all })
        .map(|(place, _)| place)
        .collect();
    for place in echoes {
        things.forget(place);
    }
}

/// From when until when, its name, which tool it is, and whose.
type UseOfTool = (u64, u64, String, Option<String>, Option<Who>);

/// Permissions that do not say for which use of a tool they are: the use of that tool that goes on then.
pub(crate) fn permissions_to_tools(things: &mut Things) {
    let nameless: Vec<usize> = things.of(Kind::Permission).filter(|(_, t)| t.ids.is_empty()).map(|(i, _)| i).collect();
    if nameless.is_empty() {
        return;
    }
    let mut taken: BTreeSet<String> = things.of(Kind::Permission).flat_map(|(_, t)| t.ids.iter().cloned()).collect();
    let mut tools: Vec<UseOfTool> = things
        .of(Kind::Tool)
        .filter_map(|(_, t)| {
            let id = t.ids.iter().find(|id| family(id) != "span").or(t.ids.first())?.clone();
            Some((t.begins()?, t.ends().unwrap_or(u64::MAX), id, t.name(), t.who()))
        })
        .collect();
    tools.sort_unstable_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    for place in nameless {
        let Some(mine) = things.get(place) else { continue };
        let Some(at) = mine.begins().or(mine.ends()) else { continue };
        let (name, who, channel) = (mine.name(), mine.who(), mine.sights.keys().next().copied());
        let until = tools.partition_point(|t| t.0 <= at.saturating_add(NEAR / 40));
        // The latest one that began, because the ones before it may already have their answer. But if several go on and
        // of one it is known that somebody had to be asked, it is that one, also if it has just ended: a hook that nobody
        // waits for writes down what it was asked when it gets to it.
        let fits = |t: &&UseOfTool| {
            t.3 == name && !differ(t.4.clone(), who.clone()) && !already(things, &taken, &t.2, channel)
        };
        let latest = || tools[..until].iter().rev().take(NEIGHBOURS).filter(fits);
        let found = latest()
            .find(|t| at <= t.1.saturating_add(NEAR) && was_asked(things, &t.2))
            .or_else(|| latest().find(|t| at <= t.1));
        if let Some(id) = found.map(|t| t.2.clone()) {
            taken.insert(id.clone());
            let named = things.named(Kind::Permission, &[id]);
            things.join(named, place, "the use of that tool that went on then");
        }
    }
}

/// Whether some source says that a person had to decide about this use of a tool, or whoever is in their place.
fn was_asked(things: &Things, tool: &str) -> bool {
    let permission = things.find(Kind::Permission, tool).and_then(|place| things.get(place));
    permission.and_then(Thing::judge).is_some_and(|by| matches!(by, Judge::Nobody | Judge::Hook | Judge::Person))
}

/// Whether this channel already told of a permission for this use of a tool.
fn already(things: &Things, taken: &BTreeSet<String>, tool: &str, channel: Option<Channel>) -> bool {
    taken.contains(tool)
        && things
            .find(Kind::Permission, tool)
            .and_then(|place| things.get(place))
            .is_some_and(|t| channel.is_some_and(|c| t.sights.contains_key(&c)))
}

/// Gives a name to the uses of tools that have none, so that others can say that they belong to them.
pub(crate) fn name_tools(things: &mut Things) {
    let nameless: Vec<usize> = things.of(Kind::Tool).filter(|(_, t)| t.ids.is_empty()).map(|(i, _)| i).collect();
    for place in nameless {
        things.name(place, &[format!("nameless{place}:tool")]);
    }
}

/// Puts the agents together: by their names, by the use of a tool that launched them, and by time. Then says the name
/// that each agent has from now on, by all the names that it had.
pub(crate) fn agents(things: &mut Things, launches: impl Fn(&str) -> bool) -> BTreeMap<String, AgentId> {
    // Who names an agent only by the tool that launched it says with that when it began, more or less.
    let hints: Vec<(usize, Channel, u64)> = things
        .of(Kind::Agent)
        .filter(|(_, t)| t.begins().is_none() && t.ends().is_none())
        .filter_map(|(i, t)| {
            let tool = t.ids.iter().find_map(|id| things.get(things.find(Kind::Tool, id)?))?;
            Some((i, *t.sights.keys().next_back()?, tool.begins()?))
        })
        .collect();
    let hinted: BTreeSet<usize> = hints.iter().map(|h| h.0).collect();
    let mut loose: Vec<(u64, usize)> = things
        .of(Kind::Agent)
        .filter(|(i, _)| !hinted.contains(i))
        .filter_map(|(i, t)| Some((t.begins()?, i)))
        .collect();
    loose.sort_unstable();
    for (hint, channel, at) in hints {
        let near = loose
            .iter()
            .filter(|(begin, _)| begin.abs_diff(at) <= NEAR)
            .filter(|(_, i)| {
                let other = things.get(*i);
                let mine = things.get(hint);
                matches!((mine, other), (Some(a), Some(b)) if !b.sights.contains_key(&channel) && !names_differ(a, b))
            })
            .min_by_key(|(begin, i)| (begin.abs_diff(at), *i));
        if let Some(&(_, i)) = near {
            things.join(hint, i, BY_TIME);
        }
    }
    unite(things, Kind::Agent);

    // What launched each one, if nobody said it: the use of the tool that was nearest.
    let linked = |things: &Things, t: &Thing| t.ids.iter().any(|id| things.find(Kind::Tool, id).is_some());
    let mut loose: Vec<(u64, usize)> = things
        .of(Kind::Agent)
        .filter(|(_, t)| !linked(things, t))
        .filter_map(|(i, t)| Some((t.begins()?, i)))
        .collect();
    let nameless: Vec<usize> =
        things.of(Kind::Agent).filter(|(_, t)| !linked(things, t) && t.begins().is_none()).map(|(i, _)| i).collect();
    loose.sort_unstable();
    let mut tools: Vec<(u64, String, bool)> = things
        .of(Kind::Tool)
        .filter(|(_, t)| t.name().is_some_and(|name| launches(&name)))
        .filter(|(_, t)| t.ids.iter().all(|id| things.find(Kind::Agent, id).is_none()))
        .filter_map(|(_, t)| {
            let id = t.ids.iter().find(|id| family(id) != "span").or(t.ids.first())?.clone();
            Some((t.begins().or(t.ends())?, id, t.best(|s| s.ok) == Some(false)))
        })
        .collect();
    tools.sort_unstable();
    for (at, i) in loose {
        let near = tools
            .iter()
            .enumerate()
            .filter(|(_, t)| t.0.abs_diff(at) <= NEAR)
            .min_by_key(|(n, t)| (t.0.abs_diff(at), *n));
        if let Some(n) = near.map(|(n, _)| n) {
            let (_, id, _) = tools.remove(n);
            let named = things.named(Kind::Agent, &[id]);
            things.join(i, named, "launched by the use of the tool that was nearest in time");
        }
    }
    // If agents without any time are left, the tools that are left can be theirs, and nobody can say which.
    let mut spare = nameless.len();
    for (_, id, failed) in tools {
        if failed {
            continue;
        }
        if spare > 0 {
            spare -= 1;
            continue;
        }
        let place = things.named(Kind::Agent, &[id]);
        things.join(place, place, "nobody saw the agent, only the use of the tool that launches one");
    }

    let mut names = BTreeMap::new();
    for (_, thing) in things.of(Kind::Agent) {
        // A name of its own before that of the tool that launched it.
        let own = thing.ids.iter().find(|id| things.find(Kind::Tool, id).is_none() && family(id) != "toolu");
        let Some(name) = own.or(thing.ids.first()) else { continue };
        for id in &thing.ids {
            names.insert(id.clone(), AgentId::new(name.clone()));
        }
    }
    names
}

/// The tokens that a request had, from whom we believe most, and whether what it wrote was really counted.
pub(crate) fn tokens(thing: &Thing) -> Option<(Usage, bool)> {
    let counted = thing.sights.iter().rev().filter(|(c, _)| c.counts_output()).find_map(|(_, s)| s.usage);
    counted.map(|usage| (usage, true)).or_else(|| Some((thing.best(|s| s.usage)?, false)))
}
