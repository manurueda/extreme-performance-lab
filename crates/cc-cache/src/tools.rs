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

/// Whether it is a C compiler of the system. On a Mac `/usr/bin/cc` is a small program that starts the one of Xcode, and
/// its file is the same whatever Xcode is there, so somebody has to ask it. Only there: a `cc` of somebody else can be a
/// script that does anything.
pub fn of_the_system(file: &Path) -> bool {
    let known =
        ["cc", "c++", "gcc", "g++", "clang", "clang++"].iter().any(|name| file == Path::new("/usr/bin").join(name));
    // A link can lead to a program of anybody.
    known && std::fs::canonicalize(file).is_ok_and(|real| real.starts_with("/usr") && !real.starts_with("/usr/local"))
}

/// What a program says of itself, as a fingerprint. Which one answers can depend on the folder: rustup does that.
pub fn says(name: &str, file: &Path, folder: &Path, env: &BTreeMap<String, OsString>) -> Result<String> {
    let short = file.file_name().and_then(|name| name.to_str()).unwrap_or(name);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_compiler_of_the_system_is_one() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("cc"), "").unwrap();
        assert!(!of_the_system(&folder.path().join("cc")));
        assert!(!of_the_system(Path::new("/usr/bin/env")));
        assert_eq!(of_the_system(Path::new("/usr/bin/cc")), Path::new("/usr/bin/cc").exists());
    }
}
