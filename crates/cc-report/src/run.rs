//! One run: its timeline by agent, its critical path, where the time went, and what nobody knows of it.

use crate::doc::{Block, Doc, Table};
use crate::experiment::RunRow;
use crate::say;
use anyhow::{Context, Result, bail};
use jiff::Timestamp;
use lab_core::environment::Environment;
use lab_core::event::{Body, Event, Source};
use lab_core::incident::Touch;
use lab_core::lab::Lab;
use lab_core::run::{Dataset, RunRecord};
use lab_core::{ExperimentId, Observed, RunId, folder};
use lab_stats::compare;
use lab_store::{EVENTS, RECORD, Raw, Store, Which};
use lab_trace::{Agent, Kind, Lane, Phase, Piece, Program, ProgramKind, Runs, Trace, View, Who};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};

/// How many pieces of a timeline are kept for a report. The shortest ones go first.
pub const PIECES: usize = 2000;

/// The most that is read of a run that goes on. Whoever writes more has to wait for its end.
const LARGEST: u64 = 512 << 20;

/// A run whose events nobody has added to for this long is not going on any more.
const QUIET: i64 = 15 * 60;

/// Everything that can be said of one run.
#[derive(Debug, Clone, Serialize)]
pub struct RunReport {
    /// Which one.
    pub run_id: RunId,
    /// Where its numbers come from. Nothing if it goes on and nobody can tell yet.
    pub dataset: Option<Dataset>,
    /// What whoever reads the numbers has to know, if they are not real.
    pub warning: Option<&'static str>,
    /// Whether it has not ended.
    pub goes_on: bool,
    /// Of which experiment, if it is of one.
    pub experiment: Option<ExperimentId>,
    /// The arm.
    pub arm: Option<String>,
    /// The task, and how it ran.
    pub task: Option<String>,
    /// When it began.
    pub started: Option<Timestamp>,
    /// How it ended, if it has.
    pub ended: Option<RunRow>,
    /// Where it ran.
    pub environment: Option<Environment>,
    /// Where the time went.
    pub phases: Option<Phases>,
    /// The timeline. Nothing if its events are not here.
    pub view: Option<View>,
    /// How many builds there were, in the same steps as the series of the timeline.
    pub builds: Option<Builds>,
    /// Every number, with how we know it or why we do not.
    pub metrics: BTreeMap<String, Observed<f64>>,
    /// What each agent did, the main one first and then the ones that lived longest. Nothing if its events are not here.
    pub agents: Option<Agents>,
    /// What each program used, Claude Code and all that it started. Who used most of the processor is the first. Empty if
    /// nobody said it. A name can be private.
    pub programs: Vec<Program>,
    /// What else has to be known.
    pub notes: Vec<String>,
}

/// How many agents a report has at most, and how many of those a terminal shows.
const AGENTS: usize = 100;
const AGENTS_SHOWN: usize = 20;
/// How many programs a terminal shows.
const PROGRAMS_SHOWN: usize = 20;

/// The agents of a run, with their figures.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Agents {
    /// The main one, and then those that lived longest.
    pub rows: Vec<AgentRow>,
    /// How many lived less than these and are not here.
    pub left_out: usize,
}

/// What one agent did. The times of an agent can go on at once, so they do not add up to its life.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AgentRow {
    /// Which one.
    pub who: Who,
    /// The same, short enough for a table.
    pub name: String,
    /// Who launched it, as short. The main one has nobody.
    pub parent: Option<String>,
    /// Whether it is a native agent or a process of its own.
    pub runs: Runs,
    /// How long it lived.
    pub life_ms: Observed<f64>,
    /// How many times it called a tool, also to launch another agent.
    pub tool_calls: Observed<f64>,
    /// How long it had some tool working.
    pub tools_ms: Observed<f64>,
    /// How long it waited for the model.
    pub waiting_ms: Observed<f64>,
    /// How long the model wrote for it.
    pub generating_ms: Observed<f64>,
    /// The tokens that it wrote.
    pub output_tokens: Observed<f64>,
    /// Those tokens for each second in which it was generating.
    pub tps_active: Observed<f64>,
}

