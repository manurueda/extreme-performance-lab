//! Whether a server stops when it is told to, goes on when nobody waits any more, and does the same when it is asked twice.
//!
//! Each question has a session of its own, so that what a server still does for one is not in the next. A tool that writes
//! and does not say that it can be repeated is called once in all, and that call is the one that is cancelled.

use crate::cases::Case;
use crate::client::{Client, Ongoing, Options, Problem, ms};
use crate::compare;
use crate::config::Server;
use crate::process::Process;
use crate::protocol::{Era, Tool};
use crate::rpc::{Message, Raw, field};
use crate::{probe, spent};
use anyhow::{Context, Result};
use lab_core::measure::{Measure, Unit};
use serde_json::Map;
use std::pin::pin;
use std::time::{Duration, Instant};

/// How to ask.
#[derive(Debug, Clone)]
pub struct Settings {
    /// After how long a call is cut. If a whole one is known to be short, in the middle of it.
    pub after: Duration,
    /// How long we listen, once a whole call would have ended, for an answer that should not come.
    pub listen: Duration,
    /// The server is a program that prints an address, and we speak with it there.
    pub over_http: bool,
    /// How to speak with it.
    pub options: Options,
}

/// The numbers for whoever watches, in the order in which they are read.
pub const SHOWN: [&str; 9] = [
    "same_answers",
    "cut_after_ms",
    "next_ms",
    "next_call_ms",
    "late_answers",
    "late_ms",
    "listened_ms",
    "cpu_after_ms",
    "alive",
];

/// A server that is asked.
pub struct Probe {
    server: Server,
    transport: String,
    era: Era,
    settings: Settings,
}

/// A session with it.
struct There {
    client: Client,
    /// The program, if it is not the client who has it.
    process: Option<Process>,
}

impl There {
    async fn open(server: &Server, settings: &Settings) -> Result<Self> {
        let (process, there) = if settings.over_http {
            let (process, there) = probe::over_http(server, &settings.options).await?;
            (Some(process), Some(there))
        } else {
            (None, None)
        };
        let client = Client::connect(there.as_ref().unwrap_or(server), &settings.options).await?;
        Ok(Self { client, process })
    }

    /// The time of a processor that it has used, if it is a program that we have started.
    async fn spent_ms(&self) -> Option<f64> {
        spent::group_ms(self.client.process().or_else(|| self.process.as_ref()?.number())?).await
    }

    async fn close(self) {
        self.client.close().await;
        if let Some(process) = self.process {
            process.stop().await;
        }
    }
}

/// The shortest and the longest of the whole calls that we have seen, in milliseconds.
type Whole = (f64, f64);

impl Probe {
    /// Starts it once, to know its age and its tools.
    pub async fn new(server: &Server, mut settings: Settings) -> Result<(Self, Vec<Tool>)> {
        let there = There::open(server, &settings).await.with_context(|| format!("the server {}", server.name))?;
        let era = there.client.hello.era;
        let tools = there.client.tools().await;
        there.close().await;
        settings.options.era = Some(era);
        let transport = if settings.over_http { "http" } else { server.transport.kind() }.to_owned();
        Ok((Self { server: server.clone(), transport, era, settings }, tools?.tools))
    }

    /// Everything about one use of a tool: twice the same, a cancellation, and somebody who gives up.
    pub async fn case(&self, number: usize, tool: &Tool, case: &Case) -> Vec<Measure> {
        let new = |probe: &str| {
            Measure::new(probe)
                .label("server", &self.server.name)
                .label("transport", &self.transport)
                .label("era", self.era.name())
                .label("tool", &tool.name)
                .label("case", number.to_string())
        };
        let (mut twice, mut cancel, mut limit) = (new("mcp.twice"), new("mcp.cancel"), new("mcp.limit"));
        if tool.repeatable() {
            let whole = self.twice(&mut twice, tool, case).await;
            self.cut(&mut cancel, tool, case, whole, true).await;
            self.cut(&mut limit, tool, case, whole, false).await;
        } else {
            self.cut(&mut cancel, tool, case, None, true).await;
            let why =
                "unknown: it writes and does not say that it can be repeated, so it was called once, to cancel it";
            twice.notes.push(why.to_owned());
            limit.notes.push(why.to_owned());
        }
        vec![twice, cancel, limit]
    }

    /// A session of its own. If there is none, the measure says it.
    async fn open(&self, measure: &mut Measure) -> Option<There> {
        match There::open(&self.server, &self.settings).await {
            Ok(there) => Some(there),
            Err(problem) => {
                measure.failed(problem.downcast_ref::<Problem>().map_or("not reached", Problem::kind));
                measure.notes.push(format!("it does not start again: {problem:#}"));
                None
            }
        }
    }

