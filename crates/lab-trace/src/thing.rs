//! One thing that happened, with what each one who saw it says of it.
//!
//! A request can be in the stream, in the telemetry and in the simulated provider. Here it is one [`Thing`] with three
//! [`Sight`]s, and whoever asks for a fact gets it from the one that we believe most.

use crate::timeline::{Kind, Who};
use lab_core::Observed;
use lab_core::event::{Source, Usage};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A source, or a part of one that tells the same things again. The last in this order is believed first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Channel {
    trust: u8,
    pub(crate) source: Source,
    part: Part,
}

/// The telemetry can say the same thing in an event and in a span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Part {
    /// The inside of a tool, which knows less than the tool.
    Inside,
    /// Events.
    Events,
    /// Spans, which have a beginning of their own.
    Spans,
}

impl Channel {
    pub(crate) fn new(source: Source, part: Part) -> Self {
        Self { trust: source.trust(), source, part }
    }

    /// Whether what it says of the tokens written is a count. The stream has something in its place. The transcript is
    /// written when the answer has ended, and has the count.
    pub(crate) fn counts_output(self) -> bool {
        self.source != Source::Cli
    }
}

/// Who decided about a permission. The last in this order says most: one source can call a decision that somebody took
/// `config`, and another one say who it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Judge {
    /// Claude Code by itself. If it said no, nobody says whether that was a rule or that nobody was there to say yes.
    Itself,
    /// A rule, or the mode.
    Rule,
    /// Nobody was there to say yes.
    Nobody,
    /// The classifier of the mode `auto`.
    Classifier,
    /// A hook.
    Hook,
    /// A person, or the tool of MCP that is there in their place.
    Person,
}

impl Judge {
    /// By what a source calls it.
    pub(crate) fn of(by: &str) -> Self {
        match by {
            "asyncAgent" => Self::Nobody,
            "rule" | "mode" => Self::Rule,
            "classifier" => Self::Classifier,
            "hook" => Self::Hook,
            "permissionPromptTool" => Self::Person,
            by if by.starts_with("user_") => Self::Person,
            // `config`, and reasons to ask that are reasons to deny too, such as `subcommandResults`.
            _ => Self::Itself,
        }
    }
}

/// A try that failed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Failure {
    pub(crate) at: u64,
    pub(crate) status: Option<u16>,
    pub(crate) attempt: Option<u32>,
    pub(crate) wait: Option<u64>,
    pub(crate) last: bool,
}

/// What one channel says of one thing. Nothing is what it does not say.
#[derive(Debug, Clone, Default)]
pub(crate) struct Sight {
    pub(crate) who: Option<Who>,
    pub(crate) name: Option<String>,
    pub(crate) begin: Option<u64>,
    pub(crate) end: Option<u64>,
    pub(crate) first: Option<u64>,
    pub(crate) lasted: Option<u64>,
    pub(crate) first_after: Option<u64>,
    pub(crate) ok: Option<bool>,
    // A request.
    pub(crate) model: Option<String>,
    pub(crate) usage: Option<Usage>,
    pub(crate) cost: Option<f64>,
    pub(crate) attempts: Option<u32>,
    pub(crate) failures: Vec<Failure>,
    pub(crate) chunks: Vec<(u64, u64)>,
    // A tool.
    pub(crate) server: Option<String>,
    pub(crate) build: bool,
    pub(crate) input: Option<String>,
    // A permission.
    pub(crate) judge: Option<Judge>,
    // A command: a tool, a build or a check.
    pub(crate) exit_code: Option<Observed<i32>>,
    // An agent.
    pub(crate) parent: Option<String>,
    pub(crate) background: Option<bool>,
    // A build.
    pub(crate) queued: Option<u64>,
}

fn least(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    a.into_iter().chain(b).min()
}

impl Sight {
    /// When it began, as far as this channel can tell.
    pub(crate) fn begins(&self) -> Option<u64> {
        self.begin
            .or_else(|| Some(self.end?.saturating_sub(self.lasted?)))
            .or_else(|| Some(self.first?.saturating_sub(self.first_after?)))
    }

    /// When it ended, as far as this channel can tell.
    pub(crate) fn ends(&self) -> Option<u64> {
        self.end.or_else(|| Some(self.begin?.saturating_add(self.lasted?)))
    }

    /// When the first event of the answer came.
    pub(crate) fn firsts(&self) -> Option<u64> {
        self.first
            .or_else(|| Some(self.begins()?.saturating_add(self.first_after?)))
            .or_else(|| self.chunks.iter().map(|c| c.0).min())
    }

