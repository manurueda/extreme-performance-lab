//! Which program a name is, what is in its file, and what it says of itself.

use crate::{files, process};
use anyhow::{Context, Result, bail};
use lab_core::private::sha256;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// How long a program has to say its version.
const PATIENCE: Duration = Duration::from_secs(20);

/// The file of a program, as the system would look for it.
pub fn find(name: &str, folder: &Path, path: Option<&OsString>) -> Result<PathBuf> {
    let fine = |file: &Path| std::fs::metadata(file).is_ok_and(|about| about.is_file() && files::executable(&about));
    let found = if name.contains('/') {
        Some(folder.join(name)).filter(|file| fine(file))
    } else {
        let path = path.cloned().unwrap_or_else(|| "/usr/bin:/bin".into());
        std::env::split_paths(&path).map(|at| folder.join(at).join(name)).find(|file| fine(file))
    };
    found.with_context(|| format!("there is no program `{name}` in the PATH"))
}

/// What a program says of itself, as a fingerprint. Which one answers can depend on the folder: rustup does that.
pub fn says(name: &str, file: &Path, folder: &Path, env: &BTreeMap<String, OsString>) -> Result<String> {
    let short = Path::new(name).file_name().and_then(|name| name.to_str()).unwrap_or(name);
    let argument = match short {
        "rustc" | "cargo" => "-vV",
        "go" => "version",
        "java" | "javac" => "-version",
        _ => "--version",
    };
    let mut command = Command::new(file);
    command.arg(argument).current_dir(folder).env_clear().envs(env);
    let ended = process::ask(&mut command, PATIENCE).with_context(|| format!("`{name} {argument}` does not start"))?;
    if ended.late {
        bail!("`{name} {argument}` did not answer in {} seconds", PATIENCE.as_secs());
    }
    let mut all = ended.code().to_string().into_bytes();
    for side in [&ended.stdout, &ended.stderr] {
        all.push(0);
        all.extend(&side.bytes);
    }
    Ok(sha256(&all))
}
