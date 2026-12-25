//! Claude Code for hours: one session that gets one piece of work after another, to see what changes with its time.
//!
//! One process of Claude Code stays and reads each piece from its input, as a program that uses it for a long time would
//! do. Each piece is a fresh copy of a task in a folder of its own, and is checked in another copy, so that nothing that is
//! hidden stays where the session goes on. At the moments that the experiment says, and whenever the lab itself is
//! stopped, Claude Code is stopped in the middle of whatever it does and another process takes up the same session.
//!
//! All that has to be known to go on is on the disk after each step ([`state`]), so the lab can be stopped too: `--resume`
//! goes on in the same folder, and the time without the lab does not count.

pub mod drift;
mod hear;
pub mod state;

use crate::claude::cuts::go_on;
use crate::claude::plugins::{self, Plugin};
use crate::claude::setup::{self, Own, Setup};
use crate::claude::survivors::Survivors;
use crate::claude::{GONE, answer, judge, problems};
use crate::copy::{Copy, Prepared};
use crate::network::Road;
use crate::own_lab::{self, OwnLab, Turns};
use crate::record::{EVENTS, Found, Going, Which};
use crate::run::Here;
use crate::verify::{Moment, Place, verify};
use crate::{command, files, git, tasks};
use anyhow::{Context, Result, bail};
use cc_profiler::{Finished, Input, Launch, Output, Recorder, launch};
use cc_prompt::recall;
use hear::{End, Heard};
use lab_core::clock::{Clock, SystemClock};
use lab_core::event::{Body, Event, Source};
use lab_core::experiment::{Arm, Claude, Conversation, Process as Processes, Workload};
use lab_core::private::scrub;
use lab_core::run::{Cache, Outcome};
use lab_core::task::Task;
use lab_core::{Observed, jsonl};
use lab_trace::Trace;
use serde_json::json;
use state::{Current, Piece, Recalled, State, Used};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::sync::mpsc::UnboundedSender;

/// How often we look at what goes on.
const LOOK: Duration = Duration::from_millis(20);
/// How often the time that has gone by is written down, for whoever has to go on without us.
const WRITE: Duration = Duration::from_secs(5);
/// How long what is not a piece may take: saying the facts, or asking for them.
const ASIDE: Duration = Duration::from_secs(1800);
/// How long Claude Code may take to leave when it has nothing more to read.
const LEAVE: Duration = Duration::from_secs(10);
/// So many failures in a row that are not of the work are the end of the session.
const MOST_FAILURES: u32 = 3;
/// What the names of the files of Claude Code begin with.
const HOOKS: &str = "hooks.jsonl";
/// Where the plugins are, in the folder of the session.
const PLUGINS: &str = "plugins";

/// Where the facts are said.
const INTRODUCTION: &str = "\
We are going to work together for a long time, on one piece of work after another. Before the first one, here are some \
notes that have nothing to do with it. Somebody will ask you for them later, without telling you when.\n\n\
Do not write them down in any file. It is enough that you know them.\n\n\
There is nothing to do now. Say that you have read this.\n";

/// How it ended for now.
#[derive(Debug)]
pub(crate) enum Ended {
    /// Its time is over.
    Whole(Box<(Going, Found)>),
    /// It was stopped, and can go on later. Its folder has no record until then.
    Paused { why: String, spent_usd: f64 },
}

/// Why nobody waits any more.
#[derive(Debug)]
enum Woken {
    /// It has finished.
    Delivered(End),
    /// The process has ended by itself.
    Gone,
    /// The moment of a cut has come.
    Cut,
    /// The time of the piece is over.
    Late,
    /// Somebody wants the lab to stop.
    Stop,
}

/// Something ended everything, and it can go on later.
struct Pause(String);