impl Agents {
    fn of(trace: &Trace) -> Self {
        let all = &trace.agents;
        let ids: BTreeSet<&str> = all
            .iter()
            .filter_map(|agent| match &agent.who {
                Who::Agent(id) => Some(id.as_str()),
                _ => None,
            })
            .collect();
        let short = |who: &Who| match who {
            Who::Main => "main".to_owned(),
            Who::Agent(id) => short(id.as_str(), &ids).to_owned(),
            Who::Unsaid => "nobody says whose".to_owned(),
        };
        let mut order: Vec<&Agent> = all.iter().collect();
        let life = |agent: &Agent| agent.life_ns.1.saturating_sub(agent.life_ns.0);
        order.sort_by_key(|agent| (agent.who != Who::Main, std::cmp::Reverse(life(agent))));
        // Nobody can say whose some of the calls are, and then an agent can have more than those that were seen.
        let whose: usize = all.iter().map(|agent| agent.tools).sum();
        let nobodys = trace.timeline.of(Kind::Tool).count().saturating_sub(whose);
        let calls = |agent: &Agent| match trace.metrics.get("tool_calls") {
            Some(Observed::Unknown(why)) => Observed::Unknown(why.clone()),
            _ if nobodys > 0 => Observed::estimated(
                agent.tools as f64,
                format!("calls of the run of which nobody says whose they are: {nobodys}"),
            ),
            _ => Observed::Known(agent.tools as f64),
        };
        let row = |agent: &&Agent| AgentRow {
            who: agent.who.clone(),
            name: match &agent.agent_type {
                Some(kind) => format!("{} {}", kind.chars().take(24).collect::<String>(), short(&agent.who)),
                None => short(&agent.who),
            },
            parent: agent.parent.as_ref().map(short),
            runs: agent.runs,
            life_ms: agent.life_ms.clone(),
            tool_calls: calls(agent),
            tools_ms: agent.tools_ms.clone(),
            waiting_ms: agent.waiting_ms.clone(),
            generating_ms: agent.generating_ms.clone(),
            output_tokens: agent.output_tokens.clone(),
            tps_active: agent.tps_active.clone(),
        };
        Self { rows: order.iter().take(AGENTS).map(row).collect(), left_out: order.len().saturating_sub(AGENTS) }
    }

    fn table(&self) -> Table {
        let mut table = Table::new(&[
            "agent",
            "launched by",
            "runs as",
            ">lived",
            ">tool calls",
            ">tools",
            ">waiting",
            ">generating",
            ">tokens written",
            ">tokens/s, writing",
        ]);
        for one in self.rows.iter().take(AGENTS_SHOWN) {
            table.row(vec![
                one.name.clone(),
                one.parent.clone().unwrap_or_default(),
                match one.runs {
                    Runs::Native => "native agent".to_owned(),
                    Runs::Process => "own process".to_owned(),
                },
                say::observed("life_ms", &one.life_ms),
                say::observed("tool_calls", &one.tool_calls),
                say::observed("tools_ms", &one.tools_ms),
                say::observed("waiting_ms", &one.waiting_ms),
                say::observed("generating_ms", &one.generating_ms),
                say::observed("output_tokens", &one.output_tokens),
                say::observed("tps_active", &one.tps_active),
            ]);
        }
        table
    }

    /// How many a terminal does not show.
    fn hidden(&self) -> usize {
        self.rows.len().saturating_sub(AGENTS_SHOWN) + self.left_out
    }
}

/// The beginning of a name, as long as it takes to tell it from the others.
fn short<'a>(id: &'a str, all: &BTreeSet<&str>) -> &'a str {
    const LEAST: usize = 8;
    // What is a bit longer is said whole: cutting it would save nothing.
    if id.chars().count() <= LEAST + 4 {
        return id;
    }
    let ends = id.char_indices().map(|(at, _)| at).skip(LEAST);
    let alone = |end: &usize| !all.iter().any(|other| *other != id && other.starts_with(&id[..*end]));
    ends.into_iter().find(alone).map_or(id, |end| &id[..end])
}

/// Where the time went, along the critical path. The parts add up to the whole.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Phases {
    /// The parts, by their name in `docs/metrics.md`, from the longest to the shortest.
    pub parts: Vec<(String, f64)>,
    /// What they add up to.
    pub total_ms: f64,
    /// Why it is an estimate, if it is one.
    pub estimated: Option<String>,
}

/// Builds over time, on average in each step.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Builds {
    /// Those that ran.
    pub active: Observed<Vec<f64>>,
    /// Those that waited for their turn.
    pub waiting: Observed<Vec<f64>>,
    /// The most that ran at the same instant.
    pub peak: Observed<usize>,
}

