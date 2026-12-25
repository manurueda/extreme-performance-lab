//! The numbers of `docs/metrics.md` that come from the events of one run, by their names there.

use crate::agents::{Agent, duplicates, speed, would_be_seen};
use crate::gather::Gathered;
use crate::math::{covered, most_at_once, ms};
use crate::path::Path;
use crate::programs::{ProgramKind, Programs};
use crate::service::{Service, energy};
use crate::thing::{Judge, Thing};
use crate::timeline::{Built, Edge, Kind, Phase, Piece, Who};
use crate::tokens::{Flow, Totals, first_events, gaps, input_speed, minutes, peak, spread};
use lab_core::Observed;
use lab_core::event::{HostSample, ProcessSample, Source};
use lab_stats::median;
use std::collections::BTreeMap;

pub(crate) type Metrics = BTreeMap<String, Observed<f64>>;

const NO_AGENTS: &str = "there were no subagents";

/// Everything that was worked out before, for the numbers that follow from it.
pub(crate) struct Parts<'a> {
    pub(crate) all: &'a Gathered,
    pub(crate) built: &'a Built,
    pub(crate) path: &'a Path,
    pub(crate) agents: &'a [Agent],
    pub(crate) service: &'a Service,
    pub(crate) totals: &'a Totals,
    pub(crate) flow: &'a Flow,
    pub(crate) programs: Option<&'a Programs>,
}

/// Works out all of them.
pub(crate) fn of(parts: &Parts) -> Metrics {
    let mut metrics = Metrics::new();
    let mut put = |name: &str, value: Observed<f64>| {
        // No number of a report is infinite, or not a number.
        let value =
            if value.value().is_some_and(|v| !v.is_finite()) { Observed::unknown("it makes no sense") } else { value };
        metrics.insert(name.to_owned(), value);
    };
    whole(parts, &mut put);
    tokens(parts, &mut put);
    subagents(parts, &mut put);
    tools(parts, &mut put);
    permissions(parts, &mut put);
    hooks(parts, &mut put);
    phases(parts, &mut put);
    let service = parts.service;
    put("requests", service.requests.clone());
    put("requests_failed", service.failed.clone());
    put("retries", service.retries.clone());
    put("throttled", service.throttled.clone());
    put("backoff_ms", service.backoff_ms.clone());
    let [rpm, itpm, otpm] = minutes(&parts.built.timeline, &service.requests);
    put("rpm_peak", rpm);
    put("itpm_peak", itpm);
    put("otpm_peak", otpm);
    put(
        "limit_used_ratio",
        Observed::from_option(parts.all.limit_used, "the provider did not say how much of a limit is used"),
    );
    put("compactions", service.compactions.clone());
    put("compaction_ms", service.compaction_ms.clone());
    machine(parts, &mut put);
    metrics
}

/// When Claude Code first said that it had finished.
fn delivery(all: &Gathered) -> Option<Told> {
    let told = all.delivery.at().map(|at| (at, None));
    let session = || all.session_ends.iter().min().map(|at| (*at, Some("the end of the first session")));
    told.or_else(session)
}

