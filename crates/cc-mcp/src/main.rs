//! `cc-mcp`: what MCP servers cost, whether they can be trusted, and how to share them.

use anyhow::{Context, Result, bail};
use cc_mcp::audit::{Level, Verdict, audit};
use cc_mcp::cases::{Case, Cases};
use cc_mcp::catalog::Entry;
use cc_mcp::client::{Client, Options};
use cc_mcp::compare::{self, compare};
use cc_mcp::concurrency::Loads;
use cc_mcp::config::{Found, Places, Server, read_here};
use cc_mcp::load::{self, percentile};
use cc_mcp::needs::Needs;
use cc_mcp::obeys::{self, Probe as Obeys};
use cc_mcp::probe::{self, Way};
use cc_mcp::protocol::{Era, Tool};
use cc_mcp::proxy::{self, daemon, shim};
use cc_mcp::server::Eras;
use cc_mcp::testserver::{self, Behaviour};
use cc_mcp::usage::Usage;
use clap::{Args, Parser, Subcommand};
use lab_core::Observed;
use lab_core::lab::Lab;
use lab_core::measure::{Measure, Unit};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

/// Measures, audits, compares and shares MCP servers, and is one.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// The folder of the lab.
    #[arg(long, global = true, value_name = "FOLDER", env = "CC_LAB_HOME")]
    lab: Option<PathBuf>,
    /// The answer as JSON.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    what: What,
}

#[derive(Subcommand)]
enum What {
    /// Which servers there are and what each one has. It starts none without `--start`.
    Catalog {
        #[command(flatten)]
        which: Which,
        #[command(flatten)]
        allowed: Allowed,
    },
    /// What is wrong with each server and what we would do. It ends with 1 if something is serious.
    Audit {
        #[command(flatten)]
        which: Which,
        #[command(flatten)]
        allowed: Allowed,
        /// Events of the lab (`events.jsonl`), to know how often each tool was used.
        #[arg(long, value_name = "FILE")]
        usage: Vec<PathBuf>,
        /// What `cc-mcp load` printed, to know how each server does with several calls at once.
        #[arg(long, value_name = "FILE")]
        load: Vec<PathBuf>,
    },
    /// Uses the tools of a server, several at once, and prints a measure for each.
    Load {
        /// The server. To name it allows starting it.
        server: String,
        #[command(flatten)]
        which: Which,
        /// Tools that can be used although they do not say that they only read, with their arguments.
        #[arg(long, value_name = "FILE")]
        cases: Option<PathBuf>,
        /// Only the tools of that file.
        #[arg(long, requires = "cases")]
        only_cases: bool,
        /// How many at once.
        #[arg(long, value_delimiter = ',', default_value = "1,2,4,8")]
        at_once: Vec<usize>,
        /// How many times for each tool and each of those.
        #[arg(long, default_value_t = 100)]
        calls: u64,
    },
    /// Whether one server can take the place of another. It ends with 1 if not, or if that is not proven.
    Compare {
        /// The one that there is.
        a: String,
        /// The one that would take its place.
        b: String,
        #[command(flatten)]
        which: Which,
        /// What to ask both.
        #[arg(long, value_name = "FILE")]
        cases: Option<PathBuf>,
    },
    /// Servers that stay alive and are shared between sessions.
    Proxy {
        #[command(subcommand)]
        what: Proxy,
    },
    /// What Claude Code starts in place of a server, to use the one of the proxy.
    Shim {
        /// The server, as it is called in the settings of the proxy.
        server: String,
        /// Which servers can be shared. Without it, `mcp.toml` in the lab.
        #[arg(long, value_name = "FILE")]
        settings: Option<PathBuf>,
        /// Only uses a daemon that is there, and starts none.
        #[arg(long)]
        no_start: bool,
    },
    /// Is a server itself: where a text or a name is in the code of a folder.
    Serve {
        /// The code.
        #[arg(long, value_name = "FOLDER", default_value = ".")]
        root: PathBuf,
    },
    /// Measures something and prints it.
    Probe {
        #[command(subcommand)]
        what: Probe,
    },
    /// Is the archive of fixtures/EP-06 written again in Rust, to measure one server in two languages.
    ArchiveServer {
        /// Its records, one in each line.
        #[arg(long, value_name = "FILE")]
        records: PathBuf,
    },
    /// A server to try clients with, that misbehaves as you ask.
    TestServer(Behaviour),
}