impl Phases {
    fn new(mut parts: Vec<(String, f64)>, estimated: Option<String>) -> Self {
        parts.retain(|(_, time)| *time > 0.0);
        parts.sort_by(|one, other| other.1.total_cmp(&one.1).then_with(|| one.0.cmp(&other.0)));
        let total_ms = parts.iter().map(|(_, time)| time).sum();
        Self { parts, total_ms, estimated }
    }

    /// From the critical path.
    fn of_view(view: &View) -> Self {
        let parts = view.phases_ms.iter().map(|(phase, time)| (phase.metric().to_owned(), *time)).collect();
        Self::new(parts, view.path_estimated.clone())
    }

    /// From the record, if it has them and they are of the whole run.
    pub fn of_record(run: &RunRecord) -> Option<Self> {
        let phases = run.metrics.iter().filter(|(name, _)| name.starts_with("phase_") && name.ends_with("_ms"));
        let mut parts = Vec::new();
        let mut estimated = BTreeSet::new();
        for (name, value) in phases {
            match value {
                Observed::Known(time) => parts.push((name.clone(), *time)),
                Observed::Estimated { value, method } => {
                    parts.push((name.clone(), *value));
                    estimated.insert(method.clone());
                }
                Observed::Unknown(_) => {}
            }
        }
        let how = estimated.into_iter().collect::<Vec<_>>().join("; ");
        let found = Self::new(parts, (!how.is_empty()).then_some(how));
        let whole = run.tvc_ms.is_none_or(|whole| (whole - found.total_ms).abs() <= 1.0 + whole * 1e-6);
        (found.total_ms > 0.0 && whole).then_some(found)
    }

    /// The name of a part without what all of them have.
    pub fn word(name: &str) -> &str {
        name.trim_start_matches("phase_").trim_end_matches("_ms")
    }
}

/// How many builds there were in each step of the series: those that had a turn of `cc-resources`, or if none asked for one,
/// the commands that a source calls builds.
fn builds(trace: &Trace) -> Builds {
    let line = &trace.timeline;
    let step = trace.series.step_ms * 1e6;
    let length = (line.end_ns - line.begin_ns) as f64;
    let over_time = |pieces: &[&Piece]| {
        let mut all = vec![0.0; trace.series.agents.len()];
        for piece in pieces {
            let from = piece.begin_ns.clamp(line.begin_ns, line.end_ns) - line.begin_ns;
            let to = piece.end_ns.clamp(line.begin_ns, line.end_ns) - line.begin_ns;
            for (n, here) in all.iter_mut().enumerate() {
                let (start, end) = (n as f64 * step, ((n + 1) as f64 * step).min(length));
                let shared = (to as f64).min(end) - (from as f64).max(start);
                if shared > 0.0 {
                    *here += shared / (end - start);
                }
            }
        }
        all
    };
    let of = |kind: Kind| line.of(kind).map(|(_, piece)| piece).collect::<Vec<_>>();
    let (turns, queue) = (of(Kind::Build), of(Kind::Queue));
    if !turns.is_empty() || !queue.is_empty() {
        return Builds {
            active: Observed::Known(over_time(&turns)),
            waiting: Observed::Known(over_time(&queue)),
            peak: Observed::Known(at_once(&turns)),
        };
    }
    let why = |metric: &str| match trace.metrics.get(metric) {
        Some(Observed::Unknown(why)) => Some(why.clone()),
        _ => None,
    };
    let waiting = match why("queue_ms") {
        Some(why) => Observed::Unknown(why),
        None => Observed::Known(over_time(&queue)),
    };
    let commands: Vec<_> = of(Kind::Tool).into_iter().filter(|piece| piece.phase == Phase::Build).collect();
    if !commands.is_empty() {
        const HOW: &str = "the commands that Claude Code calls builds or tests, from their beginning to their end: none \
                           of them asked for a turn";
        return Builds {
            active: Observed::estimated(over_time(&commands), HOW),
            waiting,
            peak: Observed::estimated(at_once(&commands), HOW),
        };
    }
    // Nobody saw one. That is a zero only if somebody would have said it.
    match why(Phase::Build.metric()).or_else(|| why(Phase::Tools.metric())) {
        Some(why) => Builds { active: Observed::Unknown(why.clone()), waiting, peak: Observed::Unknown(why) },
        None => Builds { active: Observed::Known(over_time(&[])), waiting, peak: Observed::Known(0) },
    }
}

