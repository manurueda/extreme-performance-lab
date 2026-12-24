//! The command line of `cc-sim`.

use cc_sim::{Options, Scenario, Server};
use clap::{Parser, Subcommand};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use tokio::signal::unix::{SignalKind, signal};

/// A provider that plays a script, so that the real Claude Code runs for nothing and always the same.
#[derive(Parser)]
#[command(version)]
struct Arguments {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Listens until somebody stops it. The first line of standard output is the address, for ANTHROPIC_BASE_URL.
    Serve {
        /// What to answer to what.
        #[arg(long)]
        scenario: PathBuf,
        /// Where to listen, on this computer. Port 0 is any that is free.
        #[arg(long, default_value = "127.0.0.1:0")]
        listen: SocketAddr,
        /// Where to write what happens, one event on each line.
        #[arg(long)]
        events: Option<PathBuf>,
        /// Of which run those events are.
        #[arg(long)]
        run_id: Option<String>,
        /// Keeps every request whole in this folder, without its key. They have the prompts in them.
        #[arg(long, value_name = "FOLDER")]
        keep_requests: Option<PathBuf>,
        /// What `${NAME}` is in the scenario.
        #[arg(long = "set", value_name = "NAME=VALUE", value_parser = value)]
        values: Vec<(String, String)>,
        /// Says the address and the report as JSON, a line each.
        #[arg(long)]
        json: bool,
    },
    /// Reads a scenario and says what is wrong with it, or which rules it has.
    Check {
        /// The scenario.
        scenario: PathBuf,
        /// What `${NAME}` is in the scenario.
        #[arg(long = "set", value_name = "NAME=VALUE", value_parser = value)]
        values: Vec<(String, String)>,
    },
}

fn value(text: &str) -> Result<(String, String), String> {
    let (name, value) = text.split_once('=').ok_or("it goes NAME=VALUE")?;
    Ok((name.to_owned(), value.to_owned()))
}

#[tokio::main]
async fn main() -> ExitCode {
    match run(Arguments::parse().command).await {
        Ok(code) => code,
        Err(problem) => {
            eprintln!("cc-sim: {problem:#}");
            ExitCode::from(2)
        }
    }
}

async fn run(command: Command) -> anyhow::Result<ExitCode> {
    match command {
        Command::Check { scenario, values } => {
            let scenario = Scenario::open(&scenario, &values.into_iter().collect::<BTreeMap<_, _>>())?;
            for rule in &scenario.rules {
                println!("{}", rule.name);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Serve { scenario, listen, events, run_id, keep_requests, values, json } => {
            let scenario = Scenario::open(&scenario, &values.into_iter().collect::<BTreeMap<_, _>>())?;
            // Before anybody knows the address, so that whoever stops it at once gets a report too.
            let mut interrupted = signal(SignalKind::interrupt())?;
            let mut ended = signal(SignalKind::terminate())?;
            let options = Options { listen, events, run_id: run_id.map(Into::into), keep_requests, quiet: false };
            let server = Server::start(scenario, options).await?;
            if json {
                println!("{}", serde_json::json!({ "url": server.url() }));
            } else {
                println!("{}", server.url());
            }
            let by_hand = tokio::select! {
                _ = interrupted.recv() => true,
                _ = ended.recv() => false,
            };
            let report = server.stop().await;
            if json {
                println!("{}", serde_json::to_string(&report)?);
            } else {
                eprintln!(
                    "{} requests, {} limited, {} that no rule expected",
                    report.requests, report.limited, report.unexpected
                );
                for name in &report.missing {
                    eprintln!("nobody asked for what the rule {name:?} answers");
                }
            }
            Ok(match (by_hand, report.good()) {
                (true, _) => ExitCode::from(130),
                (false, good) => ExitCode::from(u8::from(!good)),
            })
        }
    }
}
