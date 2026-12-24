//! Which packages a change can break.
//!
//! Those that it touches, those that use them, and so on, by the graph of Cargo. What is of no package and could change
//! everything, such as `Cargo.lock`, breaks everything. It is better to test too much than to miss something: this is
//! for while somebody works, and before putting it together there is `--all`.

use anyhow::{Context, Result, bail};
use cc_host::measure;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// How long Git and Cargo may take to answer.
const LIMIT: Duration = Duration::from_secs(120);

/// What a change can break.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Affected {
    /// What it was compared with. Nothing if everything was asked for.
    pub base: Option<String>,
    /// Whether it is everything.
    pub everything: bool,
    /// Why it is everything, if a change did it.
    pub because: Option<String>,
    /// The packages that the change touches.
    pub touched: Vec<String>,
    /// These and those that use them.
    pub packages: Vec<String>,
    /// What to run, in this order.
    pub commands: Vec<Vec<String>>,
}

/// A package of the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Package {
    name: String,
    folder: PathBuf,
    /// The packages of the workspace that it uses, also only for its tests or to be built.
    uses: BTreeSet<String>,
    /// Whether it has a library, which can have examples in its comments.
    library: bool,
}

/// What the work in `folder` can break, against where it left `base`. With `all`, everything.
pub fn affected(folder: &Path, base: &str, all: bool) -> Result<Affected> {
    let (root, packages) = metadata(folder)?;
    if all {
        return Ok(answer(None, None, &packages, BTreeSet::new(), true));
    }
    if base.starts_with('-') {
        bail!("`{base}` is not a revision");
    }
    let left = git(&root, &["merge-base", "--end-of-options", base, "HEAD"])
        .with_context(|| format!("where this work left `{base}`"))?;
    let left = left.trim();
    // Relative to the workspace, which can be a folder inside of the repository. What was moved is in both places.
    let mut files = lines(&git(&root, &["diff", "--name-only", "--no-renames", "--relative", "-z", left])?);
    files.extend(lines(&git(&root, &["ls-files", "--others", "--exclude-standard", "-z"])?));
    // What is outside of the workspace and in the repository can still be of it, by a path that goes up.
    let inside = git(&root, &["rev-parse", "--show-prefix"])?;
    if !inside.trim().is_empty() {
        let whole = lines(&git(&root, &["diff", "--name-only", "--no-renames", "-z", left])?);
        files
            .extend(whole.into_iter().filter(|file| !file.starts_with(inside.trim())).map(|file| format!("../{file}")));
    }
    let mentions = |name: &str| -> Result<Vec<String>> {
        let found = output(&root, "git", &["grep", "-l", "-z", "-F", "-e", name, "--", "*.rs", "*.toml"])?;
        match found.exit_code {
            Some(0) => Ok(lines(&String::from_utf8_lossy(&found.stdout))),
            // Nobody.
            Some(1) => Ok(Vec::new()),
            _ => bail!("git grep: {}", String::from_utf8_lossy(&found.stderr).trim()),
        }
    };
    let (touched, because) = touched(&files, &packages, &root, mentions)?;
    let everything = because.is_some();
    Ok(answer(Some(left.to_owned()), because, &packages, touched, everything))
}

/// The packages that these files are of. If one of them could be of everybody, which one.
fn touched(
    files: &[String],
    packages: &[Package],
    root: &Path,
    mentions: impl Fn(&str) -> Result<Vec<String>>,
) -> Result<(BTreeSet<String>, Option<String>)> {
    // The deepest folder wins, because a package can be inside of another one.
    let owner = |file: &str| {
        let path = root.join(file);
        packages
            .iter()
            .filter(|package| path.starts_with(&package.folder) && package.folder != root)
            .max_by_key(|package| package.folder.components().count())
            .map(|package| package.name.clone())
    };
    let at_root = packages.iter().find(|package| package.folder == root);
    let mut touched = BTreeSet::new();
    for file in files {
        if let Some(name) = owner(file) {
            touched.insert(name);
            continue;
        }
        // The package at the root has its sources there, next to what is of everybody.
        if let Some(package) = at_root
            && ["src/", "tests/", "examples/", "benches/"].iter().any(|start| file.starts_with(start))
        {
            touched.insert(package.name.clone());
            continue;
        }
        if !is_text(file) {
            return Ok((touched, Some(file.clone())));
        }
        // A text can be inside of a program too, and then the program says its name.
        let name = Path::new(file).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        for whoever in mentions(&name)? {
            match owner(&whoever).or_else(|| at_root.map(|package| package.name.clone())) {
                Some(name) => _ = touched.insert(name),
                None => return Ok((touched, Some(file.clone()))),
            }
        }
    }
    Ok((touched, None))
}