/// The most of these that there were at the same instant. Who ends when another one begins is not at the same time as it.
fn at_once(pieces: &[&Piece]) -> usize {
    let mut edges: Vec<(u64, bool)> = pieces
        .iter()
        .filter(|piece| piece.begin_ns < piece.end_ns)
        .flat_map(|piece| [(piece.begin_ns, true), (piece.end_ns, false)])
        .collect();
    edges.sort_unstable();
    let (mut now, mut peak) = (0_usize, 0);
    for (_, begins) in edges {
        now = if begins { now + 1 } else { now.saturating_sub(1) };
        peak = peak.max(now);
    }
    peak
}

/// What this run says, with at most this many pieces in its timeline.
pub fn report(store: &Store, run: &RunId, most: usize) -> Result<RunReport> {
    let record = store.run(run)?;
    let (raw, mut notes) = store.state(run)?;
    let trace = match raw {
        Raw::Here => Some(Trace::of(&store.events(run)?)),
        Raw::Away => {
            notes.push("its events were put away encrypted, so there is no timeline".to_owned());
            None
        }
        Raw::Gone => {
            notes.push("its events were deleted, so there is no timeline".to_owned());
            None
        }
        Raw::Never => {
            notes.push("nobody wrote its events, so there is no timeline".to_owned());
            None
        }
    };
    for incident in crate::experiment::incidents(store, &mut notes) {
        match incident.touches(&record) {
            Some(Touch::Yes) => notes.push(format!("it was in an incident of the {incident}")),
            Some(Touch::Perhaps) => {
                notes.push(format!(
                    "nobody knows when it ended, so it could have been in an incident of the {incident}"
                ));
            }
            None => {}
        }
    }
    Ok(ended(&record, trace.as_ref(), notes, most))
}

/// Puts the record and what its events mean together.
fn ended(run: &RunRecord, trace: Option<&Trace>, mut notes: Vec<String>, most: usize) -> RunReport {
    let mut metrics = BTreeMap::new();
    for metric in [
        "tvc_ms",
        "first_delivery_ms",
        "validation_ms",
        "cost_usd",
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
    ] {
        metrics.insert(metric.to_owned(), compare::value(run, metric));
    }
    if !run.outcome.accepted() {
        let why = format!("the work was not accepted: {}", run.outcome.word());
        metrics.insert("tvc_ms".to_owned(), Observed::unknown(why));
    }
    metrics.extend(run.metrics.clone());
    let view = trace.map(|trace| trace.view(most));
    if let Some(trace) = trace {
        for (name, value) in &trace.metrics {
            let unknown = metrics.get(name).is_none_or(|known| known.value().is_none());
            // Why there is no time to a right result, the record knows better.
            if unknown && name != "tvc_ms" {
                metrics.insert(name.clone(), value.clone());
            }
        }
        notes.extend(trace.notes.iter().cloned());
    }
    notes.extend(run.problems.iter().map(|problem| format!("it is in no statistic: {problem}")));
    RunReport {
        run_id: run.run_id.clone(),
        dataset: Some(run.dataset),
        warning: say::warning(run.dataset),
        goes_on: false,
        experiment: run.experiment.clone(),
        arm: Some(run.arm.clone()),
        task: Some(lab_stats::TaskKey::of(run).to_string()),
        started: Some(run.started.utc),
        ended: Some(RunRow::of(run, &[])),
        environment: Some(run.environment.clone()),
        phases: Phases::of_record(run).or_else(|| view.as_ref().map(Phases::of_view)),
        builds: trace.map(builds),
        agents: trace.map(Agents::of),
        programs: trace.map(|trace| trace.programs.clone()).unwrap_or_default(),
        view,
        metrics,
        notes,
    }
}