#[derive(Subcommand)]
enum Proxy {
    /// Keeps servers until somebody stops it.
    Run {
        /// Which servers can be shared. Without it, `mcp.toml` in the lab.
        #[arg(long, value_name = "FILE")]
        settings: Option<PathBuf>,
        /// Ends when nobody has been there for so long.
        #[arg(long, value_name = "SECONDS")]
        idle: Option<u64>,
    },
    /// Which servers it has, and who shares them.
    Status,
    /// Ends it with all of its servers.
    Stop,
}

#[derive(Subcommand)]
enum Probe {
    /// Until a session has the tools of a server.
    Start {
        /// The servers. To name them allows starting them.
        #[arg(required = true)]
        servers: Vec<String>,
        #[command(flatten)]
        which: Which,
        /// How many times.
        #[arg(long, default_value_t = 10)]
        repeats: usize,
        /// Through the proxy too. The server has to be in its settings with the same name.
        #[arg(long)]
        proxy: bool,
        /// Which servers can be shared. Without it, `mcp.toml` in the lab.
        #[arg(long, value_name = "FILE")]
        settings: Option<PathBuf>,
    },
    /// The same work in a session that begins for it, or in one that is there, with one or several at once.
    Session {
        /// The server. To name it allows starting it.
        server: String,
        #[command(flatten)]
        which: Which,
        /// The work: these uses of tools, one after another.
        #[arg(long, value_name = "FILE")]
        cases: PathBuf,
        /// Whether each round of work begins a session, or all are in one.
        #[arg(long, value_enum, default_value = "new")]
        session: Begins,
        /// How many rounds at once.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u16).range(1..=256))]
        at_once: u16,
        /// How many rounds in all.
        #[arg(long, default_value_t = 20)]
        repeats: u64,
        /// The server is a program that prints an address, and we speak with it there.
        #[arg(long, value_enum, default_value = "stdio")]
        over: Over,
        /// Measures nothing if it does not answer the same as this one.
        #[arg(long, value_name = "SERVER")]
        same_as: Option<String>,
    },
    /// Whether a server stops when it is told to, goes on when nobody waits, and does the same when it is asked twice. It
    /// ends with 1 if it does something that it says that it does not do.
    Obeys {
        /// The server. To name it allows starting it.
        server: String,
        #[command(flatten)]
        which: Which,
        /// Tools that can be used although they do not say that they only read, with their arguments. One that writes and
        /// does not say that it can be repeated is used once, and that call is cut in the middle.
        #[arg(long, value_name = "FILE")]
        cases: Option<PathBuf>,
        /// Only the tools of that file.
        #[arg(long, requires = "cases")]
        only_cases: bool,
        /// After how long a call is cut. If a whole one is known to be short, in the middle of it.
        #[arg(long, value_name = "MS", default_value_t = 200)]
        after: u64,
        /// How long we listen, once a whole call would have ended, for an answer that should not come.
        #[arg(long, value_name = "SECONDS", default_value_t = 2.0)]
        listen: f64,
        /// The server is a program that prints an address, and we speak with it there.
        #[arg(long, value_enum, default_value = "stdio")]
        over: Over,
    },
}

/// When a session begins.
#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum Begins {
    /// With each round.
    New,
    /// Before all of them.
    Kept,
}

/// How we speak with a program.
#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum Over {
    /// By its input and its output.
    Stdio,
    /// By HTTP, at the address that it prints.
    Http,
}

/// Where the servers are written down, and how to speak with them.
#[derive(Args)]
struct Which {
    /// A file like `.mcp.json`, in place of those of Claude Code.
    #[arg(long, value_name = "FILE")]
    config: Vec<PathBuf>,
    /// The project whose servers we want.
    #[arg(long, value_name = "FOLDER", default_value = ".")]
    project: PathBuf,
    /// Only this age of the protocol.
    #[arg(long, value_enum)]
    era: Option<Era>,
    /// How long a server has to be ready.
    #[arg(long, value_name = "SECONDS", default_value_t = 30.0)]
    start_limit: f64,
    /// How long it has to say of which age it is, before we take it for an old one.
    #[arg(long, value_name = "SECONDS", default_value_t = 10.0)]
    probe_limit: f64,
    /// How long each request has.
    #[arg(long, value_name = "SECONDS", default_value_t = 60.0)]
    limit: f64,
}

