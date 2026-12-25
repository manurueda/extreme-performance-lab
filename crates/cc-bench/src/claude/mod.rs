//! Claude Code with a piece of work, and the checks that decide whether it is done.
//!
//! t0 is when Claude Code gets the prompt, and t1 when the last check has passed. The harness gives it the task and waits.
//! It does not say how many agents there should be, and only writes down how many were seen.

pub mod cuts;
mod offered;
pub mod plugins;
mod rules;
pub mod sdk;
pub mod servers;
pub mod setup;
pub(crate) mod survivors;
pub mod terminal;

use crate::copy::{Copy, Prepared};
use crate::experiments::Loaded;
use crate::files;
use crate::network::Road;
use crate::own_lab::{OwnLab, Turns};
use crate::program::How;
use crate::record::{EVENTS, Found, Going, Which};
use crate::run::Here;
use crate::stop::Stop;
use crate::verify::{self, Moment, Place, Verdict, verify};
use crate::{command, git, program};
use anyhow::{Context, Result, anyhow, bail};
use cc_profiler::{Finished, Input, Launch, Output, Recorder, Stopped, launch};
use cc_prompt::recall;
use cc_term::Size;
use cc_term::window::{self, Used, Window};
use cuts::Watch;
use lab_core::clock::{Clock, SystemClock};
use lab_core::environment::{Environment, TerminalSetup};
use lab_core::event::{Body, Event, Source, Usage};
use lab_core::experiment::{Arm, Claude, Mode, Then, Workload};
use lab_core::private::scrub;
use lab_core::run::{Cache, Outcome};
use lab_core::task::Task;
use lab_core::{Observed, Stamp, jsonl};
use lab_trace::Trace;
use plugins::Plugin;
use rustix::process::Signal;
use servers::Servers;
use setup::{Own, Setup};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant, SystemTime};
use survivors::Survivors;

/// How long what goes around the task may take: a turn before it, or a question after it.
const AROUND: Duration = Duration::from_secs(1800);
/// With less than this nobody can ask anything.
const LEAST_USD: f64 = 0.0001;
/// How much of what a check wrote goes back to Claude Code.
const SENT_BACK: u64 = 4_000;
/// What Claude Code says when it is asked for a session that is not there.
pub(crate) const GONE: &str = "No conversation found";
/// These are fields of the record, and one number should be in one place.
const IN_THE_RECORD: [&str; 4] = ["tvc_ms", "first_delivery_ms", "validation_ms", "cost_usd"];

/// Runs all that go at once in one place of the order. Each has a copy of its own, and all get their prompt when the
/// last copy is ready.
pub(crate) fn slot(
    here: &Here<'_>,
    arm: usize,
    task: &Task,
    which: &[Which],
    warmup: Option<&Path>,
    budget_usd: Option<f64>,
) -> Result<Vec<(Going, Found)>> {
    let arm_of = &here.loaded.arms[arm].arm;
    let claude = here.loaded.claude(arm);
    let send_back = match &here.loaded.experiment.workload {
        Workload::Claude { send_back, .. } => *send_back,
        _ => 0,
    };
    let program = setup::program(&claude)?;
    let version = cc_host::environment::version(&program.to_string_lossy());
    let sealer = here.lab.sealer()?;
    let mut environment = here.environment();
    let cold = which.iter().any(|which| which.cache == Cache::Cold);
    environment.claude = Some(setup::describe(&claude, arm_of, version, cold, &sealer)?);
    let turns = Turns::begin(here.places)?;
    let plugins = here.loaded.plugins(arm)?;
    plugins::note(&mut environment, &plugins);
    let terminal = claude.terminal.map(window::find);
    if let (Some(Ok(found)), Some(setup)) = (&terminal, &mut environment.claude) {
        setup.terminal = Some(TerminalSetup { name: found.terminal.name().to_owned(), version: found.version.clone() });
    }
    let together = Barrier::new(which.len());
    std::thread::scope(|scope| {
        let all: Vec<_> = which
            .iter()
            .map(|which| {
                let run = One {
                    here,
                    arm: arm_of,
                    claude: &claude,
                    plugins: &plugins,
                    terminal: terminal.as_ref(),
                    task,
                    send_back,
                    budget_usd: budget_usd.map(|budget| budget / which.copies as f64),
                    environment: &environment,
                    turns: &turns,
                };
                let together = &together;
                scope.spawn(move || run.whole(which, warmup, together))
            })
            .collect();
        all.into_iter().map(|one| one.join().map_err(|_| anyhow!("a run panicked"))?).collect()
    })
}

/// One run.
struct One<'a> {
    here: &'a Here<'a>,
    arm: &'a Arm,
    claude: &'a Claude,
    plugins: &'a [Plugin],
    /// The real terminal that shows it, or why it cannot be opened.
    terminal: Option<&'a Result<window::Found, String>>,
    task: &'a Task,
    send_back: u32,
    budget_usd: Option<f64>,
    environment: &'a Environment,
    /// Who gives the turns to all that run at once.
    turns: &'a Turns,
}

/// What is ready before the clock starts.
struct Ready {
    copy: Copy,
    /// The lab of this run, with nothing of any other one.
    own: OwnLab,
    setup: Setup,
    /// The servers that the task brings.
    servers: Option<Servers>,
    env: BTreeMap<String, String>,
    server: Option<cc_sim::Server>,
    runtime: tokio::runtime::Runtime,
    /// What was planted in what is said before the task.
    key: Option<recall::Key>,
    before: Spent,
    /// The files that say when to cut, if some arm is cut.
    watch: Option<RefCell<Watch>>,
    road: Road,
    /// The window that shows it, open and empty.
    window: Option<InWindow>,
}

/// A real terminal that is open for a run. It closes when this goes.
struct InWindow {
    window: Window,
    /// What it needs, that goes after it.
    _folder: files::Scratch,
}

/// What was spent somewhere, and whether all of it is known.
#[derive(Debug, Clone, Default)]
struct Spent {
    usage: Usage,
    cost_usd: f64,
    unknown: bool,
}

/// One turn of Claude Code.
struct Turn {
    finished: Finished,
    /// When it said that it had finished, and whether agents of the background held that back.
    delivered: Option<(Stamp, bool)>,
    /// Why there is nothing to check.
    failed: Option<Outcome>,
    /// The file, in the folder of the run, with what it printed.
    printed: String,
    /// Whether it was killed in the middle, to go on. Then those that it left behind can still be there.
    cut: Option<Arc<Survivors>>,
}

/// What is different from one turn to another.
struct Say<'a> {
    prompt: String,
    first: bool,
    is_task: bool,
    /// Whether this is the work, that somebody can cut, and not what is around it.
    is_work: bool,
    /// How it is started. What is around the work is always headless, so that its answer can be read.
    mode: Mode,
    limit: Duration,
    name: &'a str,
    /// The file for its events, in the folder of the run.
    events: &'a str,
}

