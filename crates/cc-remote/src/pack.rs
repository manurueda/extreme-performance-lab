//! What goes to the other machine, and what comes back.

use crate::hosts::{Host, is_variable};
use crate::ssh::quote;
use anyhow::{Context, Result, bail};
use cc_cache::files::Input;
use cc_cache::{Blob, Cache, Made, Output};
use lab_core::private::sha256;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Component, Path, PathBuf};

/// How many files go in one command there. A command cannot be of any length.
const TOGETHER: usize = 100;

/// Where the other machine keeps a content: it goes by what it is and by its name, so that many can be copied at once.
fn id(file: &Input) -> String {
    sha256(format!("{}\0{}", file.sha, name(file)).as_bytes())
}

fn name(file: &Input) -> &str {
    file.path.rsplit('/').next().unwrap_or(&file.path)
}

fn parent(file: &Input) -> &str {
    file.path.rsplit_once('/').map_or(".", |(parent, _)| parent)
}

/// The names in a list of `sha256sum` are as they are only without these.
fn plain(path: &str) -> Result<()> {
    if path.contains('\\') || path.contains(char::is_control) {
        bail!("`{}` has a name that cannot go to another machine", path.escape_debug());
    }
    Ok(())
}

fn add(tar: &mut tar::Builder<impl Write>, path: &str, bytes: u64, content: impl Read) -> Result<()> {
    let mut header = tar::Header::new_gnu();
    header.set_size(bytes);
    header.set_mode(0o600);
    header.set_entry_type(tar::EntryType::Regular);
    Ok(tar.append_data(&mut header, path, content)?)
}