#[derive(Args)]
struct Allowed {
    /// A server that may be started to look at it. `all` for all.
    #[arg(long, value_name = "SERVER")]
    start: Vec<String>,
}

impl Which {
    fn read(&self) -> Found {
        let places = Places { given: self.config.clone(), ..Places::of_claude(&self.project) };
        let found = read_here(&places);
        for problem in &found.problems {
            eprintln!("cc-mcp: {}", readable(problem));
        }
        found
    }

    fn options(&self) -> Result<Options> {
        let time = |seconds: f64| Duration::try_from_secs_f64(seconds).context("that is no time");
        Ok(Options {
            era: self.era,
            start: time(self.start_limit)?,
            probe: time(self.probe_limit)?,
            request: time(self.limit)?,
            ..Options::default()
        })
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(problem) => {
            eprintln!("cc-mcp: {problem}");
            return ExitCode::from(2);
        }
    };
    // Those that serve end with their input or have their own way. The others end here, with whatever they started.
    let serves = matches!(
        cli.what,
        What::Shim { .. }
            | What::Serve { .. }
            | What::ArchiveServer { .. }
            | What::TestServer(_)
            | What::Proxy { what: Proxy::Run { .. } }
    );
    let ended = runtime.block_on(async {
        tokio::select! {
            // In this order, so that the system tells us from the beginning.
            biased;
            _ = tokio::signal::ctrl_c(), if !serves => Ok(None),
            ended = run(&cli) => ended.map(Some),
        }
    });
    // Something can still wait for our input, and that never ends.
    runtime.shutdown_timeout(Duration::from_millis(200));
    match ended {
        Ok(Some(true)) => ExitCode::SUCCESS,
        Ok(Some(false)) => ExitCode::from(1),
        Ok(None) => ExitCode::from(130),
        Err(problem) => {
            eprintln!("cc-mcp: {}", readable(&format!("{problem:#}")));
            ExitCode::from(2)
        }
    }
}