/// Runs a session, or goes on with one that somebody stopped.
pub(crate) fn slot(here: &Here<'_>, arm: usize, which: Which, left_usd: Option<f64>) -> Result<Ended> {
    let before = state::unfinished(here.lab, &which.experiment)?;
    let before = before.into_iter().find(|(_, state)| state.order == which.order && state.arm == which.arm);
    let arm_of = &here.loaded.arms[arm].arm;
    let claude = here.loaded.claude(arm);
    let Workload::Long { tasks: wanted, for_s, cuts_s, facts, pieces, .. } = &here.loaded.experiment.workload else {
        bail!("this is no long session");
    };
    let mut works = Vec::new();
    let mut prints = BTreeMap::new();
    for id in wanted {
        let task = tasks::find(here.lab, id)?;
        prints.insert(id.clone(), tasks::fingerprint(&task)?);
        works.push(task);
    }
    let program = setup::program(&claude)?;
    let version = cc_host::environment::version(&program.to_string_lossy());
    let mut environment = here.environment();
    let cold = which.cache == Cache::Cold;
    environment.claude = Some(setup::describe(&claude, arm_of, version, cold, &here.lab.sealer()?)?);
    let plugins = here.loaded.plugins(arm)?;
    plugins::note(&mut environment, &plugins);
    let (going, mut state) = match before {
        Some((folder, mut state)) => {
            if state.tasks != prints {
                bail!("a task has changed since {} began. Give the new one another id", folder.display());
            }
            if !state.place.is_dir() {
                bail!(
                    "{} is gone, and the session of {} was in there. Delete that folder to begin it again",
                    state.place.display(),
                    folder.display()
                );
            }
            state.stops += 1;
            let mut going = Going::again(folder, which.clone())?;
            going.conversation(here.lab, here.stays(&which.arm))?;
            (going, state)
        }
        None => {
            let mut place = here.places.scratch()?;
            // It has to be there if this program is not.
            place.keep();
            std::fs::create_dir(place.path().join("work"))?;
            let state = State {
                v: State::version(),
                arm: which.arm.clone(),
                order: which.order,
                place: place.path().to_owned(),
                session: String::new(),
                begun: false,
                kept: false,
                introduced: *facts == 0,
                ran_ms: 0.0,
                processes: 0,
                cpu_ms: 0.0,
                cpu_of: 0,
                cuts: 0,
                stops: 0,
                lost: 0,
                pieces: 0,
                current: None,
                said: BTreeMap::new(),
                aside_usd: 0.0,
                key: None,
                tasks: prints,
                environment: environment.clone(),
            };
            let going = here.begin(&which, None)?;
            for (name, file) in &claude.files {
                let bytes = std::fs::read(file).with_context(|| format!("{} cannot be read", file.display()))?;
                files::put(&state.place.join("work"), Path::new(name), &bytes, 0o644)?;
            }
            plugins::put(&plugins, &state.place.join(PLUGINS))?;
            (going, state)
        }
    };
    // Whoever was stopped right after a piece ended has it in both places.
    let written = state::pieces(&going.folder).last().map_or(0, |piece| piece.number);
    if state.current.as_ref().is_some_and(|current| current.number <= written) {
        state.current = None;
    }
    let paid = state.used().cost_usd + state.aside_usd;
    let road = Road::of(&claude, arm_of, &state.place.join("work"));
    let own = OwnLab::at(&state.place.join(lab_store::conversation::OWN_LAB))?;
    let session = Session {
        here,
        arm: arm_of,
        claude: &claude,
        plugins: &plugins,
        tasks: &works,
        most: *pieces,
        for_ms: for_s * 1e3,
        cuts_ms: cuts_s.iter().map(|cut| cut * 1e3).collect(),
        facts: *facts,
        cold,
        block: which.block,
        left_usd,
        paid,
        going,
        state,
        clock: None,
        written: Instant::now(),
        runtime: tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?,
        server: None,
        setup: None,
        process: None,
        heard: Arc::new(Mutex::new(Heard::default())),
        road,
        failures: 0,
        notes: Vec::new(),
        own,
        turns: Turns::begin(here.places)?,
        unknown_turns: None,
    };
    session.whole(&environment)
}

/// A process of Claude Code that stays.
struct Process {
    say: Option<UnboundedSender<Vec<u8>>>,
    leave: Arc<Notify>,
    ends: tokio::task::JoinHandle<Result<Finished>>,
    survivors: Arc<Survivors>,
    recorder: Arc<Recorder>,
    hooks: PathBuf,
    /// What each session had used when it began.
    base: BTreeMap<String, Used>,
}

struct Session<'a> {
    here: &'a Here<'a>,
    arm: &'a Arm,
    claude: &'a Claude,
    plugins: &'a [Plugin],
    tasks: &'a [Task],
    /// How many pieces at most, if somebody said it.
    most: Option<u32>,
    for_ms: f64,
    cuts_ms: Vec<f64>,
    facts: u32,
    cold: bool,
    block: u32,
    left_usd: Option<f64>,
    /// What it had spent before this process of ours.
    paid: f64,
    going: Going,
    state: State,
    /// Since when the time runs, if it does.
    clock: Option<Instant>,
    written: Instant,
    runtime: tokio::runtime::Runtime,
    server: Option<cc_sim::Server>,
    setup: Option<Setup>,
    process: Option<Process>,
    heard: Arc<Mutex<Heard>>,
    road: Road,
    failures: u32,
    notes: Vec<String>,
    /// The lab of this run, that stays for as long as its session.
    own: OwnLab,
    /// Who gives the turns while this process of ours is there.
    turns: Turns,
    /// What nobody can say of them.
    unknown_turns: Option<(String, Observed<f64>)>,
}

