//! Which tasks are to develop with, and which are kept apart until the end.
//!
//! Whoever optimises looks at the first ones again and again, and ends up fitting them. The others say whether what was
//! learnt is good for anything else, so there are some of every size among them.

use anyhow::{Result, ensure};
use lab_core::private::sha256;
use lab_core::task::{Size, Split, Task};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Where a task goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Assigned {
    /// The task.
    pub id: String,
    /// How large it is.
    pub size: Size,
    /// Where it is now.
    pub before: Split,
    /// Where it goes.
    pub after: Split,
}

/// Assigns each task by the seed. About `reserved` of each size are kept apart, and of all of them together too.
///
/// The order within a size comes from the seed and the name of each task, and not from which others there are. So the
/// same tasks go to the same places wherever the folders are.
pub fn assign(tasks: &[Task], reserved: f64, seed: u64) -> Result<Vec<Assigned>> {
    ensure!(reserved > 0.0 && reserved < 1.0, "the reserved part is between 0 and 1, and it is {reserved}");
    ensure!(tasks.len() > 1, "it takes two tasks to split them, and there are {}", tasks.len());
    let names: BTreeSet<_> = tasks.iter().map(|task| &task.id).collect();
    ensure!(names.len() == tasks.len(), "two tasks have the same name");

    let mut sizes = BTreeMap::<Size, Vec<&Task>>::new();
    for task in tasks {
        sizes.entry(task.size).or_default().push(task);
    }
    // How many of each size, and the largest rests get what is left, until all together are right.
    let wanted = ((tasks.len() as f64 * reserved).round() as usize).clamp(1, tasks.len() - 1);
    let mut quota: Vec<(Size, usize, f64)> = sizes
        .iter()
        .map(|(size, tasks)| {
            let share = tasks.len() as f64 * reserved;
            (*size, share.floor() as usize, share.fract())
        })
        .collect();
    let mut left = wanted.saturating_sub(quota.iter().map(|one| one.1).sum());
    quota.sort_by(|one, other| other.2.total_cmp(&one.2).then(one.0.cmp(&other.0)));
    for one in &mut quota {
        if left > 0 && one.1 < sizes[&one.0].len() {
            one.1 += 1;
            left -= 1;
        }
    }

    let mut kept = BTreeSet::new();
    for (size, many, _) in quota {
        let mut drawn: Vec<_> =
            sizes[&size].iter().map(|task| (sha256(format!("{seed}:{}", task.id).as_bytes()), &task.id)).collect();
        drawn.sort();
        kept.extend(drawn.into_iter().take(many).map(|(_, id)| id));
    }
    let after = |task: &Task| if kept.contains(&task.id) { Split::Reserved } else { Split::Development };
    let mut all: Vec<_> = tasks
        .iter()
        .map(|task| Assigned { id: task.id.to_string(), size: task.size, before: task.split, after: after(task) })
        .collect();
    all.sort_by(|one, other| one.id.cmp(&other.id));
    Ok(all)
}

/// The text of a `task.toml` with another split. Everything else stays as it is, comments too.
pub fn rewrite(text: &str, split: Split) -> Result<String> {
    let word = match split {
        Split::Development => "development",
        Split::Reserved => "reserved",
    };
    let line = regex::Regex::new(r#"(?m)^(\s*split\s*=\s*)(?:"[a-z]*"|'[a-z]*')"#)?;
    // Only at the top: what is below a `[table]` is of the table.
    let top = text.split_inclusive('\n').take_while(|line| !line.trim_start().starts_with('[')).map(str::len).sum();
    let (top, rest) = text.split_at(top);
    ensure!(line.is_match(top), "there is no line with `split = \"…\"`");
    let new = line.replace(top, |found: &regex::Captures| format!("{}\"{word}\"", &found[1])).into_owned() + rest;
    // Whoever reads it again has to find the same task.
    let (mut before, after): (Task, Task) = (toml::from_str(text)?, toml::from_str(&new)?);
    before.split = split;
    ensure!(before == after, "changing the split would change something else");
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TASK: &str = "# mine\nid = \"EP-01\"\ntitle = \"t\"\nsize = \"small\"\nsplit = \"development\" # for now\ntimeout_s = 9\n\n[[start]]\nfrom = \"folder\"\npath = \"repo\"\n[[check]]\nname = \"split = \\\"development\\\"\"\ncommand = [\"true\"]\n";

    fn tasks(sizes: &[(Size, usize)]) -> Vec<Task> {
        let mut all = Vec::new();
        for (size, many) in sizes {
            for _ in 0..*many {
                let mut task: Task = toml::from_str(TASK).unwrap();
                task.id = format!("EP-{:02}", all.len()).into();
                task.size = *size;
                all.push(task);
            }
        }
        all
    }

    fn kept(all: &[Assigned]) -> Vec<(&str, Size)> {
        all.iter().filter(|one| one.after == Split::Reserved).map(|one| (one.id.as_str(), one.size)).collect()
    }

    #[test]
    fn some_of_every_size_are_kept_apart() {
        let all = tasks(&[(Size::Small, 9), (Size::Medium, 6), (Size::Large, 3)]);
        let assigned = assign(&all, 1.0 / 3.0, 1).unwrap();
        let of = |size| kept(&assigned).iter().filter(|one| one.1 == size).count();
        assert_eq!([of(Size::Small), of(Size::Medium), of(Size::Large)], [3, 2, 1]);
        // When it does not divide, all together are still right.
        let odd = tasks(&[(Size::Small, 4), (Size::Medium, 4), (Size::Large, 2)]);
        for seed in 0..20 {
            assert_eq!(kept(&assign(&odd, 0.3, seed).unwrap()).len(), 3);
        }
        assert_eq!(kept(&assign(&tasks(&[(Size::Small, 2)]), 0.01, 1).unwrap()).len(), 1);
    }

    #[test]
    fn the_seed_decides_and_the_order_of_the_folders_does_not() {
        let mut all = tasks(&[(Size::Small, 12)]);
        let assigned = assign(&all, 0.5, 1).unwrap();
        all.reverse();
        assert_eq!(assign(&all, 0.5, 1).unwrap(), assigned);
        assert_ne!(assign(&all, 0.5, 2).unwrap(), assigned);
        assert!(assign(&all, 1.0, 1).is_err() && assign(&all[..1], 0.5, 1).is_err());
        all[1].id = all[0].id.clone();
        assert!(assign(&all, 0.5, 1).is_err());
    }

    #[test]
    fn only_the_split_changes_in_the_file() {
        let new = rewrite(TASK, Split::Reserved).unwrap();
        assert_eq!(new, TASK.replacen("split = \"development\"", "split = \"reserved\"", 1));
        assert!(rewrite("[[check]]\nsplit = \"development\"\n", Split::Reserved).is_err());
    }
}