/// What the other machine has to know before anything else: which contents, where each one goes, and what to run.
pub(crate) fn meta(
    host: &Host,
    files: &[Input],
    outputs: &[String],
    command: &[String],
    env: &BTreeMap<String, String>,
) -> Result<Vec<u8>> {
    let mut sums = String::new();
    let mut list = BTreeSet::new();
    let mut folders = BTreeMap::<&str, Vec<&Input>>::new();
    for file in files {
        plain(&file.path)?;
        sums.push_str(&format!("{}  ./{}\n", file.sha, file.path));
        list.insert(id(file));
        folders.entry(parent(file)).or_default().push(file);
    }
    let list: String = list.into_iter().map(|id| id + "\n").collect();

    let mut prepare = String::new();
    let here = |path: &str| quote(&format!("./{path}"));
    let names: Vec<_> = folders.keys().map(|folder| here(folder)).collect();
    for some in names.chunks(TOGETHER) {
        prepare.push_str(&format!("mkdir -p {}\n", some.join(" ")));
    }
    for (folder, files) in &folders {
        for some in files.chunks(TOGETHER) {
            let from: Vec<_> = some.iter().map(|file| format!("\"$B\"/{}/{}", id(file), quote(name(file)))).collect();
            prepare.push_str(&format!("cp {} {}\n", from.join(" "), quote(&format!("./{folder}/"))));
        }
    }
    let programs: Vec<_> = files.iter().filter(|file| file.executable).map(|file| here(&file.path)).collect();
    for some in programs.chunks(TOGETHER) {
        prepare.push_str(&format!("chmod u+x {}\n", some.join(" ")));
    }

    let mut run = String::from("HOME=\"$1/home\"\nTMPDIR=\"$1/tmp\"\nLANG=C.UTF-8\nexport HOME TMPDIR LANG\n");
    let system = ["/usr/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(str::to_owned);
    let path = host.path.iter().chain(&system).cloned().collect::<Vec<_>>().join(":");
    run.push_str(&format!("PATH={}\nexport PATH\n", quote(&path)));
    for (name, value) in host.env.iter().chain(env) {
        if !is_variable(name) {
            bail!("`{name}` is not the name of a variable");
        }
        run.push_str(&format!("{name}={}\nexport {name}\n", quote(value)));
    }
    run.push_str("cd \"$1/work\" || exit 126\n");
    // `exec` would take a first word such as `-a` for itself. With this, it is a program like any other.
    let words: Vec<_> = command.iter().map(|word| quote(word)).collect();
    run.push_str(&format!("exec env {}\n", words.join(" ")));

    let mut wanted = String::new();
    for output in outputs {
        plain(output)?;
        wanted.push_str(&format!("set -- \"$@\" {}\n", here(output)));
    }

    let mut tar = tar::Builder::new(Vec::new());
    for (name, text) in [("list", list), ("sums", sums), ("prepare", prepare), ("run", run), ("outputs", wanted)] {
        add(&mut tar, name, text.len() as u64, text.as_bytes())?;
    }
    Ok(tar.into_inner()?)
}

/// The contents that the other machine does not have, in a file that nobody else sees.
pub(crate) fn contents(folder: &Path, files: &[Input], missing: &BTreeSet<String>) -> Result<(File, u64)> {
    let mut tar = tar::Builder::new(tempfile::tempfile()?);
    let (mut sums, mut left) = (String::new(), missing.clone());
    for file in files {
        let id = id(file);
        if !left.remove(&id) {
            continue;
        }
        let path = format!("{id}/{}", name(file));
        let content = File::open(folder.join(&file.path)).with_context(|| file.path.clone())?;
        if content.metadata()?.len() != file.bytes {
            bail!("{} changed meanwhile", file.path);
        }
        add(&mut tar, &path, file.bytes, content.take(file.bytes)).with_context(|| file.path.clone())?;
        sums.push_str(&format!("{}  {path}\n", file.sha));
    }
    if !left.is_empty() {
        bail!("the other machine asks for what we never said");
    }
    add(&mut tar, "sums", sums.len() as u64, sums.as_bytes())?;
    let mut file = tar.into_inner()?;
    let bytes = file.stream_position()?;
    file.rewind()?;
    Ok((file, bytes))
}

/// Reads what the command made, and compares all of it with what the other machine says that it made. Nothing gets its
/// place here before that.
pub(crate) fn outputs(from: &mut impl Read, wanted: &[String], shelf: &Cache) -> Result<Vec<Output>> {
    let mut tar = tar::Archive::new(from);
    let (mut sums, mut all) = (None::<BTreeMap<String, String>>, BTreeMap::<String, Made>::new());
    for entry in tar.entries()? {
        let mut entry = entry.context("what came back was cut")?;
        let path = entry.path()?.into_owned();
        if sums.is_none() {
            if path != Path::new("sums") {
                bail!("the other machine did not send what it should");
            }
            let mut text = String::new();
            entry.by_ref().take(1 << 30).read_to_string(&mut text)?;
            sums = Some(read_sums(&text)?);
            continue;
        }
        let path = path.to_str().context("an output has a name that is not text")?;
        let path = cc_cache::files::output(path)?;
        if !wanted
            .iter()
            .any(|one| path == *one || path.strip_prefix(one.as_str()).is_some_and(|rest| rest.starts_with('/')))
        {
            bail!("the other machine sent {path}, and nobody asked for it");
        }
        let made = match entry.header().entry_type() {
            tar::EntryType::Regular | tar::EntryType::Continuous | tar::EntryType::GNUSparse => {
                let executable = entry.header().mode()? & 0o100 != 0;
                Made::File { blob: shelf.put(&mut entry).with_context(|| format!("{path} was cut"))?, executable }
            }
            tar::EntryType::Directory => Made::Folder,
            tar::EntryType::Symlink => {
                let target = entry.link_name()?.context("a link goes nowhere")?.into_owned();
                stays_inside(&path, &target, wanted)?;
                Made::Link { target }
            }
            // Two names of one file: the second one says which was the first.
            tar::EntryType::Link => {
                let first = entry.link_name()?.context("a link goes nowhere")?.into_owned();
                let first = cc_cache::files::output(first.to_str().context("a name is not text")?)?;
                all.get(&first).with_context(|| format!("{path} is {first}, which did not come"))?.clone()
            }
            other => bail!("{path} is not a file, a folder or a link: {other:?}"),
        };
        all.insert(path, made);
    }
    let mut sums = sums.context("nothing came back")?;
    for (path, made) in &all {
        if let Made::File { blob: Blob { sha, .. }, .. } = made
            && sums.remove(path).as_ref() != Some(sha)
        {
            bail!("{path} did not come back as it was there");
        }
    }
    if let Some(path) = sums.keys().next() {
        bail!("{path} did not come back");
    }
    Ok(all.into_iter().map(|(path, made)| Output { path, made }).collect())
}

/// `sha  ./path` on each line, as `sha256sum` and `shasum` write it.
fn read_sums(text: &str) -> Result<BTreeMap<String, String>> {
    let read = |line: &str| {
        let (sha, path) = line.split_at_checked(64)?;
        let path = path.strip_prefix("  ").or_else(|| path.strip_prefix(" *"))?;
        let fine = sha.bytes().all(|byte| byte.is_ascii_hexdigit());
        if fine { Some((cc_cache::files::output(path).ok()?, sha.to_owned())) } else { None }
    };
    let one = |line: &str| read(line).with_context(|| format!("an output has a name that cannot be checked: {line}"));
    text.lines().map(one).collect()
}

/// A link that somebody else made can only go to what came with it.
fn stays_inside(path: &str, target: &Path, wanted: &[String]) -> Result<()> {
    let mut at: PathBuf = Path::new(path).parent().unwrap_or(Path::new("")).to_owned();
    let mut down = false;
    for part in target.components() {
        let fine = match part {
            Component::Normal(name) => {
                at.push(name);
                down = true;
                true
            }
            // Only at the beginning. What comes before it later can be a link, and what is above that is anywhere.
            Component::ParentDir => !down && at.pop(),
            Component::CurDir => true,
            Component::RootDir | Component::Prefix(_) => false,
        };
        if !fine {
            bail!("{path} is a link to {}, outside of what the command makes", target.display());
        }
    }
    if !wanted.iter().any(|one| at.starts_with(one)) {
        bail!("{path} is a link to {}, outside of what the command makes", target.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn came(entries: &[(&str, &str)], sums: &str) -> Result<Vec<Output>> {
        let place = tempfile::tempdir()?;
        let mut tar = tar::Builder::new(Vec::new());
        add(&mut tar, "sums", sums.len() as u64, sums.as_bytes())?;
        for (path, text) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_mode(0o600);
            if let Some(target) = text.strip_prefix("-> ") {
                header.set_entry_type(tar::EntryType::Symlink);
                header.set_size(0);
                tar.append_link(&mut header, path, target)?;
            } else {
                // The library does not write a path that leaves, so it goes in by hand.
                header.set_size(text.len() as u64);
                header.as_gnu_mut().unwrap().name[..path.len()].copy_from_slice(path.as_bytes());
                header.set_cksum();
                tar.append(&header, text.as_bytes())?;
            }
        }
        let bytes = tar.into_inner()?;
        outputs(&mut &*bytes, &["out".to_owned()], &Cache::open(place.path().join("shelf"))?)
    }

    fn sum(path: &str, text: &str) -> String {
        format!("{}  {path}\n", sha256(text.as_bytes()))
    }

    #[test]
    fn only_what_was_asked_and_as_it_was() {
        let fine = came(&[("./out/a", "one"), ("out/b", "-> a")], &sum("./out/a", "one")).unwrap();
        assert_eq!(fine.len(), 2);
        for (entries, sums, why) in [
            (vec![("out/a", "two")], sum("out/a", "one"), "as it was"),
            (vec![], sum("out/a", "one"), "did not come back"),
            (vec![("out/a", "one")], String::new(), "as it was"),
            (vec![("other", "one")], sum("other", "one"), "nobody asked"),
            (vec![("../a", "one")], String::new(), "inside"),
            (vec![("/etc/a", "one")], String::new(), "inside"),
            (vec![("out/a", "-> /etc/passwd")], String::new(), "outside"),
            (vec![("out/a", "-> ../../x")], String::new(), "outside"),
            (vec![("out/a", "-> ../src")], String::new(), "outside"),
            // Each of them seems to stay inside, and the second one goes through the first one, that is `out`.
            (vec![("out/x/y/z", "-> ../../../out"), ("out/q", "-> x/y/z/../../k")], String::new(), "outside"),
            (vec![], "nonsense\n".to_owned(), "cannot be checked"),
        ] {
            let said = format!("{:#}", came(&entries, &sums).unwrap_err());
            assert!(said.contains(why), "{entries:?}: {said}");
        }
    }
}