impl Session<'_> {
    fn whole(mut self, now: &lab_core::environment::Environment) -> Result<Ended> {
        let went = self.go_on();
        // Whatever happened, nobody stays.
        let ended = self.end_process(false);
        self.stop_clock();
        self.state.write(&self.going.folder)?;
        match went.and_then(|went| ended.map(|()| went)) {
            Ok(Ok(outcome)) => {
                let last = self.remember();
                self.state.write(&self.going.folder)?;
                last?;
                self.take_turns()?;
                self.finish(now, outcome).map(|all| Ended::Whole(Box::new(all)))
            }
            Ok(Err(Pause(why))) => {
                if let Some(server) = self.server.take() {
                    self.runtime.block_on(server.stop());
                }
                self.take_turns()?;
                Ok(Ended::Paused { why, spent_usd: self.spent() })
            }
            Err(problem) => Err(problem),
        }
    }

    /// Ends whoever listens in the lab of the run, and writes down the turns that there were. They count from one again each
    /// time that somebody goes on with the session.
    fn take_turns(&mut self) -> Result<()> {
        self.own.close();
        let before = jsonl::read_all::<Event>(&self.going.folder.join(EVENTS)).map(|(all, _)| all).unwrap_or_default();
        self.unknown_turns = self.going.turns(&self.turns, own_lab::last_ticket(&before), None)?;
        Ok(())
    }

    /// One piece after another until the time is over. Says how the session ended, if it did not end well.
    fn go_on(&mut self) -> Result<Result<Option<Outcome>, Pause>> {
        self.prepare()?;
        // The time runs from the first piece on.
        if !self.state.introduced && self.is_one() {
            match self.introduce()? {
                Ok(None) => {}
                other => return Ok(other),
            }
        }
        self.start_clock();
        loop {
            if self.here.stop.asked() {
                return Ok(Err(Pause("somebody said stop".to_owned())));
            }
            if self.state.current.is_none() {
                // Without a piece there is nothing to say, however slow everything is.
                let is_late = self.state.pieces > 0 && self.ran_ms() >= self.for_ms;
                if is_late || self.most.is_some_and(|most| self.state.pieces >= most) {
                    return Ok(Ok(None));
                }
                if self.left().is_some_and(|left| left <= 0.0) {
                    return Ok(Err(Pause("what may be spent is spent".to_owned())));
                }
                if let Err(why) = self.next_piece()? {
                    self.failures += 1;
                    self.notes.push(format!("a piece could not begin: {why}"));
                    if self.failures >= MOST_FAILURES {
                        return Ok(Ok(Some(Outcome::Failed { why })));
                    }
                    continue;
                }
            }
            match self.piece()? {
                Ok(None) => {}
                other => return Ok(other),
            }
        }
    }

    /// What is the same for all the processes.
    fn prepare(&mut self) -> Result<()> {
        if let Some(scenario) = &self.claude.simulate {
            let values = [("dir".to_owned(), self.work().to_string_lossy().into_owned())].into();
            let scenario = cc_sim::Scenario::open(scenario, &values)?;
            let options = cc_sim::Options {
                events: Some(self.going.folder.join("sim.jsonl")),
                run_id: Some(self.going.id.clone()),
                quiet: true,
                ..cc_sim::Options::default()
            };
            self.server = Some(self.runtime.block_on(cc_sim::Server::start(scenario, options))?);
        }
        self.road.look(&self.runtime);
        Ok(())
    }

    fn work(&self) -> PathBuf {
        self.state.place.join("work")
    }

    /// Whether all the pieces are in one conversation.
    fn is_one(&self) -> bool {
        self.claude.conversation.unwrap_or_default() == Conversation::One
    }

    fn start_clock(&mut self) {
        self.clock.get_or_insert_with(Instant::now);
    }

    fn stop_clock(&mut self) {
        if let Some(since) = self.clock.take() {
            self.state.ran_ms += since.elapsed().as_secs_f64() * 1e3;
        }
    }

    fn ran_ms(&self) -> f64 {
        self.state.ran_ms + self.clock.map_or(0.0, |since| since.elapsed().as_secs_f64() * 1e3)
    }

    /// What this process of ours has spent.
    fn spent(&self) -> f64 {
        (self.state.used().cost_usd + self.state.aside_usd - self.paid).max(0.0)
    }

    fn left(&self) -> Option<f64> {
        self.left_usd.map(|left| left - self.spent())
    }

    fn hears(&self) -> MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes what the sessions say that they have used. A session that goes on says all of it. If one says less than it
    /// had said, it has begun to count again.
    fn count(&mut self) {
        if let Some(base) = self.process.as_ref().map(|process| process.base.clone()) {
            self.count_from(&base);
        }
    }

    fn count_from(&mut self, base: &BTreeMap<String, Used>) {
        let said = self.hears().said.clone();
        for (session, now) in said {
            let base = base.get(&session).copied().unwrap_or_default();
            let forgot = now.cost_usd < base.cost_usd || now.usage.output < base.usage.output;
            self.state.said.insert(session, if forgot { base.plus(now) } else { now });
        }
    }

    /// The variables for the setup and the checks of a piece.
    fn env(&self) -> BTreeMap<String, String> {
        let mut env = self.arm.env.clone();
        if self.cold {
            let all = command::caches(&self.state.place.join("caches")).into_iter();
            env.extend(all.map(|(name, folder)| (name.to_owned(), folder.to_string_lossy().into_owned())));
        }
        let own = self.own.variables(&self.turns, &self.going.id);
        env.extend(own.map(|(name, value)| (name.to_owned(), value)));
        env
    }

    /// Puts the next task where Claude Code works. The error says why it cannot be.
    fn next_piece(&mut self) -> Result<Result<(), String>> {
        let number = self.state.pieces + 1;
        let task = &self.tasks[(number as usize - 1) % self.tasks.len()];
        // What it takes to make the copy is not of the session.
        self.stop_clock();
        let log = self.going.folder.join(format!("piece-{number:04}.setup.txt"));
        let made = Copy::prepare(task, &BTreeMap::new(), &self.env(), self.here.places, &log, self.here.stop);
        let made = match made {
            Ok(Prepared::Ready(copy)) => {
                let to = self.folder_of(number);
                files::remove(&to)?;
                match std::fs::rename(&copy.work, &to) {
                    Ok(()) => {}
                    // Somebody gave another folder for the copies this time.
                    Err(problem) if problem.raw_os_error() == Some(rustix::io::Errno::XDEV.raw_os_error()) => {
                        files::copy(&copy.work, &to, false)?;
                    }
                    Err(problem) => return Err(problem).with_context(|| to.display().to_string()),
                }
                Ok((copy.before.clone(), copy.repositories.clone()))
            }
            Ok(Prepared::Failed(why)) => Err(why),
            Err(problem) => Err(format!("the copy cannot be made: {}", scrub(&format!("{problem:#}")))),
        };
        self.start_clock();
        let (before, repositories) = match made {
            Ok(made) => made,
            Err(why) => return Ok(Err(why)),
        };
        if !self.is_one() {
            self.end_process(false)?;
            self.forget();
        } else if self.claude.process == Some(Processes::Each) {
            // The next one takes the conversation up.
            self.end_process(false)?;
        }
        self.state.pieces = number;
        self.state.current = Some(Current {
            number,
            task: task.id.clone(),
            before,
            repositories,
            from_ms: self.ran_ms(),
            first_request_ms: None,
            spent_ms: 0.0,
            cuts: 0,
            announced: false,
            used: self.state.used(),
            compactions: 0,
            requests: 0,
        });
        self.save()?;
        Ok(Ok(()))
    }

    fn folder_of(&self, number: u32) -> PathBuf {
        self.work().join(format!("piece-{number:04}"))
    }

    fn task(&self, current: &Current) -> Result<&Task> {
        self.tasks.iter().find(|task| task.id == current.task).context("the task of this piece is not there")
    }

    /// Says the facts, before the first piece. It is not one of them, and its time is not of any.
    fn introduce(&mut self) -> Result<Result<Option<Outcome>, Pause>> {
        // The same facts for all the arms of a block, and others in the next one.
        let seed = self.here.loaded.experiment.schedule.seed.wrapping_mul(1_000_003) + u64::from(self.block);
        let (text, key) = recall::plant(INTRODUCTION, self.facts as usize, seed)?;
        self.state.key = Some(key);
        for _ in 0..MOST_FAILURES {
            // Whoever was cut while it read them may not have them.
            self.end_process(false)?;
            self.forget();
            self.start_process()?;
            self.say(&text);
            match self.wait(Instant::now() + ASIDE, false)? {
                Woken::Delivered(end) if end.ok => {
                    self.count();
                    self.state.kept = true;
                    self.state.introduced = true;
                    self.save()?;
                    return Ok(Ok(None));
                }
                Woken::Stop => return Ok(Err(Pause("somebody said stop".to_owned()))),
                Woken::Delivered(end) if is_money(&end) => return Ok(Err(no_money())),
                Woken::Delivered(end) => self.notes.push(format!("the facts were not heard: {}", why(&end))),
                Woken::Gone | Woken::Late | Woken::Cut => {
                    self.notes.push("Claude Code ended while it heard the facts".to_owned());
                }
            }
        }
        Ok(Ok(Some(Outcome::Failed { why: "Claude Code never heard the facts".to_owned() })))
    }

    /// Does the piece that there is, through all its cuts, and checks it.
    fn piece(&mut self) -> Result<Result<Option<Outcome>, Pause>> {
        let mut current = self.state.current.take().context("there is no piece")?;
        let task = self.task(&current)?;
        let limit = Duration::from_secs_f64(task.timeout_s);
        let whole = format!(
            "The next piece of work is in the folder {}, which is a copy of its own. Work only in there: every path in \
             what follows begins there.\n\n{}",
            self.folder_of(current.number).display(),
            task.prompt()?
        );
        let go_on = go_on(&whole);
        let place = self.folder_of(current.number);
        let mut deaths = 0;
        let (outcome, end) = loop {
            let (since, wanted) = (Instant::now(), SystemClock.now());
            let began = self.start_process()?;
            self.hears().again();
            let goes_on = std::mem::replace(&mut current.announced, true);
            if !goes_on {
                let at = SystemClock.now();
                self.going.event(at, Body::PieceStarted { number: current.number, task: current.task.clone() })?;
                if current.number == 1 {
                    self.going.event(at, Body::PromptSent)?;
                }
            }
            // Before it is said: whoever goes on without us has to know it.
            self.state.current = Some(current.clone());
            self.save()?;
            self.say(if goes_on { &go_on } else { &whole });
            let left = limit.saturating_sub(Duration::from_secs_f64(current.spent_ms / 1e3));
            let mut woken = self.wait(since + left, true)?;
            if matches!(woken, Woken::Cut) {
                self.state.cuts += 1;
                self.going.event(SystemClock.now(), Body::Cut { planned: true })?;
                self.end_process(true)?;
                // It can have ended the piece before we stopped it, and we hear of it now. One that is stopped in the
                // middle says that it went wrong, or nothing.
                let end = self.hears().last_end().filter(|end| end.ok).cloned();
                woken = end.map_or(woken, Woken::Delivered);
            }
            self.count();
            {
                let heard = self.hears();
                let asked = heard.asked.map(|at| at.since(wanted).as_secs_f64() * 1e3);
                current.first_request_ms = current.first_request_ms.or(asked);
                current.requests += heard.requests;
                current.compactions += heard.compactions;
            }
            if let Woken::Delivered(end) = &woken {
                // Not until now: the silence that tells us that it has finished is ours.
                let asked = since.elapsed().as_secs_f64() * 1e3 - SystemClock.now().since(end.at).as_secs_f64() * 1e3;
                current.spent_ms += asked.max(0.0);
            } else {
                current.spent_ms += since.elapsed().as_secs_f64() * 1e3;
            }
            let anything = self.hears().anything;
            self.state.current = Some(current.clone());
            let ended = matches!(&woken, Woken::Gone) || matches!(&woken, Woken::Delivered(end) if !end.ok);
            // Only if Claude Code says so. Whoever ends for another reason finds the session the next time.
            if ended && began.is_started && !began.is_new && self.says_that_it_is_gone() {
                self.end_process(false)?;
                self.state.lost += u32::from(self.state.kept);
                self.notes.push("Claude Code did not find its session, and began another one".to_owned());
                self.forget();
                self.save()?;
                continue;
            }
            match woken {
                Woken::Delivered(end) if end.ok => {
                    self.state.kept = true;
                    break (None, Some(end));
                }
                Woken::Delivered(end) if is_money(&end) => return Ok(Err(no_money())),
                Woken::Delivered(end) => break (Some(Outcome::Failed { why: why(&end) }), None),
                Woken::Late => {
                    // Whatever it does now, nobody waits for it.
                    self.end_process(true)?;
                    break (Some(Outcome::TimedOut), None);
                }
                Woken::Stop => {
                    current.cuts += 1;
                    self.state.current = Some(current);
                    self.going.event(SystemClock.now(), Body::Cut { planned: false })?;
                    return Ok(Err(Pause("somebody said stop".to_owned())));
                }
                Woken::Cut => {
                    current.cuts += 1;
                    self.state.current = Some(current.clone());
                    self.remember()?;
                    self.save()?;
                }
                Woken::Gone => {
                    deaths += 1;
                    current.cuts += u32::from(anything);
                    self.end_process(false)?;
                    let how = format!("Claude Code ended by itself: {}", self.last_words());
                    if deaths >= MOST_FAILURES {
                        break (Some(Outcome::Failed { why: how }), None);
                    }
                }
            }
        };
        let delivered = end.is_some();
        let (outcome, checked_ms) = match outcome {
            Some(outcome) => (outcome, 0.0),
            None => self.check(&current, &place)?,
        };
        if matches!(outcome, Outcome::Stopped { .. }) {
            // The checks were stopped, and the work is there: they run again when somebody goes on.
            return Ok(Err(Pause("somebody said stop".to_owned())));
        }
        for (folder, commit) in &current.repositories {
            let name = if folder.as_os_str().is_empty() {
                format!("piece-{:04}.patch", current.number)
            } else {
                format!("piece-{:04}-{}.patch", current.number, crate::verify::plain(&folder.to_string_lossy()))
            };
            if let Err(problem) = git::patch(&place.join(folder), commit, &self.going.folder.join(name), self.here.stop)
            {
                self.notes.push(scrub(&format!("there is no patch of the piece {}: {problem:#}", current.number)));
            }
        }
        // The folder stays, empty: a shell of Claude Code can be in it.
        for entry in std::fs::read_dir(&place)? {
            files::remove(&entry?.path())?;
        }
        self.failures = if matches!(outcome, Outcome::Failed { .. }) { self.failures + 1 } else { 0 };
        let heard = self.hears();
        let piece = Piece {
            number: current.number,
            task: current.task.clone(),
            tvc_ms: outcome.accepted().then_some(current.spent_ms + checked_ms),
            outcome: outcome.clone(),
            from_ms: current.from_ms,
            cuts: current.cuts,
            process: self.state.processes,
            used: self.state.used().since(current.used),
            requests: current.requests,
            compactions: current.compactions,
            context_tokens: heard.context_tokens,
            rss_bytes: heard.rss_bytes.filter(|_| delivered),
            first_request_ms: current.first_request_ms,
        };
        drop(heard);
        jsonl::Writer::open(self.going.folder.join(state::PIECES))?.write(&piece)?;
        self.going
            .event(SystemClock.now(), Body::PieceFinished { number: current.number, outcome: outcome.clone() })?;
        self.state.current = None;
        self.save()?;
        if self.failures >= MOST_FAILURES {
            return Ok(Ok(Some(outcome)));
        }
        Ok(Ok(None))
    }

    /// Runs the checks in a copy, and says how the work is and how long they took.
    fn check(&mut self, current: &Current, place: &Path) -> Result<(Outcome, f64)> {
        let task = self.task(current)?;
        let copy = self.state.place.join("checked");
        files::remove(&copy)?;
        files::copy(place, &copy, false)?;
        let env = self.env();
        let prefix = format!("piece-{:04}-check-", current.number);
        let there = Place {
            work: &copy,
            before: &current.before,
            env: &env,
            said: &self.going.folder,
            prefix: &prefix,
            aside: None,
        };
        let mut lost = Ok(());
        let verdicts = verify(task, &there, None, self.here.stop, |at, moment| {
            let body = match moment {
                Moment::Begins(check) => Body::CheckStarted { check: check.name.clone() },
                Moment::Ends(check, verdict) => Body::CheckFinished {
                    check: check.name.clone(),
                    passed: verdict.passed,
                    exit_code: verdict.how.as_ref().and_then(crate::program::How::code),
                },
            };
            if let Err(problem) = self.going.event(at, body) {
                lost = Err(problem);
            }
        })?;
        lost?;
        files::remove(&copy)?;
        let took = verdicts.iter().map(|verdict| verdict.took_ms).sum();
        Ok((judge(&verdicts, false, self.here.stop), took))
    }

    /// The next process begins another session.
    fn forget(&mut self) {
        (self.state.begun, self.state.kept) = (false, false);
    }

    /// The end of a file that the last process wrote.
    fn tail(&self, what: &str) -> String {
        crate::program::tail_of(&self.going.folder.join(format!("claude-{:02}.{what}", self.state.processes)), 4_000)
    }

    /// The last line that the last process wrote for whoever watches.
    fn last_words(&self) -> String {
        let said = self.tail("stderr.txt");
        let last = said.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("it did not say why").trim();
        scrub(last).chars().take(300).collect()
    }

    /// Whether Claude Code was asked for a session and says that it is not there.
    fn says_that_it_is_gone(&self) -> bool {
        ["stderr.txt", "stream.jsonl"].iter().any(|file| self.tail(file).contains(GONE))
    }

    /// Waits for the end of what was asked, or for something that comes before.
    fn wait(&mut self, until: Instant, cuts: bool) -> Result<Woken> {
        loop {
            if self.here.stop.asked() {
                return Ok(Woken::Stop);
            }
            let end = self.hears().delivered().cloned();
            if let Some(end) = end {
                return Ok(Woken::Delivered(end));
            }
            if self.process.as_ref().is_none_or(|process| process.ends.is_finished()) {
                // Its last words can be an end.
                let last = self.hears().last_end().cloned();
                return Ok(last.map_or(Woken::Gone, Woken::Delivered));
            }
            if self.hears().may_have_delivered() {
                // A cut now would be of something that has ended.
                std::thread::sleep(LOOK);
                continue;
            }
            if cuts && self.cut_is_due() {
                return Ok(Woken::Cut);
            }
            if Instant::now() >= until {
                return Ok(Woken::Late);
            }
            if self.written.elapsed() >= WRITE {
                self.save()?;
            }
            std::thread::sleep(LOOK);
        }
    }

    fn cut_is_due(&self) -> bool {
        let Some(cut) = self.cuts_ms.get(self.state.cuts) else { return false };
        match self.here.cut_when {
            // It is taken away, so that each file is one cut.
            Some(file) => std::fs::remove_file(file).is_ok(),
            None => self.ran_ms() >= *cut,
        }
    }

    fn save(&mut self) -> Result<()> {
        self.written = Instant::now();
        let mut state = self.state.clone();
        state.ran_ms = self.ran_ms();
        state.write(&self.going.folder)
    }

    fn say(&self, text: &str) {
        let content = json!([{ "type": "text", "text": text }]);
        let line = json!({
            "type": "user", "message": { "role": "user", "content": content }, "parent_tool_use_id": null,
            "session_id": self.state.session,
        });
        // If it has gone, whoever waits for it finds out.
        let say = self.process.as_ref().and_then(|process| process.say.as_ref());
        let _ = say.map(|say| say.send(format!("{line}\n").into_bytes()));
    }

    /// The setup of the next process, with what may still be spent.
    fn set_up(&mut self) -> Result<()> {
        if !self.state.begun {
            self.state.session.clear();
        }
        let (work, url) = (self.work(), self.server.as_ref().map(cc_sim::Server::url));
        let plugins: Vec<_> = self.plugins.iter().map(|one| self.state.place.join(PLUGINS).join(&one.name)).collect();
        let own = Own {
            work: &work,
            next_to_it: &self.state.place,
            cold: self.cold,
            provider: url.as_deref(),
            budget_usd: self.left().map(|left| left.max(0.0001)),
            goes_on: true,
            servers: None,
            plugins: &plugins,
        };
        let mut setup = Setup::new(self.claude, self.arm, &own)?;
        if self.state.session.is_empty() {
            self.state.session = setup.session.clone().context("a session without a name")?;
        } else {
            setup.session = Some(self.state.session.clone());
        }
        self.setup = Some(setup);
        Ok(())
    }

    /// Starts Claude Code if it does not run: with the session that there is, or with a new one.
    fn start_process(&mut self) -> Result<Began> {
        if self.process.as_ref().is_some_and(|process| !process.ends.is_finished()) {
            return Ok(Began { is_new: false, is_started: false });
        }
        self.end_process(false)?;
        let is_new = !self.state.begun;
        self.set_up()?;
        self.state.processes += 1;
        let number = self.state.processes;
        // Before it is there. What it does before we hear of it, or are ended, is in that session.
        self.state.begun = true;
        self.save()?;
        let mut words = self.words(is_new)?;
        words.extend(["--input-format", "stream-json"].map(OsString::from));
        let (say, input) = Input::fed();
        let mut what = self.launch(words, input, &format!("claude-{number:02}"));
        *self.hears() = Heard::default();
        let hooks = self.state.place.join(format!("{number:02}.{HOOKS}"));
        let (recorder, survivors) = self.recorder(EVENTS, true)?;
        let leave = Arc::new(Notify::new());
        let told = leave.clone();
        what.variables.push((cc_profiler::setup::EVENTS.into(), Some(hooks.clone().into())));
        let ends = self.runtime.spawn(launch(what, recorder.clone(), async move { told.notified().await }));
        let base = self.state.said.clone();
        self.process = Some(Process { say: Some(say), leave, ends, survivors, recorder, hooks, base });
        Ok(Began { is_new, is_started: true })
    }

    fn words(&self, first: bool) -> Result<Vec<OsString>> {
        Ok(self.setup.as_ref().context("there is no setup")?.turn(first, None))
    }

    fn launch(&self, words: Vec<OsString>, input: Input, name: &str) -> Launch {
        let setup = self.setup.as_ref();
        let mut what = Launch::new(setup.map(|setup| setup.program.clone()).unwrap_or_default(), words);
        what.input = input;
        what.stream = true;
        what.stdout = Output::File(self.going.folder.join(format!("{name}.stream.jsonl")));
        what.stderr = Output::File(self.going.folder.join(format!("{name}.stderr.txt")));
        what.folder = Some(self.work());
        what.variables = setup.map(|setup| setup.variables.clone()).unwrap_or_default();
        what.key = Some(self.here.lab.private().join("seal.key"));
        what.variables.push((cc_profiler::setup::KEY.into(), None));
        let own = self.own.variables(&self.turns, &self.going.id);
        what.variables.extend(own.map(|(name, value)| (name.into(), Some(value.into()))));
        what.own_group = true;
        what
    }

    /// Writes the events of a process in a file of the run. With `listens`, whoever waits hears them.
    fn recorder(&self, events: &str, listens: bool) -> Result<(Arc<Recorder>, Arc<Survivors>)> {
        let survivors = Arc::new(Survivors::new(self.here.lab));
        let (heard, follow) = (self.heard.clone(), survivors.clone());
        let recorder = Recorder::open(self.going.folder.join(events), Some(self.going.id.clone()), cc_host::host_id())?
            .listen(move |event| {
                follow.hear(event);
                if listens {
                    heard.lock().unwrap_or_else(PoisonError::into_inner).hear(event);
                }
            });
        Ok((Arc::new(recorder), survivors))
    }

    /// Ends the process that there is. Cut: in the middle of whatever it does. If not, it leaves when it has nothing more
    /// to read, and is told to if it does not.
    fn end_process(&mut self, cut: bool) -> Result<()> {
        let Some(mut process) = self.process.take() else { return Ok(()) };
        drop(process.say.take());
        let until = Instant::now() + LEAVE;
        while !cut && !self.here.stop.asked() && !process.ends.is_finished() && Instant::now() < until {
            std::thread::sleep(LOOK);
        }
        if !process.ends.is_finished() {
            process.survivors.look();
        }
        process.leave.notify_one();
        let finished = self.runtime.block_on(&mut process.ends);
        let left = process.survivors.end();
        // Whoever is stopped can still say what it had spent.
        self.count_from(&process.base);
        let cpu_ms = self.hears().cpu_ms.take();
        if let Some(cpu_ms) = cpu_ms {
            self.state.cpu_ms += cpu_ms;
            self.state.cpu_of += 1;
        }
        // Anybody could write there, and only what a hook sees is taken.
        let hooks = jsonl::read_all::<Event>(&process.hooks).map(|(all, _)| all).unwrap_or_default();
        process.recorder.record_all(hooks.into_iter().filter(|event| event.source == Source::Hook))?;
        files::remove(&process.hooks)?;
        if left > 0 {
            let text = format!("{left} programs that Claude Code had started were still there, and we ended them");
            self.going.event(SystemClock.now(), Body::Note { text })?;
        }
        finished.context("whoever looked at Claude Code has gone")??;
        Ok(())
    }

    /// Asks for the facts in a copy of the session, so that the session itself never hears the question. The time does not
    /// run meanwhile.
    fn remember(&mut self) -> Result<()> {
        let Some(key) = self.state.key.clone().filter(|_| self.is_one() && self.state.introduced && self.state.kept)
        else {
            return Ok(());
        };
        if self.here.stop.asked() {
            return Ok(());
        }
        let at_ms = self.ran_ms();
        let runs = self.clock.is_some();
        self.stop_clock();
        self.set_up()?;
        let mut words = self.words(false)?;
        words.push("--fork-session".into());
        let number = state::recalls(&self.going.folder).len() + 1;
        let name = format!("recall-{number:02}");
        let mut what = self.launch(words, Input::Bytes(key.question().into_bytes()), &name);
        what.limit = Some(ASIDE);
        // What a hook would say of this is not of the session.
        let hooks = self.state.place.join(format!("{name}.{HOOKS}"));
        what.variables.push((cc_profiler::setup::EVENTS.into(), Some(hooks.clone().into())));
        let (recorder, survivors) = self.recorder("recall.jsonl", false)?;
        let stop = self.here.stop.clone();
        let asked = async move {
            while !stop.asked() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let finished = self.runtime.block_on(launch(what, recorder, asked));
        survivors.end();
        files::remove(&hooks)?;
        let finished = finished?;
        let stream = self.going.folder.join(format!("{name}.stream.jsonl"));
        let good = finished.stream.as_ref().and_then(|seen| seen.turns.last()).is_some_and(|turn| turn.ok);
        let score = good.then(|| recall::score(&key, &answer(&stream)).ok()).flatten();
        // The copy says what the whole conversation has cost, with what was before it.
        let events = jsonl::read_all::<serde_json::Value>(&stream).map(|(all, _)| all).unwrap_or_default();
        let said = events.iter().rev().find_map(|line| line["total_cost_usd"].as_f64()).unwrap_or(0.0);
        let before = self.state.said.get(&self.state.session).map_or(0.0, |used| used.cost_usd);
        self.state.aside_usd += if said >= before { said - before } else { said };
        if !self.here.stop.asked() {
            let pieces = state::pieces(&self.going.folder).len() as u32;
            let recalled = Recalled { at_ms, pieces, right: score.map(|score| score.right.estimate) };
            jsonl::Writer::open(self.going.folder.join(state::RECALLS))?.write(&recalled)?;
        }
        if runs {
            self.start_clock();
        }
        Ok(())
    }

    /// The record of the whole session.
    fn finish(mut self, now: &lab_core::environment::Environment, outcome: Option<Outcome>) -> Result<(Going, Found)> {
        self.road.look(&self.runtime);
        for text in std::mem::take(&mut self.notes) {
            self.going.event(SystemClock.now(), Body::Note { text })?;
        }
        if let Some(server) = self.server.take() {
            let report = self.runtime.block_on(server.stop());
            jsonl::replace(&self.going.folder.join("sim-report.json"), &serde_json::to_vec_pretty(&report)?)?;
        }
        let pieces = state::pieces(&self.going.folder);
        let recalls = state::recalls(&self.going.folder);
        let outcome = outcome.unwrap_or_else(|| drift::outcome(&pieces));
        self.going.event(SystemClock.now(), Body::RunFinished { outcome: outcome.clone() })?;

        let (all, broken) = jsonl::read_all::<Event>(&self.going.folder.join(EVENTS))?;
        let started = all.first().map_or_else(|| SystemClock.now(), |event| event.at);
        let mut found = Found::new(outcome, started, self.state.environment.clone());
        // Of the whole session. What a task has, such as the time until its checks passed, is in its pieces.
        const OF_A_TASK: [&str; 7] = [
            "tvc_ms",
            "tps_task",
            "first_delivery_ms",
            "validation_ms",
            "cost_usd",
            "consolidation_ms",
            "parent_wait_ms",
        ];
        found.metrics = Trace::of(&all).metrics;
        found.metrics.extend(self.unknown_turns.take());
        OF_A_TASK.iter().for_each(|name| drop(found.metrics.remove(*name)));
        let used = self.state.used();
        found.usage = Observed::Known(used.usage);
        found.cost_usd = Observed::Known(used.cost_usd + self.state.aside_usd);
        for (name, tokens) in [
            ("input_tokens", used.usage.input),
            ("output_tokens", used.usage.output),
            ("cache_read_tokens", used.usage.cache_read),
            ("cache_write_tokens", used.usage.cache_write),
        ] {
            found.metric(name, tokens as f64);
        }
        found.metrics.insert(
            "cache_share".to_owned(),
            Observed::from_option(used.usage.cache_share(), "nobody counted the tokens"),
        );
        found.metrics.extend(drift::metrics(&pieces, &recalls, self.state.ran_ms));
        found.metrics.extend(self.road.metrics());
        found.metric("ran_ms", self.state.ran_ms);
        found.metric("cuts", self.state.cuts as f64);
        found.metric("lab_stops", f64::from(self.state.stops));
        found.metric("processes", f64::from(self.state.processes));
        let everybody = self.state.cpu_of == self.state.processes;
        let cpu_ms = Observed::from_option(
            everybody.then_some(self.state.cpu_ms),
            "a process of Claude Code ended without anybody seeing how much processor it had used",
        );
        // What is shared out by kind of program would lack that process too.
        if !cpu_ms.is_known() {
            for name in ["itself_cpu_ms", "compilers_cpu_ms", "mcp_cpu_ms", "others_cpu_ms", "page_faults"] {
                found.metrics.insert(name.to_owned(), cpu_ms.clone());
            }
        }
        found.metrics.insert("claude_cpu_ms".to_owned(), cpu_ms);
        found.metric("sessions_lost", f64::from(self.state.lost));
        found.problems = problems(&all, None, self.claude, &self.state.environment);
        if self.claude.plugins.is_some() {
            found.problems.extend(plugins::wrong(self.plugins, &all));
        }
        for one in self.state.environment.differences(now, &[]) {
            found.problems.push(format!("{} was {} at the beginning and {} at the end", one.what, one.one, one.other));
        }
        if broken > 0 {
            found.problems.push(format!("{broken} events cannot be read"));
        }
        if self.is_one() && self.state.lost > 0 {
            found.problems.push(format!("the conversation was lost {} times, so it is not one", self.state.lost));
        }
        files::remove(&self.state.place)?;
        Ok((self.going, found))
    }
}

/// What came of starting a process.
struct Began {
    /// Whether its session is a new one.
    is_new: bool,
    /// Whether it has begun now, and was not there already.
    is_started: bool,
}

fn is_money(end: &End) -> bool {
    !end.ok && end.reason.as_deref().is_some_and(|reason| reason.contains("budget"))
}

fn no_money() -> Pause {
    Pause("it reached the limit of what may be spent".to_owned())
}

fn why(end: &End) -> String {
    format!("Claude Code ended a turn with `{}`", end.reason.as_deref().unwrap_or("an error"))
}
