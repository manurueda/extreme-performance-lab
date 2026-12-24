//! The critical path: what the end of the run was waiting for, at each instant.
//!
//! It goes back from the end. What finished last is what the end waited for; before it began, what mattered is what had
//! finished last by then, and so on until the beginning. Inside of a subagent it does the same with what the subagent
//! did. What went on at the same time and finished earlier is not on the path, and making it faster changes nothing.
//!
//! Where nothing had finished, the path is of whoever was waiting, and the time is of what they had going on.

use crate::math::{ms, share_out};
use crate::timeline::{Edge, Kind, Phase, Piece, Timeline, Who};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// How much later than the beginning of a piece another one can end and still be before it. The times come from
/// different clocks and pipes.
const SLACK: u64 = 20_000_000;

/// How deep agents can be inside of agents. Deeper ones count as part of the last one.
const DEEPEST: usize = 64;

/// A part of the path. Each one begins where the one before ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    /// When it begins, on the monotonic clock.
    pub begin_ns: u64,
    /// When it ends.
    pub end_ns: u64,
    /// What its time counts as.
    pub phase: Phase,
    /// Whose it is.
    pub who: Who,
    /// The piece of the timeline that it is of. Nothing between one and the next.
    pub piece: Option<usize>,
}

/// The critical path of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Path {
    /// Its parts, from t0 to the end, without holes.
    pub segments: Vec<Segment>,
    /// Nanoseconds of each phase. They add up to the whole run, exactly.
    pub phases_ns: BTreeMap<Phase, u64>,
    /// Why it is an estimate, if it is one.
    pub estimated: Option<String>,
}

/// The pieces of each one by when they begin, to find which go on at some moment.
pub(crate) struct Lanes {
    lanes: BTreeMap<Who, Lane>,
}

#[derive(Default)]
struct Lane {
    places: Vec<usize>,
    begins: Vec<u64>,
    /// The latest end of this one and all before it.
    ends: Vec<u64>,
}

impl Lanes {
    pub(crate) fn new(timeline: &Timeline) -> Self {
        let mut lanes: BTreeMap<Who, Lane> = BTreeMap::new();
        // They are in order already, apart from the run.
        for (place, piece) in timeline.pieces.iter().enumerate().skip(1) {
            let agent_or_launch = piece.kind == Kind::Agent || timeline.launches(piece);
            if agent_or_launch || piece.begin_ns >= piece.end_ns {
                continue;
            }
            let lane = lanes.entry(piece.who.clone()).or_default();
            lane.places.push(place);
            lane.begins.push(piece.begin_ns);
            lane.ends.push(lane.ends.last().copied().unwrap_or(0).max(piece.end_ns));
        }
        Self { lanes }
    }

    /// What this one had going on between these two moments. Not agents, and not the use of tools that launch them.
    pub(crate) fn going_on<'t>(
        &self,
        timeline: &'t Timeline,
        who: &Who,
        from: u64,
        to: u64,
    ) -> Vec<(usize, &'t Piece)> {
        let Some(lane) = self.lanes.get(who) else { return Vec::new() };
        let mut found = Vec::new();
        let mut n = lane.begins.partition_point(|begin| *begin < to);
        while n > 0 && lane.ends[n - 1] > from {
            n -= 1;
            let piece = &timeline.pieces[lane.places[n]];
            if piece.end_ns > from {
                found.push((lane.places[n], piece));
            }
        }
        found
    }
}

struct Walker<'a> {
    timeline: &'a Timeline,
    lanes: &'a Lanes,
    children: Vec<Vec<usize>>,
    /// Who has requests that we know of. For the others, nobody can tell what is between two tools.
    thinks: BTreeSet<Who>,
    /// From the end to the beginning.
    back: Vec<Segment>,
}

/// Whether nobody told that this one ended.
fn open(piece: &Piece) -> bool {
    piece.end_is == Edge::Open
}

