//! What a result depends on.

use crate::files::{Found, Patterns, in_parallel, output, sha_of};
use crate::{process, rust as of_rust, tools};
use anyhow::{Context, Result, bail};
use lab_core::folder::Mark;
use lab_core::private::{Sealer, sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The version of the keys. Whoever changes what is in one changes this too.
const FORMAT: &str = "3";

/// Every command gets these if they are set, and they are in the key.
const EVERYBODY: [&str; 26] = [
    "PATH",
    "HOME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
    "SOURCE_DATE_EPOCH",
    "CC",
    "CXX",
    "AR",
    "LD",
    "CPPFLAGS",
    "CFLAGS",
    "CXXFLAGS",
    "LDFLAGS",
    "SDKROOT",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
    "PKG_CONFIG",
    "PKG_CONFIG_PATH",
    "PKG_CONFIG_LIBDIR",
    "PKG_CONFIG_SYSROOT_DIR",
    "LIBRARY_PATH",
    "CPATH",
    "NODE_ENV",
    "PYTHONPATH",
];

/// Every command gets these too, and they do not change what it makes: only where it works and how fast.
const PLACES: [&str; 11] = [
    "TMPDIR",
    "USER",
    "LOGNAME",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "CARGO_TARGET_DIR",
    "CARGO_BUILD_BUILD_DIR",
    "CARGO_BUILD_JOBS",
    "CARGO_MAKEFLAGS",
    "MAKEFLAGS",
    "RUST_BACKTRACE",
];

/// What Cargo and rustc look at, by the table of fingerprints of Cargo.
const RUST: [&str; 13] = [
    "RUSTUP_TOOLCHAIN",
    "RUSTC",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTDOC",
    "RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "RUSTDOCFLAGS",
    "CARGO_ENCODED_RUSTDOCFLAGS",
    "CARGO_INCREMENTAL",
    "RUSTC_BOOTSTRAP",
    "CARGO_NET_OFFLINE",
    "CARGO_UNSTABLE_BUILD_STD",
];

/// And whatever begins with these.
const RUST_BEGINS: [&str; 4] = ["CARGO_BUILD_", "CARGO_PROFILE_", "CARGO_TARGET_", "CARGO_FEATURE_"];

/// The files that say which version of each dependency there is.
const LOCKS: [&str; 16] = [
    "Cargo.lock",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lock",
    "bun.lockb",
    "deno.lock",
    "uv.lock",
    "poetry.lock",
    "Pipfile.lock",
    "Gemfile.lock",
    "composer.lock",
    "go.sum",
    "Package.resolved",
    "flake.lock",
];

/// What somebody wants to run, and what they say of it.
#[derive(Debug, Clone, Default)]
pub struct Ask {
    /// Where it runs.
    pub folder: PathBuf,
    /// The program and its arguments, without any shell in between.
    pub command: Vec<String>,
    /// The files that it reads, as patterns. See [`crate::files::Patterns`].
    pub inputs: Vec<String>,
    /// What it makes: files or folders.
    pub outputs: Vec<String>,
    /// Programs that take part, apart from the first word of the command.
    pub tools: Vec<String>,
    /// More variables that it gets.
    pub env: Vec<String>,
    /// Whether the content of the inputs is enough, whatever the commit is. By default another commit is another key.
    pub any_commit: bool,
    /// Whether what it makes does not have the path of the folder inside, so that other worktrees can use it.
    pub any_folder: bool,
}

/// What a result depends on: each part by its name, with a value or its fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// The name of the key.
    pub id: String,
    /// The parts.
    pub parts: BTreeMap<String, String>,
    /// The same command in the same folder, whatever the rest is. To say later what changed.
    pub question: String,
}

/// Everything as it was at one moment.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// The key.
    pub key: Key,
    /// The variables that the command gets.
    pub env: BTreeMap<String, OsString>,
    /// The program of the command.
    pub program: PathBuf,
    /// What its files are like, to see whether somebody touches them.
    marks: Vec<(String, Mark)>,
    /// What whoever asks should know, such as a pattern that no file has.
    pub warnings: Vec<String>,
    pub(crate) outputs: Vec<String>,
}

impl Snapshot {
    /// What is not as it was in `before`. Also a file that somebody changed and put back.
    pub fn since(&self, before: &Self) -> Vec<String> {
        let mut all = changes(&before.key.parts, &self.key.parts);
        if all.is_empty() {
            let touched = self.marks.iter().zip(&before.marks).filter(|(new, old)| new != old);
            all.extend(touched.map(|((path, _), _)| format!("somebody touched {path}")));
        }
        all
    }
}

