//! What happened, as pieces with a beginning and an end.

use crate::gather::{Gathered, launches};
use crate::join;
use crate::math::{Span, union};
use crate::thing::{Channel, Failure, Sight, Thing};
use lab_core::event::{Source, Usage};
use lab_core::{AgentId, Observed};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Where an instant goes. If several go on at once, the first one in this order has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// The checks run.
    Validation,
    /// The conversation is being summarised.
    Compaction,
    /// Something waits for a permission.
    Permission,
    /// Claude Code waits before trying again.
    Backoff,
    /// A hook works.
    Hooks,
    /// A compiler or a test runs.
    Build,
    /// An MCP server works.
    Mcp,
    /// A tool runs, that is none of the ones above.
    Tools,
    /// A request has left and nothing has come back.
    Waiting,
    /// The model writes.
    Generation,
    /// Nobody can tell.
    Unknown,
    /// Claude Code itself: starting, and what is between one thing and the next.
    Runtime,
}

impl Phase {
    /// All of them, in their order.
    pub const ALL: [Self; 12] = [
        Self::Validation,
        Self::Compaction,
        Self::Permission,
        Self::Backoff,
        Self::Hooks,
        Self::Build,
        Self::Mcp,
        Self::Tools,
        Self::Waiting,
        Self::Generation,
        Self::Unknown,
        Self::Runtime,
    ];

    /// Its name in `docs/metrics.md`.
    pub fn metric(self) -> &'static str {
        match self {
            Self::Validation => "phase_validation_ms",
            Self::Compaction => "phase_compaction_ms",
            Self::Permission => "phase_permission_ms",
            Self::Backoff => "phase_backoff_ms",
            Self::Hooks => "phase_hooks_ms",
            Self::Build => "phase_build_ms",
            Self::Mcp => "phase_mcp_ms",
            Self::Tools => "phase_tools_ms",
            Self::Waiting => "phase_waiting_ms",
            Self::Generation => "phase_generation_ms",
            Self::Unknown => "phase_unknown_ms",
            Self::Runtime => "phase_runtime_ms",
        }
    }
}

/// What a piece is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The whole run. There is one, and it is the first.
    Run,
    /// The life of a subagent.
    Agent,
    /// A request to the model, with all its tries.
    Request,
    /// The part of a request before the first event of its answer.
    Waiting,
    /// The part of a request between a try that failed and the next one.
    Backoff,
    /// A use of a tool, with its permission.
    Tool,
    /// A wait for a permission.
    Permission,
    /// The hooks for one event.
    Hook,
    /// The conversation is summarised.
    Compaction,
    /// A build that had its turn.
    Build,
    /// A build that waits for its turn.
    Queue,
    /// Connecting to an MCP server.
    McpConnection,
    /// One of the checks of the task.
    Check,
}

/// Who does something.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    /// The main agent, or the harness around it.
    Main,
    /// This subagent.
    Agent(AgentId),
    /// There are subagents, and no source says whether it was one of them.
    Unsaid,
}

/// How we know when a piece begins or ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    /// This source says it.
    Said(Source),
    /// Nobody says it, and it was worked out like this.
    Estimated(String),
    /// Nobody saw it end, so it goes on until the end of its agent or of the run, or until Claude Code was cut.
    Open,
}

impl Edge {
    /// Whether a source says it.
    pub fn said(&self) -> bool {
        matches!(self, Self::Said(_))
    }
}

/// Something that took time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    /// What it is.
    pub kind: Kind,
    /// The tool, the model, the type of agent, the check, …
    pub name: String,
    /// The name that the source gives it, if it does.
    pub id: Option<String>,
    /// Who does it. Of an agent, itself.
    pub who: Who,
    /// The piece that it is inside of, by its place in the list. For an agent, what launched it. Only the run has none.
    pub parent: Option<usize>,
    /// What its time counts as, where nothing more precise goes on inside.
    pub phase: Phase,
    /// When it begins, on the monotonic clock.
    pub begin_ns: u64,
    /// When it ends.
    pub end_ns: u64,
    /// How we know when it begins.
    pub begin_is: Edge,
    /// How we know when it ends.
    pub end_is: Edge,
    /// Who saw it.
    pub seen_by: Vec<Source>,
    /// How we know that they saw the same thing, if it is not by its name.
    pub joined: Option<String>,
    /// Whether it went well, if anybody says so.
    pub ok: Option<bool>,
    /// What the command ended with. Nothing if this is not a command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<Observed<i32>>,
}