    /// The same call twice, and whether both answers are the same.
    async fn twice(&self, measure: &mut Measure, tool: &Tool, case: &Case) -> Option<Whole> {
        let there = self.open(measure).await?;
        let mut answers = Vec::new();
        let mut whole: Option<Whole> = None;
        let mut refused = 0;
        for _ in 0..2 {
            let began = Instant::now();
            let outcome = there.client.call(tool, &case.arguments, self.settings.options.request).await;
            let took = ms(began);
            let outcome = outcome.map_err(|problem| match problem {
                // Over HTTP it can say the same with a status.
                Problem::Http { failure: Some(failure), .. } => Problem::Refused(failure),
                other => other,
            });
            refused += u32::from(match &outcome {
                Ok(outcome) => outcome.is_error,
                Err(problem) => matches!(problem, Problem::Refused(_)),
            });
            let kind = outcome.as_ref().err().map(Problem::kind);
            let Ok(answer) = compare::answer(outcome) else {
                measure.failed(kind.unwrap_or("invalid answer"));
                break;
            };
            measure.sample("call_ms", Unit::Ms, took);
            whole = Some(whole.map_or((took, took), |(least, most)| (least.min(took), most.max(took))));
            answers.push(answer);
        }
        there.close().await;
        let [first, second] = &answers[..] else {
            measure.notes.push("unknown: there are no two answers to compare".to_owned());
            return whole;
        };
        if refused == 2 {
            measure.notes.push("unknown: it failed both times, and that says nothing of what it does".to_owned());
            return whole;
        }
        let why = match (case.normal(first), case.normal(second)) {
            (Ok(first), Ok(second)) => compare::different(&first, &second, String::new()),
            (Err(problem), _) | (_, Err(problem)) => {
                measure.failed("a change that cannot be made");
                measure.notes.push(format!("{problem:#}"));
                return whole;
            }
        };
        measure.sample("same_answers", Unit::Count, f64::from(u8::from(why.is_none())));
        if let Some(why) = why {
            let promised = tool.annotations.as_ref().is_some_and(|hints| hints.idempotent_hint == Some(true));
            let means = if promised {
                measure.failed("another answer");
                "it says that it can be repeated. If that is different each time and does not matter, say so with `change`"
            } else {
                "it only says that it reads, and a clock does that too"
            };
            measure.notes.push(format!("the second answer is another one, {why}: {means}"));
        }
        whole
    }

    /// A call that is cut in the middle. With `tell` the server hears that it is cancelled. Without it, nobody waits any
    /// more and nobody says so, as a client that gives up at its limit.
    async fn cut(&self, measure: &mut Measure, tool: &Tool, case: &Case, whole: Option<Whole>, tell: bool) {
        let Some(there) = self.open(measure).await else { return };
        if let Err(problem) = self.cut_there(measure, &there, tool, case, whole, tell).await {
            measure.failed(problem.kind());
        }
        there.close().await;
    }