async fn run(cli: &Cli) -> Result<bool> {
    let lab = || -> Result<Lab> { Ok(Lab::find(cli.lab.as_deref())?) };
    match &cli.what {
        What::Catalog { which, allowed } => {
            let entries = entries(which, allowed).await?;
            for entry in &entries {
                if cli.json {
                    say(&serde_json::to_string(entry)?)?;
                } else {
                    say(&readable(&described(entry)))?;
                }
            }
            Ok(true)
        }
        What::Audit { which, allowed, usage, load } => {
            let usage = if usage.is_empty() { None } else { Some(Usage::read(usage)?) };
            if let Some(broken) = usage.as_ref().map(|usage| usage.broken).filter(|broken| *broken > 0) {
                eprintln!("cc-mcp: {broken} lines of the events make no sense");
            }
            let loads = if load.is_empty() { None } else { Some(Loads::read(load)?) };
            if let Some(broken) = loads.as_ref().map(|loads| loads.broken).filter(|broken| *broken > 0) {
                eprintln!("cc-mcp: {broken} lines of the measures make no sense");
            }
            let verdicts = audit(&entries(which, allowed).await?, usage.as_ref(), loads.as_ref());
            for name in loads.iter().flat_map(Loads::servers) {
                if !verdicts.iter().any(|one| one.server == name) {
                    eprintln!("cc-mcp: {} was measured and is not here", readable(name));
                }
            }
            for verdict in &verdicts {
                say(&if cli.json { serde_json::to_string(verdict)? } else { readable(&judged(verdict)) })?;
            }
            Ok(!verdicts.iter().flat_map(|one| &one.findings).any(|finding| finding.level == Level::Serious))
        }
        What::Load { server, which, cases, only_cases, at_once, calls } => {
            // With fewer calls than that, there are never so many at once, and the measure would say that there were.
            if let Some(wrong) = at_once.iter().find(|one| **one == 0 || **one as u64 > *calls) {
                bail!(
                    "--at-once {wrong} cannot be with --calls {calls}: it has to be 1 or more, and there have to be at \
                     least as many calls (`--calls {}`)",
                    at_once.iter().max().map_or(1, |most| *most.max(&1))
                );
            }
            let cases = read_cases(cases.as_ref())?;
            let found = which.read();
            let settings = load::Settings { at_once: at_once.clone(), calls: *calls, limit: which.options()?.request };
            loaded(found.named(server)?, &which.options()?, &cases, *only_cases, &settings).await
        }
        What::Compare { a, b, which, cases } => {
            let found = which.read();
            let cases = read_cases(cases.as_ref())?;
            let done = compare(found.named(a)?, found.named(b)?, &cases, &which.options()?).await?;
            if cli.json {
                say(&serde_json::to_string(&done)?)?;
            } else {
                say(&readable(&compared(&done)))?;
            }
            Ok(done.verdict == compare::Verdict::Yes)
        }
        What::Proxy { what: Proxy::Run { settings, idle } } => {
            let lab = lab()?;
            let settings = daemon::Settings {
                socket: proxy::socket(&lab),
                config: sharing(&lab, settings.as_ref())?,
                idle: idle.map(Duration::from_secs),
            };
            daemon::run(settings).await?;
            Ok(true)
        }
        What::Proxy { what: Proxy::Status } => {
            let socket = proxy::socket(&lab()?);
            let status = tokio::task::spawn_blocking(move || proxy::status(&socket)).await??;
            if cli.json {
                say(&serde_json::to_string(&status)?)?;
                return Ok(true);
            }
            say(&format!("process {}, {} sessions", status.process, status.sessions))?;
            for one in status.servers {
                let processes: Vec<String> = one.processes.iter().map(ToString::to_string).collect();
                let process = if processes.is_empty() { "none now".to_owned() } else { processes.join(" and ") };
                say(&format!(
                    "{} ({}{}): process {process}, {} sessions, {} requests, {} from the cache, {} waiting, started {} times",
                    one.server,
                    one.era,
                    if one.private { ", private" } else { "" },
                    one.sessions,
                    one.requests,
                    one.cached,
                    one.waiting,
                    one.starts,
                ))?;
            }
            Ok(true)
        }
        What::Proxy { what: Proxy::Stop } => {
            let socket = proxy::socket(&lab()?);
            tokio::task::spawn_blocking(move || proxy::stop(&socket)).await??;
            Ok(true)
        }
        What::Shim { server, settings, no_start } => {
            let lab = lab()?;
            let config = sharing(&lab, settings.as_ref())?;
            let daemon = if *no_start { None } else { shim::own_daemon(lab.root(), &config) };
            let socket = proxy::socket(&lab);
            shim::run(&shim::Settings { server: server.clone(), socket, config, daemon }).await?;
            Ok(true)
        }
        What::Serve { root } => {
            let store = cc_index::Store::of(&lab()?)?;
            let code = Arc::new(cc_mcp::serve::Code::new(store, root));
            let input = tokio::io::BufReader::new(tokio::io::stdin());
            cc_mcp::server::serve(code, Eras::Both, input, tokio::io::stdout()).await?;
            Ok(true)
        }
        What::ArchiveServer { records } => {
            let archive = Arc::new(cc_mcp::archive::Archive::read(records)?);
            let input = tokio::io::BufReader::new(tokio::io::stdin());
            cc_mcp::server::serve(archive, Eras::Both, input, tokio::io::stdout()).await?;
            Ok(true)
        }
        What::Probe { what: Probe::Session { server, which, cases, session, at_once, repeats, over, same_as } } => {
            let found = which.read();
            let options = which.options()?;
            let cases = read_cases(Some(cases))?;
            let mut server = found.named(server)?.clone();
            let mut process = None;
            if *over == Over::Http {
                let (started, there) = probe::over_http(&server, &options).await?;
                (process, server) = (Some(started), there);
            }
            let how =
                probe::Rounds { kept: *session == Begins::Kept, at_once: usize::from(*at_once), repeats: *repeats };
            let measured = async {
                if let Some(original) = same_as {
                    let done = compare(found.named(original)?, &server, &cases, &options).await?;
                    if done.verdict != compare::Verdict::Yes {
                        eprintln!("not measured: {}", readable(&compared(&done)));
                        return Ok(false);
                    }
                }
                let measure = probe::rounds(&server, &cases, &how, &options).await?;
                watch(&measure, &["round_ms", "call_ms"]);
                measure.print()?;
                Ok(measure.failures.is_empty())
            };
            let measured: Result<bool> = measured.await;
            if let Some(process) = process {
                process.stop().await;
            }
            measured
        }
        What::Probe { what: Probe::Obeys { server, which, cases, only_cases, after, listen, over } } => {
            let found = which.read();
            let settings = obeys::Settings {
                after: Duration::from_millis(*after),
                listen: Duration::try_from_secs_f64(*listen).context("that is no time")?,
                over_http: *over == Over::Http,
                options: which.options()?,
            };
            let cases = read_cases(cases.as_ref())?;
            let (probe, tools) = Obeys::new(found.named(server)?, settings).await?;
            obeyed(&probe, &tools, &cases, *only_cases).await
        }
        What::Probe { what: Probe::Start { servers, which, repeats, proxy, settings } } => {
            let found = which.read();
            let options = which.options()?;
            let mut good = true;
            for name in servers {
                let server = found.named(name)?;
                let mut ways = vec![Way::Alone];
                if *proxy {
                    let lab = lab()?;
                    let config = sharing(&lab, settings.as_ref())?;
                    let args =
                        ["--lab", &lab.root().to_string_lossy(), "shim", name, "--settings", &config.to_string_lossy()];
                    let args = args.iter().map(ToString::to_string).collect();
                    ways.push(Way::Proxy(std::env::current_exe()?, args));
                }
                for way in &ways {
                    let measure = probe::start(server, way, *repeats, &options);
                    let measure = measure.await.with_context(|| format!("the server {name}"))?;
                    good &= measure.failures.is_empty();
                    watch(&measure, &["start_ms", "ready_ms", "list_ms"]);
                    measure.print()?;
                }
            }
            Ok(good)
        }
        What::TestServer(behaviour) => {
            testserver::run(behaviour).await?;
            Ok(true)
        }
    }
}

