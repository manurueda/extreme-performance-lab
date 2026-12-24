//! The plugins that an arm says that a session has.
//!
//! Nobody installs them: Claude Code gets the folder of each one with `--plugin-dir`, for that session alone. It is a copy
//! next to the one of the task, so that it does not hear where the lab is and nothing that it runs changes the original.
//! What the session really had is what its stream says when it begins, and a run with others does not count.

use crate::files::{self, Entry, link_stays};
use anyhow::{Context, Result, bail, ensure};
use lab_core::Event;
use lab_core::environment::Environment;
use lab_core::event::{Body, Source};
use lab_core::private::sha256;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// What a plugin says of itself.
const ABOUT: &str = ".claude-plugin/plugin.json";
/// The most that we read of it.
const MOST_ABOUT: u64 = 1 << 20;
/// A folder with more than this is not a plugin, but something that has one inside.
const MOST_FILES: usize = 20_000;
const MOST_BYTES: u64 = 512 << 20;
/// What the system, Git or Python leave in a folder, and is not of the plugin.
const LEFT: [&str; 3] = [".git", ".DS_Store", "__pycache__"];
/// All those of `lab.toml`.
const ALL: &str = "@*";

/// A plugin that can be given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    /// How it calls itself, and how Claude Code calls it.
    pub name: String,
    /// Where it is.
    pub folder: PathBuf,
    /// One text that is another one if anything of it is.
    pub print: String,
}

impl Plugin {
    /// The one in this folder. The error says why nobody can give it to Claude Code.
    pub fn read(folder: &Path) -> Result<Self> {
        ensure!(folder.is_dir(), "there is no folder {}", folder.display());
        let about = files::read_inside(folder, Path::new(ABOUT), MOST_ABOUT)
            .with_context(|| format!("{} is no plugin: it has no {ABOUT}", folder.display()))?;
        let about: Value =
            serde_json::from_slice(&about).with_context(|| format!("{ABOUT} of {} is no JSON", folder.display()))?;
        let name = about["name"].as_str().unwrap_or_default();
        let fine = |one: char| one.is_ascii_alphanumeric() || "-_.".contains(one);
        ensure!(
            !name.is_empty() && name.len() <= 100 && !name.starts_with('.') && name.chars().all(fine),
            "{ABOUT} of {} has no good `name`: letters, numbers and `-`",
            folder.display()
        );
        Ok(Self { name: name.to_owned(), folder: folder.to_owned(), print: print(folder)? })
    }

    /// Puts a copy in a folder that is not there yet.
    fn copy(&self, to: &Path) -> Result<()> {
        std::fs::create_dir_all(to).with_context(|| format!("{} cannot be made", to.display()))?;
        for Entry { path, is } in inside(&self.folder)? {
            let (from, to) = (self.folder.join(&path), to.join(&path));
            let done = if is.is_dir() {
                std::fs::create_dir_all(&to)
            } else if is.is_symlink() {
                std::fs::read_link(&from).and_then(|target| std::os::unix::fs::symlink(target, &to))
            } else {
                std::fs::copy(&from, &to).map(drop)
            };
            done.with_context(|| format!("{} cannot be copied", from.display()))?;
        }
        Ok(())
    }
}

/// Everything that a plugin has. It has to be all inside, because only that is copied and in the print.
fn inside(folder: &Path) -> Result<Vec<Entry>> {
    let mut all = files::walk(folder)?;
    all.retain(|entry| !entry.path.iter().any(|part| LEFT.iter().any(|left| part == *left)));
    let bytes: u64 = all.iter().filter(|entry| entry.is.is_file()).map(|entry| entry.is.len()).sum();
    if all.len() > MOST_FILES || bytes > MOST_BYTES {
        bail!("{} has {} files and {} MiB, and that is not only a plugin", folder.display(), all.len(), bytes >> 20);
    }
    for Entry { path, is } in &all {
        let whole = folder.join(path);
        if is.is_symlink() {
            let target = std::fs::read_link(&whole)?;
            ensure!(link_stays(path, &target), "{} is a link out of the plugin", whole.display());
        } else {
            ensure!(is.is_file() || is.is_dir(), "{} is not a file, a folder or a link", whole.display());
        }
    }
    Ok(all)
}

/// The fingerprint of what a plugin has: names, contents and what can run. Not where it is, nor when it was written.
fn print(folder: &Path) -> Result<String> {
    let mut all = String::new();
    for Entry { path, is } in inside(folder)? {
        let whole = folder.join(&path);
        let what = if is.is_dir() {
            continue;
        } else if is.is_symlink() {
            format!("a link to {}", std::fs::read_link(&whole)?.display())
        } else {
            let print = files::fingerprint(&whole).with_context(|| format!("{} cannot be read", whole.display()))?;
            format!("{:o} {print}", is.permissions().mode() & 0o111)
        };
        all += &format!("{path:?} {what}\n");
    }
    Ok(sha256(all.as_bytes()))
}

