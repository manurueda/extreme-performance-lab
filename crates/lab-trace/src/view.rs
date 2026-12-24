//! The same as a dashboard wants it: milliseconds from t0, and no more points than a screen can show.

use crate::agents::Agent;
use crate::gather::Gathered;
use crate::math::ms;
use crate::path::Path;
use crate::timeline::{Kind, Phase, Timeline, Who};
use crate::tokens::Flow;
use lab_core::Observed;
use lab_core::event::{Pressure, Thermal};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How many points a series has at most.
const POINTS: u64 = 600;

/// What a dashboard draws of one run. All times are milliseconds from t0, and what came before t0 is negative.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// How long the run took.
    pub length_ms: f64,
    /// The timeline, with a lane for each agent. The main one is the first.
    pub lanes: Vec<Lane>,
    /// The critical path, without holes.
    pub path: Vec<Step>,
    /// How long the path is in each phase. They add up to the whole.
    pub phases_ms: BTreeMap<Phase, f64>,
    /// Why the path is an estimate, if it is one.
    pub path_estimated: Option<String>,
    /// What changes over time.
    pub series: Series,
    /// How many pieces are not here because they were too many. They are the shortest ones.
    pub left_out: usize,
}

/// What one agent did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    /// Whose lane it is.
    pub who: Who,
    /// What Claude Code calls this type of agent.
    pub agent_type: Option<String>,
    /// Who launched it.
    pub parent: Option<Who>,
    /// How many agents there are above it.
    pub depth: usize,
    /// When it began.
    pub begin_ms: f64,
    /// When it ended.
    pub end_ms: f64,
    /// Whether both were said by somebody.
    pub sure: bool,
    /// What it did, by when it began.
    pub pieces: Vec<Block>,
}

/// A piece of the timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// Its place in the timeline.
    pub piece: usize,
    /// What it is.
    pub kind: Kind,
    /// The tool, the model, the check, …
    pub name: String,
    /// What its time counts as.
    pub phase: Phase,
    /// When it began.
    pub begin_ms: f64,
    /// When it ended.
    pub end_ms: f64,
    /// Whether both were said by somebody.
    pub sure: bool,
    /// Whether it went well, if somebody says so.
    pub ok: Option<bool>,
    /// What the command ended with. Nothing if this is not a command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<Observed<i32>>,
}

/// A part of the critical path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// When it began.
    pub begin_ms: f64,
    /// When it ended.
    pub end_ms: f64,
    /// What its time counts as.
    pub phase: Phase,
    /// Whose it is.
    pub who: Who,
    /// The piece that it is of. Nothing between one and the next.
    pub piece: Option<usize>,
}

/// What changes over time, in steps of the same length.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Series {
    /// How long each step is.
    pub step_ms: f64,
    /// How many subagents were alive, on average in each step.
    pub agents: Vec<f64>,
    /// Tokens written for each second, by all the agents. Always an estimate, because nobody says when each one came.
    pub tokens_per_s: Observed<Vec<f64>>,
    /// How the machine was. Only the steps in which somebody looked, and the last thing that they saw. Of the pressure of
    /// the memory and of the heat, the worst in the step, so that a short moment is not lost.
    pub host: Vec<HostPoint>,
}

/// How the machine was at some moment.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HostPoint {
    /// When.
    pub at_ms: f64,
    /// How busy the processors were, from 0 to 1.
    pub cpu: Option<f64>,
    /// How busy the graphics processor was, from 0 to 1.
    pub gpu: Option<f64>,
    /// Memory that nobody could take back.
    pub memory_used_bytes: Option<u64>,
    /// Swap in use.
    pub swap_used_bytes: Option<u64>,
    /// What the processors drew, in watts. On a Mac, what the whole machine did.
    pub power_w: Option<f64>,
    /// How short of memory the system said it was.
    pub memory_pressure: Option<Pressure>,
    /// How hot the system said it was.
    pub thermal: Option<Thermal>,
    /// The temperature of the processor, in degrees Celsius.
    pub temperature_c: Option<f64>,
}