/// The file that says what can be shared, as a whole path: the daemon is somewhere else.
fn sharing(lab: &Lab, said: Option<&PathBuf>) -> Result<PathBuf> {
    let path = said.cloned().unwrap_or_else(|| lab.root().join("mcp.toml"));
    std::path::absolute(&path).with_context(|| path.display().to_string())
}

fn read_cases(path: Option<&PathBuf>) -> Result<Cases> {
    path.map_or_else(|| Ok(Cases::default()), |path| Ok(lab_core::read_toml(path)?))
}

/// Every server, and what those that may be started say.
async fn entries(which: &Which, allowed: &Allowed) -> Result<Vec<Entry>> {
    let found = which.read();
    let options = which.options()?;
    for name in allowed.start.iter().filter(|name| *name != "all") {
        found.named(name)?;
    }
    let may = |server: &Server| {
        server.hidden_by.is_none() && allowed.start.iter().any(|name| name == "all" || *name == server.name)
    };
    let mut entries = Vec::new();
    // One after another: together, each one would wait for the others and say that it is slow.
    for server in &found.servers {
        entries.push(if may(server) { Entry::looking(server, &options).await } else { Entry::of(server) });
    }
    Ok(entries)
}

fn described(entry: &Entry) -> String {
    let mut scope = format!("{:?}", entry.scope).to_lowercase();
    if let Some(plugin) = &entry.plugin {
        scope += &format!(" {plugin}");
    }
    let mut text = format!("{} ({}, {scope}): {}", entry.name, entry.transport, entry.how);
    if let Some(by) = entry.hidden_by {
        text += &format!("\n  not seen: another one with this name wins ({by:?})").to_lowercase();
    }
    text += &format!("\n  in {}", entry.file);
    if !entry.names.is_empty() {
        text += &format!("\n  gets {}", entry.names.join(", "));
    }
    if let Some(problem) = &entry.problem {
        text += &format!("\n  {problem}");
    }
    let Some(looked) = &entry.looked else { return text };
    text += &format!(
        "\n  {} {}, ready in {:.0} ms, tools in {:.0} ms, about {} tokens of tools and {} of instructions",
        looked.hello.era.name(),
        looked.hello.version,
        looked.hello.ready_ms,
        looked.list_ms,
        looked.tools_tokens,
        looked.instructions_tokens
    );
    for tool in &looked.tools {
        let effects = match (tool.says_effects, tool.effects) {
            (false, _) => "does not say what it does",
            (_, effects) if effects.read_only => "reads",
            (_, effects) if effects.destructive => "can destroy",
            _ => "writes",
        };
        text += &format!("\n  - {}: about {} tokens, {effects}", tool.name, tool.tokens);
    }
    for oddity in &looked.oddities {
        text += &format!("\n  odd: {oddity}");
    }
    text
}