/// The plugins that an arm says: folders with their whole path, or `@NAME` and `@*` for those of whoever measures, which
/// are the folders in `mine`.
pub fn of(said: &[PathBuf], mine: &[PathBuf]) -> Result<Vec<Plugin>> {
    let mut found: Vec<Plugin> = Vec::new();
    for one in said {
        let word = one.to_str().filter(|word| word.starts_with('@'));
        match word {
            None => found.push(Plugin::read(one)?),
            Some(_) if mine.is_empty() => {
                bail!("`plugins` of lab.toml says no folder, and `{}` is of those", one.display())
            }
            Some(ALL) => found.extend(mine.iter().map(|folder| Plugin::read(folder)).collect::<Result<Vec<_>>>()?),
            Some(word) => {
                let all = mine.iter().map(|folder| Plugin::read(folder)).collect::<Result<Vec<_>>>()?;
                let names: Vec<_> = all.iter().map(|one| one.name.clone()).collect();
                found.push(all.into_iter().find(|one| one.name == word[1..]).with_context(|| {
                    format!("no plugin of lab.toml is called `{}`: there are {}", &word[1..], names.join(", "))
                })?);
            }
        }
    }
    let mut names = BTreeSet::new();
    if let Some(twice) = found.iter().find(|one| !names.insert(&one.name)) {
        bail!("two plugins are called `{}`, and Claude Code would only have one", twice.name);
    }
    Ok(found)
}

/// Copies them into a folder of ours, and says where each one is.
pub(crate) fn put(plugins: &[Plugin], folder: &Path) -> Result<Vec<PathBuf>> {
    let copy = |one: &Plugin| {
        let to = folder.join(&one.name);
        one.copy(&to).map(|()| to)
    };
    plugins.iter().map(copy).collect()
}

/// Writes down which ones there are.
pub(crate) fn note(environment: &mut Environment, plugins: &[Plugin]) {
    if let Some(claude) = &mut environment.claude {
        claude.plugins = plugins.iter().map(|one| (one.name.clone(), one.print.clone())).collect::<BTreeMap<_, _>>();
    }
}

