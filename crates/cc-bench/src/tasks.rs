//! Where the tasks of a lab are.

use crate::files;
use anyhow::{Context, Result, bail};
use lab_core::TaskId;
use lab_core::lab::Lab;
use lab_core::task::Task;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// How deep in a folder of fixtures a task can be.
const DEPTH: usize = 3;

/// The folders of the lab with a `task.toml`, in order. A task has no others inside of it.
pub fn folders(lab: &Lab) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for root in lab.fixtures() {
        if root.is_dir() {
            look(&root, DEPTH, &mut found)?;
        }
    }
    Ok(found)
}

fn look(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) -> Result<()> {
    if folder.join("task.toml").is_file() {
        found.push(folder.to_owned());
        return Ok(());
    }
    if depth == 0 {
        return Ok(());
    }
    let read = std::fs::read_dir(folder).with_context(|| format!("{} cannot be read", folder.display()))?;
    let mut inside = read.map(|entry| Ok(entry?.path())).collect::<std::io::Result<Vec<_>>>()?;
    inside.sort();
    for path in inside.into_iter().filter(|path| path.is_dir()) {
        look(&path, depth - 1, found)?;
    }
    Ok(())
}

/// The folder that somebody means: a folder with a task, or the id of one of the lab.
pub fn folder_of(lab: &Lab, said: &str) -> Result<PathBuf> {
    let path = Path::new(said);
    if path.join("task.toml").is_file() {
        return Ok(path.canonicalize()?);
    }
    let all = folders(lab)?;
    // The id is in the file. If that cannot be read the folder often has the same name, and whoever checks it says why.
    let id_of = |folder: &PathBuf| Task::read(folder).map(|task| task.id).ok();
    let named = |folder: &&PathBuf| folder.file_name().is_some_and(|name| name == said);
    let mut with_id = all.iter().filter(|folder| id_of(folder).is_some_and(|id| id.as_str() == said));
    match (with_id.next(), with_id.next()) {
        (Some(one), Some(other)) => bail!("two tasks are called {said}: {} and {}", one.display(), other.display()),
        (Some(one), None) => Ok(one.clone()),
        _ => all.iter().find(named).cloned().with_context(|| {
            let known: Vec<_> = all.iter().filter_map(|folder| Some(id_of(folder)?.to_string())).collect();
            format!("there is no task {said}. There are: {}", known.join(", "))
        }),
    }
}

/// One text that is another one if anything of the task is: what is asked, the beginning, the checks and what is hidden.
pub fn fingerprint(task: &Task) -> Result<String> {
    let mut all = String::new();
    for entry in files::walk(&task.folder)? {
        let path = task.folder.join(&entry.path);
        let is = if entry.path.file_name().is_some_and(|name| name == ".DS_Store") || entry.is.is_dir() {
            continue;
        } else if entry.is.is_symlink() {
            format!("a link to {}", std::fs::read_link(&path)?.display())
        } else {
            let print = files::fingerprint(&path).with_context(|| format!("{} cannot be read", path.display()))?;
            format!("{:o} {print}", entry.is.permissions().mode() & 0o111)
        };
        all += &format!("{:?} {is}\n", entry.path);
    }
    Ok(lab_core::private::sha256(all.as_bytes()) + "\n")
}

/// The task of the lab with this id.
pub fn find(lab: &Lab, id: &TaskId) -> Result<Task> {
    Ok(Task::read(&folder_of(lab, id.as_str())?)?)
}