    /// Adds what the same channel said at another moment. The order does not matter.
    pub(crate) fn add(&mut self, other: Sight) {
        self.who = self.who.take().or(other.who);
        self.name = self.name.take().or(other.name);
        self.begin = least(self.begin, other.begin);
        self.end = self.end.max(other.end);
        self.first = least(self.first, other.first);
        self.lasted = self.lasted.max(other.lasted);
        self.first_after = self.first_after.max(other.first_after);
        self.ok = match (self.ok, other.ok) {
            (Some(a), Some(b)) => Some(a || b),
            (a, b) => a.or(b),
        };
        self.judge = self.judge.max(other.judge);
        self.model = self.model.take().or(other.model);
        self.exit_code = self.exit_code.take().or(other.exit_code);
        self.usage = match (self.usage, other.usage) {
            // The stream says it once for each block of one answer, so this is not a sum.
            (Some(a), Some(b)) => Some(Usage {
                input: a.input.max(b.input),
                output: a.output.max(b.output),
                cache_read: a.cache_read.max(b.cache_read),
                cache_write: a.cache_write.max(b.cache_write),
            }),
            (a, b) => a.or(b),
        };
        self.cost = match (self.cost, other.cost) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        self.attempts = self.attempts.max(other.attempts);
        self.failures.extend(other.failures);
        self.failures.sort_by_key(|f| (f.at, f.attempt, f.status, f.last, f.wait));
        self.failures.dedup();
        // One piece after another is what nearly always happens, and sorting each time would be slow.
        let in_order = other.chunks.is_empty() || self.chunks.last() <= other.chunks.first();
        self.chunks.extend(other.chunks);
        if !in_order {
            self.chunks.sort_unstable();
        }
        self.server = self.server.take().or(other.server);
        self.build |= other.build;
        self.input = self.input.take().or(other.input);
        self.parent = self.parent.take().or(other.parent);
        self.background = self.background.or(other.background);
        self.queued = least(self.queued, other.queued);
    }

    /// Whether all that it says is that tries failed.
    fn only_failures(&self) -> bool {
        !self.failures.is_empty() && self.end.is_none() && self.first.is_none() && self.chunks.is_empty()
    }
}

/// One thing that happened.
#[derive(Debug, Clone)]
pub(crate) struct Thing {
    pub(crate) kind: Kind,
    /// All the names that anybody gives it.
    pub(crate) ids: BTreeSet<String>,
    pub(crate) sights: BTreeMap<Channel, Sight>,
    /// How we know that two sources talk about the same one, if it was not by a name.
    pub(crate) joined: Option<&'static str>,
}

impl Thing {
    /// Who decided about it, from whoever says most.
    pub(crate) fn judge(&self) -> Option<Judge> {
        self.sights.values().filter_map(|sight| sight.judge).max()
    }

    /// The fact from whom we believe most, of those that say it.
    pub(crate) fn best<T>(&self, fact: impl Fn(&Sight) -> Option<T>) -> Option<T> {
        self.sights.values().rev().find_map(fact)
    }

    /// The same, and who says it.
    pub(crate) fn best_from<T>(&self, fact: impl Fn(&Sight) -> Option<T>) -> Option<(T, Channel)> {
        self.sights.iter().rev().find_map(|(channel, sight)| Some((fact(sight)?, *channel)))
    }

    pub(crate) fn begins(&self) -> Option<u64> {
        self.best(Sight::begins)
    }

    pub(crate) fn ends(&self) -> Option<u64> {
        self.best(Sight::ends)
    }

    pub(crate) fn name(&self) -> Option<String> {
        self.best(|s| s.name.clone())
    }

    pub(crate) fn who(&self) -> Option<Who> {
        self.best(|s| s.who.clone())
    }

    /// Whether nobody saw more of it than tries that failed.
    pub(crate) fn only_failures(&self) -> bool {
        // The provider sees each try begin, and maybe break off halfway. For the others, that is a request.
        let try_of_provider =
            |c: &Channel, s: &Sight| c.source == Source::Sim && !s.failures.is_empty() && s.end.is_none();
        !self.sights.is_empty()
            && self.sights.iter().all(|(c, s)| try_of_provider(c, s) || (s.only_failures() && s.begin.is_none()))
    }

    /// The first and the last try that failed.
    pub(crate) fn failed_between(&self) -> Option<(u64, u64)> {
        let times = || self.sights.values().flat_map(|s| &s.failures).map(|f| f.at);
        Some((times().min()?, times().max()?))
    }

    /// Whether only the simulated provider saw it.
    pub(crate) fn by_provider(&self) -> bool {
        self.sights.keys().all(|c| c.source == Source::Sim)
    }

    /// Whether it ended without an answer: somebody says so, or the provider saw nobody try again.
    pub(crate) fn ended_badly(&self) -> bool {
        self.gave_up() || (self.by_provider() && self.only_failures())
    }

    /// Whether somebody who can know says that nobody tried again after a failure. The provider cannot.
    pub(crate) fn gave_up(&self) -> bool {
        self.sights.iter().any(|(c, s)| c.source != Source::Sim && s.failures.iter().any(|f| f.last))
    }
}