/// What a session had that nobody said, or had not. Each process says it when it begins.
pub(crate) fn wrong(plugins: &[Plugin], events: &[Event]) -> Vec<String> {
    let wanted: BTreeSet<&str> = plugins.iter().map(|one| one.name.as_str()).collect();
    let mut problems = BTreeSet::new();
    let mut said = false;
    for event in events.iter().filter(|event| event.source == Source::Cli) {
        let Body::SessionStarted(session) = &event.body else { continue };
        said = true;
        let Some(names) = &session.plugin_names else {
            problems.insert("Claude Code did not say which plugins it had".to_owned());
            continue;
        };
        let had: BTreeSet<&str> = names.iter().map(String::as_str).collect();
        problems.extend(wanted.difference(&had).map(|name| format!("the session did not have the plugin `{name}`")));
        problems.extend(
            had.difference(&wanted)
                .map(|name| format!("the session had the plugin `{name}`, and nobody said that it would")),
        );
        if let Some(errors) = session.plugin_errors.filter(|errors| *errors > 0) {
            problems.insert(format!(
                "Claude Code could not load everything of its plugins: {}",
                lab_core::say::many(errors as usize, "error")
            ));
        }
    }
    if !said {
        problems.insert("nobody saw which plugins the session had".to_owned());
    }
    problems.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::clock::{Clock, ManualClock};
    use lab_core::event::SessionStarted;

    fn plugin(root: &Path, folder: &str, name: &str) -> PathBuf {
        let folder = root.join(folder);
        std::fs::create_dir_all(folder.join(".claude-plugin")).unwrap();
        std::fs::create_dir_all(folder.join("hooks")).unwrap();
        std::fs::write(folder.join(ABOUT), format!("{{\"name\": \"{name}\"}}")).unwrap();
        std::fs::write(folder.join("hooks/run.sh"), "exit 0\n").unwrap();
        folder
    }

    #[test]
    fn its_print_is_of_what_it_has_and_not_of_where_it_is() {
        let root = tempfile::tempdir().unwrap();
        let (one, other) = (plugin(root.path(), "a", "tidy"), plugin(root.path(), "b", "tidy"));
        let read = |folder: &Path| Plugin::read(folder).unwrap();
        let before = read(&one);
        assert_eq!((before.name.as_str(), before.print.len()), ("tidy", 64));
        assert_eq!(before.print, read(&other).print);
        // What Git and the system leave there is not of it, and is not copied.
        for left in [".git", "hooks/__pycache__"] {
            std::fs::create_dir(other.join(left)).unwrap();
            std::fs::write(other.join(left).join("x"), "x").unwrap();
        }
        std::os::unix::fs::symlink("run.sh", other.join("hooks/same.sh")).unwrap();
        let linked = read(&other);
        assert_ne!(before.print, linked.print);
        let to = put(std::slice::from_ref(&linked), &root.path().join("copies")).unwrap();
        assert_eq!(to, [root.path().join("copies/tidy")]);
        assert!(!to[0].join(".git").exists() && !to[0].join("hooks/__pycache__").exists());
        assert_eq!(read(&to[0]).print, linked.print);
        std::fs::set_permissions(one.join("hooks/run.sh"), PermissionsExt::from_mode(0o755)).unwrap();
        assert_ne!(before.print, read(&one).print, "one that can run is another one");
    }

    #[test]
    fn what_is_no_plugin_is_said_before() {
        let root = tempfile::tempdir().unwrap();
        let folder = plugin(root.path(), "a", "tidy");
        let why = |folder: &Path| format!("{:#}", Plugin::read(folder).unwrap_err());
        assert!(why(&root.path().join("nobody")).contains("there is no folder"));
        assert!(why(root.path()).contains("is no plugin"));
        for (text, wrong) in [("{", "no JSON"), ("{}", "no good `name`"), ("{\"name\": \"../a\"}", "no good `name`")] {
            std::fs::write(folder.join(ABOUT), text).unwrap();
            assert!(why(&folder).contains(wrong), "{}", why(&folder));
        }
        let folder = plugin(root.path(), "a", "tidy");
        std::os::unix::fs::symlink("../../b", folder.join("hooks/out")).unwrap();
        assert!(why(&folder).contains("a link out of the plugin"));
    }

    #[test]
    fn those_of_whoever_measures_are_called_by_their_names() {
        let root = tempfile::tempdir().unwrap();
        let mine = [plugin(root.path(), "a", "tidy"), plugin(root.path(), "b", "docs")];
        let names = |said: &[&str]| -> Result<Vec<String>> {
            let said: Vec<PathBuf> = said.iter().map(PathBuf::from).collect();
            Ok(of(&said, &mine)?.into_iter().map(|one| one.name).collect())
        };
        assert_eq!(names(&[]).unwrap(), Vec::<String>::new());
        assert_eq!(names(&["@*"]).unwrap(), ["tidy", "docs"]);
        assert_eq!(names(&["@docs", mine[0].to_str().unwrap()]).unwrap(), ["docs", "tidy"]);
        assert!(names(&["@other"]).unwrap_err().to_string().contains("there are tidy, docs"));
        assert!(names(&["@*", "@docs"]).unwrap_err().to_string().contains("two plugins are called `docs`"));
        assert!(of(&["@*".into()], &[]).unwrap_err().to_string().contains("lab.toml says no folder"));
    }

    #[test]
    fn a_run_only_counts_with_the_plugins_that_were_said() {
        let one = |name: &str| Plugin { name: name.into(), folder: PathBuf::new(), print: String::new() };
        let started = |names: Option<&[&str]>, errors| {
            let plugin_names = names.map(|names| names.iter().map(|name| (*name).to_owned()).collect());
            let body = SessionStarted { plugin_names, plugin_errors: errors, ..SessionStarted::default() };
            Event::new(ManualClock::new().now(), Source::Cli, Body::SessionStarted(body))
        };
        let look = |events: &[Event]| wrong(&[one("tidy")], events);
        assert_eq!(look(&[started(Some(&["tidy"]), None)]), Vec::<String>::new());
        assert_eq!(wrong(&[], &[started(Some(&[]), Some(0))]), Vec::<String>::new());
        for (events, why) in [
            (vec![], "nobody saw"),
            (vec![started(None, None)], "did not say which"),
            (vec![started(Some(&["tidy", "other"]), None)], "had the plugin `other`"),
            (vec![started(Some(&["tidy"]), Some(2))], "2 errors"),
            // Another process of the same run has to have it too.
            (vec![started(Some(&["tidy"]), None), started(Some(&[]), None)], "did not have the plugin `tidy`"),
        ] {
            let all = look(&events);
            assert!(all.len() == 1 && all[0].contains(why), "{all:?}");
        }
    }
}