/// What people read, and no build does unless it says so.
fn is_text(file: &str) -> bool {
    let path = Path::new(file);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let ends = path.extension().is_some_and(|end| {
        ["md", "txt", "png", "jpg", "jpeg", "gif", "svg", "webp", "pdf"].iter().any(|one| end.eq_ignore_ascii_case(one))
    });
    let starts = ["LICENSE", "NOTICE", ".gitignore", ".gitattributes", ".editorconfig", "CODEOWNERS"];
    ends || file.starts_with(".github/") || starts.iter().any(|start| name.starts_with(start))
}

fn answer(
    base: Option<String>,
    because: Option<String>,
    packages: &[Package],
    touched: BTreeSet<String>,
    everything: bool,
) -> Affected {
    let reached =
        if everything { packages.iter().map(|one| one.name.clone()).collect() } else { users(packages, &touched) };
    let mut commands = Vec::new();
    let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
    let library = |name: &String| packages.iter().any(|one| one.name == *name && one.library);
    if everything {
        commands.push(words("cargo fmt --all --check"));
        commands.push(words("cargo clippy --workspace --all-targets -- -D warnings"));
        commands.push(words("cargo nextest run --workspace --no-fail-fast"));
        if reached.iter().any(library) {
            commands.push(words("cargo test --workspace --doc"));
        }
    } else if !reached.is_empty() {
        let these = |start: &str, names: &mut dyn Iterator<Item = &String>| {
            let mut command = words(start);
            names.for_each(|name| command.extend(["-p".to_owned(), name.clone()]));
            command
        };
        commands.push(these("cargo nextest run", &mut reached.iter()));
        if reached.iter().any(library) {
            // Nextest does not run the examples of the comments.
            commands.push(these("cargo test --doc", &mut reached.iter().filter(|name| library(name))));
        }
    }
    Affected {
        base,
        everything,
        because,
        touched: touched.into_iter().collect(),
        packages: reached.into_iter().collect(),
        commands,
    }
}

/// These, those that use one of them, those that use those, and so on.
fn users(packages: &[Package], touched: &BTreeSet<String>) -> BTreeSet<String> {
    let mut reached = touched.clone();
    loop {
        let more: Vec<_> = packages
            .iter()
            .filter(|one| !reached.contains(&one.name) && !one.uses.is_disjoint(&reached))
            .map(|one| one.name.clone())
            .collect();
        if more.is_empty() {
            return reached;
        }
        reached.extend(more);
    }
}

fn metadata(folder: &Path) -> Result<(PathBuf, Vec<Package>)> {
    #[derive(Deserialize)]
    struct Metadata {
        packages: Vec<One>,
        workspace_root: PathBuf,
    }
    #[derive(Deserialize)]
    struct One {
        name: String,
        manifest_path: PathBuf,
        dependencies: Vec<Dependency>,
        targets: Vec<Target>,
    }
    #[derive(Deserialize)]
    struct Dependency {
        path: Option<PathBuf>,
    }
    #[derive(Deserialize)]
    struct Target {
        doctest: Option<bool>,
    }
    let text = said(folder, "cargo", &["metadata", "--format-version", "1", "--no-deps", "--quiet"])?;
    let all: Metadata = serde_json::from_str(&text).context("what cargo metadata says")?;
    let folder = |one: &One| one.manifest_path.parent().map(Path::to_owned).unwrap_or_default();
    // By folder, because a package can have another name where it is used.
    let names: BTreeMap<PathBuf, String> = all.packages.iter().map(|one| (folder(one), one.name.clone())).collect();
    let packages = all
        .packages
        .iter()
        .map(|one| Package {
            name: one.name.clone(),
            folder: folder(one),
            uses: one.dependencies.iter().filter_map(|used| names.get(used.path.as_ref()?).cloned()).collect(),
            library: one.targets.iter().any(|target| target.doctest == Some(true)),
        })
        .collect();
    Ok((all.workspace_root, packages))
}