impl Piece {
    /// From when until when.
    pub fn span(&self) -> (u64, u64) {
        (self.begin_ns, self.end_ns)
    }

    /// Whether both of its ends were said by somebody.
    pub fn sure(&self) -> bool {
        self.begin_is.said() && self.end_is.said()
    }
}

/// A request to the model, and what we know of it apart from its times.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// Its piece in the timeline.
    pub piece: usize,
    /// The model.
    pub model: Option<String>,
    /// When the first event of the answer came, on the monotonic clock.
    pub first_ns: Option<u64>,
    /// From sending it to that first event, as the source measures it, and which source it is.
    pub ttft_ms: Option<(f64, Source)>,
    /// The tokens. Nothing if nobody says.
    pub usage: Option<Usage>,
    /// Whether `usage.output` was counted. The stream of the CLI has something else in its place.
    pub output_counted: bool,
    /// What it cost, as Claude Code estimates it.
    pub cost_usd: Option<f64>,
    /// How many times it was tried again.
    pub retries: u32,
    /// How many of those were for a limit: 429 or 529. Nothing if nobody says why it failed.
    pub throttled: Option<u32>,
    /// Whether it failed for good.
    pub failed: bool,
    /// The statuses of the tries that failed, in order. Nothing is a failure without an answer.
    pub statuses: Vec<Option<u16>>,
    /// The pieces of the answer: when, and how many bytes. All from one source.
    #[serde(skip)]
    pub(crate) chunks: Vec<(u64, u64)>,
    #[serde(skip)]
    pub(crate) chunks_from: Option<Source>,
}

/// All the pieces of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    /// t0 on the monotonic clock, or the first thing that anybody saw.
    pub begin_ns: u64,
    /// The end of the run, or the last thing that anybody saw.
    pub end_ns: u64,
    /// The pieces. The first one is the run, and the others go by when they begin.
    pub pieces: Vec<Piece>,
    /// What we know of the requests.
    pub requests: Vec<Request>,
}

impl Timeline {
    /// The pieces of one kind, with their places.
    pub fn of(&self, kind: Kind) -> impl Iterator<Item = (usize, &Piece)> {
        self.pieces.iter().enumerate().filter(move |(_, p)| p.kind == kind)
    }

    /// Whether this piece is the use of a tool that launches a subagent.
    pub fn launches(&self, piece: &Piece) -> bool {
        piece.kind == Kind::Tool && launches(&piece.name)
    }
}

/// What the timeline was made of, for whoever needs more than the pieces.
pub(crate) struct Built {
    pub(crate) timeline: Timeline,
    /// The fingerprint of what each tool was asked, by its piece.
    pub(crate) inputs: BTreeMap<usize, String>,
    /// Whether the end of the run was said.
    pub(crate) end_said: bool,
    /// Whether some tool is known to be, or not to be, a build.
    pub(crate) builds_told: bool,
    /// Which agents go on while who launched them does something else.
    pub(crate) background: BTreeMap<AgentId, bool>,
    /// Agents that nobody says when they were launched, for `launched` or `alive`.
    pub(crate) launched: BTreeMap<AgentId, u64>,
    /// The first thing that each agent was seen doing.
    pub(crate) first_seen: BTreeMap<AgentId, u64>,
    /// Which sources told of requests.
    pub(crate) requests_from: BTreeSet<Source>,
    /// Agents that are a program of their own.
    pub(crate) apart: BTreeSet<AgentId>,
}

/// A piece on its way, with the thing that it comes from.
struct Draft {
    piece: Piece,
    /// Its parent, by its place among the drafts.
    parent: usize,
    thing: Option<usize>,
}

fn said(found: Option<(u64, Channel)>) -> Option<(u64, Edge)> {
    found.map(|(at, channel)| (at, Edge::Said(channel.source)))
}

type Ends = (Option<(u64, Edge)>, Option<(u64, Edge)>);

/// When a thing begins and ends, each from whom we believe most. If that makes no sense, both from only one.
fn ends_of(thing: &Thing) -> Ends {
    let (begin, end) = (thing.best_from(Sight::begins), thing.best_from(Sight::ends));
    if let (Some((from, _)), Some((to, _))) = (begin, end)
        && from > to
    {
        let one = thing.best_from(|s| Some((s.begins()?, s.ends()?)).filter(|(from, to)| from <= to));
        return match one {
            Some(((from, to), channel)) => (said(Some((from, channel))), said(Some((to, channel)))),
            None => (said(end), said(end)),
        };
    }
    (said(begin), said(end))
}