impl One<'_> {
    /// Everything of a run. An error is that the lab does not work; what goes wrong with the run is in the outcome.
    fn whole(&self, which: &Which, warmup: Option<&Path>, together: &Barrier) -> Result<(Going, Found)> {
        // Whoever cannot begin must not leave the others waiting.
        let prepared = self.here.begin(which, warmup).and_then(|going| {
            let ready = self.prepare(&going, which)?;
            Ok((going, ready))
        });
        together.wait();
        let (going, ready) = prepared?;
        let mut found = match ready {
            Ok(ready) => self.work(&going, which, ready)?,
            Err(outcome) => {
                let now = SystemClock.now();
                going.event(now, Body::RunFinished { outcome: outcome.clone() })?;
                let mut found = Found::new(outcome, now, self.environment.clone());
                // Nobody had asked for anything yet, unless something was said before the task.
                if self.claude.session.is_none() {
                    found.cost_usd = Observed::Known(0.0);
                    found.usage = Observed::Known(Usage::default());
                }
                found
            }
        };
        found.environment = self.environment.clone();
        Ok((going, found))
    }

    /// The copy, the setup and what is said before the task.
    fn prepare(&self, going: &Going, which: &Which) -> Result<Result<Ready, Outcome>> {
        let stop = self.here.stop;
        let failed = |why: String| Ok(Err(if stop.asked() { stopped() } else { Outcome::Failed { why } }));
        if let Some(Err(why)) = self.terminal {
            // It was there when the experiment began, so its owner has done something, and the arm nothing.
            return Ok(Err(Outcome::Stopped { why: format!("its terminal cannot be opened now: {why}") }));
        }
        let cold = which.cache == Cache::Cold;
        let mut env = self.arm.env.clone();
        let caches = cold.then(|| self.here.places.scratch()).transpose()?;
        if let Some(caches) = &caches {
            // Only for the setup, until there is a copy to put them next to.
            let all = command::caches(caches.path()).into_iter();
            env.extend(all.map(|(name, folder)| (name.to_owned(), folder.to_string_lossy().into_owned())));
        }
        // After what the arm says: it is the same in all of them.
        let own = OwnLab::new(self.here.places)?;
        env.extend(own.variables(self.turns, &going.id).map(|(name, value)| (name.to_owned(), value)));
        let log = going.folder.join("setup.txt");
        let copy = match Copy::prepare(self.task, &self.claude.files, &env, self.here.places, &log, stop) {
            Ok(Prepared::Ready(copy)) => copy,
            Ok(Prepared::Failed(why)) => return failed(why),
            Err(problem) => return failed(format!("the copy cannot be made: {}", scrub(&format!("{problem:#}")))),
        };
        if let Some(why) = offered::does_not_start(&self.arm.offers, &copy.work, &env, stop) {
            // It would measure something else than what the arm says, and cost the same.
            return Ok(Err(if stop.asked() { stopped() } else { Outcome::Stopped { why: scrub(&why) } }));
        }
        if let Some(caches) = caches {
            let own = copy.next_to_it("caches");
            files::copy(caches.path(), &own, false)?;
            let all = command::caches(&own).into_iter();
            env.extend(all.map(|(name, folder)| (name.to_owned(), folder.to_string_lossy().into_owned())));
        }

        let servers = Servers::of(self.task, &copy.work, self.claude.mcp_config.as_deref(), &copy.next_to_it("."));
        let servers = match servers {
            Ok(servers) => servers,
            Err(problem) => return failed(format!("the servers of the task: {}", scrub(&format!("{problem:#}")))),
        };

        let plugins = plugins::put(self.plugins, &copy.next_to_it("plugins"))?;

        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
        let server = match &self.claude.simulate {
            Some(scenario) => {
                let values = [("dir".to_owned(), copy.work.to_string_lossy().into_owned())].into();
                let scenario = cc_sim::Scenario::open(scenario, &values)?;
                let options = cc_sim::Options {
                    events: Some(going.folder.join("sim.jsonl")),
                    run_id: Some(going.id.clone()),
                    quiet: true,
                    ..cc_sim::Options::default()
                };
                Some(runtime.block_on(cc_sim::Server::start(scenario, options))?)
            }
            None => None,
        };
        let watched = self.here.loaded.experiment.watched();
        let watch = if watched.is_empty() {
            None
        } else {
            match Watch::new(&copy.work, &watched, &self.arm.cuts) {
                Ok(watch) => Some(RefCell::new(watch)),
                Err(why) => return failed(why),
            }
        };
        let road = Road::of(self.claude, self.arm, &copy.work);
        let url = server.as_ref().map(cc_sim::Server::url);
        let around = Own {
            work: &copy.work,
            next_to_it: &copy.next_to_it("."),
            cold,
            provider: url.as_deref(),
            budget_usd: self.budget_usd,
            goes_on: self.send_back > 0 || self.claude.session.is_some() || !watched.is_empty(),
            servers: servers.as_ref(),
            plugins: &plugins,
        };
        let setup = Setup::new(self.claude, self.arm, &around)?;
        let before = Spent::default();
        let mut ready =
            Ready { copy, own, setup, servers, env, server, runtime, key: None, before, watch, road, window: None };
        if let Err(outcome) = self.say_before(going, which, &mut ready)? {
            return Ok(Err(outcome));
        }
        match self.open_window(going) {
            Ok(window) => ready.window = window,
            Err(problem) => return failed(scrub(&format!("{problem:#}"))),
        }
        ready.road.look(&ready.runtime);
        Ok(Ok(ready))
    }

    /// Opens the terminal of the arm, if it says one, and writes down who is there, for the next one if we are killed.
    fn open_window(&self, going: &Going) -> Result<Option<InWindow>> {
        let Some(Ok(found)) = self.terminal else { return Ok(None) };
        let name = found.terminal.name();
        let folder = self.here.places.short_scratch()?;
        let window = Window::open(found, folder.path(), &|| self.here.stop.asked());
        let mut window = window.with_context(|| format!("{name} did not open"))?;
        let mut list = jsonl::Writer::open(self.here.lab.processes())?;
        window.who().iter().try_for_each(|who| list.write(who))?;
        if window.size() != Size::USUAL {
            let text = format!("{name} gave it {} and not {}, so it draws something else", window.size(), Size::USUAL);
            going.event(SystemClock.now(), Body::Note { text })?;
        }
        Ok(Some(InWindow { window, _folder: folder }))
    }

    /// What is said before the task. The clock does not run yet.
    fn say_before(&self, going: &Going, which: &Which, ready: &mut Ready) -> Result<Result<(), Outcome>> {
        let Some(session) = &self.claude.session else { return Ok(Ok(())) };
        let mut turns = Vec::new();
        for file in &session.before {
            turns.push(std::fs::read_to_string(file).with_context(|| format!("{} cannot be read", file.display()))?);
        }
        if session.facts > 0
            && let Some(first) = turns.first_mut()
        {
            // The same facts for all the arms of a block, and others in the next one.
            let seed = self.here.loaded.experiment.schedule.seed.wrapping_mul(1_000_003) + u64::from(which.block);
            let (planted, mut key) = recall::plant(first, session.facts as usize, seed)?;
            *first = planted;
            if session.changed > 0
                && let Some(last) = turns.last_mut()
            {
                (*last, key) = recall::change(last, &key, session.changed as usize)?;
            }
            ready.key = Some(key);
        }
        if session.then == Then::Compact {
            turns.push("/compact".to_owned());
        }
        for (number, prompt) in turns.into_iter().enumerate() {
            let name = format!("before-{:02}", number + 1);
            let first = number == 0;
            let (limit, events) = (AROUND, "before.jsonl");
            let mode = Mode::Headless;
            let say = Say { prompt, first, is_task: false, is_work: false, mode, limit, name: &name, events };
            if let Some(why) = self.turn(going, ready, &say)?.failed {
                return Ok(Err(match why {
                    Outcome::Failed { why } => Outcome::Failed { why: format!("before the task: {why}") },
                    Outcome::TimedOut => Outcome::Failed { why: "what goes before the task did not end".to_owned() },
                    other => other,
                }));
            }
        }
        ready.before = spent(&going.folder.join("before.jsonl"));
        if session.then == Then::Fresh {
            ready.setup.with_new_session()?;
        }
        Ok(Ok(()))
    }

    /// The task, its checks, and what comes after.
    fn work(&self, going: &Going, which: &Which, mut ready: Ready) -> Result<Found> {
        let horizon = Duration::from_secs_f64(which.horizon_s);
        let prompt = self.task.prompt()?;
        let mode = self.claude.mode.unwrap_or_default();
        let first = self.claude.session.as_ref().is_none_or(|session| session.then == Then::Fresh);
        let events = EVENTS;
        let name = "claude";
        let say = Say { prompt, first, is_task: true, is_work: true, mode, limit: horizon, name, events };
        let unused = ready.window.as_mut().map(|one| one.window.used());
        let (mut turn, started) = self.through_cuts(going, &mut ready, say)?;
        let until = Instant::now() + horizon.saturating_sub(SystemClock.now().since(started));
        let delivered = turn.delivered;
        if let Some((at, _)) = delivered {
            going.event(at, Body::FirstDelivery)?;
        }

        let mut round = 0;
        let mut validation = Duration::ZERO;
        let mut replaced = BTreeSet::new();
        let aside = ready.copy.next_to_it("aside");
        let checks_began = SystemTime::now();
        let (outcome, ended, has_ended) = loop {
            if let Some(outcome) = turn.failed.take() {
                break (outcome, SystemClock.now(), false);
            }
            let (verdicts, ended) = self.check(going, &ready, round, until, &aside)?;
            validation += verdicts.iter().map(|one| Duration::from_secs_f64(one.took_ms / 1e3)).sum::<Duration>();
            replaced.extend(verdicts.iter().flat_map(|verdict| verdict.replaced.iter().cloned()));
            let outcome = judge(&verdicts, ended.since(started) > horizon || Instant::now() >= until, self.here.stop);
            if !matches!(outcome, Outcome::Rejected { .. }) || round >= self.send_back {
                break (outcome, ended, true);
            }
            round += 1;
            going.event(SystemClock.now(), Body::SentBack { round })?;
            let prompt = what_failed(&verdicts);
            let limit = until.saturating_duration_since(Instant::now());
            let name = format!("claude-{round:02}");
            let say = Say { prompt, first: false, is_task: false, is_work: true, mode, limit, name: &name, events };
            (turn, _) = self.through_cuts(going, &mut ready, say)?;
        };
        let used = unused.zip(ready.window.as_mut().map(|one| one.window.used()));
        going.event(ended, Body::RunFinished { outcome: outcome.clone() })?;
        ready.road.look(&ready.runtime);
        for path in &replaced {
            let text = format!("{} was not as at the beginning, and the hidden one took its place", path.display());
            going.event(ended, Body::Note { text })?;
        }

        // From here on the clock does not run. First what was made, without what the checks brought.
        if self.send_back == 0 {
            verify::put_back(self.task, &ready.copy.work, &aside, checks_began)?;
        }
        for (folder, commit) in &ready.copy.repositories {
            let name = if folder.as_os_str().is_empty() {
                "work.patch".to_owned()
            } else {
                format!("work-{}.patch", verify::plain(&folder.to_string_lossy()))
            };
            // Whoever worked there can have broken the repository, and that is no reason to lose the run.
            if let Err(problem) =
                git::patch(&ready.copy.work.join(folder), commit, &going.folder.join(name), &Stop::default())
            {
                going
                    .event(SystemClock.now(), Body::Note { text: scrub(&format!("there is no patch: {problem:#}")) })?;
            }
        }
        // Before anybody asks Claude Code for more, because then the work and the answer would be others.
        let answer = going.folder.join(&turn.printed);
        let answer = has_ended.then(|| rules::last_answer(&answer, mode));
        let rules = rules::look(self.here.loaded, &ready.copy, &going.folder, answer, self.here.stop)?;
        let recalled = self.ask_for_facts(going, &ready)?;
        let report = ready.server.take().map(|server| ready.runtime.block_on(server.stop()));
        if let Some(report) = &report {
            jsonl::replace(&going.folder.join("sim-report.json"), &serde_json::to_vec_pretty(report)?)?;
        }

        // Whoever listens there can have a turn too.
        ready.own.close();
        let unknown_turns = going.turns(self.turns, 0, Some((started, ended)))?;
        let (all, broken) = jsonl::read_all::<Event>(&going.folder.join(EVENTS))?;
        let trace = Trace::of(&all);
        let mut found = Found::new(outcome, started, self.environment.clone());
        let ms = |time: Duration| time.as_secs_f64() * 1e3;
        found.tvc_ms = found.outcome.accepted().then(|| ms(ended.since(started)));
        found.first_delivery_ms = delivered.map(|(at, _)| ms(at.since(started)));
        found.validation_ms = (!validation.is_zero()).then(|| ms(validation));
        found.metrics = trace.metrics;
        IN_THE_RECORD.iter().for_each(|name| drop(found.metrics.remove(*name)));
        if let Some((at, true)) = delivered {
            let how = "Claude Code says that it has finished only when the agents of the background have ended, so this \
                       is when we heard it";
            found.metrics.insert("first_delivery_ms".into(), Observed::estimated(ms(at.since(started)), how));
        }
        found.usage = trace.totals.usage;
        found.cost_usd = trace.totals.cost_usd;
        if self.claude.session.as_ref().is_some_and(|session| session.then != Then::Fresh) {
            // The session counts what was written before the task too, and that was not in this time.
            let since = ["requests", "counters"].iter().filter_map(|who| trace.totals.said.get(*who));
            let written = since.map(|usage| usage.output).max();
            found.metrics.insert("tps_task".into(), speed_since(written, found.tvc_ms));
        }
        found.metrics.extend(unknown_turns);
        self.add_what_was_around(&mut found, &ready, &recalled);
        found.metrics.extend(ready.road.metrics());
        let watch = ready.watch.take().map(RefCell::into_inner);
        if let Some(watch) = &watch {
            found.metrics.extend(watch.metrics().into_iter().map(|(name, value)| (name.to_owned(), value)));
            if watch.cuts() > 0 {
                at_least(&mut found, &trace.timeline.requests, &trace.totals.said);
            }
            if !self.arm.cuts.is_empty() {
                let mut file = jsonl::Writer::open(going.folder.join(cuts::CUTS))?;
                watch.all(started).iter().try_for_each(|cut| file.write(cut))?;
            }
            for text in watch.missed() {
                going.event(SystemClock.now(), Body::Note { text })?;
            }
        }
        if mode == Mode::Interactive {
            let said = |round: u32| if round == 0 { "claude".to_owned() } else { format!("claude-{round:02}") };
            let file = |round| ready.copy.next_to_it(&format!("{}.delivered", said(round)));
            let most = (0..=round).map(|round| terminal::members(&file(round))).max().unwrap_or(0);
            found.metric("team_members", most as f64);
        }
        if let Some((before, after)) = used {
            found.metrics.extend(of_the_terminal(&before, &after));
        }
        found.metrics.extend(rules::metrics(&rules));
        found.rules = rules;
        found.metric("sent_back", f64::from(round));
        found.metric("hidden_replaced", replaced.len() as f64);
        found.problems = problems(&all, turn.finished.stream.as_ref(), self.claude, self.environment);
        found
            .problems
            .extend(ready.servers.iter().flat_map(|servers| servers::missing("the task brings", &servers.names, &all)));
        if self.claude.plugins.is_some() {
            found.problems.extend(plugins::wrong(self.plugins, &all));
        }
        if !self.arm.offers.is_empty() {
            let seen = match mode {
                Mode::Headless | Mode::Sdk => offered::Seen::in_streams(&going.folder)?,
                Mode::Interactive => offered::Seen::Unknown("in a terminal nobody sees which commands there were"),
                Mode::Text | Mode::Json => offered::Seen::Unknown("a log does not say which commands there were"),
            };
            found.metrics.insert(offered::USES.into(), offered::uses(&self.arm.offers, &seen, &all));
            found.problems.extend(offered::missing(&self.arm.offers, &all));
        }
        if broken > 0 {
            found.problems.push(format!("{broken} events cannot be read"));
        }
        found.problems.extend(report.as_ref().and_then(crate::simulate::problem));
        found.problems.extend(watch.iter().flat_map(Watch::problems));
        Ok(found)
    }

    /// Runs the checks. If Claude Code can go on afterwards, in another copy, for nothing of what is hidden to stay.
    fn check(
        &self,
        going: &Going,
        ready: &Ready,
        round: u32,
        until: Instant,
        aside: &Path,
    ) -> Result<(Vec<Verdict>, Stamp)> {
        let mut ended = SystemClock.now();
        let prefix = if round == 0 { "check-".to_owned() } else { format!("check-round-{round}-") };
        let mut place = Place::of(&ready.copy, &ready.env, &going.folder, &prefix);
        let other = ready.copy.next_to_it(&format!("checked-{round}"));
        if self.send_back > 0 {
            files::copy(&ready.copy.work, &other, false)?;
            place.work = &other;
        } else {
            place.aside = Some(aside);
        }
        let mut lost = Ok(());
        let verdicts = verify(self.task, &place, Some(until), self.here.stop, |at, moment| {
            let said = match moment {
                Moment::Begins(check) => going.event(at, Body::CheckStarted { check: check.name.clone() }),
                Moment::Ends(check, verdict) => {
                    ended = at;
                    let exit_code = verdict.how.as_ref().and_then(How::code);
                    going
                        .event(at, Body::CheckFinished { check: check.name.clone(), passed: verdict.passed, exit_code })
                }
            };
            if said.is_err() {
                lost = said;
            }
        })?;
        lost?;
        if self.send_back > 0 {
            files::remove(&other)?;
        }
        Ok((verdicts, ended))
    }

    /// Asks for what was planted before the task, in the session where the task was. Nothing if nobody planted anything.
    fn ask_for_facts(&self, going: &Going, ready: &Ready) -> Result<Option<(Result<recall::Score, String>, Spent)>> {
        let Some(key) = &ready.key else { return Ok(None) };
        let (name, events) = ("facts", "facts.jsonl");
        let prompt = key.question();
        let limit = AROUND;
        let mode = Mode::Headless;
        let say = Say { prompt, first: false, is_task: false, is_work: false, mode, limit, name, events };
        let turn = self.turn(going, ready, &say)?;
        let spent = spent(&going.folder.join(events));
        let score = match turn.failed {
            Some(outcome) => Err(format!("nobody answered: {}", outcome.word())),
            None => recall::score(key, &answer(&going.folder.join("facts.stream.jsonl")))
                .map_err(|problem| problem.to_string()),
        };
        jsonl::replace(&going.folder.join("facts.json"), &serde_json::to_vec_pretty(&score.as_ref().ok())?)?;
        Ok(Some((score, spent)))
    }

    /// Adds to what the task spent what was spent around it.
    fn add_what_was_around(
        &self,
        found: &mut Found,
        ready: &Ready,
        recalled: &Option<(Result<recall::Score, String>, Spent)>,
    ) {
        let Some(session) = &self.claude.session else { return };
        // A session that goes on says each time all that it has spent since its beginning. Without a stream nobody hears
        // that, and what was counted is only of the program that did the task.
        let goes_on = session.then != Then::Fresh;
        let mut before_is_inside = goes_on && self.claude.mode.unwrap_or_default().has_stream();
        if let Some((score, spent)) = recalled {
            let mut put = |name: &str, of: fn(&recall::Score) -> f64| {
                let value = match score {
                    Ok(score) => Observed::Known(of(score)),
                    Err(why) => Observed::unknown(why.clone()),
                };
                found.metrics.insert(name.to_owned(), value);
            };
            put("facts_right_ratio", |score| score.right.estimate);
            put("facts_wrong_ratio", recall::Score::wrong);
            put("facts_missing_ratio", recall::Score::missing);
            if session.changed > 0 {
                put("facts_stale_ratio", |score| score.stale().unwrap_or_default());
            }
            if !spent.unknown {
                // This is the last word of the same session, with everything inside.
                found.cost_usd = Observed::Known(spent.cost_usd);
                found.usage = Observed::Known(spent.usage);
                before_is_inside = goes_on;
            }
        }
        if ready.before.unknown {
            found.cost_usd = Observed::unknown("nobody knows what the turns before the task cost");
            return;
        }
        found.metric("before_cost_usd", ready.before.cost_usd);
        if !before_is_inside {
            let before = &ready.before;
            found.cost_usd = found.cost_usd.clone().map(|cost| cost + before.cost_usd);
            found.usage = found.usage.clone().map(|usage| [usage, before.usage].into_iter().sum());
        }
    }

    /// A turn of the work with all its cuts: whoever is killed goes on in another process, in the time and with the money
    /// that are left. Says when the first one got its prompt too.
    fn through_cuts(&self, going: &Going, ready: &mut Ready, mut say: Say<'_>) -> Result<(Turn, Stamp)> {
        let whole = say.prompt.clone();
        let mut name = say.name.to_owned();
        let mut turn = self.turn(going, ready, &say)?;
        let prompted = turn.finished.prompted;
        let until = Instant::now() + say.limit.saturating_sub(SystemClock.now().since(prompted));
        let mut left_behind = Vec::new();
        loop {
            // A session can be so new that it was not kept when it was cut.
            let is_lost = !say.first && turn.failed.is_some() && !left_behind.is_empty() && is_gone(going, &name);
            if is_lost {
                ready.setup.with_new_session()?;
                let text = "Claude Code did not find its session, and began another one".to_owned();
                going.event(SystemClock.now(), Body::Note { text })?;
            } else if let Some(survivors) = turn.cut.take() {
                left_behind.push(survivors);
            } else {
                break;
            }
            say.limit = until.saturating_duration_since(Instant::now());
            turn.failed = if say.limit.is_zero() { Some(Outcome::TimedOut) } else { self.no_money(going, ready) };
            if turn.failed.is_some() {
                break;
            }
            let number = ready.watch.as_ref().map_or(0, |watch| watch.borrow().cuts());
            name = format!("claude-after-cut-{number}{}", if is_lost { "-again" } else { "" });
            (say.prompt, say.first, say.is_task) = (cuts::go_on(&whole), is_lost, false);
            if let Some(watch) = &ready.watch {
                watch.borrow_mut().again();
            }
            turn = self.turn(going, ready, &Say { name: &name, prompt: say.prompt.clone(), ..say })?;
            if let Some(watch) = &ready.watch {
                // A line that came just before its end is one too.
                watch.borrow_mut().look();
                watch.borrow_mut().started(number, turn.finished.started);
            }
        }
        // Nobody checks the work while somebody still changes it.
        let left: usize = left_behind.iter().map(|survivors| survivors.end()).sum();
        if left > 0 {
            let text = format!("{left} programs of before a cut were still there, and we ended them");
            going.event(SystemClock.now(), Body::Note { text })?;
        }
        if let Some(watch) = &ready.watch {
            watch.borrow_mut().look();
        }
        Ok((turn, prompted))
    }

    /// Gives the next process what is left to spend. If nothing is, or nobody knows it, this is how the run ends.
    fn no_money(&self, going: &Going, ready: &mut Ready) -> Option<Outcome> {
        let budget = self.budget_usd?;
        let events = jsonl::read_all::<Event>(&going.folder.join(EVENTS)).map(|(all, _)| all).unwrap_or_default();
        let why = match Trace::of(&events).totals.cost_usd.value() {
            Some(cost) if budget - cost >= LEAST_USD => {
                ready.setup.may_spend(budget - cost);
                return None;
            }
            Some(_) => "it reached the limit of what may be spent",
            None => "nobody knows what it had spent before the cut, so nobody can hold the limit",
        };
        Some(Outcome::Stopped { why: why.to_owned() })
    }

    /// One turn: starts Claude Code, gives it the prompt and waits until it has ended with all that it started.
    fn turn(&self, going: &Going, ready: &Ready, say: &Say<'_>) -> Result<Turn> {
        let survivors = Arc::new(Survivors::new(self.here.lab));
        let heard = survivors.clone();
        let recorder = Recorder::open(going.folder.join(say.events), Some(going.id.clone()), cc_host::host_id())?
            .listen(move |event| heard.hear(event));
        let recorder = Arc::new(recorder);
        let delivered = ready.copy.next_to_it(&format!("{}.delivered", say.name));
        let setup = &ready.setup;
        let ours = std::env::current_exe()?;
        // Without a stream, a hook says when it delivers or fails.
        let hooks_of_ours = (!say.mode.has_stream()).then(|| terminal::hooks(&ours, &delivered));
        let mut what = if say.mode != Mode::Interactive {
            let words = self.headless_words(setup, say, hooks_of_ours.as_ref());
            let mut what = match self.claude.sdk.as_ref().filter(|_| self.claude.mode == Some(Mode::Sdk)) {
                Some(sdk) => {
                    let (node, words) = sdk::instead(sdk, &setup.program, &words, &ready.copy.next_to_it("."))?;
                    Launch::new(node, words)
                }
                None => Launch::new(&setup.program, words),
            };
            what.input = Input::Bytes(say.prompt.clone().into_bytes());
            what.stream = say.mode.has_stream();
            what.stdout = Output::File(going.folder.join(printed(say)));
            what
        } else {
            let mut words: Vec<std::ffi::OsString> = vec!["inside-terminal".into(), "--delivered".into()];
            words.extend([delivered.clone().into(), "--screen".into()]);
            words.push(going.folder.join(format!("{}.screen.bin", say.name)).into());
            if let Some(one) = &ready.window {
                words.extend(["--window".into(), one.window.socket().into()]);
            }
            words.push("--".into());
            words.push(setup.program.clone().into());
            words.extend(setup.turn(say.first, hooks_of_ours.as_ref()));
            // What comes after this is the prompt, whatever it begins with.
            words.extend(["--".into(), say.prompt.clone().into()]);
            let mut what = Launch::new(ours, words);
            what.input = Input::Nothing;
            what.stdout = Output::Nowhere;
            what
        };
        what.folder = Some(ready.copy.work.clone());
        if say.mode == Mode::Interactive {
            // What the terminal of whoever measures says about itself is not so here.
            what.variables.extend(window::VARIABLES.map(|name| (name.into(), None)));
        }
        what.variables.extend(setup.variables.iter().cloned());
        what.has_task = say.is_task;
        what.stderr = Output::File(going.folder.join(format!("{}.stderr.txt", say.name)));
        what.key = Some(self.here.lab.private().join("seal.key"));
        // Whoever works must not hear where the lab is: the hidden checks are there, and what we write about the run.
        // So hooks write next to the copy, and without fingerprints.
        let hooks = ready.copy.next_to_it(&format!("{}.hooks.jsonl", say.name));
        what.variables.push((cc_profiler::setup::EVENTS.into(), Some(hooks.clone().into())));
        what.variables.push((cc_profiler::setup::KEY.into(), None));
        // Nor the lab that whoever measures has for every day: what one run leaves there another one would find.
        let own = ready.own.variables(self.turns, &going.id);
        what.variables.extend(own.map(|(name, value)| (name.into(), Some(value.into()))));
        what.limit = Some(say.limit);
        what.own_group = true;
        let stop = self.here.stop;
        let watch = ready.watch.as_ref().filter(|_| say.is_work);
        let is_cut = Cell::new(false);
        // Nobody asks this any more once Claude Code has ended, so its number is its own whenever it is cut.
        let asked = async {
            while !stop.asked() {
                if let Some(watch) = watch {
                    is_cut.set(is_cut.get() || cut_if_due(watch, &survivors));
                }
                tokio::time::sleep(if watch.is_some() { cuts::LOOK } else { Duration::from_millis(50) }).await;
            }
        };
        let finished = ready.runtime.block_on(launch(what, recorder.clone(), asked));
        let finished = match finished {
            Ok(finished) => finished,
            Err(problem) => {
                survivors.end();
                return Err(problem);
            }
        };
        // It can have ended by itself just before.
        let ok = finished.stream.as_ref().and_then(|seen| seen.turns.last()).is_some_and(|turn| turn.ok);
        let is_kill = finished.signal == Some(Signal::KILL.as_raw()) && finished.stopped.is_none();
        let cut = watch.filter(|_| is_cut.get()).filter(|watch| {
            let is_cut = is_kill && !ok;
            if !is_cut {
                watch.borrow_mut().was_no_cut();
            }
            is_cut
        });
        if let Some(at) = cut.and_then(|watch| watch.borrow().last()) {
            going.event(at, Body::Cut { planned: true })?;
        }
        let left = if cut.is_some() { 0 } else { survivors.end() };
        // Anybody could write there, and only what a hook sees is taken.
        let from_hooks = jsonl::read_all::<Event>(&hooks).map(|(all, _)| all).unwrap_or_default();
        recorder.record_all(from_hooks.into_iter().filter(|event| event.source == Source::Hook))?;
        if left > 0 {
            let text = format!("{left} programs that Claude Code had started were still there, and we ended them");
            going.event(SystemClock.now(), Body::Note { text })?;
        }
        // Without a stream nobody else says how a turn ended.
        let error = (!say.mode.has_stream()).then(|| terminal::failure(&delivered)).flatten();
        let delivered = if say.mode.has_stream() {
            finished.first_delivery().map(|at| (at, had_background(&going.folder.join(say.events))))
        } else {
            terminal::deliveries(&delivered).first().map(|one| (one.at, false))
        };
        let failed = self.why_nothing(going, say, &finished, delivered.is_some(), error);
        Ok(Turn { finished, delivered, failed, printed: printed(say), cut: cut.map(|_| survivors) })
    }

    fn headless_words(
        &self,
        setup: &Setup,
        say: &Say<'_>,
        hooks: Option<&serde_json::Value>,
    ) -> Vec<std::ffi::OsString> {
        let mut words = setup.turn(say.first, hooks);
        let usual = self.claude.mode.unwrap_or_default();
        if say.mode.has_stream() && !usual.has_stream() {
            // An arm without a stream has turns before and after the task whose answer has to be read.
            let own = setup::printing(usual).len();
            words.splice(0..own, ["-p", "--output-format", "stream-json", "--verbose"].map(Into::into));
        }
        words
    }

    /// Why there is nothing to check after a turn. Nothing if there is.
    fn why_nothing(
        &self,
        going: &Going,
        say: &Say<'_>,
        finished: &Finished,
        delivered: bool,
        error: Option<String>,
    ) -> Option<Outcome> {
        match finished.stopped {
            Some(Stopped::Asked) => return Some(stopped()),
            Some(Stopped::TooLong) => return Some(Outcome::TimedOut),
            None => {}
        }
        let last = finished.stream.as_ref().and_then(|seen| seen.turns.last());
        // Without a stream it is the hook that says it, and headless also how it ends.
        let went_well = match say.mode {
            Mode::Headless | Mode::Sdk => last.is_some_and(|turn| turn.ok),
            Mode::Text | Mode::Json => delivered && error.is_none() && finished.exit_code == Some(0),
            Mode::Interactive => delivered && error.is_none(),
        };
        if went_well {
            return None;
        }
        let reason = last.and_then(|turn| turn.reason.clone()).or(error);
        // Once it has answered, the last line of a text is the answer, and that is in no record.
        let is_answer = say.mode == Mode::Text && delivered;
        let log = going.folder.join(printed(say));
        let reason = reason.or_else(|| last_line(&log, say.mode).filter(|_| !is_answer));
        let said = program::tail_of(&going.folder.join(format!("{}.stderr.txt", say.name)), 2_000);
        let said = said.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default().trim();
        let is_money = |said: &str| said.contains("budget");
        // Without a stream it can be said to whoever watches.
        if reason.as_deref().is_some_and(is_money) || (!say.mode.has_stream() && !delivered && is_money(said)) {
            return Some(Outcome::Stopped { why: "it reached the limit of what may be spent".to_owned() });
        }
        let how = match (finished.exit_code, finished.signal) {
            (Some(code), _) => format!("Claude Code ended with {code}"),
            (None, signal) => format!("Claude Code was ended by signal {}", signal.unwrap_or(0)),
        };
        let parts = [Some(how), reason.map(|reason| format!("`{reason}`")), (!said.is_empty()).then(|| scrub(said))];
        let why: Vec<_> = parts.into_iter().flatten().collect();
        Some(Outcome::Failed { why: why.join(", ").chars().take(500).collect() })
    }
}