/// What is not the same in two keys, in words.
pub fn changes(before: &BTreeMap<String, String>, after: &BTreeMap<String, String>) -> Vec<String> {
    let names: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    let say = |name: &String| match (before.get(name), after.get(name)) {
        (Some(old), Some(new)) if old == new => None,
        (Some(_), Some(_)) => Some(format!("{name} changed")),
        (None, _) => Some(format!("{name} is new")),
        (_, None) => Some(format!("{name} is not there any more")),
    };
    names.into_iter().filter_map(say).collect()
}

impl Ask {
    /// Looks at everything that the result depends on.
    pub fn snapshot(&self, sealer: &Sealer) -> Result<Snapshot> {
        let Some(first) = self.command.first() else { bail!("there is no command") };
        let folder = std::fs::canonicalize(&self.folder).with_context(|| self.folder.display().to_string())?;
        let patterns = Patterns::new(&self.inputs)?;
        let outputs = self.outputs.iter().map(|said| output(said)).collect::<Result<BTreeSet<_>>>()?;
        for made in &outputs {
            // What a command makes cannot be what it reads: its second run would never be like the first.
            if patterns.takes(made) || patterns.takes(&format!("{made}/x")) {
                bail!("`{made}` is an input and an output: leave it out of the inputs with --input '!{made}'");
            }
        }

        let rust = self.tools.iter().chain([first]).any(|name| {
            let name = Path::new(name).file_name().and_then(|name| name.to_str()).unwrap_or_default();
            name == "cargo" || name == "rustc" || name.starts_with("cargo-")
        });
        let (env, named) = self.environment(rust)?;
        let path = env.get("PATH");
        let program = tools::find(first, &folder, path)?;

        let mut parts = BTreeMap::new();
        let mut put = |name: String, value: String| parts.insert(name, value);
        put("format".into(), FORMAT.into());
        let system = rustix::system::uname();
        let system = [system.sysname(), system.release(), system.machine()].map(|one| one.to_string_lossy());
        put("system".into(), system.join(" "));
        let command = serde_json::to_vec(&self.command)?;
        put("command".into(), sealer.fingerprint(&command));
        put("patterns".into(), sha256(&serde_json::to_vec(&self.inputs)?));
        put("outputs".into(), sha256(&serde_json::to_vec(&outputs)?));
        for name in named {
            // A variable can have a secret, so only its fingerprint is written.
            let value = env.get(&name).map(|value| sealer.fingerprint(value.as_encoded_bytes()));
            put(format!("variable {name}"), value.unwrap_or_else(|| "not set".to_owned()));
        }

        let git = Git::of(&folder, path)?;
        let place = match &git {
            Some(git) => folder.strip_prefix(&git.top).unwrap_or(&folder).to_path_buf(),
            None => folder.clone(),
        };
        let place = if self.any_folder { &place } else { &folder };
        put("folder".into(), sha256(place.as_os_str().as_encoded_bytes()));
        if !self.any_commit {
            let say = |one: fn(&Git) -> &String| git.as_ref().map_or_else(|| "none".to_owned(), |git| one(git).clone());
            put("commit".into(), say(|git| &git.commit));
            put("tree".into(), say(|git| &git.tree));
        }

        let mut read = vec![("program".to_owned(), program.clone())];
        for name in &self.tools {
            read.push((format!("tool {name}"), tools::find(name, &folder, path)?));
        }
        let around = surroundings(&folder, git.as_ref().map(|git| git.top.as_path()), rust, &env);
        let mut asked: BTreeMap<String, PathBuf> =
            read[1..].iter().zip(&self.tools).map(|((_, file), name)| (name.clone(), file.clone())).collect();
        let mut unnamed = Vec::new();
        if rust {
            let is = |(_, file): &(&str, &Path)| {
                file.file_name().is_some_and(|name| name == "config.toml" || name == "config")
            };
            let configurations: Vec<_> =
                around.iter().map(|(name, file)| (name.as_str(), file.as_path())).filter(is).collect();
            for (name, file) in of_rust::programs(&self.command, &folder, &env, &configurations) {
                match file {
                    None => _ = put(name, "not there".into()),
                    Some(file) => unnamed.push((name, file)),
                }
            }
            // Nobody named them, so they are not started: a script can do anything, also when asked for its version.
            let system = unnamed.iter().filter(|(_, file)| tools::of_the_system(file));
            asked.extend(system.map(|(_, file)| (file.display().to_string(), file.clone())));
            for name in ["cargo", "rustc"] {
                asked.extend(tools::find(name, &folder, path).map(|file| (name.to_owned(), file)));
            }
            if cfg!(target_os = "macos") {
                put("SDK".into(), of_rust::sdk(&env, Path::new("/")));
            }
        }
        read.extend(around);
        for ((name, _), sha) in read.iter().zip(in_parallel(&read, |(_, file)| sha_of(file))?) {
            put(name.clone(), sha);
        }
        let top = git.as_ref().map_or(folder.as_path(), |git| git.top.as_path());
        for ((name, file), sha) in unnamed.iter().zip(in_parallel(&unnamed, |(_, file)| sha_of(file))?) {
            // Where it really is says something too: what a program needs is often next to it. In the repository it is by
            // its place there, so that another worktree has the same.
            let real = std::fs::canonicalize(file).with_context(|| file.display().to_string())?;
            let place = real.strip_prefix(top).unwrap_or(&real);
            put(name.clone(), sha256(&[place.as_os_str().as_encoded_bytes(), sha.as_bytes()].join(&0)));
        }

        for (name, says) in versions(&asked, &folder, &env) {
            let needed = self.tools.iter().any(|tool| tool == name) || ["cargo", "rustc"].contains(&name);
            // Of a compiler of the system there is its file too, and that has to be enough.
            let says = says.or_else(|why| if needed { Err(why) } else { Ok("it does not say".to_owned()) })?;
            put(format!("version of {name}"), says);
        }

        let Found { files, empty } = patterns.read(&folder)?;
        let mut warnings: Vec<_> = empty.iter().map(|said| format!("no file is like the input `{said}`")).collect();
        if self.inputs.is_empty() {
            warnings.push("nobody said which files it reads (--input), so a change in them is not seen".to_owned());
        }
        let mut marks = Vec::with_capacity(files.len());
        for file in files {
            let mut value = file.sha;
            if file.executable {
                value.push_str(" executable");
            }
            if let Some(target) = file.link {
                value.push_str(&format!(" link {}", sha256(target.as_bytes())));
            }
            put(format!("input {}", file.path), value);
            marks.push((file.path, file.mark));
        }

        let question = sha256(&[&command, folder.as_os_str().as_encoded_bytes()].join(&0));
        let id = name_of(&parts);
        let outputs = outputs.into_iter().collect();
        Ok(Snapshot { key: Key { id, parts, question }, env, program, marks, warnings, outputs })
    }