/// A moment, and how it was worked out if nobody said it.
type Told = (u64, Option<&'static str>);

fn known_or(value: f64, how: Option<&str>) -> Observed<f64> {
    match how {
        None => Observed::Known(value),
        Some(how) => Observed::estimated(value, how),
    }
}

fn whole(parts: &Parts, put: &mut impl FnMut(&str, Observed<f64>)) {
    let (all, timeline) = (parts.all, &parts.built.timeline);
    let prompt = all.prompt.at();
    let tvc = match &all.finish {
        Some((at, outcome)) if outcome.accepted() => match prompt {
            Some(prompt) => Observed::Known(ms(at.saturating_sub(prompt))),
            None => Observed::unknown("nobody says when Claude Code got the task"),
        },
        Some((_, outcome)) => Observed::unknown(format!("the work was not accepted: {}", outcome.word())),
        None => Observed::unknown("nobody says how the run ended"),
    };
    let speed = match (tvc.value().copied(), &parts.totals.output) {
        (Some(time), output) if time > 0.0 => output.clone().map(|tokens| tokens / (time / 1000.0)),
        _ => Observed::unknown("there is no time to verified completion"),
    };
    put("tvc_ms", tvc);
    put("tps_task", speed);
    let first = timeline.of(Kind::Request).map(|(_, piece)| piece).min_by_key(|piece| piece.begin_ns);
    put(
        "first_request_ms",
        match (prompt, first) {
            (Some(prompt), Some(first)) => known_or(
                ms(first.begin_ns.saturating_sub(prompt)),
                (!first.begin_is.said()).then_some("nobody saw the first request leave"),
            ),
            (None, _) => Observed::unknown("nobody says when Claude Code got the task"),
            (_, None) => Observed::unknown("nobody saw a request"),
        },
    );
    put(
        "first_delivery_ms",
        match (prompt, delivery(all)) {
            (Some(prompt), Some((at, how))) => known_or(ms(at.saturating_sub(prompt)), how),
            (None, _) => Observed::unknown("nobody says when Claude Code got the task"),
            (_, None) => Observed::unknown("nobody saw Claude Code say that it had finished"),
        },
    );
    let checks: Vec<&Piece> = timeline.of(Kind::Check).map(|(_, p)| p).collect();
    let time = ms(covered(checks.iter().map(|p| p.span()).collect()));
    put(
        "validation_ms",
        if checks.is_empty() {
            Observed::unknown("no checks were seen")
        } else {
            known_or(time, checks.iter().any(|p| !p.sure()).then_some("nobody saw one of the checks begin or end"))
        },
    );
    put("cost_usd", parts.totals.cost_usd.clone());
}

fn tokens(parts: &Parts, put: &mut impl FnMut(&str, Observed<f64>)) {
    let (timeline, totals) = (&parts.built.timeline, parts.totals);
    put("input_tokens", totals.input.clone());
    put("output_tokens", totals.output.clone());
    put("thinking_tokens", totals.thinking.clone());
    put("cache_read_tokens", totals.cache_read.clone());
    put("cache_write_tokens", totals.cache_write.clone());
    put("cache_share", cache_share(totals));

    let active = speed(timeline.requests.iter(), timeline);
    // With one agent, what the session wrote is what that agent wrote, whoever counted it.
    let alone = parts.agents.len() == 1 && !timeline.requests.is_empty();
    let active = match (&active, totals.output.value(), parts.agents.first().and_then(|a| a.generating_ms.measured())) {
        (Observed::Unknown(_), Some(tokens), Some(time)) if alone && *time > 0.0 => Observed::estimated(
            tokens / (time / 1000.0),
            "all the tokens of the run, by the time in which its only agent wrote",
        ),
        _ => active,
    };
    put("tps_active", active);
    put("tps_peak_1s", peak(parts.flow, 1));
    put("tps_peak_10s", peak(parts.flow, 10));

    let (first, how) = first_events(timeline);
    let nobody = "no source says when an answer began";
    put("ttft_ms_p50", spread(&first, 0.5, how, nobody));
    put("ttft_ms_p95", spread(&first, 0.95, how, nobody));
    put("ttft_ms_p99", spread(&first, 0.99, how, nobody));
    let gaps = gaps(timeline);
    let nobody = "no source shows the pieces of an answer";
    put("chunk_gap_ms_p50", spread(&gaps, 0.5, None, nobody));
    put("chunk_gap_ms_p95", spread(&gaps, 0.95, None, nobody));
    put("input_tps", input_speed(timeline));
}

fn cache_share(totals: &Totals) -> Observed<f64> {
    let parts = [&totals.input, &totals.cache_read, &totals.cache_write];
    let [Some(input), Some(read), Some(write)] = parts.map(Observed::value) else {
        return Observed::unknown("no source counts the tokens");
    };
    let all = input + read + write;
    if all <= 0.0 {
        return Observed::unknown("there was nothing in front of the model");
    }
    totals.cache_read.clone().map(|read| read / all)
}

fn subagents(parts: &Parts, put: &mut impl FnMut(&str, Observed<f64>)) {
    let (all, built) = (parts.all, parts.built);
    let timeline = &built.timeline;
    let lives: Vec<&Piece> = timeline.of(Kind::Agent).map(|(_, p)| p).collect();
    let nobody_would_say = "no source here tells of subagents";
    // Agents that nobody saw: we only know that something was asked to launch them.
    let guessed = lives.iter().filter(|p| p.seen_by.is_empty()).count();
    put(
        "agents",
        if lives.is_empty() && !would_be_seen(all) {
            Observed::unknown(nobody_would_say)
        } else if guessed > 0 {
            Observed::estimated(
                lives.len() as f64,
                format!("{guessed} were only seen as uses of the tool that launches agents"),
            )
        } else {
            Observed::Known(lives.len() as f64)
        },
    );

    let vague = lives.iter().filter(|p| !p.sure()).count();
    let method = lives.iter().flat_map(|p| [&p.begin_is, &p.end_is]).find_map(|edge| match edge {
        Edge::Estimated(how) => Some(how.clone()),
        Edge::Open => Some("the end of the run, because nobody saw one end".to_owned()),
        Edge::Said(_) => None,
    });
    let method = method.map(|how| format!("the lives of {vague} of {} agents are estimates, as by {how}", lives.len()));
    let spans: Vec<_> = lives.iter().map(|p| p.span()).collect();
    put(
        "agents_peak",
        if lives.is_empty() && !would_be_seen(all) {
            Observed::unknown(nobody_would_say)
        } else {
            known_or(most_at_once(&spans) as f64, method.as_deref())
        },
    );
    let there: u64 = covered(spans.clone());
    let total: f64 = spans.iter().map(|(begin, end)| (end - begin) as f64).sum();
    put(
        "agents_mean",
        if there == 0 { Observed::unknown(NO_AGENTS) } else { known_or(total / there as f64, method.as_deref()) },
    );

    let first: Vec<f64> = parts.agents.iter().filter_map(|a| a.first_event_ms.value().copied()).collect();
    put(
        "agent_first_event_ms_p50",
        match median(&first) {
            None if lives.is_empty() => Observed::unknown(NO_AGENTS),
            None => Observed::unknown("no source tells when they were launched and what they did first"),
            Some(value) if first.len() < lives.len() => {
                Observed::estimated(value, format!("only {} of {} agents say it", first.len(), lives.len()))
            }
            Some(value) => Observed::Known(value),
        },
    );
    let main = parts.agents.first().map(|a| a.agents_wait_ms.clone());
    put(
        "parent_wait_ms",
        match main {
            Some(wait) if !lives.is_empty() => wait,
            _ if would_be_seen(all) => Observed::Known(0.0),
            _ => Observed::unknown(nobody_would_say),
        },
    );
    let last = lives.iter().max_by_key(|p| p.end_ns);
    put(
        "consolidation_ms",
        match (last, delivery(all)) {
            (None, _) => Observed::unknown(NO_AGENTS),
            (_, None) => Observed::unknown("nobody saw Claude Code say that it had finished"),
            (Some(last), Some((at, how))) => {
                let how = how.or((!last.end_is.said()).then_some("nobody says when the last subagent ended"));
                known_or(ms(at.saturating_sub(last.end_ns)), how)
            }
        },
    );
    put("duplicate_tools", duplicates(built));
}

/// How many of the tools that were called failed. One that was denied did.
fn failed(calls: &[&Piece]) -> Observed<f64> {
    let failed = calls.iter().filter(|call| call.ok == Some(false)).count() as f64;
    match calls.iter().filter(|call| call.ok.is_none()).count() {
        0 => Observed::Known(failed),
        silent if silent == calls.len() => Observed::unknown("no source says how the calls ended"),
        silent => Observed::estimated(failed, format!("nobody says how {silent} of {} calls ended", calls.len())),
    }
}

/// How many times tools were called, how many of those failed, how long they took, apart from those that launch an agent,
/// and how often one loaded a skill.
fn tools(parts: &Parts, put: &mut impl FnMut(&str, Observed<f64>)) {
    let timeline = &parts.built.timeline;
    let tells = [Source::Cli, Source::Hook, Source::Otel, Source::Transcript];
    let skills = timeline.of(Kind::Tool).filter(|(_, piece)| piece.name == "Skill").count() as f64;
    let told = tells.iter().any(|source| parts.all.sources.contains(source));
    let messages = timeline.of(Kind::Tool).filter(|(_, piece)| piece.name == "SendMessage").count() as f64;
    put("team_messages", Observed::from_option(told.then_some(messages), "no source tells of tools"));
    put("skills_used", Observed::from_option(told.then_some(skills), "no source tells of tools"));
    // Those that launch an agent too, as in `Agent::tools`.
    let calls: Vec<&Piece> = timeline.of(Kind::Tool).map(|(_, piece)| piece).collect();
    put("tool_calls", Observed::from_option(told.then_some(calls.len() as f64), "no source tells of tools"));
    put("tool_errors", if told { failed(&calls) } else { Observed::unknown("no source tells of tools") });
    let uses = calls.into_iter().filter(|piece| !timeline.launches(piece));
    let took: Vec<f64> = uses.filter(|piece| piece.sure()).map(|piece| ms(piece.end_ns - piece.begin_ns)).collect();
    let nobody = "no source says when a tool began and ended";
    for (name, share) in [("tool_ms_p50", 0.5), ("tool_ms_p95", 0.95), ("tool_ms_p99", 0.99)] {
        put(name, spread(&took, share, None, nobody));
    }
}

/// How many permissions somebody had to be asked for, how many were denied, and by whom. What a rule or the mode decides
/// was asked of nobody.
fn permissions(parts: &Parts, put: &mut impl FnMut(&str, Observed<f64>)) {
    let tells = [Source::Cli, Source::Hook, Source::Otel];
    let told = tells.iter().any(|source| parts.all.sources.contains(source));
    let all: Vec<&Thing> = parts.all.things.of(Kind::Permission).map(|(_, thing)| thing).collect();
    let calls = parts.built.timeline.of(Kind::Tool).count();
    let silent = calls.saturating_sub(all.len());
    let denied: Vec<Option<Judge>> =
        all.iter().filter(|one| one.best(|sight| sight.ok) == Some(false)).map(|one| one.judge()).collect();
    let asked = all.iter().filter(|one| {
        // That hook only runs when somebody has to be asked.
        one.sights.keys().any(|channel| channel.source == Source::Hook) || one.judge() >= Some(Judge::Nobody)
    });
    let asked = asked.count();
    // Only of what was denied: if it said yes by itself, it asked nobody.
    let vague = denied.iter().filter(|by| **by <= Some(Judge::Itself)).count();
    let vague = (vague > 0).then(|| {
        format!("{vague} were denied, and no source says whether by a rule or because nobody was there to say yes")
    });
    let say = |count: usize, vague: Option<&String>| {
        if !told {
            Observed::unknown("no source tells of permissions")
        } else if silent > 0 && silent == calls {
            Observed::unknown("no source says who allowed the calls")
        } else if silent > 0 {
            Observed::estimated(count as f64, format!("nobody says who allowed {silent} of {calls} calls"))
        } else {
            known_or(count as f64, vague.map(String::as_str))
        }
    };
    let by = |who: Judge| denied.iter().filter(|by| **by == Some(who)).count();
    put("permissions_asked", say(asked, vague.as_ref()));
    put("permissions_denied", say(denied.len(), None));
    put("denied_by_person", say(by(Judge::Person), None));
    put("denied_by_hook", say(by(Judge::Hook), None));
    put("denied_by_classifier", say(by(Judge::Classifier), None));
    put("denied_by_rule", say(by(Judge::Rule), vague.as_ref()));
    put("denied_by_nobody", say(by(Judge::Nobody), vague.as_ref()));
}

/// How many times hooks ran, and how many of those failed or stopped something.
fn hooks(parts: &Parts, put: &mut impl FnMut(&str, Observed<f64>)) {
    let hooks = parts.all.hooks;
    let told = parts.all.sources.contains(&Source::Otel);
    let silent = hooks.run.saturating_sub(hooks.ended);
    let say = |count: u64, silent: u64| {
        if !told {
            Observed::unknown("only the telemetry tells of all the hooks")
        } else if silent > 0 {
            Observed::estimated(count as f64, format!("nobody says how {silent} of {} ended", hooks.run))
        } else {
            Observed::Known(count as f64)
        }
    };
    put("hooks_run", say(hooks.run, 0));
    put("hooks_failed", say(hooks.failed, silent));
    put("hooks_blocked", say(hooks.blocked, silent));
}

fn phases(parts: &Parts, put: &mut impl FnMut(&str, Observed<f64>)) {
    let (all, built, path) = (parts.all, parts.built, parts.path);
    let timeline = &built.timeline;
    let has = |sources: &[Source]| sources.iter().any(|s| all.sources.contains(s));
    let requests = crate::tokens::any(timeline);
    let firsts = timeline.requests.iter().any(|r| r.first_ns.is_some());
    let shells = timeline.of(Kind::Tool).any(|(_, p)| matches!(p.name.as_str(), "Bash" | "PowerShell"));
    for phase in Phase::ALL {
        let time = path.phases_ns.get(&phase).copied().unwrap_or(0);
        // A zero is only a zero if somebody would have said it.
        let mute = match phase {
            _ if time > 0 => None,
            Phase::Generation | Phase::Waiting if !requests => Some("no source tells of requests to the model"),
            Phase::Generation | Phase::Waiting if !firsts => Some("no source says when an answer began"),
            Phase::Backoff if !has(&[Source::Cli, Source::Otel]) => Some("no source tells of retries"),
            Phase::Backoff if parts.service.backoff_ms.value().is_none() => {
                Some("no source says how long the retries waited")
            }
            Phase::Compaction if parts.service.compaction_ms.value().is_none() => {
                Some("no source says how long summarising took")
            }
            Phase::Permission if !has(&[Source::Hook, Source::Otel]) => {
                Some("no source tells of waits for a permission")
            }
            Phase::Hooks if !has(&[Source::Cli, Source::Otel]) => Some("no source tells of hooks"),
            Phase::Mcp | Phase::Tools if !has(&[Source::Cli, Source::Hook, Source::Otel, Source::Transcript]) => {
                Some("no source tells of tools")
            }
            Phase::Build if shells && !built.builds_told => {
                Some("no source says which commands are builds, so they are in phase_tools_ms")
            }
            _ => None,
        };
        put(
            phase.metric(),
            match mute {
                Some(why) => Observed::unknown(why),
                None => known_or(ms(time), path.estimated.as_deref()),
            },
        );
    }
}

/// The mean of the samples between the beginning and the end of the run.
fn mean(samples: &[(u64, HostSample)], of: impl Fn(&HostSample) -> Option<f64>) -> Option<f64> {
    let found: Vec<f64> = samples.iter().filter_map(|(_, s)| of(s)).filter(|v| v.is_finite()).collect();
    (!found.is_empty()).then(|| found.iter().sum::<f64>() / found.len() as f64)
}

/// The worst level that there was, and for what share of the time it was over the normal one. What somebody saw holds
/// until the next time that somebody looked, or until the end.
fn strain(samples: &[(u64, HostSample)], end: u64, of: impl Fn(&HostSample) -> Option<u8>) -> Option<(f64, f64)> {
    let worst = samples.iter().filter_map(|(_, s)| of(s)).max()?;
    let (mut over, mut all) = (0, 0);
    for (place, (at, sample)) in samples.iter().enumerate() {
        let Some(level) = of(sample) else { continue };
        let long = samples.get(place + 1).map_or(end, |next| next.0).saturating_sub(*at);
        all += long;
        over += if level > 0 { long } else { 0 };
    }
    // If the only one is of the last instant, there is no time to share.
    let share = if all > 0 { over as f64 / all as f64 } else { f64::from(u8::from(worst > 0)) };
    Some((f64::from(worst), share))
}

const LATE: &str = "some of its processes were still there at the last look, and what came after is missing";
const SILENT: &str = "nobody saw how much processor one of its processes used";

/// How well somebody looked at the processes of Claude Code.
#[derive(Clone, Copy)]
struct Looks {
    /// Until none of them was there.
    over: bool,
    /// Without the time of some of them.
    silent: bool,
}

/// What each kind of program used, of all that Claude Code started.
fn by_kind(parts: &Parts, looks: Option<Looks>, put: &mut impl FnMut(&str, Observed<f64>)) {
    let nobody = if looks.is_none() {
        "nobody measured the processes of Claude Code"
    } else {
        "nobody measured each program by itself"
    };
    // Without any server there is nothing to guess.
    let guessed = parts.all.servers() != Some(false);
    let crowded = parts.programs.is_some_and(|programs| programs.crowded);
    let doubts = |kind: ProgramKind, unseen_ms: f64| -> Vec<String> {
        let guess = "nobody says which processes are servers, so they are those that Claude Code started without a shell \
                     and that are none of its usual tools";
        let guess = guessed.then(|| guess.to_owned());
        let unseen = (unseen_ms > 0.0).then(|| format!("{unseen_ms:.0} ms are of processes that nobody could name"));
        let crowded = crowded.then(|| "there were too many programs to tell all of them apart".to_owned());
        match kind {
            ProgramKind::Itself => Vec::new(),
            ProgramKind::Compilers => unseen.into_iter().chain(crowded).collect(),
            // Without a server, nothing of it can be missing.
            ProgramKind::Mcp => guess.into_iter().flat_map(|guess| [Some(guess), crowded.clone()]).flatten().collect(),
            ProgramKind::Others => guess.into_iter().chain(unseen).chain(crowded).collect(),
        }
    };
    let say = |value: f64, doubts: Vec<String>| {
        if doubts.is_empty() { Observed::Known(value) } else { Observed::estimated(value, doubts.join("; ")) }
    };
    let cpu = |kind: ProgramKind| match (parts.programs, looks) {
        (Some(_), Some(looks)) if looks.silent => Observed::unknown(SILENT),
        (Some(programs), Some(looks)) => {
            let time = programs.kinds.get(&kind).and_then(|sum| sum.cpu_ms).unwrap_or(0.0);
            let mut doubts = doubts(kind, programs.unseen_ms);
            doubts.extend((!looks.over).then(|| LATE.to_owned()));
            say(time, doubts)
        }
        _ => Observed::unknown(nobody),
    };
    let rss = |kind: ProgramKind| match parts.programs {
        Some(programs) => match programs.kinds.get(&kind) {
            Some(sum) => match sum.rss_bytes {
                // Like all that is the most of something, it is the most that somebody saw.
                Some(bytes) => say(bytes as f64, doubts(kind, 0.0)),
                None => Observed::unknown("nobody saw how much memory they had"),
            },
            None => say(0.0, doubts(kind, programs.unseen_ms)),
        },
        None => Observed::unknown(nobody),
    };
    put("itself_cpu_ms", cpu(ProgramKind::Itself));
    put("compilers_cpu_ms", cpu(ProgramKind::Compilers));
    put("mcp_cpu_ms", cpu(ProgramKind::Mcp));
    put("others_cpu_ms", cpu(ProgramKind::Others));
    put("itself_rss_bytes", rss(ProgramKind::Itself));
    put("compilers_rss_bytes", rss(ProgramKind::Compilers));
    put("mcp_rss_bytes", rss(ProgramKind::Mcp));
    put("others_rss_bytes", rss(ProgramKind::Others));
}

fn machine(parts: &Parts, put: &mut impl FnMut(&str, Observed<f64>)) {
    let (all, timeline) = (parts.all, &parts.built.timeline);
    let (from, to) = (timeline.begin_ns, timeline.end_ns);
    let host: Vec<(u64, HostSample)> = all.host.iter().filter(|(at, _)| (from..=to).contains(at)).cloned().collect();
    let nobody = "nobody measured the machine";
    put("cpu_ratio", Observed::from_option(mean(&host, |s| s.cpu), nobody));
    put("gpu_ratio", Observed::from_option(mean(&host, |s| s.gpu), nobody));
    let why = if host.is_empty() { nobody } else { "this machine does not say which of its cores are of which kind" };
    put("cpu_performance_ratio", Observed::from_option(mean(&host, |s| s.cpu_performance), why));
    put("cpu_efficiency_ratio", Observed::from_option(mean(&host, |s| s.cpu_efficiency), why));
    let why = if host.is_empty() { nobody } else { "this machine does not say how much programs wait for its disks" };
    put("disk_waiting_ratio", Observed::from_option(mean(&host, |s| s.disk_waiting), why));
    let most = |of: fn(&HostSample) -> Option<u64>| {
        Observed::from_option(host.iter().filter_map(|(_, s)| of(s)).max().map(|b| b as f64), nobody)
    };
    put("memory_used_bytes", most(|s| s.memory_used_bytes));
    put("swap_used_bytes", most(|s| s.swap_used_bytes));
    let compressed = host.iter().filter_map(|(_, s)| s.memory_compressed_bytes).max().map(|bytes| bytes as f64);
    let why = if host.is_empty() { nobody } else { "this machine does not say how much memory is compressed" };
    put("memory_compressed_bytes", Observed::from_option(compressed, why));
    // The levels are in the order of the system, and the first one of each is the normal one.
    let pressure = strain(&host, to, |s| s.memory_pressure.map(|level| level as u8));
    let heat = strain(&host, to, |s| s.thermal.map(|level| level as u8));
    let silent = |what: &'static str| if host.is_empty() { nobody } else { what };
    let why = silent("this machine does not say how short of memory it is");
    put("memory_pressure_worst", Observed::from_option(pressure.map(|found| found.0), why));
    put("memory_pressure_ratio", Observed::from_option(pressure.map(|found| found.1), why));
    let why = silent("this machine does not say whether it is hot");
    put("thermal_worst", Observed::from_option(heat.map(|found| found.0), why));
    put("thermal_ratio", Observed::from_option(heat.map(|found| found.1), why));
    let degrees = host.iter().filter_map(|(_, s)| s.temperature_c).filter(|c| c.is_finite()).max_by(f64::total_cmp);
    put("temperature_c", Observed::from_option(degrees, silent("this machine does not give a temperature")));

    // Claude Code with all that it has started. If it was started several times, all of them.
    let claude: Vec<&Vec<(u64, ProcessSample)>> =
        all.processes.iter().filter(|((label, _), _)| label == "claude").map(|(_, samples)| samples).collect();
    // The counters only grow, so the largest one is the last one.
    let sum = |of: &dyn Fn(&ProcessSample) -> Option<f64>| {
        let each = claude.iter().filter_map(|samples| samples.iter().filter_map(|(_, s)| of(s)).max_by(f64::total_cmp));
        let found: Vec<f64> = each.collect();
        (!found.is_empty()).then(|| found.iter().sum::<f64>())
    };
    let nobody = "nobody measured the processes of Claude Code";
    let peak = claude.iter().flat_map(|samples| samples.iter()).filter_map(|(_, s)| s.rss_bytes).max();
    put("max_rss_bytes", Observed::from_option(peak.map(|b| b as f64), nobody));
    // The last look is after its end, when nobody has taken note of it yet and the system still has its time and that of
    // all it waited for. If somebody was still there, what came after that look is missing.
    let over = claude.iter().all(|samples| samples.last().is_some_and(|(_, sample)| sample.processes == 0));
    let silent = claude.iter().any(|samples| samples.iter().all(|(_, sample)| sample.cpu_ms.is_none()));
    let late = (!over).then_some(LATE);
    put(
        "claude_cpu_ms",
        match sum(&|s| s.cpu_ms) {
            None => Observed::unknown(nobody),
            Some(_) if silent => Observed::unknown(SILENT),
            Some(time) => known_or(time, late),
        },
    );
    let faults = sum(&|s| s.page_faults.map(|count| count as f64));
    put("page_faults", faults.map_or_else(|| Observed::unknown(nobody), |count| known_or(count, late)));
    by_kind(parts, (!claude.is_empty()).then_some(Looks { over, silent }), put);
    let draw: Vec<(u64, f64)> = host.iter().filter_map(|(at, s)| Some((*at, s.power_w?))).collect();
    put(
        "energy_mj",
        match (sum(&|s| s.energy_mj), energy(&draw, from, to)) {
            (Some(energy), _) => Observed::Known(energy),
            (None, Some(energy)) => {
                Observed::estimated(energy, "what the processors drew, or a whole Mac, with other programs too")
            }
            (None, None) => Observed::unknown(nobody),
        },
    );
    // The same for the disks, which count since the machine started.
    let disk = |of: fn(&HostSample) -> Option<u64>| {
        let found: Vec<u64> = host.iter().filter_map(|(_, s)| of(s)).collect();
        (found.len() > 1).then(|| found[found.len() - 1].saturating_sub(found[0]) as f64)
    };
    let mut both = |name: &str, own: Option<f64>, whole: Option<f64>| {
        put(
            name,
            match (own, whole) {
                (Some(bytes), _) => Observed::Known(bytes),
                (None, Some(bytes)) => Observed::estimated(bytes, "the disks of the whole machine, other programs too"),
                (None, None) => Observed::unknown(nobody),
            },
        );
    };
    both("io_read_bytes", sum(&|s| s.disk_read_bytes.map(|b| b as f64)), disk(|s| s.disk_read_bytes));
    both("io_write_bytes", sum(&|s| s.disk_written_bytes.map(|b| b as f64)), disk(|s| s.disk_written_bytes));

    let queue: Vec<&Piece> = timeline.of(Kind::Queue).map(|(_, p)| p).collect();
    let waited = ms(covered(queue.iter().map(|p| p.span()).collect()));
    put(
        "queue_ms",
        if queue.is_empty() && !all.sources.contains(&Source::Resources) {
            Observed::unknown("no build went through the queue")
        } else {
            known_or(waited, queue.iter().any(|p| !p.sure()).then_some("nobody saw one of the builds get its turn"))
        },
    );
}

/// How well the sources tell of requests: of all, of some, or not at all.
pub(crate) fn requests_told(all: &Gathered, built: &Built, agents: &[Agent]) -> Observed<()> {
    let from = &built.requests_from;
    let complete = |s: &Source| matches!(s, Source::Otel | Source::Sim);
    if from.iter().any(complete) || (from.is_empty() && all.sources.contains(&Source::Sim)) {
        return Observed::Known(());
    }
    if from.is_empty() && !all.sources.contains(&Source::Cli) {
        return Observed::unknown("no source tells of requests to the model");
    }
    let subagents = agents.iter().any(|a| a.who != Who::Main);
    if subagents {
        Observed::estimated((), "the stream does not show all the requests of subagents")
    } else {
        Observed::Known(())
    }
}