/// What the real terminal used while the clock ran.
fn of_the_terminal(before: &Used, after: &Used) -> [(String, Observed<f64>); 2] {
    const GONE: &str = "at the end the system said nothing of the processes of the terminal";
    let or_unknown = |value: Option<f64>| value.map_or_else(|| Observed::unknown(GONE), Observed::Known);
    [
        ("terminal_cpu_ms".to_owned(), or_unknown(after.since(before).map(|time| time.as_secs_f64() * 1e3))),
        ("terminal_memory_bytes".to_owned(), or_unknown(after.memory_bytes().map(|bytes| bytes as f64))),
    ]
}

/// Where what it prints goes, in the folder of the run.
fn printed(say: &Say<'_>) -> String {
    format!("{}.{}", say.name, if say.mode.has_stream() { "stream.jsonl" } else { "log.txt" })
}

/// Why a run without a stream ended badly, by the log that it left: the kind of its end in JSON, and the last line if it
/// is text. Nothing in the other modes.
fn last_line(log: &Path, mode: Mode) -> Option<String> {
    let end = || program::tail_of(log, 64 << 10);
    let said = match mode {
        Mode::Json => {
            let said: serde_json::Value = serde_json::from_str(end().trim()).ok()?;
            said["subtype"].as_str().filter(|kind| *kind != "success").map(str::to_owned)
        }
        Mode::Text => end().lines().rev().find(|line| !line.trim().is_empty()).map(|line| line.trim().to_owned()),
        _ => None,
    };
    said.map(|said| scrub(&said).chars().take(300).collect())
}