/// The run that somebody means: its whole name, its beginning if only one run begins like that, or `last`.
pub fn find(store: &Store, said: &str) -> Result<RunId> {
    let exact = RunId::new(said);
    if store.run(&exact).is_ok() {
        return Ok(exact);
    }
    let mut runs = Vec::new();
    for dataset in crate::experiment::DATASETS {
        runs.extend(store.runs(&Which::of(dataset))?.into_iter().map(|run| (run.dataset, run.started.utc, run.run_id)));
    }
    if said == "last" {
        // Somebody who asks for the last one does not mean what we invented, if there is anything else.
        let last = runs.into_iter().max_by_key(|(dataset, at, _)| (*dataset != Dataset::Demo, *at));
        return last.map(|(_, _, run)| run).context("there are no runs yet");
    }
    let mut like: Vec<RunId> =
        runs.into_iter().map(|(_, _, run)| run).filter(|run| run.as_str().starts_with(said)).collect();
    match (like.len(), said.is_empty()) {
        (1, false) => Ok(like.remove(0)),
        (0, _) | (_, true) => bail!("no run is called `{said}`"),
        (many, false) => bail!("{many} runs begin with `{said}`"),
    }
}

/// A run that goes on, read little by little.
#[derive(Debug)]
pub struct Live {
    run: RunId,
    events: Vec<Event>,
    read: u64,
    broken: u64,
    /// When somebody last wrote in it, in seconds since 1970.
    changed: i64,
}

impl Live {
    /// The runs that go on now: folders with events and without a record, where somebody has written lately. What we
    /// knew of them before goes in, and only what is new is read.
    pub fn look(lab: &Lab, mut before: Vec<Self>, now: Timestamp) -> std::io::Result<Vec<Self>> {
        let runs =
            folder::Folder::open(lab.root()).and_then(|root| root.enter("data")).and_then(|data| data.enter("runs"));
        let runs = match runs {
            Ok(runs) => runs,
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(problem) => return Err(problem),
        };
        let mut found = Vec::new();
        for (name, kind) in runs.entries()? {
            let Some(name) = name.to_str().filter(|name| !name.starts_with('.') && kind == folder::Kind::Folder) else {
                continue;
            };
            let Ok(inside) = runs.enter(name) else { continue };
            // It can end while we look, and then the database has it.
            if !matches!(inside.kind(RECORD), Ok(None)) || !matches!(inside.kind(EVENTS), Ok(Some(folder::Kind::File)))
            {
                continue;
            }
            let Ok(file) = inside.read(EVENTS) else { continue };
            let Ok(mark) = folder::Mark::of(&file) else { continue };
            if now.as_second() - mark.modified.0 > QUIET {
                continue;
            }
            let run = RunId::from(name);
            let known = before.iter().position(|one| one.run == run).map(|at| before.swap_remove(at));
            let mut live = known.filter(|one| one.read <= mark.bytes).unwrap_or(Self {
                run,
                events: Vec::new(),
                read: 0,
                broken: 0,
                changed: 0,
            });
            live.changed = mark.modified.0;
            live.read_more(file)?;
            found.push(live);
        }
        found.sort_by(|one, other| one.run.cmp(&other.run));
        Ok(found)
    }

    fn read_more(&mut self, mut file: std::fs::File) -> std::io::Result<()> {
        file.seek(SeekFrom::Start(self.read))?;
        let mut lines = BufReader::new(file.take(LARGEST.saturating_sub(self.read)));
        let mut line = Vec::new();
        while lines.read_until(b'\n', &mut line)? > 0 {
            // Without its end, somebody is still writing it.
            if line.last() != Some(&b'\n') {
                break;
            }
            self.read += line.len() as u64;
            match serde_json::from_slice(&line) {
                Ok(event) => self.events.push(event),
                Err(_) => self.broken += 1,
            }
            line.clear();
        }
        Ok(())
    }

    /// Which one.
    pub fn run(&self) -> &RunId {
        &self.run
    }

    /// How much of it was read, to know whether there is anything new.
    pub fn read(&self) -> u64 {
        self.read
    }