    async fn cut_there(
        &self,
        measure: &mut Measure,
        there: &There,
        tool: &Tool,
        case: &Case,
        whole: Option<Whole>,
        tell: bool,
    ) -> Result<(), Problem> {
        let (client, limit) = (&there.client, self.settings.options.request);
        let from_ms = |ms: f64| Duration::from_secs_f64(ms / 1000.0);
        let after = whole.map_or(self.settings.after, |(least, _)| self.settings.after.min(from_ms(least / 2.0)));
        let mut call = client.begin(tool, &case.arguments)?;
        let began = Instant::now();
        if let Ok(ended) = tokio::time::timeout(after, call.ended()).await {
            ended?;
            let (took, what) = (Unit::Ms.say(ms(began)), if tell { "cancelled it" } else { "gave up" });
            measure
                .notes
                .push(format!("unknown: the call ended after {took}, before we {what}, and that proves nothing"));
            return Ok(());
        }
        measure.sample("cut_after_ms", Unit::Ms, ms(began));
        let mut cut = Cut { call, at: Instant::now(), late_ms: None };
        if tell {
            cut.call.cancel().await;
        }
        // From here on nothing can be heard if to cancel was to close the connection.
        let hears = cut.call.can_answer();

        let mut lost = false;
        let mut failed = |measure: &mut Measure, problem: &Problem| {
            // Whether it is only the connection, or the server is not there any more, is asked at the end.
            if is_gone(problem) { lost = true } else { measure.failed(problem.kind()) }
        };
        let list = client.request("tools/list", Map::new(), limit);
        match cut.beside(list).await {
            Ok(answer) if field::<Vec<Raw>>(Some(&answer), "tools").is_some() => {
                measure.sample("next_ms", Unit::Ms, ms(cut.at));
            }
            Ok(_) => measure.failed("the answer of another call"),
            Err(problem) => failed(measure, &problem),
        }
        if !tell {
            let again = Instant::now();
            match cut.beside(client.call(tool, &case.arguments, limit)).await {
                Ok(_) => measure.sample("next_call_ms", Unit::Ms, ms(again)),
                Err(problem) => failed(measure, &problem),
            }
        }

        let rest = whole.map_or(Duration::ZERO, |(_, most)| from_ms(most).saturating_sub(after));
        let (watched, spent) = (Instant::now(), if tell { there.spent_ms().await } else { None });
        let until = tokio::time::Instant::from_std(cut.at + rest + self.settings.listen);
        cut.listen(until).await;
        let listened = ms(cut.at);
        let spent = match spent {
            Some(before) => there.spent_ms().await.map(|now| ((now - before).max(0.0), ms(watched))),
            None => None,
        };

        // One that ends when it is cancelled may still have answered the first question.
        match client.request("tools/list", Map::new(), limit).await {
            Err(problem) if is_gone(&problem) => {
                measure.sample("alive", Unit::Count, 0.0);
                measure.failed("died");
                measure.notes.push(format!("the server is not there any more: {problem}"));
                return Ok(());
            }
            Err(Problem::TimedOut(_)) => {
                measure.notes.push("it does not answer, so nobody knows whether it is alive".to_owned());
            }
            _ => {
                measure.sample("alive", Unit::Count, 1.0);
                if lost {
                    measure.failed("lost");
                }
            }
        }
        if hears {
            measure.sample("late_answers", Unit::Count, f64::from(u8::from(cut.late_ms.is_some())));
        }
        if let Some(late) = cut.late_ms {
            measure.sample("late_ms", Unit::Ms, late);
            if tell {
                let what = "it answered all the same, and the protocol says that it should not. An answer that comes at \
                            once can have crossed with the cancellation";
                measure.notes.push(what.to_owned());
            }
            return Ok(());
        }
        if hears {
            measure.sample("listened_ms", Unit::Ms, listened);
            if whole.is_none() {
                let what = "nobody knows how long a whole call takes, so an answer can still come later";
                measure.notes.push(what.to_owned());
            }
        } else {
            let what = "over HTTP the new age cancels by closing the connection, so nobody can hear whether it answers";
            measure.notes.push(what.to_owned());
        }
        if tell {
            let what = match spent {
                Some((spent, watched)) => {
                    measure.sample("cpu_after_ms", Unit::Ms, spent);
                    let (spent, watched) = (Unit::Ms.say(spent), Unit::Ms.say(watched));
                    format!(
                        "after that it used {spent} of a processor in {watched}. Whether it goes on with work that only \
                         waits, nobody can see from outside"
                    )
                }
                None => "whether it goes on with the work by itself, nobody can see from outside".to_owned(),
            };
            measure.notes.push(what);
        }
        Ok(())
    }
}

/// Whether there was nobody to answer.
fn is_gone(problem: &Problem) -> bool {
    matches!(problem, Problem::Lost(_) | Problem::NotReached(_))
}

/// A call after it was cut. Whatever else is done, somebody listens to it.
struct Cut<'a> {
    call: Ongoing<'a>,
    at: Instant,
    /// How long after that an answer came.
    late_ms: Option<f64>,
}

impl Cut<'_> {
    fn over(&mut self, ended: &Result<Message, Problem>) {
        // To say that it failed is an answer too. A connection that ends is none.
        if matches!(ended, Ok(_) | Err(Problem::Http { failure: Some(_), .. })) {
            self.late_ms = Some(ms(self.at));
        }
    }

    /// Does something, and listens meanwhile.
    async fn beside<T>(&mut self, what: impl Future<Output = T>) -> T {
        let mut what = pin!(what);
        loop {
            tokio::select! {
                biased;
                ended = self.call.ended(), if self.call.can_answer() => self.over(&ended),
                done = &mut what => return done,
            }
        }
    }

    /// Listens until then, or until an answer comes.
    async fn listen(&mut self, until: tokio::time::Instant) {
        while self.late_ms.is_none() {
            tokio::select! {
                biased;
                ended = self.call.ended(), if self.call.can_answer() => self.over(&ended),
                () = tokio::time::sleep_until(until) => return,
            }
        }
    }
}
