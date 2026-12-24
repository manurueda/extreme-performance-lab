//! A lab on a temporary folder, with runs whose numbers are known.
#![allow(dead_code, reason = "each file of tests uses a part")]

use lab_core::environment::{ClaudeSetup, Environment};
use lab_core::event::Usage;
use lab_core::lab::Lab;
use lab_core::run::{Dataset, Outcome, RunRecord, example};
use lab_core::{Observed, RunId};
use std::path::Path;
use std::process::{Command, Output};
use std::time::Duration;

pub fn lab() -> (tempfile::TempDir, Lab) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("lab.toml"), "").unwrap();
    std::fs::create_dir_all(folder.path().join("experiments")).unwrap();
    let lab = Lab::open(folder.path()).unwrap();
    (folder, lab)
}

/// A run of an experiment, that began so many hours after the first one.
pub fn run(name: &str, experiment: &str, arm: &str, block: u32, tvc_ms: f64) -> RunRecord {
    let mut run = example(arm, tvc_ms);
    run.run_id = RunId::from(name);
    run.dataset = Dataset::Real;
    run.experiment = Some(experiment.into());
    run.task = Some("EP-01".into());
    run.block = block;
    run.order = block;
    run.started = run.started.plus(Duration::from_secs(u64::from(block) * 3600));
    run.usage = Observed::Known(Usage { input: 100, output: 1000, cache_read: 800, cache_write: 100 });
    run.cost_usd = Observed::Known(1.0);
    run.environment = Environment {
        os: Some("an os".into()),
        claude: Some(ClaudeSetup { version: Some("2.1.358".into()), ..Default::default() }),
        ..Default::default()
    };
    run
}

pub fn failed(mut run: RunRecord, outcome: Outcome) -> RunRecord {
    run.outcome = outcome;
    run.tvc_ms = None;
    run
}

pub fn write(lab: &Lab, runs: &[RunRecord]) {
    for run in runs {
        let folder = lab.run(&run.run_id);
        std::fs::create_dir_all(&folder).unwrap();
        run.write(&folder).unwrap();
    }
}

pub fn experiment(lab: &Lab, id: &str, rest: &str) {
    let text = format!(
        r#"
        id = "{id}"
        title = "A title"
        line = "prompts"
        hypothesis = "It helps"
        impact = "high"
        owner = "somebody"
        rollback = "nothing"
        metrics = {{ primary = "tvc_ms" }}
        decision = {{ quality_margin = 0.4 }}
        [workload]
        kind = "claude"
        tasks = ["EP-01"]
        claude = {{ model = "claude-opus-5-6", effort = "medium" }}
        {rest}
        "#
    );
    std::fs::write(lab.experiments().join(format!("{id}.toml")), text).unwrap();
}

pub const TWO_ARMS: &str = "[[arm]]\nname = \"A\"\nrole = \"baseline\"\n[[arm]]\nname = \"C\"\n";

pub fn command(lab: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cc-report"));
    command.arg("--lab").arg(lab).env_remove("CC_LAB_HOME");
    command
}

pub fn ask(lab: &Lab, arguments: &[&str]) -> Output {
    command(lab.root()).args(arguments).output().unwrap()
}

/// What it said, if it ended with this.
pub fn said(lab: &Lab, arguments: &[&str], code: i32) -> String {
    let output = ask(lab, arguments);
    let (out, err) = (String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(code), "{arguments:?}\n{out}\n{err}");
    out.into_owned()
}

pub fn lines(lab: &Lab, arguments: &[&str], code: i32) -> Vec<serde_json::Value> {
    let arguments: Vec<&str> = arguments.iter().copied().chain(["--json"]).collect();
    said(lab, &arguments, code).lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}
