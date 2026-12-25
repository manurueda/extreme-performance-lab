//! What a library is made of: the files that its compiler reads, and the variables that it asks for. And which of them
//! may leave this machine.

use super::rustc::{Library, ROOT};
use anyhow::{Context, Result, bail};
use cc_cache::files::{Input, Patterns, read};
use lab_core::folder::Mark;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// A library of which nothing is missing any more to make it somewhere else.
#[derive(Debug)]
pub(super) struct Wanted {
    pub library: Library,
    /// Where Cargo starts the compiler.
    pub folder: String,
    /// What Cargo tells the compiler.
    pub env: BTreeMap<String, String>,
}

impl Wanted {
    /// How somebody calls it, such as `serde 1.0.0`.
    pub fn name(&self) -> String {
        let said = |name: &str| self.env.get(name).map(String::as_str);
        match (said("CARGO_PKG_NAME"), said("CARGO_PKG_VERSION")) {
            (Some(name), Some(version)) => format!("{name} {version}"),
            _ => self.library.name.clone(),
        }
    }

    /// One of the files that the compiler makes.
    pub fn made(&self, kind: &str) -> PathBuf {
        let lib = if kind == "d" { "" } else { "lib" };
        Path::new(&self.library.out).join(format!("{lib}{}.{kind}", self.library.file))
    }
}

/// What goes to another machine for one library.
#[derive(Debug, Default)]
pub(super) struct Goes {
    pub files: Vec<Input>,
    /// The variables, as `NAME=VALUE`.
    pub env: Vec<String>,
    /// Folders without a file of these that have to be there, because a path goes through them.
    pub folders: Vec<String>,
}

/// Knows what may leave, and does not read twice what has not changed.
pub(super) struct Needs {
    /// A folder with a link `r` to `/`, so that every path of this machine is one of a file that goes, and with a folder
    /// `d` for links to the libraries and the macros.
    pub stage: PathBuf,
    /// The folder of the workspace, as Cargo calls it and as it is without links, and which of its files may leave.
    roots: [PathBuf; 2],
    pub leaves: Patterns,
    /// Folders whose files may leave, in both ways too: what Cargo makes, and what it has brought.
    free: Vec<PathBuf>,
    /// The variables of ours that somebody has named.
    pub named: Vec<String>,
    read: Mutex<HashMap<String, Input>>,
    /// Libraries that others need, and why they cannot leave if they cannot.
    looked: Mutex<HashMap<PathBuf, Option<String>>>,
}

/// What the compiler has written about what it read.
#[derive(Debug, Default, PartialEq, Eq)]
struct Told {
    files: Vec<String>,
    /// Variables that the library asks for with `env!` and `option_env!`.
    asks: BTreeSet<String>,
}

/// Reads a `.d` file of rustc: after the rules it has a line for each file, and one for each variable.
fn told(text: &str) -> Told {
    let mut told = Told::default();
    for line in text.lines() {
        if let Some(asks) = line.strip_prefix("# env-dep:") {
            told.asks.insert(asks.split_once('=').map_or(asks, |(name, _)| name).to_owned());
        } else if let Some(path) = line.strip_suffix(':').filter(|path| !path.starts_with('#')) {
            // A space in a name has something before it.
            told.files.push(path.replace("\\ ", " "));
        }
    }
    told
}

fn read_told(path: &Path) -> Result<Told> {
    Ok(told(&std::fs::read_to_string(path).context("nobody says what its compiler read")?))
}

/// A path without the parts that go up again, and the folders from which it does.
fn walk(path: &Path) -> (PathBuf, BTreeSet<PathBuf>) {
    let (mut out, mut folders) = (PathBuf::new(), BTreeSet::new());
    for part in path.components() {
        match part {
            Component::ParentDir => {
                folders.insert(out.clone());
                out.pop();
            }
            Component::CurDir => {}
            part => out.push(part),
        }
    }
    (out, folders)
}

/// A path without the parts that go up again.
fn straight(path: &Path) -> PathBuf {
    walk(path).0
}

/// The same path without links, also if its end is not there yet.
fn real(path: &Path) -> PathBuf {
    match (std::fs::canonicalize(path), path.parent(), path.file_name()) {
        (Ok(path), ..) => path,
        (Err(_), Some(parent), Some(name)) => real(parent).join(name),
        _ => path.to_owned(),
    }
}

/// Whether a variable always goes: what Cargo says of the library, and what changes what a compiler makes.
fn always(name: &str) -> bool {
    let more = ["CARGO_CRATE_NAME", "CARGO_BIN_NAME", "CARGO_PRIMARY_PACKAGE", "OUT_DIR", "RUSTC_BOOTSTRAP"];
    let begins = ["CARGO_PKG_", "CARGO_MANIFEST_"];
    begins.iter().any(|one| name.starts_with(one)) || more.contains(&name) || name.ends_with("_DEPLOYMENT_TARGET")
}