    /// What can be said of it until now.
    pub fn report(&self, store: &Store, most: usize) -> RunReport {
        let mut trace = Trace::of(&self.events);
        if let Some(waited @ Observed::Unknown(_)) = trace.metrics.get_mut("queue_ms") {
            *waited =
                Observed::unknown("nobody has said yet that a build had a turn: cc-bench says it when a run ends");
        }
        let view = trace.view(most);
        let said = self.events.iter().find_map(|event| match &event.body {
            Body::RunStarted(run) => Some(run.clone()),
            _ => None,
        });
        let experiment = said.as_ref().and_then(|run| run.experiment.clone());
        let simulated = self.events.iter().any(|event| event.source == Source::Sim)
            || experiment
                .as_ref()
                .and_then(|id| store.experiment(id).ok().flatten())
                .is_some_and(|experiment| crate::experiment::simulates(&experiment));
        let dataset = simulated.then_some(Dataset::Simulated);
        let mut notes = vec!["it goes on, so all of this can change, and nobody has accepted anything".to_owned()];
        if !simulated {
            notes.push("until it ends nobody says whether its numbers are real".to_owned());
        }
        if self.broken > 0 {
            notes.push(format!("{} lines of its events make no sense", self.broken));
        }
        if self.read >= LARGEST {
            notes.push("it has written so much that the rest is read when it ends".to_owned());
        }
        notes.extend(trace.notes.iter().cloned());
        RunReport {
            run_id: self.run.clone(),
            dataset,
            warning: dataset.and_then(say::warning),
            goes_on: true,
            experiment,
            arm: said.as_ref().and_then(|run| run.arm.clone()),
            task: said.and_then(|run| run.task).map(|task| task.to_string()),
            started: self.events.first().map(|event| event.at.utc),
            ended: None,
            environment: None,
            phases: Some(Phases::of_view(&view)),
            builds: Some(builds(&trace)),
            agents: Some(Agents::of(&trace)),
            programs: trace.programs.clone(),
            metrics: trace.metrics.clone(),
            view: Some(view),
            notes,
        }
    }
}

/// How many characters a line of the timeline has.
const WIDE: usize = 72;
/// How many commands that failed are in the report.
const FAILED: usize = 50;
/// How many agents are drawn in a terminal.
const LANES: usize = 60;

impl RunReport {
    /// For people.
    pub fn doc(&self) -> Doc {
        let mut doc = Doc::new();
        let title = format!("Run {}", self.run_id);
        doc.title(self.dataset.map_or_else(|| title.clone(), |dataset| say::heading(dataset, &title)));
        if let Some(warning) = self.warning {
            doc.warning(warning);
        }
        let mut about = Vec::new();
        let mut add = |name: &str, value: Option<String>| {
            about.extend(value.map(|value| format!("{name}: {value}")));
        };
        add("experiment", self.experiment.as_ref().map(ToString::to_string));
        add("arm", self.arm.clone());
        add("task", self.task.clone());
        add("began", self.started.map(|at| at.to_string()));
        if self.goes_on {
            add("outcome", Some("it goes on".to_owned()));
        }
        add(
            "outcome",
            self.ended.as_ref().map(|run| {
                if run.why.is_empty() { run.outcome.to_owned() } else { format!("{}: {}", run.outcome, run.why) }
            }),
        );
        if let Some(environment) = &self.environment {
            add("on", environment.os.clone());
            let claude = environment.claude.as_ref();
            add("Claude Code", claude.and_then(|claude| claude.version.clone()));
            add("model", claude.and_then(|claude| claude.model.clone()));
            add("effort", claude.and_then(|claude| claude.effort.clone()));
            let terminal = claude.and_then(|claude| claude.terminal.as_ref());
            add(
                "terminal",
                terminal.map(|one| format!("{} {}", one.name, one.version.as_deref().unwrap_or("of unknown version"))),
            );
        }
        doc.list(about);
        doc.list(self.notes.clone());
        if let Some(view) = &self.view {
            doc.section(self.heading("Timeline by agent"));
            doc.push(Block::Drawing(drawing(view)));
        }
        if let Some(agents) = &self.agents {
            doc.table(&self.heading("Agents, the longest lives first"), agents.table());
            let mut about = "What an agent does can go on at once, so its times do not add up to its life.".to_owned();
            if agents.hidden() > 0 {
                about.push_str(&format!(" {} that lived less are not shown.", say::many(agents.hidden(), "agent")));
            }
            doc.text(about);
        }
        if let Some(view) = &self.view {
            let (table, more) = failed_commands(view);
            doc.table(&self.heading("Commands that failed"), table);
            if more > 0 {
                doc.text(format!("And {more} more, that began later."));
            }
        }
        if let Some(phases) = &self.phases {
            doc.table(&self.heading("Where the time went, along the critical path"), phases_table(phases));
            if let Some(why) = &phases.estimated {
                doc.text(format!("It is an estimate: {why}"));
            }
        }
        if !self.programs.is_empty() {
            doc.table(&self.heading("What each program used"), programs_table(&self.programs));
            let mut about =
                "The times are of each one alone, and add up to `claude_cpu_ms`. The memory is the most that \
                             all of one name had at once. Which ones are servers of MCP is an estimate."
                    .to_owned();
            let hidden = self.programs.len().saturating_sub(PROGRAMS_SHOWN);
            if hidden > 0 {
                about.push_str(&format!(" {} that used less are not shown.", say::many(hidden, "program")));
            }
            doc.text(about);
        }
        let mut rules = Table::new(&["rule", "was it kept", "why nobody knows"]);
        for (name, was) in self.ended.iter().flat_map(|run| &run.rules) {
            rules.row(match was {
                Observed::Unknown(why) => vec![name.clone(), say::UNKNOWN.to_owned(), why.clone()],
                was => vec![name.clone(), was.value().map(ToString::to_string).unwrap_or_default(), String::new()],
            });
        }
        doc.table(&self.heading("Rules"), rules);
        let mut known = Table::new(&["metric", ">value", "how we know"]);
        let mut unknown = Table::new(&["metric", "why nobody knows"]);
        for (name, value) in &self.metrics {
            match value {
                Observed::Unknown(why) => unknown.row(vec![name.clone(), why.clone()]),
                value => {
                    let how = say::how(value);
                    let how = if how.is_empty() { "measured".to_owned() } else { how };
                    known.row(vec![name.clone(), say::observed(name, value), how]);
                }
            }
        }
        doc.table(&self.heading("Metrics"), known);
        doc.table(&self.heading("What is unknown"), unknown);
        doc
    }