fn judged(verdict: &Verdict) -> String {
    let proposal = serde_json::to_value(verdict.proposal).unwrap_or_default();
    let proposal = proposal.as_str().unwrap_or_default().replace('_', " ");
    let mut text = format!("{}: {proposal}", verdict.server);
    for reason in &verdict.reasons {
        text += &format!("\n  because {reason}");
    }
    for finding in &verdict.findings {
        let level = format!("{:?}", finding.level).to_lowercase();
        let tool = finding.tool.as_ref().map(|tool| format!("{tool}: ")).unwrap_or_default();
        text += &format!("\n  {level} ({}): {tool}{}", finding.check, finding.what);
    }
    text + &needed(&verdict.needs) + &used(verdict) + &at_once(verdict)
}

/// What a server depends on.
fn needed(needs: &Needs) -> String {
    let mut text = String::new();
    if let Some(command) = &needs.command {
        let there = match &needs.there {
            Observed::Unknown(why) => format!("nobody knows whether it is there: {why}"),
            there if there.value() == Some(&true) => "it is there".to_owned(),
            _ => "it is not there".to_owned(),
        };
        text += &format!("\n  needs the program {command}: {there}");
    }
    for name in &needs.wants {
        let missing = needs.missing.contains(name);
        let there = if missing { "it is not there" } else { "it is there, or something is in its place" };
        text += &format!("\n  needs the variable {name}: {there}");
    }
    text + &match &needs.goes_to {
        Observed::Known(host) => format!("\n  goes to {host}"),
        Observed::Estimated { value, method } => format!("\n  goes to {value}, by {method}"),
        Observed::Unknown(why) => format!("\n  goes to: unknown, {why}"),
    }
}

/// How each tool of a server was used.
fn used(verdict: &Verdict) -> String {
    let tools = match &verdict.tools {
        Observed::Unknown(why) => return format!("\n  uses: unknown, {why}"),
        Observed::Known(tools) | Observed::Estimated { value: tools, .. } => tools,
    };
    let runs = verdict.dataset.map(|dataset| format!(" in {dataset:?} runs").to_lowercase()).unwrap_or_default();
    if tools.is_empty() {
        return format!("\n  nobody used it{runs}");
    }
    let mut text = format!("\n  uses{runs}:");
    for tool in tools {
        text += &format!("\n  - {}: {} times", tool.tool, tool.times);
        if tool.times == 0 {
            continue;
        }
        let size = |bytes: &Observed<u64>, tokens: &Observed<u64>| {
            let said = shown(bytes, |bytes| Unit::Bytes.say(*bytes as f64));
            // If nobody knows the size, once is enough.
            match tokens {
                Observed::Unknown(_) => said,
                tokens => format!("{said} ({} tokens)", shown(tokens, u64::to_string)),
            }
        };
        let time = |time: &Observed<f64>| shown(time, |ms| Unit::Ms.say(*ms));
        text += &format!(
            ", failed {}, answers p50 {} and at most {}, took p50 {} and p95 {}",
            shown(&tool.failed, u64::to_string),
            size(&tool.answer_bytes_p50, &tool.answer_tokens_p50),
            size(&tool.answer_bytes_max, &tool.answer_tokens_max),
            time(&tool.took_ms_p50),
            time(&tool.took_ms_p95),
        );
    }
    text
}

/// How each tool of a server does with several calls at once.
fn at_once(verdict: &Verdict) -> String {
    let tools = match &verdict.concurrency {
        Observed::Unknown(why) => return format!("\n  several at once: {why}"),
        Observed::Known(tools) | Observed::Estimated { value: tools, .. } => tools,
    };
    let mut text = "\n  several at once:".to_owned();
    for tool in tools {
        let tried: Vec<String> = tool.tried.iter().map(|one| one.at_once.to_string()).collect();
        text += &format!(
            "\n  - {} ({}), with {}: no faster from {}, fails from {}",
            tool.tool,
            tool.era,
            tried.join(", "),
            shown(&tool.no_faster_from, u64::to_string),
            shown(&tool.fails_from, |from| from.map_or_else(|| "none of them".to_owned(), |from| from.to_string())),
        );
    }
    text
}

fn shown<T>(value: &Observed<T>, say: impl Fn(&T) -> String) -> String {
    match value {
        Observed::Known(value) => say(value),
        Observed::Estimated { value, .. } => format!("~{}", say(value)),
        Observed::Unknown(why) => format!("unknown ({why})"),
    }
}