/// Kills Claude Code if one of the files has its lines, and says whether it did.
fn cut_if_due(watch: &RefCell<Watch>, survivors: &Survivors) -> bool {
    let mut watch = watch.borrow_mut();
    watch.look();
    let cut = watch.is_due() && survivors.cut();
    if cut {
        watch.cut(SystemClock.now());
    }
    cut
}

/// Whether the process with this name was asked for a session and said that it is not there.
fn is_gone(going: &Going, name: &str) -> bool {
    ["stderr.txt", "stream.jsonl"]
        .iter()
        .any(|file| program::tail_of(&going.folder.join(format!("{name}.{file}")), 4_000).contains(GONE))
}

/// A process that was killed never said its last word, and the session that goes on may not know what that one had spent.
/// So it is the most that anybody says, and there can have been more.
fn at_least(found: &mut Found, requests: &[lab_trace::Request], said: &BTreeMap<String, Usage>) {
    const HOW: &str = "Claude Code was killed, and what it had not said by then nobody knows: at least this";
    let of_requests: f64 = requests.iter().filter_map(|request| request.cost_usd).sum();
    let cost = found.cost_usd.value().copied().or((of_requests > 0.0).then_some(of_requests));
    if let Some(cost) = cost {
        found.cost_usd = Observed::estimated(cost.max(of_requests), HOW);
    }
    let most = said.values().chain(found.usage.value()).max_by_key(|usage| usage.all_input() + usage.output);
    if let Some(usage) = most.copied() {
        found.usage = Observed::estimated(usage, HOW);
        for (name, tokens) in [
            ("input_tokens", usage.input),
            ("output_tokens", usage.output),
            ("cache_read_tokens", usage.cache_read),
            ("cache_write_tokens", usage.cache_write),
        ] {
            found.metrics.insert(name.to_owned(), Observed::estimated(tokens as f64, HOW));
        }
    }
}