fn output(folder: &Path, program: &str, arguments: &[&str]) -> Result<cc_host::Finished> {
    let mut command = Command::new(program);
    command.args(arguments).current_dir(folder);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // It is somebody else's work: nothing is written, not even to be faster the next time.
    command.env("GIT_OPTIONAL_LOCKS", "0");
    measure(command, Some(LIMIT)).with_context(|| program.to_owned())
}

/// What a program says, if it ends well.
fn said(folder: &Path, program: &str, arguments: &[&str]) -> Result<String> {
    let finished = output(folder, program, arguments)?;
    if let Some(problem) = finished.problem() {
        let why = String::from_utf8_lossy(&finished.stderr);
        bail!("{program} {} {problem}: {}", arguments.first().unwrap_or(&""), why.trim());
    }
    Ok(String::from_utf8_lossy(&finished.stdout).into_owned())
}

fn git(folder: &Path, arguments: &[&str]) -> Result<String> {
    said(folder, "git", arguments)
}

/// Names with a zero in between, because a name can have anything else.
fn lines(text: &str) -> Vec<String> {
    text.split('\0').filter(|name| !name.is_empty()).map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(name: &str, uses: &[&str]) -> Package {
        Package {
            name: name.into(),
            folder: Path::new("/w/crates").join(name),
            uses: uses.iter().map(|one| (*one).to_owned()).collect(),
            library: name != "app",
        }
    }

    fn all() -> Vec<Package> {
        vec![package("core", &[]), package("a", &["core"]), package("app", &["a"]), package("alone", &[])]
    }

    fn of(files: &[&str]) -> Affected {
        let files: Vec<_> = files.iter().map(|file| (*file).to_owned()).collect();
        let mentions =
            |name: &str| Ok(if name == "guide.md" { vec!["crates/alone/src/lib.rs".to_owned()] } else { Vec::new() });
        let (touched, because) = touched(&files, &all(), Path::new("/w"), mentions).unwrap();
        let everything = because.is_some();
        answer(None, because, &all(), touched, everything)
    }

    #[test]
    fn whoever_uses_it_too() {
        assert_eq!(of(&["crates/core/src/lib.rs"]).packages, ["a", "app", "core"]);
        let app = of(&["crates/app/src/main.rs"]);
        assert_eq!(app.packages, ["app"]);
        assert_eq!(app.commands, [["cargo", "nextest", "run", "-p", "app"]]);
        assert_eq!(of(&["crates/alone/x", "crates/app/y"]).commands[1], ["cargo", "test", "--doc", "-p", "alone"]);
    }

    #[test]
    fn what_is_of_everybody_is_everything() {
        for file in
            ["Cargo.lock", "Cargo.toml", ".cargo/config.toml", "rust-toolchain.toml", "data/x.json", "crates/gone/x"]
        {
            let found = of(&["crates/app/src/main.rs", file]);
            assert!(found.everything && found.packages.len() == 4, "{file}: {found:?}");
            assert_eq!(found.because.as_deref(), Some(file));
            assert!(found.commands.concat().contains(&"--workspace".to_owned()));
        }
    }

    #[test]
    fn a_text_is_of_whoever_says_its_name() {
        let nobody = of(&["README.md", ".github/workflows/x.yml"]);
        assert!(nobody.packages.is_empty() && nobody.commands.is_empty(), "{nobody:?}");
        assert_eq!(of(&["docs/guide.md"]).packages, ["alone"]);
    }

    #[test]
    fn a_circle_of_tests_has_an_end() {
        let packages = [package("x", &["y"]), package("y", &["x"])];
        assert_eq!(users(&packages, &BTreeSet::from(["x".to_owned()])).len(), 2);
    }
}