    fn heading(&self, text: &str) -> String {
        self.dataset.map_or_else(|| text.to_owned(), |dataset| say::heading(dataset, text))
    }
}

fn programs_table(programs: &[Program]) -> Table {
    let mut table = Table::new(&["program", "kind", ">processor", ">most memory", ">most at once"]);
    for one in programs.iter().take(PROGRAMS_SHOWN) {
        let name = match (&one.name, &one.waited_by) {
            (Some(name), _) => name.clone(),
            (None, Some(who)) => format!("(ended unseen, and {who} waited)"),
            (None, None) => "(ended unseen)".to_owned(),
        };
        let kind = match one.kind {
            ProgramKind::Itself => "Claude Code",
            ProgramKind::Compilers => "compilers",
            ProgramKind::Mcp => "server of MCP",
            ProgramKind::Others => "others",
        };
        let unseen = one.name.is_none();
        let memory = one.max_rss_bytes.map_or_else(|| say::UNKNOWN.to_owned(), |bytes| say::bytes(bytes as f64));
        table.row(vec![
            name,
            kind.to_owned(),
            one.cpu_ms.map_or_else(|| say::UNKNOWN.to_owned(), say::time),
            if unseen { say::UNKNOWN.to_owned() } else { memory },
            if unseen { say::UNKNOWN.to_owned() } else { one.max_processes.to_string() },
        ]);
    }
    table
}

/// The commands of Claude Code, the builds and the checks that failed, by when they began, and how many more there are.
fn failed_commands(view: &View) -> (Table, usize) {
    let pieces = view.lanes.iter().flat_map(|lane| lane.pieces.iter().map(move |piece| (lane, piece)));
    let mut failed: Vec<_> = pieces
        .filter_map(|(lane, piece)| Some((lane, piece, piece.exit_code.as_ref()?)))
        .filter(|(_, piece, _)| piece.ok == Some(false))
        .collect();
    failed.sort_by(|one, other| one.1.begin_ms.total_cmp(&other.1.begin_ms));
    let mut table = Table::new(&["command", "of", ">from", ">took", ">return code", "how we know"]);
    for (lane, piece, code) in failed.iter().take(FAILED) {
        let how = say::how(code);
        table.row(vec![
            piece.name.clone(),
            name(lane),
            exact(piece.begin_ms),
            exact(piece.end_ms - piece.begin_ms),
            code.value().map_or_else(|| "unknown".to_owned(), i32::to_string),
            if how.is_empty() { "measured".to_owned() } else { how },
        ]);
    }
    (table, failed.len().saturating_sub(FAILED))
}

/// The parts and their sum.
pub fn phases_table(phases: &Phases) -> Table {
    let mut table = Table::new(&["phase", ">time", ">of the whole", ""]);
    for (name, time) in &phases.parts {
        let share = time / phases.total_ms;
        table.row(vec![
            Phases::word(name).to_owned(),
            exact(*time),
            say::percent(share),
            "#".repeat((share * 40.0).round() as usize),
        ]);
    }
    table.row(vec!["all".to_owned(), exact(phases.total_ms), "100%".to_owned(), String::new()]);
    table
}

