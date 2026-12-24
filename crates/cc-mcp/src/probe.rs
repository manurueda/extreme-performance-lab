//! How long it takes until a session can use a server, started from nothing and through the proxy, and how long its work
//! takes then: in a session that begins for it, or in one that is there.

use crate::cases::{Case, Cases};
use crate::client::{Client, Options, Problem, ms};
use crate::config::{Server, Transport};
use crate::load::many;
use crate::process::{Incoming, LARGEST, Process, Start};
use crate::protocol::Tool;
use anyhow::{Context, Result, bail};
use lab_core::measure::{Measure, Unit};
use std::path::PathBuf;
use std::time::Instant;

/// How to reach the server.
#[derive(Debug, Clone)]
pub enum Way {
    /// As it is written down.
    Alone,
    /// Through our shim, whose program and arguments these are.
    Proxy(PathBuf, Vec<String>),
}

/// Starts a server so many times, asks for its tools, and ends it. The age is found out before, so that it is not in the
/// time.
pub async fn start(server: &Server, way: &Way, repeats: usize, options: &Options) -> Result<Measure, Problem> {
    let mut server = server.clone();
    let via = match way {
        Way::Alone => "alone",
        Way::Proxy(program, args) => {
            let Transport::Stdio { env, folder, .. } = &server.transport else {
                return Err(Problem::Invalid("only servers that are programs can be shared".to_owned()));
            };
            server.transport = Transport::Stdio {
                command: program.to_string_lossy().into_owned(),
                args: args.clone(),
                env: env.clone(),
                folder: folder.clone(),
            };
            "proxy"
        }
    };
    let first = Client::connect(&server, options).await?;
    let options = Options { era: Some(first.hello.era), ..options.clone() };
    let mut measure = Measure::new("mcp.start")
        .label("server", &server.name)
        .label("transport", server.transport.kind())
        .label("era", first.hello.era.name())
        .label("version", &first.hello.version)
        .label("via", via);
    first.close().await;
    for _ in 0..repeats {
        let started = Instant::now();
        let client = match Client::connect(&server, &options).await {
            Ok(client) => client,
            Err(problem) => {
                measure.failed(problem.kind());
                continue;
            }
        };
        let listing = Instant::now();
        match client.tools().await {
            Ok(tools) => {
                measure.sample("ready_ms", Unit::Ms, client.hello.ready_ms);
                measure.sample("list_ms", Unit::Ms, ms(listing));
                measure.sample("start_ms", Unit::Ms, ms(started));
                measure.sample("tools", Unit::Count, tools.tools.len() as f64);
            }
            Err(problem) => measure.failed(problem.kind()),
        }
        client.close().await;
    }
    Ok(measure)
}

/// How to do the work of [`rounds`].
#[derive(Debug, Clone)]
pub struct Rounds {
    /// All in one session, that is there before. If not, each round begins its own.
    pub kept: bool,
    /// How many rounds at once.
    pub at_once: usize,
    /// How many rounds in all.
    pub repeats: u64,
}

/// What one round took.
struct Round {
    round_ms: f64,
    ready_ms: Option<f64>,
    calls_ms: Vec<f64>,
}

