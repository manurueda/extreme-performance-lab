//! The other programs of the lab. `cc-lab bench …` is `cc-bench …`.

use anyhow::{Context, Result, bail};
use lab_core::lab::VARIABLE;
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// The names of those that there are, without `cc-`.
pub const ALL: [&str; 16] = [
    "audit",
    "bench",
    "cache",
    "disk",
    "host",
    "index",
    "mcp",
    "net",
    "past",
    "profiler",
    "prompt",
    "remote",
    "report",
    "resources",
    "sim",
    "term",
];

/// Where a program is: next to this one, or in the `PATH`.
pub fn find(program: &str) -> Option<PathBuf> {
    let next = std::env::current_exe().ok().and_then(|own| own.canonicalize().ok());
    let next = next.and_then(|own| Some(own.parent()?.to_owned()));
    let path = std::env::var_os("PATH").unwrap_or_default();
    // An empty part of the PATH means the folder where one is, and a program from there is a surprise.
    let folders = next.into_iter().chain(std::env::split_paths(&path)).filter(|folder| folder.is_absolute());
    folders.map(|folder| folder.join(program)).find(|path| runs(path))
}

fn runs(path: &Path) -> bool {
    path.metadata().is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
}

/// Becomes the sibling with this name: the same process, so its signals and what it ends with are its own. It only
/// comes back if that could not be done.
pub fn become_it(words: &[OsString], lab: Option<&Path>, json: bool) -> Result<()> {
    let (name, arguments) = words.split_first().context("which program?")?;
    let good = |name: &&str| !name.is_empty() && name.bytes().all(|one| one.is_ascii_lowercase() || one == b'-');
    let Some(name) = name.to_str().filter(good) else {
        bail!("`{}` is not a command. `cc-lab --help` says which there are", name.display());
    };
    let program = format!("cc-{name}");
    let Some(path) = find(&program) else {
        let known = if ALL.contains(&name) { "it is part of the lab, and" } else { "it is not a command of ours, and" };
        bail!("{known} there is no `{program}` next to this program or in the PATH");
    };
    let mut command = Command::new(&path);
    if json {
        command.arg("--json");
    }
    command.args(arguments);
    if let Some(lab) = lab {
        command.env(VARIABLE, std::path::absolute(lab)?);
    }
    Err(command.exec()).with_context(|| path.display().to_string())
}

/// Starts a program of the lab and gives what it prints, if it ends well in this time.
pub fn ask(program: &str, arguments: &[&OsStr], limit: Duration) -> Result<String> {
    let path = find(program).with_context(|| format!("there is no `{program}` next to this program or in the PATH"))?;
    ask_at(&path, arguments, limit)
}

fn ask_at(path: &Path, arguments: &[&OsStr], limit: Duration) -> Result<String> {
    let said = || path.display().to_string();
    let until = Instant::now() + limit;
    let mut child = Command::new(path)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(said)?;
    let output = child.stdout.take();
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let read = output.map(|output| output.take(16 << 20).read_to_end(&mut text));
        let _ = send.send(matches!(read, Some(Ok(_))).then_some(text));
    });
    let text = receive.recv_timeout(limit).ok().flatten();
    // It has said everything, so it is about to end. If not, it does not get longer than it had.
    let status = loop {
        match child.try_wait()? {
            Some(status) => break Some(status),
            None if text.is_none() || Instant::now() >= until => break None,
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    let Some(status) = status else {
        // Told to end, ours end what they have started too. Whoever does not listen is ended.
        let pid = i32::try_from(child.id()).ok().and_then(rustix::process::Pid::from_raw);
        if let Some(pid) = pid {
            let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
        }
        let patience = Instant::now() + Duration::from_secs(1);
        while child.try_wait()?.is_none() && Instant::now() < patience {
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = child.kill();
        let _ = child.wait();
        bail!("{} did not answer in {} s", said(), limit.as_secs_f64());
    };
    if !status.success() {
        bail!("{} ended with {status}", said());
    }
    String::from_utf8(text.unwrap_or_default()).with_context(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_program_of_the_repository_is_one_of_ours() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let program = |folder: std::io::Result<std::fs::DirEntry>| {
            let folder = folder.unwrap();
            let name = folder.file_name().to_str()?.strip_prefix("cc-")?.to_owned();
            // Whoever asks is `cc-lab`.
            (name != "lab" && folder.path().join("src/main.rs").is_file()).then_some(name)
        };
        let mut there: Vec<_> = crates.read_dir().unwrap().filter_map(program).collect();
        there.sort_unstable();
        assert_eq!(there, ALL);
    }

    #[test]
    fn an_answer_an_error_and_somebody_who_never_answers() {
        let shell = Path::new("/bin/sh");
        let ask = |script: &str, ms| ask_at(shell, &["-c".as_ref(), script.as_ref()], Duration::from_millis(ms));
        assert_eq!(ask("echo hello", 30_000).unwrap(), "hello\n");
        assert!(ask("exit 3", 30_000).unwrap_err().to_string().contains("3"));
        let began = Instant::now();
        assert!(
            ask("trap '' TERM; while :; do sleep 0.05; done", 100).unwrap_err().to_string().contains("did not answer")
        );
        assert!(began.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn what_is_not_a_name_is_not_started() {
        for name in ["../../bin/sh", "Bench", "", "a b"] {
            let problem = become_it(&[name.into()], None, false).unwrap_err().to_string();
            assert!(problem.contains("is not a command"), "{problem}");
        }
        let problem = become_it(&["no-such-thing".into()], None, false).unwrap_err().to_string();
        assert!(problem.contains("no `cc-no-such-thing`"), "{problem}");
    }
}