impl Needs {
    pub fn new(stage: PathBuf, root: PathBuf, leaves: Patterns, mut free: Vec<PathBuf>, named: Vec<String>) -> Self {
        free.extend(free.iter().map(|folder| real(folder)).collect::<Vec<_>>());
        let roots = [real(&root), root];
        Self { stage, roots, leaves, free, named, read: Mutex::default(), looked: Mutex::default() }
    }

    /// All that this library needs, or why it stays here.
    pub fn of(&self, wanted: &Wanted) -> Result<Goes> {
        let told = read_told(&wanted.made("d"))?;
        self.may_all_leave(&told, Path::new(&wanted.folder))?;
        let at = |file: &String| straight(&Path::new(&wanted.folder).join(file));
        let (mut sources, mut folders) = (BTreeSet::new(), BTreeSet::new());
        for file in &told.files {
            let (source, through) = walk(&Path::new(&wanted.folder).join(file));
            sources.insert(source);
            folders.extend(through);
        }
        let mut libraries: BTreeSet<_> = wanted.library.externs.iter().map(at).collect();
        for folder in &wanted.library.folders {
            for one in std::fs::read_dir(at(folder)).with_context(|| folder.clone())? {
                let path = one?.path();
                // Of a library it is enough to know what it has. A macro has to run.
                if path.extension().is_some_and(|kind| ["rmeta", "so", "dylib"].iter().any(|one| kind == *one)) {
                    libraries.insert(path);
                }
            }
        }
        let mut files = Vec::new();
        for path in &libraries {
            self.look(path)?;
            files.push(self.file(self.link(path)?)?);
        }
        let text = |path: &PathBuf| path.to_str().map(str::to_owned).context("a file has a name that is not text");
        for path in &sources {
            files.push(self.file(format!("r{}", text(path)?))?);
        }
        let folders = folders.iter().map(text).collect::<Result<_>>()?;
        Ok(Goes { files, env: self.variables(wanted, &told.asks), folders })
    }

    /// Whether a library that others need may leave. A part of whatever it read can be in its metadata, so with it goes
    /// what it was made of.
    fn look(&self, path: &Path) -> Result<()> {
        let looked = || self.looked.lock().unwrap_or_else(PoisonError::into_inner);
        let known = looked().get(path).cloned();
        let why = known.unwrap_or_else(|| {
            let name = path.file_stem().and_then(|name| name.to_str()).unwrap_or_default();
            let name = name.strip_prefix("lib").unwrap_or(name);
            let told = self.may_leave(path).and_then(|()| read_told(&path.with_file_name(format!("{name}.d"))));
            // What is not of the workspace says whole paths.
            let why = told.and_then(|told| self.may_all_leave(&told, &self.roots[1])).err();
            let why = why.map(|why| {
                let name = name.rsplit_once('-').map_or(name, |(name, _)| name);
                format!("{name}, which it needs, cannot leave: {why:#}")
            });
            looked().insert(path.to_owned(), why.clone());
            why
        });
        why.map_or(Ok(()), |why| bail!(why))
    }

    /// Puts a library with the others, and says its name there. That one has a hash, so there are no two.
    fn link(&self, path: &Path) -> Result<String> {
        let name = path.file_name().and_then(|name| name.to_str()).context("a library has no name")?;
        let name = format!("d/{name}");
        let link = self.stage.join(&name);
        if let Err(problem) = std::os::unix::fs::symlink(path, &link)
            && std::fs::read_link(&link).ok().as_deref() != Some(path)
        {
            bail!("another library has the name of {}: {problem}", path.display());
        }
        Ok(name)
    }

    /// Reads a file by its name in the stage, if it is not as the last time.
    fn file(&self, name: String) -> Result<Input> {
        let known = || self.read.lock().unwrap_or_else(PoisonError::into_inner);
        let file = std::fs::File::open(self.stage.join(&name));
        let mark = file.and_then(|file| Mark::of(&file)).with_context(|| name.clone())?;
        if let Some(file) = known().get(&name).filter(|file| file.mark == mark) {
            return Ok(file.clone());
        }
        let file = read(&self.stage, &name)?;
        known().insert(name, file.clone());
        Ok(file)
    }

    /// Whether something may leave that was made in this folder with these files and variables.
    fn may_all_leave(&self, told: &Told, folder: &Path) -> Result<()> {
        told.files.iter().try_for_each(|file| self.may_leave(&straight(&folder.join(file))))?;
        // What Cargo or a build script adds is of the library. What was there before is of whoever calls us.
        let is_yours =
            |name: &&String| !always(name) && !self.named.contains(name) && std::env::var_os(name.as_str()).is_some();
        if let Some(name) = told.asks.iter().find(is_yours) {
            bail!("it asks for the variable {name}, which is yours: --env {name} gives it to the others");
        }
        Ok(())
    }