/// All the things of a run, by all their names.
#[derive(Debug, Default)]
pub(crate) struct Things {
    list: Vec<Option<Thing>>,
    /// Where each one went, when two turned out to be the same.
    moved: Vec<usize>,
    by_id: HashMap<(Kind, String), usize>,
}

impl Things {
    /// A new one that nobody has named.
    pub(crate) fn fresh(&mut self, kind: Kind) -> usize {
        self.list.push(Some(Thing { kind, ids: BTreeSet::new(), sights: BTreeMap::new(), joined: None }));
        self.moved.push(self.list.len() - 1);
        self.list.len() - 1
    }

    /// The one with these names. If they were of several, now they are one.
    pub(crate) fn named(&mut self, kind: Kind, ids: &[String]) -> usize {
        let mut found: Option<usize> = None;
        for id in ids {
            if let Some(&other) = self.by_id.get(&(kind, id.clone())) {
                let other = self.now(other);
                found = Some(found.map_or(other, |one| self.merge(one, other)));
            }
        }
        let place = found.unwrap_or_else(|| self.fresh(kind));
        self.name(place, ids);
        place
    }

    /// Gives more names to one that is there. The names have to be free.
    pub(crate) fn name(&mut self, place: usize, ids: &[String]) {
        let place = self.now(place);
        for id in ids {
            if let Some(thing) = self.list[place].as_mut() {
                self.by_id.insert((thing.kind, id.clone()), place);
                thing.ids.insert(id.clone());
            }
        }
    }

    /// Which one has this name.
    pub(crate) fn find(&self, kind: Kind, id: &str) -> Option<usize> {
        self.by_id.get(&(kind, id.to_owned())).map(|&place| self.now(place))
    }

    /// Where the one that was here is now.
    pub(crate) fn now(&self, mut place: usize) -> usize {
        while self.moved[place] != place {
            place = self.moved[place];
        }
        place
    }

    /// These two are the same.
    pub(crate) fn merge(&mut self, a: usize, b: usize) -> usize {
        let (a, b) = (self.now(a), self.now(b));
        let (keep, drop) = (a.min(b), a.max(b));
        if keep == drop {
            return keep;
        }
        if let Some(gone) = self.list[drop].take() {
            self.moved[drop] = keep;
            let ids: Vec<String> = gone.ids.into_iter().collect();
            for (channel, sight) in gone.sights {
                self.see(keep, channel, sight);
            }
            self.name(keep, &ids);
            if let Some(kept) = self.list[keep].as_mut() {
                kept.joined = kept.joined.or(gone.joined);
            }
        }
        keep
    }

    /// The same, and why we think so without a name that says it.
    pub(crate) fn join(&mut self, a: usize, b: usize, how: &'static str) -> usize {
        let place = self.merge(a, b);
        if let Some(thing) = self.list[place].as_mut() {
            thing.joined = Some(how);
        }
        place
    }

    /// Adds what a channel says of one.
    pub(crate) fn see(&mut self, place: usize, channel: Channel, sight: Sight) {
        let place = self.now(place);
        if let Some(thing) = self.list[place].as_mut() {
            thing.sights.entry(channel).or_default().add(sight);
        }
    }

    /// It was nothing. Only for one without names, that nobody can ask for.
    pub(crate) fn forget(&mut self, place: usize) {
        let place = self.now(place);
        self.list[place] = None;
    }

    /// Forgets the part of an answer that came before a try broke off. Nobody used it.
    pub(crate) fn forget_answer(&mut self, place: usize) {
        let place = self.now(place);
        for sight in self.list[place].iter_mut().flat_map(|t| t.sights.values_mut()) {
            sight.first = None;
            sight.chunks.clear();
        }
    }

    pub(crate) fn get(&self, place: usize) -> Option<&Thing> {
        self.list[self.now(place)].as_ref()
    }

    /// Those of one kind, in the order in which they were first seen.
    pub(crate) fn of(&self, kind: Kind) -> impl Iterator<Item = (usize, &Thing)> {
        self.list.iter().enumerate().filter_map(|(i, t)| Some((i, t.as_ref()?))).filter(move |(_, t)| t.kind == kind)
    }

    /// Changes who did each thing.
    pub(crate) fn rename_agents(&mut self, change: impl Fn(&Who) -> Who) {
        for sight in self.list.iter_mut().flatten().flat_map(|t| t.sights.values_mut()) {
            sight.who = sight.who.as_ref().map(&change);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transcript_counts_what_was_written_and_the_stream_does_not() {
        let counts = |source| Channel::new(source, Part::Events).counts_output();
        assert!(counts(Source::Transcript) && !counts(Source::Cli));
    }
}