fn sources(thing: &Thing) -> Vec<Source> {
    BTreeSet::from_iter(thing.sights.keys().map(|c| c.source)).into_iter().collect()
}

/// The channel that tells the most of the tries that failed.
fn tries(thing: &Thing) -> Option<(Source, &[Failure])> {
    let waits = |s: &Sight| s.failures.iter().filter(|f| f.wait.is_some()).count();
    let told = thing.sights.iter().filter(|(_, s)| !s.failures.is_empty());
    told.max_by_key(|(c, s)| (s.failures.len(), waits(s), **c)).map(|(c, s)| (c.source, s.failures.as_slice()))
}

/// Everything in its order: joins what is the same, finds the times, and says what is inside of what.
pub(crate) fn build(all: &mut Gathered) -> Built {
    join::unite(&mut all.things, Kind::Tool);
    join::name_tools(&mut all.things);
    let names = join::agents(&mut all.things, launches);
    all.things.rename_agents(|who| match who {
        Who::Agent(id) => Who::Agent(names.get(id.as_str()).cloned().unwrap_or_else(|| id.clone())),
        other => other.clone(),
    });
    join::unite(&mut all.things, Kind::Tool);
    join::permissions_to_tools(&mut all.things);
    for kind in [Kind::Request, Kind::Permission, Kind::Hook, Kind::Compaction, Kind::Check, Kind::McpConnection] {
        join::unite(&mut all.things, kind);
    }
    join::attach_failures(&mut all.things);
    join::forget_echoes(&mut all.things);

    let (begin, end) = bounds(all);
    let mut seen: BTreeMap<AgentId, Span> = BTreeMap::new();
    for (id, &(from, to)) in &all.agent_seen {
        if let Some(name) = names.get(id) {
            let span = seen.entry(name.clone()).or_insert((from, to));
            *span = (span.0.min(from), span.1.max(to));
        }
    }
    let mut maker = Maker { all, names, begin, end, seen, drafts: Vec::new(), by_thing: BTreeMap::new() };
    maker.run();
    maker.agents();
    maker.own_pieces();
    maker.parents();
    maker.finish()
}

/// From t0 to the end of the run, or what we have in their place.
fn bounds(all: &Gathered) -> Span {
    let kinds = [Kind::Agent, Kind::Request, Kind::Tool, Kind::Hook, Kind::Permission, Kind::Compaction, Kind::Check];
    let first = kinds.into_iter().flat_map(|kind| all.things.of(kind)).filter_map(|(_, t)| t.begins()).min();
    let (from, to) = all.seen.unwrap_or_default();
    let begin = all.prompt.at().unwrap_or_else(|| first.map_or(from, |first| first.min(from)));
    let end = all.finish.as_ref().map_or(to, |(at, _)| *at);
    (begin, end.max(begin))
}

struct Maker<'a> {
    all: &'a Gathered,
    names: BTreeMap<String, AgentId>,
    begin: u64,
    end: u64,
    seen: BTreeMap<AgentId, Span>,
    drafts: Vec<Draft>,
    by_thing: BTreeMap<usize, usize>,
}

