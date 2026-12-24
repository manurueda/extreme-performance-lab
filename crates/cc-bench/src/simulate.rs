//! Our provider for a program that starts Claude Code by itself, such as `sh -c "claude -p …"` or a probe around it.
//!
//! What a workload of kind `claude` starts is set up in [`crate::claude::setup`]. Here nobody sees Claude Code from
//! inside: the program gets the address of the provider, a key that is none, and a folder of configuration that is not of
//! whoever measures.

use crate::claude::setup;
use crate::record::Going;
use anyhow::Result;
use lab_core::jsonl;
use lab_core::private::names_a_secret;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A provider that plays its scenario for one repetition.
pub struct Played {
    server: cc_sim::Server,
    runtime: tokio::runtime::Runtime,
    /// What the program gets.
    pub client: Client,
}

/// What a program needs to talk with our provider.
#[derive(Debug, Clone)]
pub struct Client {
    url: String,
    configuration: PathBuf,
}

impl Client {
    /// Gives it to a program. Nothing that whoever measures has for the real provider gets there.
    pub fn give(&self, command: &mut Command) {
        for (name, _) in std::env::vars_os() {
            let text = name.to_string_lossy();
            if crate::copy::is_for_claude(&text) || names_a_secret(&text) {
                command.env_remove(&name);
            }
        }
        command.env("CLAUDE_CONFIG_DIR", &self.configuration);
        command.envs(setup::of_our_provider(&self.url));
        command.env("DISABLE_AUTOUPDATER", "1");
    }
}

impl Played {
    /// Starts to play. `work` is where the program runs. The folder of configuration is made if it is not there, and if it
    /// is, it stays as the last one left it.
    pub fn start(scenario: &Path, work: &Path, configuration: &Path, going: &Going) -> Result<Self> {
        if !configuration.exists() {
            setup::new_configuration(configuration, work, true)?;
        }
        let values = [("dir".to_owned(), work.to_string_lossy().into_owned())].into();
        let scenario = cc_sim::Scenario::open(scenario, &values)?;
        let options = cc_sim::Options {
            events: Some(going.folder.join("sim.jsonl")),
            run_id: Some(going.id.clone()),
            quiet: true,
            ..cc_sim::Options::default()
        };
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
        let server = runtime.block_on(cc_sim::Server::start(scenario, options))?;
        let client = Client { url: server.url(), configuration: configuration.to_owned() };
        Ok(Self { server, runtime, client })
    }

    /// Ends, writes down what it was asked, and says what did not go as the scenario is written.
    pub fn stop(self, going: &Going) -> Result<Option<String>> {
        let report = self.runtime.block_on(self.server.stop());
        jsonl::replace(&going.folder.join("sim-report.json"), &serde_json::to_vec_pretty(&report)?)?;
        Ok(problem(&report))
    }
}

/// What did not go as a scenario is written, if something did not.
pub fn problem(report: &cc_sim::Report) -> Option<String> {
    (!report.good()).then(|| {
        let missing = report.missing.iter().map(|rule| format!("nobody asked for `{rule}`"));
        let what: Vec<_> = report.what.iter().cloned().chain(missing).collect();
        format!("the scenario did not go as it is written: {}", what.join(", "))
    })
}
