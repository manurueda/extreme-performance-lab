//! A lab ready to work. What is there already stays as it is.

use anyhow::{Context, Result, ensure};
use lab_core::lab::Lab;
use serde::Serialize;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// How many files we copy. The repository has far fewer, so with more it is another folder.
const MOST: usize = 50_000;

const CONFIG: &str = r#"# What is decided once for this lab. Every line can go: then it is as it says here.

# What to call this place in the reports, such as "Madrid". Without it, it is not said.
# site = "Madrid"

# Who may approve what changes a configuration, security or the network. With nobody here, nothing can be approved.
approvers = []

# More folders with tasks, that stay on this computer: those of private projects.
private_fixtures = [PRIVATE]

# Who can open what is put away encrypted: what `age-keygen` calls the public key.
encrypt_to = []

# How many days things are kept: what each run printed, and the records of the runs. With `conversation = true`, what
# Claude Code was told and answered stays in the folder of each run in clear, for whoever looks for a problem.
[keep]
raw_days = 30
runs_days = 365
conversation = false
"#;

/// What the models cost, for `cc-past`.
pub const PRICES: &str = "prices.toml";
const IGNORE: [&str; 3] = ["/data", "/private", "*.local.*"];

/// What it did.
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct Made {
    /// The lab.
    pub lab: PathBuf,
    /// What was not there, and is there now.
    pub made: Vec<String>,
    /// What was there and stayed.
    pub kept: Vec<String>,
    /// What whoever did it should know.
    pub notes: Vec<String>,
}

/// The repository of the lab: the nearest folder above one of these that has this program in it.
pub fn repository(from: &[PathBuf]) -> Option<PathBuf> {
    from.iter()
        .flat_map(|path| path.ancestors())
        .find(|one| one.join("crates/cc-lab/Cargo.toml").is_file())
        .map(Path::to_owned)
}

/// Makes a lab in this folder, with the suites, the experiments, the tasks and the prices of the repository. With `refer`,
/// the tasks stay where they are and the lab says where that is.
pub fn init(folder: &Path, repository: Option<&Path>, refer: bool) -> Result<Made> {
    let failed = || folder.display().to_string();
    std::fs::create_dir_all(folder).with_context(failed)?;
    let root = folder.canonicalize().with_context(failed)?;
    let repository = repository
        .map(|path| path.canonicalize().with_context(|| path.display().to_string()))
        .transpose()?
        .filter(|path| *path != root);
    let mut did = Made { lab: root.clone(), ..Made::default() };

    let fixtures = repository.as_ref().map(|path| path.join("fixtures")).filter(|path| path.is_dir());
    let private = match (&fixtures, refer) {
        (Some(path), true) => {
            let path = path.to_str().context("the path of the repository is not text")?;
            toml::Value::from(path).to_string()
        }
        _ => String::new(),
    };
    let config = CONFIG.replace("PRIVATE", &private);
    if fresh(&root.join("lab.toml"), config.as_bytes(), 0o644)? {
        did.made.push("lab.toml".into());
    } else {
        did.kept.push("lab.toml".into());
        if refer && fixtures.is_some() {
            did.notes
                .push(format!("add [{private}] to `private_fixtures` in lab.toml: it was there, and stays as it is"));
        }
    }
    for (name, mode) in [
        ("experiments", 0o755),
        ("suites", 0o755),
        ("fixtures", 0o755),
        ("decisions", 0o755),
        ("data", 0o700),
        ("private", 0o700),
    ] {
        match std::fs::DirBuilder::new().mode(mode).create(root.join(name)) {
            Ok(()) => did.made.push(format!("{name}/")),
            Err(problem) if problem.kind() == ErrorKind::AlreadyExists => did.kept.push(format!("{name}/")),
            Err(problem) => return Err(problem).with_context(|| root.join(name).display().to_string()),
        }
    }
    ignore(&root, &mut did)?;

    let empty = |name: &str| did.made.iter().any(|made| made.strip_suffix('/') == Some(name));
    match &repository {
        // Whoever makes the repository itself their lab has them already.
        None if !["suites", "experiments", "fixtures"].into_iter().any(empty) => {}
        None => did.notes.push(
            "there are no suites, experiments or tasks to copy: say where the repository of the lab is with --from"
                .into(),
        ),
        Some(repository) => {
            for name in ["suites", "experiments", "fixtures"] {
                if name == "fixtures" && refer {
                    continue;
                }
                let from = repository.join(name);
                if !from.is_dir() {
                    did.notes.push(format!("the repository has no {name}/"));
                    continue;
                }
                let mut count = Count::default();
                copy(&from, &root.join(name), &mut count).with_context(|| from.display().to_string())?;
                did.made.push(format!("{} files in {name}/", count.made));
                if count.kept > 0 {
                    did.kept.push(format!("{} files in {name}/", count.kept));
                }
                if count.links > 0 {
                    did.notes.push(format!("{} links in {name}/ were not copied", count.links));
                }
            }
            prices(&mut did, &repository.join(PRICES))?;
        }
    }
    // Whoever says that it is ready has to be able to open it.
    let lab = Lab::open(&root)?;
    if lab.config.approvers.is_empty() {
        did.notes.push("write in lab.toml who may approve: `approvers`".into());
    }
    Ok(did)
}