    /// The variables that the command gets, and the names of those that are in the key.
    fn environment(&self, rust: bool) -> Result<(BTreeMap<String, OsString>, BTreeSet<String>)> {
        let mut named = BTreeSet::new();
        for name in &self.env {
            if name.is_empty() || name.contains(['=', '\0']) {
                bail!("--env takes the name of a variable, and `{name}` is not one");
            }
            named.insert(name.clone());
        }
        let mut env = BTreeMap::new();
        for (name, value) in std::env::vars_os() {
            let Ok(name) = name.into_string() else { continue };
            let place = PLACES.contains(&name.as_str()) && !named.contains(&name);
            let of_rust = RUST.contains(&name.as_str()) || RUST_BEGINS.iter().any(|begins| name.starts_with(begins));
            if place {
                env.insert(name, value);
            } else if named.contains(&name) || EVERYBODY.contains(&name.as_str()) || (rust && of_rust) {
                named.insert(name.clone());
                env.insert(name, value);
            }
        }
        Ok((env, named))
    }
}

/// The name of a key. Each word goes with its length, so that no two different keys say the same.
fn name_of(parts: &BTreeMap<String, String>) -> String {
    let mut all = Vec::new();
    for word in parts.iter().flat_map(|(name, value)| [name, value]) {
        all.extend((word.len() as u64).to_le_bytes());
        all.extend(word.as_bytes());
    }
    sha256(&all)
}

/// The files that change the result without anybody naming them: lock files, and the configuration of Cargo.
fn surroundings(
    folder: &Path,
    top: Option<&Path>,
    rust: bool,
    env: &BTreeMap<String, OsString>,
) -> Vec<(String, PathBuf)> {
    let mut all = Vec::new();
    let mut add = |what: &str, file: PathBuf| {
        if file.is_file() {
            // By how far up it is, and not by its path, so that another worktree has the same.
            let up = folder.ancestors().position(|one| file.starts_with(one)).unwrap_or(0);
            let name = folder.ancestors().nth(up).and_then(|one| file.strip_prefix(one).ok()).unwrap_or(&file);
            all.push((format!("{what} {}{}", "../".repeat(up), name.display()), file));
        }
    };
    let top = top.unwrap_or(folder);
    for at in folder.ancestors().take_while(|at| at.starts_with(top)) {
        for name in LOCKS {
            add("lock", at.join(name));
        }
    }
    if rust {
        for at in folder.ancestors() {
            for name in ["rust-toolchain.toml", "rust-toolchain", ".cargo/config.toml", ".cargo/config"] {
                add("configuration", at.join(name));
            }
            if at.starts_with(top) {
                add("configuration", at.join("Cargo.toml"));
            }
        }
        let home = env.get("CARGO_HOME").map(PathBuf::from);
        let home = home.or_else(|| env.get("HOME").map(|home| Path::new(home).join(".cargo")));
        for name in ["config.toml", "config"] {
            // It can be one of the folders above, and then it is already there.
            if let Some(file) = home.as_ref().map(|home| home.join(name)).filter(|file| file.is_file()) {
                all.push((format!("configuration of the user {name}"), file));
            }
        }
    }
    all
}