pub(crate) fn stopped() -> Outcome {
    Outcome::Stopped { why: "somebody said stop".to_owned() }
}

/// What the checks mean for the work.
pub(crate) fn judge(verdicts: &[Verdict], late: bool, stop: &Stop) -> Outcome {
    if verdicts.iter().any(|verdict| verdict.how == Some(How::Stopped)) && stop.asked() {
        return stopped();
    }
    let failed: Vec<_> = verdicts.iter().filter(|verdict| !verdict.passed).map(|one| one.check.clone()).collect();
    if late {
        // Also if they passed at last: the time was fixed before.
        Outcome::TimedOut
    } else if let Some(broken) = verdicts.iter().find_map(|verdict| verdict.problem.as_ref()) {
        Outcome::Failed { why: format!("a check could not run: {broken}") }
    } else if failed.is_empty() {
        Outcome::Accepted
    } else {
        Outcome::Rejected { failed }
    }
}

/// What Claude Code is told when its work comes back.
fn what_failed(verdicts: &[Verdict]) -> String {
    let mut text = "The work was checked, and it is not done yet. These checks failed:\n".to_owned();
    for verdict in verdicts.iter().filter(|verdict| !verdict.passed) {
        let how = verdict.how.as_ref().map(How::to_string).unwrap_or_default();
        let end = program::tail_of(&verdict.said, SENT_BACK);
        text += &format!("\n{} ({how}):\n{}\n", verdict.check, end.trim_end());
    }
    text
}