impl Maker<'_> {
    fn put(&mut self, piece: Piece, parent: usize, thing: Option<usize>) -> usize {
        self.drafts.push(Draft { piece, parent, thing });
        if let Some(thing) = thing {
            self.by_thing.insert(thing, self.drafts.len() - 1);
        }
        self.drafts.len() - 1
    }

    fn piece(&self, kind: Kind, phase: Phase, thing: Option<&Thing>, begin: (u64, Edge), end: (u64, Edge)) -> Piece {
        // The name that a person can find in the source, before those that we made up.
        let id = thing.and_then(|t| {
            let made_up =
                |id: &&String| id.starts_with("span:") || id.starts_with("nameless") || id.starts_with("ticket:");
            t.ids.iter().find(|id| !made_up(id)).cloned()
        });
        Piece {
            exit_code: exit_code(kind, thing, &end.1),
            kind,
            name: thing.and_then(Thing::name).unwrap_or_default(),
            id,
            who: thing.and_then(Thing::who).unwrap_or(Who::Unsaid),
            parent: None,
            phase,
            begin_ns: begin.0,
            end_ns: end.0.max(begin.0),
            begin_is: begin.1,
            end_is: end.1,
            seen_by: thing.map(sources).unwrap_or_default(),
            joined: thing.and_then(|t| t.joined).map(str::to_owned),
            ok: thing.and_then(|t| t.best(|s| s.ok)),
        }
    }

    fn run(&mut self) {
        let edge =
            |said: bool, what: &str| if said { Edge::Said(Source::Harness) } else { Edge::Estimated(what.into()) };
        let begin = (self.begin, edge(self.all.prompt.at().is_some(), "the first thing that anybody saw"));
        let end = (self.end, edge(self.all.finish.is_some(), "the last thing that anybody saw"));
        let mut piece = self.piece(Kind::Run, Phase::Runtime, None, begin, end);
        piece.who = Who::Main;
        piece.ok = self.all.finish.as_ref().map(|(_, outcome)| outcome.accepted());
        self.put(piece, 0, None);
    }

    /// The use of a tool that launched this agent.
    fn launcher(&self, thing: &Thing) -> Option<(usize, &Thing)> {
        let place = thing.ids.iter().find_map(|id| self.all.things.find(Kind::Tool, id))?;
        Some((place, self.all.things.get(place)?))
    }

    fn agents(&mut self) {
        let all = self.all;
        for (place, thing) in all.things.of(Kind::Agent) {
            let Some(id) = thing.ids.first().and_then(|id| self.names.get(id)).cloned() else { continue };
            let seen = self.seen.get(&id).copied();
            let launcher = self.launcher(thing).map(|(_, tool)| tool);
            let tool = launcher.map(|tool| (tool.begins(), tool.ends()));
            let (begin, end) = ends_of(thing);
            let told = begin.is_some();
            let guess = |at: Option<u64>, how: &str| at.map(|at| (at, Edge::Estimated(how.to_owned())));
            let begin = begin
                .or_else(|| guess(tool.and_then(|t| t.0), "the use of the tool that launched it"))
                .or_else(|| guess(seen.map(|s| s.0), "the first thing that it was seen doing"))
                .or_else(|| guess(end.as_ref().map(|e| e.0), "its end, because nobody saw it before"))
                .unwrap_or((self.begin, Edge::Estimated("nobody saw it begin".into())));
            // Who launched it waited for it, unless that says so or the agent goes on after the tool.
            let background = thing.best(|s| s.background);
            let last = seen.map_or(begin.0, |s| s.1);
            let waited = tool.and_then(|t| t.1).filter(|end| background != Some(true) && *end >= last);
            let end = end
                .or_else(|| guess(waited, "the end of the use of the tool that launched it"))
                .or_else(|| guess(seen.filter(|_| !told).map(|s| s.1), "the last thing that it was seen doing"))
                .unwrap_or((self.open_until(last.max(begin.0), self.end), Edge::Open));
            let mut piece = self.piece(Kind::Agent, Phase::Unknown, Some(thing), begin, end);
            piece.id = Some(id.as_str().to_owned());
            piece.who = Who::Agent(id);
            self.put(piece, 0, Some(place));
        }
    }

    /// Until when something goes on that was there at `at` and that nobody saw end. Whoever was cut did not go on.
    fn open_until(&self, at: u64, until: u64) -> u64 {
        self.all.cuts.iter().copied().filter(|cut| *cut >= at).min().map_or(until, |cut| cut.min(until))
    }

    /// When what somebody does has to be over: when they are.
    fn until(&self, who: &Who) -> u64 {
        let life = self.drafts.iter().find(|d| d.piece.kind == Kind::Agent && d.piece.who == *who);
        life.filter(|d| d.piece.end_is.said()).map_or(self.end, |d| d.piece.end_ns)
    }

    fn own_pieces(&mut self) {
        let all = self.all;
        // What has no beginning takes the end of what that agent did before. So first, those that have an end or not,
        // by when they end.
        let mut waiting: BTreeMap<Who, Vec<(u64, u64, usize, Kind)>> = BTreeMap::new();
        for kind in [
            Kind::Request,
            Kind::Tool,
            Kind::Compaction,
            Kind::Check,
            Kind::Hook,
            Kind::Permission,
            Kind::McpConnection,
        ] {
            for (place, thing) in all.things.of(kind) {
                let who = thing.who().unwrap_or(Who::Unsaid);
                let first = thing.best(Sight::firsts);
                let over = thing.ends().or(thing.failed_between().filter(|_| thing.ended_badly()).map(|f| f.1));
                let end = over.or(first).or(thing.begins()).or(thing.failed_between().map(|f| f.0)).unwrap_or(self.end);
                waiting.entry(who).or_default().push((end, first.unwrap_or(end).min(end), place, kind));
            }
        }
        let started = all.session.at().unwrap_or(0).max(self.begin);
        for (who, mut line) in waiting {
            line.sort_unstable();
            let until = self.until(&who);
            let mut before = match &who {
                Who::Agent(_) => {
                    let life = self.drafts.iter().find(|d| d.piece.kind == Kind::Agent && d.piece.who == who);
                    life.map_or(started, |d| d.piece.begin_ns)
                }
                _ => started,
            };
            // The ends of what came before, to find the last one before a moment.
            let mut ends: Vec<u64> = Vec::new();
            for (order, first, place, kind) in line {
                let Some(thing) = all.things.get(place) else { continue };
                let last = ends.partition_point(|end| *end <= first).checked_sub(1).map(|n| ends[n]);
                before = before.min(first);
                let before = last.unwrap_or(before);
                self.own(place, thing, kind, before, until);
                if matches!(kind, Kind::Request | Kind::Tool | Kind::Compaction | Kind::Check) {
                    ends.push(order);
                }
            }
        }
        for (place, thing) in all.things.of(Kind::Build) {
            let (begin, end) = ends_of(thing);
            let queued = thing.best_from(|s| s.queued);
            if let Some((at, channel)) = queued {
                let end = begin.clone().or(end.clone()).unwrap_or((self.end, Edge::Open));
                let piece = self.piece(Kind::Queue, Phase::Tools, Some(thing), (at, Edge::Said(channel.source)), end);
                self.put(piece, 0, None);
            }
            if let Some(begin) = begin {
                let piece =
                    self.piece(Kind::Build, Phase::Build, Some(thing), begin, end.unwrap_or((self.end, Edge::Open)));
                self.put(piece, 0, Some(place));
            }
        }
    }

    fn own(&mut self, place: usize, thing: &Thing, kind: Kind, before: u64, until: u64) {
        let (begin, mut end) = ends_of(thing);
        let optional =
            matches!(kind, Kind::Hook | Kind::Permission | Kind::Compaction | Kind::McpConnection | Kind::Check);
        // Somebody only says that it was over, and not that it took any time.
        let begin = match begin {
            Some(begin) => begin,
            None if optional => {
                if kind == Kind::Compaction
                    && let Some((at, edge)) = end
                {
                    let how = Edge::Estimated("nobody says how long it took".into());
                    let piece = self.piece(kind, Phase::Compaction, Some(thing), (at, how), (at, edge));
                    self.put(piece, 0, Some(place));
                }
                return;
            }
            None => (before, Edge::Estimated("the end of what that agent did before".into())),
        };
        if end.is_none() && thing.ended_badly() {
            end = thing.failed_between().map(|(_, last)| (last, Edge::Said(tries(thing).map_or(Source::Cli, |t| t.0))));
        }
        if end.is_none() && kind == Kind::Permission {
            // Nobody saw the answer. It came before the tool began to work, or at least before it was over.
            let tool = thing
                .ids
                .iter()
                .find_map(|id| self.all.things.find(Kind::Tool, id))
                .and_then(|p| self.all.things.get(p));
            let work = tool.and_then(|t| t.best(|s| s.begin.filter(|b| *b > begin.0)));
            end = work
                .map(|at| (at, Edge::Estimated("when the tool began to work".into())))
                .or(tool.and_then(Thing::ends).map(|at| (at, Edge::Open)));
        }
        if end.is_none() && kind == Kind::Hook && thing.name().as_deref() == Some("PermissionRequest") {
            // If one of them decides, Claude Code goes on and never says that they are over.
            let who = thing.who();
            let asked = self.all.things.of(Kind::Permission).filter_map(|(_, t)| {
                let same = who.is_none() || t.who().is_none() || t.who() == who;
                Some((t.begins()?, t.ends()?)).filter(|(from, to)| same && (*from..=*to).contains(&begin.0))
            });
            end = asked.map(|(_, to)| to).min().map(|at| (at, Edge::Estimated("the answer that it gave".into())));
        }
        let end = end.unwrap_or((self.open_until(begin.0, until).max(begin.0), Edge::Open));
        let phase = match kind {
            Kind::Request => {
                if thing.best(Sight::firsts).is_some() {
                    Phase::Generation
                } else {
                    Phase::Unknown
                }
            }
            Kind::Tool => {
                let name = thing.name().unwrap_or_default();
                if launches(&name) {
                    // What an agent does is its own. Without an agent, nobody can tell what goes on in there.
                    let known =
                        thing.ids.iter().filter_map(|id| self.names.get(id)).any(|id| self.seen.contains_key(id));
                    if known { Phase::Runtime } else { Phase::Unknown }
                } else if thing.best(|s| s.server.clone()).is_some() {
                    Phase::Mcp
                } else if thing.sights.values().any(|s| s.build) {
                    Phase::Build
                } else {
                    Phase::Tools
                }
            }
            Kind::Permission => Phase::Permission,
            Kind::Hook => Phase::Hooks,
            Kind::McpConnection => Phase::Mcp,
            Kind::Compaction => Phase::Compaction,
            _ => Phase::Validation,
        };
        let mut piece = self.piece(kind, phase, Some(thing), begin, end);
        if kind == Kind::Request {
            piece.name = thing.best(|s| s.model.clone()).unwrap_or_default();
            piece.ok = (piece.end_is != Edge::Open).then_some(!failed(thing));
        }
        if kind == Kind::Check {
            piece.who = Who::Main;
        }
        let request = self.put(piece.clone(), 0, Some(place));
        if kind == Kind::Request {
            self.inside_request(request, thing, &piece);
        }
    }

    /// The waits inside of a request.
    fn inside_request(&mut self, request: usize, thing: &Thing, piece: &Piece) {
        let part = |kind, phase, begin: (u64, Edge), end: (u64, Edge)| Piece {
            kind,
            phase,
            begin_ns: begin.0,
            end_ns: end.0,
            begin_is: begin.1,
            end_is: end.1,
            ok: None,
            ..piece.clone()
        };
        let first = thing.best_from(Sight::firsts).map(|(at, c)| (at.clamp(piece.begin_ns, piece.end_ns), c.source));
        if let Some((at, source)) = first
            && at > piece.begin_ns
        {
            let begin = (piece.begin_ns, piece.begin_is.clone());
            self.put(part(Kind::Waiting, Phase::Waiting, begin, (at, Edge::Said(source))), request, None);
        }
        let Some((source, failures)) = tries(thing) else { return };
        for (n, failure) in failures.iter().enumerate() {
            let Some(wait) = failure.wait.filter(|_| !failure.last) else { continue };
            let next = failures.get(n + 1).map(|f| f.at);
            let answer = first.map(|f| f.0).filter(|at| *at > failure.at);
            let end =
                [Some(failure.at.saturating_add(wait)), next, answer, Some(piece.end_ns)].into_iter().flatten().min();
            let (begin, end) = (failure.at.max(piece.begin_ns), end.unwrap_or(failure.at));
            if begin < end {
                let edge = Edge::Said(source);
                self.put(part(Kind::Backoff, Phase::Backoff, (begin, edge.clone()), (end, edge)), request, None);
            }
        }
    }

    /// Says what is inside of what.
    fn parents(&mut self) {
        let agents: BTreeMap<Who, usize> = self
            .drafts
            .iter()
            .enumerate()
            .filter(|(_, d)| d.piece.kind == Kind::Agent)
            .map(|(i, d)| (d.piece.who.clone(), i))
            .collect();
        // The shells, by when they begin, to find the one that a build runs in.
        let mut shells: Vec<(Span, usize)> = self
            .drafts
            .iter()
            .enumerate()
            .filter(|(_, d)| d.piece.kind == Kind::Tool && matches!(d.piece.name.as_str(), "Bash" | "PowerShell"))
            .map(|(i, d)| (d.piece.span(), i))
            .collect();
        shells.sort_unstable();
        for i in 1..self.drafts.len() {
            let draft = &self.drafts[i];
            let Some(thing) = draft.thing.and_then(|t| self.all.things.get(t)) else {
                if draft.piece.kind == Kind::Queue {
                    self.shell_of(i, &shells);
                }
                continue;
            };
            let home = agents.get(&draft.piece.who).copied().unwrap_or(0);
            let tool = |id: &str| {
                let id = id.split('/').nth(1).unwrap_or(id);
                self.by_thing.get(&self.all.things.find(Kind::Tool, id)?).copied()
            };
            let parent = match draft.piece.kind {
                Kind::Agent => {
                    let launcher = self.launcher(thing).and_then(|(place, _)| self.by_thing.get(&place)).copied();
                    let by_name = thing.best(|s| s.parent.clone()).and_then(|p| self.names.get(&p)).cloned();
                    let by_name = by_name.and_then(|id| agents.get(&Who::Agent(id))).copied();
                    match launcher {
                        // It lives on after that tool, so it is only inside of who used it.
                        Some(tool) if self.drafts[tool].piece.end_ns < draft.piece.end_ns => {
                            agents.get(&self.drafts[tool].piece.who).copied().or(by_name).unwrap_or(0)
                        }
                        Some(tool) => tool,
                        None => by_name.unwrap_or(0),
                    }
                }
                Kind::Permission | Kind::Hook => thing.ids.iter().find_map(|id| tool(id)).unwrap_or(home),
                Kind::Build => {
                    self.shell_of(i, &shells);
                    continue;
                }
                Kind::Check | Kind::McpConnection => 0,
                _ => home,
            };
            self.drafts[i].parent = parent;
            // What is about a tool is of whom that tool is.
            let owner = &self.drafts[parent].piece;
            if self.drafts[i].piece.who == Who::Unsaid && owner.kind == Kind::Tool {
                self.drafts[i].piece.who = owner.who.clone();
            }
        }
        self.break_circles();
    }

    /// The smallest use of a shell that a build is inside of.
    fn shell_of(&mut self, build: usize, shells: &[(Span, usize)]) {
        let (begin, end) = self.drafts[build].piece.span();
        let until = shells.partition_point(|((from, _), _)| *from <= begin);
        let around = shells[..until].iter().rev().take(4096).filter(|((_, to), _)| *to >= end);
        if let Some(&(_, shell)) = around.min_by_key(|((from, to), i)| (to - from, *i)) {
            self.drafts[build].parent = shell;
            self.drafts[build].piece.who = self.drafts[shell].piece.who.clone();
            self.drafts[build].piece.joined = Some("the smallest use of a shell that it is inside of".into());
        }
    }

    /// If somebody says that two agents launched each other, one of them is of the main one.
    fn break_circles(&mut self) {
        let mut safe = vec![false; self.drafts.len()];
        safe[0] = true;
        for i in 1..self.drafts.len() {
            let mut way = Vec::new();
            let mut at = i;
            while !safe[at] {
                if way.contains(&at) {
                    self.drafts[at].parent = 0;
                    break;
                }
                way.push(at);
                at = self.drafts[at].parent;
            }
            for step in way {
                safe[step] = true;
            }
        }
    }

    /// The agents that have a session where nobody else works. A native one works in the session of whoever launched it.
    fn apart(&self) -> BTreeSet<AgentId> {
        let mut alone: BTreeMap<AgentId, bool> = BTreeMap::new();
        for workers in self.all.workers.values() {
            let of = |id: &String| self.names.get(id).cloned().unwrap_or_else(|| AgentId::from(id.as_str()));
            let workers: BTreeSet<Option<AgentId>> = workers.iter().map(|one| one.as_ref().map(of)).collect();
            for agent in workers.iter().flatten() {
                *alone.entry(agent.clone()).or_insert(true) &= workers.len() == 1;
            }
        }
        alone.into_iter().filter(|(_, alone)| *alone).map(|(agent, _)| agent).collect()
    }

    fn finish(self) -> Built {
        let mut order: Vec<usize> = (1..self.drafts.len()).collect();
        // By when they begin, and what is around goes before what is inside.
        order.sort_by(|&a, &b| {
            let key = |i: usize| {
                let p = &self.drafts[i].piece;
                (p.begin_ns, std::cmp::Reverse(p.end_ns), p.kind, &p.who, &p.id, &p.name)
            };
            key(a).cmp(&key(b)).then(a.cmp(&b))
        });
        order.insert(0, 0);
        let mut place = vec![0; order.len()];
        for (new, &old) in order.iter().enumerate() {
            place[old] = new;
        }
        let mut built = Built {
            timeline: Timeline { begin_ns: self.begin, end_ns: self.end, pieces: Vec::new(), requests: Vec::new() },
            inputs: BTreeMap::new(),
            end_said: self.all.finish.is_some(),
            builds_told: false,
            background: BTreeMap::new(),
            launched: BTreeMap::new(),
            first_seen: self.seen.iter().map(|(id, span)| (id.clone(), span.0)).collect(),
            requests_from: BTreeSet::new(),
            apart: self.apart(),
        };
        for (new, &old) in order.iter().enumerate() {
            let draft = &self.drafts[old];
            let mut piece = draft.piece.clone();
            piece.parent = (new > 0).then(|| place[draft.parent]);
            if let Some(thing) = draft.thing.and_then(|t| self.all.things.get(t)) {
                match (piece.kind, &piece.who) {
                    (Kind::Request, _) => {
                        built.requests_from.extend(piece.seen_by.iter().copied());
                        built.timeline.requests.push(request(new, thing));
                    }
                    (Kind::Tool, _) => {
                        built.builds_told |= piece.phase == Phase::Build;
                        if let Some(input) = thing.best(|s| s.input.clone()) {
                            built.inputs.insert(new, input);
                        }
                    }
                    (Kind::Build, _) => built.builds_told = true,
                    (Kind::Agent, Who::Agent(id)) => {
                        if let Some(background) = thing.best(|s| s.background) {
                            built.background.insert(id.clone(), background);
                        }
                        let tool = self.launcher(thing).and_then(|(_, tool)| tool.begins());
                        if let Some(at) = tool.or(thing.begins()) {
                            built.launched.insert(id.clone(), at);
                        }
                    }
                    _ => {}
                }
            }
            built.timeline.pieces.push(piece);
        }
        built
    }
}

