//! Asks a small program something, with a limit of time.

use crate::places::Places;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// How long it may take.
const LIMIT: Duration = Duration::from_secs(10);

/// What it printed, if it ended well and in time. If not, why, without what it said.
pub(crate) fn ask(program: &Path, arguments: &[&str], places: &Places) -> Result<Vec<u8>, String> {
    let mut command = Command::new(program);
    command.args(arguments).env_clear().envs(&places.environment);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let finished = cc_host::measure(command, Some(LIMIT)).map_err(|problem| format!("it does not start: {problem}"))?;
    match finished.problem() {
        Some(problem) => Err(problem),
        None => Ok(finished.stdout),
    }
}