/// What was spent in the turns whose events are in this file.
fn spent(events: &Path) -> Spent {
    let trace = Trace::of(&jsonl::read_all::<Event>(events).map(|(all, _)| all).unwrap_or_default());
    let (usage, cost) = (trace.totals.usage.value().copied(), trace.totals.cost_usd.value().copied());
    let unknown = usage.is_none() || cost.is_none();
    Spent { usage: usage.unwrap_or_default(), cost_usd: cost.unwrap_or_default(), unknown }
}

/// How many tokens were written in each second of the task, by what was counted since it began.
fn speed_since(written: Option<u64>, tvc_ms: Option<f64>) -> Observed<f64> {
    match (written, tvc_ms.filter(|time| *time > 0.0)) {
        (_, None) => Observed::unknown("there is no time to verified completion"),
        (None, _) => Observed::unknown("nobody counts what was written in the task apart from what was before it"),
        (Some(tokens), Some(time)) => {
            Observed::estimated(tokens as f64 / (time / 1e3), "the tokens of the requests since the task was given")
        }
    }
}

/// Whether agents were launched that did not make the main one wait.
fn had_background(events: &Path) -> bool {
    let Ok((all, _)) = jsonl::read_all::<Event>(events) else { return false };
    all.iter().any(|event| matches!(event.body, Body::AgentStarted { background: Some(true), .. }))
}