/// Copies the prices of this file to a lab, if the file is there and the lab has none.
pub fn prices(did: &mut Made, from: &Path) -> Result<()> {
    if from.is_file() {
        let text = std::fs::read(from).with_context(|| from.display().to_string())?;
        let new = fresh(&did.lab.join(PRICES), &text, 0o644)?;
        if new { &mut did.made } else { &mut did.kept }.push(PRICES.into());
    }
    Ok(())
}

/// Makes a file if it is not there. Says whether it did.
fn fresh(path: &Path, bytes: &[u8], mode: u32) -> Result<bool> {
    let made = OpenOptions::new().write(true).create_new(true).mode(mode).open(path);
    match made.and_then(|mut file| file.write_all(bytes)) {
        Ok(()) => Ok(true),
        Err(problem) if problem.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(problem) => Err(problem).with_context(|| path.display().to_string()),
    }
}

/// What is measured and what is private must not get into Git, also if somebody had a `.gitignore`.
fn ignore(root: &Path, did: &mut Made) -> Result<()> {
    let path = root.join(".gitignore");
    let text = format!("# What was measured, and what is only of whoever runs it.\n{}\n", IGNORE.join("\n"));
    if fresh(&path, text.as_bytes(), 0o644)? {
        did.made.push(".gitignore".into());
        return Ok(());
    }
    let there = std::fs::read_to_string(&path).with_context(|| path.display().to_string())?;
    let missing = not_ignored(&there);
    if missing.is_empty() {
        did.kept.push(".gitignore".into());
        return Ok(());
    }
    let start = if there.is_empty() || there.ends_with('\n') { "" } else { "\n" };
    OpenOptions::new().append(true).open(&path)?.write_all(format!("{start}{}\n", missing.join("\n")).as_bytes())?;
    did.made.push(format!("{} in .gitignore", missing.join(", ")));
    Ok(())
}

/// Which of our lines a `.gitignore` does not have.
pub fn not_ignored(text: &str) -> Vec<&'static str> {
    let bare = |line: &str| line.trim().trim_matches('/').to_owned();
    IGNORE.into_iter().filter(|ours| !text.lines().any(|line| bare(line) == bare(ours))).collect()
}

#[derive(Debug, Default)]
struct Count {
    made: usize,
    kept: usize,
    links: usize,
}