/// Works out the series. They are part of the trace, because they need events that the trace does not keep.
pub(crate) fn series(all: &Gathered, timeline: &Timeline, flow: &Flow) -> Series {
    let (from, to) = (timeline.begin_ns, timeline.end_ns);
    // Whole seconds, unless the run is so short that there would be nothing to see.
    let length = to - from;
    let step =
        if length < 20_000_000_000 { 100_000_000 } else { 1_000_000_000 * length.div_ceil(POINTS * 1_000_000_000) };
    let count = length.div_ceil(step) as usize;
    let place = |at: u64| (from..to).contains(&at).then(|| ((at - from) / step) as usize);
    // The last step can be shorter than the others.
    let long = |n: usize| (length - n as u64 * step).min(step) as f64;

    let mut agents = vec![0.0; count];
    for (_, piece) in timeline.of(Kind::Agent) {
        let (begin, end) = (piece.begin_ns.clamp(from, to), piece.end_ns.clamp(from, to));
        if begin >= end {
            continue;
        }
        for n in (begin - from) / step..=(end - 1 - from) / step {
            let start = from + n * step;
            agents[n as usize] += (end.min(start.saturating_add(step)) - begin.max(start)) as f64 / long(n as usize);
        }
    }
    let mut tokens = vec![0.0; count];
    for &(at, written) in &flow.points {
        if let Some(n) = place(at) {
            tokens[n] += written / (long(n) / 1e9);
        }
    }
    let how = flow.doubt.clone().unwrap_or_else(|| "each answer shared among its pieces by their size".to_owned());
    let tokens_per_s = if flow.points.is_empty() {
        Observed::unknown("no request says how many tokens it wrote and when")
    } else {
        Observed::estimated(tokens, how)
    };
    let mut host: BTreeMap<usize, HostPoint> = BTreeMap::new();
    for (at, sample) in &all.host {
        if let Some(n) = place(*at) {
            let point = host.entry(n).or_default();
            *point = HostPoint {
                at_ms: ms(at - from),
                cpu: sample.cpu,
                gpu: sample.gpu,
                memory_used_bytes: sample.memory_used_bytes,
                swap_used_bytes: sample.swap_used_bytes,
                power_w: sample.power_w,
                memory_pressure: point.memory_pressure.max(sample.memory_pressure),
                thermal: point.thermal.max(sample.thermal),
                temperature_c: sample.temperature_c,
            };
        }
    }
    Series { step_ms: ms(step), agents, tokens_per_s, host: host.into_values().collect() }
}

/// What a dashboard draws, with at most this many pieces.
pub(crate) fn view(timeline: &Timeline, path: &Path, agents: &[Agent], series: &Series, most: usize) -> View {
    let from = |at: u64| (at as f64 - timeline.begin_ns as f64) / 1e6;
    let mut chosen: Vec<usize> = timeline
        .pieces
        .iter()
        .enumerate()
        .filter(|(_, p)| !matches!(p.kind, Kind::Run | Kind::Agent))
        .map(|(i, _)| i)
        .collect();
    let left_out = chosen.len().saturating_sub(most);
    if left_out > 0 {
        chosen
            .sort_unstable_by_key(|&i| (std::cmp::Reverse(timeline.pieces[i].end_ns - timeline.pieces[i].begin_ns), i));
        chosen.truncate(most);
        chosen.sort_unstable();
    }
    let mut blocks: BTreeMap<&Who, Vec<Block>> = BTreeMap::new();
    for i in chosen {
        let piece = &timeline.pieces[i];
        blocks.entry(&piece.who).or_default().push(Block {
            piece: i,
            kind: piece.kind,
            name: piece.name.clone(),
            phase: piece.phase,
            begin_ms: from(piece.begin_ns),
            end_ms: from(piece.end_ns),
            sure: piece.sure(),
            ok: piece.ok,
            exit_code: piece.exit_code.clone(),
        });
    }
    let mut lanes: Vec<Lane> = agents
        .iter()
        .map(|agent| Lane {
            who: agent.who.clone(),
            agent_type: agent.agent_type.clone(),
            parent: agent.parent.clone(),
            depth: agent.depth,
            begin_ms: from(agent.life_ns.0),
            end_ms: from(agent.life_ns.1),
            sure: agent.life_ms.is_known(),
            pieces: blocks.remove(&agent.who).unwrap_or_default(),
        })
        .collect();
    // What nobody says whose it is has a lane of its own.
    for (who, pieces) in blocks {
        let begin_ms = pieces.iter().map(|p| p.begin_ms).fold(f64::INFINITY, f64::min);
        let end_ms = pieces.iter().map(|p| p.end_ms).fold(f64::NEG_INFINITY, f64::max);
        lanes.push(Lane {
            who: who.clone(),
            agent_type: None,
            parent: None,
            depth: 0,
            begin_ms,
            end_ms,
            sure: false,
            pieces,
        });
    }
    let step = |s: &crate::path::Segment| Step {
        begin_ms: from(s.begin_ns),
        end_ms: from(s.end_ns),
        phase: s.phase,
        who: s.who.clone(),
        piece: s.piece,
    };
    View {
        length_ms: ms(timeline.end_ns - timeline.begin_ns),
        lanes,
        path: path.segments.iter().map(step).collect(),
        phases_ms: path.phases_ns.iter().map(|(phase, time)| (*phase, ms(*time))).collect(),
        path_estimated: path.estimated.clone(),
        series: series.clone(),
        left_out,
    }
}
