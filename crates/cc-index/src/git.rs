//! What we ask Git.

use anyhow::{Context, Result, bail};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// More than this from one command of Git is no list of files.
const LARGEST: u64 = 1 << 30;

/// Git, for this folder and whatever the variables of whoever started us say about another one.
fn command(folder: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("--no-optional-locks").arg("-C").arg(folder).stdin(Stdio::null());
    for variable in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_PREFIX",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_NAMESPACE",
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
    ] {
        command.env_remove(variable);
    }
    command
}

/// What a command of Git prints.
pub fn ask(folder: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let what = args.first().copied().unwrap_or_default();
    let mut child = command(folder)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("git cannot be started")?;
    let errors = child.stderr.take().context("git has no standard error")?;
    let errors = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = errors.take(64 * 1024).read_to_end(&mut text);
        String::from_utf8_lossy(&text).trim().to_owned()
    });
    let mut out = Vec::new();
    let read = child.stdout.take().context("git has no standard output")?.take(LARGEST).read_to_end(&mut out);
    if read.is_err() || out.len() as u64 == LARGEST {
        let _ = child.kill();
    }
    let status = child.wait().context("git")?;
    let errors = errors.join().unwrap_or_default();
    read.with_context(|| format!("git {what}"))?;
    if !status.success() {
        bail!("git {what}: {}", if errors.is_empty() { status.to_string() } else { errors });
    }
    Ok(out)
}

/// The folder of the worktree that this one is in. Nothing if it is in none.
pub fn worktree(folder: &Path) -> Result<Option<PathBuf>> {
    Ok(place(folder)?.map(|(root, _)| root))
}

/// The folder of the worktree that this one is in, and the file where Git has its index. Nothing if it is in none.
pub fn place(folder: &Path) -> Result<Option<(PathBuf, PathBuf)>> {
    use std::os::unix::ffi::OsStrExt;
    let out = match ask(folder, &["rev-parse", "--show-toplevel", "--git-path", "index"]) {
        Ok(out) => out,
        // If there is a repository and Git does not want to look at it, somebody has to know: without Git we would read
        // everything that it ignores.
        Err(problem) => {
            let whole = std::fs::canonicalize(folder).with_context(|| folder.display().to_string())?;
            let bare = whole.join("objects").is_dir() && whole.join("HEAD").is_file();
            let inside = whole.ancestors().any(|above| above.join(".git").exists());
            return if inside && !bare { Err(problem) } else { Ok(None) };
        }
    };
    let out = out.strip_suffix(b"\n").unwrap_or(&out);
    let path = |bytes: &[u8]| PathBuf::from(std::ffi::OsStr::from_bytes(bytes));
    // A name can have an end of line in it, and that of the index hardly ever has.
    let Some(end) = out.iter().rposition(|byte| *byte == b'\n').filter(|end| *end > 0) else { return Ok(None) };
    // The index is told from the folder that we ask about.
    Ok(Some((path(&out[..end]), folder.join(path(&out[end + 1..])))))
}

/// The whole name of a commit.
pub fn commit(folder: &Path, revision: &str) -> Result<String> {
    let asked = format!("{revision}^{{commit}}");
    let out = ask(folder, &["rev-parse", "--verify", "--quiet", "--end-of-options", &asked])
        .with_context(|| format!("there is no commit called {revision:?}"))?;
    Ok(String::from_utf8_lossy(&out).trim().to_owned())
}

/// How many files are not as in the commit where we are, new ones included.
pub fn changed(root: &Path) -> Result<u64> {
    let out = ask(root, &["status", "--porcelain=v2", "-z", "--untracked-files=all", "--no-renames"])?;
    Ok(out.split(|byte| *byte == 0).filter(|line| matches!(line.first(), Some(b'1' | b'2' | b'u' | b'?'))).count()
        as u64)
}

/// Reads objects one after another, with one program.
pub struct Objects {
    child: Child,
    ask: std::process::ChildStdin,
    answers: BufReader<std::process::ChildStdout>,
}

impl Objects {
    /// Of the repository that has this folder.
    pub fn open(folder: &Path) -> Result<Self> {
        let mut child = command(folder)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("git cannot be started")?;
        let ask = child.stdin.take().context("git has no standard input")?;
        let answers = BufReader::new(child.stdout.take().context("git has no standard output")?);
        Ok(Self { child, ask, answers })
    }

    /// The content of a blob. Nothing if it is larger than this.
    pub fn blob(&mut self, name: &str, largest: u64) -> Result<Option<Vec<u8>>> {
        writeln!(self.ask, "{name}").context("git cat-file")?;
        self.ask.flush().context("git cat-file")?;
        let mut header = String::new();
        (&mut self.answers).take(1024).read_line(&mut header).context("git cat-file")?;
        let size = match header.split_whitespace().collect::<Vec<_>>()[..] {
            [_, "blob", size] => size.parse::<u64>().context("git cat-file")?,
            _ => bail!("git cat-file says {:?} about {name}", header.trim()),
        };
        if size > largest {
            std::io::copy(&mut (&mut self.answers).take(size + 1), &mut std::io::sink()).context("git cat-file")?;
            return Ok(None);
        }
        let mut content = vec![0; size as usize];
        self.answers.read_exact(&mut content).context("git cat-file")?;
        self.answers.read_exact(&mut [0]).context("git cat-file")?;
        Ok(Some(content))
    }
}

impl Drop for Objects {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