/// What a command ended with, or why nobody knows it. Nothing for what is not a command.
fn exit_code(kind: Kind, thing: Option<&Thing>, end: &Edge) -> Option<Observed<i32>> {
    let name = thing.and_then(Thing::name).unwrap_or_default();
    let is_command = match kind {
        Kind::Tool => matches!(name.as_str(), "Bash" | "PowerShell"),
        Kind::Build | Kind::Check => true,
        _ => false,
    };
    if !is_command {
        return None;
    }
    let said = thing.and_then(|thing| thing.best(|sight| sight.exit_code.clone()));
    let ok = thing.and_then(|thing| thing.best(|sight| sight.ok));
    Some(said.unwrap_or_else(|| {
        Observed::unknown(match (end, ok) {
            (Edge::Open, _) => "nobody saw it end",
            (_, Some(true)) => "it went well, and Claude Code says a return code only when a command fails",
            _ => "no source says it",
        })
    }))
}

/// Whether nobody got an answer in the end.
fn failed(thing: &Thing) -> bool {
    match thing.best(|s| s.ok) {
        Some(ok) => !ok,
        None => thing.ended_badly(),
    }
}

fn request(piece: usize, thing: &Thing) -> Request {
    let failed = failed(thing);
    // What each one saw fail, without the failure that was the end of it. The provider does not know which one that was.
    let again = |source: Source, failures: &[Failure]| {
        let has_last = failures.iter().any(|f| f.last) || source == Source::Sim;
        failures.len().saturating_sub(usize::from(failed && has_last))
    };
    let seen = thing.sights.iter().map(|(c, s)| again(c.source, &s.failures)).max().unwrap_or(0) as u32;
    // Who only tells of the last try says which one it was.
    let attempts =
        thing.sights.values().filter_map(|s| s.attempts.max(s.failures.iter().filter_map(|f| f.attempt).max()));
    let numbered = attempts.max().unwrap_or(1).saturating_sub(1);
    let retries = seen.max(numbered);
    let (source, told) = tries(thing).unwrap_or((Source::Cli, &[]));
    let limits = told[..again(source, told)].iter().filter(|f| matches!(f.status, Some(429 | 529))).count() as u32;
    let usage = join::tokens(thing);
    let ttft = thing.sights.iter().rev().find_map(|(channel, sight)| {
        let from_first = || Some(sight.firsts()?.saturating_sub(sight.begins()?));
        Some((crate::math::ms(sight.first_after.or_else(from_first)?), channel.source))
    });
    let chunks = thing.sights.iter().rev().find(|(_, s)| !s.chunks.is_empty());
    Request {
        piece,
        model: thing.best(|s| s.model.clone()),
        first_ns: thing.best(Sight::firsts),
        ttft_ms: ttft.filter(|_| !failed),
        usage: usage.map(|(usage, _)| usage),
        output_counted: usage.is_some_and(|(_, counted)| counted),
        cost_usd: thing.best(|s| s.cost),
        retries,
        throttled: (seen >= retries).then_some(limits),
        failed,
        statuses: told.iter().map(|f| f.status).collect(),
        chunks: chunks.map(|(_, s)| s.chunks.clone()).unwrap_or_default(),
        chunks_from: chunks.map(|(c, _)| c.source),
    }
}

/// The pieces that these agents do themselves, without what they launch, and nothing twice.
pub(crate) fn busy(timeline: &Timeline, who: &Who) -> Vec<Span> {
    let own = timeline.pieces.iter().filter(|p| p.who == *who && !matches!(p.kind, Kind::Agent | Kind::Run));
    union(own.filter(|p| !timeline.launches(p)).map(Piece::span).collect())
}
