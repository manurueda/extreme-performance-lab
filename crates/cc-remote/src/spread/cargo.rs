//! What Cargo says of a workspace and of what it makes, and which files go to another machine.

use anyhow::{Context, Result, bail};
use cc_cache::files::{Input, Patterns};
use cc_cache::process::{self, Limits, Watch};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// What to build, in the words of Cargo.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct Select {
    /// Only this package. All of the workspace if nobody says
    #[arg(short, long = "package", value_name = "NAME")]
    pub packages: Vec<String>,
    /// Build as for a release
    #[arg(long, conflicts_with = "profile")]
    pub release: bool,
    /// A profile of Cargo
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,
    /// Features to turn on
    #[arg(long, value_name = "LIST", value_delimiter = ',')]
    pub features: Vec<String>,
    /// Turn all of them on
    #[arg(long)]
    pub all_features: bool,
    /// Leave out those that are on by default
    #[arg(long)]
    pub no_default_features: bool,
    /// Cargo asks nobody outside, here or there
    #[arg(long)]
    pub offline: bool,
}

impl Select {
    /// The profile that they name.
    pub fn profile(&self) -> Option<&str> {
        if self.release { Some("release") } else { self.profile.as_deref() }
    }

    /// The arguments that do not say which package. nextest calls the profile in another way, because it has its own.
    pub(crate) fn how(&self, profile: &str) -> Vec<String> {
        let mut all = vec!["--locked".to_owned()];
        // `cargo test` has one of its own if nobody says, so then we do not say it either.
        if let Some(name) = self.profile() {
            all.extend([profile.to_owned(), name.to_owned()]);
        }
        if !self.features.is_empty() {
            all.extend(["--features".to_owned(), self.features.join(",")]);
        }
        for (said, word) in [
            (self.all_features, "--all-features"),
            (self.no_default_features, "--no-default-features"),
            (self.offline, "--offline"),
        ] {
            if said {
                all.push(word.to_owned());
            }
        }
        all
    }

    /// The arguments that say which packages.
    pub(crate) fn which(&self) -> Vec<String> {
        if self.packages.is_empty() {
            return vec!["--workspace".to_owned()];
        }
        self.packages.iter().flat_map(|name| ["--package".to_owned(), name.clone()]).collect()
    }
}