/// Asks all of them at the same time: each one is a program that has to start.
fn versions<'a>(
    programs: &'a BTreeMap<String, PathBuf>,
    folder: &Path,
    env: &BTreeMap<String, OsString>,
) -> Vec<(&'a str, Result<String>)> {
    let ask = |name, file: &Path| tools::says(name, file, folder, env);
    std::thread::scope(|scope| {
        let start = |(name, file): (&'a String, &'a PathBuf)| (name.as_str(), scope.spawn(move || ask(name, file)));
        let all: Vec<_> = programs.iter().map(start).collect();
        let join = |thread: std::thread::ScopedJoinHandle<'_, _>| {
            thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        };
        all.into_iter().map(|(name, thread)| (name, join(thread))).collect()
    })
}

/// Where the repository is and what is checked out.
struct Git {
    top: PathBuf,
    commit: String,
    tree: String,
}

impl Git {
    /// Nothing if the folder is not in a repository.
    fn of(folder: &Path, path: Option<&OsString>) -> Result<Option<Self>> {
        if !folder.ancestors().any(|at| at.join(".git").exists()) {
            return Ok(None);
        }
        let program = tools::find("git", folder, path).context("the folder is in a Git repository")?;
        let ask = |what: &[&str]| -> Result<(bool, String, String)> {
            let mut git = Command::new(&program);
            // Without the variables that a hook of Git has: they talk of another repository.
            git.arg("rev-parse").args(what).current_dir(folder).env_clear().env("GIT_OPTIONAL_LOCKS", "0");
            for name in ["PATH", "HOME", "XDG_CONFIG_HOME"] {
                if let Some(value) = std::env::var_os(name) {
                    git.env(name, value);
                }
            }
            let ended = process::ask(&mut git, Duration::from_secs(20)).context("git does not start")?;
            let text = |side: process::Said| String::from_utf8_lossy(&side.bytes).into_owned();
            Ok((ended.code() == 0, text(ended.stdout), text(ended.stderr)))
        };
        let (fine, said, _) = ask(&["--show-toplevel", "HEAD^{commit}", "HEAD^{tree}"])?;
        if let (true, [top, commit, tree]) = (fine, said.lines().collect::<Vec<_>>().as_slice()) {
            let top = PathBuf::from(top);
            return Ok(Some(Self { top, commit: (*commit).to_owned(), tree: (*tree).to_owned() }));
        }
        // A repository without any commit is one.
        let (fine, said, why) = ask(&["--show-toplevel"])?;
        if !fine {
            bail!("git does not say what is checked out: {}", lab_core::private::scrub(why.trim()));
        }
        let none = || "none yet".to_owned();
        Ok(Some(Self { top: PathBuf::from(said.trim_end_matches('\n')), commit: none(), tree: none() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_different_keys_never_say_the_same() {
        let of = |parts: &[(&str, &str)]| {
            name_of(&parts.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect())
        };
        assert_ne!(of(&[("a", "bc")]), of(&[("ab", "c")]));
        assert_ne!(of(&[("a", "b"), ("c", "d")]), of(&[("a", "bcd")]));
        assert_eq!(of(&[("a", "b"), ("c", "d")]), of(&[("c", "d"), ("a", "b")]));
    }

    #[test]
    fn changes_are_said_in_words() {
        let of = |parts: &[(&str, &str)]| -> BTreeMap<String, String> {
            parts.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
        };
        let before = of(&[("commit", "1"), ("input a", "1"), ("input b", "1")]);
        let after = of(&[("commit", "1"), ("input b", "2"), ("input c", "1")]);
        assert_eq!(changes(&before, &after), ["input a is not there any more", "input b changed", "input c is new"]);
    }

    #[test]
    fn what_is_an_input_cannot_be_an_output() {
        let folder = tempfile::tempdir().unwrap();
        let ask = |inputs: &[&str]| Ask {
            folder: folder.path().to_owned(),
            command: vec!["true".into()],
            inputs: inputs.iter().map(|one| (*one).to_owned()).collect(),
            outputs: vec!["out".into()],
            ..Default::default()
        };
        let sealer = Sealer::new([1; 32]);
        assert!(ask(&["**"]).snapshot(&sealer).unwrap_err().to_string().contains("an input and an output"));
        assert!(ask(&["out/*.txt", "src"]).snapshot(&sealer).is_ok());
        assert!(ask(&["**", "!out"]).snapshot(&sealer).is_ok());
    }
}