/// Copies what is not there. It does not follow links, and leaves what somebody compiled.
fn copy(from: &Path, to: &Path, count: &mut Count) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (kind, name) = (entry.file_type()?, entry.file_name());
        let (from, to) = (entry.path(), to.join(&name));
        if kind.is_symlink() {
            count.links += 1;
        } else if kind.is_dir() {
            if !from.join("CACHEDIR.TAG").exists() && name != ".git" {
                copy(&from, &to, count)?;
            }
        } else if kind.is_file() && name != ".DS_Store" {
            ensure!(count.made + count.kept < MOST, "it has more than {MOST} files");
            let mode = entry.metadata()?.permissions().mode() & 0o777;
            match OpenOptions::new().write(true).create_new(true).mode(mode).open(&to) {
                Ok(mut file) => {
                    std::io::copy(&mut std::fs::File::open(&from)?, &mut file)
                        .with_context(|| to.display().to_string())?;
                    count.made += 1;
                }
                Err(problem) if problem.kind() == ErrorKind::AlreadyExists => count.kept += 1,
                Err(problem) => return Err(problem).with_context(|| to.display().to_string()),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::lab::Config;

    fn repo() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for (path, text) in [
            ("crates/cc-lab/Cargo.toml", ""),
            ("prices.toml", "[p]"),
            ("suites/B01.toml", "b"),
            ("experiments/EXP-0001.toml", "e"),
            ("fixtures/EP-01/task.toml", "t"),
            ("fixtures/EP-01/start/target/CACHEDIR.TAG", ""),
            ("fixtures/EP-01/start/run.sh", "#!/bin/sh"),
        ] {
            let path = folder.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::set_permissions(folder.path().join("fixtures/EP-01/start/run.sh"), PermissionsExt::from_mode(0o755))
            .unwrap();
        folder
    }

    #[test]
    fn a_new_lab_says_what_the_defaults_are_and_changes_none() {
        let (place, repo) = (tempfile::tempdir().unwrap(), repo());
        let folder = place.path().join("my lab");
        let did = init(&folder, Some(repo.path()), false).unwrap();
        assert_eq!(Lab::open(&folder).unwrap().config, Config::default());
        assert!(did.kept.is_empty(), "{did:?}");
        assert_eq!(std::fs::read_to_string(folder.join("fixtures/EP-01/task.toml")).unwrap(), "t");
        assert!(!folder.join("fixtures/EP-01/start/target").exists());
        assert_eq!(std::fs::read_to_string(folder.join("prices.toml")).unwrap(), "[p]");
        let mode = |path: &str| std::fs::metadata(folder.join(path)).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode("private"), mode("fixtures/EP-01/start/run.sh") & 0o700), (0o700, 0o700));
        assert!(not_ignored(&std::fs::read_to_string(folder.join(".gitignore")).unwrap()).is_empty());
    }

    #[test]
    fn whoever_makes_the_repository_their_lab_has_everything_already() {
        let (place, repo) = (tempfile::tempdir().unwrap(), repo());
        let asks = |did: &Made| did.notes.iter().any(|note| note.contains("--from"));
        let did = init(repo.path(), None, false).unwrap();
        assert!(!asks(&did) && did.kept.contains(&"suites/".to_owned()), "{did:?}");
        assert!(asks(&init(place.path(), None, false).unwrap()));
    }

    #[test]
    fn the_prices_can_come_without_a_repository() {
        let (place, repo) = (tempfile::tempdir().unwrap(), repo());
        let mut did = init(place.path(), None, false).unwrap();
        prices(&mut did, &repo.path().join("no such file")).unwrap();
        assert!(!place.path().join(PRICES).exists());
        prices(&mut did, &repo.path().join(PRICES)).unwrap();
        assert_eq!(std::fs::read_to_string(place.path().join(PRICES)).unwrap(), "[p]");
        assert!(did.made.contains(&PRICES.to_owned()), "{did:?}");
    }

    #[test]
    fn what_is_there_stays() {
        let (place, repo) = (tempfile::tempdir().unwrap(), repo());
        let write = |path: &str, text: &str| std::fs::write(place.path().join(path), text).unwrap();
        write("lab.toml", "site = \"here\"");
        write("prices.toml", "[mine]");
        write(".gitignore", "*.log\ndata");
        std::fs::create_dir(place.path().join("suites")).unwrap();
        write("suites/B01.toml", "mine");
        init(place.path(), Some(repo.path()), false).unwrap();
        let read = |path: &str| std::fs::read_to_string(place.path().join(path)).unwrap();
        assert_eq!((read("lab.toml").as_str(), read("suites/B01.toml").as_str()), ("site = \"here\"", "mine"));
        assert_eq!(read("prices.toml"), "[mine]");
        assert_eq!(read(".gitignore"), "*.log\ndata\n/private\n*.local.*\n");
        let again = init(place.path(), Some(repo.path()), false).unwrap();
        assert_eq!(again.made, ["0 files in suites/", "0 files in experiments/", "0 files in fixtures/"]);
    }

    #[test]
    fn the_tasks_can_stay_where_they_are() {
        let (place, repo) = (tempfile::tempdir().unwrap(), repo());
        init(place.path(), Some(repo.path()), true).unwrap();
        assert!(!place.path().join("fixtures/EP-01").exists());
        let lab = Lab::open(place.path()).unwrap();
        assert_eq!(lab.fixtures()[1], repo.path().canonicalize().unwrap().join("fixtures"));
        assert_eq!(repository(&[repo.path().join("crates/cc-lab/src")]).unwrap(), repo.path());
    }
}