impl Walker<'_> {
    fn put(&mut self, from: u64, to: u64, phase: Phase, who: &Who, piece: Option<usize>) {
        if from >= to {
            return;
        }
        match self.back.last_mut() {
            Some(last) if last.phase == phase && last.who == *who && last.piece == piece && last.begin_ns == to => {
                last.begin_ns = from;
            }
            _ => self.back.push(Segment { begin_ns: from, end_ns: to, phase, who: who.clone(), piece }),
        }
    }

    /// From `to` back to `from`, inside of the run, of an agent, or of the use of a tool that launched agents.
    fn walk(&mut self, scope: usize, from: u64, to: u64, depth: usize) {
        let pieces = &self.timeline.pieces;
        let in_tool = pieces[scope].kind == Kind::Tool;
        let mut line: Vec<usize> = self.children[scope]
            .iter()
            .copied()
            .filter(|&i| {
                let piece = &pieces[i];
                let kind = matches!(piece.kind, Kind::Request | Kind::Tool | Kind::Compaction | Kind::Check);
                (piece.kind == Kind::Agent || (kind && !in_tool))
                    && !open(piece)
                    && piece.begin_ns < piece.end_ns.min(to)
                    && piece.end_ns > from
            })
            .collect();
        line.sort_unstable_by_key(|&i| (pieces[i].end_ns, pieces[i].begin_ns, i));
        let mut at = to;
        while at > from
            && let Some(last) = line.pop()
        {
            let piece = &pieces[last];
            if piece.end_ns > at.saturating_add(SLACK) || piece.begin_ns >= at {
                continue;
            }
            let (begin, end) = (piece.begin_ns.max(from), piece.end_ns.min(at));
            if begin >= end {
                continue;
            }
            self.between(scope, end, at, depth);
            let inside = piece.kind == Kind::Agent
                || (self.timeline.launches(piece)
                    && self.children[last].iter().any(|&c| pieces[c].kind == Kind::Agent));
            if inside && depth < DEEPEST {
                self.walk(last, begin, end, depth + 1);
            } else {
                self.leaf(last, begin, end);
            }
            at = begin;
        }
        self.between(scope, from, at, depth);
    }

    /// One piece, with what goes on inside of it.
    fn leaf(&mut self, place: usize, from: u64, to: u64) {
        let piece = &self.timeline.pieces[place];
        let mut items: Vec<(crate::math::Span, Phase)> = Vec::new();
        if matches!(piece.kind, Kind::Request | Kind::Tool) {
            let inside = self.children[place].iter().map(|&i| &self.timeline.pieces[i]);
            items.extend(inside.filter(|p| p.kind != Kind::Agent).map(|p| (p.span(), p.phase)));
            // What nobody says where it belongs, and goes on meanwhile.
            let around = self.lanes.going_on(self.timeline, &piece.who, from, to);
            items.extend(
                around
                    .iter()
                    .filter(|(_, p)| {
                        let hook = piece.kind == Kind::Tool && matches!(p.kind, Kind::Hook | Kind::Permission);
                        p.kind == Kind::Compaction
                            || (hook && p.parent.is_none_or(|q| self.timeline.pieces[q].kind != Kind::Tool))
                    })
                    .map(|(_, p)| (p.span(), p.phase)),
            );
        }
        let who = piece.who.clone();
        for ((begin, end), phase) in share_out(from, to, &items, piece.phase).into_iter().rev() {
            self.put(begin, end, phase, &who, Some(place));
        }
    }

    /// Where nothing had finished: what whoever waited had going on, or the subagents that never ended.
    fn between(&mut self, scope: usize, from: u64, to: u64, depth: usize) {
        if from >= to {
            return;
        }
        let piece = &self.timeline.pieces[scope];
        let who = piece.who.clone();
        let mut items: Vec<(crate::math::Span, Phase)> = Vec::new();
        let otherwise = if piece.kind == Kind::Tool {
            let inside = self.children[scope].iter().map(|&i| &self.timeline.pieces[i]);
            items.extend(inside.filter(|p| p.kind != Kind::Agent).map(|p| (p.span(), p.phase)));
            piece.phase
        } else {
            items.extend(self.lanes.going_on(self.timeline, &who, from, to).iter().map(|(_, p)| (p.span(), p.phase)));
            let loose = self.lanes.going_on(self.timeline, &Who::Unsaid, from, to);
            let machine = |p: &Piece| matches!(p.kind, Kind::Build | Kind::Queue | Kind::McpConnection | Kind::Hook);
            items.extend(loose.iter().filter(|(_, p)| machine(p)).map(|(_, p)| (p.span(), p.phase)));
            if self.thinks.contains(&who) { Phase::Runtime } else { Phase::Unknown }
        };
        let mut endless: Vec<usize> = Vec::new();
        if depth < DEEPEST {
            let agents = self.children[scope].iter().copied();
            endless.extend(agents.filter(|&i| {
                let p = &self.timeline.pieces[i];
                p.kind == Kind::Agent && open(p) && p.begin_ns < to && p.end_ns > from
            }));
        }
        for ((begin, end), phase) in share_out(from, to, &items, otherwise).into_iter().rev() {
            let nothing = phase == otherwise;
            let agent = endless.iter().copied().filter(|&i| nothing && self.timeline.pieces[i].begin_ns < end);
            match agent.min_by_key(|&i| (self.timeline.pieces[i].begin_ns, i)) {
                Some(agent) => {
                    let started = self.timeline.pieces[agent].begin_ns.max(begin);
                    self.walk(agent, started, end, depth + 1);
                    self.put(begin, started, phase, &who, None);
                }
                None => self.put(begin, end, phase, &who, None),
            }
        }
    }
}

/// Finds the critical path of a run.
pub(crate) fn critical(timeline: &Timeline, lanes: &Lanes, end_said: bool) -> Path {
    let mut children = vec![Vec::new(); timeline.pieces.len()];
    for (i, piece) in timeline.pieces.iter().enumerate() {
        if let Some(parent) = piece.parent {
            children[parent].push(i);
        }
    }
    let thinks = timeline.of(Kind::Request).map(|(_, p)| p.who.clone()).collect();
    let mut walker = Walker { timeline, lanes, children, thinks, back: Vec::new() };
    walker.walk(0, timeline.begin_ns, timeline.end_ns, 0);
    let mut segments = walker.back;
    segments.reverse();
    let mut phases_ns = BTreeMap::new();
    for part in &segments {
        *phases_ns.entry(part.phase).or_insert(0) += part.end_ns - part.begin_ns;
    }
    let guessed: BTreeSet<usize> =
        segments.iter().filter_map(|s| s.piece).filter(|&i| !timeline.pieces[i].sure()).collect();
    let time: u64 =
        segments.iter().filter(|s| s.piece.is_some_and(|i| guessed.contains(&i))).map(|s| s.end_ns - s.begin_ns).sum();
    let unsaid = timeline.pieces.iter().any(|p| p.who == Who::Unsaid && matches!(p.kind, Kind::Request | Kind::Tool));
    let mut why = Vec::new();
    if !guessed.is_empty() {
        why.push(format!("nobody says when {} of its pieces ({:.0} ms) begin or end", guessed.len(), ms(time)));
    }
    if unsaid {
        why.push("some requests or tools do not say of which agent they are".to_owned());
    }
    if !end_said {
        why.push("nobody says when the run ended".to_owned());
    }
    let estimated = (!why.is_empty()).then(|| format!("critical path, where {}", why.join(", and ")));
    Path { segments, phases_ns, estimated }
}