/// Asks a server all the cases, one after another, and does that so many times. In a session of its own, each round has the
/// start of the server and its list of tools in it, and not its end. The age is found out before.
pub async fn rounds(server: &Server, cases: &Cases, how: &Rounds, options: &Options) -> Result<Measure> {
    if cases.cases.is_empty() {
        bail!("there is nothing to ask: write some tools with their arguments in a file for `--cases`");
    }
    let first = Client::connect(server, options).await?;
    let options = Options { era: Some(first.hello.era), ..options.clone() };
    let mut measure = Measure::new("mcp.session")
        .label("server", &server.name)
        .label("transport", server.transport.kind())
        .label("era", first.hello.era.name())
        .label("session", if how.kept { "kept" } else { "new" })
        .label("at_once", how.at_once.to_string());
    let tools = first.tools().await?.tools;
    let plan = |tools: &[Tool]| -> Result<Vec<(Tool, Case)>, Problem> {
        let find = |case: &Case| tools.iter().find(|tool| tool.name == case.tool).cloned();
        let missing = |case: &Case| Problem::Invalid(format!("there is no tool {}", case.tool));
        cases.cases.iter().map(|case| Ok((find(case).ok_or_else(|| missing(case))?, case.clone()))).collect()
    };
    let work = plan(&tools)?;
    let kept = async || {
        let began = Instant::now();
        let calls_ms = ask(&first, &work, &options).await?;
        Ok::<_, &'static str>(Round { round_ms: ms(began), ready_ms: None, calls_ms })
    };
    let fresh = async || {
        let began = Instant::now();
        let client = Client::connect(server, &options).await.map_err(|problem| problem.kind())?;
        let ready_ms = Some(client.hello.ready_ms);
        let calls = async {
            let tools = client.tools().await.map_err(|problem| problem.kind())?.tools;
            ask(&client, &plan(&tools).map_err(|problem| problem.kind())?, &options).await
        };
        let calls = calls.await;
        let round_ms = ms(began);
        client.close().await;
        Ok::<_, &'static str>(Round { round_ms, ready_ms, calls_ms: calls? })
    };
    let one = || async {
        let done: Result<Round, &'static str> = if how.kept { kept().await } else { fresh().await };
        // With a session of its own the next one can go well.
        let lost = how.kept && matches!(done, Err("lost" | "not reached"));
        (done, lost)
    };
    if how.kept {
        // Whatever is only done the first time is done now, and a proxy starts all the processes that it needs.
        many(how.at_once as u64 * 5, how.at_once, one).await;
    }
    let began = Instant::now();
    let all = many(how.repeats, how.at_once, one).await;
    let took = began.elapsed().as_secs_f64();
    let mut good = 0u32;
    for done in all {
        match done {
            Ok(round) => {
                good += 1;
                measure.sample("round_ms", Unit::Ms, round.round_ms);
                round.ready_ms.into_iter().for_each(|time| measure.sample("ready_ms", Unit::Ms, time));
                round.calls_ms.into_iter().for_each(|time| measure.sample("call_ms", Unit::Ms, time));
            }
            Err(kind) => measure.failed(kind),
        }
    }
    measure.sample("rounds_per_s", Unit::PerSecond, f64::from(good) / took.max(1e-9));
    first.close().await;
    Ok(measure)
}

/// How long each call took, if all of them went well.
async fn ask(client: &Client, work: &[(Tool, Case)], options: &Options) -> Result<Vec<f64>, &'static str> {
    let mut times = Vec::new();
    for (tool, case) in work {
        let began = Instant::now();
        let answer = client.call(tool, &case.arguments, options.request).await.map_err(|problem| problem.kind())?;
        times.push(ms(began));
        if answer.is_error {
            return Err("tool error");
        }
    }
    Ok(times)
}

/// Starts a program that prints its address in its first line, and gives the server that is there. It ends with the process.
pub async fn over_http(server: &Server, options: &Options) -> Result<(Process, Server)> {
    let Transport::Stdio { command, args, env, folder } = &server.transport else {
        bail!("{} is no program that could print its address", server.name);
    };
    let start = Start {
        command: command.clone(),
        args: args.clone(),
        env: env.clone(),
        only_these: false,
        folder: folder.clone(),
        largest: LARGEST,
    };
    let (process, mut lines) = Process::start(&start).with_context(|| format!("{} cannot be started", server.name))?;
    let line =
        tokio::time::timeout(options.start, lines.recv()).await.context("it has not said its address in time")?;
    let url = match line {
        Some(Incoming::Line(line)) => String::from_utf8_lossy(&line).trim().to_owned(),
        _ => bail!("it ended without saying its address: {}", process.last_words()),
    };
    if !url.starts_with("http://") {
        bail!("its first line is no address of HTTP");
    }
    let transport = Transport::Http { url, headers: std::collections::BTreeMap::new(), helper: false };
    Ok((process, Server { transport, ..server.clone() }))
}