/// The last answer in a stream that was kept.
pub(crate) fn answer(stream: &Path) -> String {
    let lines = jsonl::read_all::<serde_json::Value>(stream).map(|(all, _)| all).unwrap_or_default();
    let last = lines.iter().rev().find(|line| line["type"] == "result");
    last.and_then(|line| line["result"].as_str()).unwrap_or_default().to_owned()
}

/// Whether somebody who was asked for `asked` got it. What answers can say its day too.
fn is_model(asked: &str, seen: &str) -> bool {
    let plain = |name: &str| name.split('[').next().unwrap_or_default().to_owned();
    let (asked, seen) = (plain(asked), plain(seen));
    seen.strip_prefix(&asked).is_some_and(|rest| {
        rest.is_empty()
            || rest.strip_prefix('-').is_some_and(|day| day.len() == 8 && day.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// What was seen and is not what was asked. What nobody could see is said too, if it is the model: without it nobody
/// knows what was measured.
pub(crate) fn problems(
    events: &[Event],
    stream: Option<&cc_profiler::stream::Seen>,
    claude: &Claude,
    environment: &Environment,
) -> Vec<String> {
    let asked = claude.model.as_deref().unwrap_or_default();
    let effort = claude.effort.as_deref().unwrap_or_default();
    let version = environment.claude.as_ref().and_then(|claude| claude.version.as_deref());
    let mut problems = BTreeSet::new();
    let mut model_seen = false;
    let mut look = |model: Option<&str>| {
        if let Some(model) = model {
            model_seen = true;
            if !is_model(asked, model) {
                problems.insert(format!("the model was {model} and not {asked}"));
            }
        }
    };
    look(stream.and_then(|seen| seen.model.as_deref()));
    let mut others = BTreeSet::new();
    let mut fast = stream.is_some_and(|seen| seen.fast);
    for event in events {
        match &event.body {
            Body::SessionStarted(session) => {
                look(session.model.as_deref());
                if let Some(seen) = session.effort.as_deref().filter(|seen| *seen != effort) {
                    others.insert(format!("the effort was {seen} and not {effort}"));
                }
                if let (Some(seen), Some(version)) = (session.claude_version.as_deref(), version)
                    && seen != version
                {
                    others.insert(format!("Claude Code was {seen} and not {version}"));
                }
            }
            Body::RequestFinished(request) => {
                // Agents can have another model, and Claude Code has a small one for its own things. Those are its
                // choice, and the stream only names the requests of the main agent.
                if event.source == Source::Cli && event.main_agent() {
                    look(request.model.as_deref());
                }
                fast |= request.speed.as_deref() == Some("fast");
            }
            _ => {}
        }
    }
    // In a terminal or with only a log there is no stream, and the telemetry says which models there were.
    if !model_seen {
        let requests = events.iter().filter_map(|event| match &event.body {
            Body::RequestFinished(request) => request.model.as_deref(),
            _ => None,
        });
        let all: BTreeSet<_> = requests.collect();
        if all.is_empty() {
            others.insert("nobody saw which model answered".to_owned());
        } else if !all.iter().any(|seen| is_model(asked, seen)) {
            others.insert(format!("the model was {} and not {asked}", all.into_iter().collect::<Vec<_>>().join(", ")));
        }
    }
    if fast {
        others.insert("fast mode was on".to_owned());
    }
    // Some variable or some file of settings can send everything to another address.
    let simulated = |event: &Event| event.request_id.as_ref().is_some_and(|id| cc_sim::is_ours(id.as_str()));
    if claude.simulate.is_none() && events.iter().any(simulated) {
        others.insert("our simulated provider answered, and this run says that it is real".to_owned());
    }
    problems.into_iter().chain(others).collect()
}

/// Says before anything runs why it would not.
pub(crate) fn preflight(loaded: &Loaded, arm: usize, cold: bool) -> Result<()> {
    let claude = &loaded.claude(arm);
    setup::program(claude)?;
    loaded.plugins(arm)?;
    offered::installed(&loaded.arms[arm].arm, claude)?;
    let sdk = claude.sdk.as_ref().filter(|_| claude.mode == Some(Mode::Sdk));
    match setup::problem(claude, cold).or_else(|| sdk.and_then(sdk::problem)) {
        Some(problem) => bail!(problem),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::environment::ClaudeSetup;
    use lab_core::event::{RequestFinished, SessionStarted};

    fn verdict(name: &str, how: How) -> Verdict {
        Verdict {
            check: name.to_owned(),
            passed: how.ok(),
            how: Some(how),
            problem: None,
            critical: false,
            took_ms: 1.0,
            said: "/no/such/file".into(),
            replaced: Vec::new(),
        }
    }

    #[test]
    fn only_all_of_them_in_time_is_accepted() {
        let stop = Stop::default();
        let (good, bad) = (|| verdict("a", How::Exited(0)), || verdict("b", How::Exited(1)));
        assert_eq!(judge(&[good()], false, &stop), Outcome::Accepted);
        assert_eq!(judge(&[good()], true, &stop), Outcome::TimedOut);
        assert_eq!(judge(&[good(), bad()], false, &stop), Outcome::Rejected { failed: vec!["b".to_owned()] });
        let nobody = Verdict { how: None, problem: Some("no program".into()), ..bad() };
        assert!(matches!(judge(&[nobody], false, &stop), Outcome::Failed { .. }));
        stop.ask();
        assert!(matches!(judge(&[verdict("a", How::Stopped)], false, &stop), Outcome::Stopped { .. }));
        assert!(what_failed(&[good(), bad()]).contains("b (ended with 1)"));
    }

    #[test]
    fn the_speed_of_a_task_does_not_have_what_was_before_it() {
        assert_eq!(speed_since(Some(50), Some(2_000.0)).value(), Some(&25.0));
        assert_eq!(speed_since(None, Some(2_000.0)).value(), None);
        assert_eq!(speed_since(Some(50), None).value(), None);
    }

    #[test]
    fn another_model_effort_version_or_speed_is_a_problem() {
        let claude = Claude { model: Some("claude-opus-5-6".into()), effort: Some("high".into()), ..Claude::default() };
        let setup = ClaudeSetup { version: Some("2.1.358".into()), ..ClaudeSetup::default() };
        let environment = Environment { claude: Some(setup), ..Environment::default() };
        let at = lab_core::clock::ManualClock::new().now();
        let event = |body| Event::new(at, Source::Cli, body);
        let started = |model: &str, effort: &str, version: &str| {
            event(Body::SessionStarted(SessionStarted {
                model: Some(model.into()),
                effort: Some(effort.into()),
                claude_version: Some(version.into()),
                ..SessionStarted::default()
            }))
        };
        let answered = |model: &str, speed: &str| {
            let (model, speed) = (Some(model.into()), Some(speed.into()));
            event(Body::RequestFinished(RequestFinished { model, speed, ..RequestFinished::default() }))
        };
        let look = |events: &[Event]| problems(events, None, &claude, &environment);
        let good = started("claude-opus-5-6[1m]", "high", "2.1.358");
        assert_eq!(look(&[good.clone(), answered("claude-opus-5-6-20261101", "normal")]), Vec::<String>::new());
        // What an agent or Claude Code itself asks to another model is its choice.
        let mut agent = answered("claude-haiku-5-5", "normal");
        agent.agent_id = Some("a1".into());
        assert_eq!(look(&[good.clone(), agent]), Vec::<String>::new());
        let all = look(&[started("claude-opus-5-5", "low", "2.1.359"), answered("claude-opus-5-6", "fast")]);
        assert_eq!(all.len(), 4, "{all:?}");
        assert_eq!(look(&[]), ["nobody saw which model answered"]);
        let mut ours = answered("claude-opus-5-6", "normal");
        ours.request_id = Some("req_sim_0123456789abcdef".into());
        assert_eq!(look(&[ours]), ["our simulated provider answered, and this run says that it is real"]);
        assert_eq!(look(&[good, answered("claude-opus-5-60", "normal")]).len(), 1);
    }
}