    fn may_leave(&self, path: &Path) -> Result<()> {
        self.is_free(path)?;
        // A link can have a good name and lead to something else.
        let real = std::fs::canonicalize(path).with_context(|| path.display().to_string())?;
        if real == path { Ok(()) } else { self.is_free(&real) }
    }

    fn is_free(&self, path: &Path) -> Result<()> {
        if self.free.iter().any(|folder| path.starts_with(folder)) {
            return Ok(());
        }
        let Some(inside) = self.roots.iter().find_map(|root| path.strip_prefix(root).ok()) else {
            bail!("it reads {}, and only the workspace goes to other machines", path.display())
        };
        if !inside.to_str().is_some_and(|inside| self.leaves.takes(inside)) {
            bail!("it reads {}, which Git ignores or somebody leaves out", inside.display());
        }
        Ok(())
    }

    /// The variables that go, as `NAME=VALUE`. With a path of this machine, for where it is there.
    fn variables(&self, wanted: &Wanted, asks: &BTreeSet<String>) -> Vec<String> {
        let goes = |name: &String| always(name) || self.named.contains(name) || asks.contains(name);
        let said = |(name, value): (&String, &String)| {
            let is_of_here = Path::new(value).is_absolute() && Path::new(value).exists();
            if is_of_here { format!("{name}={ROOT}/r{value}") } else { format!("{name}={value}") }
        };
        wanted.env.iter().filter(|(name, _)| goes(name)).map(said).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_compiler_read_is_what_it_says() {
        let text = "/t/libone-1.rmeta: src/lib.rs /w/a\\ b.txt\n\n/t/one-1.d: src/lib.rs /w/a\\ b.txt\n\n\
            src/lib.rs:\n/w/a\\ b.txt:\n\n# env-dep:CARGO_PKG_VERSION=1.0.0\n# env-dep:HERE=a:\n# env-dep:NOT_SET\n";
        let told = told(text);
        assert_eq!(told.files, ["src/lib.rs", "/w/a b.txt"]);
        assert_eq!(told.asks.into_iter().collect::<Vec<_>>(), ["CARGO_PKG_VERSION", "HERE", "NOT_SET"]);
        assert_eq!(straight(Path::new("/w/src/../../a/./b")), Path::new("/a/b"));
        let through = walk(Path::new("/w/src/one/../two.rs")).1;
        assert_eq!(through.iter().collect::<Vec<_>>(), [Path::new("/w/src/one")]);
        let place = tempfile::tempdir().unwrap();
        let at = std::fs::canonicalize(place.path()).unwrap();
        std::os::unix::fs::symlink("there", at.join("link")).unwrap();
        std::fs::create_dir(at.join("there")).unwrap();
        assert_eq!(real(&at.join("link/not/yet")), at.join("there/not/yet"));
    }

    /// A library in a workspace, with what its compiler says that it read.
    fn library(place: &Path, reads: &str) -> Wanted {
        for (path, text) in [
            ("w/src/lib.rs", "one"),
            ("w/secret", "hidden"),
            ("w/notes/x", "mine"),
            ("other/x.rs", "far"),
            ("t/a/liba-1.rmeta", "a"),
            ("t/a/liba-1.rlib", "code of a"),
            ("t/a/a-1.d", "src/lib.rs:\n/w/src/lib.rs: src/lib.rs\n"),
            ("t/m/libm-1.so", "macro"),
            ("t/m/m-1.d", "src/lib.rs:\n"),
            ("t/one/x", ""),
        ] {
            std::fs::create_dir_all(place.join(path).parent().unwrap()).unwrap();
            std::fs::write(place.join(path), text).unwrap();
        }
        std::fs::write(place.join("t/one/one-1.d"), format!("x: y\n\n{reads}")).unwrap();
        let at = |path: &str| place.join(path).display().to_string();
        let library = Library {
            name: "one".into(),
            file: "one-1".into(),
            out: at("t/one"),
            externs: vec![at("t/a/liba-1.rmeta")],
            folders: vec![at("t/a"), at("t/m")],
            ..Default::default()
        };
        let env = [("CARGO_PKG_NAME", "one".to_owned()), ("OUT_DIR", at("t/a")), ("WORD", "added".to_owned())];
        let env = env.into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        Wanted { library, folder: at("w"), env }
    }

    fn needs(place: &Path) -> Needs {
        let stage = place.join("stage");
        std::fs::create_dir_all(stage.join("d")).unwrap();
        let _ = std::os::unix::fs::symlink("/", stage.join("r"));
        let leaves = Patterns::new(&[".", "!secret", "!notes"].map(str::to_owned)).unwrap();
        Needs::new(stage, place.join("w"), leaves, vec![place.join("t")], vec!["PATH".into()])
    }

    #[test]
    fn only_what_it_needs_leaves() {
        let place = tempfile::tempdir().unwrap();
        let at = place.path().display();
        let needs = needs(place.path());
        let wanted = library(place.path(), "src/lib.rs:\n\n# env-dep:WORD=added\n");
        let Goes { files, env, folders } = needs.of(&wanted).unwrap();
        assert!(folders.is_empty());
        let names: Vec<_> = files.iter().map(|file| file.path.clone()).collect();
        // The code of a library that it needs stays here.
        assert_eq!(names, ["d/liba-1.rmeta".to_owned(), "d/libm-1.so".to_owned(), format!("r{at}/w/src/lib.rs")]);
        assert_eq!(files[1].sha, lab_core::private::sha256(b"macro"));
        assert_eq!(env, ["CARGO_PKG_NAME=one".to_owned(), format!("OUT_DIR=@ROOT@/r{at}/t/a"), "WORD=added".into()]);
        // Nobody asks for it now, so it does not leave.
        let wanted = library(place.path(), "src/lib.rs:\n");
        assert_eq!(needs.of(&wanted).unwrap().env.len(), 2);
        // Somebody wrote in a file meanwhile.
        std::fs::write(place.path().join("w/src/lib.rs"), "other").unwrap();
        let again = needs.of(&wanted).unwrap().files;
        assert_eq!(again[2].sha, lab_core::private::sha256(b"other"));
        assert_eq!(again[0].sha, files[0].sha);
        // Two libraries cannot have one name.
        std::fs::create_dir_all(place.path().join("t/b")).unwrap();
        std::fs::write(place.path().join("t/b/liba-1.rmeta"), "another a").unwrap();
        std::fs::write(place.path().join("t/b/a-1.d"), "src/lib.rs:\n").unwrap();
        let mut wanted = library(place.path(), "src/lib.rs:\n");
        wanted.library.folders.push(place.path().join("t/b").display().to_string());
        assert!(needs.of(&wanted).unwrap_err().to_string().contains("another library has the name"));
    }

    #[test]
    fn what_is_of_somebody_stays() {
        let place = tempfile::tempdir().unwrap();
        let needs = needs(place.path());
        std::fs::create_dir_all(place.path().join("w/src")).unwrap();
        for (name, to) in [("more", "../notes"), ("one.rs", "../secret"), ("far", "../../other")] {
            std::os::unix::fs::symlink(to, place.path().join("w/src").join(name)).unwrap();
        }
        for (reads, why) in [
            ("src/lib.rs:\nsecret:\n", "secret, which Git ignores"),
            ("src/lib.rs:\nsrc/../notes/x:\n", "notes/x, which Git ignores"),
            ("src/lib.rs:\n../other/x.rs:\n", "only the workspace"),
            // Links with a good name.
            ("src/lib.rs:\nsrc/more/x:\n", "notes/x, which Git ignores"),
            ("src/lib.rs:\nsrc/one.rs:\n", "secret, which Git ignores"),
            ("src/lib.rs:\nsrc/far/x.rs:\n", "other/x.rs, and only the workspace"),
            ("src/lib.rs:\n\n# env-dep:HOME=x\n", "which is yours: --env HOME"),
        ] {
            let mut wanted = library(place.path(), reads);
            for name in ["HOME", "PATH"] {
                wanted.env.insert(name.to_owned(), std::env::var(name).unwrap());
            }
            let said = needs.of(&wanted).unwrap_err().to_string();
            assert!(said.contains(why), "{said}");
        }
        // What a library has read goes with it, so whoever needs that one stays too.
        for (reads, why) in [
            ("secret:\n", "a, which it needs, cannot leave: it reads secret, which Git ignores"),
            ("src/lib.rs:\n\n# env-dep:HOME=x\n", "a, which it needs, cannot leave: it asks for the variable HOME"),
        ] {
            let needs = self::needs(place.path());
            let wanted = library(place.path(), "src/lib.rs:\n");
            std::fs::write(place.path().join("t/a/a-1.d"), reads).unwrap();
            let said = needs.of(&wanted).unwrap_err().to_string();
            assert!(said.contains(why), "{said}");
            // It looks once at each one.
            std::fs::remove_file(place.path().join("t/a/a-1.d")).unwrap();
            assert_eq!(needs.of(&wanted).unwrap_err().to_string(), said);
        }
        // Whatever somebody names goes, whether it asks for it or not.
        let mut wanted = library(place.path(), "src/lib.rs:\n");
        wanted.env.insert("PATH".into(), "a:b".into());
        assert!(needs.of(&wanted).unwrap().env.contains(&"PATH=a:b".to_owned()));
    }
}