/// The tools that can be used, and it says why the others are not.
fn choose(tools: &[Tool], cases: &Cases, only_cases: bool) -> Result<Vec<(Tool, Case)>> {
    let (mut chosen, left) = load::choose(tools, cases);
    if only_cases {
        chosen.retain(|(tool, _)| cases.cases.iter().any(|case| case.tool == tool.name));
    }
    // With only those of the file, why the others are not used is no news.
    for why in left.iter().filter(|why| !only_cases || why.ends_with("there is no such tool")) {
        eprintln!("not used: {}", readable(why));
    }
    if chosen.is_empty() {
        bail!("there is no tool that can be used: write some with their arguments in a file for `--cases`");
    }
    Ok(chosen)
}

async fn obeyed(probe: &Obeys, tools: &[Tool], cases: &Cases, only_cases: bool) -> Result<bool> {
    let mut good = true;
    for (number, (tool, case)) in choose(tools, cases, only_cases)?.iter().enumerate() {
        for measure in probe.case(number + 1, tool, case).await {
            good &= measure.failures.is_empty();
            watch(&measure, &obeys::SHOWN);
            for note in &measure.notes {
                eprintln!("  {}", readable(note));
            }
            measure.print()?;
        }
    }
    Ok(good)
}

async fn loaded(
    server: &Server,
    options: &Options,
    cases: &Cases,
    only_cases: bool,
    settings: &load::Settings,
) -> Result<bool> {
    let mut client = Client::connect(server, options).await.with_context(|| format!("the server {}", server.name))?;
    let chosen = choose(&client.tools().await?.tools, cases, only_cases)?;
    let mut good = true;
    for (tool, case) in &chosen {
        for at_once in &settings.at_once {
            let measure = load::measure(&server.name, &client, tool, case, *at_once, settings).await;
            good &= measure.failures.is_empty();
            watch(&measure, &["call_ms", "calls_per_s"]);
            measure.print()?;
            if measure.failures.contains_key("lost") || measure.failures.contains_key("not reached") {
                // The next ones have a server of their own. What was asked is not asked again.
                client.close().await;
                client = Client::connect(server, options).await.context("it does not come back")?;
            }
        }
    }
    client.close().await;
    Ok(good)
}

fn compared(done: &compare::Comparison) -> String {
    let mut text = format!("{} in place of {}: {:?}, {}", done.b, done.a, done.verdict, done.why);
    for one in &done.differences {
        let effect = format!("{:?}", one.effect).to_lowercase();
        text += &format!("\n  {effect}: {} {}: {}", one.tool, one.at, one.what);
    }
    for case in &done.cases {
        let how = case.why.as_deref().unwrap_or("the same");
        text += &format!("\n  case {} ({}): {how}", case.case, case.tool);
    }
    if !done.untried.is_empty() {
        text += &format!("\n  not tried: {}", done.untried.join(", "));
    }
    text
}

/// A line of a measure for whoever watches.
fn watch(measure: &Measure, metrics: &[&str]) {
    let labels: Vec<&str> = measure.labels.values().map(String::as_str).collect();
    let mut line = format!("{} {}", measure.probe, labels.join(" "));
    for metric in metrics {
        let Some(series) = measure.metrics.get(*metric) else { continue };
        let samples = &series.samples;
        if let [one] = samples[..] {
            line += &format!("  {metric} {one:.1}");
            continue;
        }
        for (name, percent) in [("p50", 50.0), ("p95", 95.0), ("p99", 99.0)] {
            let value = percentile(samples, percent);
            let value = value.map_or_else(|| "too few".to_owned(), |value| format!("{value:.2}"));
            line += &format!("  {metric} {name} {value}");
        }
    }
    for (what, times) in &measure.failures {
        line += &format!("  {what}: {times}");
    }
    eprintln!("{}", readable(&line));
}

/// What servers and files say, for a person: without what looks like a secret, and without anything that a terminal would
/// obey.
fn readable(text: &str) -> String {
    let clean = lab_core::private::scrub(text);
    clean.chars().map(|one| if one.is_control() && one != '\n' { ' ' } else { one }).collect()
}

fn say(text: &str) -> Result<()> {
    Ok(writeln!(std::io::stdout().lock(), "{text}")?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_a_tool_does_not_move_the_cursor() {
        assert_eq!(readable("a\u{1b}[2J\r\u{9b}1Ab\n/Users/ada/x"), "a [2J  1Ab\n~/x");
    }
}