/// Seconds with one digit more, always the same ones, so that whoever adds them up gets the sum.
fn exact(ms: f64) -> String {
    if ms < 1000.0 { format!("{ms:.1} ms") } else { format!("{:.1} s", ms / 1000.0) }
}

/// The letter of a phase.
fn letter(phase: Phase) -> char {
    match phase {
        Phase::Validation => 'v',
        Phase::Compaction => 'c',
        Phase::Permission => 'p',
        Phase::Backoff => 'r',
        Phase::Hooks => 'h',
        Phase::Build => 'b',
        Phase::Mcp => 'm',
        Phase::Tools => 't',
        Phase::Waiting => 'w',
        Phase::Generation => 'g',
        Phase::Unknown => 'u',
        Phase::Runtime => 'o',
    }
}

/// Who an agent is, for people.
pub fn name(lane: &Lane) -> String {
    match (&lane.who, &lane.agent_type) {
        (Who::Main, _) => "main".to_owned(),
        (Who::Agent(id), Some(kind)) => format!("{kind} {id}"),
        (Who::Agent(id), None) => id.to_string(),
        (Who::Unsaid, _) => "nobody says whose".to_owned(),
    }
}

/// The timeline with letters. What is on the critical path is in capitals.
fn drawing(view: &View) -> Vec<String> {
    let mut lines = Vec::new();
    if view.length_ms <= 0.0 {
        return vec!["nothing took any time".to_owned()];
    }
    let step = view.length_ms / WIDE as f64;
    let mut used = BTreeSet::new();
    for lane in view.lanes.iter().take(LANES) {
        let mut line = String::with_capacity(WIDE);
        for n in 0..WIDE {
            let at = (n as f64 + 0.5) * step;
            let on = |begin: f64, end: f64| begin <= at && at < end;
            let path = view.path.iter().find(|one| on(one.begin_ms, one.end_ms) && one.who == lane.who);
            // If several things go on at once, the first one in the order of the phases has it.
            let phase = path
                .map(|one| one.phase)
                .or_else(|| lane.pieces.iter().filter(|one| on(one.begin_ms, one.end_ms)).map(|one| one.phase).min());
            line.push(match phase {
                Some(phase) => {
                    used.insert(phase);
                    if path.is_some() { letter(phase).to_ascii_uppercase() } else { letter(phase) }
                }
                None if on(lane.begin_ms, lane.end_ms) => '.',
                None => ' ',
            });
        }
        let label: String = format!("{}{}", " ".repeat(lane.depth.min(6)), name(lane)).chars().take(22).collect();
        lines.push(format!("{label:<22} |{line}|"));
    }
    if view.lanes.len() > LANES {
        lines.push(format!("and {} agents more: they are in --json and in the dashboard", view.lanes.len() - LANES));
    }
    let end = say::time(view.length_ms);
    lines.push(format!("{:<22}  0{end:>rest$}", "", rest = WIDE - 1));
    let words: Vec<String> =
        used.iter().map(|phase| format!("{} {}", letter(*phase), Phases::word(phase.metric()))).collect();
    lines.push(format!("In capitals, the critical path. {}", words.join(", ")));
    if view.left_out > 0 {
        lines.push(format!("{} short pieces are not drawn", view.left_out));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_as_short_as_it_can_be_told_apart() {
        let all: BTreeSet<&str> = ["a1b2c3d4e5f60718", "a1b2c3d4e9f60718", "ffee00112233445566", "demo-01"].into();
        assert_eq!(short("a1b2c3d4e5f60718", &all), "a1b2c3d4e5");
        assert_eq!(short("ffee00112233445566", &all), "ffee0011");
        assert_eq!(short("demo-01", &all), "demo-01");
        // Letters of more than one byte are not cut in the middle, and one that begins like another is whole.
        let odd: BTreeSet<&str> = ["ñandú-ñandú-ñandú", "ñandú-ñandú-ñandú-2"].into();
        assert_eq!(short("ñandú-ñandú-ñandú", &odd), "ñandú-ñandú-ñandú");
        assert_eq!(short("ñandú-ñandú-ñandú-2", &odd), "ñandú-ñandú-ñandú-");
    }
}