/// A workspace, as `cargo metadata` tells it.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Workspace {
    pub packages: Vec<Package>,
    pub workspace_root: PathBuf,
    pub target_directory: PathBuf,
    /// Where Cargo has what nobody else needs. Only a new one says it.
    #[serde(default)]
    pub build_directory: Option<PathBuf>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Package {
    pub id: String,
    pub name: String,
    pub version: String,
    pub manifest_path: PathBuf,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    pub targets: Vec<Target>,
    #[serde(default)]
    pub features: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Dependency {
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct Target {
    pub name: String,
    pub kind: Vec<String>,
    #[serde(default)]
    pub test: bool,
    #[serde(default, rename = "required-features")]
    pub required_features: Vec<String>,
}

impl Target {
    pub fn is(&self, kind: &str) -> bool {
        self.kind.iter().any(|one| one == kind)
    }
}

impl Package {
    /// The folder where it is.
    pub fn folder(&self) -> &Path {
        self.manifest_path.parent().unwrap_or(Path::new("/"))
    }

    /// Features that a target needs and nobody has turned on.
    pub fn lacks(&self, target: &Target, select: &Select) -> Vec<String> {
        if select.all_features {
            return Vec::new();
        }
        let mut on = BTreeSet::new();
        let mut next: Vec<String> = select
            .features
            .iter()
            .map(|one| one.strip_prefix(&format!("{}/", self.name)).unwrap_or(one).to_owned())
            .collect();
        if !select.no_default_features {
            next.push("default".to_owned());
        }
        while let Some(one) = next.pop() {
            if on.insert(one.clone()) {
                next.extend(self.features.get(&one).into_iter().flatten().cloned());
            }
        }
        target.required_features.iter().filter(|one| !on.contains(*one)).cloned().collect()
    }
}

/// Runs something that has to end well, and gives its standard output. What it tells a person goes to them.
pub(crate) fn hear(command: &mut Command, time: Duration, live: bool) -> Result<(Vec<u8>, f64)> {
    let what = command.get_args().next().map(|one| one.to_string_lossy().into_owned()).unwrap_or_default();
    let what = format!("{} {what}", command.get_program().to_string_lossy());
    let (mut nobody, mut person, mut deaf) = (std::io::sink(), std::io::stderr(), std::io::sink());
    let stderr: &mut dyn std::io::Write = if live { &mut person } else { &mut deaf };
    let mut watch = Watch { stdout: &mut nobody, stderr };
    let ended = process::run(command, Limits { time: Some(time), said: 256 << 20 }, &mut watch)
        .with_context(|| format!("`{what}` does not start"))?;
    if ended.late {
        bail!("`{what}` did not end in its time");
    }
    if ended.code() != 0 {
        let said = super::work::end_of(&String::from_utf8_lossy(&ended.stderr.bytes), 30);
        bail!("`{what}` ended with {}{}", ended.code(), if live { String::new() } else { format!(": {said}") });
    }
    if !ended.stdout.whole {
        bail!("`{what}` says too much");
    }
    Ok((ended.stdout.bytes, ended.took.as_secs_f64() * 1000.0))
}

impl Workspace {
    /// The one of this folder.
    pub fn find(folder: &Path) -> Result<Self> {
        let mut command = Command::new("cargo");
        command.args(["metadata", "--format-version", "1", "--no-deps"]).current_dir(folder);
        let (said, _) = hear(&mut command, Duration::from_secs(120), false)?;
        serde_json::from_slice(&said).context("cargo metadata")
    }

    /// The packages that somebody means.
    pub fn chosen(&self, select: &Select) -> Result<Vec<&Package>> {
        for name in &select.packages {
            if !self.packages.iter().any(|one| one.name == *name) {
                bail!("the workspace has no package `{name}`");
            }
        }
        let named = |one: &&Package| select.packages.is_empty() || select.packages.contains(&one.name);
        Ok(self.packages.iter().filter(named).collect())
    }

    /// Folders of other packages that are not in the workspace. Another machine would not have them.
    pub fn outside(&self) -> BTreeSet<&Path> {
        let paths = self.packages.iter().flat_map(|one| &one.dependencies).filter_map(|one| one.path.as_deref());
        paths.filter(|path| !path.starts_with(&self.workspace_root)).collect()
    }

    /// Which files of the workspace may leave this machine. What Git ignores, what Cargo makes and what somebody says stay
    /// here.
    pub fn leaves(&self, leave_out: &[String]) -> Result<Patterns> {
        let mut patterns = vec![".".to_owned()];
        if let Ok(target) = self.target_directory.strip_prefix(&self.workspace_root) {
            let target = target.to_str().context("the name of the target folder is not text")?;
            patterns.push(format!("!{}", plain(target)));
        }
        patterns.extend(ignored(&self.workspace_root)?.iter().map(|path| format!("!{}", plain(path))));
        patterns.extend(leave_out.iter().map(|one| format!("!{}", one.trim_start_matches('!'))));
        Patterns::new(&patterns)
    }

    /// Reads all that may leave.
    pub fn tree(&self, leave_out: &[String]) -> Result<Vec<Input>> {
        let leaves = self.leaves(leave_out)?;
        self.read(&leaves, &leaves)
    }

    /// Reads files of the workspace, under the name `w/`, to send them. It is an error if one is a link to something that
    /// does not leave.
    pub fn read(&self, patterns: &Patterns, leaves: &Patterns) -> Result<Vec<Input>> {
        let found = patterns
            .read(&self.workspace_root)
            .context("the files of the workspace (here `!x` is said with `--leave-out x`)")?;
        let root = std::fs::canonicalize(&self.workspace_root)?;
        for link in found.files.iter().filter(|file| file.link.is_some()) {
            // It goes as the file that it leads to, so that one has to be free to leave too.
            let path = &link.path;
            let real = std::fs::canonicalize(root.join(path)).with_context(|| path.clone())?;
            let why = match real.strip_prefix(&root) {
                Ok(inside) if inside.to_str().is_some_and(|inside| leaves.takes(inside)) => continue,
                Ok(inside) => format!("{}, which Git ignores or somebody leaves out", inside.display()),
                Err(_) => format!("{}, outside of the workspace", real.display()),
            };
            bail!("{path} is a link to {why}: --leave-out {path} leaves it out too");
        }
        let under = |file: Input| Input { path: format!("w/{}", file.path), ..file };
        Ok(found.files.into_iter().map(under).collect())
    }
}

/// A path as a pattern that only means itself.
fn plain(path: &str) -> String {
    let mut out = String::new();
    for one in path.chars() {
        if "\\*?[]{}!".contains(one) {
            out.push('\\');
        }
        out.push(one);
    }
    out
}

/// What Git ignores in a folder. Nothing if it is not of Git.
fn ignored(folder: &Path) -> Result<Vec<String>> {
    if !folder.ancestors().any(|one| one.join(".git").exists()) {
        return Ok(Vec::new());
    }
    let mut command = Command::new("git");
    command.args(["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"]).current_dir(folder);
    // If nobody can say what is ignored, there can be secrets among it.
    let (said, _) = hear(&mut command, Duration::from_secs(120), false).context("what Git ignores")?;
    let text = String::from_utf8(said).context("Git ignores a file whose name is not text")?;
    let paths = text.split('\0').map(|path| path.trim_end_matches('/'));
    // `./` is the whole folder: then the workspace itself is ignored, and somebody means it all the same.
    Ok(paths.filter(|path| !path.is_empty() && *path != ".").map(str::to_owned).collect())
}

/// A line of `--message-format=json`.
#[derive(Debug, Deserialize)]
struct Message {
    reason: String,
    package_id: Option<String>,
    target: Option<Target>,
    profile: Option<Profile>,
    executable: Option<PathBuf>,
    out_dir: Option<PathBuf>,
    #[serde(default)]
    linked_paths: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Profile {
    test: bool,
}

/// A program that Cargo made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Program {
    pub package: String,
    pub target: Target,
    /// Whether it is made of tests.
    pub test: bool,
    pub path: PathBuf,
}

/// What Cargo made.
#[derive(Debug, Default)]
pub(crate) struct Made {
    /// In the order in which it said so.
    pub programs: Vec<Program>,
    /// For each package with a build script, where that writes.
    pub out_dirs: BTreeMap<String, PathBuf>,
    /// Where the loader has to look for libraries.
    pub libraries: BTreeSet<PathBuf>,
}

/// Reads what Cargo said, a line of JSON each. Other tools can say things in between.
pub(crate) fn made(said: &str) -> Made {
    let mut all = Made::default();
    for line in said.lines().filter(|line| line.starts_with('{')) {
        let Ok(message) = serde_json::from_str::<Message>(line) else { continue };
        let Some(package) = message.package_id else { continue };
        if message.reason == "build-script-executed" {
            for path in message.linked_paths {
                // Such as `native=/usr/lib`.
                all.libraries.insert(path.split_once('=').map_or(path.as_str(), |(_, path)| path).into());
            }
            all.out_dirs.extend(message.out_dir.map(|path| (package, path)));
        } else if message.reason == "compiler-artifact"
            && let (Some(target), Some(profile), Some(path)) = (message.target, message.profile, message.executable)
        {
            all.programs.push(Program { package, target, test: profile.test, path });
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs_are_programs() {
        let said = r#"{"reason":"compiler-artifact","package_id":"p","manifest_path":"/w/Cargo.toml","target":{"kind":["lib"],"crate_types":["lib"],"name":"a","src_path":"/w/src/lib.rs","edition":"2024","doc":true,"doctest":true,"test":true},"profile":{"opt_level":"0","debuginfo":2,"debug_assertions":true,"overflow_checks":true,"test":false},"features":[],"filenames":["/t/liba.rlib"],"executable":null,"fresh":false}
warning: somebody else talks
{"reason":"build-script-executed","package_id":"p","linked_libs":[],"linked_paths":["native=/n","/m"],"cfgs":[],"env":[],"out_dir":"/t/out"}
{"reason":"compiler-artifact","package_id":"p","manifest_path":"/w/Cargo.toml","target":{"kind":["bin"],"crate_types":["bin"],"name":"b","src_path":"/w/src/main.rs","edition":"2024","doc":true,"doctest":false,"test":true},"profile":{"opt_level":"0","debuginfo":2,"debug_assertions":true,"overflow_checks":true,"test":true},"features":[],"filenames":["/t/b-1"],"executable":"/t/b-1","fresh":true}
{"reason":"build-finished","success":true}"#;
        let made = made(said);
        assert_eq!(made.programs.len(), 1);
        assert!(made.programs[0].test && made.programs[0].target.is("bin"));
        assert_eq!(made.out_dirs["p"], Path::new("/t/out"));
        assert_eq!(made.libraries.iter().collect::<Vec<_>>(), [Path::new("/m"), Path::new("/n")]);
    }

    #[test]
    fn features_that_others_turn_on_count() {
        let target =
            Target { name: "b".into(), kind: vec!["bin".into()], test: true, required_features: vec!["cli".into()] };
        let mut package = Package {
            id: "p".into(),
            name: "p".into(),
            version: "1.0.0".into(),
            manifest_path: "/w/Cargo.toml".into(),
            dependencies: vec![],
            targets: vec![],
            features: BTreeMap::from([("full".to_owned(), vec!["cli".to_owned()])]),
        };
        let mut select = Select::default();
        assert_eq!(package.lacks(&target, &select), ["cli"]);
        select.features = vec!["p/full".to_owned()];
        assert!(package.lacks(&target, &select).is_empty());
        select.features.clear();
        package.features.insert("default".to_owned(), vec!["full".to_owned()]);
        assert!(package.lacks(&target, &select).is_empty());
        select.no_default_features = true;
        assert_eq!(package.lacks(&target, &select), ["cli"]);
    }

    #[test]
    fn what_git_ignores_and_what_cargo_makes_stay_here() {
        let place = tempfile::tempdir().unwrap();
        let at = place.path();
        for (path, text) in [
            ("Cargo.toml", ""),
            (".gitignore", "*.secret\n/data [1]/\n"),
            ("a.secret", ""),
            ("data [1]/x", ""),
            ("data 1/x", ""),
            ("target/x", ""),
            ("notes/x", ""),
        ] {
            std::fs::create_dir_all(at.join(path).parent().unwrap()).unwrap();
            std::fs::write(at.join(path), text).unwrap();
        }
        let target_directory = at.join("target");
        let space =
            Workspace { packages: vec![], workspace_root: at.to_owned(), target_directory, build_directory: None };
        let names = |space: &Workspace| -> Vec<String> {
            space.tree(&["notes".to_owned()]).unwrap().into_iter().map(|file| file.path).collect()
        };
        assert_eq!(names(&space).len(), 5);
        assert!(Command::new("git").args(["init", "-q"]).current_dir(at).status().unwrap().success());
        // `[1]` is a class of letters for Git, and so it ignores the other folder.
        assert_eq!(names(&space), ["w/.gitignore", "w/Cargo.toml", "w/data [1]/x"]);
        // A link does not take out what stays.
        let link = |to: &str| {
            let _ = std::fs::remove_file(at.join("link"));
            std::os::unix::fs::symlink(to, at.join("link")).unwrap();
            space.tree(&[]).map(|tree| tree.len()).map_err(|why| why.to_string())
        };
        assert_eq!(link("Cargo.toml"), Ok(5));
        assert!(link("a.secret").unwrap_err().contains("link is a link to a.secret, which Git ignores"));
        let other = tempfile::NamedTempFile::new().unwrap();
        assert!(link(other.path().to_str().unwrap()).unwrap_err().contains("outside of the workspace"));
        // One to a folder on another disk is in nobody's way if Git ignores it.
        let disk = tempfile::tempdir().unwrap();
        assert!(link(disk.path().to_str().unwrap()).unwrap_err().contains("--leave-out"));
        std::fs::write(at.join(".gitignore"), "*.secret\n/link\n").unwrap();
        assert!(names(&space).iter().all(|name| name != "w/link"));
    }
}
